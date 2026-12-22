//! La voix intégrée : le modèle Supertonic 3, lu sur le processeur, sans aucun autre programme.

use std::{
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use ort::{inputs, session::Session, value::Tensor};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

pub const DEFAULT: &str = "F4";
pub const VOICES: [(&str, &str); 10] = [
    ("F1", "Femme 1"), ("F2", "Femme 2"), ("F3", "Femme 3"), ("F4", "Femme 4"), ("F5", "Femme 5"),
    ("M1", "Homme 1"), ("M2", "Homme 2"), ("M3", "Homme 3"), ("M4", "Homme 4"), ("M5", "Homme 5"),
];
const STEPS: usize = 8;
const SPEED: f32 = 1.05;
const LONGEST: usize = 300;
const PAUSE: f32 = 0.2;

struct Engine {
    folder: PathBuf,
    letters: Vec<i64>,
    rate: u32,
    chunk: usize,
    depth: usize,
    duration: Session,
    encoder: Session,
    estimator: Session,
    vocoder: Session,
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);

fn folder() -> Option<&'static Path> {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    if FOLDER.get().is_none() {
        // Le dernier fichier téléchargé : quand il est là, la voix est complète.
        let found = crate::motors::folder("voix").filter(|p| p.join("onnx/vocoder.onnx").is_file())?;
        let _ = FOLDER.set(found);
    }
    FOLDER.get().map(PathBuf::as_path)
}

pub fn present() -> bool {
    folder().is_some()
}

fn text(e: impl std::fmt::Display) -> String {
    format!("La voix intégrée a un problème : {e}")
}

fn json(path: &Path) -> Result<Value, String> {
    serde_json::from_slice(&std::fs::read(path).map_err(text)?).map_err(text)
}

fn load() -> Result<Engine, String> {
    let folder = folder().ok_or("La voix intégrée n'est pas installée.")?;
    let runtime = ort::init_from(folder.join("onnxruntime.dll")).map_err(text)?.with_telemetry(false).build().map_err(text)?;
    let open = |name: &str| -> Result<Session, String> {
        Session::builder(&runtime)
            .map_err(text)?
            .with_intra_threads(crate::motors::threads())
            .map_err(text)?
            .commit_from_file(folder.join("onnx").join(name))
            .map_err(text)
    };
    let config = json(&folder.join("onnx/tts.json"))?;
    let number = |a: &str, b: &str| config[a][b].as_u64().map(|n| n as usize).ok_or("La voix intégrée est incomplète.");
    let packed = number("ttl", "chunk_compress_factor")?;
    Ok(Engine {
        letters: serde_json::from_value(json(&folder.join("onnx/unicode_indexer.json"))?).map_err(text)?,
        rate: number("ae", "sample_rate")? as u32,
        chunk: number("ae", "base_chunk_size")? * packed,
        depth: number("ttl", "latent_dim")? * packed,
        duration: open("duration_predictor.onnx")?,
        encoder: open("text_encoder.onnx")?,
        estimator: open("vector_estimator.onnx")?,
        vocoder: open("vocoder.onnx")?,
        folder: folder.to_owned(),
    })
}

/// Charge le modèle d'avance, pour que la première phrase soit aussi rapide que les autres.
pub fn warm_up() {
    if let Ok(mut engine) = ENGINE.lock() {
        if engine.is_none() {
            *engine = load().ok();
        }
    }
}

pub fn say(voice: &str, message: &str) -> Result<Vec<u8>, String> {
    let voice = VOICES.iter().map(|v| v.0).find(|v| *v == voice).unwrap_or(DEFAULT);
    let mut slot = ENGINE.lock().map_err(text)?;
    if slot.is_none() {
        *slot = Some(load()?);
    }
    let engine = slot.as_mut().unwrap();
    let style = json(&engine.folder.join(format!("voix/{voice}.json")))?;
    let mut samples = Vec::new();
    for part in split(message) {
        if !samples.is_empty() {
            samples.resize(samples.len() + (engine.rate as f32 * PAUSE) as usize, 0.0);
        }
        samples.extend(engine.part(&part, &style)?);
    }
    if samples.is_empty() {
        return Err("Il n'y a rien à dire.".into());
    }
    // Toutes les voix sortent au même niveau.
    let loudest = samples.iter().fold(0.05f32, |a, s| a.max(s.abs()));
    let samples: Vec<i16> = samples.iter().map(|s| (s / loudest * 0.85 * 32767.0) as i16).collect();
    Ok(crate::listen::wav_at(&samples, engine.rate))
}

impl Engine {
    fn part(&mut self, part: &str, style: &Value) -> Result<Vec<f32>, String> {
        let ids: Vec<i64> = prepare(part)
            .chars()
            .filter_map(|c| self.letters.get(c as usize).copied().filter(|id| *id >= 0))
            .collect();
        let n = ids.len();
        let floats = |v: &Value| -> Result<Vec<f32>, String> {
            let mut out = Vec::new();
            flatten(v, &mut out);
            if out.is_empty() { Err("La voix intégrée est incomplète.".into()) } else { Ok(out) }
        };
        let ids = Tensor::from_array(([1, n], ids)).map_err(text)?;
        let mask = Tensor::from_array(([1, 1, n], vec![1f32; n])).map_err(text)?;
        let timbre = Tensor::from_array(([1usize, 50, 256], floats(&style["style_ttl"]["data"])?)).map_err(text)?;
        let rhythm = Tensor::from_array(([1usize, 8, 16], floats(&style["style_dp"]["data"])?)).map_err(text)?;

        let out = self
            .duration
            .run(inputs! { "text_ids" => &ids, "style_dp" => &rhythm, "text_mask" => &mask })
            .map_err(text)?;
        let seconds = out[0].try_extract_tensor::<f32>().map_err(text)?.1.first().copied().unwrap_or(0.0) / SPEED;
        drop(out);
        let length = (seconds.clamp(0.1, 60.0) * self.rate as f32) as usize;

        let encoded = self
            .encoder
            .run(inputs! { "text_ids" => &ids, "style_ttl" => &timbre, "text_mask" => &mask })
            .map_err(text)?;
        let meaning = Tensor::from_array(([1, 256, n], encoded[0].try_extract_tensor::<f32>().map_err(text)?.1.to_vec())).map_err(text)?;
        drop(encoded);

        let frames = length.div_ceil(self.chunk);
        let shape = [1, self.depth, frames];
        let frames_mask = Tensor::from_array(([1, 1, frames], vec![1f32; frames])).map_err(text)?;
        let total = Tensor::from_array(([1], vec![STEPS as f32])).map_err(text)?;
        let mut sound = noise(self.depth * frames);
        for step in 0..STEPS {
            let now = Tensor::from_array(([1], vec![step as f32])).map_err(text)?;
            let latent = Tensor::from_array((shape, sound)).map_err(text)?;
            let out = self
                .estimator
                .run(inputs! {
                    "noisy_latent" => latent, "text_emb" => &meaning, "style_ttl" => &timbre, "text_mask" => &mask,
                    "latent_mask" => &frames_mask, "current_step" => now, "total_step" => &total
                })
                .map_err(text)?;
            sound = out[0].try_extract_tensor::<f32>().map_err(text)?.1.to_vec();
        }
        let latent = Tensor::from_array((shape, sound)).map_err(text)?;
        let out = self.vocoder.run(inputs! { "latent" => latent }).map_err(text)?;
        let mut wave = out[0].try_extract_tensor::<f32>().map_err(text)?.1.to_vec();
        wave.truncate(length);
        Ok(wave)
    }
}

fn flatten(v: &Value, out: &mut Vec<f32>) {
    match v {
        Value::Array(items) => items.iter().for_each(|i| flatten(i, out)),
        Value::Number(n) => out.push(n.as_f64().unwrap_or(0.0) as f32),
        _ => {}
    }
}

/// Le même bruit de départ à chaque fois : une phrase donnée est toujours dite pareil.
fn noise(count: usize) -> Vec<f32> {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut unit = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        ((seed >> 11) as f32 / (1u64 << 53) as f32).max(1e-7)
    };
    (0..count).map(|_| (-2.0 * unit().ln()).sqrt() * (std::f32::consts::TAU * unit()).cos()).collect()
}

/// Le texte tel que le modèle l'attend, entouré de sa langue.
fn prepare(part: &str) -> String {
    let mut clean = String::new();
    for c in part.chars() {
        match c {
            '’' | '‘' | '´' | '`' => clean.push('\''),
            '«' | '»' | '“' | '”' => clean.push('"'),
            '–' | '—' | '‑' => clean.push('-'),
            '%' => clean.push_str(" pour cent"),
            '_' | '[' | ']' | '|' | '/' | '#' | '*' | '<' | '>' | '\u{a0}' | '\u{202f}' => clean.push(' '),
            c => clean.push(c),
        }
    }
    // « 12 500 » se lit comme un seul nombre.
    let mut joined = String::new();
    let mut before = "";
    for word in clean.split_whitespace() {
        let digits = word.chars().take_while(char::is_ascii_digit).count();
        let number = !before.is_empty() && before.len() <= 3 && before.bytes().all(|b| b.is_ascii_digit());
        let glued = digits == 3 && (number || (before.len() == 3 && joined.ends_with(|c: char| c.is_ascii_digit())));
        if !joined.is_empty() && !glued {
            joined.push(' ');
        }
        joined.push_str(word);
        before = word;
    }
    let mut clean = spell(&joined);
    for mark in [",", ".", "!", "?", ";", ":"] {
        clean = clean.replace(&format!(" {mark}"), mark);
    }
    if !clean.ends_with(['.', '!', '?', ';', ':', ',', '"', '\'', ')', '…']) {
        clean.push('.');
    }
    format!("<fr>{}</fr>", clean.nfkd().collect::<String>())
}

/// Écrit les nombres en toutes lettres : le modèle lit mal les grands nombres en chiffres.
fn spell(text: &str) -> String {
    let letters: Vec<char> = text.chars().collect();
    let digit = |i: usize| letters.get(i).is_some_and(char::is_ascii_digit);
    let mut out = String::new();
    let mut i = 0;
    while i < letters.len() {
        if !digit(i) {
            let decimal = matches!(letters[i], ',' | '.') && i > 0 && digit(i - 1) && digit(i + 1);
            if decimal { out.push_str(" virgule ") } else { out.push(letters[i]) }
            i += 1;
            continue;
        }
        let end = (i..).find(|&k| !digit(k)).unwrap();
        // Les zéros après la virgule se disent un par un.
        while i + 1 < end && letters[i] == '0' {
            out.push_str("zéro ");
            i += 1;
        }
        let number: String = letters[i..end].iter().collect();
        match number.parse::<u32>() {
            Ok(n) if n < 1_000_000_000 => out.push_str(&words(n)),
            _ => out.push_str(&number),
        }
        i = end;
    }
    out
}

fn words(n: u32) -> String {
    const SMALL: [&str; 20] = [
        "zéro", "un", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf", "dix", "onze", "douze", "treize",
        "quatorze", "quinze", "seize", "dix-sept", "dix-huit", "dix-neuf",
    ];
    const TENS: [&str; 7] = ["", "", "vingt", "trente", "quarante", "cinquante", "soixante"];
    let with = |head: String, rest: u32| if rest == 0 { head } else { format!("{head} {}", words(rest)) };
    match n {
        0..=19 => SMALL[n as usize].into(),
        20..=79 => {
            let (ten, unit) = if n >= 70 { (6, n - 60) } else { (n / 10, n % 10) };
            match unit {
                0 => TENS[ten as usize].into(),
                1 | 11 => format!("{} et {}", TENS[ten as usize], words(unit)),
                _ => format!("{}-{}", TENS[ten as usize], words(unit)),
            }
        }
        80 => "quatre-vingts".into(),
        81..=99 => format!("quatre-vingt-{}", words(n - 80)),
        100..=199 => with("cent".into(), n - 100),
        200..=999 => with(format!("{} cent{}", words(n / 100), if n % 100 == 0 { "s" } else { "" }), n % 100),
        1000..=1999 => with("mille".into(), n - 1000),
        2000..=999_999 => with(format!("{} mille", words(n / 1000).replace("cents", "cent").replace("vingts", "vingt")), n % 1000),
        _ => with(format!("{} million{}", words(n / 1_000_000), if n >= 2_000_000 { "s" } else { "" }), n % 1_000_000),
    }
}

/// Coupe les longs textes entre deux phrases, sinon entre deux mots.
fn split(message: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in message.split_whitespace() {
        let size = current.chars().count();
        let sentence_over = size > LONGEST / 2 && current.ends_with(['.', '!', '?']);
        if !current.is_empty() && (sentence_over || size + word.chars().count() >= LONGEST) {
            parts.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_le_texte_francais() {
        assert_eq!(prepare("Bouclier à 38 % !"), format!("<fr>{}</fr>", "Bouclier à trente-huit pour cent!".nfkd().collect::<String>()));
        assert_eq!(prepare("Reste 12 500 m, puis 1 250 000."), "<fr>Reste douze mille cinq cents m, puis un million deux cent cinquante mille.</fr>");
        assert_eq!(prepare("Je sors le train"), "<fr>Je sors le train.</fr>");
    }

    #[test]
    fn ecrit_les_nombres_en_lettres() {
        for (n, expected) in [
            (0, "zéro"), (21, "vingt et un"), (71, "soixante et onze"), (77, "soixante-dix-sept"), (80, "quatre-vingts"),
            (91, "quatre-vingt-onze"), (100, "cent"), (200, "deux cents"), (201, "deux cent un"), (1000, "mille"),
            (80_000, "quatre-vingt mille"), (200_000, "deux cent mille"), (2_000_000, "deux millions"),
        ] {
            assert_eq!(words(n), expected);
        }
        assert_eq!(spell("Il reste 3,05 km."), "Il reste trois virgule zéro cinq km.");
        assert_eq!(spell("À 18."), "À dix-huit.");
    }

    #[test]
    fn coupe_les_longs_textes_sans_perdre_de_mot() {
        let long = "Voici une phrase assez longue pour le test. ".repeat(30);
        let parts = split(&long);
        assert!(parts.len() > 3 && parts.iter().all(|p| p.chars().count() <= LONGEST));
        assert_eq!(parts.join(" "), long.trim());
        assert!(split("  ").is_empty());
    }

    /// Demande le dossier « moteurs/voix ».
    #[test]
    fn la_voix_integree_parle() {
        if !present() {
            eprintln!("moteurs/voix absent : essai sauté");
            return;
        }
        let start = std::time::Instant::now();
        warm_up();
        println!("chargement {:?}", start.elapsed());
        for (name, line) in [("court", "Je sors le train."), ("chiffres", "Bouclier droit à 38 %, il reste 12 500 mètres."), ("long", "Salut ! Moi, c'est Nova, ta copilote. Le train d'atterrissage est sorti, et on rentre à la station.")] {
            let start = std::time::Instant::now();
            let wav = say("F4", line).unwrap();
            println!("{name} {:?}, {:.1} s de son", start.elapsed(), (wav.len() - 44) as f32 / 88200.0);
            assert!(wav.starts_with(b"RIFF") && wav.len() > 40_000);
            if let Ok(dir) = std::env::var("NOVA_EXTRAITS") {
                std::fs::write(format!("{dir}/rust-{name}.wav"), wav).unwrap();
            }
        }
    }
}
