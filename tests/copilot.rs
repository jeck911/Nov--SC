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
