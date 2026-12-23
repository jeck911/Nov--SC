//! La discussion libre : Whisper écrit ce que tu dis, puis une IA locale répond.
//! Les deux sont fournis avec Trix (voir motors.rs). Tout reste sur ce PC. L'IA ne fait que parler : elle ne peut lancer aucune action.

use std::{collections::VecDeque, time::Duration};

use copilot_core::{
    commands::{self, Info},
    view::View,
};
use serde_json::{json, Value};

use crate::{memory, motors};

/// Les derniers échanges, relus à chaque question.
const MEMORY: usize = 12;
/// On en laisse quelques-uns de plus avant de raccourcir : l'IA garde ainsi ce qu'elle a déjà lu, et répond plus vite.
const SLACK: usize = 5;
/// Des échanges plus anciens, relus seulement s'ils parlent de la même chose.
const RELATED: usize = 3;
/// Tout doit tenir dans ce que l'IA peut lire d'un coup (4096 unités, soit environ 3 lettres chacune).
const ROOM: usize = 10_500;

pub const ASLEEP: &str = "Mon IA locale ne répond pas. Vérifie le dossier « moteurs », puis relance-moi.";

const CHARACTER: &str = "Tu es Trix, un petit robot copilote dans Star Citizen. Tu parles avec le joueur, à voix haute, en français, et tu le tutoies. \
Tu es chaleureuse, vive, avec un peu d'humour, comme une vraie coéquipière. \
Réponds en une phrase courte et naturelle, deux au plus, sans liste, sans titre, sans emoji. \
Réponds directement à ce qui est dit, et varie tes tournures. \
Tu peux parler de tout, pas seulement du jeu. \
Pour l'état du joueur, utilise uniquement les données du moment, sans les réciter si on ne te les demande pas. \
Si une donnée manque, dis que tu ne l'as pas. Tu ne connais aucun prix, aucune boutique et aucune nouveauté du jeu : à ces questions, réponds simplement que tu ne sais pas. N'invente jamais un lieu, un contrat, un chiffre ou ce qu'il y a dans une station : dis « je ne sais pas ». \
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
    // Lire d'avance le caractère de Trix et ses souvenirs rend la première réponse aussi rapide que les autres.
    let mut request = Chat::resume().request(&View::default(), false, "Salut");
    request["max_tokens"] = json!(1);
    let _ = think(request);
}

/// Mots du jeu donnés à Whisper, pour qu'il écrive « phares » et non « faches ».
/// Aucun ordre ici : sur un simple bruit, Whisper peut recopier ce texte.
const WORDS: &str = "Vocabulaire du vaisseau : Trix, SCM, NAV, scan, ping, feux, phares, train d'atterrissage, boucliers, armes, moteurs, propulseurs, quantum, saut, ATC, tour de contrôle, mobiGlas.";

/// Ce qui a été dit, ou rien si l'on n'entend pas de vraie phrase.
pub fn transcribe(wav: &[u8]) -> Result<Option<String>, String> {
    const EDGE: &str = "----copilot-trix-7d1f";
    let mut body = Vec::with_capacity(wav.len() + 600);
    for (name, value) in [("language", "fr"), ("response_format", "json"), ("prompt", WORDS), ("temperature_inc", "0"), ("audio_ctx", &window(wav))] {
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

/// Whisper analyse toujours 30 secondes. On limite à la durée de la phrase, avec de la marge : c'est bien plus rapide.
fn window(wav: &[u8]) -> String {
    let seconds = wav.len().saturating_sub(44) as f32 / 32_000.;
    ((seconds * 50.) as usize + 200).clamp(512, 1500).to_string()
}

/// Whisper invente parfois un générique de sous-titres quand il n'y a que du bruit.
fn real_speech(text: &str) -> Option<String> {
    let text = text.trim();
    let low = text.to_lowercase();
    let invented = ["amara.org", "sous-titr", "merci d'avoir regardé", "vocabulaire du vaisseau"].iter().any(|s| low.contains(s));
    (!invented && text.chars().filter(|c| c.is_alphabetic()).count() >= 2).then(|| text.to_owned())
}

#[derive(Default)]
pub struct Chat(VecDeque<(String, String)>);

impl Chat {
    /// Reprend la discussion là où elle s'était arrêtée.
    pub fn resume() -> Self {
        let mut all = memory::home().map(memory::talks).unwrap_or_default();
        Self(all.split_off(all.len().saturating_sub(MEMORY)).into())
    }

    pub fn forget(&mut self) {
        self.0.clear();
    }

    pub fn remember(&mut self, said: &str, reply: &str) {
        self.0.push_back((said.to_owned(), reply.to_owned()));
        if self.0.len() > MEMORY + SLACK {
            self.0.drain(..self.0.len() - MEMORY);
        }
        if let Some(home) = memory::home() {
            let _ = memory::save_talk(home, said, reply);
        }
    }

    pub fn request(&self, view: &View, simulated: bool, said: &str) -> Value {
        let (facts, talks) = memory::home().map(|h| (memory::facts(h), memory::talks(h))).unwrap_or_default();
        self.compose(view, simulated, said, &facts, &talks)
    }

    fn compose(&self, view: &View, simulated: bool, said: &str, kept: &[String], talks: &[(String, String)]) -> Value {
        let mut character = CHARACTER.to_owned();
        if !kept.is_empty() {
            character += "\n\nCe que le joueur t'a demandé de retenir, dans ses mots (« je » et « mon » parlent de lui, pas de toi) :";
            for fact in kept {
                character += &format!("\n- {fact}");
            }
        }
        let mut question = format!("[Données du moment, visibles par toi seule]\n{}\n", facts(view, simulated, said));
        let older = &talks[..talks.len().saturating_sub(self.0.len())];
        let same = related(older, said);
        if !same.is_empty() {
            question += "\n[Extraits de vos anciennes discussions]\n";
            for (said, reply) in same {
                question += &format!("Joueur : {said}\nTrix : {reply}\n");
            }
        }
        question += &format!("\n[Le joueur te dit]\n{said}");
        // Les plus anciens échanges laissent la place si tout ne tient pas.
        let mut room = ROOM.saturating_sub(character.len() + question.len());
        let mut recent: Vec<_> = self.0.iter().rev().take_while(|(s, r)| {
            let size = s.len() + r.len() + 40;
            let fits = size <= room;
            room = room.saturating_sub(size);
            fits
        }).collect();
        recent.reverse();
        let mut messages = vec![json!({ "role": "system", "content": character })];
        for (said, reply) in recent {
            messages.push(json!({ "role": "user", "content": said }));
            messages.push(json!({ "role": "assistant", "content": reply }));
        }
        // Les données juste avant la question : c'est là qu'une petite IA les utilise le mieux.
        messages.push(json!({ "role": "user", "content": question }));
        json!({
            "messages": messages, "stream": false, "max_tokens": 80, "temperature": 0.5, "top_k": 20, "top_p": 0.8,
        })
    }
}

/// Les anciens échanges qui partagent des mots avec la question.
fn related<'a>(talks: &'a [(String, String)], said: &str) -> Vec<&'a (String, String)> {
    const COMMON: [&str; 24] = [
        "avec", "dans", "pour", "plus", "quoi", "comment", "cette", "faire", "fait", "bien", "tout", "tous", "mais", "trix", "quel", "quelle", "etre", "avoir", "encore",
        "aussi", "parle", "souvien", "rappell", "suis",
    ];
    let words = |text: &str| -> Vec<String> {
        commands::roots(&commands::plain(text)).into_iter().filter(|w| w.len() >= 4 && !COMMON.contains(&w.as_str())).collect()
    };
    let asked = words(said);
    let mut scored: Vec<(usize, usize)> = talks
        .iter()
        .enumerate()
        .map(|(i, (s, r))| {
            let known = words(&format!("{s} {r}"));
            (asked.iter().filter(|w| known.contains(w)).count(), i)
        })
        .filter(|(score, _)| *score > 0)
        .collect();
    scored.sort_by_key(|&(score, i)| std::cmp::Reverse((score, i)));
    scored.truncate(RELATED);
    scored.sort_by_key(|&(_, i)| i);
    scored.into_iter().map(|(_, i)| &talks[i]).collect()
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

/// Seulement ce qui sert à la question : moins l'IA a de choses à lire, plus vite elle répond.
fn facts(view: &View, simulated: bool, said: &str) -> String {
    let said = commands::plain(said);
    let about = |words: &[&str]| words.iter().any(|w| said.contains(w));
    let everything = about(&["etat", "situation", "resume", "tout va", "conseil"]);
    let mut lines = Vec::new();
    if simulated {
        lines.push("Simulation : ces données sont inventées pour essayer l'application.".to_owned());
    }
    if view.session != "game" {
        lines.push("Le joueur n'est pas en partie, ou Trix n'est pas connectée au jeu : aucune donnée.".into());
        return lines.join("\n");
    }
    // Une petite IA juge mal les chiffres seuls : on lui dit ce qu'ils valent.
    let mut level = |name: &str, words: &[&str], value: Option<f32>| {
        if let Some(v) = value.filter(|_| everything || about(words)) {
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
        level("Coque du vaisseau", &["coque", "abime", "repar", "degat"], ship.hull);
        level("Carburant hydrogène, pour voler", &["carburant", "hydrogene", "essence", "ravitail", "fuel", "loin"], ship.hydrogen);
        level("Carburant quantum, pour les longs voyages", &["carburant", "quantum", "saut", "ravitail", "fuel", "loin"], ship.quantum_fuel);
        let faces: &[&str] = match ship.shields.len() {
            1 => &["Bouclier"],
            2 => &["Bouclier avant", "Bouclier arrière"],
            _ => &["Bouclier avant", "Bouclier arrière", "Bouclier gauche", "Bouclier droit"],
        };
        for (face, value) in faces.iter().zip(&ship.shields) {
            level(face, &["bouclier", "shield", "combat", "attaqu"], Some(*value));
        }
    }
    level("Santé du joueur", &["sante", "bless", "mal ", "soign", "mourir", "combat"], view.health);
    level("Oxygène", &["oxygene", "air", "respir"], view.oxygen);
    level("Faim, 100 % veut dire rassasié", &["faim", "mang", "nourri", "repas"], view.hunger);
    level("Hydratation, 100 % veut dire bien hydraté", &["soif", "boire", "bois", "hydrat"], view.thirst);
    match &view.ship {
        Some(ship) => {
            lines.push(format!("Le joueur est à bord de : {}", ship.name));
            lines.push(format!("Vaisseau posé : {}", if ship.landed { "oui" } else { "non" }));
            if everything || about(&["vite", "lent"]) {
                lines.push(format!("Vitesse : {}", commands::answer(Info::Speed, view)));
            }
            if everything || ship.traveling || about(&["quantum", "saut", "arriv", "voyage", "trajet"]) {
                lines.push(format!("Voyage quantum : {}", commands::answer(Info::Quantum, view)));
            }
        }
        None => lines.push("Le joueur est à pied.".into()),
    }
    if view.place.is_some() || view.system.is_some() {
        lines.push(format!("Lieu : {}", commands::answer(Info::Place, view)));
    }
    if let Some(h) = view.heart.filter(|_| about(&["coeur", "cardiaque", "stress", "calme"])) {
        lines.push(format!("Rythme cardiaque du joueur : {} battements par minute", h.round()));
    }
    if everything || about(&["contrat", "mission", "objectif", "travail", "on fait quoi", "faire quoi"]) {
        lines.push(match &view.contract {
            Some(c) => format!("Contrat suivi : « {} » pour {}. {}", c.title, c.giver, commands::answer(Info::Contract, view)),
            None => "Contrat suivi : aucun".into(),
        });
    }
    if everything || about(&["argent", "credit", "solde", "riche", "pauvre", "acheter"]) {
        lines.push(commands::answer(Info::Balance, view));
    }
    if everything || about(&["crime", "recherche", "police", "prison", "prime"]) {
        lines.push(commands::answer(Info::Crime, view));
    }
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
        assert_eq!(real_speech(" Salut Trix. ").as_deref(), Some("Salut Trix."));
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
        let request = chat.request(&View::default(), true, "et toi ?");
        let kept = request["messages"].as_array().unwrap().len() / 2 - 1;
        assert!((MEMORY..=MEMORY + SLACK).contains(&kept), "{kept}");
    }

    #[test]
    fn tout_tient_dans_ce_que_l_ia_peut_lire() {
        let mut chat = Chat::default();
        for _ in 0..20 {
            chat.remember(&"question ".repeat(20), &"réponse ".repeat(60));
        }
        let kept = vec!["é".repeat(80); memory::FACTS];
        let request = chat.compose(&View::default(), true, "et toi ?", &kept, &[]);
        let size: usize = request["messages"].as_array().unwrap().iter().map(|m| m["content"].as_str().unwrap().len()).sum();
        assert!(size <= ROOM + 200, "{size}");
    }

    /// Mémoire pleine, avec la vraie IA : cargo test --release memoire_pleine -- --ignored --nocapture
    #[test]
    #[ignore]
    fn memoire_pleine() {
        let mut kept: Vec<String> = (0..49).map(|i| format!("j'ai laissé une caisse numéro {i} dans le hangar de la station {}", i * 3)).collect();
        kept.insert(20, "mon vaisseau préféré est le Meteor".into());
        let mut chat = Chat::default();
        for i in 0..12 {
            chat.remember(&format!("Raconte-moi ta journée numéro {i}, copilote."), "J'ai vérifié les réservoirs, compté les étoiles et révisé la carte de Stanton. Et toi, prêt à repartir ?");
        }
        for said in ["C'est quoi mon vaisseau préféré ?", "Tu vas bien ?", "Je t'ai demandé quoi juste avant ?"] {
            let start = std::time::Instant::now();
            let reply = think(chat.compose(&View::default(), true, said, &kept, &[]));
            println!("{said} -> {reply:?} ({:?})", start.elapsed());
            chat.remember(said, &reply.unwrap());
        }
    }

    #[test]
    fn un_vieux_sujet_revient_quand_on_en_reparle() {
        let mut talks: Vec<_> = (0..40).map(|i| (format!("blague numéro {i}"), "Ha !".to_owned())).collect();
        talks[3] = ("J'ai perdu mon Carrack à Pyro".into(), "Aïe, pauvre vaisseau.".into());
        assert_eq!(related(&talks, "Tu te souviens de mon Carrack ?"), [&talks[3]]);
        assert!(related(&talks, "Il fait beau").is_empty());
    }
}
