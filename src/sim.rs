//! Un faux joueur, pour essayer l'application sans lancer le jeu. Il produit de vraies trames.

use sc_telemetry_proto::v1::*;

use crate::commands::{Kind, COMMANDS};

const BUTTONS: [&str; 13] = [
    "v_flightready", "v_toggle_landing_system", "v_atc_request", "v_master_mode_set_scm",
    "v_master_mode_set_nav", "v_toggle_qdrive_engagement", "v_lights", "v_invoke_ping",
    "v_starmap", "mobiglas", "toggle_flashlight", "toggleEquipHelmet", "v_master_mode_cycle",
];

const EMOTES: [&str; 9] = [
    "emote_agree", "emote_bow", "emote_cheer", "emote_clap", "emote_disagree", "emote_laugh", "emote_point", "emote_sit", "emote_whistle",
];

/// Les actions que le faux jeu accepte : celles des boutons et celles de la voix.
pub fn offered() -> Vec<String> {
    let spoken = COMMANDS.iter().flat_map(|c| match c.kind {
        Kind::Act(names) | Kind::Risky(names) => names,
        _ => &[],
    });
    BUTTONS.iter().chain(&EMOTES).chain(spoken).map(|a| a.to_string()).collect()
}

pub struct Sim {
    pub aboard: bool,
    pub health: f32,
    clock: f32,
    ready: bool,
    gear: bool,
    lights: bool,
    nav: bool,
    quantum: bool,
    ends_at_ms: i64,
}

impl Sim {
    pub fn new(now_ms: i64) -> Self {
        Self {
            aboard: true,
            health: 100.0,
            clock: 0.0,
            ready: true,
            gear: false,
            lights: true,
            nav: false,
            quantum: false,
            ends_at_ms: now_ms + 42 * 60_000,
        }
    }

    pub fn step(&mut self, seconds: f32) {
        self.clock += seconds;
    }

    pub fn trigger(&mut self, action: &str) -> TriggerGameActionStatus {
        use TriggerGameActionStatus as S;
        let ship_only = action.starts_with("v_") && action != "v_starmap";
        if ship_only && !self.aboard {
            return S::MapInactive;
        }
        match action {
            "v_flightready" => self.ready = true,
            "v_toggle_landing_system" => self.gear = !self.gear,
            "v_deploy_landing_system" => self.gear = true,
            "v_retract_landing_system" => self.gear = false,
            "v_lights_on" => self.lights = true,
            "v_lights_off" => self.lights = false,
            "v_power_set_on" => self.ready = true,
            "v_power_set_off" => self.ready = false,
            "v_lights" => self.lights = !self.lights,
            "v_master_mode_set_nav" => self.nav = true,
            "v_master_mode_set_scm" => {
                self.nav = false;
                self.quantum = false;
            }
            "v_toggle_qdrive_engagement" if !self.nav => return S::MapInactive,
            "v_toggle_qdrive_engagement" => self.quantum = !self.quantum,
            a if offered().iter().any(|o| o == a) => {}
            _ => return S::UnknownAction,
        }
        S::Ok
    }

    pub fn contract(&self) -> ContractDetails {
        ContractDetails {
            title: "Livraison vers Area18".into(),
            giver_name: "Covalex".into(),
            current_objective: Some(ContractObjective { text: "Livrer 3/5 caisses à Area18".into() }),
            objectives_completed: 2,
            objectives_total: 4,
            ends_at_unix_ms: Some(self.ends_at_ms),
            ..Default::default()
        }
    }

    pub fn frame(&self, now_ms: i64) -> TelemetryStreamResponse {
        let gauge = |current: f32, max: f32| Some(Gauge { current, max });
        let place = |id: &str| LocationName { id: id.into(), display_name: id.into() };
        let wave = (self.clock * 0.25).sin();
        let locomotion = if self.aboard {
            ActorLocomotionState::Seated
        } else {
            ActorLocomotionState::OnFoot
        };
        TelemetryStreamResponse {
            header: Some(FrameHeader { sequence: (self.clock * 20.0) as u64, game_time_unix_ms: now_ms }),
            game: Some(GameFrame { state: GameState::InGame.into(), ..Default::default() }),
            actor: Some(ActorFrame {
                vitals: Some(ActorVitals {
                    health: gauge(self.health, 100.0),
                    oxygen: gauge(if self.aboard { 98.0 } else { 87.0 }, 100.0),
                    hunger: gauge(72.0, 100.0),
                    thirst: gauge(if self.aboard { 64.0 } else { 31.0 }, 100.0),
                    gravity: 1.0,
                    heart_rate: 72.0,
                    body_temperature: gauge(37.0, 45.0),
                    pressure: 1.0,
                    ..Default::default()
                }),
                state: Some(ActorState {
                    locomotion: locomotion.into(),
                    uec_balance: 248_500,
                    operator_mode: self.aboard.then_some(ActorOperatorMode::Combat.into()),
                    location: Some(ActorLocation {
                        hierarchy: if self.aboard {
                            vec![place("Stanton"), place("ArcCorp")]
                        } else {
                            vec![place("Stanton"), place("ArcCorp"), place("Area18")]
                        },
                        jurisdiction: Some(place("UEE")),
                        armistice_zone: !self.aboard,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                environment: Some(ActorEnvironment {
                    external_temperature: 18.0,
                    breathable_atmosphere: true,
                    ..Default::default()
                }),
            }),
            weapons: self.aboard.then(|| WeaponsFrame {
                countermeasures: vec![
                    Countermeasures { r#type: countermeasures::CountermeasureType::Decoy.into(), amount: 48 },
                    Countermeasures { r#type: countermeasures::CountermeasureType::Noise.into(), amount: 6 },
                ],
                settings: Some(WeaponsSettings::default()),
                preset_name: "All Weapons".into(),
                weapons: (0..4)
                    .map(|i| WeaponState {
                        name: if i < 2 { "Canon laser d'essai" } else { "Mitrailleuse d'essai" }.into(),
                        is_powered: true,
                        ready_to_fire: i > 0,
                        contained_in_preset: true,
                    })
                    .collect(),
                ..Default::default()
            }),
            vehicle: self.aboard.then(|| VehicleFrame { state: Some(self.vehicle(wave)) }),
            ..Default::default()
        }
    }

    fn vehicle(&self, wave: f32) -> VehicleState {
        let gear = if self.gear {
            VehicleComponentDeploymentState::Deployed
        } else {
            VehicleComponentDeploymentState::Retracted
        };
        VehicleState {
            name: "Vaisseau d'essai".into(),
            manufacturer: "Roberts Space Industries".into(),
            r#type: VehicleType::Spaceship.into(),
            lights_enabled: self.lights,
            flight: Some(VehicleFlight {
                state: Some(VehicleFlightState { gear: Some(gear.into()), ..Default::default() }),
                instruments: Some(VehicleFlightInstruments {
                    speed: 182.0 + 20.0 * wave,
                    altitude: Some(2_100.0),
                    radar_altitude: 1_800.0 + 60.0 * wave,
                    heading: 42.0 + 8.0 * wave,
                    boost: Some(sc_telemetry_proto::v1::VehicleThrusterBoost { reserves: 0.9, ..Default::default() }),
                    hydrogen_fuel: 0.74,
                    quantum_fuel: Some(0.61),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            annunciators: Some(VehicleAnnunciator::default()),
            power: Some(VehiclePowerState {
                powerplants: self.ready,
                engines: self.ready,
                shield_generators: true,
                weapons: !self.nav,
                coolers: self.ready,
                sensors: self.ready,
                life_support: true,
                ..Default::default()
            }),
            doors: Some(VehicleDoorState {
                open_state: vehicle_door_state::DoorOpenState::Closed.into(),
                lock_state: vehicle_door_state::DoorLockState::Locked.into(),
            }),
            shields: Some(VehicleShields {
                level: 0.8,
                // Une seule attaque au début, pour montrer l'alerte ; ensuite, le bouclier reste au-dessus du seuil.
                faces: vec![0.92, 0.85, 0.88, if self.clock < 25. { 0.5 + 0.3 * wave } else { 0.7 + 0.15 * wave }],
            }),
            health: Some(0.96),
            master_mode: Some(VehicleMasterModeState {
                mode: if self.nav { VehicleMasterMode::Navigation } else { VehicleMasterMode::Scm }.into(),
                spooled: true,
            }),
            quantum_travel: Some(VehicleQuantumTravel {
                state: if self.quantum { QuantumTravelState::Traveling } else { QuantumTravelState::Idle }.into(),
                destination: self.quantum.then(|| LocationName {
                    id: "Area18".into(),
                    display_name: "Area18".into(),
                }),
                eta_seconds: self.quantum.then_some(95.0),
                remaining_distance_m: self.quantum.then_some(18_400_000_000.0),
                ..Default::default()
            }),
            ..Default::default()
        }
    }
}
