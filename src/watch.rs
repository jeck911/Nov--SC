//! Avant d'annoncer un problème, Nova attend qu'il dure et regarde s'il s'explique.
//! Des boucliers qui remontent après un changement de mode, par exemple, sont normaux.

use std::collections::{HashMap, HashSet};

use crate::view::{Alert, View};

/// Un bouclier qui n'a pas remonté depuis ce temps est bloqué.
const STUCK: u64 = 6000;
/// Après un coup, il faut ce calme pour croire à la recharge.
const CALM: u64 = 2000;
/// Juste après l'allumage, le niveau affiché peut être l'ancien.
const SETTLE: u64 = 3000;
/// Au retour en combat ou à la sortie d'une zone d'armistice, les armes et les boucliers mettent un moment à revenir.
const WAKE: u64 = 8000;

struct Face {
    level: f32,
    rose: u64,
    fell: Option<u64>,
}

#[derive(Default)]
pub struct Watch {
    seen: HashMap<&'static str, u64>,
    shown: HashSet<&'static str>,
    faces: Vec<Face>,
    since: u64,
    /// Dernier instant où le jeu coupait les armes, les boucliers ou les propulseurs.
    rested: [Option<u64>; 3],
    /// Les alertes qui viennent d'apparaître, avec leur raison, pour le journal.
    pub fresh: Vec<(Alert, &'static str)>,
}

impl Watch {
    /// Retire de `view` les alertes trop récentes ou normales. `now` est en millisecondes.
    pub fn settle(&mut self, view: &mut View, now: u64) {
        self.waking(view, now);
        let rising = self.shields(view, now);
        view.alerts.retain(|a| !a.key.strip_prefix("bouclier-").and_then(|n| n.parse::<usize>().ok()).is_some_and(|i| rising.get(i) == Some(&true)));

        self.seen.retain(|key, _| view.alerts.iter().any(|a| a.key == *key));
        for a in &view.alerts {
            self.seen.entry(a.key).or_insert(now);
        }
        let seen = &self.seen;
        view.alerts.retain(|a| now.saturating_sub(seen[a.key]) >= a.wait);

        self.shown.retain(|key| view.alerts.iter().any(|a| a.key == *key));
        for a in &view.alerts {
            if self.shown.insert(a.key) {
                let why = match a.key.strip_prefix("bouclier-").and_then(|n| n.parse::<usize>().ok()).and_then(|i| self.faces.get(i)) {
                    Some(f) if f.fell.is_some_and(|t| now.saturating_sub(t) < STUCK) => "il baisse",
                    Some(_) => "il ne remonte pas",
                    None if a.wait == 0 => "urgent, annoncé tout de suite",
                    None => "le problème dure",
                };
                self.fresh.push((a.clone(), why));
            }
        }
    }

    /// Juste après une coupure normale, une panne de ces systèmes n'en est pas encore une.
    fn waking(&mut self, view: &mut View, now: u64) {
        let Some(ship) = view.ship.as_mut() else {
            self.rested = [None; 3];
            return;
        };
        let resting = [!ship.weapons_rest.is_empty(), ship.shields_rest, ship.traveling];
        for (last, rest) in self.rested.iter_mut().zip(resting) {
            if rest {
                *last = Some(now);
            }
        }
        let waking = |i: usize| self.rested[i].is_some_and(|t| now.saturating_sub(t) < WAKE);
        let normal = |name: &str| match name {
            "Armes" => waking(0),
            "Boucliers" => waking(1),
            "Propulseurs" => waking(2),
            _ => false,
        };
        let Some(faults) = ship.faults.as_mut().filter(|f| f.iter().any(|f| normal(f.name))) else { return };
        faults.retain(|f| !normal(f.name));
        let left = crate::view::fault_alerts(faults);
        view.alerts.retain_mut(|a| match left.iter().find(|x| x.key == a.key) {
            Some(new) => {
                a.text = new.text.clone();
                true
            }
            None => !a.key.starts_with("panne"),
        });
    }

    /// Pour chaque face, vrai si elle se recharge.
    fn shields(&mut self, view: &mut View, now: u64) -> Vec<bool> {
        let Some(ship) = view.ship.as_mut().filter(|s| s.shields_on && !s.shields_rest && !s.shields.is_empty()) else {
            self.faces.clear();
            return Vec::new();
        };
        if self.faces.len() != ship.shields.len() {
            self.faces = ship.shields.iter().map(|&level| Face { level, rose: now, fell: None }).collect();
            self.since = now;
        }
        let young = now.saturating_sub(self.since) < SETTLE;
        let mut climbing = false;
        let rising: Vec<bool> = self
            .faces
            .iter_mut()
            .zip(&ship.shields)
            .map(|(face, &level)| {
                if level > face.level + 0.001 {
                    (face.level, face.rose) = (level, now);
                } else if level < face.level - 0.002 {
                    face.level = level;
                    if young { face.rose = now } else { face.fell = Some(now) }
                }
                let up = now.saturating_sub(face.rose) < STUCK && face.fell.is_none_or(|t| now.saturating_sub(t) > CALM);
                climbing |= up && face.rose > self.since && level < 0.95;
                up
            })
            .collect();
        ship.shields_charging = climbing;
        if climbing {
            let low = ship.shields.iter().copied().fold(1f32, f32::min);
            view.note = Some(format!("Boucliers en charge : {} %", (low * 100.).round()));
        }
        rising
    }
}
