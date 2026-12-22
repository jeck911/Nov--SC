//! La discussion libre : Whisper écrit ce que tu dis, puis une IA locale répond.
//! Les deux sont fournis avec Nova (voir motors.rs). Tout reste sur ce PC. L'IA ne fait que parler : elle ne peut lancer aucune action.

use std::{collections::VecDeque, time::Duration};

use copilot_core::{
    commands::{self, Info},
    view::View,
};
use serde_json::{json, Value};

use crate::motors;

/// Questions et réponses gardées en mémoire, le temps de la session.
const MEMORY: usize = 12;

pub const ASLEEP: &str = "Mon IA locale ne répond pas. Vérifie le dossier « moteurs », puis relance-moi.";

const CHARACTER: &str = "Tu es Nova, un petit robot copilote dans Star Citizen. Tu parles avec le joueur, à voix haute, en français, et tu le tutoies. \
Tu es chaleureuse, vive, avec un peu d'humour, comme une vraie coéquipière. \
Réponds en une ou deux phrases courtes et naturelles, sans liste, sans titre, sans emoji. \
Réponds directement à ce qui est dit, et varie tes tournures. \
Tu peux parler de tout, pas seulement du jeu. \
Pour l'état du joueur, utilise uniquement les données du moment, sans les réciter si on ne te les demande pas. \
Si une donnée manque, dis que tu ne l'as pas. Tu ne connais aucun prix, aucune boutique et aucune nouveauté du jeu : à ces questions, réponds simplement que tu ne sais pas. N'invente jamais un lieu, un contrat ou un chiffre. \
Tu ne peux lancer aucune action dans cette réponse et tu ne dis jamais que tu viens d'en faire une. \
Tu ne sais que parler : ne propose jamais d'envoyer un message, d'appeler quelqu'un, de chercher ou de vérifier quelque chose. Il n'y a pas de commandant ni d'équipage, seulement le joueur et toi. \
Ne termine pas chaque réponse par une question, et ne parle du contrat ou du carburant que si le joueur en parle. \
Si le joueur demande une action, dis-lui de la demander simplement, par exemple « sors le train », « allume les feux » ou « mode navigation ».";

fn agent(seconds: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(3)))
        .timeout_global(Some(Duration::from_secs(seconds)))
        .build()
        .into()
}

/// Charge l'IA et Whisper à l'avance, pour répondre plus vite.
pub fn warm_up() {
    // Lire le caractère de Nova d'avance rend la première réponse aussi rapide que les autres.
    let _ = think(json!({ "messages": [{ "role": "system", "content": CHARACTER }, { "role": "user", "content": "Salut" }], "max_tokens": 1 }));
}

pub fn warm_up_ears() {
    let _ = transcribe(&crate::listen::wav(&[0; 16_000]));
}

/// Ce qui a été dit, ou rien si l'on n'entend pas de vraie phrase.
pub fn transcribe(wav: &[u8]) -> Result<Option<String>, String> {
    const EDGE: &str = "----copilot-nova-7d1f";
    let mut body = Vec::with_capacity(wav.len() + 600);
    for (name, value) in [("language", "fr"), ("response_format", "json")] {
        body.extend(format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").bytes());
    }
    body.extend(
        format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"voix.wav\"\r\nContent-Type: audio/wav\r\n\r\n").bytes(),
    );
    body.extend(wav);
    body.extend(format!("\r\n--{EDGE}--\r\n").bytes());
    let ears = motors::EARS.address().map_err(|e| format!("Je n'entends pas : {e}"))?;
    let answer: Value = agent(60)
        .post(format!("{ears}/inference"))
        .header("content-type", format!("multipart/form-data; boundary={EDGE}"))
        .send(&body[..])
        .and_then(|mut r| r.body_mut().read_json())
        .map_err(|_| "Je n'ai pas pu écrire ta phrase. Redis-la ?")?;
    Ok(answer["text"].as_str().and_then(real_speech))
}

/// Whisper invente parfois un générique de sous-titres quand il n'y a que du bruit.
fn real_speech(text: &str) -> Option<String> {
    let text = text.trim();
    let low = text.to_lowercase();
    let invented = ["amara.org", "sous-titr", "merci d'avoir regardé"].iter().any(|s| low.contains(s));
    (!invented && text.chars().filter(|c| c.is_alphabetic()).count() >= 2).then(|| text.to_owned())
}

#[derive(Default)]
pub struct Chat(VecDeque<(String, String)>);

impl Chat {
    pub fn remember(&mut self, said: &str, reply: &str) {
        self.0.push_back((said.to_owned(), reply.to_owned()));
        while self.0.len() > MEMORY {
            self.0.pop_front();
        }
    }

    /// La demande à envoyer. `fact` est la réponse exacte à une question reconnue.
    pub fn request(&self, view: &View, simulated: bool, said: &str, fact: Option<&str>) -> Value {
        let mut data = facts(view, simulated);
        if let Some(fact) = fact {
            data += &format!("\nRéponse exacte à la question du joueur, à redire avec tes mots sans changer les chiffres : {fact}");
        }
        let mut messages = vec![json!({ "role": "system", "content": CHARACTER })];
        for (said, reply) in &self.0 {
            messages.push(json!({ "role": "user", "content": said }));
            messages.push(json!({ "role": "assistant", "content": reply }));
        }
        // Les données juste avant la question : c'est là qu'une petite IA les utilise le mieux.
        messages.push(json!({ "role": "user", "content": format!("[Données du moment, visibles par toi seule]\n{data}\n\n[Le joueur te dit]\n{said}") }));
        json!({
            "messages": messages, "stream": false, "max_tokens": 120, "temperature": 0.5, "top_k": 20, "top_p": 0.8,
        })
    }
}

/// Bloquant : à appeler hors du runtime asynchrone.
pub fn think(request: Value) -> Result<String, String> {
    let mind = motors::MIND.address().map_err(|_| ASLEEP)?;
    let answer: Value = agent(60)
        .post(format!("{mind}/v1/chat/completions"))
        .header("authorization", format!("Bearer {}", motors::secret()))
        .send_json(request)
        .and_then(|mut r| r.body_mut().read_json())
        .map_err(|_| ASLEEP)?;
    let text = clean(answer["choices"][0]["message"]["content"].as_str().unwrap_or_default());
    if text.is_empty() { Err("Je n'ai pas trouvé quoi répondre. Redis-le autrement ?".into()) } else { Ok(text) }
}

/// Garde un texte agréable à lire à voix haute.
fn clean(text: &str) -> String {
    let text = text.rsplit("</think>").next().unwrap_or_default();
    let plain: String = text
        .chars()
        .filter(|&c| !matches!(c, '*' | '#' | '`' | '_') && !matches!(c as u32, 0x2600..=0x27BF | 0xFE0F | 0x1F000..=0x1FAFF))
        .collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn facts(view: &View, simulated: bool) -> String {
    let mut lines = Vec::new();
    if simulated {
        lines.push("Simulation : ces données sont inventées pour essayer l'application.".to_owned());
    }
    if view.session != "game" {
        lines.push("Le joueur n'est pas en partie, ou Nova n'est pas connectée au jeu : aucune donnée.".into());
        return lines.join("\n");
    }
    // Une petite IA juge mal les chiffres seuls : on lui dit ce qu'ils valent.
    let mut level = |name: &str, value: Option<f32>| {
        if let Some(v) = value {
            let worth = match v {
                v if v >= 0.7 => "bon niveau",
                v if v >= 0.4 => "correct, à surveiller",
                v if v >= 0.2 => "bas",
                _ => "critique",
            };
            lines.push(format!("{name} : {} % ({worth})", (v * 100.).round()));
        }
    };
    if let Some(ship) = &view.ship {
        level("Coque du vaisseau", ship.hull);
        level("Carburant hydrogène, pour voler", ship.hydrogen);
        level("Carburant quantum, pour les longs voyages", ship.quantum_fuel);
        let faces: &[&str] = match ship.shields.len() {
            1 => &["Bouclier"],
            2 => &["Bouclier avant", "Bouclier arrière"],
            _ => &["Bouclier avant", "Bouclier arrière", "Bouclier gauche", "Bouclier droit"],
        };
        for (face, value) in faces.iter().zip(&ship.shields) {
            level(face, Some(*value));
        }
    }
    level("Santé du joueur", view.health);
    level("Oxygène", view.oxygen);
    level("Faim, 100 % veut dire rassasié", view.hunger);
    level("Hydratation, 100 % veut dire bien hydraté", view.thirst);
    match &view.ship {
        Some(ship) => {
            lines.push(format!("Le joueur est à bord de : {}", ship.name));
            lines.push(format!("Vaisseau posé : {}", if ship.landed { "oui" } else { "non" }));
            lines.push(format!("Vitesse : {}", commands::answer(Info::Speed, view)));
            lines.push(format!("Voyage quantum : {}", commands::answer(Info::Quantum, view)));
        }
        None => lines.push("Le joueur est à pied.".into()),
    }
    if let Some(place) = &view.place {
        lines.push(format!("Lieu : {place}"));
    }
    lines.push(match &view.contract {
        Some(c) => format!("Contrat suivi : « {} » pour {}. {}", c.title, c.giver, commands::answer(Info::Contract, view)),
        None => "Contrat suivi : aucun".into(),
    });
    lines.push(commands::answer(Info::Balance, view));
    lines.push(commands::answer(Info::Crime, view));
    lines.extend(view.alerts.iter().map(|a| format!("Alerte : {}", a.text)));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_inventions_de_whisper_sont_ignorees() {
        assert_eq!(real_speech(" Sous-titres réalisés par la communauté d'Amara.org"), None);
        assert_eq!(real_speech(" ... "), None);
        assert_eq!(real_speech(" Salut Nova. ").as_deref(), Some("Salut Nova."));
    }

    #[test]
    fn la_reponse_se_lit_a_voix_haute() {
        assert_eq!(clean("<think>hum</think>\n**Salut** 🚀 toi !"), "Salut toi !");
    }

    #[test]
    fn la_memoire_reste_courte() {
        let mut chat = Chat::default();
        for i in 0..40 {
            chat.remember(&i.to_string(), "ok");
        }
        let request = chat.request(&View::default(), true, "et toi ?", None);
        assert_eq!(request["messages"].as_array().unwrap().len(), 2 + MEMORY * 2);
    }
}
