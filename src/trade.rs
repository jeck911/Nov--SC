//! Où vendre, où acheter. Les prix viennent d'UEX (relevés par des joueurs) ; tout le tri se fait sur ce PC.
//! Rien de la partie ne part : on télécharge la liste entière, sans dire ce qu'on cherche ni où l'on est.

use std::{collections::HashMap, sync::LazyLock};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{commands::{distance, plain, sound}, view::View};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Side {
    Sell,
    Buy,
}

/// Le nom chez UEX, puis comment on le dit en français (le premier sert aussi à l'écoute de Windows), puis ce que Whisper en entend parfois.
pub const GOODS: &[(&str, &[&str])] = &[
    ("Agricium", &[]), ("Agricultural Supplies", &["fournitures agricoles"]), ("Altruciatoxin", &["altruciatoxine"]), ("Aluminum", &["aluminium"]), ("Amioshi Plague", &[]),
    ("Ammonia", &["ammoniac"]), ("Aphorite", &[]), ("Argon", &[]), ("Aslarite", &[]), ("Astatine", &["astate"]), ("Atlasium", &[]), ("Audio-Visual Equipment", &["équipement audiovisuel"]),
    ("Beradom", &[]), ("Beryl", &["béryl", "béryllium"]), ("Bexalite", &[]), ("Bioplastic", &["bioplastique"]), ("Borase", &[]), ("CK13-GID Seed Blend", &["mélange de graines"]), ("Carbon", &["carbone"]),
    ("Carbon-Silk", &["soie de carbone"]), ("Chlorine", &["chlore"]), ("Cobalt", &[]), ("Compboard", &[]), ("Construction Materials", &["matériaux de construction"]), ("Copper", &["cuivre"]),
    ("Corundum", &["corindon"]), ("DCSR2", &[]), ("Degnous Root", &["racine de degnous"]), ("Detatrine", &[]), ("Diamond", &["diamant"]), ("Diamond Laminate", &["laminé de diamant"]),
    ("Distilled Spirits", &["spiritueux", "alcool"]), ("Dolivine", &[]), ("Dymantium", &[]), ("DynaFlex", &[]), ("E'tam", &["étam"]), ("Elespo", &[]), ("Feynmaline", &[]), ("Fluorine", &["fluor"]),
    ("Fresh Food", &["nourriture fraîche"]), ("Gasping Weevil Eggs", &["œufs de charançon"]), ("Glacosite", &[]), ("Gold", &["or", "art"]), ("Golden Medmon", &[]), ("Hadanite", &[]), ("Heart of the Woods", &[]),
    ("Helium", &["hélium"]), ("Hephaestanite", &["héphaestanite"]), ("HexaPolyMesh Coating", &["hexapolymesh"]), ("Human Food Bars", &["barres alimentaires"]), ("Hydrogen", &["hydrogène"]),
    ("Hydrogen Fuel", &["carburant hydrogène"]), ("Inert Materials", &["matériaux inertes"]), ("Iodine", &["iode"]), ("Iron", &["fer"]), ("Jaclium", &[]), ("Janalite", &[]), ("Kopion Horn", &["corne de kopion"]),
    ("Laranite", &[]), ("LifeCure Medsticks", &["medsticks"]), ("Lindinium", &[]), ("Luminalia Gift", &["cadeau de luminalia"]), ("Marok Gem", &["gemme de marok"]), ("Maze", &[]),
    ("Medical Supplies", &["fournitures médicales", "matériel médical"]), ("Mercury", &["mercure"]), ("Methane", &["méthane"]), ("Neograph", &[]), ("Neon", &["néon"]), ("Nitrogen", &["azote"]), ("Omnapoxy", &[]),
    ("Organics", &["matières organiques"]), ("Osoian Hides", &["peaux d'osoian"]), ("Ouratite", &[]), ("Partillium", &[]), ("Party Favors", &["cotillons"]), ("Pitambu", &[]), ("Potassium", &[]),
    ("Pressurized Ice", &["glace pressurisée"]), ("Processed Food", &["nourriture transformée"]), ("Prota", &[]), ("Quantainium", &["quantanium"]), ("Quantum Fuel", &["carburant quantum"]), ("Quartz", &[]),
    ("Ranta Dung", &["bouse de ranta"]), ("Recycled Material Composite", &["composite recyclé", "R M C"]), ("Revenant Pod", &["cosse de revenant"]), ("Revenant Tree Pollen", &["pollen de revenant"]), ("Riccite", &[]),
    ("SLAM", &["slam", "slama", "slame"]), ("Sadaryx", &[]), ("Saldynium", &[]), ("Savrilium", &[]), ("Scrap", &["ferraille"]), ("Ship Ammunition", &["munitions de vaisseau"]), ("Silicon", &["silicium"]), ("Souvenirs", &[]), ("Steel", &["acier"]),
    ("Stileron", &["stiléron", "style rom", "styloan"]), ("Stims", &["stimulants"]), ("Sunset Berries", &["baies du couchant"]), ("Taranite", &[]), ("Thermalfoam", &[]), ("Tin", &["étain"]), ("Titanium", &["titane"]), ("Torite", &[]),
    ("Tritium", &[]), ("Tungsten", &["tungstène"]), ("Waste", &["déchets"]), ("WiDoW", &["widow", "wido", "huido", "ouido", "ouidot", "veuve"]), ("Xa'Pyen", &["xapyen"]),
];

/// Un nom pour la voix et l'écran : français s'il existe.
pub fn french(name: &str) -> String {
    let base = name.split(" (").next().unwrap_or(name);
    let said = GOODS.iter().find(|(n, _)| *n == base).and_then(|(_, f)| f.first()).map_or(base, |f| *f);
    let mut letters = said.chars();
    let said = letters.next().map_or(String::new(), |c| c.to_uppercase().chain(letters).collect());
    match name.rsplit_once(" (") {
        Some((_, "Ore)" | "Raw)")) => format!("{said} (minerai)"),
        _ => said,
    }
}

/// 1 à 1000 en toutes lettres : c'est ainsi que Windows écrit ce qu'il entend.
fn words(n: u32) -> String {
    const SMALL: [&str; 17] = ["", "un", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf", "dix", "onze", "douze", "treize", "quatorze", "quinze", "seize"];
    const TENS: [&str; 7] = ["", "", "vingt", "trente", "quarante", "cinquante", "soixante"];
    match n {
        0..=16 => SMALL[n as usize].into(),
        17..=19 => format!("dix-{}", SMALL[n as usize - 10]),
        20..=69 => match n % 10 {
            0 => TENS[n as usize / 10].into(),
            1 => format!("{} et un", TENS[n as usize / 10]),
            u => format!("{}-{}", TENS[n as usize / 10], SMALL[u as usize]),
        },
        71 => "soixante et onze".into(),
        70..=79 => format!("soixante-{}", words(n - 60)),
        80 => "quatre-vingts".into(),
        81..=99 => format!("quatre-vingt-{}", words(n - 80)),
        100..=999 => {
            let hundreds = if n < 200 { "cent".into() } else { format!("{} cent", SMALL[n as usize / 100]) };
            if n % 100 == 0 { hundreds } else { format!("{hundreds} {}", words(n % 100)) }
        }
        _ => "mille".into(),
    }
}

static NUMBERS: LazyLock<HashMap<String, u32>> = LazyLock::new(|| (1..=1000).map(|n| (plain(&words(n)).split_whitespace().collect::<Vec<_>>().join(" "), n)).collect());
const UNITS: [&str; 14] = ["scu", "s", "ecu", "hcu", "acu", "esu", "su", "cu", "c", "u", "caisse", "caisses", "unite", "unites"];

fn number_word(said: &[&str]) -> Option<u32> {
    match said {
        [one] if one.parse::<u32>().is_ok() => one.parse().ok(),
        _ => NUMBERS.get(&said.join(" ").replace("cents", "cent")).copied(),
    }
}

/// La quantité, en chiffres ou en lettres, avec ou sans « SCU » : « quinze or » suffit.
fn amount(said: &str) -> Option<u32> {
    let said: Vec<&str> = said.split_whitespace().collect();
    if let Some(unit) = said.iter().position(|w| UNITS.contains(w)) {
        if let Some(n) = (unit.saturating_sub(7)..unit).find_map(|from| number_word(&said[from..unit])) {
            return Some(n);
        }
        // Collé à « SCU », « dix » s'entend « d'HCU ». Trix répète le chiffre : une erreur s'entend.
        let near = match unit.checked_sub(1).map(|i| said[i]) {
            Some("d" | "dis" | "di") => Some(10),
            Some("cet" | "cette") => Some(7),
            Some("sans" | "sang") => Some(100),
            Some("vin" | "vins") => Some(20),
            _ => None,
        };
        if near.is_some() {
            return near;
        }
    }
    // Sans unité, « un » peut être un simple article.
    (0..said.len()).find_map(|from| (from + 1..=said.len().min(from + 7)).rev().find_map(|to| number_word(&said[from..to]))).filter(|n| *n > 1)
}

/// Une réponse qui n'est qu'un nombre : « quinze », « 15 SCU ».
pub fn quantity(text: &str) -> Option<u32> {
    let said = plain(text);
    let rest: Vec<&str> = said.split_whitespace().filter(|w| !UNITS.contains(w) && !["trix", "nova", "il", "y", "en", "a", "j", "ai", "de", "environ"].contains(w)).collect();
    number_word(&rest).or_else(|| amount(&said).filter(|_| rest.len() < 2))
}

/// Ce que le joueur précise : un système, une zone sécurisée, le plus proche.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Wanted {
    /// Ce système, ou tous sauf lui.
    pub system: Option<(&'static str, bool)>,
    pub safe: bool,
    pub near: bool,
}

impl Wanted {
    fn keeps(&self, o: &Offer) -> bool {
        self.system.is_none_or(|(name, only)| (key(&o.system) == key(name)) == only) && (!self.safe || o.law == Law::Safe)
    }

    fn said(&self) -> String {
        let mut out = match self.system {
            Some((name, true)) => format!(" dans {name}"),
            Some((name, false)) => format!(" hors de {name}"),
            None => String::new(),
        };
        if self.safe {
            out += " en zone sécurisée";
        }
        out
    }
}

pub fn wanted(text: &str) -> Wanted {
    const SYSTEMS: [(&str, &[&str]); 3] = [("Stanton", &["stanton", "staunton", "stanto", "stantone", "stenton"]), ("Pyro", &["pyro", "piro", "pirot", "pyrot", "pyros"]), ("Nyx", &["nyx", "nix", "nixe", "nyks"])];
    let said = format!(" {} ", plain(text));
    let has = |list: &[&str]| list.iter().any(|w| said.contains(&format!(" {w} ")));
    let system = SYSTEMS.iter().find_map(|(name, heard)| {
        let word = heard.iter().find(|w| has(&[w]))?;
        let not = ["pas dans", "pas a", "pas sur", "sauf", "sauf dans", "hors de", "sans"].iter().any(|n| said.contains(&format!(" {n} {word} ")));
        Some((*name, !not))
    });
    Wanted {
        system,
        safe: has(&["securise", "securisee", "securises", "securisees", "en securite"]) && !has(&["non securise", "non securisee", "pas securise", "pas securisee"]),
        near: has(&["plus proche", "plus pres", "a cote"]),
    }
}

/// « OK, et dans Stanton, c'est où ? » : la suite de la question d'avant.
pub fn follows(text: &str) -> bool {
    let said = plain(text);
    let mut rest: Vec<&str> = said.split_whitespace().collect();
    while rest.first().is_some_and(|w| ["trix", "nova", "ok", "d", "accord", "donc", "non", "oui", "alors", "mais"].contains(w)) {
        rest.remove(0);
    }
    let said = format!(" {} ", rest.join(" "));
    let has = |list: &[&str]| list.iter().any(|w| said.contains(&format!(" {w} ")));
    wanted(text) != Wanted::default()
        && rest.len() <= 14
        && !has(&["c est securise", "est securise", "est ce securise", "on est", "est on", "est il"])
        && (has(&["ou est ce", "c est ou", "ou c est", "ou ca", "vendre", "vends", "acheter"]) || rest.first().is_some_and(|w| ["et", "dans", "sur", "en", "seulement", "uniquement", "juste", "le", "la", "a", "pas", "sauf"].contains(w)))
}

/// Ce que Windows guette pour les prix et la soute (format SRGS) : les morceaux se combinent, quantité comprise.
/// Pas de nombre tout seul : Windows en entend partout, et souvent le mauvais.
pub fn grammar() -> String {
    let choice = |id: &str, items: &mut dyn Iterator<Item = String>| {
        let items: String = items.map(|i| format!("<item>{}</item>", i.replace('&', "&amp;"))).collect();
        format!("<rule id=\"{id}\"><one-of>{items}</one-of></rule>\n")
    };
    let list = |id: &str, items: &[&str]| choice(id, &mut items.iter().map(|i| i.to_string()));
    let rule = |id: &str, body: &str| format!("<rule id=\"{id}\">{body}</rule>\n");
    let maybe = |id: &str| format!("<item repeat=\"0-1\"><ruleref uri=\"#{id}\"/></item>");
    let one = |id: &str| format!("<ruleref uri=\"#{id}\"/>");
    [
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<grammar version=\"1.0\" xml:lang=\"fr-FR\" root=\"commerce\" xmlns=\"http://www.w3.org/2001/06/grammar\">\n".to_owned(),
        format!("<rule id=\"commerce\" scope=\"public\"><item repeat=\"0-1\">Trix</item><one-of><item>{}</item><item>{}</item><item>{}</item><item>{}</item><item>{}</item></one-of>{}</rule>\n", one("prix"), one("ajout"), one("retrait"), one("soute"), one("suite"), maybe("poli")),
        list("poli", &["s'il te plaît", "merci"]),
        rule("prix", &format!("{}{}{}{}{}", maybe("dire"), one("ou"), maybe("de"), one("bien"), maybe("precision"))),
        rule("ajout", &format!("{}{}{}{}{}{}", one("ajouter"), "<item repeat=\"0-1\">aussi</item>".to_owned() + &maybe("lieu"), maybe("quantite"), maybe("de"), one("bien"), maybe("lieu"))),
        rule("retrait", &format!("{}{}{}{}{}", one("retirer"), maybe("lieu"), maybe("de"), one("bien"), maybe("lieu"))),
        list("soute", &["où est-ce que je vends", "sur Stanton où est-ce que je vends", "sur Pyro où est-ce que je vends", "sur Nyx où est-ce que je vends", "où vendre ma cargaison", "dis-moi où vendre ma cargaison", "où vendre ce que je transporte", "dis-moi où vendre ce que je transporte", "je ne transporte plus rien", "ma soute est vide"]),
        list("dire", &["dis-moi", "tu peux me dire", "est-ce que tu sais"]),
        list("ou", &["où vendre", "où je peux vendre", "où est-ce que je peux vendre", "où est-ce que je vends", "où je vends", "où acheter", "où je peux acheter", "où est-ce que je peux acheter", "où est-ce que j'achète", "quel est le prix", "c'est quoi le prix", "combien coûte", "combien vaut"]),
        list("ajouter", &["ajoute", "rajoute", "tu peux ajouter", "je transporte", "on transporte", "j'ai chargé", "mets"]),
        list("retirer", &["enlève", "retire", "supprime", "tu peux enlever", "j'ai vendu"]),
        list("lieu", &["dans la soute", "dans ma soute", "de la soute", "de ma soute", "à la soute", "dans le commerce", "pour le commerce", "au commerce"]),
        rule("quantite", &format!("{}{}", one("nombre"), maybe("unite"))),
        rule("suite", &format!("<one-of><item>et</item><item>seulement</item></one-of>{}", one("precision"))),
        list("precision", &["dans Stanton", "dans Pyro", "dans Nyx", "sur Stanton", "sur Pyro", "sur Nyx", "en zone sécurisée", "dans Stanton en zone sécurisée", "le plus proche", "le plus cher"]),
        list("unite", &["S C U", "caisses", "unités"]),
        list("de", &["du", "de la", "de l'", "des", "de", "d'", "le", "la", "l'", "les", "mon", "ma", "mes"]),
        choice("nombre", &mut (1..=1000).map(words)),
        choice("bien", &mut GOODS.iter().map(|(name, french)| french.first().unwrap_or(name).to_string())),
        "</grammar>\n".to_owned(),
    ].concat()
}

#[derive(Debug, PartialEq, Clone)]
pub enum Ask {
    /// Où vendre ou acheter cette marchandise.
    Good(Side, &'static str),
    /// Où vendre tout ce qu'on transporte.
    Hold,
    /// « Je transporte 40 SCU de titane. »
    Carry(&'static str, Option<u32>),
    /// « Ajoute 20 SCU de titane. » : en plus de ce qu'il y a déjà.
    Add(&'static str, Option<u32>),
    /// « Enlève le titane. »
    Drop(&'static str),
    Empty,
}

/// La marchandise citée. Les noms courts (« or », « fer ») doivent être exacts.
fn good(text: &str) -> Option<&'static str> {
    let said = plain(text);
    // « Où vendre » ressemble à « souvenirs » : les mots de la question ne comptent pas.
    const ASKED: &[&str] = &[
        "aussi", "encore", "trouver", "trouve", "moins", "chere", "ok", "dans", "stanton", "staunton", "pyro", "nyx", "securise", "securisee", "securite", "zone", "systeme", "cher", "proche", "ce", "que", "merci", "plait",
        "", "ou", "trix", "nova", "dis", "moi", "vendre", "vend", "vends", "revendre", "vente", "acheter", "achete", "achat", "prix", "quel", "quelle", "est", "c", "quoi", "je", "transporte", "ajoute", "rajoute", "ajouter", "enleve", "retire", "commerce", "pour", "vendu", "soute", "supprime", "mets", "scu", "mieux", "cargaison", "peux",
    ];
    let words: Vec<&str> = said.split(' ').filter(|w| !ASKED.contains(w)).collect();
    let mut best: Option<(f32, usize, &'static str)> = None;
    for (name, french) in GOODS {
        for known in std::iter::once(name).chain(french.iter()) {
            let known = plain(known);
            let known: Vec<&str> = known.split_whitespace().collect();
            let (whole, ear) = (known.concat(), sound(&known.join(" ")));
            for size in 1..=(known.len() + 2).min(words.len()) {
                for part in words.windows(size) {
                    let score = if part.concat() == whole {
                        1.
                    } else if whole.len() < 6 {
                        0.
                    } else {
                        let heard = sound(&part.join(" "));
                        1. - distance(&heard, &ear) as f32 / heard.chars().count().max(ear.chars().count()).max(1) as f32
                    };
                    // À égalité, le nom le plus long gagne : « carburant hydrogène » n'est pas « hydrogène ».
                    if score >= 0.74 && best.is_none_or(|(s, l, _)| (score, whole.len()) > (s, l)) {
                        best = Some((score, whole.len(), name));
                    }
                }
            }
        }
    }
    best.map(|(_, _, name)| name)
}

/// Acheter ou vendre, d'après les mots de la question.
fn side(said: &str) -> Option<Side> {
    let has = |list: &[&str]| said.split_whitespace().any(|w| list.contains(&w));
    if has(&["acheter", "achete", "achetes", "achat", "trouver", "trouve"]) {
        return Some(Side::Buy);
    }
    has(&["vendre", "vend", "vends", "revendre", "revend", "vente", "ecouler", "prix", "coute", "vaut"]).then_some(Side::Sell)
}

/// Une question de commerce dont le nom n'a pas été reconnu.
pub fn unnamed(text: &str) -> Option<Side> {
    let said = plain(text);
    side(&said).filter(|_| ask(text).is_none() && said.split_whitespace().any(|w| ["ou", "prix", "combien"].contains(&w)))
}

/// Juste un nom, redit après « je n'ai pas reconnu cette marchandise ».
pub fn named(text: &str, side: Side) -> Option<Ask> {
    if plain(text).split_whitespace().count() > 4 {
        return None;
    }
    good(text).map(|name| Ask::Good(side, name))
}

pub fn ask(text: &str) -> Option<Ask> {
    let said = format!(" {} ", crate::lingo::mend(&plain(text))).replace(" ouvendre ", " ou vendre ");
    let has = |list: &[&str]| list.iter().any(|w| said.contains(&format!(" {w} ")));
    if said.split_whitespace().count() > 18 {
        // Une longue explication : la demande est dans la dernière phrase.
        return text.trim_end_matches(['.', '?', '!', ' ']).rsplit_once(['.', '?', '!']).and_then(|(_, last)| ask(last));
    }
    if has(&["transporte plus rien", "ne transporte rien", "transportons plus rien", "soute est vide"]) {
        return Some(Ask::Empty);
    }
    let side = side(&said);
    let (buy, sell) = (side == Some(Side::Buy), side == Some(Side::Sell));
    if buy || sell {
        // « Vendre ma cargaison », mais « vendre mon or » même si on parle aussi de la soute.
        return match good(text) {
            Some(name) => Some(Ask::Good(if buy { Side::Buy } else { Side::Sell }, name)),
            None if sell && bare(&said) => Some(Ask::Hold),
            None if sell && has(&["cargaison", "ce que je transporte", "ce qu on transporte", "ma soute", "mon chargement", "ma marchandise", "mes marchandises"]) => Some(Ask::Hold),
            None => None,
        };
    }
    let scu = amount(&said);
    let here = has(&["soute", "commerce", "cargaison"]);
    if has(&["ajoute", "ajouter", "rajoute", "rajouter"]) || has(&["mets", "met", "mettre"]) && (here || scu.is_some()) {
        return good(text).map(|name| Ask::Add(name, scu));
    }
    if has(&["enleve", "enlever", "retire", "retirer", "supprime", "supprimer", "j ai vendu", "on a vendu"]) {
        return good(text).map(Ask::Drop);
    }
    if has(&["je transporte", "on transporte", "j ai charge", "j ai", "on a", "dans la soute", "dans ma soute"]) && !text.contains('?') {
        if scu.is_some() || has(&["transporte", "charge", "soute"]) {
            return good(text).map(|name| Ask::Carry(name, scu));
        }
    }
    None
}

/// « Sur Stanton, où est-ce que je vends ? » : aucune marchandise citée, ni rien d'autre à vendre.
fn bare(said: &str) -> bool {
    const PLAIN: &[&str] = &["trix", "nova", "ou", "est", "ce", "que", "je", "on", "peux", "peut", "vends", "vend", "vendre", "dis", "moi", "sur", "dans", "a", "en", "zone", "securisee", "le", "plus", "cher", "proche", "mieux", "au", "ca", "tout", "stanton", "staunton", "pyro", "piro", "nyx", "nix", "et", "ok", "s", "il", "te", "plait", "maintenant", "ici"];
    said.split_whitespace().all(|w| PLAIN.contains(&w)) && said.contains(" ou ")
}

/// L'avis de Whisper d'abord ; Windows complète la quantité s'il a entendu la même marchandise.
pub fn merge(whisper: Option<Ask>, windows: Option<Ask>) -> Option<Ask> {
    match (whisper, windows) {
        (Some(Ask::Add(a, None)), Some(Ask::Add(b, n))) if a == b => Some(Ask::Add(a, n)),
        (Some(Ask::Carry(a, None)), Some(Ask::Carry(b, n))) if a == b => Some(Ask::Carry(a, n)),
        (whisper, windows) => whisper.or(windows),
    }
}

/// La suite de la demande d'avant : une quantité, ou une précision.
pub fn next(before: Ask, text: &str) -> Option<Ask> {
    match before {
        Ask::Add(name, None) | Ask::Carry(name, None) => quantity(text).map(|n| Ask::Carry(name, Some(n))),
        Ask::Good(..) | Ask::Hold if follows(text) || bare(&format!(" {} ", plain(text))) => Some(before),
        _ => None,
    }
}

// — Les données —

#[derive(Clone, Debug)]
struct Price {
    good: String,
    terminal: u32,
    buy: f64,
    sell: f64,
    /// De 1 (stock vide) à 7 (plein), 0 si inconnu.
    stock_buy: u8,
    stock_sell: u8,
    seen: i64,
}

#[derive(Clone, Debug)]
struct Terminal {
    place: String,
    system: String,
    planet: String,
    moon: String,
    names: Vec<String>,
    orbit: u32,
    faction: String,
}

#[derive(Default)]
pub struct Market {
    prices: Vec<Price>,
    terminals: HashMap<u32, Terminal>,
    orbits: HashMap<u32, (String, String)>,
    far: HashMap<(u32, u32), f64>,
}

fn rows(answer: &Value) -> Result<&Vec<Value>, String> {
    answer["data"].as_array().filter(|_| answer["status"] == "ok").ok_or_else(|| BROKEN.into())
}
pub const BROKEN: &str = "UEX a répondu quelque chose que je ne comprends pas. Réessaie plus tard.";

fn number(v: &Value) -> f64 {
    v.as_f64().or_else(|| v.as_str()?.parse().ok()).filter(|n: &f64| n.is_finite()).unwrap_or(0.)
}

/// Sans casse, accents, espaces ni « system » : « Area18 » et « Area 18 » se valent.
fn key(name: &str) -> String {
    plain(name).split_whitespace().filter(|w| !["system", "systeme"].contains(w)).collect()
}

impl Market {
    pub fn set_prices(&mut self, answer: &Value) -> Result<(), String> {
        self.prices = rows(answer)?.iter().map(|p| Price {
            good: p["commodity_name"].as_str().unwrap_or_default().into(),
            terminal: number(&p["id_terminal"]) as u32,
            buy: number(&p["price_buy"]),
            sell: number(&p["price_sell"]),
            stock_buy: number(&p["status_buy"]) as u8,
            stock_sell: number(&p["status_sell"]) as u8,
            seen: number(&p["date_modified"]) as i64,
        }).filter(|p| !p.good.is_empty()).collect();
        Ok(())
    }

    pub fn set_terminals(&mut self, answer: &Value) -> Result<(), String> {
        let word = |v: &Value| v.as_str().unwrap_or_default().trim().to_owned();
        self.terminals = rows(answer)?.iter().filter(|t| number(&t["is_available_live"]) == 1.).map(|t| (number(&t["id"]) as u32, Terminal {
            place: word(&t["displayname"]),
            system: word(&t["star_system_name"]),
            planet: word(&t["planet_name"]),
            moon: word(&t["moon_name"]),
            names: ["displayname", "nickname", "city_name", "space_station_name", "outpost_name"].iter().map(|k| key(t[*k].as_str().unwrap_or_default())).filter(|n| !n.is_empty()).collect(),
            orbit: number(&t["id_orbit"]) as u32,
            faction: word(&t["faction_name"]),
        })).collect();
        Ok(())
    }

    pub fn add_distances(&mut self, answer: &Value) -> Result<(), String> {
        for d in rows(answer)? {
            let (a, b) = (number(&d["id_orbit_origin"]) as u32, number(&d["id_orbit_destination"]) as u32);
            for (id, orbit, system) in [(a, "orbit_origin_name", "star_system_origin_name"), (b, "orbit_destination_name", "star_system_destination_name")] {
                self.orbits.entry(id).or_insert_with(|| (key(d[orbit].as_str().unwrap_or_default()), key(d[system].as_str().unwrap_or_default())));
            }
            let far = number(&d["distance"]);
            self.far.insert((a, b), far);
            self.far.entry((b, a)).or_insert(far);
        }
        Ok(())
    }

    /// Les marchandises qu'on peut vendre quelque part, pour la liste de l'onglet.
    pub fn sellable(&self) -> Vec<Good> {
        let mut names: Vec<&str> = self.prices.iter().filter(|p| p.sell > 0.).map(|p| p.good.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        let mut out: Vec<Good> = names.into_iter().map(|n| Good { id: n.into(), name: french(n) }).collect();
        out.sort_by_key(|g| plain(&g.name));
        out
    }

    fn spot(&self, here: &Here) -> Option<Spot> {
        let system = here.path.first().map(|s| key(s))?;
        let near = || self.terminals.values().filter(|t| key(&t.system) == system);
        for name in here.path.iter().skip(1).rev().map(|n| key(n)).filter(|n| !n.is_empty()) {
            if let Some(t) = near().find(|t| t.names.contains(&name)) {
                return Some(Spot { system: system.clone(), orbit: t.orbit, moon: key(&t.moon), place: name });
            }
            if let Some(t) = near().find(|t| key(&t.moon) == name) {
                return Some(Spot { system: system.clone(), orbit: t.orbit, moon: name, place: String::new() });
            }
            if let Some((id, _)) = self.orbits.iter().find(|(_, (orbit, s))| *orbit == name && *s == system) {
                return Some(Spot { system: system.clone(), orbit: *id, moon: String::new(), place: String::new() });
            }
            if let Some(t) = near().find(|t| key(&t.planet) == name) {
                return Some(Spot { system: system.clone(), orbit: t.orbit, moon: String::new(), place: String::new() });
            }
        }
        None
    }

    /// En millions de kilomètres, à peu près : assez pour dire lequel est le plus proche.
    fn way(&self, spot: &Spot, t: &Terminal) -> Option<f64> {
        if !spot.place.is_empty() && t.names.contains(&spot.place) {
            return Some(0.);
        }
        if t.orbit == spot.orbit {
            return Some(if !spot.moon.is_empty() && key(&t.moon) == spot.moon { 0.01 } else { 0.1 });
        }
        // UEX ne compte pas le saut entre deux systèmes : sans ça, Pyro paraît plus près que la planète d'à côté.
        let jump = if key(&t.system) == spot.system { 0. } else { 1_000. };
        self.far.get(&(spot.orbit, t.orbit)).copied().filter(|d| *d > 0.).map(|d| d + jump)
    }

    fn offer(&self, p: &Price, side: Side, spot: Option<&Spot>, now: i64) -> Option<Offer> {
        let t = self.terminals.get(&p.terminal)?;
        let (price, stock) = match side { Side::Sell => (p.sell, p.stock_sell), Side::Buy => (p.buy, p.stock_buy) };
        let days = ((now - p.seen) / 86_400).max(0);
        // Un lieu plein n'achète plus, un lieu vide ne vend plus, et un prix de trois mois ne veut plus rien dire.
        if price <= 0. || days > 90 || (side == Side::Sell && stock == 7) || (side == Side::Buy && stock == 1) {
            return None;
        }
        let tight = match side { Side::Sell => stock >= 5, Side::Buy => stock == 2 };
        Some(Offer { place: t.place.clone(), system: t.system.clone(), around: if t.moon.is_empty() { t.planet.clone() } else { t.moon.clone() }, law: law(&t.system, &t.faction), price, days, tight, far: spot.and_then(|s| self.way(s, t)), nearest: false })
    }

    /// Tous les lieux possibles, du meilleur prix au moins bon ; à prix égal, le plus proche d'abord.
    pub fn offers(&self, name: &str, side: Side, here: &Here, now: i64) -> Vec<Offer> {
        let spot = self.spot(here);
        let exact = self.prices.iter().any(|p| p.good == name);
        let mut out: Vec<Offer> = self.prices.iter()
            .filter(|p| if exact { p.good == name } else { p.good.split(" (").next() == Some(name) })
            .filter_map(|p| self.offer(p, side, spot.as_ref(), now)).collect();
        sort(&mut out, side, here);
        out
    }

    /// Où vendre toute la soute au même endroit : du meilleur total au moins bon.
    pub fn whole(&self, hold: &[Load], here: &Here, now: i64) -> Vec<Whole> {
        let mut places: Vec<Whole> = Vec::new();
        for load in hold {
            for offer in self.offers(&load.id, Side::Sell, here, now) {
                let worth = offer.price * f64::from(load.scu.max(1));
                match places.iter_mut().find(|p| p.offer.place == offer.place && p.offer.system == offer.system) {
                    Some(place) => {
                        place.offer.price += worth;
                        place.takes += 1;
                        place.offer.days = place.offer.days.max(offer.days);
                        place.offer.tight |= offer.tight;
                    }
                    None => places.push(Whole { offer: Offer { price: worth, nearest: false, ..offer }, takes: 1 }),
                }
            }
        }
        places.sort_by(|a, b| b.offer.price.total_cmp(&a.offer.price).then(closer(&a.offer, &b.offer)));
        mark(places.iter_mut().map(|p| &mut p.offer), here);
        places
    }
}

fn closer(a: &Offer, b: &Offer) -> std::cmp::Ordering {
    a.far.unwrap_or(f64::MAX).total_cmp(&b.far.unwrap_or(f64::MAX))
}

/// Le plus proche ; si l'on ne connaît que le système, le meilleur de ce système.
fn mark<'a>(offers: impl Iterator<Item = &'a mut Offer>, here: &Here) {
    let system = here.path.first().map(|s| key(s));
    let mut offers: Vec<&mut Offer> = offers.collect();
    let known = offers.iter().any(|o| o.far.is_some());
    let first = if known {
        offers.iter_mut().filter(|o| o.far.is_some()).min_by(|a, b| closer(a, b))
    } else {
        offers.iter_mut().find(|o| Some(key(&o.system)) == system)
    };
    if let Some(first) = first {
        first.nearest = true;
    }
}

fn sort(offers: &mut Vec<Offer>, side: Side, here: &Here) {
    offers.sort_by(|a, b| if side == Side::Sell { b.price.total_cmp(&a.price) } else { a.price.total_cmp(&b.price) }.then(a.tight.cmp(&b.tight)).then(closer(a, b)));
    // Un même lieu a parfois deux comptoirs : on garde le meilleur.
    let mut seen = std::collections::HashSet::new();
    offers.retain(|o| seen.insert((o.place.clone(), o.system.clone())));
    mark(offers.iter_mut(), here);
}

struct Spot {
    system: String,
    orbit: u32,
    moon: String,
    place: String,
}

/// Où l'on est, du système au lieu précis. Reste sur ce PC.
#[derive(Default, Clone)]
pub struct Here {
    pub path: Vec<String>,
}

impl Here {
    pub fn of(view: &View) -> Self {
        Self { path: view.path.clone() }
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct Good {
    pub id: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Load {
    pub id: String,
    /// 0 : quantité non dite.
    pub scu: u32,
}

#[derive(Serialize, Clone, Debug)]
pub struct Offer {
    pub place: String,
    pub system: String,
    pub around: String,
    pub law: Law,
    pub price: f64,
    pub days: i64,
    /// Bientôt plein (vente) ou presque vide (achat).
    pub tight: bool,
    pub far: Option<f64>,
    pub nearest: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct Whole {
    #[serde(flatten)]
    pub offer: Offer,
    /// Combien des marchandises transportées ce lieu achète.
    pub takes: usize,
}

// — Sécurisé ou non —

/// « Sécurisé » veut dire qu'une loi protège, jamais qu'on ne risque rien.
#[derive(Serialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Law {
    #[default]
    Unknown,
    Safe,
    /// Un groupe local fait sa loi (Levski, stations de Pyro…).
    Local,
    None,
}

/// La loi d'un lieu de vente, selon qui le tient.
fn law(system: &str, faction: &str) -> Law {
    match key(faction).as_str() {
        "unitedempireofearth" => Law::Safe,
        "" if key(system) == "stanton" => Law::Safe,
        "peoplesalliance" | "citizensforprosperity" => Law::Local,
        _ => Law::None,
    }
}

/// La loi là où se trouve le joueur, selon le jeu.
pub fn law_here(system: Option<&str>, jurisdiction: Option<&str>) -> Law {
    match (system.map(key).as_deref(), jurisdiction.map(key).as_deref()) {
        (None, _) => Law::Unknown,
        (_, None) => Law::None,
        (_, Some("uee" | "unitedempireofearth")) | (Some("stanton"), Some(_)) => Law::Safe,
        (_, Some(_)) => Law::Local,
    }
}

/// « Pyro, c'est sécurisé ? » ou « On est en zone sécurisée ? »
pub fn safety(text: &str, view: &View) -> Option<String> {
    let said = format!(" {} ", plain(text));
    let has = |list: &[&str]| list.iter().any(|w| said.contains(&format!(" {w} ")));
    if !has(&["securise", "securisee", "securises", "securisees", "sans loi", "zone de non droit", "zone sure", "systeme sur", "en securite"]) {
        return None;
    }
    for (name, reply) in [
        ("stanton", "Stanton est sécurisé : la loi de l'UEE s'applique. Mais une attaque reste possible."),
        ("pyro", "Pyro n'est pas sécurisé : aucune police, des gangs et des groupes locaux. Reste sur tes gardes."),
        ("nyx", "Nyx n'est pas sécurisé. Seuls certains lieux, comme Levski, ont leur propre loi."),
    ] {
        if has(&[name]) {
            return Some(reply.into());
        }
    }
    Some(match (view.law, view.jurisdiction.as_deref()) {
        (Law::Unknown, _) => "Je ne sais pas où tu es, je ne peux pas te dire.".into(),
        (Law::Safe, who) => format!("Oui, ici la loi s'applique{}. Mais une attaque reste possible.", who.map(|w| format!(" : {w}")).unwrap_or_default()),
        (Law::Local, who) => format!("Pas vraiment : ici, c'est la loi de {}.", who.unwrap_or("quelqu'un d'autre")),
        (Law::None, _) => "Non, ici aucune loi ne s'applique. Reste sur tes gardes.".into(),
    })
}

// — Les réponses —

/// « 130 000 »
pub fn money(n: f64) -> String {
    let digits = format!("{:.0}", n.max(0.));
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// « Orison : 130 000 le SCU ». La sécurité se lit à l'écran : à la voix, elle alourdit la réponse.
fn line(o: &Offer, unit: &str, side: Side) -> String {
    let mut out = format!("{} : {}{unit}", o.place, money(o.price));
    if o.tight {
        out += if side == Side::Sell { ", mais bientôt plein" } else { ", mais presque épuisé" };
    }
    if o.days > 7 {
        out += &format!(", prix vu il y a {} jours", o.days);
    }
    out
}

/// Le meilleur prix de chaque système, puis le lieu le plus proche.
fn best(offers: &[Offer], unit: &str, side: Side, wanted: &Wanted) -> String {
    if wanted.near {
        return match offers.iter().find(|o| o.nearest) {
            Some(o) if o.far.is_some() => format!("Le plus proche est {}, sur {}.", line(o, unit, side), o.system),
            Some(o) => format!("Au mieux dans ton système, {}.", line(o, unit, side)),
            None => format!("Je ne sais pas où tu es. Au mieux, {}, sur {}.", line(&offers[0], unit, side), offers[0].system),
        };
    }
    // Toujours dans le même ordre, plus facile à suivre à l'oreille.
    let rank = |system: &str| ["stanton", "pyro", "nyx"].iter().position(|s| *s == key(system)).unwrap_or(3);
    let mut systems: Vec<&str> = offers.iter().map(|o| o.system.as_str()).collect();
    systems.sort_by_key(|s| (rank(s), *s));
    systems.dedup();
    // Déjà classés du meilleur au moins bon : le premier de chaque système suffit.
    let tops: Vec<&Offer> = systems.iter().filter_map(|s| offers.iter().find(|o| o.system == *s)).collect();
    let mut out: Vec<String> = tops.iter().enumerate().map(|(i, o)| format!("Sur {}, le meilleur prix est à {}.", o.system, line(o, if i == 0 { unit } else { "" }, side))).collect();
    if let Some(near) = offers.iter().find(|o| o.nearest && o.far.is_some()) {
        if !tops.iter().any(|t| t.nearest) {
            out.push(format!("Le plus proche de toi est {}.", line(near, "", side)));
            // Le détour vaut-il le coup, dans le même système ?
            if let Some(top) = tops.iter().find(|t| t.system == near.system) {
                let gap = (top.price - near.price).abs();
                out.push(if gap < near.price * 0.03 && near.tight && !top.tight {
                    format!("Si ça ne passe pas là, va à {}, c'est presque le même prix.", top.place)
                } else if gap < near.price * 0.03 {
                    "C'est presque le même prix, pas la peine d'aller plus loin.".into()
                } else if side == Side::Sell {
                    format!("Va plutôt à {}, tu gagneras {} de plus{}.", top.place, money(gap), unit.replace(" le", " par"))
                } else {
                    format!("Va plutôt à {}, tu paieras {} de moins{}.", top.place, money(gap), unit.replace(" le", " par"))
                });
            }
        } else if near.far.is_some_and(|f| f <= 0.1) {
            out.push(if near.far == Some(0.) { "Tu es déjà au bon endroit.".into() } else { format!("{} est tout près de toi.", near.place) });
        } else if tops.len() > 1 {
            out.push(format!("Le plus proche de toi est {}.", near.place));
        }
    }
    out.join(" ")
}

/// Ne garde que ce qui est demandé, et retrouve le plus proche parmi ce qui reste. Rien ne convient : « None ».
fn keep(offers: &[Offer], wanted: &Wanted, here: &Here) -> Option<Vec<Offer>> {
    let mut out: Vec<Offer> = offers.iter().filter(|o| wanted.keeps(o)).cloned().collect();
    out.iter_mut().for_each(|o| o.nearest = false);
    mark(out.iter_mut(), here);
    (!out.is_empty()).then_some(out)
}

pub fn answer(market: &Market, name: &str, side: Side, wanted: &Wanted, here: &Here, now: i64) -> String {
    let offers = market.offers(name, side, here, now);
    let said = french(name);
    let verb = if side == Side::Sell { "en vendre" } else { "en acheter" };
    if offers.is_empty() {
        let traded = |p: &Price| if side == Side::Sell { p.sell } else { p.buy } > 0.;
        let known: Vec<&Price> = market.prices.iter().filter(|p| p.good.split(" (").next() == name.split(" (").next()).collect();
        // Certaines marchandises ne s'achètent, ou ne se vendent, dans aucun comptoir.
        return match (known.iter().any(|p| traded(p)), side) {
            (false, Side::Buy) if !known.is_empty() => format!("{said} : aucun comptoir n'en vend. Tu peux seulement en revendre."),
            (false, Side::Sell) if !known.is_empty() => format!("{said} : aucun comptoir n'en achète."),
            _ => format!("{said} : je ne trouve aucun lieu où {verb} en ce moment."),
        };
    }
    match keep(&offers, wanted, here) {
        Some(kept) => format!("{said}, {}{}. {}", if side == Side::Sell { "à la vente" } else { "à l'achat" }, if wanted.safe { " en zone sécurisée" } else { "" }, best(&kept, " le SCU", side, wanted)),
        None => format!("{said} : aucun lieu où {verb}{}. {}", wanted.said(), best(&offers, " le SCU", side, &Wanted { near: wanted.near, ..Wanted::default() })),
    }
}

pub const EMPTY_HOLD: &str = "Je ne sais pas ce que tu transportes : le jeu ne me le dit pas. Dis-moi par exemple « je transporte 40 SCU de titane », ou remplis l'onglet Commerce.";

pub fn answer_hold(market: &Market, hold: &[Load], wanted: &Wanted, here: &Here, now: i64) -> String {
    match hold {
        [] => EMPTY_HOLD.into(),
        [one] => answer(market, &one.id, Side::Sell, wanted, here, now),
        many => {
            let mut places = market.whole(many, here, now);
            if places.iter().any(|p| wanted.keeps(&p.offer)) {
                places.retain(|p| wanted.keeps(&p.offer));
            } else {
                return format!("Aucun lieu n'achète ta cargaison{}.", if *wanted == Wanted::default() { " en ce moment".into() } else { wanted.said() });
            }
            let all = places.iter().filter(|p| p.takes == many.len()).count();
            let offers: Vec<Offer> = places.into_iter().filter(|p| all == 0 || p.takes == many.len()).map(|p| p.offer).collect();
            let start = if all == 0 { "Aucun lieu n'achète tout. Au mieux, pour une partie :" } else { "Pour tout vendre au même endroit :" };
            // Le plus proche peut avoir été écarté : on le recherche parmi ceux qui restent.
            let mut offers = offers;
            offers.iter_mut().for_each(|o| o.nearest = false);
            mark(offers.iter_mut(), here);
            format!("{start} {}", best(&offers, " au total", Side::Sell, wanted))
        }
    }
}
