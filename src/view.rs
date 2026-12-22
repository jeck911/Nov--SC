//! Transforme une trame officielle en données prêtes à afficher. `None` veut dire « pas de donnée ».

use sc_telemetry_proto::v1::{
    vehicle_annunciator::AnnunciatorState, ActorLocomotionState, ContractDetails, GameState,
    Gauge, TelemetryStreamResponse,
};
use serde::Serialize;

use crate::actions::{self, Button};

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct View {
    /// « menu », « loading » ou « game ».
    pub session: &'static str,
    pub situation: &'static str,
    pub piloting: bool,
    pub place: Option<String>,
    pub armistice: bool,
    pub crime_stat: u32,
    pub balance: Option<i64>,
    pub health: Option<f32>,
    pub oxygen: Option<f32>,
    pub hunger: Option<f32>,
    pub thirst: Option<f32>,
    pub body_temp: Option<f32>,
    pub heart_rate: Option<f32>,
    pub outside_temp: Option<f32>,
    pub breathable: Option<bool>,
    pub pressure: Option<f32>,
    pub ship: Option<Ship>,
    pub contract: Option<Contract>,
    pub alerts: Vec<Alert>,
    pub ship_buttons: Vec<Button>,
    pub foot_buttons: Vec<Button>,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Ship {
    pub name: String,
    pub hull: Option<f32>,
    /// Une (bulle), deux (avant, arrière) ou quatre faces (avant, arrière, gauche, droite).
    pub shields: Vec<f32>,
    pub hydrogen: Option<f32>,
    pub quantum_fuel: Option<f32>,
    pub speed: Option<f32>,
    pub landed: bool,
    pub quantum: &'static str,
    pub destination: Option<String>,
    pub eta: Option<f32>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Contract {
    pub title: String,
    pub giver: String,
    pub objective: Option<String>,
    pub done: u32,
    pub total: u32,
    pub seconds_left: Option<i64>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Alert {
    pub urgent: bool,
    pub text: String,
}

fn ratio(gauge: Option<&Gauge>) -> Option<f32> {
    gauge
        .filter(|g| g.max > 0.0)
        .map(|g| (g.current / g.max).clamp(0.0, 1.0))
}

pub fn build(
    frame: Option<&TelemetryStreamResponse>,
    contract: Option<&ContractDetails>,
    offered: &[String],
    now_ms: i64,
) -> View {
    let mut view = View {
        ship_buttons: actions::buttons(&actions::SHIP, frame, offered),
        foot_buttons: actions::buttons(&actions::FOOT, frame, offered),
        session: "menu",
        ..View::default()
    };
    let Some(frame) = frame else { return view };

    let actor = frame.actor.as_ref();
    view.session = match frame.game.as_ref().map(|g| g.state()) {
        Some(GameState::Loading) => "loading",
        _ if actor.is_some() => "game",
        _ => "menu",
    };
    let now = frame
        .header
        .as_ref()
        .map(|h| h.game_time_unix_ms)
        .filter(|t| *t > 0)
        .unwrap_or(now_ms);

    if let Some(v) = actor.and_then(|a| a.vitals.as_ref()) {
        view.health = ratio(v.health.as_ref());
        view.oxygen = ratio(v.oxygen.as_ref());
        view.hunger = ratio(v.hunger.as_ref());
        view.thirst = ratio(v.thirst.as_ref());
        view.body_temp = v.body_temperature.as_ref().map(|g| g.current);
        view.heart_rate = Some(v.heart_rate).filter(|r| *r > 0.0);
        view.pressure = Some(v.pressure);
    }
    if let Some(e) = actor.and_then(|a| a.environment.as_ref()) {
        view.outside_temp = Some(e.external_temperature);
        view.breathable = Some(e.breathable_atmosphere);
    }
    if let Some(s) = actor.and_then(|a| a.state.as_ref()) {
        view.situation = match s.locomotion() {
            ActorLocomotionState::OnFoot => "À pied",
            ActorLocomotionState::Eva => "En sortie spatiale",
            ActorLocomotionState::Seated => "Assis",
            ActorLocomotionState::Unspecified => "",
        };
        view.balance = Some(s.uec_balance);
        view.crime_stat = s.crime_stat;
        if let Some(l) = &s.location {
            view.armistice = l.armistice_zone;
            view.place = l.hierarchy.last().map(|n| n.display_name.clone());
        }
    }
    view.contract = contract.map(|c| Contract {
        title: c.title.clone(),
        giver: c.giver_name.clone(),
        objective: c.current_objective.as_ref().map(|o| o.text.clone()),
        done: c.objectives_completed,
        total: c.objectives_total,
        seconds_left: c.ends_at_unix_ms.map(|end| ((end - now) / 1000).max(0)),
    });

    if let Some(s) = frame.vehicle.as_ref().and_then(|v| v.state.as_ref()) {
        view.piloting = true;
        let flight = s.flight.as_ref();
        let dials = flight.and_then(|f| f.instruments.as_ref());
        let quantum = s.quantum_travel.as_ref();
        view.ship = Some(Ship {
            name: s.name.clone(),
            hull: s.health,
            shields: s.shields.as_ref().map(|x| x.faces.clone()).unwrap_or_default(),
            hydrogen: dials.map(|d| d.hydrogen_fuel),
            quantum_fuel: dials.and_then(|d| d.quantum_fuel),
            speed: dials.map(|d| d.speed),
            landed: flight.and_then(|f| f.state.as_ref()).is_some_and(|x| x.is_landed),
            quantum: quantum.map_or("Aucun", |q| actions::quantum_label(q.state())),
            destination: quantum
                .and_then(|q| q.destination.as_ref())
                .map(|d| d.display_name.clone()),
            eta: quantum.and_then(|q| q.eta_seconds),
        });
    }
    view.alerts = alerts(frame, &view);
    view
}

fn alerts(frame: &TelemetryStreamResponse, view: &View) -> Vec<Alert> {
    let mut out = Vec::new();
    let mut add = |urgent, text: String| out.push(Alert { urgent, text });
    let pct = |r: f32| format!("{} %", (r * 100.0).round());

    let state = frame.vehicle.as_ref().and_then(|v| v.state.as_ref());
    let missile = state
        .and_then(|s| s.annunciators.as_ref())
        .is_some_and(|a| {
            !matches!(
                a.misl(),
                AnnunciatorState::Unspecified | AnnunciatorState::Nominal | AnnunciatorState::Off
            )
        });
    if missile {
        add(true, "Missile en approche !".into());
    }
    if let Some(o) = view.oxygen.filter(|o| *o < 0.3) {
        add(true, format!("Oxygène à {}.", pct(o)));
    }
    if let Some(h) = view.health.filter(|h| *h < 0.5) {
        add(true, format!("Santé à {}. Soigne-toi.", pct(h)));
    }
    if let Some(ship) = &view.ship {
        if let Some(h) = ship.hull.filter(|h| *h < 0.5) {
            add(true, format!("Coque à {}.", pct(h)));
        }
        let shields_off = state
            .and_then(|s| s.power.as_ref())
            .is_some_and(|p| !p.shield_generators);
        if !ship.shields.is_empty() && shields_off {
            if !ship.landed {
                add(false, "Les boucliers sont éteints.".into());
            }
        } else {
            let names: &[&str] = match ship.shields.len() {
                1 => &["Bouclier"],
                2 => &["Bouclier avant", "Bouclier arrière"],
                _ => &["Bouclier avant", "Bouclier arrière", "Bouclier gauche", "Bouclier droit"],
            };
            for (name, level) in names.iter().zip(&ship.shields) {
                if *level < 0.5 {
                    add(*level < 0.25, format!("{name} à {}.", pct(*level)));
                }
            }
        }
        if let Some(f) = ship.hydrogen.filter(|f| *f < 0.2) {
            add(f < 0.1, format!("Hydrogène à {}. Pense à ravitailler.", pct(f)));
        }
        if let Some(f) = ship.quantum_fuel.filter(|f| *f < 0.2) {
            add(false, format!("Carburant quantum à {}.", pct(f)));
        }
    }
    if let Some(t) = view.thirst.filter(|t| *t < 0.35) {
        add(false, format!("Hydratation à {}. Pense à boire.", pct(t)));
    }
    if let Some(h) = view.hunger.filter(|h| *h < 0.35) {
        add(false, format!("Faim à {}. Pense à manger.", pct(h)));
    }
    if let Some(s) = view.contract.as_ref().and_then(|c| c.seconds_left).filter(|s| *s < 600) {
        add(false, format!("Le contrat se termine dans {} min.", s / 60));
    }
    out.sort_by_key(|a| !a.urgent);
    out
}
