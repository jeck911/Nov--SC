//! Transforme une trame officielle en données prêtes à afficher. `None` veut dire « pas de donnée ».

use sc_telemetry_proto::v1::{
    countermeasures::CountermeasureType, vehicle_annunciator::AnnunciatorState, vehicle_door_state::{DoorLockState, DoorOpenState}, ActorOperatorMode, ContractDetails,
    GameState, Gauge, QuantumTravelState, TelemetryStreamResponse, VehicleAnnunciator, VehicleFlightInstruments, VehicleFlightSettings, VehicleMasterMode, WeaponsFrame,
};
use serde::Serialize;

use crate::actions::{self, Button};

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct View {
    /// « menu », « loading » ou « game ».
    pub session: &'static str,
    pub piloting: bool,
    pub place: Option<String>,
    /// Ce qui entoure ce lieu : « ArcCorp, Stanton ».
    pub region: String,
    /// Le système stellaire, puis la loi qui s'applique là où tu es (vide : aucune).
    pub system: Option<String>,
    /// Du système au lieu précis.
    pub path: Vec<String>,
    pub law: crate::trade::Law,
    pub jurisdiction: Option<String>,
    pub armistice: bool,
    pub crime_stat: u32,
    pub balance: Option<i64>,
    pub health: Option<f32>,
    /// Couleur du personnage : « », « light », « hurt » ou « critical ».
    pub wound: &'static str,
    pub oxygen: Option<f32>,
    pub hunger: Option<f32>,
    pub thirst: Option<f32>,
    /// Battements par minute.
    pub heart: Option<f32>,
    /// Température du corps, en degrés.
    pub body_temp: Option<f32>,
    /// 0 sobre, 1 légèrement drogué, 2 drogué, 3 overdose.
    pub drugs: i32,
    pub outside_temp: Option<f32>,
    pub breathable: Option<bool>,
    pub pressure: Option<f32>,
    pub radiation: Option<f32>,
    pub ship: Option<Ship>,
    pub contract: Option<Contract>,
    /// De la plus grave à la moins grave.
    pub alerts: Vec<Alert>,
    /// Une information normale, comme les boucliers qui se rechargent.
    pub note: Option<String>,
    pub ship_buttons: Vec<Button>,
    pub foot_buttons: Vec<Button>,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Ship {
    pub name: String,
    pub maker: String,
    pub hull: Option<f32>,
    /// Faux quand les générateurs sont coupés : le jeu garde alors le dernier niveau des faces.
    pub shields_on: bool,
    /// Une (bulle), deux (avant, arrière) ou quatre faces (avant, arrière, gauche, droite).
    pub shields: Vec<f32>,
    /// En navigation et en voyage quantum, le jeu coupe les boucliers : c'est normal.
    pub shields_rest: bool,
    /// Pourquoi le jeu coupe les armes : « armistice », « nav », ou vide. C'est normal, pas une panne.
    pub weapons_rest: &'static str,
    /// Ils remontent : ce n'est pas un problème.
    pub shields_charging: bool,
    /// Moteurs éteints, le jeu envoie un réservoir d'hydrogène à zéro.
    pub engines_off: bool,
    /// « NAV », « SCM », « Furtif », ou vide si le jeu ne le dit pas.
    pub flight_mode: &'static str,
    pub hydrogen: Option<f32>,
    pub quantum_fuel: Option<f32>,
    /// Réserve de boost, de 0 à 1.
    pub boost: Option<f32>,
    pub speed: Option<f32>,
    /// Hauteur au-dessus du sol si le jeu la donne, sinon l'altitude, en mètres.
    pub altitude: Option<f32>,
    /// Azimut du nez du vaisseau, en degrés entiers de 0 à 359.
    pub heading: Option<u16>,
    pub decoys: Option<u32>,
    pub noise: Option<u32>,
    /// Les armes du groupe actif. Le jeu dit seulement si chacune est prête : il ne donne ni les munitions ni les missiles restants.
    pub weapons: Vec<Arm>,
    pub group: String,
    /// Tir alterné : les armes tirent l'une après l'autre.
    pub staggered: Option<bool>,
    /// Mode du siège : « Vol », « Combat », « Missiles »… Vide si le jeu ne le dit pas.
    pub mode: &'static str,
    /// Systèmes abîmés. « None » quand le vaisseau est éteint ou sans panneau d'alarmes.
    pub faults: Option<Vec<Fault>>,
    /// Aides au pilotage que ce vaisseau possède et qui sont coupées.
    pub assists_off: Vec<&'static str>,
    pub landed: bool,
    /// « None » quand le vaisseau n'a pas de porte ou que le jeu ne le dit pas.
    pub doors_open: Option<bool>,
    pub doors_locked: Option<bool>,
    /// Allumé ou éteint : armes, moteurs, boucliers, refroidissement, capteurs, survie.
    pub systems: Option<[bool; 6]>,
    /// Le courant général.
    pub powered: Option<bool>,
    pub quantum: &'static str,
    pub destination: Option<String>,
    pub eta: Option<f32>,
    /// Charge du moteur quantum et calibration vers la cible, de 0 à 1.
    pub spool: Option<f32>,
    pub calibration: Option<f32>,
    /// Mètres restants, seulement pendant le voyage.
    pub distance: Option<f64>,
    pub traveling: bool,
}

/// Des armes identiques, regroupées.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Arm {
    pub name: String,
    pub count: usize,
    pub ready: usize,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Fault {
    pub name: &'static str,
    pub major: bool,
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
    /// « rouge », « orange » ou « jaune ».
    pub level: &'static str,
    /// À lire à voix haute.
    pub urgent: bool,
    pub key: &'static str,
    pub text: String,
    /// Millisecondes à attendre avant de l'annoncer (voir `watch.rs`).
    #[serde(skip)]
    pub wait: u64,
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
        view.wound = wound(view.health);
        view.oxygen = ratio(v.oxygen.as_ref());
        view.hunger = ratio(v.hunger.as_ref());
        view.thirst = ratio(v.thirst.as_ref());
        view.pressure = Some(v.pressure);
        view.heart = Some(v.heart_rate).filter(|h| *h > 0.);
        view.body_temp = v.body_temperature.as_ref().map(|g| g.current).filter(|t| *t > 0.);
        view.drugs = v.intoxication_level;
    }
    if let Some(e) = actor.and_then(|a| a.environment.as_ref()) {
        view.outside_temp = Some(e.external_temperature);
        view.breathable = Some(e.breathable_atmosphere);
        view.radiation = Some(e.ambient_radiation_rate);
    }
    if let Some(s) = actor.and_then(|a| a.state.as_ref()) {
        view.balance = Some(s.uec_balance);
        view.crime_stat = s.crime_stat;
        if let Some(l) = &s.location {
            view.armistice = l.armistice_zone;
            view.place = l.hierarchy.last().map(|n| n.display_name.clone());
            view.system = l.hierarchy.first().map(|n| n.display_name.clone());
            view.path = l.hierarchy.iter().map(|n| n.display_name.clone()).collect();
            // « Ungoverned » est un nom de juridiction pour dire qu'il n'y en a pas.
            view.jurisdiction = l.jurisdiction.as_ref().filter(|n| !format!("{} {}", n.id, n.display_name).to_lowercase().contains("ungovern")).map(|n| n.display_name.clone()).filter(|n| !n.is_empty());
            view.law = crate::trade::law_here(view.system.as_deref(), view.jurisdiction.as_deref());
            view.region = l.hierarchy.iter().rev().skip(1).take(2).map(|n| n.display_name.as_str()).collect::<Vec<_>>().join(", ");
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
        let armistice = view.armistice;
        let flight = s.flight.as_ref();
        let dials = flight.and_then(|f| f.instruments.as_ref());
        let quantum = s.quantum_travel.as_ref();
        let powered = s.power.as_ref().is_none_or(|p| p.powerplants);
        let engines = s.power.as_ref().is_none_or(|p| p.powerplants && p.engines);
        let traveling = quantum.is_some_and(|q| q.state() == QuantumTravelState::Traveling);
        let flight_mode = s.master_mode.as_ref().map_or("", |m| match m.mode() {
            VehicleMasterMode::Navigation => "NAV",
            VehicleMasterMode::Scm => "SCM",
            VehicleMasterMode::Stealth => "Furtif",
            VehicleMasterMode::Unspecified => "",
        });
        view.ship = Some(Ship {
            name: s.name.clone(),
            maker: s.manufacturer.clone(),
            hull: s.health,
            shields_on: s.power.as_ref().is_none_or(|p| p.shield_generators),
            shields: s.shields.as_ref().map(|x| x.faces.clone()).unwrap_or_default(),
            shields_rest: flight_mode == "NAV" || traveling,
            weapons_rest: if armistice { "armistice" } else if flight_mode == "NAV" || traveling { "nav" } else { "" },
            shields_charging: false,
            engines_off: !engines,
            flight_mode,
            // Moteurs éteints, les cadrans tombent à zéro : ce n'est pas un réservoir vide.
            hydrogen: dials.map(|d| d.hydrogen_fuel).filter(|f| *f > 0. || engines),
            quantum_fuel: dials.and_then(|d| d.quantum_fuel).filter(|f| *f > 0. || engines),
            boost: dials.and_then(|d| d.boost.as_ref()).map(|b| b.reserves).filter(|f| *f > 0. || engines),
            speed: dials.map(|d| d.speed),
            altitude: dials.and_then(altitude),
            heading: dials.map(|d| d.heading).filter(|h| h.is_finite()).map(|h| h.round().rem_euclid(360.) as u16),
            decoys: frame.weapons.as_ref().and_then(|w| charges(w, CountermeasureType::Decoy)),
            noise: frame.weapons.as_ref().and_then(|w| charges(w, CountermeasureType::Noise)),
            weapons: frame.weapons.as_ref().map(arms).unwrap_or_default(),
            group: frame.weapons.as_ref().map(|w| w.preset_name.clone()).unwrap_or_default(),
            staggered: frame.weapons.as_ref().and_then(|w| w.settings.as_ref()).map(|x| x.staggered_fire),
            mode: actor.and_then(|a| a.state.as_ref()).filter(|x| x.operator_mode.is_some()).map_or("", |x| mode(x.operator_mode())),
            faults: s.annunciators.as_ref().filter(|_| s.power.as_ref().is_some_and(|p| p.powerplants)).map(|a| {
                let nav = flight_mode == "NAV" || traveling;
                let mut list = faults(a);
                // Coupés par le jeu : ce ne sont pas des pannes. La coque, la chauffe et les missiles restent surveillés.
                list.retain(|f| match f.name {
                    "Armes" => !armistice && !nav,
                    "Boucliers" => !nav,
                    "Propulseurs" => !traveling,
                    _ => true,
                });
                list
            }),
            assists_off: flight.and_then(|f| f.settings.as_ref()).filter(|_| powered).map(assists_off).unwrap_or_default(),
            doors_open: s.doors.as_ref().and_then(|d| match d.open_state() {
                DoorOpenState::Opened => Some(true),
                DoorOpenState::Closed => Some(false),
                DoorOpenState::Unspecified => None,
            }),
            doors_locked: s.doors.as_ref().and_then(|d| match d.lock_state() {
                DoorLockState::Locked => Some(true),
                DoorLockState::Unlocked => Some(false),
                DoorLockState::Unspecified => None,
            }),
            powered: s.power.as_ref().map(|p| p.powerplants),
            systems: s.power.as_ref().map(|p| [p.weapons, p.engines, p.shield_generators, p.coolers, p.sensors, p.life_support]),
            landed: flight.and_then(|f| f.state.as_ref()).is_some_and(|x| x.is_landed),
            quantum: quantum.map_or("Aucun", |q| actions::quantum_label(q.state())),
            destination: quantum
                .and_then(|q| q.destination.as_ref())
                .map(|d| d.display_name.clone()),
            eta: quantum.and_then(|q| q.eta_seconds),
            spool: quantum.map(|q| q.spool_ratio.clamp(0., 1.)),
            calibration: quantum.map(|q| q.calibration_ratio.clamp(0., 1.)),
            distance: quantum.and_then(|q| q.remaining_distance_m),
            traveling,
        });
    }
    view.alerts = alerts(frame, &view);
    view
}

/// Près d'une planète seulement : ailleurs, le jeu ne donne pas de hauteur utile.
fn altitude(dials: &VehicleFlightInstruments) -> Option<f32> {
    dials.altitude.map(|_| dials.radar_altitude)
}

fn charges(weapons: &WeaponsFrame, kind: CountermeasureType) -> Option<u32> {
    let mut pods = weapons.countermeasures.iter().filter(|c| c.r#type() == kind).peekable();
    pods.peek()?;
    Some(pods.map(|c| c.amount).sum())
}

fn arms(weapons: &WeaponsFrame) -> Vec<Arm> {
    let grouped = weapons.weapons.iter().any(|w| w.contained_in_preset);
    let mut out: Vec<Arm> = Vec::new();
    for w in weapons.weapons.iter().filter(|w| w.contained_in_preset || !grouped) {
        let (name, ready) = (arm_name(&w.name), usize::from(w.ready_to_fire));
        match out.iter_mut().find(|a| a.name == name) {
            Some(arm) => (arm.count, arm.ready) = (arm.count + 1, arm.ready + ready),
            None => out.push(Arm { name, count: 1, ready }),
        }
    }
    out
}

/// Le jeu envoie parfois un nom interne, comme « KRON_LaserCannon_S3_1014585 » : on le rend lisible.
pub fn arm_name(raw: &str) -> String {
    if !raw.contains('_') {
        return raw.to_owned();
    }
    let parts: Vec<&str> = raw.split('_').filter(|p| !p.is_empty()).collect();
    let size = parts.iter().find_map(|p| p.strip_prefix('S').filter(|n| !n.is_empty() && n.len() < 3 && n.bytes().all(|b| b.is_ascii_digit())));
    const FAMILIES: [(&str, &str); 7] = [
        ("Laser", "laser"), ("Ballistic", "balistique"), ("Distortion", "à distorsion"), ("Neutron", "à neutrons"),
        ("Plasma", "à plasma"), ("Tachyon", "à tachyons"), ("Electron", "à électrons"),
    ];
    const SHAPES: [(&str, &str); 7] = [
        ("Cannon", "Canon"), ("Repeater", "Répéteur"), ("Gatling", "Gatling"), ("Scatter", "Canon à dispersion"), ("MassDriver", "Canon électromagnétique"),
        ("Rocket", "Lance-roquettes"), ("Missile", "Lance-missiles"),
    ];
    let known = parts.iter().find_map(|p| {
        let shape = SHAPES.iter().find(|(s, _)| p.contains(s))?.1;
        let family = FAMILIES.iter().find(|(f, _)| p.contains(f)).map_or(String::new(), |(_, name)| format!(" {name}"));
        Some(format!("{shape}{family}"))
    });
    // Type inconnu : les mots du jeu, sans la marque, la taille ni le numéro.
    let name = known.unwrap_or_else(|| {
        let mut words = String::new();
        for part in parts.iter().skip(1).filter(|p| !p.bytes().any(|b| b.is_ascii_digit())) {
            for c in part.chars() {
                if c.is_uppercase() && words.ends_with(|b: char| b.is_lowercase()) {
                    words.push(' ');
                }
                words.push(c);
            }
            words.push(' ');
        }
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        if words.is_empty() { "Arme".into() } else { words }
    });
    size.map_or(name.clone(), |n| format!("{name}, taille {n}"))
}

fn mode(mode: ActorOperatorMode) -> &'static str {
    use ActorOperatorMode as M;
    match mode {
        M::Inactive => "Aucun",
        M::Flight => "Vol",
        M::Combat => "Combat",
        M::Turret => "Tourelle",
        M::Missile => "Missiles",
        M::Scanning => "Scan",
        M::Mining => "Minage",
        M::QuantumNavigation => "Quantum",
        M::Refuel => "Ravitaillement",
        M::Salvage => "Récupération",
        _ => "",
    }
}

fn faults(a: &VehicleAnnunciator) -> Vec<Fault> {
    use AnnunciatorState as A;
    [(a.pwr(), "Alimentation"), (a.wpn(), "Armes"), (a.thr(), "Propulseurs"), (a.shld(), "Boucliers"), (a.cool(), "Refroidissement"), (a.qdrv(), "Quantum"), (a.radr(), "Radar")]
        .into_iter()
        .filter_map(|(light, name)| match light {
            A::MajorFlashing | A::MajorOn => Some(Fault { name, major: true }),
            A::MinorFlashing | A::MinorOn => Some(Fault { name, major: false }),
            _ => None,
        })
        .collect()
}

fn assists_off(s: &VehicleFlightSettings) -> Vec<&'static str> {
    [(&s.ifcs_coupled, "Vol couplé"), (&s.ifcs_g_safe, "Protection G"), (&s.ifcs_proximity_assist, "Anticollision"), (&s.ifcs_stability, "Stabilité"),
        (&s.ifcs_gravity_compensation, "Gravité"), (&s.ifcs_wind_compensation, "Vent")]
        .into_iter()
        .filter(|(assist, _)| assist.as_ref().is_some_and(|a| a.enabled && !a.active))
        .map(|(_, name)| name)
        .collect()
}

fn wound(health: Option<f32>) -> &'static str {
    match health {
        Some(h) if h < 0.25 => "critical",
        Some(h) if h < 0.5 => "hurt",
        Some(h) if h < 0.8 => "light",
        _ => "",
    }
}

/// Suit « à terre ». Le jeu l'annonce une seule fois et n'annonce pas qu'on est relevé :
/// on retient la santé la plus basse, et c'est fini dès qu'elle remonte ou que le joueur réapparaît.
pub fn down(was: Option<f32>, frame: &TelemetryStreamResponse) -> Option<f32> {
    use sc_telemetry_proto::v1::game_event::GameEventType as E;
    let health = frame.actor.as_ref().and_then(|a| a.vitals.as_ref()).and_then(|v| ratio(v.health.as_ref()));
    let mut low = match (was, health) {
        (Some(low), Some(h)) if h > low + 0.02 => None,
        (Some(low), Some(h)) => Some(low.min(h)),
        _ => was,
    };
    for event in frame.events.iter().flat_map(|e| &e.events) {
        match event.r#type() {
            E::ActorDowned | E::ActorDead => low = Some(health.unwrap_or(0.0)),
            E::ActorSpawn | E::ActorRespawn => low = None,
            _ => {}
        }
    }
    low
}

const RED: &str = "rouge";
const ORANGE: &str = "orange";
const YELLOW: &str = "jaune";
const SHIELDS: [&str; 4] = ["bouclier-0", "bouclier-1", "bouclier-2", "bouclier-3"];

/// Au démarrage, les voyants s'allument un instant : on attend qu'une panne dure.
pub fn fault_alerts(faults: &[Fault]) -> Vec<Alert> {
    [(true, RED, "panne", "En panne"), (false, YELLOW, "panne-legere", "Panne légère")]
        .into_iter()
        .filter_map(|(major, level, key, title)| {
            let names: Vec<_> = faults.iter().filter(|f| f.major == major).map(|f| f.name.to_lowercase()).collect();
            (!names.is_empty()).then(|| Alert { level, urgent: level != YELLOW, key, wait: 4000, text: format!("{title} : {}.", names.join(", ")) })
        })
        .collect()
}

/// Tout ce qui sort de l'ordinaire à cet instant. `Watch` décide ensuite de ce qui mérite d'être annoncé.
fn alerts(frame: &TelemetryStreamResponse, view: &View) -> Vec<Alert> {
    let mut out = Vec::new();
    // Rouge et orange se lisent à voix haute, sauf mention contraire.
    let mut add = |level: &'static str, key, wait, text: String| out.push(Alert { level, urgent: level != YELLOW, key, text, wait });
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
        add(RED, "missile", 0, "Attention, un missile arrive !".into());
    }
    if let Some(o) = view.oxygen.filter(|o| *o < 0.3) {
        add(if o < 0.15 { RED } else { ORANGE }, "oxygene", if o < 0.15 { 0 } else { 2000 }, format!("Oxygène à {}.", pct(o)));
    }
    if let Some(h) = view.health.filter(|h| *h < 0.5) {
        add(if h < 0.25 { RED } else { ORANGE }, "sante", if h < 0.25 { 0 } else { 1000 }, format!("Santé à {}. Soigne-toi.", pct(h)));
    }
    match view.drugs {
        d if d >= 3 => add(RED, "drogue", 0, "Attention, tu fais une overdose !".into()),
        2 => add(ORANGE, "drogue", 3000, "Tu es drogué.".into()),
        1 => add(YELLOW, "drogue", 3000, "Tu es légèrement drogué.".into()),
        _ => {}
    }
    if let Some(ship) = &view.ship {
        if let Some(h) = ship.hull.filter(|h| *h < 0.5) {
            add(if h < 0.25 { RED } else { ORANGE }, "coque", if h < 0.25 { 0 } else { 1000 }, format!("La coque est à {}.", pct(h)));
        }
        for alert in fault_alerts(ship.faults.as_deref().unwrap_or_default()) {
            add(alert.level, alert.key, alert.wait, alert.text);
        }
        if ship.shields_rest || ship.shields.is_empty() {
            // Coupés par le jeu, ou vaisseau sans bouclier.
        } else if !ship.shields_on {
            if !ship.landed {
                add(ORANGE, "bouclier-eteint", 4000, "Attention, ton bouclier est éteint.".into());
            }
        } else {
            let names: &[&str] = match ship.shields.len() {
                1 => &["Le bouclier"],
                2 => &["Le bouclier avant", "Le bouclier arrière"],
                _ => &["Le bouclier avant", "Le bouclier arrière", "Le bouclier gauche", "Le bouclier droit"],
            };
            for ((name, level), key) in names.iter().zip(&ship.shields).zip(SHIELDS) {
                if *level < 0.5 {
                    add(if *level < 0.25 { RED } else { ORANGE }, key, 0, format!("{name} est à {}.", pct(*level)));
                }
            }
        }
        if let Some(f) = ship.hydrogen.filter(|f| *f < 0.2) {
            add(if f < 0.1 { ORANGE } else { YELLOW }, "hydrogene", 5000, format!("Hydrogène à {}. Pense à ravitailler.", pct(f)));
        }
        if let Some(f) = ship.quantum_fuel.filter(|f| *f < 0.2) {
            add(YELLOW, "quantum", 5000, format!("Il reste {} de carburant quantum.", pct(f)));
        }
    }
    if let Some(t) = view.thirst.filter(|t| *t < 0.35) {
        add(YELLOW, "soif", 3000, format!("Hydratation à {}. Pense à boire.", pct(t)));
    }
    if let Some(h) = view.hunger.filter(|h| *h < 0.35) {
        add(YELLOW, "faim", 3000, format!("Ta nutrition est à {}. Pense à manger.", pct(h)));
    }
    if let Some(s) = view.contract.as_ref().and_then(|c| c.seconds_left).filter(|s| *s < 600) {
        add(YELLOW, "contrat", 3000, format!("Le contrat se termine dans {} minutes.", s / 60));
    }
    out.sort_by_key(|a| [RED, ORANGE, YELLOW].iter().position(|l| *l == a.level));
    out
}
