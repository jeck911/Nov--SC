#![windows_subsystem = "windows"]

mod brain;
mod keys;
mod listen;
mod motors;
mod setup;
mod speak;
mod tts;
mod update;

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use copilot_core::{
    actions,
    commands::{self, Kind, COMMANDS},
    sim::{self, Sim},
    view::{self, View},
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

/// La discussion libre (Whisper et l'IA) prend plusieurs Go : elle reste éteinte tant que le joueur ne l'allume pas.
static CHAT: AtomicBool = AtomicBool::new(false);
/// L'IA et l'écoute fine prennent environ 2 Go : on garde de la marge pour le jeu.
const CHAT_NEEDS: u64 = 3_000_000_000;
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
    /// La pose de Nova.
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

    /// Remplace le mode et arrête l'ancienne connexion. Vrai si le jeu avait refusé la phrase.
    fn replace(&mut self, next: Mode) -> bool {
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
    eleven_vault().ok()?.get_password().ok()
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
async fn send(
    app: &App,
    pick: impl Fn(Option<&sc_telemetry_proto::v1::TelemetryStreamResponse>, &[String]) -> Option<&'static str>,
) -> Result<&'static str, &'static str> {
    let (link, action) = {
        let mut mode = app.0.lock().unwrap();
        match &mut *mode {
            Mode::Idle => return Err(commands::NOT_CONNECTED),
            Mode::Sim(sim) => {
                let frame = sim.frame(now_ms());
                let action = pick(Some(&frame), &sim::offered()).ok_or(commands::MISSING)?;
                let done = actions::explain(sim.trigger(action));
                let aboard = sim.aboard;
                let view = mode.snapshot().view;
                return done.map_err(|e| match actions::precise(e, action, &view) {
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
    let status = sc_telemetry_client::trigger_game_action(&link, action, None)
        .await
        .map_err(|_| commands::NO_ANSWER)?;
    actions::explain(status).map_err(|e| {
        let view = app.0.lock().unwrap().snapshot().view;
        actions::precise(e, action, &view)
    })
}

#[tauri::command]
async fn press(app: State<'_, App>, id: String) -> Result<&'static str, String> {
    send(&app, |frame, offered| actions::resolve(&id, frame, offered)).await.map_err(Into::into)
}

/// Une conversation : une action risquée attend un accord.
#[derive(Default)]
struct Talk {
    pending: Option<(&'static commands::Command, Instant)>,
    chat: brain::Chat,
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

const PATIENCE: Duration = Duration::from_secs(20);

impl Talk {
    /// Répond à un son : une commande si c'en est une, sinon la discussion.
    async fn listen(&mut self, app: &App, wav: Vec<u8>, guess: Option<Heard>) -> Spoken {
        let failed = |heard: String, reply: String| Spoken { heard, reply, mood: "clin" };
        // Sans la discussion, l'ordre part tout de suite avec ce que Windows a compris.
        if !CHAT.load(Ordering::SeqCst) {
            return match guess {
                Some(heard) => self.reply(app, heard).await,
                None => failed(String::new(), NOT_HEARD.into()),
            };
        }
        let text = match blocking(move || brain::transcribe(&wav)).await {
            Ok(Some(text)) => text,
            Ok(None) => return failed(String::new(), "Je n'ai pas bien entendu. Tu peux répéter ?".into()),
            // Sans Whisper, la reconnaissance de Windows suffit pour les commandes.
            Err(e) => match guess {
                Some(heard) => return self.reply(app, heard).await,
                None => return failed(String::new(), e),
            },
        };
        if let Some(command) = commands::spoken(&text) {
            return self.reply(app, Heard { id: command.id.into(), text }).await;
        }
        if commands::unknown_order(&text) {
            return failed(text, commands::UNKNOWN_ORDER.into());
        }
        match self.chat(app, &text).await {
            Ok(reply) => Spoken { heard: text, reply, mood: "contente" },
            Err(e) => failed(text, e),
        }
    }

    /// Exécute une commande reconnue. Aux questions, Nova répond avec les données du jeu, sans IA : c'est immédiat et exact.
    async fn reply(&mut self, app: &App, heard: Heard) -> Spoken {
        let (reply, mood) = self.hear(app, &heard).await.unwrap_or_default();
        self.chat.remember(&heard.text, &reply);
        Spoken { heard: heard.text, reply, mood }
    }

    async fn chat(&mut self, app: &App, said: &str) -> Result<String, String> {
        let (view, simulated) = {
            let mut mode = app.0.lock().unwrap();
            (mode.snapshot().view, matches!(*mode, Mode::Sim(_)))
        };
        let request = self.chat.request(&view, simulated, said);
        let reply = blocking(move || brain::think(request)).await?;
        self.chat.remember(said, &reply);
        Ok(reply)
    }

    async fn hear(&mut self, app: &App, heard: &Heard) -> Option<(String, &'static str)> {
        let now = Instant::now();
        let command = commands::find(&heard.id)?;
        let pending = self.pending.take().filter(|(_, until)| now < *until);
        let reply = match command.kind {
            Kind::Wake => (command.reply.to_owned(), "reflechit"),
            Kind::Cancel => (command.reply.to_owned(), "normal"),
            Kind::Confirm => match pending {
                Some((risky, _)) => self.act(app, risky).await,
                None => (commands::NOTHING.to_owned(), "clin"),
            },
            Kind::Risky(_) => {
                self.pending = Some((command, now + PATIENCE));
                (commands::SURE.to_owned(), "clin")
            }
            Kind::Act(_) => self.act(app, command).await,
            Kind::Ask(info) => {
                let view = app.0.lock().unwrap().snapshot().view;
                (commands::answer(info, &view), "normal")
            }
        };
        Some(reply)
    }

    async fn act(&self, app: &App, command: &'static commands::Command) -> (String, &'static str) {
        let (Kind::Act(names) | Kind::Risky(names)) = command.kind else {
            return (String::new(), "normal");
        };
        let pick = |_: Option<&_>, offered: &[String]| {
            names.iter().copied().find(|n| offered.iter().any(|o| o == n))
        };
        match send(app, pick).await {
            Ok(_) => (command.reply.to_owned(), "contente"),
            Err(e) => (e.to_owned(), "clin"),
        }
    }
}

/// Bouton à l'écran : appuyé ou relâché.
#[tauri::command]
fn hold(mic: State<'_, Arc<Mic>>, down: bool) {
    mic.hold(down);
}

#[tauri::command]
fn bind(keys: State<'_, Keys>, binding: Option<Binding>) {
    keys.bind(binding);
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
    Command(Heard),
    /// Le son, la phrase la plus proche et le numéro de l'appui.
    Speech(Vec<u8>, Option<Heard>, u64),
}

/// Ouvre les oreilles de Nova et le raccourci.
fn listen_up(handle: &tauri::AppHandle) {
    let (tx, mut rx) = mpsc::unbounded_channel::<Said>();
    let ui = handle.clone();
    // Un nouvel appui remplace la réponse en préparation.
    let turn = Arc::new(AtomicU64::new(0));
    let current = turn.clone();
    let mic = Arc::new(Mic::new(move |ear| {
        let (step, level, problem) = match ear {
            Ear::Heard(heard) => {
                let _ = tx.send(Said::Command(heard));
                return;
            }
            Ear::Speech(wav, guess) => {
                let _ = tx.send(Said::Speech(wav, guess, turn.load(Ordering::SeqCst)));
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
            Ear::Closed(problem) => ("closed", 0., problem),
        };
        let _ = ui.emit("ear", EarState { step, level, problem });
    }));
    handle.manage(mic.clone());
    handle.manage(Keys::new(move |down| mic.hold(down)));

    let handle = handle.clone();
    tauri::async_runtime::spawn(async move {
        let mut talk = Talk::default();
        while let Some(said) = rx.recv().await {
            let app = handle.state::<App>();
            let spoken = match said {
                Said::Command(heard) => talk.reply(&app, heard).await,
                Said::Speech(wav, guess, turn) => {
                    let spoken = talk.listen(&app, wav, guess).await;
                    if turn != current.load(Ordering::SeqCst) {
                        continue;
                    }
                    spoken
                }
            };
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
    let used = speak::route(engine, &text);
    let voice = if used == engine { voice } else { String::new() };
    let key = (used, voice.clone(), text.clone());
    if let Some(audio) = state.cache.lock().unwrap().get(&key) {
        return Ok(tauri::ipc::Response::new(audio.clone()));
    }
    let fixed = commands::is_fixed(&text);
    let audio = tauri::async_runtime::spawn_blocking(move || {
        let secret = (used == Engine::Elevenlabs).then(eleven_key).flatten();
        speak::say(used, &voice, &text, secret.as_deref())
    })
    .await
    .map_err(|e| e.to_string())??;
    if fixed {
        state.cache.lock().unwrap().insert(key, audio.clone());
    }
    Ok(tauri::ipc::Response::new(audio))
}

#[tauri::command]
fn save_eleven_key(key: String) -> Result<(), String> {
    let key = key.trim();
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

/// Ouvre l'aide ou les licences. L'interface choisit parmi deux cibles fixes, jamais une adresse libre.
#[tauri::command]
fn open(what: &str) -> Result<(), String> {
    let target = match what {
        "discord" => "https://discord.gg/9xQUyYUkmh".into(),
        "licences" => std::env::current_exe()
            .ok()
            .and_then(|exe| exe.ancestors().skip(1).take(4).map(|p| p.join("licences")).find(|p| p.is_dir()))
            .ok_or("Le dossier « licences » manque.")?
            .into_os_string(),
        _ => return Err("Inconnu.".into()),
    };
    std::process::Command::new("explorer").arg::<std::ffi::OsString>(target).spawn().map(drop).map_err(|e| e.to_string())
}

/// Ce qu'il reste à télécharger au premier lancement, en octets.
#[tauri::command]
fn models_missing(chat: bool) -> u64 {
    setup::missing(chat)
}

/// Allume ou éteint la discussion. L'éteindre arrête l'IA et Whisper, et rend toute leur mémoire.
#[tauri::command]
async fn discuss(on: bool) -> Result<(), String> {
    let free = motors::free_memory();
    if on && free < CHAT_NEEDS {
        return Err(format!("Il reste {} Go de mémoire libre, et la discussion en demande 3. Ferme un programme, puis réessaie.", format!("{:.1}", free as f64 / 1e9).replace('.', ",")));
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
            motors::EARS.stop();
            motors::MIND.stop();
        }
        Ok(())
    })
    .await
}

#[tauri::command]
fn models_download(app: tauri::AppHandle, chat: bool) {
    std::thread::spawn(move || setup::download(&app, chat));
}

#[tauri::command]
async fn update_check() -> Result<Option<update::Update>, String> {
    blocking(update::check).await
}

#[tauri::command]
async fn update_install(app: tauri::AppHandle) -> Result<(), String> {
    blocking(move || update::install(&app)).await
}

/// Un exemple de phrase par commande, pour l'aide.
#[tauri::command]
fn phrases() -> Vec<&'static str> {
    COMMANDS.iter().filter(|c| c.kind != Kind::Wake).map(|c| c.phrases[0]).collect()
}

fn main() {
    tauri::Builder::default()
        .manage(App(Mutex::new(Mode::Idle)))
        .manage(Voices::default())
        .invoke_handler(tauri::generate_handler![
            connect, forget, simulate, sim_board, press, hold, bind, learn, voices, speak,
            save_eleven_key, has_eleven_key, phrases, models_missing, models_download, discuss, open, update_check, update_install
        ])
        .setup(|app| {
            listen_up(app.handle());
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<App>();
                let saved = vault().ok().and_then(|v| v.get_password().ok());
                if let Some(Ok(Some(phrase))) = saved.map(|p| Passphrase::parse(&p)) {
                    dial(&state, phrase);
                }
                let mut tick = tokio::time::interval(TICK);
                loop {
                    tick.tick().await;
                    let snapshot = state.0.lock().unwrap().snapshot();
                    tts::rest(snapshot.view.piloting);
                    let _ = handle.emit("snapshot", snapshot);
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("impossible de démarrer l'application");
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
        assert_eq!(talk.hear(&app, &heard("quantum")).await.unwrap().0, actions::NEEDS_NAV);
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
    async fn sans_discussion_l_ordre_part_sans_attendre() {
        let (app, mut talk) = (app(), Talk::default());
        let start = Instant::now();
        assert_eq!(talk.listen(&app, Vec::new(), Some(heard("lights_off"))).await.reply, "J'éteins les feux.");
        assert_eq!(talk.listen(&app, Vec::new(), None).await.reply, NOT_HEARD);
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
            "Salut Nova, comment tu vas aujourd'hui ?",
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
            let wav = speak::say(Engine::Nova, "douce", said, None).unwrap();
            let start = Instant::now();
            let text = blocking({ let wav = wav.clone(); move || brain::transcribe(&wav) }).await;
            let heard = start.elapsed();
            let answer = talk.listen(&app, wav, None).await;
            println!("\nDIT     {said}\nENTENDU {text:?} ({heard:?})\nNOVA    {} [{}] ({:?})", answer.reply, answer.mood, start.elapsed() - heard);
        }
    }
}
