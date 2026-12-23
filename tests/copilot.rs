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
    assert_eq!(id("Trix, est-ce que tu peux sortir le train d'atterrissage, s'il te plaît ?"), Some("gear_down"));
    assert_eq!(id("Allume les phares."), Some("lights_on"));
    assert_eq!(id("Éjection !"), Some("eject"));
    assert_eq!(id("Tu crois que je dois sortir le train ?"), None);
    assert_eq!(id("Ne sors pas le train."), None);
    assert_eq!(id("Raconte-moi une blague."), None);
}

/// Phrases dites en jeu le 22 décembre 2026 : Trix disait « c'est fait » sans rien envoyer.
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
    for talk in ["Trix. Comment ça va ?", "N'éteins pas les feux.", "Tu crois que je dois sortir le train ?", "On va utiliser un petit vaisseau de combat aujourd'hui."] {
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
    assert!(shield_story(nav.chain([(1., false), (1., false)]).chain(climb)).is_empty());
    // Ils restent à zéro : Trix le dit, après quelques secondes.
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
    assert_eq!(to_remember("Trix, retiens que mon vaisseau préféré est le Meteor.").as_deref(), Some("mon vaisseau préféré est le Meteor"));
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
        "Salut !", "Salut Trix, comment tu vas aujourd'hui ?", "Raconte-moi une blague.", "Je m'ennuie un peu.", "Il fait beau ici.", "Merci beaucoup.", "Tu es drôle.",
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

#[test]
fn le_journal_technique_ne_note_que_les_changements() {
    let mut view = copilot_core::view::View { session: "game", ship: Some(copilot_core::view::Ship { flight_mode: "SCM", hull: Some(0.5), ..Default::default() }), ..Default::default() };
    let mut trail = copilot_core::trace::Trail::default();
    assert!(trail.step("connected", &view).unwrap().contains("mode de vol : SCM"));
    assert_eq!(trail.step("connected", &view), None);
    view.ship.as_mut().unwrap().flight_mode = "NAV";
    assert_eq!(trail.step("connected", &view).unwrap(), "mode de vol : NAV");
    assert_eq!(trail.step("offline", &view).unwrap(), "connexion : offline");
    assert!(copilot_core::trace::numbers(&view).starts_with("coque 50 %"));
}

/// Ce que Whisper a vraiment écrit pour « Trix, éteins les moteurs » et « Trix, sors le train ».
#[test]
fn son_nom_est_reconnu_meme_mal_ecrit() {
    use copilot_core::commands::spoken;
    for (said, id) in [
        ("Trix est en les moteurs.", "thrusters_off"), ("Trix est à les moteurs.", "thrusters_off"), ("Chris est en le moteur.", "thrusters_off"),
        ("Tri, sort le train.", "gear_down"), ("Tris, sort le train.", "gear_down"), ("Trix, allume les feux.", "lights_on"), ("Nova, allume les feux.", "lights_on"),
    ] {
        assert_eq!(spoken(said).map(|c| c.id), Some(id), "{said}");
    }
    assert!(copilot_core::lingo::small_talk("Salut Tris, ça va ?", 0).is_some());
}

#[test]
fn l_azimut_reste_entre_0_et_359() {
    for (sent, shown) in [(0., Some(0)), (42.4, Some(42)), (359.7, Some(0)), (360., Some(0)), (-90., Some(270)), (f32::NAN, None)] {
        let mut frame = Sim::new(0).frame(1);
        frame.vehicle.as_mut().unwrap().state.as_mut().unwrap().flight.as_mut().unwrap().instruments.as_mut().unwrap().heading = sent;
        assert_eq!(view::build(Some(&frame), None, &offered(), 0).ship.unwrap().heading, shown, "{sent}");
    }
}

#[test]
fn la_navigation_vient_du_jeu() {
    let mut frame = Sim::new(0).frame(1);
    let q = frame.vehicle.as_mut().unwrap().state.as_mut().unwrap().quantum_travel.as_mut().unwrap();
    (q.spool_ratio, q.calibration_ratio) = (0.5, 1.2);
    let v = view::build(Some(&frame), None, &offered(), 0);
    let s = v.ship.unwrap();
    assert_eq!((v.system.as_deref(), v.place.as_deref(), v.jurisdiction.as_deref()), (Some("Stanton"), Some("ArcCorp"), Some("UEE")));
    assert_eq!((s.spool, s.calibration, s.quantum), (Some(0.5), Some(1.), "Prêt"));
    frame.actor.as_mut().unwrap().state.as_mut().unwrap().location.as_mut().unwrap().jurisdiction = None;
    assert_eq!(view::build(Some(&frame), None, &offered(), 0).jurisdiction, None);
}

mod commerce {
    use copilot_core::trade::{self, ask, Ask, Here, Law, Load, Market, Side};
    use serde_json::json;

    const NOW: i64 = 1_800_000_000;

    fn market() -> Market {
        let mut m = Market::default();
        let price = |good: &str, terminal: u32, sell: u32, stock: u8, days: i64| json!({"commodity_name": good, "id_terminal": terminal, "price_sell": sell, "price_buy": 0, "status_sell": stock, "status_buy": 0, "date_modified": NOW - days * 86_400});
        m.set_prices(&json!({"status": "ok", "data": [
            price("Savrilium", 1, 150_000, 1, 2), price("Savrilium", 2, 130_000, 1, 0), price("Savrilium", 3, 110_000, 5, 20), price("Savrilium", 4, 100_000, 1, 0),
            price("Savrilium", 5, 900_000, 7, 0), price("Savrilium", 6, 800_000, 1, 200), price("Titanium", 2, 500, 1, 0), price("Copper", 2, 10, 1, 0), price("Copper (Ore)", 2, 90, 1, 0),
        ]})).unwrap();
        let place = |id: u32, name: &str, system: &str, orbit: u32, moon: Option<&str>, faction: Option<&str>| json!({"id": id, "is_available_live": 1, "displayname": name, "star_system_name": system, "planet_name": null, "moon_name": moon, "city_name": null, "id_orbit": orbit, "faction_name": faction});
        m.set_terminals(&json!({"status": "ok", "data": [
            place(1, "The Golden Riviera", "Pyro", 10, None, Some("Headhunters")), place(2, "Orison", "Stanton", 20, None, Some("United Empire of Earth")), place(3, "Levski", "Nyx", 30, None, Some("People's Alliance")),
            place(4, "Area 18", "Stanton", 21, None, Some("United Empire of Earth")), place(5, "Plein", "Stanton", 21, None, None), place(6, "Vieux", "Stanton", 21, None, None),
        ]})).unwrap();
        m.add_distances(&json!({"status": "ok", "data": [
            {"id_orbit_origin": 20, "id_orbit_destination": 21, "distance": "42", "orbit_origin_name": "Crusader", "orbit_destination_name": "ArcCorp", "star_system_origin_name": "Stanton", "star_system_destination_name": "Stanton"},
            {"id_orbit_origin": 20, "id_orbit_destination": 10, "distance": "200", "orbit_origin_name": "Crusader", "orbit_destination_name": "Bloom", "star_system_origin_name": "Stanton", "star_system_destination_name": "Pyro"},
        ]})).unwrap();
        m
    }

    fn at(path: &[&str]) -> Here {
        Here { path: path.iter().map(|p| p.to_string()).collect() }
    }

    #[test]
    fn le_meilleur_prix_par_systeme_puis_le_plus_proche() {
        let said = trade::answer(&market(), "Savrilium", Side::Sell, &Default::default(), &at(&["Stanton System", "ArcCorp", "Area18"]), NOW);
        assert_eq!(said, "Savrilium, à la vente. Sur Stanton, le meilleur prix est à Orison : 130 000 le SCU. Sur Pyro, le meilleur prix est à The Golden Riviera : 150 000. \
            Sur Nyx, le meilleur prix est à Levski : 110 000, mais bientôt plein, prix vu il y a 20 jours. Le plus proche de toi est Area 18 : 100 000. Va plutôt à Orison, tu gagneras 30 000 de plus par SCU.");
        // En orbite de Crusader, Orison est déjà dans la liste.
        assert!(trade::answer(&market(), "Savrilium", Side::Sell, &Default::default(), &at(&["Stanton", "Crusader"]), NOW).ends_with("Orison est tout près de toi."));
        assert!(trade::answer(&market(), "Savrilium", Side::Sell, &Default::default(), &at(&["Stanton", "Crusader", "Orison"]), NOW).ends_with("Tu es déjà au bon endroit."));
        assert!(trade::answer(&market(), "Savrilium", Side::Sell, &Default::default(), &at(&["Nyx System"]), NOW).ends_with("prix vu il y a 20 jours."));
        assert!(trade::answer(&market(), "Savrilium", Side::Sell, &Default::default(), &at(&[]), NOW).ends_with("prix vu il y a 20 jours."));
    }

    #[test]
    fn un_lieu_plein_ou_un_vieux_prix_ne_compte_pas() {
        let offers = market().offers("Savrilium", Side::Sell, &at(&[]), NOW);
        assert_eq!(offers.iter().map(|o| o.place.as_str()).collect::<Vec<_>>(), ["The Golden Riviera", "Orison", "Levski", "Area 18"]);
        assert_eq!(offers[2].law, Law::Local);
        // Le minerai n'est pas confondu avec le métal.
        assert_eq!(market().offers("Copper", Side::Sell, &at(&[]), NOW)[0].price, 10.);
    }

    #[test]
    fn toute_la_soute_au_meme_endroit() {
        let hold = [Load { id: "Savrilium".into(), scu: 2 }, Load { id: "Titanium".into(), scu: 100 }];
        let best = &market().whole(&hold, &at(&[]), NOW)[0];
        assert_eq!((best.offer.place.as_str(), best.offer.price, best.takes), ("Orison", 310_000., 2));
        assert!(trade::answer_hold(&market(), &hold, &Default::default(), &at(&["Stanton", "Crusader", "Orison"]), NOW).starts_with("Pour tout vendre au même endroit : Sur Stanton, le meilleur prix est à Orison : 310 000 au total"));
        assert_eq!(trade::answer_hold(&market(), &[], &Default::default(), &at(&[]), NOW), trade::EMPTY_HOLD);
    }

    #[test]
    fn la_question_est_comprise() {
        let sell = |g| Some(Ask::Good(Side::Sell, g));
        for (said, expected) in [
            ("Trix, dis-moi où vendre mon Savrilium.", sell("Savrilium")), ("Où vendre du savrilium ?", sell("Savrilium")), ("Où vendre le Savrillium au mieux ?", sell("Savrilium")),
            ("C'est quoi le prix de l'or ?", sell("Gold")), ("Où acheter du titane ?", Some(Ask::Good(Side::Buy, "Titanium"))), ("Où vendre des fournitures médicales ?", sell("Medical Supplies")),
            ("Où vendre du carburant hydrogène ?", sell("Hydrogen Fuel")), ("Où vendre ma cargaison ?", Some(Ask::Hold)), ("Où vendre ce que je transporte ?", Some(Ask::Hold)),
            ("Je transporte 40 SCU de titane.", Some(Ask::Carry("Titanium", Some(40)))), ("Je transporte du Savrilium.", Some(Ask::Carry("Savrilium", None))), ("Je ne transporte plus rien.", Some(Ask::Empty)),
            ("Ajoute, pour le commerce, du Savrilium.", Some(Ask::Add("Savrilium", None))), ("Ajoute 20 SCU de titane.", Some(Ask::Add("Titanium", Some(20)))), ("Enlève le Savrilium.", Some(Ask::Drop("Savrilium"))),
            ("Retire mon casque.", None), ("Enlève le casque.", None), ("Retire le train.", None), ("Ajoute un souvenir.", Some(Ask::Add("Souvenirs", None))),
            ("Ouvendre mon art.", sell("Gold")), ("Ou vendre du styloan.", sell("Stileron")), ("Ou vendre du cantonium.", sell("Quantainium")),
            // Ce qui n'est pas du commerce reste à sa place.
            ("Où acheter un casque ?", None), ("Largue la cargaison.", None), ("Comment faire pour vendre mon vaisseau ?", None), ("Il me reste combien d'hydrogène ?", None), ("Éteins les moteurs.", None), ("J'ai faim.", None),
        ] {
            assert_eq!(ask(said), expected, "{said}");
        }
    }

    #[test]
    fn windows_ecrit_les_nombres_en_lettres() {
        for (said, scu) in [("ajoute vingt S C U de titane", 20), ("Trix ajoute dans la soute cent vingt-cinq caisses de titane", 125), ("je transporte quatre-vingt-seize S C U de titane", 96), ("mets soixante et onze unités de titane dans la soute", 71), ("ajoute deux cent S C U de titane", 200), ("ajoute mille S C U de titane", 1000), ("Trix ajoute quinze S C U de titane dans la soute s'il te plaît", 15)] {
            assert!(matches!(ask(said), Some(Ask::Add("Titanium", Some(n)) | Ask::Carry("Titanium", Some(n))) if n == scu), "{said} : {:?}", ask(said));
        }
        for (said, expected) in [("ajoute dans la soute du Savrilium", Ask::Add("Savrilium", None)), ("ajoute du Savrilium dans la soute", Ask::Add("Savrilium", None)), ("retire de la soute le Savrilium", Ask::Drop("Savrilium")), ("combien vaut le Savrilium", Ask::Good(Side::Sell, "Savrilium")), ("où est-ce que je peux acheter du titane", Ask::Good(Side::Buy, "Titanium")), ("ma soute est vide", Ask::Empty)] {
            assert_eq!(ask(said), Some(expected), "{said}");
        }
    }

    #[test]
    fn chaque_marchandise_a_guetter_est_comprise() {
        for (name, french) in trade::GOODS {
            let said = french.first().unwrap_or(name);
            assert_eq!(ask(&format!("ajoute du {said}")), Some(Ask::Add(name, None)), "{said}");
        }
        assert!(trade::grammar().contains("<item>Savrilium</item>"));
    }

    /// Les phrases du test du 23/12, telles que Whisper les a écrites.
    #[test]
    fn les_phrases_du_vrai_test() {
        for (said, expected) in [
            ("Trix ajoute 15 beryllium dans la soute.", Ask::Add("Beryl", Some(15))), ("Ajoute aussi quinze gold.", Ask::Add("Gold", Some(15))), ("Ajoute aussi d'HCU d'aluminium.", Ask::Add("Aluminum", Some(10))),
            ("Trix ajoute 15 SCU de safrilium dans la soute, s'il te plaît.", Ask::Add("Savrilium", Some(15))), ("Où est-ce que je vends l'or le plus cher ?", Ask::Good(Side::Sell, "Gold")),
            ("Je ne te demande pas si l'attaque est possible ou pas. Je te demande si ou je peux vendre mon Savrilium dans Stanton.", Ask::Good(Side::Sell, "Savrilium")),
        ] {
            assert_eq!(ask(said), Some(expected), "{said}");
        }
        let before = Ask::Good(Side::Sell, "Savrilium");
        let said = "Ok, donc Stanton en sécurité ou est-ce que c'est...";
        assert_eq!(trade::next(before.clone(), said), Some(before.clone()));
        let reply = trade::answer(&market(), "Savrilium", Side::Sell, &trade::wanted(said), &at(&["Stanton", "ArcCorp"]), NOW);
        assert_eq!(reply, "Savrilium, à la vente en zone sécurisée. Sur Stanton, le meilleur prix est à Orison : 130 000 le SCU. Le plus proche de toi est Area 18 : 100 000. Va plutôt à Orison, tu gagneras 30 000 de plus par SCU.");
        // Rien dans ce système : elle le dit, et donne le reste.
        assert!(trade::answer(&market(), "Titanium", Side::Sell, &trade::wanted("et dans Pyro ?"), &at(&[]), NOW).starts_with("Titane : aucun lieu où en vendre dans Pyro. Sur Stanton, le meilleur prix est à Orison"));
        assert!(!trade::answer(&market(), "Savrilium", Side::Sell, &trade::wanted("pas dans Pyro"), &at(&[]), NOW).contains("Riviera"));
        assert_eq!(trade::answer(&market(), "Savrilium", Side::Sell, &trade::wanted("et le plus proche ?"), &at(&["Stanton", "ArcCorp", "Area18"]), NOW), "Savrilium, à la vente. Le plus proche est Area 18 : 100 000 le SCU, sur Stanton.");
        // « Sur Stanton, où est-ce que je vends ? » : la marchandise d'avant, sinon la soute. Mais pas un vaisseau.
        assert_eq!(ask("Trix, sur Stanton, où est-ce que je vends ?"), Some(Ask::Hold));
        assert_eq!(trade::next(before.clone(), "Trix, sur Stanton, où est-ce que je vends ?"), Some(before.clone()));
        assert_eq!(ask("Où est-ce que je vends mon vaisseau ?"), None);
        // Une vraie question de sécurité reste une question de sécurité.
        for other in ["Pyro, c'est sécurisé ?", "On est en zone sécurisée ?", "Sors le train.", "Merci."] {
            assert_eq!(trade::next(before.clone(), other), None, "{other}");
        }
        // Trix demande la quantité, le joueur répond.
        for (said, n) in [("quinze", Some(15)), ("15 SCU.", Some(15)), ("Cent vingt", Some(120)), ("sors le train", None), ("merci", None)] {
            assert_eq!(trade::next(Ask::Add("Gold", None), said), n.map(|n| Ask::Carry("Gold", Some(n))), "{said}");
        }
        assert_eq!(trade::merge(Some(Ask::Add("Gold", None)), Some(Ask::Add("Gold", Some(15)))), Some(Ask::Add("Gold", Some(15))));
    }

    /// L'essai de 13 h 35 : un nom mal entendu, redit seul, et des marchandises qu'on ne peut pas acheter.
    #[test]
    fn un_nom_mal_entendu_peut_etre_redit() {
        for (said, name) in [("Ok, où est-ce que je peux acheter de la huido ?", "WiDoW"), ("Où est-ce que je peux trouver la Wido ?", "WiDoW"), ("Ok, où est-ce que je peux acheter le moins cher, le... Slama.", "SLAM"), ("Où est-ce que je peux trouver du néon le moins cher ?", "Neon")] {
            assert_eq!(ask(said), Some(Ask::Good(Side::Buy, name)), "{said}");
        }
        assert_eq!(trade::unnamed("Où est-ce que je peux acheter du blurp ?"), Some(Side::Buy));
        assert_eq!(trade::unnamed("Sors le train."), None);
        assert_eq!(trade::named("Widow.", Side::Buy), Some(Ask::Good(Side::Buy, "WiDoW")));
        for other in ["Sors le train.", "Merci.", "Éteins les feux.", "Oui."] {
            assert_eq!(trade::named(other, Side::Buy), None, "{other}");
        }
        assert_eq!(trade::answer(&market(), "Savrilium", Side::Buy, &Default::default(), &at(&[]), NOW), "Savrilium : aucun comptoir n'en vend. Tu peux seulement en revendre.");
    }

    #[test]
    fn un_autre_systeme_n_est_jamais_le_plus_proche() {
        let mut m = market();
        // UEX donne un trajet plus court vers Pyro que vers la planète voisine.
        m.add_distances(&json!({"status": "ok", "data": [{"id_orbit_origin": 21, "id_orbit_destination": 10, "distance": "38"}, {"id_orbit_origin": 10, "id_orbit_destination": 21, "distance": "38"}]})).unwrap();
        let near = m.offers("Savrilium", Side::Sell, &at(&["Stanton", "ArcCorp"]), NOW).into_iter().filter(|o| o.place != "Area 18").min_by(|a, b| a.far.unwrap_or(1e9).total_cmp(&b.far.unwrap_or(1e9))).unwrap();
        assert_eq!(near.place, "Orison");
    }

    #[test]
    fn dans_quel_systeme_on_est() {
        let v = copilot_core::view::View { system: Some("Stanton System".into()), place: Some("ArcCorp".into()), ..Default::default() };
        assert_eq!(copilot_core::commands::spoken("Dans quel système on est ?").map(|c| c.id), Some("ask_place"));
        assert_eq!(copilot_core::commands::answer(copilot_core::commands::Info::Place, &v), "Tu es à ArcCorp, dans le système Stanton.");
    }

    #[test]
    fn securise_ou_non() {
        assert_eq!(trade::law_here(Some("Stanton"), Some("Crusader Industries")), Law::Safe);
        assert_eq!(trade::law_here(Some("Nyx System"), None), Law::None);
        assert_eq!(trade::law_here(Some("Pyro"), Some("Rough & Ready")), Law::Local);
        assert_eq!(trade::law_here(None, None), Law::Unknown);
        let v = copilot_core::view::View::default();
        assert!(trade::safety("Pyro, c'est sécurisé ?", &v).unwrap().contains("n'est pas sécurisé"));
        assert_eq!(trade::safety("Sors le train.", &v), None);
    }
}
