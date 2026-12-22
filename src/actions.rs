//! Les raccourcis. Une action ne part que sur un clic du joueur, jamais depuis la télémétrie.

use sc_telemetry_proto::v1::{
    TelemetryStreamResponse, TriggerGameActionStatus, VehicleComponentDeploymentState as Deploy,
    VehicleMasterMode, QuantumTravelState,
};
use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Button {
    pub id: &'static str,
    pub name: &'static str,
    pub state: &'static str,
    pub on: bool,
    /// Faux quand le jeu ne propose pas cette action.
    pub available: bool,
}

pub const SHIP: [&str; 8] = [
    "ready", "gear", "atc", "mode", "quantum", "lights", "ping", "starmap",
];
pub const FOOT: [&str; 4] = ["mobiglas", "starmap", "flashlight", "helmet"];

fn master_mode(frame: Option<&TelemetryStreamResponse>) -> VehicleMasterMode {
    frame
        .and_then(|f| f.vehicle.as_ref()?.state.as_ref()?.master_mode.as_ref())
        .map_or(VehicleMasterMode::Unspecified, |m| m.mode())
}

/// Noms d'actions du jeu pour un bouton, par ordre de préférence.
fn candidates(id: &str, frame: Option<&TelemetryStreamResponse>) -> &'static [&'static str] {
    match id {
        "ready" => &["v_flightready"],
        "gear" => &["v_toggle_landing_system"],
        "atc" => &["v_atc_request"],
        "mode" if master_mode(frame) == VehicleMasterMode::Navigation => {
            &["v_master_mode_set_scm", "v_master_mode_cycle"]
        }
        "mode" => &["v_master_mode_set_nav", "v_master_mode_cycle"],
        "quantum" => &["v_toggle_qdrive_engagement"],
        "lights" => &["v_lights"],
        "ping" => &["v_invoke_ping"],
        "starmap" => &["v_starmap"],
        "mobiglas" => &["mobiglas"],
        "flashlight" => &["toggle_flashlight"],
        "helmet" => &["toggleEquipHelmet"],
        _ => &[],
    }
}

/// L'action à envoyer, si le jeu l'a bien annoncée dans sa liste.
pub fn resolve(
    id: &str,
    frame: Option<&TelemetryStreamResponse>,
    offered: &[String],
) -> Option<&'static str> {
    candidates(id, frame)
        .iter()
        .copied()
        .find(|name| offered.iter().any(|o| o == name))
}

/// Les emotes que le jeu annonce dans sa liste.
pub fn emotes(offered: &[String]) -> Vec<String> {
    offered.iter().filter(|name| name.starts_with("emote_")).cloned().collect()
}

pub fn buttons(
    ids: &[&'static str],
    frame: Option<&TelemetryStreamResponse>,
    offered: &[String],
) -> Vec<Button> {
    let vehicle = frame.and_then(|f| f.vehicle.as_ref()?.state.as_ref());
    ids.iter()
        .map(|&id| {
            let (name, state, on) = match id {
                "ready" => {
                    let on = vehicle
                        .and_then(|v| v.power.as_ref())
                        .is_some_and(|p| p.powerplants && p.engines);
                    ("Prêt au vol", if on { "Systèmes allumés" } else { "Tout préparer" }, on)
                }
                "gear" => {
                    let gear = vehicle
                        .and_then(|v| v.flight.as_ref()?.state.as_ref())
                        .map_or(Deploy::Unspecified, |s| s.gear());
                    let label = match gear {
                        Deploy::Unspecified => "Sortir ou rentrer",
                        Deploy::Retracted => "Rentré",
                        Deploy::Deploying => "Sortie en cours",
                        Deploy::Deployed => "Sorti",
                        Deploy::Retracting => "Rentrée en cours",
                    };
                    ("Train d'atterrissage", label, matches!(gear, Deploy::Deployed | Deploy::Deploying))
                }
                "atc" => ("Contacter l'ATC", "Demande d'atterrissage", false),
                "mode" => {
                    let mode = master_mode(frame);
                    let label = match mode {
                        VehicleMasterMode::Navigation => "NAV",
                        VehicleMasterMode::Scm => "SCM",
                        VehicleMasterMode::Stealth => "Furtif",
                        VehicleMasterMode::Unspecified => "Changer de mode",
                    };
                    ("Mode de vol", label, mode == VehicleMasterMode::Navigation)
                }
                "quantum" => {
                    let state = vehicle
                        .and_then(|v| v.quantum_travel.as_ref())
                        .map_or(QuantumTravelState::Unspecified, |q| q.state());
                    (
                        "Quantum",
                        quantum_label(state),
                        matches!(state, QuantumTravelState::Traveling | QuantumTravelState::Aligning),
                    )
                }
                "lights" => match vehicle {
                    Some(v) if v.lights_enabled => ("Feux", "Allumés", true),
                    Some(_) => ("Feux", "Éteints", false),
                    None => ("Feux", "Allumer ou éteindre", false),
                },
                "ping" => ("Ping radar", "Balayer la zone", false),
                "starmap" => ("Carte stellaire", "Ouvrir", false),
                "mobiglas" => ("mobiGlas", "Ouvrir ou fermer", false),
                "flashlight" => ("Lampe torche", "Allumer ou éteindre", false),
                _ => ("Casque", "Mettre ou retirer", false),
            };
            Button { id, name, state, on, available: resolve(id, frame, offered).is_some() }
        })
        .collect()
}

pub fn quantum_label(state: QuantumTravelState) -> &'static str {
    match state {
        QuantumTravelState::Unspecified => "Engager",
        QuantumTravelState::Off => "Éteint",
        QuantumTravelState::Idle => "Prêt",
        QuantumTravelState::Aligning => "Calibrage",
        QuantumTravelState::Traveling => "En voyage",
        QuantumTravelState::Cooldown => "Refroidissement",
    }
}

/// Toutes les réponses que `explain` peut donner.
pub const REPLIES: [&str; 6] = [
    "C'est fait.",
    "Le jeu ne connaît pas cette action.",
    "Impossible dans ta situation actuelle.",
    "Trop rapide, attends un instant.",
    "Le jeu bloque cette action pour le moment.",
    "Le jeu a refusé cette action.",
];

/// Réponse du jeu, en clair.
pub fn explain(status: TriggerGameActionStatus) -> Result<&'static str, &'static str> {
    use TriggerGameActionStatus as S;
    match status {
        S::Ok => Ok(REPLIES[0]),
        S::UnknownAction => Err(REPLIES[1]),
        S::MapInactive => Err(REPLIES[2]),
        S::RateLimited => Err(REPLIES[3]),
        S::Filtered => Err(REPLIES[4]),
        S::Failed | S::HoldNotAllowed | S::Unspecified => Err(REPLIES[5]),
    }
}

pub const NOT_PILOTING: &str = "Tu n'es pas aux commandes d'un vaisseau.";
pub const NEEDS_NAV: &str = "Passe d'abord en mode navigation.";

/// Précise un refus « impossible maintenant » quand la situation du joueur l'explique.
pub fn precise(reply: &'static str, action: &str, view: &crate::view::View) -> &'static str {
    let ship_only = action.starts_with("v_") && action != "v_starmap";
    let nav = view.ship_buttons.iter().any(|b| b.id == "mode" && b.on);
    if reply != REPLIES[2] || !ship_only {
        reply
    } else if !view.piloting {
        NOT_PILOTING
    } else if action == "v_toggle_qdrive_engagement" && !nav {
        NEEDS_NAV
    } else {
        reply
    }
}
