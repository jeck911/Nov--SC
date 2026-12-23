//! Ce que Trix comprend à l'oral, y compris ce qui n'a pas de bouton à l'écran.

use crate::{lingo::{self, Meaning}, view::View};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Info {
    Report, Shields, Hull, Fuel, Speed, Place, Contract, Health, Oxygen, Food, Balance, Crime, Quantum,
    Faults, Weapons, Decoys,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Noms d'actions du jeu, par ordre de préférence.
    Act(&'static [&'static str]),
    /// Action risquée : il faut dire « confirme ».
    Risky(&'static [&'static str]),
    /// Le même effet qu'un bouton de l'écran : l'action dépend de la situation.
    Press(&'static str),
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

use Kind::{Act, Ask, Press, Risky};

pub const COMMANDS: &[Command] = &[
    c("wake", "Oui ?", &["Trix", "Nova"], Kind::Wake),
    c("confirm", "", &["confirme", "je confirme", "oui confirme", "oui"], Kind::Confirm),
    c("cancel", "C'est annulé.", &["annule", "laisse tomber", "non annule", "non"], Kind::Cancel),
    // Vol
    c("ready", "Je prépare le vaisseau.", &["prépare le vaisseau", "prêt au vol", "démarre le vaisseau", "allume tout"], Act(&["v_flightready"])),
    c("gear_down", "Je sors le train.", &["sors le train", "sors les trains", "sors le train d'atterrissage", "sors les trains d'atterrissage", "sortir le train d'atterrissage", "sortir les trains d'atterrissage", "déploie le train d'atterrissage"], Act(&["v_deploy_landing_system"])),
    c("gear_up", "Je rentre le train.", &["rentre le train", "rentre les trains", "rentre le train d'atterrissage", "rentre les trains d'atterrissage", "rentrer le train d'atterrissage", "rentrer les trains d'atterrissage"], Act(&["v_retract_landing_system"])),
    c("atc", "Je contacte la tour.", &["contacte la tour", "contacte l'ATC", "demande l'atterrissage", "demande à atterrir", "demande une autorisation d'atterrissage", "demande à décoller", "ATC", "tour de contrôle"], Act(&["v_atc_request"])),
    c("cargo_area", "Je demande une zone de chargement.", &["demande une zone de chargement", "demande la zone de fret"], Act(&["v_atc_loading_area_request"])),
    c("docking", "Je demande l'amarrage.", &["demande l'amarrage", "demande à s'amarrer"], Act(&["v_toggle_docking_request"])),
    c("nav", "Je passe en navigation.", &["mode navigation", "passe en navigation", "passe en mode navigation", "mode nav", "passe en nav", "mets-toi en nav", "passe de S C M à nav"], Act(&["v_master_mode_set_nav"])),
    c("scm", "Je passe en mode combat.", &["mode combat", "passe en mode combat", "mode S C M", "passe en S C M", "mets-toi en S C M", "passe de nav à S C M"], Act(&["v_master_mode_set_scm"])),
    c("flight_mode", "Je change le mode de vol.", &["change le mode de vol", "change de mode de vol", "bascule le mode de vol", "passe à l'autre mode de vol"], Press("mode")),
    c("stealth", "Je passe en mode furtif.", &["mode furtif", "passe en mode furtif", "active le mode furtif"], Act(&["v_master_mode_set_stealth"])),
    c("quantum_on", "J'engage le quantum.", &["engage le quantum", "lance le quantum", "active le quantum", "passe en quantum", "saut quantum", "voyage quantum"], Act(&["v_toggle_qdrive_engagement"])),
    c("quantum_off", "Je coupe le quantum.", &["coupe le quantum", "arrête le quantum", "annule le saut", "arrête le saut"], Act(&["v_toggle_qdrive_engagement"])),
    c("vtol_on", "J'active le mode vertical.", &["active le mode vertical", "active le vé tol", "décollage vertical"], Act(&["v_vtol_on"])),
    c("vtol_off", "Je coupe le mode vertical.", &["coupe le mode vertical", "coupe le vé tol"], Act(&["v_vtol_off"])),
    c("decouple", "Le vol est découplé.", &["mode découplé", "découple le vaisseau", "active le mode découplé"], Act(&["v_ifcs_vector_decoupling_on"])),
    c("couple", "Le vol est à nouveau couplé.", &["mode couplé", "couple le vaisseau", "coupe le mode découplé"], Act(&["v_ifcs_vector_decoupling_off"])),
    c("gsafe_on", "J'active la protection contre les G.", &["active la protection G"], Act(&["v_ifcs_gsafe_on"])),
    c("gsafe_off", "Je coupe la protection contre les G.", &["coupe la protection G"], Act(&["v_ifcs_gsafe_off"])),
    c("near_on", "J'active l'anticollision.", &["active l'anticollision", "active l'anti-collision"], Act(&["v_ifcs_proximity_assist_on"])),
    c("near_off", "Je coupe l'anticollision.", &["coupe l'anticollision", "coupe l'anti-collision"], Act(&["v_ifcs_proximity_assist_off"])),
    c("stable_on", "J'active la stabilité.", &["active la stabilité", "active la stabilisation"], Act(&["v_ifcs_stability_on"])),
    c("stable_off", "Je coupe la stabilité.", &["coupe la stabilité", "coupe la stabilisation"], Act(&["v_ifcs_stability_off"])),
    c("gravity_on", "Je compense la gravité.", &["compense la gravité", "active la compensation de gravité"], Act(&["v_ifcs_gravity_compensation_on"])),
    c("gravity_off", "Je ne compense plus la gravité.", &["coupe la compensation de gravité"], Act(&["v_ifcs_gravity_compensation_off"])),
    c("wind_on", "Je compense le vent.", &["compense le vent", "active la compensation du vent"], Act(&["v_ifcs_wind_compensation_on"])),
    c("wind_off", "Je ne compense plus le vent.", &["coupe la compensation du vent"], Act(&["v_ifcs_wind_compensation_off"])),
    c("limiter_on", "J'active le limiteur.", &["active le limiteur", "active le limiteur de vitesse"], Act(&["v_ifcs_speed_limiter_on"])),
    c("limiter_off", "Je coupe le limiteur.", &["coupe le limiteur", "coupe le limiteur de vitesse"], Act(&["v_ifcs_speed_limiter_off"])),
    c("transform", "Je change la configuration.", &["transforme le vaisseau", "change la configuration"], Act(&["v_transform_cycle"])),
    c("transform_out", "Je déploie les ailes.", &["déplie les ailes", "déploie les ailes"], Act(&["v_transform_deploy"])),
    c("transform_in", "Je replie les ailes.", &["replie les ailes", "rentre les ailes"], Act(&["v_transform_retract"])),
    c("ping", "J'envoie un signal radar.", &["envoie un ping", "lance un ping", "ping radar", "balaie la zone", "balaye la zone", "cherche autour de nous"], Act(&["v_invoke_ping"])),
    c("hail", "Je contacte la cible.", &["appelle la cible", "contacte la cible", "appelle ce vaisseau", "contacte ce vaisseau"], Act(&["v_target_hail"])),
    // Feux, portes, énergie
    c("lights_on", "J'allume les feux.", &["allume les feux", "allume les phares", "allume les lumières", "allumer les feux", "allumer les phares", "allumer les lumières"], Act(&["v_lights_on"])),
    c("lights_off", "J'éteins les feux.", &["éteins les feux", "éteins les phares", "éteins les lumières", "éteindre les feux", "éteindre les phares", "éteindre les lumières", "coupe les feux", "coupe les phares", "coupe les lumières"], Act(&["v_lights_off"])),
    c("night_on", "Vision nocturne active.", &["active la vision nocturne"], Act(&["v_light_amplification_on"])),
    c("night_off", "Vision nocturne coupée.", &["coupe la vision nocturne"], Act(&["v_light_amplification_off"])),
    c("doors_open", "J'ouvre les portes.", &["ouvre les portes", "ouvre toutes les portes", "ouvre la rampe"], Act(&["v_open_all_doors"])),
    c("doors_close", "Je ferme les portes.", &["ferme les portes", "ferme toutes les portes", "ferme la rampe"], Act(&["v_close_all_doors"])),
    c("doors_lock", "Je verrouille les portes.", &["verrouille les portes", "verrouille le vaisseau"], Act(&["v_lock_all_doors"])),
    c("doors_unlock", "Je déverrouille les portes.", &["déverrouille les portes", "déverrouille le vaisseau"], Act(&["v_unlock_all_doors"])),
    c("power_on", "J'allume le vaisseau.", &["allume le vaisseau", "mets le courant"], Act(&["v_power_set_on"])),
    c("power_off", "Je coupe l'alimentation.", &["éteins le vaisseau", "coupe le courant"], Act(&["v_power_set_off"])),
    c("shields_on", "J'allume le bouclier.", &["allume les boucliers", "active les boucliers"], Act(&["v_power_set_shields_on"])),
    c("shields_off", "Je coupe le bouclier.", &["coupe les boucliers", "éteins les boucliers"], Act(&["v_power_set_shields_off"])),
    c("weapons_on", "J'alimente les armes.", &["allume les armes", "alimente les armes"], Act(&["v_power_set_weapons_on"])),
    c("weapons_off", "Je coupe les armes.", &["coupe les armes", "éteins les armes"], Act(&["v_power_set_weapons_off"])),
    c("thrusters_on", "J'allume les propulseurs.", &["allume les moteurs", "allume les propulseurs"], Act(&["v_power_set_thrusters_on"])),
    c("thrusters_off", "Je coupe les propulseurs.", &["coupe les moteurs", "coupe les propulseurs"], Act(&["v_power_set_thrusters_off"])),
    // Modes du siège
    c("op_flight", "Je passe en mode vol.", &["mode vol", "passe en mode vol"], Act(&["v_set_flight_mode"])),
    c("op_mining", "Je passe en mode minage.", &["mode minage", "passe en mode minage"], Act(&["v_set_mining_mode"])),
    c("op_salvage", "Je passe en mode récupération.", &["mode récupération", "mode salvage", "passe en mode récupération"], Act(&["v_set_salvage_mode"])),
    c("op_scan", "Je passe en mode scan.", &["mode scan", "passe en mode scan", "mode scanner", "active le scanner", "passe en mode analyse", "mode analyse"], Act(&["v_set_scan_mode"])),
    c("op_guns", "Je passe aux armes.", &["mode armes", "passe en mode armes", "passe aux armes"], Act(&["v_set_guns_mode"])),
    c("op_refuel", "Je passe en mode ravitaillement.", &["mode ravitaillement"], Act(&["v_set_refuel_mode"])),
    c("op_next", "Je passe au mode suivant.", &["mode suivant", "passe au mode suivant", "change de mode"], Act(&["v_operator_mode_cycle_forward"])),
    c("op_back", "Je reviens au mode précédent.", &["mode précédent", "reviens au mode précédent"], Act(&["v_operator_mode_cycle_back"])),
    c("stagger_on", "Tes armes tirent l'une après l'autre.", &["tir alterné", "active le tir alterné", "passe en tir alterné"], Act(&["v_weapon_staggered_fire_on"])),
    c("stagger_off", "Tes armes tirent toutes ensemble.", &["tir groupé", "active le tir groupé", "passe en tir groupé", "coupe le tir alterné"], Act(&["v_weapon_staggered_fire_off"])),
    c("scan", "Je lance l'analyse.", &["scanne la cible", "scanne ce vaisseau", "analyse la cible", "lance l'analyse"], Act(&["v_scanning_trigger_scan"])),
    // Personnage
    c("mobiglas", "C'est fait pour le mobiGlas.", &["ouvre le mobiglas", "ferme le mobiglas", "mobiglas"], Act(&["mobiglas"])),
    c("map", "C'est fait pour la carte stellaire.", &["ouvre la carte", "ferme la carte", "carte stellaire"], Act(&["v_starmap"])),
    c("torch", "C'est fait pour la lampe torche.", &["allume la lampe", "éteins la lampe", "lampe torche"], Act(&["toggle_flashlight"])),
    c("helmet", "Je m'occupe de ton casque.", &["mets le casque", "retire le casque", "enlève le casque"], Act(&["toggleEquipHelmet"])),
    c("visor", "Je nettoie la visière.", &["essuie la visière", "nettoie la visière"], Act(&["visor_wipe"])),
    c("inventory", "C'est fait pour l'inventaire.", &["ouvre l'inventaire", "ferme l'inventaire"], Act(&["pc_pit_inventory"])),
    c("wave", "Salut !", &["fais coucou", "dis bonjour"], Act(&["emote_wave"])),
    c("salute", "Je salue.", &["fais un salut", "salut militaire"], Act(&["emote_salute"])),
    c("dance", "Allez, en piste !", &["danse"], Act(&["emote_dance"])),
    // Urgence
    c("eject", "Éjection.", &["éjection", "éjecte-moi"], Risky(&["v_eject"])),
    c("exit", "Sortie d'urgence.", &["sortie d'urgence"], Risky(&["v_emergency_exit"])),
    c("destruct", "Autodestruction lancée.", &["autodestruction", "lance l'autodestruction"], Risky(&["v_self_destruct"])),
    c("jettison", "Je largue la cargaison instable.", &["largue la cargaison", "largue la cargaison instable"], Risky(&["v_jettison_volatile_cargo"])),
    // Questions
    c("ask_report", "", &["fais-moi un rapport", "état du vaisseau", "quel est l'état du vaisseau", "rapport", "tout va bien"], Ask(Info::Report)),
    c("ask_shields", "", &["état des boucliers", "où en sont les boucliers", "niveau des boucliers"], Ask(Info::Shields)),
    c("ask_hull", "", &["état de la coque", "où en est la coque"], Ask(Info::Hull)),
    c("ask_faults", "", &["qu'est-ce qui est en panne", "est-ce qu'il y a une panne", "qu'est-ce qu'il faut réparer", "état des systèmes"], Ask(Info::Faults)),
    c("ask_weapons", "", &["état des armes", "où en sont les armes", "est-ce que les armes sont prêtes"], Ask(Info::Weapons)),
    c("ask_decoys", "", &["combien de leurres", "il reste combien de leurres", "combien il reste de leurres"], Ask(Info::Decoys)),
    c("ask_fuel", "", &["niveau de carburant", "combien de carburant", "il reste combien de carburant", "état du carburant"], Ask(Info::Fuel)),
    c("ask_speed", "", &["quelle est la vitesse", "à quelle vitesse on va", "vitesse actuelle"], Ask(Info::Speed)),
    c("ask_place", "", &["où est-ce qu'on est", "où suis-je", "où on est", "dans quel système on est", "quel système on est", "on est dans quel système"], Ask(Info::Place)),
    c("ask_contract", "", &["où en est le contrat", "où en est mon contrat", "quel est mon contrat", "quel est l'objectif", "état du contrat", "combien de temps il reste"], Ask(Info::Contract)),
    c("ask_health", "", &["comment je vais", "quelle est ma santé", "état de santé"], Ask(Info::Health)),
    c("ask_oxygen", "", &["combien d'oxygène", "niveau d'oxygène", "il me reste combien d'oxygène"], Ask(Info::Oxygen)),
    c("ask_food", "", &["est-ce que j'ai faim", "est-ce que j'ai soif", "niveau d'hydratation"], Ask(Info::Food)),
    c("ask_balance", "", &["combien j'ai d'argent", "quel est mon solde", "mon solde"], Ask(Info::Balance)),
    c("ask_crime", "", &["est-ce que je suis recherché", "quel est mon crime stat"], Ask(Info::Crime)),
    c("ask_quantum", "", &["état du quantum", "quand est-ce qu'on arrive", "temps de trajet", "le quantum est prêt", "est-ce que le quantum est prêt"], Ask(Info::Quantum)),
];

pub const SURE: &str = "Action risquée. Dis « confirme » pour continuer.";
pub const NOTHING: &str = "Il n'y a rien à confirmer.";
pub const MISSING: &str = "Le jeu ne propose pas cette action.";
pub const UNKNOWN_ORDER: &str = "Je n'ai pas compris cet ordre, alors je n'ai rien fait. Redis-le autrement ?";
pub const UNABLE: &str = "Je ne peux pas faire ça. Je n'ai rien envoyé au jeu.";
pub const SEVERAL: &str = "Un seul ordre à la fois, s'il te plaît. Je n'ai rien fait.";
/// L'IA a prétendu agir : sa réponse est remplacée par la vérité.
pub const ONLY_TALK: &str = "Là, je ne fais que parler : je n'ai rien envoyé au jeu. Redis-moi l'ordre simplement, comme « coupe les moteurs ».";
pub const NO_AMMO: &str = "Le jeu ne me donne pas les munitions ni les missiles restants.";
pub const NO_SHOP: &str = "Je ne reconnais pas cette marchandise. Redis juste son nom. Pour les objets des boutiques, je n'ai pas les prix.";
pub const JUMPING: &str = "Le voyage quantum est déjà en cours.";
pub const NO_JUMP: &str = "Aucun voyage quantum n'est en cours, alors je n'ai rien envoyé.";
pub const NOT_CONNECTED: &str = "Connecte-moi d'abord au jeu.";
pub const NO_ANSWER: &str = "Le jeu n'a pas répondu. Vérifie que « Game Telemetry Actions » est sur Yes.";
pub const ENGINES_OFF: &str = "Les moteurs sont éteints.";
pub const STILL: &str = "J'ai envoyé l'ordre, mais le vaisseau n'a pas encore changé de mode.";
pub const SAMPLE: &str = "Bonjour, tout est prêt.";

pub fn find(id: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.id == id)
}

/// Vrai pour une phrase écrite d'avance : son audio peut être gardé en mémoire pour la prochaine fois.
pub fn is_fixed(text: &str) -> bool {
    [SURE, NOTHING, MISSING, UNKNOWN_ORDER, UNABLE, SEVERAL, ONLY_TALK, NO_AMMO, NO_SHOP, JUMPING, NO_JUMP, NOT_CONNECTED, NO_ANSWER, SAMPLE, STILL].contains(&text)
        || COMMANDS.iter().any(|c| !c.reply.is_empty() && c.reply == text)
        || crate::actions::REPLIES.contains(&text)
        || lingo::SMALL_TALK.iter().any(|(_, replies)| replies.contains(&text))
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
                if let Some(h) = s.hull { parts.push(format!("La coque est à {}.", pct(h))); }
                if s.engines_off { parts.push(ENGINES_OFF.into()); } else if let Some(h) = s.hydrogen { parts.push(format!("Hydrogène à {}.", pct(h))); }
            } else if let Some(h) = v.health {
                parts.push(format!("Santé à {}.", pct(h)));
            }
            if parts.is_empty() && v.alerts.is_empty() { return unknown(); }
            if v.alerts.is_empty() { parts.push("Aucune alerte.".into()); }
            // La coque ou l'hydrogène peuvent déjà figurer dans les alertes.
            for a in &v.alerts {
                if !parts.contains(&a.text) { parts.push(a.text.clone()); }
            }
            parts.extend(v.note.iter().map(|n| format!("{n}.")));
            parts.join(" ")
        }
        Info::Shields => match ship {
            None => aboard(),
            Some(s) if s.shields_rest && !s.shields.is_empty() => "En navigation, les boucliers sont coupés. C'est normal.".into(),
            Some(s) => {
                let names: &[&str] = match s.shields.len() {
                    0 => return unknown(),
                    1 => &["Le bouclier est à"],
                    2 => &["À l'avant", "à l'arrière"],
                    _ => &["À l'avant", "à l'arrière", "à gauche", "à droite"],
                };
                names.iter().zip(&s.shields).map(|(n, x)| format!("{n} {}", pct(*x))).collect::<Vec<_>>().join(", ") + "."
            }
        },
        Info::Hull => ship.map_or_else(aboard, |s| s.hull.map_or_else(unknown, |h| format!("La coque est à {}.", pct(h)))),
        Info::Fuel => ship.map_or_else(aboard, |s| match (s.hydrogen, s.quantum_fuel) {
            _ if s.engines_off => format!("{ENGINES_OFF} Je ne peux pas lire le carburant."),
            (Some(h), Some(q)) => format!("Hydrogène à {}, quantum à {}.", pct(h), pct(q)),
            (Some(h), None) => format!("Hydrogène à {}.", pct(h)),
            _ => unknown(),
        }),
        Info::Faults => ship.map_or_else(aboard, |s| match &s.faults {
            None => unknown(),
            Some(f) if f.is_empty() => "Rien n'est en panne.".into(),
            Some(f) => {
                let list = |major| f.iter().filter(|x| x.major == major).map(|x| x.name.to_lowercase()).collect::<Vec<_>>().join(", ");
                [("En panne", list(true)), ("Un peu abîmé", list(false))].into_iter().filter(|(_, l)| !l.is_empty()).map(|(t, l)| format!("{t} : {l}.")).collect::<Vec<_>>().join(" ")
            }
        }),
        Info::Weapons if ship.is_some_and(|s| s.weapons_rest == "armistice") => "Zone d'armistice : les armes sont coupées. C'est normal.".into(),
        Info::Weapons if ship.is_some_and(|s| s.weapons_rest == "nav") => "En navigation, les armes sont coupées. C'est normal.".into(),
        Info::Weapons => ship.map_or_else(aboard, |s| {
            let (ready, all) = s.weapons.iter().fold((0, 0), |(r, n), a| (r + a.ready, n + a.count));
            match (ready, all) {
                (_, 0) => unknown(),
                (r, n) if r == n => "Toutes tes armes sont prêtes à tirer.".into(),
                (0, _) => "Aucune arme n'est prête à tirer.".into(),
                (1, n) => format!("Une seule arme est prête à tirer, sur {n}."),
                (r, n) => format!("{r} armes sont prêtes à tirer, sur {n}."),
            }
        }),
        Info::Decoys => ship.map_or_else(aboard, |s| match (s.decoys, s.noise) {
            (Some(d), Some(n)) => format!("Il reste {d} leurres et {n} brouillages."),
            (Some(d), None) => format!("Il reste {d} leurres."),
            (None, Some(n)) => format!("Il reste {n} brouillages."),
            _ => unknown(),
        }),
        Info::Speed => ship.map_or_else(aboard, |s| s.speed.map_or_else(unknown, |x| format!("{} mètres par seconde.", x.round()))),
        Info::Place => {
            // Le jeu dit « Stanton System », et répète le système quand on est loin de tout.
            let system = v.system.as_deref().map(|s| s.replace(" System", "").replace("Système ", ""));
            let place = v.place.as_deref().filter(|p| system.as_deref().is_none_or(|s| !p.starts_with(s)));
            match (place, system) {
                (Some(p), Some(s)) => format!("Tu es à {p}, dans le système {s}."),
                (Some(p), None) => format!("Tu es à {p}."),
                (None, Some(s)) => format!("Tu es dans le système {s}."),
                (None, None) => unknown(),
            }
        }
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
            (Some(d), Some(e)) => format!("Arrivée à {d} dans {}.", spoken_time(e)),
            (None, Some(e)) => format!("Arrivée dans {}.", spoken_time(e)),
            (Some(d), None) => format!("Destination {d}, {}.", s.quantum.to_lowercase()),
            _ => format!("Quantum : {}.", s.quantum.to_lowercase()),
        }),
    }
}

/// « 1 minute et 35 secondes », pour la voix.
fn spoken_time(seconds: f32) -> String {
    let s = seconds.round().max(0.) as u32;
    let unit = |n: u32, name: &str| format!("{n} {name}{}", if n > 1 { "s" } else { "" });
    match (s / 60, s % 60) {
        (0, s) => unit(s, "seconde"),
        (m, 0) => unit(m, "minute"),
        (m, s) => format!("{} et {}", unit(m, "minute"), unit(s, "seconde")),
    }
}

/// Minuscules, sans accents ni ponctuation, pour comparer deux phrases.
pub fn plain(text: &str) -> String {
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
    // Whisper écrit « SCM », la liste de Windows veut des lettres séparées.
    text.split_whitespace().collect::<Vec<_>>().join(" ").replace("s c m", "scm").replace("a t c", "atc").replace("ve tol", "vtol")
}

const BEFORE: [&str; 29] = [
    "trix", "nova", "ok", "bon", "alors", "euh", "allez", "vas y", "et", "me", "nous", "il faut", "faut", "il faudrait", "je veux bien que tu", "s il te plait", "est ce que tu peux", "est ce que tu pourrais",
    "tu peux", "tu pourrais", "peux tu", "pourrais tu", "je veux que tu", "j aimerais que tu", "je voudrais que tu", "je veux", "je voudrais", "j aimerais", "maintenant",
];
const AFTER: [&str; 6] = ["trix", "nova", "s il te plait", "merci", "maintenant", "stp"];

/// La commande dite dans une phrase écrite. Seules les politesses autour sont acceptées :
/// « tu crois que je dois sortir le train ? » reste une question.
/// Un ordre peut suivre une remarque : « Il fait jour. Éteins les feux. »
pub fn spoken(text: &str) -> Option<&'static Command> {
    exact(text).or_else(|| match lingo::understand(text) {
        Some(Meaning::Sure(command)) => Some(command),
        _ => None,
    }).or_else(|| {
        parts(text).into_iter().rev().filter_map(exact).find(|c| matches!(c.kind, Kind::Act(_) | Kind::Risky(_) | Kind::Press(_)))
    })
}

/// Un ordre reconnu à un mot près. « Sûr » si le mot est presque juste, sinon Trix demande.
pub enum Near {
    Sure(&'static Command),
    Maybe(&'static Command),
}

/// Compare mot à mot avec les phrases connues. Le verbe doit être le bon : « allume » n'est jamais pris pour « éteins ».
pub fn near(text: &str) -> Option<Near> {
    // Le sujet est clair, il reste un mot inconnu : on demande pour ce sujet, jamais pour un autre.
    if let Some(Meaning::Maybe(command)) = lingo::understand(text) {
        return Some(Near::Maybe(command));
    }
    if !unknown_order(text) && !roots(&plain(text)).first().is_some_and(|w| w == "mod") {
        return sounds_like(text);
    }
    let last = parts(text).last().copied().unwrap_or(text);
    let said = by_intent(&lingo::mend(&polite(&plain(last))));
    let subject = lingo::about(last);
    let mut best: Option<(f32, &Command)> = None;
    let mut second = 0f32;
    for command in COMMANDS.iter().filter(|c| matches!(c.kind, Kind::Act(_) | Kind::Risky(_) | Kind::Press(_))) {
        if subject.as_ref().is_some_and(|ids| !ids.contains(&command.id)) {
            continue;
        }
        let score = ways(command).iter().map(|p| likeness(&said, &by_intent(&plain(p)))).fold(0f32, f32::max);
        match best {
            Some((top, _)) if score <= top => second = second.max(score),
            _ => {
                second = best.map_or(0., |(top, _)| top);
                best = Some((score, command));
            }
        }
    }
    let (score, command) = best?;
    // Deux ordres aussi proches l'un que l'autre : mieux vaut demander.
    match score {
        s if s >= 0.72 && s - second >= 0.1 => Some(Near::Sure(command)),
        s if s >= 0.5 => Some(Near::Maybe(command)),
        _ => sounds_like(text),
    }
}

/// Des mots collés ou déformés, comme « Mutscan » pour « mode scan » : Trix demande toujours avant d'agir.
fn sounds_like(text: &str) -> Option<Near> {
    let mut all: Vec<(f32, &'static Command)> = COMMANDS
        .iter()
        .filter(|c| matches!(c.kind, Kind::Act(_) | Kind::Risky(_) | Kind::Press(_)))
        .map(|c| (resembles(text, c), c))
        .collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    (all[0].0 >= 0.66 && all[0].0 - all[1].0 >= 0.04).then(|| Near::Maybe(all[0].1))
}

/// De 0 à 1, à quel point cette phrase sonne comme cet ordre. Une négation, une question ou un verbe contraire donnent 0.
pub fn resembles(text: &str, command: &Command) -> f32 {
    let said = lingo::mend(&polite(&plain(text)));
    let words: Vec<&str> = said.split(' ').collect();
    if lingo::about(text).is_some_and(|ids| !ids.contains(&command.id)) {
        return 0.;
    }
    if text.contains('?') || words.len() > 9 || words.iter().any(|w| ["pas", "jamais", "plus"].contains(w)) {
        return 0.;
    }
    let verb = |t: &str| t.split(' ').next().filter(|w| lingo::orders(w)).and_then(lingo::intent);
    let (mine, sound) = (verb(&said), sound(&said));
    ways(command)
        .iter()
        .map(|p| plain(p))
        .filter(|p| match (&mine, verb(p)) {
            (Some(a), Some(b)) => *a == b,
            _ => true,
        })
        .map(|p| {
            let known = self::sound(&p);
            1. - distance(&sound, &known) as f32 / sound.chars().count().max(known.chars().count()).max(1) as f32
        })
        .fold(0., f32::max)
}

/// La phrase à peu près comme on l'entend, sans espaces.
pub(crate) fn sound(text: &str) -> String {
    let mut out: String = text.split(' ').map(|w| w.trim_end_matches(['e', 's', 't', 'z'])).collect();
    for (written, heard) in [("eau", "o"), ("au", "o"), ("ai", "e"), ("ei", "e"), ("ph", "f"), ("qu", "k"), ("c", "k")] {
        out = out.replace(written, heard);
    }
    let mut letters: Vec<char> = out.chars().collect();
    letters.dedup();
    letters.into_iter().collect()
}

/// Toutes les phrases d'une commande : celles écrites à la main, puis celles du langage des pilotes.
pub fn ways(command: &Command) -> &'static [String] {
    use std::{collections::{HashMap, HashSet}, sync::LazyLock};
    static ALL: LazyLock<HashMap<&'static str, Vec<String>>> = LazyLock::new(|| {
        let mut taken: HashSet<String> = COMMANDS.iter().flat_map(|c| c.phrases).map(|p| plain(p)).collect();
        COMMANDS
            .iter()
            .map(|c| (c.id, c.phrases.iter().map(|p| p.to_string()).chain(lingo::ways(c.id).into_iter().filter(|p| taken.insert(plain(p)))).collect()))
            .collect()
    });
    ALL.get(command.id).map_or(&[], Vec::as_slice)
}

/// Les mots utiles, avec l'intention à la place du verbe : « stoppe » et « coupe » se valent.
fn by_intent(text: &str) -> Vec<String> {
    let first = text.split(' ').next().unwrap_or_default();
    let mut out = roots(text);
    if let (true, Some(verb), Some(word)) = (lingo::orders(first), lingo::intent(first), out.first_mut()) {
        *word = format!("#{verb:?}");
    }
    out
}

/// 1 si tout est pareil, la ressemblance du seul mot différent sinon, 0 au-delà.
fn likeness(said: &[String], known: &[String]) -> f32 {
    if said.len() != known.len() || said.len() < 2 {
        return 0.;
    }
    let mut score = 1f32;
    for (a, b) in said.iter().zip(known).filter(|(a, b)| a != b) {
        if score < 1. || a.starts_with('#') || b.starts_with('#') {
            return 0.;
        }
        let long = a.chars().count().max(b.chars().count());
        score = 1. - distance(a, b) as f32 / long as f32;
    }
    score
}

pub(crate) fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (above + 1).min(row[j] + 1).min(corner + usize::from(x != *y));
            corner = above;
        }
    }
    row[b.len()]
}

/// Les mots utiles, sans leur terminaison muette : « allumer », « allumez » et « allume » se valent.
pub fn roots(text: &str) -> Vec<String> {
    const SMALL: [&str; 26] = [
        "le", "la", "les", "l", "un", "une", "des", "du", "de", "d", "mon", "ma", "mes", "ton", "ta", "tes", "en", "au", "aux", "a", "moi", "toi", "nous", "ce", "cette", "s",
    ];
    let mut out: Vec<String> = Vec::new();
    for word in text.split(' ').filter(|w| !w.is_empty() && !SMALL.contains(w)) {
        let after_mode = out.last().is_some_and(|w| w == "mod");
        let word = match word {
            // « Scan » est court : l'écoute l'écrit de bien des façons.
            "scanne" | "scanner" | "scanneur" | "scane" | "scann" | "scans" | "skan" | "scam" | "stan" | "scene" if after_mode => "scan",
            "nave" | "naf" | "nef" | "navs" if after_mode => "nav",
            "pingue" | "pink" | "pin" | "pings" if out.last().is_some_and(|w| w.starts_with("envoi") || w == "lanc") => "ping",
            w => w,
        };
        let mut root = word;
        if word.len() >= 4 {
            for end in ["ons", "ez", "er", "es", "e", "s", "t", "x"] {
                if let Some(short) = word.strip_suffix(end) {
                    root = short;
                    break;
                }
            }
        }
        let mut letters: Vec<char> = root.chars().collect();
        letters.dedup(); // « Scan » et « scanne » se valent.
        out.push(letters.into_iter().collect());
    }
    out
}

/// Sans les politesses autour.
pub(crate) fn polite(text: &str) -> String {
    let mut rest = text;
    while let Some(shorter) = BEFORE.iter().find_map(|p| rest.strip_prefix(p)?.strip_prefix(' ')).or_else(|| AFTER.iter().find_map(|s| rest.strip_suffix(s)?.strip_suffix(' '))) {
        rest = shorter;
    }
    rest.to_owned()
}

/// Ce que le joueur demande de retenir : « Retiens que mon vaisseau est un Meteor ».
pub fn to_remember(text: &str) -> Option<String> {
    const ASKS: [&str; 7] = ["retiens que", "retiens", "souviens toi que", "rappelle toi que", "note que", "n oublie pas que", "memorise que"];
    let said = plain(text);
    let mut skipped = 0;
    let mut rest = said.as_str();
    while let Some((p, shorter)) = BEFORE.iter().find_map(|p| Some((p, rest.strip_prefix(p)?.strip_prefix(' ')?))) {
        skipped += p.split(' ').count();
        rest = shorter;
    }
    let ask = ASKS.iter().find(|a| rest.strip_prefix(**a).is_some_and(|r| r.starts_with(' ')))?;
    skipped += ask.split(' ').count();
    // On reprend les mots d'origine, avec leurs accents et leurs majuscules.
    let mut words = 0;
    let mut inside = false;
    let start = text.char_indices().find(|(_, c)| {
        let letter = c.is_alphanumeric();
        if letter && !inside {
            words += 1;
        }
        inside = letter;
        words > skipped
    })?.0;
    let kept = text[start..].trim().trim_end_matches(['.', '!']).trim();
    (!kept.is_empty()).then(|| kept.to_owned())
}

/// Vrai si le joueur donne un ordre que Trix n'a pas reconnu. L'IA ne doit pas y répondre :
/// elle pourrait dire que c'est fait alors que rien n'est parti.
pub fn unknown_order(text: &str) -> bool {
    std::iter::once(text).chain(parts(text)).any(|part| {
        let part = plain(part);
        let mut rest = part.as_str();
        while let Some(shorter) = BEFORE.iter().find_map(|p| rest.strip_prefix(p)?.strip_prefix(' ')) {
            rest = shorter;
        }
        rest.split(' ').next().is_some_and(lingo::orders)
    })
}

/// Les phrases sans point d'interrogation, et leur fin après la dernière virgule.
pub(crate) fn parts(text: &str) -> Vec<&str> {
    text.split_inclusive(['.', '!', '?', ';', '…'])
        .filter(|s| !s.trim_end().ends_with('?'))
        .flat_map(|s| [Some(s), s.rsplit_once(',').map(|(_, end)| end)])
        .flatten()
        .collect()
}

fn exact(text: &str) -> Option<&'static Command> {
    let text = lingo::mend(&plain(text));
    let mut rest = text.as_str();
    loop {
        let said = roots(rest);
        let found = COMMANDS
            .iter()
            .find(|c| c.phrases.iter().any(|p| plain(p) == rest))
            .or_else(|| COMMANDS.iter().find(|c| said.len() > 1 && c.phrases.iter().any(|p| roots(&plain(p)) == said)));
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
