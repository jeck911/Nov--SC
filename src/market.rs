//! Les prix d'UEX, téléchargés seulement quand le joueur demande un prix ou ouvre l'onglet Commerce.
//! La liste entière arrive d'un coup : UEX ne sait ni ce qu'on cherche, ni ce qu'on transporte, ni où l'on est.

use std::{sync::Mutex, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

use copilot_core::{trade::{self, Good, Here, Load, Market, Side, Whole, Offer}, view::View};
use serde::Serialize;
use serde_json::Value;

use crate::memory;

const API: &str = "https://api.uexcorp.uk/2.0";
/// Stanton, Pyro et Nyx, avec leurs numéros chez UEX.
const SYSTEMS: [u32; 3] = [68, 64, 55];
/// Chaque question interroge UEX, sauf si la réponse a moins de 5 minutes : UEX ne renouvelle ses prix que toutes les 30 minutes.
const FRESH: Duration = Duration::from_secs(5 * 60);
const OFFLINE: &str = "Je n'arrive pas à joindre UEX pour les prix. Vérifie ta connexion.";

static MARKET: Mutex<Option<(Instant, Market)>> = Mutex::new(None);
/// Le dernier échange avec UEX : quand, et le problème s'il y en a eu un.
static LAST: Mutex<Option<(Instant, Option<String>)>> = Mutex::new(None);
static HOLD: Mutex<Option<Vec<Load>>> = Mutex::new(None);

fn get(path: &str) -> Result<Value, String> {
    let answer = fetch(path);
    *LAST.lock().unwrap() = Some((Instant::now(), answer.as_ref().err().cloned()));
    answer
}

pub fn last() -> Option<(Instant, Option<String>)> {
    LAST.lock().unwrap().clone()
}

/// Bloquant. La plus petite question possible, pour savoir si UEX répond.
pub fn ping() {
    let _ = get("game_versions");
}

fn fetch(path: &str) -> Result<Value, String> {
    let web: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(12))).build().into();
    match web.get(format!("{API}/{path}")).call() {
        Ok(mut answer) => answer.body_mut().with_config().limit(20 << 20).read_json().map_err(|_| trade::BROKEN.into()),
        Err(ureq::Error::StatusCode(429)) => Err("UEX demande d'attendre un peu. Réessaie dans une minute.".into()),
        Err(_) => Err(OFFLINE.into()),
    }
}

fn first() -> Result<Market, String> {
    let mut market = Market::default();
    std::thread::scope(|s| {
        let prices = s.spawn(|| get("commodities_prices_all"));
        let places = s.spawn(|| get("terminals?type=commodity"));
        let far = SYSTEMS.map(|id| s.spawn(move || get(&format!("orbits_distances?id_star_system={id}"))));
        let done = |r: std::thread::Result<Result<Value, String>>| r.map_err(|_| OFFLINE.to_owned()).and_then(|r| r);
        market.set_prices(&done(prices.join())?)?;
        market.set_terminals(&done(places.join())?)?;
        for answer in far {
            // Sans les distances, les prix restent utiles.
            let _ = done(answer.join()).and_then(|a| market.add_distances(&a));
        }
        Ok(market)
    })
}

/// Bloquant.
pub fn with<T>(work: impl FnOnce(&Market) -> T) -> Result<T, String> {
    let mut slot = MARKET.lock().map_err(|e| e.to_string())?;
    let start = Instant::now();
    match &mut *slot {
        Some((at, _)) if at.elapsed() < FRESH => {}
        Some((at, market)) => match get("commodities_prices_all").and_then(|p| market.set_prices(&p)) {
            Ok(()) => *at = Instant::now(),
            // Des prix d'il y a une heure valent mieux que rien.
            Err(e) => memory::trace(&format!("Prix UEX : {e}")),
        },
        empty => match first() {
            Ok(market) => {
                memory::trace(&format!("Prix UEX : téléchargés en {:.1} s", start.elapsed().as_secs_f32()));
                *empty = Some((Instant::now(), market));
            }
            Err(e) => {
                memory::trace(&format!("Prix UEX : {e}"));
                return Err(e);
            }
        },
    }
    Ok(work(&slot.as_ref().unwrap().1))
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn file() -> Option<std::path::PathBuf> {
    Some(memory::home()?.join("soute.json"))
}

pub fn hold() -> Vec<Load> {
    HOLD.lock().unwrap().get_or_insert_with(|| file().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()).clone()
}

pub fn set_hold(loads: Vec<Load>) {
    let mut clean: Vec<Load> = Vec::new();
    for load in loads.into_iter().filter(|l| !l.id.is_empty() && l.id.len() < 80).take(30) {
        match clean.iter_mut().find(|l| l.id == load.id) {
            Some(known) => known.scu = load.scu.min(1_000_000),
            None => clean.push(Load { scu: load.scu.min(1_000_000), ..load }),
        }
    }
    if let (Some(file), Ok(text)) = (file(), serde_json::to_vec(&clean)) {
        let _ = std::fs::write(file, text);
    }
    *HOLD.lock().unwrap() = Some(clean);
}

/// « Je transporte 40 SCU de titane » : la même marchandise est corrigée, pas ajoutée deux fois.
pub fn carry(name: &str, scu: Option<u32>) -> String {
    let mut loads = hold();
    loads.retain(|l| l.id != name);
    loads.push(Load { id: name.into(), scu: scu.unwrap_or(0) });
    set_hold(loads);
    match scu {
        Some(n) => format!("C'est noté : {n} SCU, {}.", trade::french(name)),
        None => format!("C'est noté : {}. Il manque la quantité.", trade::french(name)),
    }
}

/// Bloquant.
pub fn ask(question: trade::Ask, wanted: &trade::Wanted, view: &View) -> String {
    let here = Here::of(view);
    let answer = match question {
        trade::Ask::Good(side, name) => with(|m| trade::answer(m, name, side, wanted, &here, now())),
        trade::Ask::Hold if hold().is_empty() => Ok(trade::EMPTY_HOLD.into()),
        trade::Ask::Hold => with(|m| trade::answer_hold(m, &hold(), wanted, &here, now())),
        trade::Ask::Carry(name, scu) => Ok(carry(name, scu)),
        trade::Ask::Add(name, scu) => {
            let had = hold().iter().find(|l| l.id == name).map_or(0, |l| l.scu);
            // Sans quantité dite, on garde celle qu'on connaît.
            let total = had.saturating_add(scu.unwrap_or(0));
            Ok(carry(name, (total > 0).then_some(total)))
        }
        trade::Ask::Drop(name) => {
            let (before, name_said) = (hold(), trade::french(name));
            let after: Vec<Load> = before.iter().filter(|l| l.id != name).cloned().collect();
            let had = after.len() < before.len();
            set_hold(after);
            Ok(if had { format!("C'est enlevé : {name_said}.") } else { format!("{name_said} n'était pas dans ta soute.") })
        }
        trade::Ask::Empty => {
            set_hold(Vec::new());
            Ok("C'est noté, ta soute est vide.".into())
        }
    };
    answer.unwrap_or_else(|e| e)
}

#[derive(Serialize)]
pub struct Row {
    #[serde(flatten)]
    load: Load,
    name: String,
    offers: Vec<Offer>,
}

#[derive(Serialize)]
pub struct Board {
    goods: Vec<Good>,
    rows: Vec<Row>,
    /// Tout vendre au même endroit, dès deux marchandises.
    whole: Vec<Whole>,
    located: bool,
}

/// Bloquant. Ce que montre l'onglet Commerce.
pub fn board(view: &View) -> Result<Board, String> {
    let (here, hold) = (Here::of(view), hold());
    with(|m| Board {
        goods: m.sellable(),
        whole: if hold.len() > 1 { m.whole(&hold, &here, now()).into_iter().take(12).collect() } else { Vec::new() },
        rows: hold.into_iter().map(|load| Row { name: trade::french(&load.id), offers: m.offers(&load.id, Side::Sell, &here, now()).into_iter().take(12).collect(), load }).collect(),
        located: !here.path.is_empty(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// De la phrase, telle que Windows l'écrit, jusqu'à la ligne dans la soute.
    #[test]
    fn la_phrase_remplit_la_soute() {
        let view = View::default();
        let say = |said: &str| ask(trade::ask(said).expect(said), &trade::wanted(said), &view);
        assert_eq!(say("Trix ajoute quinze S C U de Savrilium dans la soute"), "C'est noté : 15 SCU, Savrilium.");
        assert_eq!(hold(), [Load { id: "Savrilium".into(), scu: 15 }]);
        assert_eq!(say("Ajoute 50 SCU de Savrilium dans la soute."), "C'est noté : 65 SCU, Savrilium.");
        assert_eq!(say("Trix enlève le Savrilium"), "C'est enlevé : Savrilium.");
        assert!(hold().is_empty());
        // Le test du 23/12, en entier.
        for said in ["Trix ajoute 15 beryllium dans la soute.", "Ajoute aussi quinze gold.", "Ajoute aussi d'HCU d'aluminium."] {
            say(said);
        }
        assert_eq!(hold(), [("Beryl", 15), ("Gold", 15), ("Aluminum", 10)].map(|(id, scu)| Load { id: id.into(), scu }));
        set_hold(Vec::new());
    }

    /// Les vrais prix : cargo test --release vrais_prix -- --ignored --nocapture
    #[test]
    #[ignore]
    fn vrais_prix() {
        let start = Instant::now();
        with(|_| ()).unwrap();
        println!("téléchargé en {:?}", start.elapsed());
        for path in [&["Stanton System", "Hurston", "Lorville"][..], &["Nyx System"], &["Pyro", "Bloom"], &["Stanton", "ArcCorp", "Lyria"], &["Nyx", "Levski"], &["Stanton", "Baijini Point"]] {
            let view = View { path: path.iter().map(|p| p.to_string()).collect(), ..View::default() };
            for said in ["Où vendre mon Savrilium ?", "Où vendre mon Savrilium dans Stanton ?", "Où acheter du titane ?", "Où acheter du copper ?", "Où trouver la Wido ?", "Où acheter le slam ?"] {
                println!("{path:?} {said}\n   {}", ask(trade::ask(said).unwrap(), &trade::wanted(said), &view));
            }
        }
        let start = Instant::now();
        for (name, scu) in [("Savrilium", 20), ("Titanium", 100), ("Gold", 10)] {
            carry(name, Some(scu));
        }
        println!("{}", ask(trade::Ask::Hold, &trade::Wanted::default(), &View { path: vec!["Stanton".into(), "Crusader".into()], ..View::default() }));
        let board = board(&View::default()).unwrap();
        println!("{} marchandises, réponses en {:?}", board.goods.len(), start.elapsed());
        let missing: Vec<&str> = board.goods.iter().map(|g| g.id.split(" (").next().unwrap()).filter(|n| !trade::GOODS.iter().any(|(g, _)| g == n)).collect();
        println!("à la voix, il manque : {missing:?}");
    }
}
