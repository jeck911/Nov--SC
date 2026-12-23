//! Le premier lancement : télécharge les modèles, trop lourds pour l'installateur.
//! Chaque fichier vient d'une version figée et son empreinte est vérifiée avant d'être utilisé.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::Emitter;

use crate::{memory, motors, tts};

struct Model {
    path: &'static str,
    url: &'static str,
    size: u64,
    sha256: &'static str,
}

static MODELS: [Model; 3] = [
    // La voix d'abord : Trix peut parler avant la fin.
    Model {
        path: "voix/model.safetensors",
        url: "https://huggingface.co/kyutai/pocket-tts-without-voice-cloning/resolve/1e08e6a23401048648a9fdcfde2f89348215c2a7/languages/french_24l/model.safetensors",
        size: 672_178_676,
        sha256: "f1d2ac7f063b54b08f8fef5a6c10cd38bc10c3768adaab8c56ab7f7d411ac6e4",
    },
    Model {
        path: "ecoute/ggml-small.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small.bin",
        size: 487_601_967,
        sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
    },
    Model {
        path: "ia/Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF/resolve/a06e946bb6b655725eafa393f4a9745d460374c9/Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        size: 2_497_281_120,
        sha256: "3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597",
    },
];

#[derive(Serialize, Clone, Default)]
pub struct Progress {
    done: u64,
    total: u64,
    finished: bool,
    problem: Option<String>,
}

fn root() -> Option<PathBuf> {
    Some(motors::folder("ia")?.parent()?.to_owned())
}

fn ready(root: &Path, m: &Model) -> bool {
    fs::metadata(root.join(m.path)).is_ok_and(|f| f.len() == m.size)
}

/// Ce que le joueur veut utiliser. La voix suffit au départ.
#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Pack {
    Voix,
    /// L'écoute fine seule (0,5 Go).
    Ecoute,
    /// Tout : la voix, l'écoute et l'IA (3 Go de plus que la voix).
    Discussion,
}

fn wanted(pack: Pack) -> impl Iterator<Item = &'static Model> {
    MODELS.iter().filter(move |m| match pack {
        Pack::Voix => m.path.starts_with("voix/"),
        Pack::Ecoute => m.path.starts_with("ecoute/"),
        Pack::Discussion => true,
    })
}

/// Ce qu'il reste à télécharger, en octets.
pub fn missing(pack: Pack) -> u64 {
    root().map_or(0, |root| wanted(pack).filter(|m| !ready(&root, m)).map(|m| m.size).sum())
}

/// Bloquant. Une seule fois à la fois ; une coupure reprend où elle en était.
pub fn download(app: &tauri::AppHandle, pack: Pack) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    memory::trace(&format!("Téléchargement : début, {:.1} Go", missing(pack) as f64 / 1e9));
    let result = run(pack, &mut |p| {
        let _ = app.emit("setup", p);
    });
    BUSY.store(false, Ordering::SeqCst);
    let ok = result.is_ok();
    memory::trace(&format!("Téléchargement : {}", result.as_ref().map_or_else(|e| e.as_str(), |_| "terminé")));
    let _ = app.emit("setup", Progress { finished: ok, problem: result.err(), ..Default::default() });
    if ok {
        tts::warm_up(None);
    }
}

fn run(pack: Pack, tell: &mut dyn FnMut(Progress)) -> Result<(), String> {
    let root = root().ok_or("Le dossier « moteurs » manque. Réinstalle Trix.")?;
    let todo: Vec<&Model> = wanted(pack).filter(|m| !ready(&root, m)).collect();
    let total = todo.iter().map(|m| m.size).sum();
    let mut before = 0;
    for m in todo {
        let mut last = Instant::now() - Duration::from_secs(1);
        let mut tell_part = |done: u64| {
            if last.elapsed() >= Duration::from_millis(250) {
                last = Instant::now();
                tell(Progress { done: before + done, total, ..Default::default() });
            }
        };
        let mut tries = 0;
        while let Err(problem) = fetch(m.url, &root.join(m.path), m.size, m.sha256, &mut tell_part) {
            tries += 1;
            if tries == 4 {
                return Err(problem);
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        before += m.size;
    }
    Ok(())
}

pub fn fetch(url: &str, path: &Path, size: u64, sha256: &str, tell: &mut dyn FnMut(u64)) -> Result<(), String> {
    let disk = |e: std::io::Error| format!("Impossible d'écrire sur le disque : {e}");
    let part = path.with_extension("partiel");
    fs::create_dir_all(path.parent().unwrap()).map_err(disk)?;
    let mut hash = Sha256::new();
    let mut done = 0;
    let mut buffer = vec![0; 1 << 20];
    if let Ok(mut old) = File::open(&part) {
        loop {
            let n = old.read(&mut buffer).map_err(disk)?;
            if n == 0 { break }
            hash.update(&buffer[..n]);
            done += n as u64;
        }
    }
    if done < size {
        const LOST: &str = "Le téléchargement s'est interrompu. Vérifie ta connexion, puis relance-le.";
        let web: ureq::Agent = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .build()
            .into();
        let mut answer = web.get(url).header("range", format!("bytes={done}-")).call().map_err(|_| LOST)?;
        if done > 0 && answer.status().as_u16() != 206 {
            // Le serveur renvoie tout : on repart du début.
            hash = Sha256::new();
            done = 0;
            fs::remove_file(&part).map_err(disk)?;
        }
        let mut file = OpenOptions::new().create(true).append(true).open(&part).map_err(disk)?;
        let mut body = answer.body_mut().as_reader();
        loop {
            let n = body.read(&mut buffer).map_err(|_| LOST)?;
            if n == 0 { break }
            file.write_all(&buffer[..n]).map_err(disk)?;
            hash.update(&buffer[..n]);
            done += n as u64;
            tell(done);
        }
        if done < size {
            return Err(LOST.into());
        }
    }
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if done != size || got != sha256 {
        let _ = fs::remove_file(&part);
        return Err("Un fichier est arrivé abîmé. Relance le téléchargement.".into());
    }
    fs::rename(&part, path).map_err(disk)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Télécharge un petit fichier (0,2 Mo) : cargo test telechargement -- --ignored
    #[test]
    #[ignore]
    fn telechargement_repris_et_verifie() {
        let dir = std::env::temp_dir().join("nova-essai-telechargement");
        let _ = fs::remove_dir_all(&dir);
        let m = Model {
            path: "",
            url: "https://huggingface.co/kyutai/pocket-tts-without-voice-cloning/resolve/8843db76457a91db32077edf8dfcd1c0e3e755fd/languages/french_24l/tokenizer.json",
            size: 246_403,
            sha256: "6211acffe9cb95172f71f0051f18e26ea305b2b32ea00b331ee976551c70887f",
        };
        let path = dir.join("a.json");
        fetch(m.url, &path, m.size, m.sha256, &mut |_| {}).unwrap();
        let whole = fs::read(&path).unwrap();
        // Coupé à la moitié, puis repris.
        fs::remove_file(&path).unwrap();
        fs::write(path.with_extension("partiel"), &whole[..whole.len() / 2]).unwrap();
        let mut first = None;
        fetch(m.url, &path, m.size, m.sha256, &mut |done| { first.get_or_insert(done); }).unwrap();
        assert!(first.unwrap() > m.size / 2);
        assert_eq!(fs::read(&path).unwrap(), whole);
        // Abîmé : refusé et effacé.
        fs::remove_file(&path).unwrap();
        fs::write(path.with_extension("partiel"), vec![0; m.size as usize]).unwrap();
        assert!(fetch(m.url, &path, m.size, m.sha256, &mut |_| {}).is_err());
        assert!(!path.exists() && !path.with_extension("partiel").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
