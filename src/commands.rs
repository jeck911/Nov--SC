//! Ce que Nova comprend à l'oral, y compris ce qui n'a pas de bouton à l'écran.

use crate::view::View;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Info {
    Report, Shields, Hull, Fuel, Speed, Place, Contract, Health, Oxygen, Food, Balance, Crime, Quantum,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Noms d'actions du jeu, par ordre de préférence.
    Act(&'static [&'static str]),
    /// Action risquée : il faut dire « confirme ».
    Risky(&'static [&'static str]),
    Ask(Info),
    Wake,
    Confirm,
    Cancel,
}

pub struct Command {
    pub id: &'static str,
    /// Phrase fixe dite quand le jeu a accepté l'action.
    pub reply: &'static str,
    pub phrases: &'static [&'static str],
    pub kind: Kind,
}

const fn c(id: &'static str, reply: &'static str, phrases: &'static [&'static str], kind: Kind) -> Command {
    Command { id, reply, phrases, kind }
}

use Kind::{Act, Ask, Risky};

pub const COMMANDS: &[Command] = &[
    c("wake", "Oui ?", &["Nova"], Kind::Wake),
    c("confirm", "", &["confirme", "je confirme", "oui confirme"], Kind::Confirm),
    c("cancel", "Annulé.", &["annule", "laisse tomber", "non annule"], Kind::Cancel),
    // Vol
    c("ready", "Je prépare le vaisseau.", &["prépare le vaisseau", "prêt au vol", "démarre le vaisseau", "allume tout"], Act(&["v_flightready"])),
    c("gear_down", "Je sors le train.", &["sors le train", "sors les trains", "sors le train d'atterrissage", "sors les trains d'atterrissage", "sortir le train d'atterrissage", "sortir les trains d'atterrissage", "déploie le train d'atterrissage"], Act(&["v_deploy_landing_system"])),
    c("gear_up", "Je rentre le train.", &["rentre le train", "rentre les trains", "rentre le train d'atterrissage", "rentre les trains d'atterrissage", "rentrer le train d'atterrissage", "rentrer les trains d'atterrissage"], Act(&["v_retract_landing_system"])),
    c("atc", "Je contacte la tour.", &["contacte la tour", "contacte l'ATC", "demande l'atterrissage", "demande à atterrir", "demande une autorisation d'atterrissage", "demande à décoller"], Act(&["v_atc_request"])),
    c("cargo_area", "Je demande une zone de chargement.", &["demande une zone de chargement", "demande la zone de fret"], Act(&["v_atc_loading_area_request"])),
    c("docking", "Je demande l'amarrage.", &["demande l'amarrage", "demande à s'amarrer"], Act(&["v_toggle_docking_request"])),
    c("nav", "Je passe en navigation.", &["mode navigation", "passe en navigation", "passe en mode navigation", "mode nav"], Act(&["v_master_mode_set_nav"])),
    c("scm", "Je passe en mode combat.", &["mode combat", "passe en mode combat", "mode S C M", "passe en S C M"], Act(&["v_master_mode_set_scm"])),
    c("quantum", "Je commande le quantum.", &["engage le quantum", "lance le quantum", "saut quantum", "coupe le quantum", "arrête le quantum"], Act(&["v_toggle_qdrive_engagement"])),
    c("vtol_on", "J'active le mode vertical.", &["active le mode vertical", "active le vé tol", "décollage vertical"], Act(&["v_vtol_on"])),
    c("vtol_off", "Je coupe le mode vertical.", &["coupe le mode vertical", "coupe le vé tol"], Act(&["v_vtol_off"])),
    c("decouple", "Vol découplé.", &["mode découplé", "découple le vaisseau", "active le mode découplé"], Act(&["v_ifcs_vector_decoupling_on"])),
    c("couple", "Vol couplé.", &["mode couplé", "couple le vaisseau", "coupe le mode découplé"], Act(&["v_ifcs_vector_decoupling_off"])),
    c("gsafe_on", "J'active la protection G.", &["active la protection G"], Act(&["v_ifcs_gsafe_on"])),
    c("gsafe_off", "Je coupe la protection G.", &["coupe la protection G"], Act(&["v_ifcs_gsafe_off"])),
    c("limiter_on", "J'active le limiteur.", &["active le limiteur", "active le limiteur de vitesse"], Act(&["v_ifcs_speed_limiter_on"])),
    c("limiter_off", "Je coupe le limiteur.", &["coupe le limiteur", "coupe le limiteur de vitesse"], Act(&["v_ifcs_speed_limiter_off"])),
    c("transform", "Je change la configuration.", &["transforme le vaisseau", "change la configuration", "déplie les ailes", "replie les ailes"], Act(&["v_transform_cycle"])),
    c("ping", "Ping envoyé.", &["envoie un ping", "lance un ping", "ping radar", "balaie la zone"], Act(&["v_invoke_ping"])),
    c("hail", "J'appelle la cible.", &["appelle la cible", "contacte la cible", "appelle ce vaisseau"], Act(&["v_target_hail"])),
    // Feux, portes, énergie
    c("lights_on", "J'allume les feux.", &["allume les feux", "allume les phares", "allume les lumières"], Act(&["v_lights_on"])),
    c("lights_off", "J'éteins les feux.", &["éteins les feux", "éteins les phares", "éteins les lumières"], Act(&["v_lights_off"])),
    c("night_on", "Vision nocturne active.", &["active la vision nocturne"], Act(&["v_light_amplification_on"])),
    c("night_off", "Vision nocturne coupée.", &["coupe la vision nocturne"], Act(&["v_light_amplification_off"])),
    c("doors_open", "J'ouvre les portes.", &["ouvre les portes", "ouvre toutes les portes", "ouvre la rampe"], Risky(&["v_open_all_doors"])),
    c("doors_close", "Je ferme les portes.", &["ferme les portes", "ferme toutes les portes", "ferme la rampe"], Act(&["v_close_all_doors"])),
    c("doors_lock", "Je verrouille les portes.", &["verrouille les portes", "verrouille le vaisseau"], Act(&["v_lock_all_doors"])),
    c("doors_unlock", "Je déverrouille les portes.", &["déverrouille les portes", "déverrouille le vaisseau"], Act(&["v_unlock_all_doors"])),
    c("power_on", "J'allume le vaisseau.", &["allume le vaisseau", "mets le courant"], Act(&["v_power_set_on"])),
    c("power_off", "Je coupe l'alimentation.", &["éteins le vaisseau", "coupe le courant"], Risky(&["v_power_set_off"])),
    c("shields_on", "J'allume les boucliers.", &["allume les boucliers", "active les boucliers"], Act(&["v_power_set_shields_on"])),
    c("shields_off", "Je coupe les boucliers.", &["coupe les boucliers", "éteins les boucliers"], Risky(&["v_power_set_shields_off"])),
    c("weapons_on", "J'alimente les armes.", &["allume les armes", "alimente les armes"], Act(&["v_power_set_weapons_on"])),
    c("weapons_off", "Je coupe les armes.", &["coupe les armes", "éteins les armes"], Act(&["v_power_set_weapons_off"])),
    c("thrusters_on", "J'allume les propulseurs.", &["allume les moteurs", "allume les propulseurs"], Act(&["v_power_set_thrusters_on"])),
    c("thrusters_off", "Je coupe les propulseurs.", &["coupe les moteurs", "coupe les propulseurs"], Risky(&["v_power_set_thrusters_off"])),
    // Modes du siège
    c("op_flight", "Mode vol.", &["mode vol", "passe en mode vol"], Act(&["v_set_flight_mode"])),
    c("op_mining", "Mode minage.", &["mode minage", "passe en mode minage"], Act(&["v_set_mining_mode"])),
    c("op_salvage", "Mode récupération.", &["mode récupération", "mode salvage", "passe en mode récupération"], Act(&["v_set_salvage_mode"])),
    c("op_scan", "Mode scan.", &["mode scan", "passe en mode scan"], Act(&["v_set_scan_mode"])),
    c("op_guns", "Mode armes.", &["mode armes", "passe en mode armes"], Act(&["v_set_guns_mode"])),
    c("op_refuel", "Mode ravitaillement.", &["mode ravitaillement"], Act(&["v_set_refuel_mode"])),
    c("scan", "Je lance l'analyse.", &["scanne la cible", "analyse la cible"], Act(&["v_scanning_trigger_scan"])),
    // Personnage
    c("mobiglas", "mobiGlas.", &["ouvre le mobiglas", "ferme le mobiglas", "mobiglas"], Act(&["mobiglas"])),
    c("map", "Carte stellaire.", &["ouvre la carte", "ferme la carte", "carte stellaire"], Act(&["v_starmap"])),
    c("torch", "Lampe torche.", &["allume la lampe", "éteins la lampe", "lampe torche"], Act(&["toggle_flashlight"])),
    c("helmet", "Casque.", &["mets le casque", "retire le casque", "enlève le casque"], Act(&["toggleEquipHelmet"])),
    c("visor", "J'essuie la visière.", &["essuie la visière", "nettoie la visière"], Act(&["visor_wipe"])),
    c("inventory", "Inventaire.", &["ouvre l'inventaire", "ferme l'inventaire"], Act(&["pc_pit_inventory"])),
    c("wave", "Salut !", &["fais coucou", "dis bonjour"], Act(&["emote_wave"])),
    c("salute", "Je salue.", &["fais un salut", "salut militaire"], Act(&["emote_salute"])),
    c("dance", "En piste.", &["danse"], Act(&["emote_dance"])),
    // Urgence
    c("eject", "Éjection.", &["éjection", "éjecte-moi"], Risky(&["v_eject"])),
    c("exit", "Sortie d'urgence.", &["sortie d'urgence"], Risky(&["v_emergency_exit"])),
    c("destruct", "Autodestruction lancée.", &["autodestruction", "lance l'autodestruction"], Risky(&["v_self_destruct"])),
    c("jettison", "Je largue la cargaison instable.", &["largue la cargaison", "largue la cargaison instable"], Risky(&["v_jettison_volatile_cargo"])),
    // Questions
    c("ask_report", "", &["fais-moi un rapport", "état du vaisseau", "quel est l'état du vaisseau", "rapport", "tout va bien"], Ask(Info::Report)),
    c("ask_shields", "", &["état des boucliers", "où en sont les boucliers", "niveau des boucliers"], Ask(Info::Shields)),
    c("ask_hull", "", &["état de la coque", "où en est la coque"], Ask(Info::Hull)),
    c("ask_fuel", "", &["niveau de carburant", "combien de carburant", "il reste combien de carburant", "état du carburant"], Ask(Info::Fuel)),
    c("ask_speed", "", &["quelle est la vitesse", "à quelle vitesse on va", "vitesse actuelle"], Ask(Info::Speed)),
    c("ask_place", "", &["où est-ce qu'on est", "où suis-je", "où on est"], Ask(Info::Place)),
    c("ask_contract", "", &["où en est le contrat", "quel est mon contrat", "quel est l'objectif", "état du contrat", "combien de temps il reste"], Ask(Info::Contract)),
    c("ask_health", "", &["comment je vais", "quelle est ma santé", "état de santé"], Ask(Info::Health)),
    c("ask_oxygen", "", &["combien d'oxygène", "niveau d'oxygène", "il me reste combien d'oxygène"], Ask(Info::Oxygen)),
    c("ask_food", "", &["est-ce que j'ai faim", "est-ce que j'ai soif", "niveau d'hydratation"], Ask(Info::Food)),
    c("ask_balance", "", &["combien j'ai d'argent", "quel est mon solde", "mon solde"], Ask(Info::Balance)),
    c("ask_crime", "", &["est-ce que je suis recherché", "quel est mon crime stat"], Ask(Info::Crime)),
    c("ask_quantum", "", &["état du quantum", "quand est-ce qu'on arrive", "temps de trajet"], Ask(Info::Quantum)),
];

pub const SURE: &str = "Action risquée. Dis « confirme » pour continuer.";
pub const NOTHING: &str = "Il n'y a rien à confirmer.";
pub const MISSING: &str = "Le jeu ne propose pas cette action.";
pub const NOT_CONNECTED: &str = "Connecte-moi d'abord au jeu.";
pub const NO_ANSWER: &str = "Le jeu n'a pas répondu. Vérifie que « Game Telemetry Actions » est sur Yes.";
pub const SAMPLE: &str = "Bonjour, je suis prêt.";

pub fn find(id: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.id == id)
}

/// Vrai pour une phrase écrite d'avance, donc sans donnée de jeu. Seules celles-là peuvent
/// partir vers un service en ligne : la licence de CIG garde la télémétrie chez le joueur.
pub fn is_fixed(text: &str) -> bool {
    [SURE, NOTHING, MISSING, NOT_CONNECTED, NO_ANSWER, SAMPLE].contains(&text)
        || COMMANDS.iter().any(|c| !c.reply.is_empty() && c.reply == text)
        || crate::actions::REPLIES.contains(&text)
}

pub fn answer(info: Info, v: &View) -> String {
    let pct = |x: f32| format!("{} %", (x * 100.0).round());
    let unknown = || "Je n'ai pas cette information pour le moment.".to_owned();
    let ship = v.ship.as_ref();
    let aboard = || "Tu n'es pas aux commandes d'un véhicule.".to_owned();
    match info {
        Info::Report => {
            let mut parts = Vec::new();
            if let Some(s) = ship {
                if let Some(h) = s.hull { parts.push(format!("Coque à {}.", pct(h))); }
                if let Some(h) = s.hydrogen { parts.push(format!("Hydrogène à {}.", pct(h))); }
            } else if let Some(h) = v.health {
                parts.push(format!("Santé à {}.", pct(h)));
            }
            if parts.is_empty() && v.alerts.is_empty() { return unknown(); }
            if v.alerts.is_empty() { parts.push("Aucune alerte.".into()); }
            // La coque ou l'hydrogène peuvent déjà figurer dans les alertes.
            for a in &v.alerts {
                if !parts.contains(&a.text) { parts.push(a.text.clone()); }
            }
            parts.join(" ")
        }
        Info::Shields => match ship {
            None => aboard(),
            Some(s) => {
                let names: &[&str] = match s.shields.len() {
                    0 => return unknown(),
                    1 => &["Bouclier"],
                    2 => &["Avant", "arrière"],
                    _ => &["Avant", "arrière", "gauche", "droite"],
                };
                names.iter().zip(&s.shields).map(|(n, x)| format!("{n} {}", pct(*x))).collect::<Vec<_>>().join(", ") + "."
            }
        },
        Info::Hull => ship.map_or_else(aboard, |s| s.hull.map_or_else(unknown, |h| format!("Coque à {}.", pct(h)))),
        Info::Fuel => ship.map_or_else(aboard, |s| match (s.hydrogen, s.quantum_fuel) {
            (Some(h), Some(q)) => format!("Hydrogène à {}, quantum à {}.", pct(h), pct(q)),
            (Some(h), None) => format!("Hydrogène à {}.", pct(h)),
            _ => unknown(),
        }),
        Info::Speed => ship.map_or_else(aboard, |s| s.speed.map_or_else(unknown, |x| format!("{} mètres par seconde.", x.round()))),
        Info::Place => v.place.as_ref().map_or_else(unknown, |p| format!("Tu es à {p}.")),
        Info::Contract => v.contract.as_ref().map_or_else(
            || "Tu ne suis aucun contrat.".into(),
            |c| {
                let mut t = format!("{}.", c.objective.as_deref().unwrap_or(&c.title));
                if c.total > 0 { t += &format!(" {} sur {}.", c.done, c.total); }
                if let Some(s) = c.seconds_left { t += &format!(" Il reste {} minutes.", s / 60); }
                t
            },
        ),
        Info::Health => v.health.map_or_else(unknown, |h| format!("Santé à {}.", pct(h))),
        Info::Oxygen => v.oxygen.map_or_else(unknown, |o| format!("Oxygène à {}.", pct(o))),
        Info::Food => match (v.hunger, v.thirst) {
            (Some(h), Some(t)) => format!("Faim à {}, hydratation à {}.", pct(h), pct(t)),
            _ => unknown(),
        },
        Info::Balance => v.balance.map_or_else(unknown, |b| format!("Tu as {b} crédits.")),
        Info::Crime => match (v.balance, v.crime_stat) {
            (None, _) => unknown(),
            (_, 0) => "Tu n'es pas recherché.".into(),
            (_, n) => format!("Tu as un CrimeStat de {n}."),
        },
        Info::Quantum => ship.map_or_else(aboard, |s| match (&s.destination, s.eta) {
            (Some(d), Some(e)) => format!("Arrivée à {d} dans {} secondes.", e.round()),
            (Some(d), None) => format!("Destination {d}, {}.", s.quantum.to_lowercase()),
            _ => format!("Quantum : {}.", s.quantum.to_lowercase()),
        }),
    }
}

/// Minuscules, sans accents ni ponctuation, pour comparer deux phrases.
fn plain(text: &str) -> String {
    let text: String = text
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

const BEFORE: [&str; 17] = [
    "nova", "ok", "bon", "alors", "euh", "allez", "vas y", "s il te plait", "est ce que tu peux", "est ce que tu pourrais",
    "tu peux", "tu pourrais", "peux tu", "pourrais tu", "je veux que tu", "j aimerais que tu", "maintenant",
];
const AFTER: [&str; 5] = ["nova", "s il te plait", "merci", "maintenant", "stp"];

/// La commande dite dans une phrase écrite. Seules les politesses autour sont acceptées :
/// « tu crois que je dois sortir le train ? » reste une question.
pub fn spoken(text: &str) -> Option<&'static Command> {
    let text = plain(text);
    let mut rest = text.as_str();
    loop {
        let found = COMMANDS.iter().find(|c| c.phrases.iter().any(|p| plain(p) == rest));
        if found.is_some() {
            return found;
        }
        let shorter = BEFORE
            .iter()
            .find_map(|p| rest.strip_prefix(p)?.strip_prefix(' '))
            .or_else(|| AFTER.iter().find_map(|s| rest.strip_suffix(s)?.strip_suffix(' ')))?;
        rest = shorter;
    }
}
