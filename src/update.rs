//! La mise à jour depuis GitHub. Trix regarde au démarrage si une version existe ; rien ne se télécharge sans un clic du joueur.
//! L'installateur vient toujours du même dépôt, et son empreinte est vérifiée avant de le lancer.

use std::{process::Command, time::Duration};

use serde::Serialize;
use serde_json::Value;
use tauri::Emitter;

use crate::setup;

/// Le numéro du dépôt ne change jamais, même si son nom change (aujourd'hui « jeck911/TRIX--SC »).
const LATEST: &str = "https://api.github.com/repositories/1507353979/releases/latest";
const FILES: &str = "https://github.com/jeck911/";
const INSTALLER: &str = "Trix-installateur.exe";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const BROKEN: &str = "Cette version est mal publiée, je ne l'installe pas.";

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    pub size: u64,
    #[serde(skip)]
    url: String,
    #[serde(skip)]
    sha256: String,
}

fn number(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.trim().trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let version = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(version)
}

/// La version publiée, si elle est plus récente que celle-ci.
fn newer(release: &Value, current: &str) -> Result<Option<Update>, String> {
    let version = release["tag_name"].as_str().unwrap_or_default().trim_start_matches('v').to_owned();
    if number(&version).ok_or(BROKEN)? <= number(current).ok_or(BROKEN)? {
        return Ok(None);
    }
    let file = release["assets"].as_array().and_then(|a| a.iter().find(|f| f["name"] == INSTALLER)).ok_or(BROKEN)?;
    let url = file["browser_download_url"].as_str().filter(|u| u.starts_with(FILES) && u.contains("/releases/download/")).ok_or(BROKEN)?.to_owned();
    let sha256 = file["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).filter(|d| d.len() == 64).ok_or(BROKEN)?.to_lowercase();
    let size = file["size"].as_u64().filter(|s| (1..500_000_000).contains(s)).ok_or(BROKEN)?;
    Ok(Some(Update { version, size, url, sha256 }))
}

/// Bloquant.
pub fn check() -> Result<Option<Update>, String> {
    let web: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).build().into();
    match web.get(LATEST).header("accept", "application/vnd.github+json").call() {
        Ok(mut answer) => newer(&answer.body_mut().read_json().map_err(|_| BROKEN)?, CURRENT),
        Err(ureq::Error::StatusCode(404)) => Err("Aucune version n'est encore publiée sur GitHub.".into()),
        Err(ureq::Error::StatusCode(403 | 429)) => Err("GitHub demande d'attendre un peu. Réessaie plus tard.".into()),
        Err(_) => Err("Je n'arrive pas à joindre GitHub. Vérifie ta connexion.".into()),
    }
}

/// Bloquant. Télécharge, vérifie, lance l'installateur par-dessus cette version, puis ferme Trix.
pub fn install(app: &tauri::AppHandle) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let home = exe.parent().filter(|p| p.join("uninstall.exe").is_file())
        .ok_or("Cette copie de Trix n'a pas été installée : utilise l'installateur.")?;
    let update = check()?.ok_or("Trix est déjà à jour.")?;
    let path = std::env::temp_dir().join(format!("trix-mise-a-jour-{}", update.version)).join(INSTALLER);
    setup::fetch(&update.url, &path, update.size, &update.sha256, &mut |done| {
        let _ = app.emit("update", done as f64 / update.size as f64);
    })?;
    // Sans question, en gardant les modèles, puis Trix redémarre. Le dossier vient en dernier, sans guillemets : règle de NSIS.
    use std::os::windows::process::CommandExt;
    Command::new(&path).raw_arg(format!("/P /UPDATE /R /D={}", home.display())).spawn()
        .map_err(|e| format!("L'installateur ne démarre pas : {e}"))?;
    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release(tag: &str, url: &str, digest: &str) -> Value {
        json!({ "tag_name": tag, "assets": [{ "name": INSTALLER, "size": 27_000_000, "browser_download_url": url, "digest": digest }] })
    }

    #[test]
    fn seule_une_version_plus_recente_et_verifiable_est_proposee() {
        let (url, digest) = (format!("{FILES}TRIX--SC/releases/download/v0.10.0/{INSTALLER}"), format!("sha256:{}", "a".repeat(64)));
        assert_eq!(newer(&release("v0.10.0", &url, &digest), "0.9.0").unwrap().unwrap().version, "0.10.0");
        assert_eq!(newer(&release("v0.9.0", &url, &digest), "0.9.0"), Ok(None));
        assert_eq!(newer(&release("v0.8.9", &url, &digest), "0.9.0"), Ok(None));
        assert!(newer(&release("v1.0.0", "https://exemple.test/Trix-installateur.exe", &digest), "0.9.0").is_err());
        assert!(newer(&release("v1.0.0", &url, ""), "0.9.0").is_err());
        assert!(newer(&release("demain", &url, &digest), "0.9.0").is_err());
    }
}
