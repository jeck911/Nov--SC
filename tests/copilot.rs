use std::time::Duration;

use copilot_core::{actions, commands::{self, Info, Kind, COMMANDS}, sim::{self, Sim}, view};
use sc_telemetry_client::{stream, trigger_game_action, ConnectionStatus, Passphrase};
use sc_telemetry_mock::MockServer;
use sc_telemetry_proto::v1::{TelemetryStreamResponse, TriggerGameActionStatus};

fn offered() -> Vec<String> {
    sim::offered()
}

fn dial(addr: String, phrase: &str) -> stream::Dial {
    stream::Dial {
        addr,
        passphrase: Passphrase::parse(phrase).unwrap(),
        after_rejection: false,
        fast_until: None,
    }
}

/// Toute la chaîne, contre le faux serveur officiel de CIG.
#[tokio::test]
async fn lit_les_trames_et_envoie_une_action() {
    let mock = MockServer::builder()
        .frames([Sim::new(0).frame(1)])
        .passphrase("secret")
        .actions(offered().iter().map(|a| (a.as_str(), "test")))
        .start()
        .await;
    let (tx, mut rx) = stream::channels();
    let task = stream::spawn(dial(mock.addr().to_string(), "secret"), tx);
    tokio::time::timeout(Duration::from_secs(5), rx.frames.wait_for(|f| f.is_some()))
        .await
        .unwrap()
        .unwrap();

    let v = view::build(rx.frames.borrow().as_ref(), None, &offered(), 0);
    assert!(v.piloting);
    assert_eq!(v.ship.unwrap().shields.len(), 4);

    let link = rx.channel.borrow().clone().unwrap();
    let action = actions::resolve("gear", None, &offered()).unwrap();
    let status = trigger_game_action(&link, action, None).await.unwrap();
    assert_eq!(status, TriggerGameActionStatus::Ok);
    assert_eq!(mock.counters().trigger_calls, ["v_toggle_landing_system"]);
    task.abort();
}

#[tokio::test]
async fn une_mauvaise_phrase_est_refusee() {
    let mock = MockServer::builder().passphrase("bonne").start().await;
    let (tx, mut rx) = stream::channels();
    let task = stream::spawn(dial(mock.addr().to_string(), "mauvaise"), tx);
    tokio::time::timeout(
        Duration::from_secs(5),
        rx.status.wait_for(|s| *s == ConnectionStatus::Unauthenticated),
    )
    .await
    .unwrap()
    .unwrap();
    task.abort();
}

#[test]
fn une_action_absente_du_jeu_est_desactivee() {
    let v = view::build(Some(&Sim::new(0).frame(1)), None, &["v_lights".into()], 0);
    let on: Vec<_> = v.ship_buttons.iter().filter(|b| b.available).map(|b| b.id).collect();
    assert_eq!(on, ["lights"]);
}

#[test]
fn portes_et_systemes_viennent_du_jeu() {
    use sc_telemetry_proto::v1::vehicle_door_state::DoorOpenState;
    let mut frame = Sim::new(0).frame(1);
    let ship = |f: &_| view::build(Some(f), None, &[], 0).ship.unwrap();
    assert_eq!((ship(&frame).doors_open, ship(&frame).doors_locked), (Some(false), Some(true)));
    let state = frame.vehicle.as_mut().unwrap().state.as_mut().unwrap();
    state.doors.as_mut().unwrap().open_state = DoorOpenState::Opened.into();
    state.power.as_mut().unwrap().sensors = false;
    assert_eq!(ship(&frame).doors_open, Some(true));
    assert!(!ship(&frame).systems.unwrap()[4]);
    let state = frame.vehicle.as_mut().unwrap().state.as_mut().unwrap();
    (state.doors, state.power) = (None, None);
    assert_eq!((ship(&frame).doors_open, ship(&frame).systems), (None, None));
}

#[test]
fn armes_pannes_et_aides_viennent_du_jeu() {
    use sc_telemetry_proto::v1::{vehicle_annunciator::AnnunciatorState as A, ActorOperatorMode, Availability, QuantumTravelState, VehicleFlightSettings};
    let mut frame = Sim::new(0).frame(1);
    let build = |f: &TelemetryStreamResponse| view::build(Some(f), None, &[], 0);
    let ask = |f: &TelemetryStreamResponse, info| commands::answer(info, &build(f));
    let ship = build(&frame).ship.unwrap();
    assert_eq!(ship.weapons.iter().map(|a| (a.count, a.ready)).collect::<Vec<_>>(), [(2, 1), (2, 2)]);
    assert_eq!((ship.mode, ship.decoys, ship.noise, ship.staggered), ("Combat", Some(48), Some(6), Some(false)));
    assert_eq!(ask(&frame, Info::Weapons), "3 armes sont prêtes à tirer, sur 4.");

    let state = frame.vehicle.as_mut().unwrap().state.as_mut().unwrap();
    state.power.as_mut().unwrap().powerplants = true;
    let lights = state.annunciators.as_mut().unwrap();
    (lights.radr, lights.cool, lights.wpn) = (A::MajorOn.into(), A::MinorFlashing.into(), A::Off.into());
    let assist = |enabled, active| Some(Availability { enabled, active });
    state.flight.as_mut().unwrap().settings = Some(VehicleFlightSettings {
        ifcs_coupled: assist(true, false), ifcs_g_safe: assist(true, true), ifcs_stability: assist(false, false), ..Default::default()
    });
    let trip = state.quantum_travel.as_mut().unwrap();
    (trip.state, trip.eta_seconds, trip.remaining_distance_m) = (QuantumTravelState::Traveling.into(), Some(95.0), Some(5e9));
    // Seules les armes du groupe actif comptent.
    frame.weapons.as_mut().unwrap().weapons[0].contained_in_preset = false;
    frame.actor.as_mut().unwrap().state.as_mut().unwrap().operator_mode = Some(ActorOperatorMode::Missile.into());
    let ship = build(&frame).ship.unwrap();
    assert_eq!(ship.assists_off, ["Vol couplé"]);
    assert_eq!((ship.mode, ship.traveling, ship.distance), ("Missiles", true, Some(5e9)));
    assert_eq!(ask(&frame, Info::Faults), "En panne : radar. Un peu abîmé : refroidissement.");
    assert!(ship.weapons.iter().all(|a| a.ready == a.count));
    assert_eq!(ask(&frame, Info::Weapons), "En navigation, les armes sont coupées. C'est normal.");
    assert_eq!(ask(&frame, Info::Quantum), "Arrivée dans 1 minute et 35 secondes.");
}

#[test]
fn les_blessures_changent_la_couleur_du_personnage() {
    use sc_telemetry_proto::v1::{game_event::GameEventType, EventsFrame, GameEvent};
    let mut sim = Sim::new(0);
    for (health, color) in [(100.0, ""), (80.0, ""), (79.0, "light"), (50.0, "light"), (49.0, "hurt"), (25.0, "hurt"), (24.0, "critical"), (0.0, "critical")] {
        sim.health = health;
        assert_eq!(view::build(Some(&sim.frame(1)), None, &[], 0).wound, color, "santé {health}");
    }
    assert_eq!(view::build(None, None, &[], 0).wound, "");

    let mut frame = |health: f32, event: Option<GameEventType>| {
        sim.health = health;
        let mut f = sim.frame(1);
        f.events = event.map(|e| EventsFrame { events: vec![GameEvent { r#type: e.into() }] });
        f
    };
    let low = view::down(None, &frame(10.0, Some(GameEventType::ActorDowned)));
    assert!(low.is_some());
    // Il reste à terre tant que la santé ne remonte pas.
    let low = view::down(low, &frame(5.0, None));
    assert!(low.is_some());
    assert!(view::down(low, &frame(40.0, None)).is_none());
    assert!(view::down(low, &frame(5.0, Some(GameEventType::ActorRespawn))).is_none());
    assert!(view::down(None, &frame(5.0, None)).is_none());
}

#[test]
fn le_menu_principal_ne_donne_ni_alerte_ni_fausse_valeur() {
    let v = view::build(Some(&TelemetryStreamResponse::default()), None, &[], 0);
    assert_eq!(v.session, "menu");
    assert_eq!(v.health, None);
    assert!(v.ship.is_none() && v.alerts.is_empty());
}

#[test]
fn a_pied_on_previent_de_la_soif_et_les_actions_de_vaisseau_sont_refusees() {
    let mut sim = Sim::new(0);
    sim.aboard = false;
    let v = view::build(Some(&sim.frame(1)), Some(&sim.contract()), &offered(), 0);
    assert!(!v.piloting);
    assert!(v.alerts.iter().any(|a| a.text.contains("Hydratation à 31 %")));
    assert_eq!(v.contract.unwrap().seconds_left, Some(42 * 60 - 1));
    assert_eq!(sim.trigger("v_lights"), TriggerGameActionStatus::MapInactive);
}

#[test]
fn chaque_phrase_ne_designe_qu_une_commande() {
    let mut seen = std::collections::HashMap::new();
    for c in COMMANDS {
        for p in c.phrases {
            if let Some(other) = seen.insert(p.to_lowercase(), c.id) {
                panic!("« {p} » désigne {other} et {}", c.id);
            }
        }
    }
}

#[test]
fn les_actions_dangereuses_demandent_une_confirmation() {
    for id in ["eject", "destruct", "exit", "jettison"] {
        assert!(matches!(commands::find(id).unwrap().kind, Kind::Risky(_)), "{id}");
    }
    // Les ordres de tous les jours partent tout de suite.
    for id in ["thrusters_off", "power_off", "shields_off", "doors_open"] {
        assert!(matches!(commands::find(id).unwrap().kind, Kind::Act(_)), "{id}");
    }
}

#[test]
fn nova_repond_aux_questions() {
    let sim = Sim::new(0);
    let v = view::build(Some(&sim.frame(1)), Some(&sim.contract()), &offered(), 0);
    assert_eq!(commands::answer(Info::Fuel, &v), "Hydrogène à 74 %, quantum à 61 %.");
    assert!(commands::answer(Info::Contract, &v).starts_with("Livrer 3/5 caisses"));
    assert!(!commands::is_fixed(&commands::answer(Info::Fuel, &v)));
    let empty = view::build(None, None, &[], 0);
    assert!(commands::answer(Info::Oxygen, &empty).starts_with("Je n'ai pas"));
}

#[test]
fn une_question_n_est_pas_une_commande() {
    let id = |t: &str| copilot_core::commands::spoken(t).map(|c| c.id);
    assert_eq!(id("Nova, est-ce que tu peux sortir le train d'atterrissage, s'il te plaît ?"), Some("gear_down"));
    assert_eq!(id("Allume les phares."), Some("lights_on"));
    assert_eq!(id("Éjection !"), Some("eject"));
    assert_eq!(id("Tu crois que je dois sortir le train ?"), None);
    assert_eq!(id("Ne sors pas le train."), None);
    assert_eq!(id("Raconte-moi une blague."), None);
}

/// Phrases dites en jeu le 22 décembre 2026 : Nova disait « c'est fait » sans rien envoyer.
#[test]
fn un_ordre_part_ou_nova_dit_qu_elle_n_a_rien_fait() {
    use copilot_core::commands::{spoken, unknown_order};
    let id = |t: &str| spoken(t).map(|c| c.id);
    assert_eq!(id("Tu as toujours les feux allumés. Éteins les feux."), Some("lights_off"));
    assert_eq!(id("Tu as toujours les feux allumés, éteins les feux."), Some("lights_off"));
    assert_eq!(id("Tu peux éteindre les phares ?"), Some("lights_off"));

    for order in ["Éteins les faches.", "Démarre le vaisseau pro combat.", "Il fait jour. Éteins tout ça."] {
        assert_eq!(id(order), None, "{order}");
        assert!(unknown_order(order), "{order}");
    }
    for talk in ["Nova. Comment ça va ?", "N'éteins pas les feux.", "Tu crois que je dois sortir le train ?", "On va utiliser un petit vaisseau de combat aujourd'hui."] {
        assert_eq!(id(talk), None, "{talk}");
        assert!(!unknown_order(talk), "{talk}");
    }
}

#[test]
fn seules_les_emotes_du_jeu_sont_proposees() {
    let offered = ["v_eject", "emote_wave", "mobiglas", "emote_dance"].map(String::from);
    assert_eq!(actions::emotes(&offered), ["emote_wave", "emote_dance"]);
    assert!(actions::emotes(&[]).is_empty());
}

/// Noms reçus du vrai jeu le 22 décembre 2026, à bord d'un Meteor.
#[test]
fn les_armes_ont_un_nom_lisible() {
    for (raw, name) in [
        ("KRON_LaserCannon_S3_10145850", "Canon laser, taille 3"),
        ("RSI_BallisticCannon_S5_Meteor_204", "Canon balistique, taille 5"),
        ("KLWE_LaserRepeater_S2", "Répéteur laser, taille 2"),
        ("ABCD_StrangeThing_S1_99", "Strange Thing, taille 1"),
        ("CF-337 Panther Laser Repeater", "CF-337 Panther Laser Repeater"),
    ] {
        assert_eq!(view::arm_name(raw), name);
    }
}

#[test]
fn moteurs_eteints_l_hydrogene_n_est_pas_vide() {
    let mut frame = Sim::new(0).frame(1);
    let state = frame.vehicle.as_mut().unwrap().state.as_mut().unwrap();
    state.power.as_mut().unwrap().engines = false;
    state.flight.as_mut().unwrap().instruments.as_mut().unwrap().hydrogen_fuel = 0.;
    let v = view::build(Some(&frame), None, &[], 0);
    assert_eq!(v.ship.as_ref().unwrap().hydrogen, None);
    assert!(!v.alerts.iter().any(|a| a.key == "hydrogene"), "{:?}", v.alerts);
    assert!(commands::answer(Info::Fuel, &v).starts_with("Les moteurs sont éteints"));
    // Moteurs allumés, un vrai réservoir vide est signalé.
    frame.vehicle.as_mut().unwrap().state.as_mut().unwrap().power.as_mut().unwrap().engines = true;
    assert!(view::build(Some(&frame), None, &[], 0).alerts.iter().any(|a| a.key == "hydrogene"));
}

/// Joue une suite de niveaux de bouclier, une mesure toutes les 100 ms, et rend les instants où une alerte est visible.
fn shield_story(levels: impl IntoIterator<Item = (f32, bool)>) -> Vec<usize> {
    let mut watch = copilot_core::watch::Watch::default();
    let mut shown = Vec::new();
    for (i, (level, nav)) in levels.into_iter().enumerate() {
        let mut frame = Sim::new(0).frame(1);
        let state = frame.vehicle.as_mut().unwrap().state.as_mut().unwrap();
        state.shields.as_mut().unwrap().faces = vec![level];
        state.power.as_mut().unwrap().shield_generators = !nav;
        state.master_mode.as_mut().unwrap().mode = if nav { sc_telemetry_proto::v1::VehicleMasterMode::Navigation } else { sc_telemetry_proto::v1::VehicleMasterMode::Scm }.into();
        let mut v = view::build(Some(&frame), None, &[], 0);
        watch.settle(&mut v, 1_000_000 + i as u64 * 100);
        if v.alerts.iter().any(|a| a.key.starts_with("bouclier")) {
            shown.push(i);
        }
    }
    shown
}

#[test]
fn des_boucliers_qui_remontent_ne_sont_pas_un_probleme() {
    // NAV, puis SCM : l'ancien niveau un instant, puis zéro, puis la recharge.
    let nav = std::iter::repeat_n((1., true), 100);
    let climb = (0..300).map(|i| (i as f32 / 300., false));
    assert_eq!(shield_story(nav.chain([(1., false), (1., false)]).chain(climb)), []);
    // Ils restent à zéro : Nova le dit, après quelques secondes.
    let stuck = shield_story(std::iter::repeat_n((1., true), 10).chain(std::iter::repeat_n((0.05, false), 150)));
    assert!(stuck[0] >= 60 && stuck[0] <= 75, "{stuck:?}");
    // En plein combat, la chute est dite tout de suite.
    let hit = shield_story(std::iter::repeat_n((1., false), 50).chain((0..10).map(|i| (0.45 - i as f32 * 0.03, false))));
    assert_eq!(hit[0], 50);
}

#[test]
fn une_panne_doit_durer_avant_d_etre_dite() {
    use sc_telemetry_proto::v1::vehicle_annunciator::AnnunciatorState as A;
    let mut frame = Sim::new(0).frame(1);
    frame.vehicle.as_mut().unwrap().state.as_mut().unwrap().annunciators.as_mut().unwrap().wpn = A::MinorOn.into();
    let mut watch = copilot_core::watch::Watch::default();
    let mut at = |ms: u64| { let mut v = view::build(Some(&frame), None, &[], 0); watch.settle(&mut v, ms); v.alerts };
    assert!(at(0).is_empty());
    assert!(at(3000).is_empty());
    let later = at(4500);
    assert_eq!((later[0].level, later[0].text.as_str(), later[0].urgent), ("jaune", "Panne légère : armes.", false));
}

#[test]
fn une_overdose_est_rouge() {
    let mut sim = Sim::new(0);
    sim.aboard = false;
    let mut frame = sim.frame(1);
    frame.actor.as_mut().unwrap().vitals.as_mut().unwrap().intoxication_level = 3;
    let v = view::build(Some(&frame), None, &[], 0);
    assert_eq!((v.heart, v.body_temp, v.drugs), (Some(72.), Some(37.), 3));
    assert_eq!((v.alerts[0].level, v.alerts[0].key), ("rouge", "drogue"));
}

/// Phrases dites en jeu le 22 décembre 2026, et des erreurs d'écoute courantes.
#[test]
fn un_mot_presque_juste_suffit() {
    use copilot_core::commands::{near, spoken, Near};
    let id = |t: &str| spoken(t).map(|c| c.id).or(match near(t) { Some(Near::Sure(c)) => Some(c.id), _ => None });
    for (said, expected) in [
        ("Change le mode de vol.", "flight_mode"), ("Changer de mode de vol", "flight_mode"), ("Passe de SCM à NAV.", "nav"), ("Passe en NAV.", "nav"),
        ("Passe en SCM.", "scm"), ("Passe en mode scan.", "op_scan"), ("Passe en mode scanne.", "op_scan"), ("Passe en mode Stan.", "op_scan"), ("Mode scanner.", "op_scan"),
        ("Passe aux armes.", "op_guns"), ("Éteint les feux.", "lights_off"), ("Allumez les phares.", "lights_on"), ("Envoie un pingue.", "ping"),
        ("Passe en navigations.", "nav"), ("Active la vision nocture.", "night_on"), ("Sort le train.", "gear_down"),
    ] {
        assert_eq!(id(said), Some(expected), "{said}");
    }
    // Jamais l'inverse de ce qui est demandé, et jamais une simple discussion.
    for talk in ["Coupe les alarmes de la maison.", "On passe une bonne soirée.", "Tu crois que je dois sortir le train ?", "N'allume pas les feux."] {
        assert_eq!(id(talk), None, "{talk}");
    }
    assert_eq!(id("Désactive la stabilité."), Some("stable_off"));
    assert_eq!(id("Désactive la protection G."), Some("gsafe_off"));
}

#[test]
fn les_mots_simplifies_ne_melangent_pas_deux_ordres() {
    let mut seen = std::collections::HashMap::new();
    for c in COMMANDS {
        for p in c.phrases {
            let key = commands::roots(&p.to_lowercase().replace(['\'', '-'], " ").replace(['é', 'è', 'ê'], "e").replace('à', "a"));
            if let Some(other) = seen.insert(key, c.id) {
                assert_eq!(other, c.id, "« {p} »");
            }
        }
    }
}

#[test]
fn nova_retient_les_mots_exacts() {
    use copilot_core::commands::to_remember;
    assert_eq!(to_remember("Nova, retiens que mon vaisseau préféré est le Meteor.").as_deref(), Some("mon vaisseau préféré est le Meteor"));
    assert_eq!(to_remember("Souviens-toi que je m'appelle Zed !").as_deref(), Some("je m'appelle Zed"));
    assert_eq!(to_remember("Tu retiens bien ?"), None);
    assert_eq!(to_remember("Retiens."), None);
}

/// Ce que Whisper a vraiment écrit avec trois voix différentes.
#[test]
fn des_mots_deformes_font_poser_la_question() {
    use copilot_core::commands::{near, spoken, Near};
    for (said, expected) in [
        ("Mutscan", "op_scan"), ("Banelazone", "ping"), ("Tasse en mode combat.", "scm"), ("Passons en mode combat.", "scm"), ("Passons-mode combat.", "scm"),
        ("Passons au mode scan.", "op_scan"), ("Taises en mode Analyse.", "op_scan"), ("Tasse de SCM à Navi", "nav"), ("Scan la cible.", "scan"),
    ] {
        let id = spoken(said).map(|c| c.id).or(near(said).map(|n| match n { Near::Sure(c) | Near::Maybe(c) => c.id }));
        assert_eq!(id, Some(expected), "{said}");
    }
    // Une discussion reste une discussion.
    for talk in [
        "Salut !", "Salut Nova, comment tu vas aujourd'hui ?", "Raconte-moi une blague.", "Je m'ennuie un peu.", "Il fait beau ici.", "Merci beaucoup.", "Tu es drôle.",
        "Je suis fatigué ce soir.", "Le combat était dur.", "J'aime bien ce vaisseau.", "On va à Lorville.", "N'allume pas les feux.", "Je ne veux pas passer en mode combat.",
        "C'est quoi le mode scan ?", "Mon train est cassé.", "Bonne nuit.", "Les feux de la ville sont beaux.",
    ] {
        assert!(spoken(talk).is_none() && near(talk).is_none(), "{talk}");
    }
}

/// Zone d'armistice, navigation et voyage quantum : le jeu coupe des systèmes, rien n'est en panne.
#[test]
fn ce_que_le_jeu_coupe_n_est_pas_une_panne() {
    use sc_telemetry_proto::v1::{vehicle_annunciator::AnnunciatorState as A, QuantumTravelState, VehicleMasterMode};
    let scene = |armistice: bool, nav: bool, traveling: bool| {
        let mut frame = Sim::new(0).frame(1);
        frame.actor.as_mut().unwrap().state.as_mut().unwrap().location.as_mut().unwrap().armistice_zone = armistice;
        let state = frame.vehicle.as_mut().unwrap().state.as_mut().unwrap();
        state.power.as_mut().unwrap().powerplants = true;
        let lights = state.annunciators.as_mut().unwrap();
        (lights.wpn, lights.shld, lights.thr, lights.cool) = (A::MinorOn.into(), A::MajorOn.into(), A::MajorOn.into(), A::MinorOn.into());
        state.master_mode.as_mut().unwrap().mode = if nav { VehicleMasterMode::Navigation } else { VehicleMasterMode::Scm }.into();
        if traveling {
            state.quantum_travel.as_mut().unwrap().state = QuantumTravelState::Traveling.into();
        }
        view::build(Some(&frame), None, &[], 0)
    };
    let names = |v: &view::View| v.ship.as_ref().unwrap().faults.as_ref().unwrap().iter().map(|f| f.name).collect::<Vec<_>>();
    assert_eq!(names(&scene(false, false, false)), ["Armes", "Propulseurs", "Boucliers", "Refroidissement"]);
    assert_eq!(names(&scene(true, false, false)), ["Propulseurs", "Boucliers", "Refroidissement"]);
    assert_eq!(names(&scene(false, true, false)), ["Propulseurs", "Refroidissement"]);
    // La chauffe reste une vraie alerte, même en voyage.
    assert_eq!(names(&scene(false, true, true)), ["Refroidissement"]);
    assert!(commands::answer(Info::Weapons, &scene(true, false, false)).contains("armistice"));

    // Au retour en combat, on laisse quelques secondes aux armes et aux boucliers.
    let mut watch = copilot_core::watch::Watch::default();
    let mut at = |ms: u64, armistice, nav| { let mut v = scene(armistice, nav, false); watch.settle(&mut v, ms); names(&v) };
    assert_eq!(at(1000, true, true), ["Propulseurs", "Refroidissement"]);
    assert_eq!(at(5000, false, false), ["Propulseurs", "Refroidissement"]);
    assert_eq!(at(9500, false, false), ["Armes", "Propulseurs", "Boucliers", "Refroidissement"]);
}
