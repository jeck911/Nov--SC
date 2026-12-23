//! Ce que le journal technique note du jeu : seulement ce qui change, pas chaque image.

use crate::view::View;

type Facts = Vec<(&'static str, String)>;

#[derive(Default)]
pub struct Trail(Facts);

impl Trail {
    /// Ce qui a changé depuis la dernière fois, en une ligne. « Rien » si tout est pareil.
    pub fn step(&mut self, link: &str, view: &View) -> Option<String> {
        let mut now = facts(link, view);
        // Jeu fermé, la connexion réessaie sans arrêt : un nouvel essai n'est pas un changement.
        if let Some((_, before)) = self.0.first().filter(|(_, before)| link == "connecting" && before == "offline") {
            now[0].1 = before.clone();
        }
        let changed: Vec<String> = now
            .iter()
            .filter(|(name, value)| self.0.iter().find(|(n, _)| n == name).map_or("", |(_, v)| v) != value)
            .map(|(name, value)| format!("{name} : {}", if value.is_empty() { "—" } else { value }))
            .collect();
        self.0 = now;
        (!changed.is_empty()).then(|| changed.join(" · "))
    }
}

fn yes(on: bool) -> String {
    if on { "oui" } else { "non" }.into()
}

fn facts(link: &str, view: &View) -> Facts {
    let mut out: Facts = vec![("connexion", link.into()), ("session", view.session.into()), ("armistice", yes(view.armistice)), ("blessure", view.wound.into())];
    let ship = view.ship.as_ref();
    let mut add = |name, value: Option<String>| out.push((name, value.unwrap_or_default()));
    add("vaisseau", ship.map(|s| s.name.clone()));
    add("aux commandes", ship.map(|_| yes(view.piloting)));
    add("mode de vol", ship.map(|s| s.flight_mode.into()));
    add("mode du siège", ship.map(|s| s.mode.into()));
    add("quantum", ship.map(|s| s.quantum.into()));
    add("en voyage", ship.map(|s| yes(s.traveling)));
    add("posé", ship.map(|s| yes(s.landed)));
    add("moteurs éteints", ship.map(|s| yes(s.engines_off)));
    add("boucliers allumés", ship.map(|s| yes(s.shields_on)));
    add("boucliers coupés par le jeu", ship.map(|s| yes(s.shields_rest)));
    add("armes coupées par le jeu", ship.map(|s| s.weapons_rest.into()));
    add("portes ouvertes", ship.and_then(|s| s.doors_open).map(yes));
    add("systèmes (armes, moteurs, boucliers, refroidissement, radar, air)", ship.and_then(|s| s.systems).map(|all| all.map(|on| if on { '1' } else { '0' }).iter().collect()));
    add("pannes", ship.and_then(|s| s.faults.as_ref()).map(|all| all.iter().map(|f| format!("{}{}", f.name, if f.major { " (grave)" } else { "" })).collect::<Vec<_>>().join(", ")));
    add("aides coupées", ship.map(|s| s.assists_off.join(", ")));
    out
}

/// Les chiffres du moment, écrits à côté d'une alerte ou d'un ordre.
pub fn numbers(view: &View) -> String {
    let pct = |v: Option<f32>| v.map_or("—".into(), |v| format!("{:.0} %", v * 100.));
    match &view.ship {
        Some(s) => format!(
            "coque {}, boucliers {}, hydrogène {}, quantum {}, vitesse {}",
            pct(s.hull),
            s.shields.iter().map(|v| pct(Some(*v))).collect::<Vec<_>>().join("/"),
            pct(s.hydrogen),
            pct(s.quantum_fuel),
            s.speed.map_or("—".into(), |v| format!("{v:.0} m/s")),
        ),
        None => format!("santé {}, oxygène {}, faim {}, soif {}", pct(view.health), pct(view.oxygen), pct(view.hunger), pct(view.thirst)),
    }
}
