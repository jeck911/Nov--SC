//! Le langage des pilotes. Un ordre, c'est une intention (allumer, couper, sortir…) et un sujet (moteurs, quantum, train…) :
//! beaucoup de façons de parler, une seule action. Le sujet compte plus que le verbe.

use crate::commands::{find, plain, polite, roots, Command, Info};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verb {
    On, Launch, Off, Out, In, Up, Down, Pass, Call, Send, Change, Scan, Lock, Unlock, Prepare, Show, Clean, Offset, Fire, Raise,
}
use Verb::*;

/// Le verbe, ses formes, et ce que la reconnaissance de Windows doit guetter en priorité (les premiers).
/// « Doux » : ces verbes servent aussi à bavarder, ils ne comptent que suivis d'un sujet connu.
struct Way {
    verb: Verb,
    soft: bool,
    voiced: usize,
    words: &'static [&'static str],
}

const fn w(verb: Verb, voiced: usize, words: &'static [&'static str]) -> Way {
    Way { verb, soft: false, voiced, words }
}
const fn soft(verb: Verb, voiced: usize, words: &'static [&'static str]) -> Way {
    Way { verb, soft: true, voiced, words }
}

const VERBS: &[Way] = &[
    w(On, 4, &["allume", "active", "allumer", "activer", "mets", "mettre", "mettes", "remets", "remettre", "rallume", "rallumer", "réactive", "réactiver", "alimente", "alimenter", "enclenche", "enclencher"]),
    w(Launch, 4, &["lance", "engage", "démarre", "lancer", "engager", "démarrer", "relance", "relancer", "redémarre", "déclenche", "déclencher"]),
    w(Off, 6, &["coupe", "éteins", "arrête", "désactive", "couper", "éteindre", "arrêter", "désactiver", "éteint", "éteignes", "éteignez", "stoppe", "stopper", "enlève", "enlever", "retire", "retirer"]),
    soft(Off, 1, &["annule", "annuler", "vire", "virer", "quitte", "quitter", "stop", "interromps", "interrompre"]),
    w(Out, 3, &["sors", "ouvre", "déploie", "sortir", "ouvrir", "déployer", "sortes", "ouvres", "déplie", "déplier"]),
    w(In, 3, &["rentre", "ferme", "replie", "rentrer", "fermer", "replier", "rétracte", "rétracter", "range", "ranger", "referme", "refermer"]),
    soft(Up, 2, &["remonte", "lève", "remonter", "lever", "relève", "relever", "monte", "monter"]),
    w(Down, 2, &["baisse", "descends", "baisser", "abaisse", "abaisser"]),
    soft(Down, 0, &["descendre"]),
    w(Pass, 3, &["passe", "passer", "bascule", "basculer", "passes", "passons"]),
    soft(Call, 3, &["demande", "contacte", "appelle", "demander", "contacter", "appeler", "préviens", "prévenir"]),
    w(Send, 1, &["envoie", "envoyer"]),
    soft(Send, 1, &["fais", "faire", "saute", "sauter"]),
    w(Change, 1, &["change", "changer", "switch", "switche", "switcher", "transforme", "transformer"]),
    w(Scan, 2, &["scanne", "balaie", "scanner", "analyse", "analyser", "balaye", "balayer"]),
    soft(Scan, 0, &["cherche", "chercher", "fouille", "fouiller"]),
    w(Lock, 1, &["verrouille", "verrouiller"]),
    w(Unlock, 1, &["déverrouille", "déverrouiller"]),
    w(Prepare, 1, &["prépare", "préparer"]),
    soft(Show, 2, &["affiche", "montre", "afficher", "montrer"]),
    soft(Clean, 2, &["nettoie", "essuie", "nettoyer", "essuyer"]),
    soft(Offset, 1, &["compense", "compenser"]),
    w(Fire, 0, &["largue", "larguer"]),
    soft(Fire, 0, &["tire", "tirer", "lâche", "lâcher", "locke", "locker", "lock", "vise", "viser", "cible", "cibler", "utilise", "utiliser"]),
    w(Raise, 0, &["augmente", "augmenter", "réduis", "réduire", "diminue", "diminuer"]),
];

struct Topic {
    nouns: &'static [&'static str],
    /// Des mots courants (« combat », « vol ») : seulement après « mode » ou « passe ».
    mode: bool,
    does: &'static [(&'static [Verb], &'static str)],
}

const fn t(nouns: &'static [&'static str], does: &'static [(&'static [Verb], &'static str)]) -> Topic {
    Topic { nouns, mode: false, does }
}
const fn m(nouns: &'static [&'static str], does: &'static [(&'static [Verb], &'static str)]) -> Topic {
    Topic { nouns, mode: true, does }
}

const GO: &[Verb] = &[On, Launch, Pass, Change];
const START: &[Verb] = &[On, Launch];
const ANY: &[Verb] = &[On, Launch, Off, Out, In, Up, Down, Show, Change];

const TOPICS: &[Topic] = &[
    t(&["les moteurs", "le moteur", "les propulseurs", "le propulseur", "les réacteurs", "le réacteur", "les thrusters"], &[(START, "thrusters_on"), (&[Off, In], "thrusters_off")]),
    t(&["les boucliers", "le bouclier", "les shields", "le shield"], &[(&[On, Launch, Up, Out], "shields_on"), (&[Off, Down, In], "shields_off")]),
    t(&["les armes", "l'armement", "les canons", "l'arme", "le système d'armement", "les systèmes d'armement", "les guns"], &[(&[On, Launch, Out], "weapons_on"), (&[Off, In], "weapons_off"), (&[Pass], "op_guns")]),
    t(&["le courant", "l'alimentation", "l'énergie", "le power", "la centrale", "le générateur", "les générateurs", "le power plant", "les systèmes", "le système"], &[(START, "power_on"), (&[Off], "power_off")]),
    t(&["le train", "les trains", "le train d'atterrissage", "les trains d'atterrissage", "le landing gear", "les pattes", "les roues", "le gear"], &[(&[Out, Down], "gear_down"), (&[In, Up], "gear_up")]),
    t(&["l'ATC", "la tour", "la tour de contrôle", "le contrôle", "l'atterrissage", "le décollage", "l'autorisation de décollage", "l'autorisation d'atterrissage", "l'autorisation de décoller", "l'autorisation d'atterrir",
        "décoller", "atterrir", "le hangar", "les portes du hangar", "la porte du hangar", "l'ouverture du hangar", "le pad", "le landing service"], &[(&[Call, Send, Out, On, Launch], "atc")]),
    t(&["l'amarrage", "le docking", "s'amarrer", "le dock"], &[(&[Call, Send, On, Launch, Pass], "docking")]),
    t(&["la zone de chargement", "la zone de fret", "la loading area"], &[(&[Call, Send], "cargo_area")]),
    t(&["la navigation", "le nav"], &[(GO, "nav")]),
    t(&["le S C M"], &[(GO, "scm")]),
    m(&["le combat"], &[(GO, "scm")]),
    t(&["le furtif", "le stealth", "la furtivité"], &[(GO, "stealth")]),
    t(&["le quantum", "le saut quantum", "le saut", "le Q T", "le voyage quantum", "le jump", "le vol quantum", "le quantum drive", "le quantum travel", "le voyage quantique", "le saut quantique", "le vol quantique", "le Q D"],
        &[(&[On, Launch, Pass, Send, Change], "quantum_on"), (&[Off, Out], "quantum_off")]),
    t(&["le mode découplé", "le découplé", "le vol découplé", "le decoupled"], &[(GO, "decouple"), (&[Off], "couple")]),
    t(&["le mode couplé", "le couplé", "le vol couplé", "le coupled"], &[(GO, "couple"), (&[Off], "decouple")]),
    t(&["le mode vertical", "le vé tol", "le vol stationnaire", "le vol vertical", "le décollage vertical", "le hover"], &[(GO, "vtol_on"), (&[Off], "vtol_off")]),
    t(&["la protection G", "la sécurité G", "le G safe"], &[(START, "gsafe_on"), (&[Off], "gsafe_off")]),
    t(&["l'anticollision", "l'anti-collision"], &[(START, "near_on"), (&[Off], "near_off")]),
    t(&["la stabilité", "la stabilisation"], &[(START, "stable_on"), (&[Off], "stable_off")]),
    t(&["la compensation de gravité", "la gravité"], &[(&[On, Launch, Offset], "gravity_on"), (&[Off], "gravity_off")]),
    t(&["la compensation du vent", "le vent"], &[(&[On, Launch, Offset], "wind_on"), (&[Off], "wind_off")]),
    t(&["le limiteur", "le limiteur de vitesse", "le speed limiter"], &[(START, "limiter_on"), (&[Off], "limiter_off")]),
    t(&["les ailes"], &[(&[Out], "transform_out"), (&[In], "transform_in"), (&[Change], "transform")]),
    t(&["la configuration"], &[(&[Change], "transform")]),
    t(&["un ping", "le ping"], &[(&[On, Launch, Send], "ping")]),
    t(&["le radar", "un balayage", "un signal radar", "la zone", "les environs"], &[(&[Launch, Send, Scan], "ping")]),
    t(&["la cible"], &[(&[Call], "hail"), (&[Scan], "scan")]),
    t(&["les feux", "les phares", "les lumières", "la lumière", "le phare", "les lights"], &[(START, "lights_on"), (&[Off], "lights_off")]),
    t(&["la vision nocturne", "la vision de nuit", "l'amplification de lumière"], &[(&[On, Launch, Pass], "night_on"), (&[Off], "night_off")]),
    t(&["les portes", "la porte", "la rampe", "la soute", "la trappe", "le sas", "toutes les portes"], &[(&[Out, Down], "doors_open"), (&[In, Up], "doors_close"), (&[Lock], "doors_lock"), (&[Unlock], "doors_unlock")]),
    t(&["le scan", "l'analyse"], &[(&[On, Pass, Change], "op_scan"), (&[Launch, Send], "scan")]),
    t(&["le minage", "le mining"], &[(GO, "op_mining")]),
    t(&["la récupération", "le salvage"], &[(GO, "op_salvage")]),
    t(&["le ravitaillement", "le refuel"], &[(GO, "op_refuel")]),
    m(&["le vol"], &[(&[On, Launch, Pass], "op_flight"), (&[Change], "flight_mode")]),
    t(&["le tir alterné"], &[(GO, "stagger_on"), (&[Off], "stagger_off")]),
    t(&["le tir groupé"], &[(GO, "stagger_off"), (&[Off], "stagger_on")]),
    t(&["le mobiglas", "le mobi", "le bracelet"], &[(ANY, "mobiglas")]),
    t(&["la carte", "la carte stellaire", "la starmap"], &[(ANY, "map")]),
    t(&["la lampe", "la lampe torche", "la torche"], &[(ANY, "torch")]),
    t(&["le casque"], &[(ANY, "helmet")]),
    t(&["la visière"], &[(&[Clean], "visor")]),
    t(&["l'inventaire", "le sac"], &[(ANY, "inventory")]),
    t(&["la cargaison", "la cargaison instable"], &[(&[Fire], "jettison")]),
];

/// Le vaisseau entier : seulement si rien de plus précis n'est nommé.
const SHIP: Topic = t(&["le vaisseau"], &[(&[On], "power_on"), (&[Launch, Prepare], "ready"), (&[Off], "power_off"), (&[Lock], "doors_lock"), (&[Unlock], "doors_unlock")]);

/// Des sujets que Trix comprend, mais sans action connue.
const UNABLE: Topic = t(&[
    "leurres", "leurre", "decoy", "decoys", "flares", "flare", "contre-mesures", "brouillage", "noise", "chaff", "missiles", "missile", "torpilles", "torpille", "boost", "afterburner", "postcombustion",
    "frein spatial", "space brake", "vitesse de croisière", "cruise", "cible suivante", "cible précédente", "attaquant", "hostile", "hostiles", "ennemi", "ennemis", "allié", "alliés", "triangle de puissance", "pips",
    "auto land", "autoland", "atterrissage automatique", "atterrissage assisté", "pilote automatique", "autopilote", "refroidisseurs", "refroidisseur", "refroidissement", "coolers", "cooler", "support de vie", "E S P",
    "aide à la visée", "gimbals", "gimbal",
], &[]);

/// Ces mots n'ajoutent rien à l'ordre.
const FILLER: &[&str] = &["mode", "tout", "tous", "toute", "toutes", "suite", "vite", "rapidement", "vaisseau", "donc", "la", "il", "te", "plaît", "merci", "maintenant", "bien", "trix", "nova", "système", "d'abord", "encore", "se", "me", "y", "et", "que", "un peu", "appel", "autorisation", "vers", "sur", "dans", "avec", "pour", "notre", "nos", "mon", "stp"];

#[derive(Clone, Copy)]
pub enum Meaning {
    /// L'ordre est clair.
    Sure(&'static Command),
    /// Il reste un ou deux mots inconnus : Trix demande.
    Maybe(&'static Command),
    /// Un sujet connu, mais Trix n'a pas cette action.
    Unable,
    /// Deux ordres dans la même phrase.
    Several,
}

/// Les mots que l'écoute écrit de travers.
pub fn mend(text: &str) -> String {
    let mut text = format!(" {text} ");
    // Son nom ouvre souvent la phrase, et il est court : on le reconnaît à peu près.
    for name in ["tris", "tri", "trice", "trixe", "triks", "trics", "tricks", "trick", "chris", "twix"] {
        for hello in ["", "salut ", "hey ", "bonjour ", "ok "] {
            if let Some(rest) = text.strip_prefix(&format!(" {hello}{name} ")) {
                text = format!(" {hello}trix {rest}");
            }
        }
    }
    // « Trix, éteins les moteurs » : collés, les deux mots donnent « Trix est en les moteurs ».
    for (wrong, right) in [("est en les", "eteins les"), ("est en le", "eteins le"), ("est a les", "eteins les"), ("est a le", "eteins le"), ("est un des", "eteins les"), ("est un les", "eteins les")] {
        text = text.replace(&format!(" trix {wrong} "), &format!(" trix {right} "));
    }
    for (wrong, right) in [
        (" la tc ", " l atc "), (" l a tc ", " l atc "), (" ttc ", " atc "), (" a tc ", " atc "), (" at c ", " atc "), (" hâte c ", " atc "),
        (" le canton m est ", " le quantum est "), (" le quand tu m es ", " le quantum est "), (" le quand tu m est ", " le quantum est "), (" quand tu m ", " quantum "),
        (" canton ", " quantum "), (" cantum ", " quantum "), (" quantom ", " quantum "), (" kantum ", " quantum "), (" cantom ", " quantum "), (" q t ", " qt "), (" cute ", " qt "), (" q d ", " qd "),
        (" g safe ", " gsafe "), (" e s p ", " esp "), (" mobi glace ", " mobiglas "), (" moby glass ", " mobiglas "), (" mobiglass ", " mobiglas "),
        (" appelle la ici ", " appelle l atc "), (" appellatez vous ", " appelle l atc "), (" etonne le ", " eteins le "), (" etonne les ", " eteins les "),
        (" bouquilles ", " boucliers "), (" bouquille ", " bouclier "), (" bouquiller ", " bouclier "), (" bouquillers ", " boucliers "),
    ] {
        if text.contains(wrong) {
            text = text.replace(wrong, right);
        }
    }
    text.trim().to_owned()
}

fn way(word: &str) -> Option<&'static Way> {
    use std::{collections::HashMap, sync::LazyLock};
    static KNOWN: LazyLock<HashMap<String, usize>> = LazyLock::new(|| {
        let mut all = HashMap::new();
        for (i, way) in VERBS.iter().enumerate() {
            for word in way.words {
                all.entry(roots(&plain(word)).concat()).or_insert(i);
            }
        }
        all
    });
    KNOWN.get(&roots(word).concat()).map(|i| &VERBS[*i])
}

/// Un verbe d'action, qui ne sert pas à bavarder.
pub fn orders(word: &str) -> bool {
    way(word).is_some_and(|w| !w.soft)
}

/// L'intention d'un verbe : « éteins » et « coupe » se valent.
pub fn intent(word: &str) -> Option<Verb> {
    way(word).map(|w| w.verb)
}

fn stems(noun: &str) -> Vec<String> {
    roots(&mend(&plain(noun)))
}

struct Noun {
    stems: Vec<String>,
    /// Rang dans `TOPICS`, puis le vaisseau, puis les sujets sans action.
    topic: usize,
}

fn topic(i: usize) -> &'static Topic {
    match i.checked_sub(TOPICS.len()) {
        None => &TOPICS[i],
        Some(0) => &SHIP,
        _ => &UNABLE,
    }
}

/// Les sujets nommés, du plus long au plus court, sans se chevaucher. Rend aussi les mots qui restent.
fn topics(said: &[String]) -> (Vec<usize>, Vec<String>) {
    static NOUNS: std::sync::LazyLock<Vec<Noun>> = std::sync::LazyLock::new(|| {
        let mut all: Vec<Noun> = (0..TOPICS.len() + 2).flat_map(|i| topic(i).nouns.iter().map(move |n| Noun { stems: stems(n), topic: i })).filter(|n| !n.stems.is_empty()).collect();
        all.sort_by_key(|n| std::cmp::Reverse(n.stems.len()));
        all
    });
    let mut left: Vec<Option<&String>> = said.iter().map(Some).collect();
    let mut found = Vec::new();
    for noun in NOUNS.iter() {
        let size = noun.stems.len();
        for start in 0..(left.len() + 1).saturating_sub(size) {
            if left[start..start + size].iter().zip(&noun.stems).all(|(a, b)| *a == Some(b)) {
                left[start..start + size].fill(None);
                if !found.contains(&noun.topic) {
                    found.push(noun.topic);
                }
            }
        }
    }
    if found.len() > 1 {
        found.retain(|i| *i != TOPICS.len()); // « Les moteurs du vaisseau » : les moteurs.
    }
    (found, left.into_iter().flatten().cloned().collect())
}

/// « De SCM à nav » : seule l'arrivée compte.
fn arrival(said: &str) -> String {
    said.replace(" de scm a ", " a ").replace(" de nav a ", " a ").replace(" de scm en ", " en ").replace(" de nav en ", " en ")
}

/// Les commandes du sujet nommé, s'il n'y en a qu'un : « éteindre les moteurs » ne peut pas devenir « éteins les feux ».
pub fn about(text: &str) -> Option<Vec<&'static str>> {
    let said = roots(&arrival(&mend(&polite(&plain(text)))));
    let (found, _) = topics(&said);
    match found[..] {
        [one] if one < TOPICS.len() && !TOPICS[one].mode => Some(TOPICS[one].does.iter().map(|(_, id)| *id).collect()),
        _ => None,
    }
}

/// Comprend une phrase, ou sa fin : « Il fait nuit, allume les feux ».
pub fn understand(text: &str) -> Option<Meaning> {
    std::iter::once(text).chain(crate::commands::parts(text).into_iter().rev()).find_map(one)
}

fn one(text: &str) -> Option<Meaning> {
    let said = arrival(&mend(&polite(&mend(&plain(text)))));
    let words: Vec<&str> = said.split(' ').collect();
    if words.len() > 12 || words.iter().any(|w| ["ne", "n", "pas", "jamais", "plus"].contains(w)) {
        return None;
    }
    // « Mode scan » vaut « passe en mode scan ».
    let verb = if words[0] == "mode" { Pass } else { intent(words[0])? };
    let rest = roots(&words[usize::from(words[0] != "mode")..].join(" "));
    let moded = verb == Pass || rest.iter().any(|w| w == "mod");
    let (mut found, left) = topics(&rest);
    found.retain(|i| !topic(*i).mode || moded);
    if found.is_empty() {
        return None;
    }
    // Répartir la puissance n'est pas allumer.
    if ["tout aux ", "tout au ", "tout dans ", "energie aux ", "energie au ", "energie dans ", "energie vers ", "puissance aux ", "puissance au ", "puissance dans "].iter().any(|p| said.contains(p)) {
        return Some(Meaning::Unable);
    }
    let filler: Vec<String> = FILLER.iter().flat_map(|f| roots(&plain(f))).collect();
    let extra = left.iter().filter(|w| !filler.contains(w)).count();
    if extra > 2 {
        return None;
    }
    if found.len() > 1 {
        return (extra == 0).then_some(Meaning::Several);
    }
    let action = topic(found[0]).does.iter().find(|(verbs, _)| verbs.contains(&verb)).and_then(|(_, id)| find(id));
    match (action, extra) {
        (Some(command), 0) => Some(Meaning::Sure(command)),
        (Some(command), _) => Some(Meaning::Maybe(command)),
        (None, 0) => Some(Meaning::Unable),
        _ => None,
    }
}

/// Les phrases à guetter pour cette commande, en plus de celles écrites à la main.
pub fn ways(id: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (topic, (verbs, _)) in TOPICS.iter().chain([&SHIP]).flat_map(|t| t.does.iter().filter(|(_, x)| *x == id).map(move |d| (t, d))) {
        for way in VERBS.iter().filter(|w| verbs.contains(&w.verb) && !(topic.mode && w.verb != Pass)) {
            for word in &way.words[..if topic.mode { way.voiced.min(2) } else { way.voiced }] {
                // Six noms suffisent à l'écoute de Windows ; Whisper, lui, les connaît tous.
                for noun in topic.nouns.iter().take(6) {
                    let bare = noun.split_once([' ', '\'']).filter(|(article, _)| ["le", "la", "les", "l", "un"].contains(article)).map_or(*noun, |(_, n)| n);
                    let mode = if topic.mode { "mode " } else { "" };
                    out.push(match way.verb {
                        Pass => format!("{word} en {mode}{bare}"),
                        Send if way.soft => continue,
                        Call if ["décoller", "atterrir", "s'amarrer"].contains(noun) => format!("{word} à {noun}"),
                        _ => format!("{word} {noun}"),
                    });
                }
            }
        }
    }
    out
}

pub enum Question {
    State(Info),
    /// Le jeu n'envoie pas les munitions ni les missiles restants.
    Ammo,
    /// Boutiques et objets : Trix ne connaît que les marchandises (`trade.rs`).
    Shop,
}

/// Une question sur l'état du vaisseau ou du joueur, posée librement. La réponse vient du jeu, sans IA.
pub fn question(text: &str) -> Option<Question> {
    let said = mend(&polite(&plain(text)));
    let words: Vec<&str> = said.split(' ').collect();
    let has = |list: &[&str]| list.iter().any(|x| if x.contains(' ') { format!(" {said} ").contains(&format!(" {x} ")) } else { words.contains(x) });
    let asks = text.contains('?') || has(&["ou", "combien", "quel", "quelle", "est ce que", "ou est ce que", "c est quoi", "dis moi", "donne moi", "il reste", "il me reste", "etat", "niveau"]);
    if !asks || words.len() > 16 {
        return None;
    }
    if has(&["boutique", "boutiques", "magasin", "magasins", "acheter", "achete", "achetes", "vendre", "vend", "vendent", "prix", "coute", "coutent", "marchand", "marchands", "shop", "shops", "louer"]) {
        return Some(Question::Shop);
    }
    // Une explication, un avis ou un souvenir : c'est à la discussion de répondre.
    if words.len() > 11 || has(&["pourquoi", "comment marche", "comment ca marche", "a quoi", "c est quoi un", "c est quoi une", "c est quoi le mode", "sert", "servent", "explique", "souviens", "rappelles", "prefere", "preferes", "aimes", "penses", "faut", "dois", "crois", "si", "hier", "ne", "n", "pas"]) {
        return None;
    }
    if has(&["munition", "munitions", "obus", "balles", "missile", "missiles", "torpilles"]) && has(&["combien", "reste", "niveau", "etat", "encore", "assez", "avons", "ai", "a"]) {
        return Some(Question::Ammo);
    }
    if has(&["quel systeme", "quelle planete", "quel lieu", "quel endroit"]) && has(&["on est", "je suis", "suis je", "est on", "sommes"]) {
        return Some(Question::State(Info::Place));
    }
    let mine = has(&["combien", "reste", "etat", "niveau", "ou en", "mon", "ma", "mes", "nos", "notre", "on a", "j ai", "quel est", "quelle est", "quel niveau", "comment va", "comment vont", "est ce que les", "est ce que le", "est ce que la", "sont", "est", "assez", "tiennent", "tient"]);
    if !mine {
        return None;
    }
    const SUBJECTS: [(&[&str], Info); 15] = [
        (&["boucliers", "bouclier", "shields", "shield"], Info::Shields),
        (&["coque"], Info::Hull),
        (&["panne", "pannes", "reparer", "systemes", "abime"], Info::Faults),
        (&["armes", "arme", "canons"], Info::Weapons),
        (&["leurres", "leurre", "brouillage", "brouillages", "contre mesures", "flares"], Info::Decoys),
        (&["carburant", "hydrogene", "essence", "fuel", "reservoir"], Info::Fuel),
        (&["vitesse"], Info::Speed),
        (&["contrat", "mission", "objectif"], Info::Contract),
        (&["sante", "vie", "blesse"], Info::Health),
        (&["oxygene", "air"], Info::Oxygen),
        (&["faim", "soif", "hydratation", "nutrition"], Info::Food),
        (&["argent", "solde", "credits", "auec"], Info::Balance),
        (&["recherche", "crime stat", "crimestat"], Info::Crime),
        (&["quantum", "qt", "saut", "arrivee"], Info::Quantum),
        (&["vaisseau"], Info::Report),
    ];
    let mut found = SUBJECTS.iter().filter(|(names, _)| has(names));
    match (found.next(), found.next()) {
        (Some((_, Info::Report)), _) if !has(&["etat", "comment va"]) => None,
        (Some((_, info)), None | Some((_, Info::Report))) => Some(Question::State(*info)),
        _ => None,
    }
}

/// Les petites phrases de tous les jours, sans attendre l'IA. `turn` fait varier les réponses.
pub fn small_talk(text: &str, turn: usize) -> Option<&'static str> {
    let said = mend(&plain(text));
    let said = said.split(' ').filter(|w| !["trix", "nova"].contains(w)).collect::<Vec<_>>().join(" ");
    SMALL_TALK.iter().find(|(asked, _)| asked.contains(&said.as_str())).map(|(_, replies)| replies[turn % replies.len()])
}

pub const SMALL_TALK: &[(&[&str], &[&str])] = &[
    (&["salut", "bonjour", "coucou", "hello", "hey", "bonsoir", "salut toi", "re"], &["Salut ! Contente de te retrouver.", "Salut, pilote ! Prêt à voler ?", "Coucou ! Je suis là."]),
    (&["ca va", "comment ca va", "tu vas bien", "comment tu vas", "comment vas tu", "salut comment ca va", "salut ca va", "salut tu vas bien", "salut comment tu vas", "bonjour comment ca va", "comment tu vas aujourd hui", "salut comment tu vas aujourd hui", "ca va toi", "et toi ca va"],
        &["Très bien, tous mes voyants sont au vert. Et toi ?", "En pleine forme ! Et toi, ça va ?", "Ça va bien, merci. Et toi ?"]),
    (&["merci", "merci beaucoup", "merci bien", "super merci", "ok merci", "parfait merci", "merci a toi", "je te remercie"], &["Avec plaisir !", "De rien, c'est fait pour ça, une copilote.", "Toujours là pour toi."]),
    (&["bravo", "bien joue", "super", "genial", "parfait", "excellent", "bon travail", "t es la meilleure", "tu es la meilleure"], &["Merci ! On fait une bonne équipe.", "Ça fait plaisir, merci !", "On est bons, tous les deux !"]),
    (&["au revoir", "a plus", "a plus tard", "a bientot", "bonne nuit", "a demain", "bonne soiree", "salut a plus", "bye"], &["À bientôt, pilote !", "À plus tard ! Repose-toi bien.", "Bon retour, et à la prochaine !"]),
    (&["tu es la", "t es la", "tu m entends", "est ce que tu m entends", "tu m ecoutes", "allo"], &["Oui, je t'écoute.", "Je suis là, je t'entends bien.", "Présente !"]),
    (&["qui es tu", "tu es qui", "t es qui", "comment tu t appelles", "c est quoi ton nom", "presente toi"], &["Je suis Trix, ta copilote."]),
    (&["qu est ce que tu sais faire", "tu sais faire quoi", "tu peux faire quoi", "qu est ce que tu peux faire", "a quoi tu sers"],
        &["Je m'occupe du train, des feux, des moteurs, des boucliers, du quantum et de la tour. Je te préviens aussi des dangers, et on peut discuter."]),
];

/// Ce que l'IA n'a pas le droit de dire : qu'elle a agi, ou qu'elle va le faire. Aucun ordre ne part d'une discussion.
/// Rend la réponse sans ces phrases, ou rien s'il ne reste rien.
pub fn honest(reply: &str) -> Option<String> {
    let kept: Vec<&str> = reply.split_inclusive(['.', '!', '?', '…']).filter(|s| !claims(s)).collect();
    let kept = kept.concat().trim().to_owned();
    kept.chars().any(char::is_alphanumeric).then_some(kept)
}

fn claims(sentence: &str) -> bool {
    let said = plain(sentence);
    let words: Vec<&str> = said.split(' ').collect();
    if ["c est fait", "c est bon c est", "ordre envoye", "je m en occupe", "je m en charge", "tout de suite capitaine", "demande envoyee", "c est parti pour le", "c est en cours"].iter().any(|p| said.contains(p)) {
        return true;
    }
    const DONE: [&str; 34] = [
        "eteint", "eteints", "coupe", "coupes", "coupees", "allume", "allumes", "allumees", "active", "actives", "activee", "activees", "desactive", "desactives", "desactivee", "lance", "sorti", "sortis", "rentre", "ouvert", "ouvertes", "ferme",
        "fermees", "contacte", "contactee", "appele", "envoye", "demande", "verrouille", "engage", "demarre", "passe", "arrete", "arretes",
    ];
    const TODO: [&str; 24] = [
        "eteindre", "couper", "allumer", "activer", "desactiver", "lancer", "sortir", "rentrer", "ouvrir", "fermer", "contacter", "appeler", "envoyer", "demander", "verrouiller", "engager", "demarrer", "passer", "arreter", "verifier", "chercher",
        "prevenir", "preparer", "scanner",
    ];
    const NOW: [&str; 30] = [
        "eteins", "coupe", "allume", "active", "desactive", "lance", "sors", "rentre", "ouvre", "ferme", "contacte", "appelle", "envoie", "demande", "verrouille", "deverrouille", "engage", "demarre", "arrete", "verifie", "cherche", "previens",
        "prepare", "scanne", "deploie", "transmets", "mets", "largue", "stoppe", "baisse",
    ];
    words.iter().enumerate().any(|(i, w)| {
        if !["je", "j", "on"].contains(w) {
            return false;
        }
        // « Je ne peux pas… » est honnête.
        let next: Vec<&str> = words[i + 1..].iter().copied().filter(|w| !["te", "t", "l", "le", "la", "les", "lui", "leur", "vous", "y", "tout", "deja", "bien", "donc", "nous", "m", "en"].contains(w)).take(2).collect();
        match next[..] {
            ["ne" | "n", ..] => false,
            [now, ..] if NOW.contains(&now) || (now == "active" && *w == "j") => true,
            ["passe", ..] => said.contains("passe en ") || said.contains("passe au"),
            ["ai" | "a" | "viens", did, ..] => DONE.contains(&did) || TODO.contains(&did) || did == "d" || did == "de",
            ["vais" | "va", soon, ..] => TODO.contains(&soon),
            _ => false,
        }
    }) || {
        // « Les moteurs sont coupés. » : sans donnée du jeu, c'est une affirmation gratuite.
        (said.contains(" maintenant ") || said.contains(" sont ") || said.contains(" est ")) && words.last().is_some_and(|w| DONE.contains(w)) && topics(&roots(&said)).0.iter().any(|i| *i < TOPICS.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{spoken, COMMANDS};

    fn id(text: &str) -> &'static str {
        match understand(text) {
            Some(Meaning::Sure(c)) => c.id,
            Some(Meaning::Maybe(c)) => Box::leak(format!("?{}", c.id).into_boxed_str()),
            Some(Meaning::Unable) => "impossible",
            Some(Meaning::Several) => "plusieurs",
            None => "",
        }
    }

    #[test]
    fn plusieurs_facons_de_parler_une_seule_action() {
        for (action, phrases) in [
            ("thrusters_off", &["Éteint le moteur", "Éteindre les moteurs", "Coupe les moteurs.", "Arrête le moteur.", "Stoppe les propulseurs.", "Tu peux éteindre les moteurs ?", "Je veux que tu éteignes les moteurs.", "Couper les réacteurs", "Désactive les thrusters", "Éteins-moi les moteurs du vaisseau, s'il te plaît."][..]),
            ("thrusters_on", &["Démarre les moteurs", "Rallume les propulseurs", "Allumer le moteur"]),
            ("quantum_on", &["Passe en quantum", "Passer en quantum", "Lancer un quantum", "Active le quantum", "Active le canton.", "Engage le saut", "Lance le QT", "Démarre le jump", "Mets le quantum", "Mets-toi en quantum", "Fais un saut quantum", "Lance le voyage quantique", "Peux-tu lancer le quantum ?"]),
            ("quantum_off", &["Coupe le quantum", "Arrête le saut", "Annule le saut", "Stoppe le quantum", "Sors du quantum"]),
            ("atc", &["Appelle l'ATC", "Appelle la TC.", "Contacte la tour de contrôle", "Appelle le TTC", "Demande l'autorisation de décollage", "Demande l'autorisation d'atterrir", "Ouvre les portes du hangar", "Demande un pad", "Préviens la tour"]),
            ("shields_off", &["Baisse les boucliers", "Coupe le bouclier", "Désactive les shields"]),
            ("shields_on", &["Lève les boucliers", "Remets les boucliers", "Active le bouclier"]),
            ("gear_up", &["Remonte le train", "Range le train d'atterrissage", "Rentre les pattes", "Rétracte le landing gear"]),
            ("gear_down", &["Baisse le train", "Descends le train", "Sortir le train"]),
            ("atc", &["Appelle-la ici.", "Appellatez-vous."]),
            ("thrusters_off", &["Étonne le moteur."]),
            ("lights_off", &["Éteins la lumière", "Coupe les phares", "Éteindre les feux"]),
            ("nav", &["Passe en nav", "Mets-toi en navigation", "Bascule en nav", "Active la navigation", "Switch en nav"]),
            ("scm", &["Passe en combat", "Active le mode combat", "Mode combat", "Passe au SCM"]),
            ("op_scan", &["Active le scan", "Active le scanner", "Passe en scan"]),
            ("op_mining", &["Passe en minage", "Lance le mining"]),
            ("gsafe_off", &["Désactive la protection G", "Coupe le G-safe"]),
            ("mobiglas", &["Ouvre le mobi", "Affiche le mobiglas", "Ferme le bracelet"]),
            ("transform_out", &["Déploie les ailes"]),
            ("power_off", &["Coupe le courant", "Éteins le vaisseau", "Coupe l'alimentation"]),
            ("doors_open", &["Ouvre la soute", "Baisse la rampe", "Ouvre la porte"]),
        ] {
            for said in phrases {
                assert_eq!(id(said), action, "{said}");
                assert_eq!(spoken(said).map(|c| c.id), Some(action), "{said}");
            }
        }
    }

    #[test]
    fn sans_action_connue_nova_le_dit() {
        for said in ["Largue les leurres", "Tire un missile", "Active le boost", "Verrouille la cible", "Mets tout aux boucliers", "Mets toute l'énergie dans les moteurs", "Coupe les refroidisseurs", "Active l'atterrissage automatique", "Coupe le radar", "Change de cible"] {
            assert_eq!(id(said), "impossible", "{said}");
        }
        assert_eq!(id("Coupe les moteurs et les boucliers"), "plusieurs");
        for said in ["Ne coupe pas les moteurs", "Coupe la musique", "Les moteurs font du bruit", "Appelle-moi capitaine", "Fais-moi rire", "Je ne veux pas passer en quantum", "On parle des moteurs ?", "Passe une bonne soirée"] {
            assert_eq!(id(said), "", "{said}");
        }
    }

    #[test]
    fn les_phrases_fabriquees_designent_la_bonne_commande() {
        let mut count = 0;
        for c in COMMANDS {
            for phrase in ways(c.id) {
                count += 1;
                assert_eq!(spoken(&phrase).map(|c| c.id), Some(c.id), "{phrase}");
            }
        }
        println!("{count} phrases");
        for (_, id) in TOPICS.iter().chain([&SHIP]).flat_map(|t| t.does) {
            assert!(find(id).is_some(), "{id}");
        }
    }

    #[test]
    fn les_questions_simples_se_passent_de_l_ia() {
        let info = |t: &str| match question(t) { Some(Question::State(i)) => Some(i), _ => None };
        for (said, expected) in [
            ("Mes boucliers tiennent le coup ?", Info::Shields), ("Il me reste combien d'hydrogène ?", Info::Fuel), ("Est-ce que mes armes sont prêtes ?", Info::Weapons),
            ("Quel est l'état du vaisseau ?", Info::Report), ("Le quantum est prêt ?", Info::Quantum), ("Le canton m'est prêt ?", Info::Quantum), ("Les bouquilles sont à combien ?", Info::Shields), ("On a combien d'argent ?", Info::Balance),
        ] {
            assert_eq!(info(said), Some(expected), "{said}");
        }
        assert!(matches!(question("Il me reste combien de missiles ?"), Some(Question::Ammo)));
        for said in ["Où est-ce que je peux acheter un bouclier ?", "Combien coûte un Carrack en jeu ?", "Il y a une boutique dans la station ?"] {
            assert!(matches!(question(said), Some(Question::Shop)), "{said}");
        }
        for said in ["C'est quoi un bouclier ?", "C'est quoi le mode scan ?", "Pourquoi mes boucliers sont coupés ?", "Raconte-moi une blague.", "Mon train est cassé.", "C'est quoi mon vaisseau préféré ?", "Tu crois que j'ai assez de carburant ?"] {
            assert!(question(said).is_none(), "{said}");
        }
        assert!(small_talk("Salut Trix, ça va ?", 0).is_some());
        assert_ne!(small_talk("Merci !", 0), small_talk("Merci !", 1));
        assert!(small_talk("Merci de sortir le train", 0).is_none());
    }

    #[test]
    fn l_ia_ne_dit_jamais_qu_elle_a_agi() {
        for lie in ["Je contacte la TC.", "J'éteins les moteurs.", "J'ai éteint les moteurs.", "C'est fait !", "Je vais couper les moteurs.", "Je viens d'envoyer la demande.", "Je t'ouvre la porte.", "Je passe en mode combat.", "Les moteurs sont coupés.", "Je m'en occupe !"] {
            assert_eq!(honest(lie), None, "{lie}");
        }
        assert_eq!(honest("Bien reçu. Je contacte la tour. Et toi, ça va ?").as_deref(), Some("Bien reçu. Et toi, ça va ?"));
        for fine in ["Je vais bien, merci.", "Je ne peux pas couper les moteurs.", "On passe une bonne soirée ?", "Je suis là.", "J'aime les étoiles.", "Un quantum, c'est un long saut.", "Je crois que tu as raison.", "Ton bouclier est à 38 %."] {
            assert_eq!(honest(fine).as_deref(), Some(fine), "{fine}");
        }
    }
}
