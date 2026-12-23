//! La voix intégrée : Pocket TTS de Kyutai, en français, sur le processeur, avec les voix de Trix et neuf voix françaises.

use std::{
    fs,
    path::PathBuf,
    process::{Child, Command},
    sync::Mutex,
    time::{Duration, Instant},
};

use crate::motors;

pub const VOICES: [(&str, &str); 12] = [
    ("douce", "Trix douce"), ("vive", "Trix vive"), ("homme", "Trix homme"),
    ("femme-a", "Estelle, femme"), ("femme-c", "Camille, femme"), ("femme-d", "Louise, femme"), ("femme-e", "Juliette, femme"), ("femme-f", "Manon, femme"),
    ("homme-a", "Théo, homme"), ("homme-d", "Marc, homme"), ("homme-e", "Antoine, homme"), ("homme-f", "Julien, homme"),
];
const DEFAULT: &str = VOICES[0].0;
const PROGRAM: &str = "pocket-tts.exe";
const RATE: u32 = 24_000;
const EDGE: &str = "nova-voix-7f3a91c2";

struct Engine {
    child: Child,
    port: u16,
    voice: &'static str,
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);
/// Dernière phrase dite, et voix mise en pause depuis.
static USED: Mutex<Option<Instant>> = Mutex::new(None);
static PAUSED: Mutex<Option<&str>> = Mutex::new(None);
const IDLE: Duration = Duration::from_secs(180);

/// Rend la mémoire de la voix (0,7 Go) quand elle ne sert pas. Aux commandes d'un vaisseau, elle reste prête pour les alertes.
pub fn rest(piloting: bool) {
    if piloting {
        return wake();
    }
    if USED.lock().ok().and_then(|u| *u).is_none_or(|u| u.elapsed() < IDLE) {
        return;
    }
    // Si elle parle, on repassera.
    if let Ok(mut slot) = ENGINE.try_lock() {
        if let Some(mut engine) = slot.take() {
            let _ = engine.child.kill();
            let _ = engine.child.wait();
            *PAUSED.lock().unwrap() = Some(engine.voice);
        }
    }
}

/// Relance une voix mise en pause, sans attendre.
pub fn wake() {
    if let Some(voice) = PAUSED.lock().ok().and_then(|mut p| p.take()) {
        std::thread::spawn(move || warm_up(Some(voice)));
    }
}

fn folder() -> Option<PathBuf> {
    motors::folder("voix").filter(|p| p.join("model.safetensors").is_file() && p.join(PROGRAM).is_file())
}

pub fn present() -> bool {
    folder().is_some()
}

/// L'adresse du moteur, démarré avec cette voix si besoin. Changer de voix le relance.
fn address(slot: &mut Option<Engine>, voice: &'static str) -> Result<String, String> {
    if let Some(engine) = slot.as_mut() {
        if engine.voice == voice && matches!(engine.child.try_wait(), Ok(None)) {
            return Ok(format!("http://127.0.0.1:{}", engine.port));
        }
        let _ = engine.child.kill();
        let _ = engine.child.wait();
        *slot = None;
    }
    let folder = folder().ok_or("La voix intégrée n'est pas installée.")?;
    *PAUSED.lock().unwrap() = None;
    *USED.lock().unwrap() = Some(Instant::now());
    let mut command = Command::new(folder.join(PROGRAM));
    command
        .current_dir(&folder)
        .args(["serve", "--quantize", "--config", "nova.yaml", "--default-voice", &format!("{voice}.safetensors")])
        // Tout est déjà sur le disque : rien à chercher sur Internet.
        .env("HF_HUB_OFFLINE", "1")
        .env("RAYON_NUM_THREADS", motors::threads().to_string());
    let (child, port) = motors::launch(command, "La voix intégrée")?;
    *slot = Some(Engine { child, port, voice });
    Ok(format!("http://127.0.0.1:{port}"))
}

fn known(voice: &str) -> &'static str {
    VOICES.iter().map(|v| v.0).find(|v| *v == voice).unwrap_or(DEFAULT)
}

/// Démarre la voix d'avance, pour que la première phrase soit aussi rapide que les autres.
/// Sans voix précisée, garde celle qui tourne déjà.
pub fn warm_up(voice: Option<&str>) {
    if !present() {
        return;
    }
    if let Ok(mut slot) = ENGINE.lock() {
        let voice = voice.map(known).or(slot.as_ref().map(|e| e.voice)).unwrap_or(DEFAULT);
        let _ = address(&mut slot, voice);
    }
    forget_old();
}

/// Efface l'ancienne voix (Supertonic, 400 Mo), une fois la nouvelle en place.
fn forget_old() {
    let Some(folder) = folder() else { return };
    for old in ["onnx", "voix"] {
        let _ = fs::remove_dir_all(folder.join(old));
    }
    for old in ["onnxruntime.dll", "LICENCE ONNX Runtime.txt", "NOTICES ONNX Runtime.txt", "LICENCE Supertonic.txt"] {
        let _ = fs::remove_file(folder.join(old));
    }
}

pub fn say(voice: &str, message: &str) -> Result<Vec<u8>, String> {
    const LOST: &str = "La voix intégrée n'a pas répondu.";
    if message.trim().is_empty() {
        return Err("Il n'y a rien à dire.".into());
    }
    let mut slot = ENGINE.lock().map_err(|e| e.to_string())?;
    let address = address(&mut slot, known(voice))?;
    let body = format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"text\"\r\n\r\n{}\r\n--{EDGE}--\r\n", prepare(message));
    let web: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(60))).build().into();
    let sound = web
        .post(format!("{address}/tts"))
        .header("content-type", format!("multipart/form-data; boundary={EDGE}"))
        .send(body.as_bytes())
        .and_then(|mut r| r.body_mut().with_config().limit(50 << 20).read_to_vec())
        .map_err(|_| LOST)?;
    *USED.lock().unwrap() = Some(Instant::now());
    let samples = samples(&sound).ok_or(LOST)?;
    // Toutes les voix sortent au même niveau.
    let loudest = samples.iter().fold(1600.0f32, |a, s| a.max((*s as f32).abs()));
    let samples: Vec<i16> = samples.iter().map(|s| (*s as f32 / loudest * 0.85 * 32767.0) as i16).collect();
    Ok(crate::listen::wav_at(&samples, RATE))
}

/// Le son envoyé au fil de l'eau n'annonce pas sa vraie longueur : on prend tout ce qui suit « data ».
fn samples(wav: &[u8]) -> Option<Vec<i16>> {
    let start = wav.windows(4).position(|w| w == b"data")? + 8;
    let sound: Vec<i16> = wav.get(start..)?.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    (!sound.is_empty()).then_some(sound)
}

/// Le texte tel que le modèle l'attend.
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
    // Des mots du jeu que le modèle lit mal. L'écran, lui, garde le vrai nom.
    for (word, sound) in [("mobiGlas", "mobi glace"), ("Area18", "Aréa 18"), ("CrimeStat", "craïme state"), ("SCU", "esse cé u")] {
        clean = clean.replace(word, sound);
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
    clean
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_le_texte_francais() {
        assert_eq!(prepare("Bouclier à 38 % !"), "Bouclier à trente-huit pour cent!");
        assert_eq!(prepare("Reste 12 500 m, puis 1 250 000."), "Reste douze mille cinq cents m, puis un million deux cent cinquante mille.");
        assert_eq!(prepare("Tu es à Area18."), "Tu es à Aréa dix-huit.");
        assert_eq!(prepare("Je sors le train"), "Je sors le train.");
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
    fn lit_le_son_sans_se_fier_a_la_longueur_annoncee() {
        let mut wav = crate::listen::wav_at(&[1, -2, 300], RATE);
        wav[40..44].fill(0xff);
        assert_eq!(samples(&wav), Some(vec![1, -2, 300]));
        assert_eq!(samples(&wav[..44]), None);
        assert_eq!(samples(b"erreur"), None);
    }

    /// Demande le dossier « moteurs/voix ».
    #[test]
    fn la_voix_integree_parle() {
        if !present() {
            eprintln!("moteurs/voix absent : essai sauté");
            return;
        }
        let start = std::time::Instant::now();
        warm_up(None);
        println!("chargement {:?}", start.elapsed());
        for (name, line) in [("court", "Je sors le train."), ("chiffres", "Bouclier droit à 38 %, il reste 12 500 mètres."), ("long", "Salut ! Moi, c'est Trix, ta copilote. Le train d'atterrissage est sorti, et on rentre à la station.")] {
            let start = std::time::Instant::now();
            let wav = say("douce", line).unwrap();
            println!("{name} {:?}, {:.1} s de son", start.elapsed(), (wav.len() - 44) as f32 / 48000.0);
            assert!(wav.starts_with(b"RIFF") && wav.len() > 40_000);
            if let Ok(dir) = std::env::var("NOVA_EXTRAITS") {
                std::fs::write(format!("{dir}/rust-{name}.wav"), wav).unwrap();
            }
        }
    }

    /// Écrit des extraits à écouter : NOVA_EXTRAITS = dossier contenant phrases.txt (« nom|voix|texte »).
    #[test]
    #[ignore = "fabrique des fichiers audio"]
    fn extraits() {
        let folder = PathBuf::from(std::env::var("NOVA_EXTRAITS").unwrap());
        for line in std::fs::read_to_string(folder.join("phrases.txt")).unwrap().lines() {
            let mut fields = line.splitn(3, '|');
            let (name, voice, message) = (fields.next().unwrap(), fields.next().unwrap(), fields.next().unwrap());
            std::fs::write(folder.join(format!("{name}.wav")), say(voice, message).unwrap()).unwrap();
        }
    }
}
