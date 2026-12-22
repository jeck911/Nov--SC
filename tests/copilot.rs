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
    assert_eq!(ask(&frame, Info::Weapons), "Toutes tes armes sont prêtes à tirer.");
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
    for id in ["eject", "destruct", "exit", "jettison", "power_off", "doors_open"] {
        assert!(matches!(commands::find(id).unwrap().kind, Kind::Risky(_)), "{id}");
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
