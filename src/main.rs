#![windows_subsystem = "windows"]

mod brain;
mod keys;
mod listen;
mod market;
mod memory;
mod motors;
mod setup;
mod speak;
mod tts;
mod update;

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, LazyLock, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use copilot_core::{
    actions,
    commands::{self, Kind, Near, COMMANDS},
    lingo::{self, Meaning, Question},
    sim::{self, Sim},
    trace::{self, Trail},
    trade,
    view::{self, View},
    watch::Watch,
};
use keys::{Binding, Keys};
use listen::{Ear, Heard, Mic};
use sc_telemetry_client::{
    stream::{self, GameTask, Receivers},
    ConnectionStatus, Passphrase,
};
use serde::Serialize;
use speak::{Engine, Voice};
use tauri::{Emitter, Manager, State};
use tokio::sync::mpsc;

/// Uniquement cette machine : la licence demande de garder la télémétrie chez le joueur.
const GAME: &str = "127.0.0.1:2942";
const TICK: Duration = Duration::from_millis(100);

enum Mode {
    Idle,
    Sim(Sim),
    Game { task: GameTask, rx: Receivers, down: Arc<AtomicBool> },
}

const SIM_ON_FOOT: &str = "Simulation : tu es à pied. Clique sur « Monter, descendre ».";

struct App(Mutex<Mode>);

/// Attend qu'un problème dure avant de l'annoncer.
static WATCH: LazyLock<Mutex<Watch>> = LazyLock::new(Mutex::default);
/// Le joueur a effacé la mémoire : la discussion en cours l'oublie aussi.
static FORGET: AtomicBool = AtomicBool::new(false);

/// La discussion libre (Whisper et l'IA) prend plusieurs Go : elle reste éteinte tant que le joueur ne l'allume pas.
static CHAT: AtomicBool = AtomicBool::new(false);
/// L'écoute fine seule : Whisper écoute les ordres, sans charger l'IA.
static FINE: AtomicBool = AtomicBool::new(false);
/// Whisper travaille-t-il, pour la discussion ou pour l'écoute fine ?
fn whisper_on() -> bool {
    CHAT.load(Ordering::SeqCst) || FINE.load(Ordering::SeqCst)
}
/// Ce que prend l'écoute fine, avec de la marge pour le jeu.
const FINE_NEEDS: u64 = 1_500_000_000;
const NO_ORDER: &str = "Je ne connais pas d'ordre comme ça. Pour discuter, allume « Discussion ».";
/// L'IA et l'écoute fine prennent environ 2 Go : on garde de la marge pour le jeu.
const CHAT_NEEDS: u64 = 2_500_000_000;
/// Sans Whisper, Windows ne reconnaît que les phrases prévues.
const NOT_LISTED: &str = "Je n'ai pas reconnu cette phrase, alors je n'ai rien fait. Pour parler plus librement, allume « Écoute fine » dans les réglages.";
const NOT_HEARD: &str = "Je n'ai pas compris, alors je n'ai rien fait. Dis un ordre court, comme « sors le train ».";

#[derive(Default)]
struct Voices {
    /// Audio des phrases fixes, pour ne pas les refaire (ni les repayer) à chaque fois.
    cache: Mutex<HashMap<(Engine, String, String), Vec<u8>>>,
}

#[derive(Serialize, Clone)]
struct Spoken {
    heard: String,
    reply: String,
    /// La pose de Trix.
    mood: &'static str,
}

#[derive(Serialize, Clone)]
struct Snapshot {
    /// « idle », « sim », « connecting », « connected », « refused » ou « offline ».
    link: &'static str,
    view: View,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn offered(rx: &Receivers) -> Vec<String> {
    rx.actions
        .borrow()
        .as_ref()
        .map(|list| list.iter().map(|a| a.action_name.clone()).collect())
        .unwrap_or_default()
}

impl Mode {
    fn snapshot(&mut self) -> Snapshot {
        let mut now = self.read();
        WATCH.lock().unwrap().settle(&mut now.view, now_ms() as u64);
        now
    }

    fn read(&mut self) -> Snapshot {
        let now = now_ms();
        match self {
            Mode::Idle => Snapshot { link: "idle", view: view::build(None, None, &[], now) },
            Mode::Sim(sim) => {
                sim.step(TICK.as_secs_f32());
                let view = view::build(Some(&sim.frame(now)), Some(&sim.contract()), &sim::offered(), now);
                Snapshot { link: "sim", view }
            }
            Mode::Game { rx, down, .. } => {
                let link = match &*rx.status.borrow() {
                    ConnectionStatus::Connected | ConnectionStatus::Stale => "connected",
                    ConnectionStatus::Connecting => "connecting",
                    ConnectionStatus::Unauthenticated => "refused",
                    ConnectionStatus::Disconnected { .. } => "offline",
                };
                let actions = offered(rx);
                let contract = rx.contract.borrow();
                let details = contract.current().and_then(|c| c.details.as_deref());
                let frame = rx.frames.borrow();
                let mut view = view::build(frame.as_ref(), details, &actions, now);
                if down.load(Ordering::Relaxed) {
                    view.wound = "critical";
                }
                Snapshot { link, view }
            }
        }
    }

    /// Pourquoi la connexion au jeu s'est coupée.
    fn problem(&self) -> Option<String> {
        match self {
            Mode::Game { rx, .. } => match &*rx.status.borrow() {
                ConnectionStatus::Disconnected { last_error } => last_error.clone(),
                _ => None,
            },
            _ => None,
        }
    }

    /// Remplace le mode et arrête l'ancienne connexion. Vrai si le jeu avait refusé la phrase.
    fn replace(&mut self, next: Mode) -> bool {
        *WATCH.lock().unwrap() = Watch::default();
        match std::mem::replace(self, next) {
            Mode::Game { task, rx, .. } => {
                task.abort();
                let refused = *rx.status.borrow() == ConnectionStatus::Unauthenticated;
                refused
            }
            _ => false,
        }
    }
}

/// La phrase secrète va dans le Gestionnaire d'identification de Windows, jamais dans un fichier.
fn vault() -> Result<keyring::Entry, String> {
    keyring::Entry::new("Copilot telemetrie", "phrase-secrete").map_err(|e| e.to_string())
}

/// La clé ElevenLabs suit la même règle, et ne revient jamais dans l'interface.
fn eleven_vault() -> Result<keyring::Entry, String> {
    keyring::Entry::new("Copilot ElevenLabs", "cle-api").map_err(|e| e.to_string())
}

fn eleven_key() -> Option<String> {
    let key = eleven_vault().ok()?.get_password().ok()?;
    memory::hide(&key);
    Some(key)
}

fn remove(entry: keyring::Entry) -> Result<(), String> {
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// Doit être appelée dans le runtime tokio.
fn dial(app: &App, phrase: Passphrase) {
    let mut mode = app.0.lock().unwrap();
    let after_rejection = mode.replace(Mode::Idle);
    let (tx, rx) = stream::channels();
    let task = stream::spawn(
        stream::Dial {
            addr: GAME.to_owned(),
            passphrase: Some(phrase),
            after_rejection,
            fast_until: None,
        },
        tx,
    );
    let down = Arc::new(AtomicBool::new(false));
    let (mut frames, flag) = (rx.frames.clone(), down.clone());
    // S'arrête seule quand la connexion se ferme.
    tauri::async_runtime::spawn(async move {
        let mut low = None;
        while frames.changed().await.is_ok() {
            low = frames.borrow_and_update().as_ref().and_then(|f| view::down(low, f));
            flag.store(low.is_some(), Ordering::Relaxed);
        }
    });
    *mode = Mode::Game { task, rx, down };
}

#[tauri::command]
async fn connect(app: State<'_, App>, phrase: String, remember: bool) -> Result<(), String> {
    memory::hide(&phrase);
    let parsed = Passphrase::parse(&phrase)
        .map_err(|_| "Cette phrase n'est pas valide. Copie-la à nouveau depuis le jeu.".to_owned())?
        .ok_or("Colle d'abord la phrase secrète du jeu.")?;
    dial(&app, parsed);
    if remember {
        vault()?
            .set_password(phrase.trim())
            .map_err(|_| "Connexion lancée, mais Windows n'a pas pu enregistrer la phrase.".to_owned())?;
    }
    Ok(())
}

#[tauri::command]
fn forget(app: State<'_, App>) -> Result<(), String> {
    app.0.lock().unwrap().replace(Mode::Idle);
    remove(vault()?)
}

#[tauri::command]
fn simulate(app: State<'_, App>) {
    app.0.lock().unwrap().replace(Mode::Sim(Sim::new(now_ms())));
}

#[tauri::command]
fn sim_board(app: State<'_, App>) {
    if let Mode::Sim(sim) = &mut *app.0.lock().unwrap() {
        sim.aboard = !sim.aboard;
    }
}

/// Envoie une action choisie par le joueur, au clic ou à la voix. `pick` la trouve dans la liste du jeu.
async fn send<A: AsRef<str>>(
    app: &App,
    pick: impl Fn(Option<&sc_telemetry_proto::v1::TelemetryStreamResponse>, &[String]) -> Option<A>,
) -> Result<&'static str, &'static str> {
    let (link, action) = {
        let mut mode = app.0.lock().unwrap();
        match &mut *mode {
            Mode::Idle => return Err(commands::NOT_CONNECTED),
            Mode::Sim(sim) => {
                let frame = sim.frame(now_ms());
                let action = pick(Some(&frame), &sim::offered()).ok_or(commands::MISSING)?;
                let done = actions::explain(sim.trigger(action.as_ref()));
                let aboard = sim.aboard;
                let view = mode.snapshot().view;
                return done.map_err(|e| match actions::precise(e, action.as_ref(), &view) {
                    actions::NOT_PILOTING if !aboard => SIM_ON_FOOT,
                    reply => reply,
                });
            }
            Mode::Game { rx, .. } => {
                let link = rx.channel.borrow().clone().ok_or(commands::NOT_CONNECTED)?;
                let action = pick(rx.frames.borrow().as_ref(), &offered(rx)).ok_or(commands::MISSING)?;
                (link, action)
            }
        }
    };
    let status = sc_telemetry_client::trigger_game_action(&link, action.as_ref(), None)
        .await
        .map_err(|_| commands::NO_ANSWER)?;
    memory::trace(&format!("Envoyé au jeu : {} · réponse : {status:?}", action.as_ref()));
    actions::explain(status).map_err(|e| {
        let view = app.0.lock().unwrap().snapshot().view;
        actions::precise(e, action.as_ref(), &view)
    })
}

fn outcome(done: Result<&'static str, &'static str>) -> String {
    done.map_or_else(|e| format!("refusé, {e}"), |_| "accepté".into())
}

#[tauri::command]
async fn press(app: State<'_, App>, id: String) -> Result<&'static str, String> {
    let done = send(&app, |frame, offered| actions::resolve(&id, frame, offered)).await;
    memory::log(&format!("Bouton : {id} · Jeu : {}", outcome(done)));
    done.map_err(Into::into)
}

#[tauri::command]
fn emotes(app: State<'_, App>) -> Vec<String> {
    match &*app.0.lock().unwrap() {
        Mode::Idle => Vec::new(),
        Mode::Sim(_) => actions::emotes(&sim::offered()),
        Mode::Game { rx, .. } => actions::emotes(&offered(rx)),
    }
}

/// Seule une emote annoncée par le jeu peut partir d'ici.
#[tauri::command]
async fn emote(app: State<'_, App>, name: String) -> Result<&'static str, String> {
    let done = send(&app, |_, offered| actions::emotes(offered).into_iter().find(|e| *e == name)).await;
    memory::log(&format!("Bouton : {name} · Jeu : {}", outcome(done)));
    done.map_err(Into::into)
}

/// Ce qui attend un « oui » ou un « confirme ».
#[derive(Clone, Copy, PartialEq)]
enum Wait {
    /// Une action risquée.
    Agree,
    /// Un ordre mal entendu : est-ce bien celui-là ?
    Meant,
}

#[derive(Default)]
struct Talk {
    pending: Option<(&'static commands::Command, Instant, Wait)>,
    chat: brain::Chat,
    /// Pour varier les petites phrases.
    turn: usize,
    /// La dernière demande de commerce, pour comprendre « et dans Stanton ? » ou « quinze ».
    deal: Option<(trade::Ask, Instant)>,
    /// Une question de prix dont le nom n'a pas été compris : le joueur peut redire juste le nom.
    unnamed: Option<(trade::Side, Instant)>,
    /// Les étapes de la réponse, pour le journal.
    trace: Vec<String>,
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

const PATIENCE: Duration = Duration::from_secs(20);
/// Le temps laissé au vaisseau pour changer de mode de vol.
const SWITCH: Duration = Duration::from_secs(3);

fn seconds(since: Instant) -> String {
    format!("{:.1} s", since.elapsed().as_secs_f32()).replace('.', ",")
}

impl Talk {
    /// Répond à un son : une commande si c'en est une, sinon la discussion.
    async fn listen(&mut self, app: &App, wav: Vec<u8>, guess: Option<Heard>) -> Spoken {
        // Sans Whisper, l'ordre part tout de suite avec ce que Windows a compris.
        if !whisper_on() {
            return match guess {
                Some(heard) => self.reply(app, heard).await,
                None => {
                    self.trace.push("Compris : rien".into());
                    failed(String::new(), NOT_LISTED.into())
                }
            };
        }
        let start = Instant::now();
        let text = blocking(move || brain::transcribe(&wav)).await;
        self.trace.push(format!("Écoute : {}", seconds(start)));
        match text {
            Ok(Some(text)) => self.answer(app, text, guess).await,
            Ok(None) => failed(String::new(), "Je n'ai pas bien entendu. Tu peux répéter ?".into()),
            // Sans Whisper, la reconnaissance de Windows suffit pour les commandes.
            Err(e) => match guess {
                Some(heard) => self.reply(app, heard).await,
                None => failed(String::new(), e),
            },
        }
    }

    /// Une phrase écrite : souvenir, ordre, puis discussion. `guess` est l'avis de Windows.
    async fn answer(&mut self, app: &App, text: String, guess: Option<Heard>) -> Spoken {
        if let Some(fact) = commands::to_remember(&text) {
            let reply = remember(&fact);
            self.trace.push("Compris : à retenir".into());
            return Spoken { heard: text, reply, mood: "contente" };
        }
        if let Some(spoken) = self.trade(app, &text, &guess).await {
            return spoken;
        }
        let waiting = self.pending.is_some_and(|(_, until, _)| Instant::now() < until);
        // Un simple « oui » sans rien à confirmer fait partie de la discussion.
        if let Some(command) = commands::spoken(&text).filter(|c| c.kind != Kind::Confirm || waiting || !commands::plain(&text).ends_with("oui")) {
            return self.reply(app, Heard { id: command.id.into(), text }).await;
        }
        // Windows et Whisper écoutent chacun de leur côté : s'ils se rejoignent, l'ordre est sûr.
        let hint = guess.as_ref().and_then(|g| commands::find(&g.id)).filter(|c| matches!(c.kind, Kind::Act(_) | Kind::Risky(_) | Kind::Press(_)));
        let agree = hint.map_or(0., |c| commands::resembles(&text, c));
        // Une question mal écrite, mais reconnue par Windows : les vraies données valent mieux qu'une invention.
        if let Some(question) = guess.as_ref().and_then(|g| commands::find(&g.id)).filter(|c| matches!(c.kind, Kind::Ask(_))) {
            if commands::resembles(&text.replace('?', ""), question) >= 0.45 {
                return self.reply(app, Heard { id: question.id.into(), text }).await;
            }
        }
        // Un sujet connu, mais sans action, ou deux ordres d'un coup : Trix le dit, et n'envoie rien.
        let clear = match lingo::understand(&text) {
            Some(Meaning::Unable) => Some(("sans action connue", commands::UNABLE)),
            Some(Meaning::Several) => Some(("plusieurs ordres", commands::SEVERAL)),
            _ => None,
        };
        if let Some((why, reply)) = clear {
            self.trace.push(format!("Compris : {why}"));
            return failed(text, reply.into());
        }
        match commands::near(&text) {
            Some(Near::Maybe(command)) if hint.is_some_and(|c| c.id == command.id) => return self.reply(app, Heard { id: command.id.into(), text }).await,
            Some(Near::Sure(command)) => return self.reply(app, Heard { id: command.id.into(), text }).await,
            Some(Near::Maybe(command)) => return self.ask(command, text),
            None => {}
        }
        // Windows a peut-être reconnu un ordre que Whisper a mal écrit : on demande.
        if let Some(command) = hint.filter(|_| agree >= 0.45 || commands::unknown_order(&text)) {
            return self.ask(command, text);
        }
        if commands::unknown_order(&text) {
            self.trace.push("Compris : ordre inconnu".into());
            return failed(text, commands::UNKNOWN_ORDER.into());
        }
        // Ce que Trix sait déjà n'attend pas l'IA : c'est immédiat, et exact.
        let known = match lingo::question(&text) {
            Some(Question::State(info)) => Some(commands::answer(info, &app.0.lock().unwrap().snapshot().view)),
            Some(Question::Ammo) => Some(commands::NO_AMMO.into()),
            Some(Question::Shop) => Some(commands::NO_SHOP.into()),
            None => lingo::small_talk(&text, self.turn).map(Into::into),
        };
        if let Some(reply) = known {
            self.turn += 1;
            self.trace.push("Compris : réponse directe".into());
            if CHAT.load(Ordering::SeqCst) {
                self.note(&text, &reply);
            }
            return Spoken { heard: text, reply, mood: "contente" };
        }
        if !CHAT.load(Ordering::SeqCst) {
            self.trace.push("Compris : aucun ordre".into());
            return failed(text, NO_ORDER.into());
        }
        let start = Instant::now();
        let reply = self.chat(app, &text).await;
        self.trace.push(format!("Discussion : {}", seconds(start)));
        match reply {
            Ok(reply) => Spoken { heard: text, reply, mood: "contente" },
            Err(e) => failed(text, e),
        }
    }

    /// Les prix, la soute et la sécurité des lieux : des réponses exactes, sans IA.
    async fn trade(&mut self, app: &App, text: &str, guess: &Option<Heard>) -> Option<Spoken> {
        let view = app.0.lock().unwrap().snapshot().view;
        // Whisper écrit parfois mal un nom ou un nombre que Windows, lui, a reconnu dans sa liste.
        let windows = guess.as_ref().filter(|g| g.id == listen::PRICES).and_then(|g| trade::ask(&g.text));
        let deal = self.deal.take().filter(|(_, at)| at.elapsed() < Duration::from_secs(120)).map(|(deal, _)| deal);
        // Sans marchandise citée, on parle de celle d'avant ; sinon, de la soute.
        let asked = trade::merge(trade::ask(text), windows).filter(|a| *a != trade::Ask::Hold || !matches!(deal, Some(trade::Ask::Good(..))) || trade::next(deal.clone().unwrap(), text).is_none());
        let lost = self.unnamed.take().filter(|(_, at)| at.elapsed() < Duration::from_secs(60)).map(|(side, _)| side);
        let question = asked.or_else(|| deal.and_then(|deal| trade::next(deal, text))).or_else(|| lost.and_then(|side| trade::named(text, side)));
        if question.is_none() {
            self.unnamed = trade::unnamed(text).map(|side| (side, Instant::now()));
        }
        let reply = if let Some(question) = question {
            let wanted = trade::wanted(text);
            self.trace.push(format!("Compris : commerce, {question:?}, {wanted:?}"));
            self.deal = Some((question.clone(), Instant::now()));
            let start = Instant::now();
            let reply = blocking(move || Ok(market::ask(question, &wanted, &view))).await.unwrap_or_else(|e| e);
            self.trace.push(format!("Prix : {}", seconds(start)));
            reply
        } else {
            let reply = trade::safety(text, &view)?;
            self.trace.push("Compris : sécurité du lieu".into());
            reply
        };
        if CHAT.load(Ordering::SeqCst) {
            self.note(text, &reply);
        }
        Some(Spoken { heard: text.to_owned(), reply, mood: "contente" })
    }

    fn ask(&mut self, command: &'static commands::Command, text: String) -> Spoken {
        self.pending = Some((command, Instant::now() + PATIENCE, Wait::Meant));
        self.trace.push(format!("Compris : peut-être « {} »", command.phrases[0]));
        failed(text, format!("Tu veux dire « {} » ? Réponds oui ou non.", command.phrases[0]))
    }

    /// Exécute une commande reconnue. Aux questions, Trix répond avec les données du jeu, sans IA : c'est immédiat et exact.
    async fn reply(&mut self, app: &App, heard: Heard) -> Spoken {
        if heard.id == listen::PRICES {
            let text = heard.text.clone();
            return match self.trade(app, &text, &None).await {
                Some(spoken) => spoken,
                None => failed(text, NOT_HEARD.into()),
            };
        }
        let (reply, mood) = self.hear(app, &heard).await.unwrap_or_default();
        if CHAT.load(Ordering::SeqCst) {
            self.note(&heard.text, &reply);
        }
        Spoken { heard: heard.text, reply, mood }
    }

    fn note(&mut self, said: &str, reply: &str) {
        if FORGET.swap(false, Ordering::SeqCst) {
            self.chat.forget();
        }
        self.chat.remember(said, reply);
    }

    async fn chat(&mut self, app: &App, said: &str) -> Result<String, String> {
        if FORGET.swap(false, Ordering::SeqCst) {
            self.chat.forget();
        }
        let (view, simulated) = {
            let mut mode = app.0.lock().unwrap();
            (mode.snapshot().view, matches!(*mode, Mode::Sim(_)))
        };
        let request = self.chat.request(&view, simulated, said);
        let reply = blocking(move || brain::think(request)).await?;
        // Aucun ordre n'est parti : l'IA ne doit pas dire le contraire.
        let honest = lingo::honest(&reply);
        if honest.as_ref() != Some(&reply) {
            self.trace.push(format!("Corrigé, l'IA disait : « {reply} »"));
        }
        let reply = honest.unwrap_or_else(|| commands::ONLY_TALK.into());
        self.note(said, &reply);
        Ok(reply)
    }

    async fn hear(&mut self, app: &App, heard: &Heard) -> Option<(String, &'static str)> {
        let now = Instant::now();
        let mut command = commands::find(&heard.id)?;
        let pending = self.pending.take().filter(|(_, until, _)| now < *until);
        self.trace.push(format!("Compris : « {} »", command.phrases[0]));
        if let (Kind::Confirm, Some((meant, _, wait))) = (command.kind, pending) {
            if wait == Wait::Agree {
                return Some(self.act(app, meant).await);
            }
            command = meant; // « Oui, c'est bien cet ordre » : une action risquée demandera encore un accord.
        }
        Some(match command.kind {
            Kind::Wake => (command.reply.to_owned(), "reflechit"),
            Kind::Cancel => (command.reply.to_owned(), "normal"),
            Kind::Confirm => (commands::NOTHING.to_owned(), "clin"),
            Kind::Risky(_) => {
                self.pending = Some((command, now + PATIENCE, Wait::Agree));
                (commands::SURE.to_owned(), "clin")
            }
            Kind::Act(_) | Kind::Press(_) => self.act(app, command).await,
            Kind::Ask(info) => {
                let view = app.0.lock().unwrap().snapshot().view;
                (commands::answer(info, &view), "normal")
            }
        })
    }

    async fn act(&mut self, app: &App, command: &'static commands::Command) -> (String, &'static str) {
        let before = flight_mode(app);
        // « Déjà fait » vaut mieux qu'un ordre pour rien.
        let target = match command.id {
            "nav" => "NAV",
            "scm" => "SCM",
            "flight_mode" if before == "NAV" => "SCM",
            "flight_mode" if !before.is_empty() => "NAV",
            _ => "",
        };
        if !target.is_empty() && before == target {
            return (format!("Tu es déjà en {}.", if target == "NAV" { "navigation" } else { "mode combat" }), "normal");
        }
        // Une seule touche lance et coupe le quantum : on regarde où il en est, pour ne jamais faire l'inverse.
        let traveling = app.0.lock().unwrap().read().view.ship.is_some_and(|s| s.traveling);
        match command.id {
            "quantum_on" if traveling => return (commands::JUMPING.into(), "normal"),
            "quantum_off" if !traveling => return (commands::NO_JUMP.into(), "normal"),
            _ => {}
        }
        let done = match command.kind {
            Kind::Act(names) | Kind::Risky(names) => {
                send(app, |_, offered| names.iter().copied().find(|n| offered.iter().any(|o| o == n))).await
            }
            Kind::Press(id) => send(app, |frame, offered| actions::resolve(id, frame, offered)).await,
            _ => return (String::new(), "normal"),
        };
        self.trace.push(format!("Jeu : {}", outcome(done)));
        if let Err(e) = done {
            return (e.to_owned(), "clin");
        }
        if target.is_empty() || before.is_empty() {
            return (command.reply.to_owned(), "contente");
        }
        // Trix ne dit que c'est fait que si le vaisseau a vraiment changé de mode.
        let start = Instant::now();
        while flight_mode(app) != target {
            if start.elapsed() > SWITCH {
                self.trace.push("Vérifié : pas encore changé".into());
                return (commands::STILL.to_owned(), "clin");
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        self.trace.push(format!("Vérifié : {target} en {}", seconds(start)));
        let reply = commands::find(if target == "NAV" { "nav" } else { "scm" }).map_or(command.reply, |c| c.reply);
        (reply.to_owned(), "contente")
    }
}

fn failed(heard: String, reply: String) -> Spoken {
    Spoken { heard, reply, mood: "clin" }
}

fn flight_mode(app: &App) -> &'static str {
    app.0.lock().unwrap().read().view.ship.map_or("", |s| s.flight_mode)
}

fn remember(fact: &str) -> String {
    use memory::Kept;
    let Some(home) = memory::home() else { return "Je n'ai pas de dossier pour l'écrire.".into() };
    match memory::keep(home, fact) {
        Ok(Kept::Yes) => "C'est noté, je m'en souviendrai.".into(),
        Ok(Kept::Already) => "Je le savais déjà.".into(),
        Ok(Kept::Full) => format!("Ma mémoire est pleine, avec {} souvenirs. Ouvre-la dans Réglages pour en retirer.", memory::FACTS),
        Ok(Kept::TooLong) => "C'est trop long pour moi. Dis-le en une phrase courte ?".into(),
        Err(_) => "Je n'ai pas réussi à l'écrire.".into(),
    }
}

/// Bouton à l'écran : appuyé ou relâché.
#[tauri::command]
fn hold(mic: State<'_, Arc<Mic>>, down: bool) {
    mic.hold(down);
}

#[tauri::command]
fn bind(keys: State<'_, Keys>, bindings: Vec<Binding>) {
    keys.bind(bindings);
}

/// Attend le prochain bouton appuyé, au plus 15 secondes.
#[tauri::command]
async fn learn(keys: State<'_, Keys>) -> Result<Option<Binding>, ()> {
    let next = keys.learn();
    Ok(tokio::time::timeout(Duration::from_secs(15), next).await.ok().and_then(Result::ok).flatten())
}

#[derive(Serialize, Clone)]
struct EarState {
    /// « opening », « ready », « level », « closed » ou « thinking ».
    step: &'static str,
    level: f32,
    problem: Option<String>,
}

enum Said {
    Command(Heard, Instant),
    /// Le son, la phrase la plus proche, le numéro de l'appui et l'instant du relâchement.
    Speech(Vec<u8>, Option<Heard>, u64, Instant),
}

/// Ouvre les oreilles de Trix et le raccourci.
fn listen_up(handle: &tauri::AppHandle) {
    let (tx, mut rx) = mpsc::unbounded_channel::<Said>();
    let ui = handle.clone();
    // Un nouvel appui remplace la réponse en préparation.
    let turn = Arc::new(AtomicU64::new(0));
    let current = turn.clone();
    let mic = Arc::new(Mic::new(whisper_on, move |ear| {
        let (step, level, problem) = match ear {
            Ear::Heard(heard) => {
                let _ = tx.send(Said::Command(heard, Instant::now()));
                return;
            }
            Ear::Speech(wav, guess, released) => {
                let _ = tx.send(Said::Speech(wav, guess, turn.load(Ordering::SeqCst), released));
                ("thinking", 0., None)
            }
            Ear::Opening => {
                turn.fetch_add(1, Ordering::SeqCst);
                tts::wake();
                // Si l'IA s'est arrêtée, elle redémarre pendant que le joueur parle.
                if CHAT.load(Ordering::SeqCst) {
                    std::thread::spawn(|| motors::MIND.address());
                }
                ("opening", 0., None)
            }
            Ear::Ready => ("ready", 0., None),
            Ear::Level(level) => ("level", level, None),
            Ear::Closed(problem) => {
                if let Some(p) = &problem {
                    memory::log(&format!("Micro : {p}"));
                }
                ("closed", 0., problem)
            }
        };
        let _ = ui.emit("ear", EarState { step, level, problem });
    }));
    handle.manage(mic.clone());
    handle.manage(Keys::new(move |down| mic.hold(down)));

    let handle = handle.clone();
    tauri::async_runtime::spawn(async move {
        let mut talk = Talk { chat: brain::Chat::resume(), ..Talk::default() };
        while let Some(said) = rx.recv().await {
            let app = handle.state::<App>();
            talk.trace.clear();
            let spoken = match said {
                Said::Command(heard, at) => (talk.reply(&app, heard).await, at),
                Said::Speech(wav, guess, turn, at) => {
                    let spoken = talk.listen(&app, wav, guess).await;
                    if turn != current.load(Ordering::SeqCst) {
                        memory::log(&format!("Entendu : « {} » · Réponse abandonnée, tu as reparlé", spoken.heard));
                        continue;
                    }
                    (spoken, at)
                }
            };
            let (spoken, at) = spoken;
            let seconds = format!("{:.1}", at.elapsed().as_secs_f32()).replace('.', ",");
            let steps: String = talk.trace.iter().map(|t| format!(" · {t}")).collect();
            memory::log(&format!("Entendu : « {} »{steps} · Réponse : « {} » · {seconds} s", spoken.heard, spoken.reply));
            let _ = handle.emit("spoken", spoken);
        }
    });
}

#[tauri::command]
async fn voices(engine: Engine, voice: Option<String>) -> Result<Vec<Voice>, String> {
    tauri::async_runtime::spawn_blocking(move || speak::voices(engine, voice, eleven_key().as_deref()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn speak(
    state: State<'_, Voices>,
    engine: Engine,
    voice: String,
    text: String,
) -> Result<tauri::ipc::Response, String> {
    let key = (engine, voice.clone(), text.clone());
    if let Some(audio) = state.cache.lock().unwrap().get(&key) {
        return Ok(tauri::ipc::Response::new(audio.clone()));
    }
    let fixed = commands::is_fixed(&text);
    let (start, said) = (Instant::now(), format!("{} « {voice} », {} lettres", if engine == Engine::Trix { "Trix".into() } else { format!("{engine:?}") }, text.chars().count()));
    let audio = tauri::async_runtime::spawn_blocking(move || {
        let secret = (engine == Engine::Elevenlabs).then(eleven_key).flatten();
        speak::say(engine, &voice, &text, secret.as_deref())
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    *VOICE.lock().unwrap() = Some((engine, audio.as_ref().map(drop).map_err(Clone::clone)));
    memory::trace(&format!("Voix : {said}, {}{}", seconds(start), audio.as_ref().err().map(|e| format!(" · Erreur : {e}")).unwrap_or_default()));
    let audio = audio?;
    if fixed {
        state.cache.lock().unwrap().insert(key, audio.clone());
    }
    Ok(tauri::ipc::Response::new(audio))
}

#[tauri::command]
fn save_eleven_key(key: String) -> Result<(), String> {
    let key = key.trim();
    memory::hide(key);
    if key.is_empty() {
        return remove(eleven_vault()?);
    }
    if !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("Cette clé n'est pas valide.".into());
    }
    eleven_vault()?.set_password(key).map_err(|_| "Windows n'a pas pu enregistrer la clé.".into())
}

#[tauri::command]
fn has_eleven_key() -> bool {
    eleven_key().is_some()
}

#[tauri::command]
fn wipe(what: &str) -> Result<(), String> {
    memory::wipe(what)?;
    if what == "memoire" {
        FORGET.store(true, Ordering::SeqCst);
    }
    Ok(())
}

/// Une erreur ou un choix de l'interface, pour le journal technique.
#[tauri::command]
fn trace(text: String) {
    memory::trace(&format!("Interface : {}", text.chars().take(300).collect::<String>()));
}

#[tauri::command]
fn in_development() -> bool {
    memory::DEVELOPMENT
}

/// Ouvre l'aide, les licences, la mémoire ou le journal. L'interface choisit parmi des cibles fixes, jamais une adresse libre.
#[tauri::command]
fn open(what: &str) -> Result<(), String> {
    let target = match what {
        "discord" => "https://discord.gg/9xQUyYUkmh".into(),
        "licences" => std::env::current_exe()
            .ok()
            .and_then(|exe| exe.ancestors().skip(1).take(4).map(|p| p.join("licences")).find(|p| p.is_dir()))
            .ok_or("Le dossier « licences » manque.")?
            .into_os_string(),
        "memoire" => memory::home().ok_or("Le dossier de Trix manque.")?.into(),
        "journal" => memory::journal().filter(|p| p.is_file()).ok_or("Le journal est encore vide.")?.into_os_string(),
        "technique" => memory::technical().filter(|p| p.is_file()).ok_or("Le journal est encore vide.")?.into_os_string(),
        _ => return Err("Inconnu.".into()),
    };
    std::process::Command::new("explorer").arg::<std::ffi::OsString>(target).spawn().map(drop).map_err(|e| e.to_string())
}

/// Ce qu'il reste à télécharger au premier lancement, en octets.
#[tauri::command]
fn models_missing(pack: setup::Pack) -> u64 {
    setup::missing(pack)
}

/// Allume ou éteint la discussion. L'éteindre arrête l'IA et Whisper, et rend toute leur mémoire.
#[tauri::command]
async fn discuss(on: bool) -> Result<(), String> {
    let free = motors::free_memory();
    if on && free < CHAT_NEEDS {
        return Err(format!("Il reste {} Go de mémoire libre, et la discussion en demande 2,5. Ferme un programme, puis réessaie.", format!("{:.1}", free as f64 / 1e9).replace('.', ",")));
    }
    CHAT.store(on, Ordering::SeqCst);
    blocking(move || {
        if on {
            let ears = std::thread::spawn(|| motors::EARS.address().map(drop));
            let mind = motors::MIND.address().map(drop);
            let ready = ears.join().map_err(|_| "L'écoute n'a pas démarré.".to_owned()).and_then(|r| r).and(mind);
            if ready.is_err() {
                CHAT.store(false, Ordering::SeqCst);
            } else if CHAT.load(Ordering::SeqCst) {
                brain::warm_up();
            }
            ready?;
        }
        if !CHAT.load(Ordering::SeqCst) {
            motors::MIND.stop();
        }
        if !whisper_on() {
            motors::EARS.stop();
        }
        Ok(())
    })
    .await
}

/// Allume ou éteint l'écoute fine des ordres. Si la discussion est allumée, Whisper sert déjà.
#[tauri::command]
async fn fine_ear(on: bool) -> Result<(), String> {
    let free = motors::free_memory();
    if on && !whisper_on() && free < FINE_NEEDS {
        return Err(format!("Il reste {} Go de mémoire libre, et l'écoute fine en demande 1,5. J'écoute avec Windows en attendant.", format!("{:.1}", free as f64 / 1e9).replace('.', ",")));
    }
    blocking(move || {
        if on {
            motors::EARS.address()?;
        }
        FINE.store(on, Ordering::SeqCst);
        if !whisper_on() {
            motors::EARS.stop();
        }
        Ok(())
    })
    .await
}

#[tauri::command]
fn models_download(app: tauri::AppHandle, pack: setup::Pack) {
    std::thread::spawn(move || setup::download(&app, pack));
}

#[tauri::command]
async fn update_check() -> Result<Option<update::Update>, String> {
    blocking(|| {
        let found = update::check();
        *GITHUB.lock().unwrap() = Some(found.as_ref().map(drop).map_err(Clone::clone));
        found
    })
    .await
}

/// Le dernier essai de GitHub et de la voix, pour le panneau d'état.
static GITHUB: Mutex<Option<Result<(), String>>> = Mutex::new(None);
static VOICE: Mutex<Option<(Engine, Result<(), String>)>> = Mutex::new(None);

#[derive(Serialize)]
struct Service {
    name: &'static str,
    /// « ok », « off » (éteint ou pas encore essayé, c'est normal) ou « bad ».
    state: &'static str,
    note: String,
}

/// L'état de chaque service. `check` interroge vraiment UEX et GitHub : seulement sur un clic.
#[tauri::command]
async fn services(app: State<'_, App>, check: bool) -> Result<Vec<Service>, String> {
    let problem = app.0.lock().unwrap().problem();
    blocking(move || {
        if check {
            std::thread::scope(|s| {
                s.spawn(market::ping);
                s.spawn(|| *GITHUB.lock().unwrap() = Some(update::check().map(drop)));
            });
        }
        let service = |name, (state, note): (&'static str, String)| Service { name, state, note };
        let tried = |last: Option<Result<(), String>>, fine: &str, never: &str| match last {
            Some(Ok(())) => ("ok", fine.to_owned()),
            Some(Err(e)) => ("bad", e),
            None => ("off", never.to_owned()),
        };
        let motor = |on: bool, alive: Option<bool>, fine: &str, off: &str| match (on, alive) {
            (true, Some(true)) => ("ok", fine.to_owned()),
            (true, Some(false)) => ("bad", "Le moteur s'est arrêté. Éteins puis rallume cette option.".into()),
            (true, None) => ("off", "Le moteur démarre à la première phrase.".into()),
            _ => ("off", off.to_owned()),
        };
        let voice = VOICE.lock().unwrap().clone();
        let online = matches!(voice, Some((Engine::Elevenlabs, _)));
        let mut list = vec![
            service("Voix", tried(voice.map(|v| v.1), if online { "ElevenLabs répond." } else { "Sur ton PC." }, "Pas encore utilisée.")),
            service("Écoute fine", motor(whisper_on(), motors::EARS.alive(), "Whisper, sur ton PC.", "Éteinte. Windows écoute tes ordres.")),
            service("Discussion", motor(CHAT.load(Ordering::SeqCst), motors::MIND.alive(), "IA sur ton PC.", "Éteinte.")),
            service("Prix UEX", match market::last() {
                Some((at, None)) => ("ok", format!("Répond. Dernier échange il y a {} min.", at.elapsed().as_secs() / 60)),
                Some((_, Some(e))) => ("bad", e),
                None => ("off", "Pas encore demandés.".into()),
            }),
            service("Mises à jour", tried(GITHUB.lock().unwrap().clone(), "GitHub répond.", "Pas encore vérifiées.")),
        ];
        if let Some(problem) = problem {
            list.insert(0, service("Détail du jeu", ("bad", problem)));
        }
        Ok(list)
    })
    .await
}

#[tauri::command]
async fn update_install(app: tauri::AppHandle) -> Result<(), String> {
    blocking(move || update::install(&app)).await
}

/// L'onglet Commerce. `hold` remplace ce qu'on transporte ; sans lui, on relit seulement.
#[tauri::command]
async fn board(app: State<'_, App>, hold: Option<Vec<trade::Load>>) -> Result<market::Board, String> {
    let view = app.0.lock().unwrap().snapshot().view;
    blocking(move || {
        if let Some(hold) = hold {
            market::set_hold(hold);
        }
        market::board(&view)
    })
    .await
}

/// Un exemple de phrase par commande, pour l'aide.
#[tauri::command]
fn phrases() -> Vec<&'static str> {
    COMMANDS.iter().filter(|c| c.kind != Kind::Wake).map(|c| c.phrases[0]).chain(["où vendre du titane", "où acheter du titane", "je transporte du titane", "où vendre ma cargaison"]).collect()
}

const CLOSED: &str = "Trix se ferme";

fn main() {
    tauri::Builder::default()
        .manage(App(Mutex::new(Mode::Idle)))
        .manage(Voices::default())
        .invoke_handler(tauri::generate_handler![
            connect, forget, simulate, sim_board, press, emotes, emote, hold, bind, learn, voices, speak,
            save_eleven_key, has_eleven_key, phrases, models_missing, models_download, discuss, fine_ear, board, services, trace, in_development, open, wipe, update_check, update_install
        ])
        .setup(|app| {
            if let Ok(folder) = app.path().app_data_dir() {
                memory::settle_in(folder);
            }
            if memory::last_line().is_some_and(|l| !l.ends_with(CLOSED)) {
                memory::trace("La dernière fois, Trix ne s'est pas fermée normalement");
            }
            memory::log(concat!("Trix ", env!("CARGO_PKG_VERSION"), " démarre"));
            memory::trace(&format!("PC : {} cœurs, mémoire libre {:.1} Go", std::thread::available_parallelism().map_or(0, |n| n.get()), motors::free_memory() as f64 / 1e9));
            let usual = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |crash| {
                memory::trace(&format!("PLANTAGE : {crash}"));
                usual(crash);
            }));
            listen_up(app.handle());
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<App>();
                let saved = vault().ok().and_then(|v| v.get_password().ok());
                if let Some(phrase) = &saved {
                    memory::hide(phrase);
                }
                if let Some(Ok(Some(phrase))) = saved.map(|p| Passphrase::parse(&p)) {
                    dial(&state, phrase);
                }
                let mut tick = tokio::time::interval(TICK);
                let (mut trail, mut lost, mut checked) = (Trail::default(), None, Instant::now());
                loop {
                    tick.tick().await;
                    let snapshot = state.0.lock().unwrap().snapshot();
                    tts::rest(snapshot.view.piloting);
                    let fresh = std::mem::take(&mut WATCH.lock().unwrap().fresh);
                    for (alert, why) in fresh {
                        memory::log(&format!("Alerte {} : {} (raison : {why})", alert.level, alert.text));
                        memory::trace(&format!("État : {}", trace::numbers(&snapshot.view)));
                    }
                    if let Some(change) = trail.step(snapshot.link, &snapshot.view) {
                        memory::trace(&format!("Jeu : {change}"));
                    }
                    let problem = state.0.lock().unwrap().problem();
                    if problem.is_some() && problem != lost {
                        memory::trace(&format!("Connexion : {}", problem.as_deref().unwrap_or_default()));
                        lost = problem;
                    } else if snapshot.link == "connected" {
                        lost = None;
                    }
                    if checked.elapsed() > Duration::from_secs(300) {
                        checked = Instant::now();
                        memory::trace(&format!("Mémoire libre : {:.1} Go · {}", motors::free_memory() as f64 / 1e9, trace::numbers(&snapshot.view)));
                    }
                    let _ = handle.emit("snapshot", snapshot);
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("impossible de démarrer l'application")
        .run(|_, event| {
            if let tauri::RunEvent::Exit = event {
                memory::trace(CLOSED);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(id: &str) -> Heard {
        Heard { id: id.into(), text: String::new() }
    }

    fn app() -> App {
        App(Mutex::new(Mode::Sim(Sim::new(0))))
    }

    #[tokio::test]
    async fn une_demande_suffit() {
        let (app, mut talk) = (app(), Talk::default());
        assert_eq!(talk.hear(&app, &heard("gear_down")).await.unwrap().0, "Je sors le train.");
        assert_eq!(talk.hear(&app, &heard("wake")).await.unwrap().0, "Oui ?");
    }

    #[tokio::test]
    async fn nova_explique_un_refus() {
        let (app, mut talk) = (app(), Talk::default());
        assert_eq!(talk.hear(&app, &heard("quantum_on")).await.unwrap().0, actions::NEEDS_NAV);
        if let Mode::Sim(sim) = &mut *app.0.lock().unwrap() {
            sim.aboard = false;
        }
        assert_eq!(talk.hear(&app, &heard("gear_down")).await.unwrap().0, SIM_ON_FOOT);
        assert_eq!(talk.hear(&app, &heard("torch")).await.unwrap().1, "contente");
    }

    #[tokio::test]
    async fn une_action_risquee_attend_confirme() {
        let (app, mut talk) = (app(), Talk::default());
        assert_eq!(talk.hear(&app, &heard("eject")).await.unwrap().0, commands::SURE);
        talk.hear(&app, &heard("cancel")).await.unwrap();
        assert_eq!(talk.hear(&app, &heard("confirm")).await.unwrap().0, commands::NOTHING);
        talk.hear(&app, &heard("eject")).await.unwrap();
        assert_eq!(talk.hear(&app, &heard("confirm")).await.unwrap().0, "Éjection.");
    }

    #[tokio::test]
    async fn le_mode_de_vol_change_vraiment() {
        let (app, mut talk) = (app(), Talk::default());
        assert_eq!(talk.answer(&app, "Change le mode de vol.".into(), None).await.reply, "Je passe en navigation.");
        assert_eq!(flight_mode(&app), "NAV");
        assert_eq!(talk.answer(&app, "Passe en navigation.".into(), None).await.reply, "Tu es déjà en navigation.");
        assert_eq!(talk.answer(&app, "Change le mode de vol.".into(), None).await.reply, "Je passe en mode combat.");
        assert_eq!(flight_mode(&app), "SCM");
    }

    /// Une seule touche lance et coupe le quantum : l'ordre ne doit jamais faire l'inverse.
    #[tokio::test]
    async fn le_quantum_ne_fait_jamais_l_inverse() {
        let (app, mut talk) = (app(), Talk::default());
        for (said, expected) in [
            ("Coupe le quantum.", commands::NO_JUMP), ("Active le canton.", actions::NEEDS_NAV), ("Passe en nav.", "Je passe en navigation."), ("Passe en quantum.", "J'engage le quantum."),
            ("Lance le quantum.", commands::JUMPING), ("Annule le saut.", "Je coupe le quantum."), ("Arrête le saut.", commands::NO_JUMP),
        ] {
            assert_eq!(talk.answer(&app, said.into(), None).await.reply, expected, "{said}");
        }
    }

    /// Sans attendre l'IA, et sans jamais dire « c'est fait » pour rien.
    #[tokio::test]
    async fn nova_repond_seule_quand_elle_sait() {
        let (app, mut talk) = (app(), Talk::default());
        for (said, expected) in [
            ("Éteint le moteur.", "Je coupe les propulseurs."), ("Appelle la TC.", "Je contacte la tour."), ("Largue les leurres.", commands::UNABLE), ("Coupe les moteurs et les boucliers.", commands::SEVERAL),
            ("Il y a une boutique dans la station ?", commands::NO_SHOP), ("Il me reste combien de missiles ?", commands::NO_AMMO),
        ] {
            assert_eq!(talk.answer(&app, said.into(), None).await.reply, expected, "{said}");
        }
        assert!(commands::is_fixed(&talk.answer(&app, "Merci Trix !".into(), None).await.reply));
    }

    #[tokio::test]
    async fn nova_demande_quand_elle_hesite() {
        let (app, mut talk) = (app(), Talk::default());
        let guess = || Some(heard("op_scan"));
        let asked = talk.answer(&app, "Passe au truc des radars bizarres.".into(), guess()).await.reply;
        assert!(asked.contains("Tu veux dire « mode scan »"), "{asked}");
        assert_eq!(talk.answer(&app, "Oui.".into(), None).await.reply, "Je passe en mode scan.");
        // Un ordre risqué mal entendu demande encore un accord.
        assert_eq!(talk.answer(&app, "Largue la cartaison.".into(), Some(heard("jettison"))).await.reply, commands::SURE);
        talk.answer(&app, "Annule.".into(), None).await;
        let contract = COMMANDS.iter().find(|c| c.phrases.contains(&"où en est mon contrat")).unwrap();
        let told = talk.answer(&app, "Ou en aimant contrats.".into(), Some(heard(contract.id))).await;
        assert_eq!(told.reply, commands::answer(commands::Info::Contract, &app.0.lock().unwrap().read().view));
        assert_eq!(talk.answer(&app, "Allume tout ce bazar rouge.".into(), None).await.reply, commands::UNKNOWN_ORDER);
    }

    #[tokio::test]
    async fn sans_discussion_l_ordre_part_sans_attendre() {
        let (app, mut talk) = (app(), Talk::default());
        let start = Instant::now();
        assert_eq!(talk.listen(&app, Vec::new(), Some(heard("lights_off"))).await.reply, "J'éteins les feux.");
        assert_eq!(talk.listen(&app, Vec::new(), None).await.reply, NOT_LISTED);
        assert!(!talk.listen(&app, Vec::new(), Some(heard("ask_fuel"))).await.reply.is_empty());
        assert!(start.elapsed() < Duration::from_millis(100), "{:?}", start.elapsed());
    }

    /// Demande le dossier « moteurs » : cargo test --release discussion -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn vraie_discussion() {
        let (app, mut talk) = (App(Mutex::new(Mode::Sim(Sim::new(now_ms())))), Talk::default());
        let warm = Instant::now();
        CHAT.store(true, Ordering::SeqCst);
        brain::warm_up();
        println!("chargement IA {:?}", warm.elapsed());
        for said in [
            "Appelle l'ATC.",
            "Active le quantum.",
            "Éteins le moteur.",
            "Il y a quoi dans la station ?",
            "Salut Trix, comment tu vas aujourd'hui ?",
            "Tu peux sortir le train d'atterrissage s'il te plaît ?",
            "Tu crois que j'ai assez de carburant pour continuer ?",
            "Où en est mon contrat ?",
            "Raconte-moi une petite blague de pilote.",
            "Et tu te souviens de ma première question ?",
            "Combien coûte un Carrack en jeu ?",
            "Mes boucliers tiennent le coup ?",
            "Je m'ennuie un peu, on fait quoi ?",
            "Où est-ce que je peux acheter un bouclier ?",
        ] {
            let wav = speak::say(Engine::Trix, "douce", said, None).unwrap();
            let start = Instant::now();
            let text = blocking({ let wav = wav.clone(); move || brain::transcribe(&wav) }).await;
            let heard = start.elapsed();
            let answer = talk.listen(&app, wav, None).await;
            println!("\nDIT     {said}\nENTENDU {text:?} ({heard:?})\nNOVA    {} [{}] ({:?})", answer.reply, answer.mood, start.elapsed() - heard);
        }
    }

    /// L'écoute fine exécute les ordres sans charger l'IA : cargo test --release ecoute_fine -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn ecoute_fine_sans_ia() {
        let (app, mut talk) = (App(Mutex::new(Mode::Sim(Sim::new(now_ms())))), Talk::default());
        fine_ear(true).await.unwrap();
        for (said, order) in [("Appelle l'ATC.", true), ("Tu peux allumer les phares s'il te plaît ?", true), ("Raconte-moi une petite blague de pilote.", false)] {
            let wav = calm_start(&speak::say(Engine::Trix, "douce", said, None).unwrap());
            let start = Instant::now();
            let answer = talk.listen(&app, wav, None).await;
            println!("DIT {said} | ENTENDU {} | NOVA {} ({:?})", answer.heard, answer.reply, start.elapsed());
            assert_eq!(answer.reply != NO_ORDER, order);
        }
        assert!(!motors::MIND.running());
        fine_ear(false).await.unwrap();
        assert!(!motors::EARS.running());
    }

    /// Le nom dit puis écouté, seul et devant un ordre : cargo test --release le_nom -- --ignored --nocapture
    #[test]
    #[ignore]
    fn le_nom_est_bien_entendu() {
        for voice in ["douce", "homme", "femme-a", "homme-d"] {
            for said in ["Trix.", "Salut Trix, ça va ?", "Trix, éteins les moteurs.", "Trix, sors le train."] {
                let wav = calm_start(&speak::say(Engine::Trix, voice, said, None).unwrap());
                let text = brain::transcribe(&wav).unwrap().unwrap_or_default();
                println!("{voice:8} {said:28} -> {text:34} {:?}", commands::spoken(&text).map(|c| c.id));
            }
        }
    }

    /// Les questions de prix, dites puis écoutées : cargo test --release prix_entendus -- --ignored --nocapture
    #[test]
    #[ignore]
    fn prix_entendus() {
        for voice in ["douce", "homme"] {
            for said in ["Trix, dis-moi où vendre le Savrilium.", "Où vendre du titane ?", "Où vendre mon or ?", "Où acheter du Laranite ?", "Où vendre du Quantanium ?", "Où vendre du Bexalite ?", "Où vendre de l'Agricium ?", "Où vendre du Stileron ?",
                "Je transporte quarante SCU de titane.", "Où vendre ma cargaison ?", "On est en zone sécurisée ?", "Où vendre des fournitures médicales ?", "Ajoute aussi quinze or.", "Ajoute aussi dix SCU d'aluminium.", "Et dans Stanton, en zone sécurisée ?", "Dans quel système on est ?"] {
                let text = brain::transcribe(&calm_start(&speak::say(Engine::Trix, voice, said, None).unwrap())).unwrap().unwrap_or_default();
                println!("{voice:6} {said:40} -> {text:44} {:?} {}", (trade::ask(&text), trade::follows(&text), commands::spoken(&text).map(|c| c.id)), if trade::safety(&text, &View::default()).is_some() { "sécurité" } else { "" });
            }
        }
        motors::EARS.stop();
    }

    /// Des phrases en WAV et la grammaire, pour les faire écouter à Windows : COPILOT_SONS=dossier cargo test --release sons_pour_windows -- --ignored
    #[test]
    #[ignore]
    fn sons_pour_windows() {
        let folder = std::path::PathBuf::from(std::env::var("COPILOT_SONS").unwrap());
        std::fs::write(folder.join("prix.grxml"), trade::grammar()).unwrap();
        for voice in ["douce", "homme", "homme-a"] {
            for (i, said) in ["Trix, ajoute cinquante SCU de Savrilium dans la soute.", "Ajoute dans la soute du Savrilium.", "Trix, dis-moi où vendre le Savrilium.", "Je transporte vingt SCU de titane.", "Enlève le Savrilium de la soute.", "Où vendre ma cargaison ?", "Où acheter du titane ?", "Ajoute cent vingt SCU d'or.", "Bonjour, il fait beau aujourd'hui.", "Sors le train d'atterrissage.", "Ajoute aussi quinze or.", "Ajoute aussi dix SCU d'aluminium.", "Où est-ce que je vends le Savrilium ?", "Et dans Stanton, en zone sécurisée ?", "Où vendre mon Savrilium dans Stanton ?", "Quinze SCU."].iter().enumerate() {
                std::fs::write(folder.join(format!("{voice}-{i}.wav")), calm_start(&speak::say(Engine::Trix, voice, said, None).unwrap())).unwrap();
            }
        }
    }

    /// Un joueur appuie un peu avant de parler : 0,3 s de silence au début.
    fn calm_start(wav: &[u8]) -> Vec<u8> {
        let rate = u32::from_le_bytes(wav[24..28].try_into().unwrap());
        let sound = wav[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]));
        let all: Vec<i16> = std::iter::repeat_n(0, rate as usize * 3 / 10).chain(sound).chain(std::iter::repeat_n(0, rate as usize * 3 / 10)).collect();
        listen::wav_at(&all, rate)
    }

    /// Les ordres courts dits par trois voix, avec les vrais moteurs : cargo test --release vrais_ordres -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn vrais_ordres() {
        const SAID: [(&str, &str); 24] = [
            ("Passe en mode scan.", "op_scan"), ("Mode scan.", "op_scan"), ("Active le scanner.", "op_scan"), ("Passe en mode analyse.", "op_scan"),
            ("Change le mode de vol.", "flight_mode"), ("Passe de SCM à NAV.", "nav"), ("Mets-toi en nav.", "nav"), ("Passe en mode combat.", "scm"),
            ("Passe aux armes.", "op_guns"), ("Envoie un ping.", "ping"), ("Balaie la zone.", "ping"), ("Éteins les feux.", "lights_off"),
            ("Sors le train.", "gear_down"), ("Scanne la cible.", "scan"),
            ("Appelle l'ATC.", "atc"), ("Contacte la tour de contrôle.", "atc"), ("Active le quantum.", "quantum_on"), ("Passe en quantum.", "quantum_on"), ("Annule le saut.", "quantum_off"),
            ("Éteins le moteur.", "thrusters_off"), ("Coupe les propulseurs.", "thrusters_off"), ("Baisse les boucliers.", "shields_off"), ("Désactive les armes.", "weapons_off"), ("Range le train.", "gear_up"),
        ];
        let mut times = Vec::new();
        let mut good = 0;
        for voice in ["douce", "vive", "homme"] {
            for (said, id) in SAID {
                let wav = speak::say(Engine::Trix, voice, said, None).unwrap();
                let wav = calm_start(&wav);
                let start = Instant::now();
                let text = blocking(move || brain::transcribe(&wav)).await.unwrap().unwrap_or_default();
                times.push(start.elapsed().as_millis());
                let found = commands::spoken(&text).map(|c| (c.id, "sûr")).or(match commands::near(&text) {
                    Some(Near::Sure(c)) => Some((c.id, "à un mot près")),
                    Some(Near::Maybe(c)) => Some((c.id, "demande")),
                    None => None,
                });
                let ok = found.is_some_and(|(f, _)| f == id);
                good += usize::from(ok);
                println!("{} {voice:5} {said:26} -> {text:32} {found:?}", if ok { "OK " } else { "NON" });
            }
        }
        times.remove(0); // Le premier attend le chargement.
        times.sort();
        println!("{good} ordres compris sur {}, écoute : {} ms au milieu, {} ms au pire", SAID.len() * 3, times[times.len() / 2], times.last().unwrap());
    }

    /// Le temps de la voix : cargo test --release temps_de_la_voix -- --ignored --nocapture
    #[test]
    #[ignore]
    fn temps_de_la_voix() {
        speak::say(Engine::Trix, "douce", "Bonjour.", None).unwrap();
        for text in [
            "Je passe en navigation.",
            "Tu as 74 % d'hydrogène, ce qui est juste assez pour faire le trajet.",
            "Tu as 74 % d'hydrogène, ce qui est juste assez pour faire le trajet. Si tu veux aller plus loin, tu vas devoir faire un ravitaillement. Sinon, on peut continuer comme ça, et je te préviens dès que ça baisse trop.",
        ] {
            let start = Instant::now();
            let wav = speak::say(Engine::Trix, "douce", text, None).unwrap();
            println!("{:>5} ms de calcul pour {:.1} s de parole", start.elapsed().as_millis(), (wav.len() - 44) as f32 / 48_000.);
        }
    }

    /// Souffle, silence et clics ne deviennent jamais un ordre : cargo test --release bruits -- --ignored --nocapture
    #[test]
    #[ignore]
    fn bruits() {
        let mut seed = 7u32;
        let mut noise = || { seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (seed >> 16) as i16 };
        for (name, loud) in [("silence", 0), ("souffle", 200), ("bruit", 60), ("fort", 12)] {
            for tenths in [6, 15, 40] {
                let sound: Vec<i16> = (0..1600 * tenths).map(|_| if loud == 0 { 0 } else { noise() / loud }).collect();
                let text = brain::transcribe(&listen::wav_at(&sound, 16_000)).unwrap();
                println!("{name} {:.1} s -> {text:?}", tenths as f32 / 10.);
                let order = text.as_deref().is_some_and(|t| commands::spoken(t).is_some() || commands::near(t).is_some());
                assert!(!order, "{text:?}");
            }
        }
    }
}
