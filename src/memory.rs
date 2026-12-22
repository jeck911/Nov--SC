//! La mémoire de Nova, dans deux fichiers texte que le joueur peut lire, corriger ou effacer :
//! ses souvenirs et la suite de la discussion. Et le journal, pour comprendre ce qui s'est passé.
//! Rien ne quitte ce PC. La phrase secrète, la clé ElevenLabs et le son du micro n'y sont jamais écrits.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering},
        Mutex, OnceLock,
    },
};

use windows::Win32::System::SystemInformation::GetLocalTime;

pub const FACTS: usize = 50;
pub const TALKS: usize = 50;
/// Une petite IA relit tout à chaque question : un souvenir tient en une phrase.
const LONGEST: usize = 160;
const LINES: usize = 1000;

static HOME: OnceLock<PathBuf> = OnceLock::new();
static WRITING: Mutex<()> = Mutex::new(());

const FACTS_FILE: &str = "souvenirs.md";
const TALKS_FILE: &str = "discussion.md";
const JOURNAL_FILE: &str = "journal.txt";

pub fn settle_in(folder: PathBuf) {
    let _ = fs::create_dir_all(&folder);
    let _ = HOME.set(folder);
}

/// « Rien » pendant les tests : aucun fichier n'est alors touché.
pub fn home() -> Option<&'static Path> {
    HOME.get().map(PathBuf::as_path)
}

pub fn journal() -> Option<PathBuf> {
    Some(home()?.join(JOURNAL_FILE))
}

/// Écrit à côté puis remplace : une coupure ne laisse jamais un fichier à moitié écrit.
fn replace(path: &Path, text: &str) -> std::io::Result<()> {
    let draft = path.with_extension("nouveau");
    fs::write(&draft, text)?;
    fs::rename(draft, path)
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn facts(home: &Path) -> Vec<String> {
    let text = fs::read_to_string(home.join(FACTS_FILE)).unwrap_or_default();
    text.lines().filter_map(|l| l.trim().strip_prefix("- ")).map(|l| l.chars().take(LONGEST).collect()).take(FACTS).collect()
}

pub enum Kept {
    Yes,
    Already,
    Full,
    TooLong,
}

pub fn keep(home: &Path, fact: &str) -> std::io::Result<Kept> {
    let fact = one_line(fact);
    let mut all = facts(home);
    if fact.chars().count() > LONGEST {
        return Ok(Kept::TooLong);
    }
    if all.iter().any(|f| f.to_lowercase() == fact.to_lowercase()) {
        return Ok(Kept::Already);
    }
    if all.len() >= FACTS {
        return Ok(Kept::Full);
    }
    all.push(fact);
    let list: String = all.iter().map(|f| format!("- {f}\n")).collect();
    replace(&home.join(FACTS_FILE), &format!("# Ce que Nova retient\n\nUne ligne par souvenir, {FACTS} au plus. Tu peux corriger ou effacer des lignes.\n\n{list}"))?;
    Ok(Kept::Yes)
}

pub fn talks(home: &Path) -> Vec<(String, String)> {
    let text = fs::read_to_string(home.join(TALKS_FILE)).unwrap_or_default();
    let mut out = Vec::new();
    let mut said = None;
    for line in text.lines() {
        if let Some(s) = line.strip_prefix("**Toi :** ") {
            said = Some(s.to_owned());
        } else if let (Some(r), Some(s)) = (line.strip_prefix("**Nova :** "), said.take()) {
            out.push((s, r.to_owned()));
        }
    }
    let extra = out.len().saturating_sub(TALKS);
    out.split_off(extra)
}

pub fn save_talk(home: &Path, said: &str, reply: &str) -> std::io::Result<()> {
    let mut all = talks(home);
    all.push((one_line(said), one_line(reply)));
    let extra = all.len().saturating_sub(TALKS);
    let list: String = all[extra..].iter().map(|(s, r)| format!("**Toi :** {s}\n**Nova :** {r}\n\n")).collect();
    replace(&home.join(TALKS_FILE), &format!("# Vos {TALKS} derniers échanges\n\n{list}"))
}

/// Efface la mémoire ou le journal, à la demande du joueur.
pub fn wipe(what: &str) -> Result<(), String> {
    let home = home().ok_or("Le dossier de Nova manque.")?;
    let files: &[&str] = match what {
        "memoire" => &[FACTS_FILE, TALKS_FILE],
        "journal" => &[JOURNAL_FILE],
        _ => return Err("Inconnu.".into()),
    };
    let _guard = WRITING.lock();
    for file in files {
        match fs::remove_file(home.join(file)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("Je n'ai pas pu effacer {file} : {e}")),
            _ => {}
        }
    }
    Ok(())
}

/// Ajoute une ligne au journal. Il garde les mille dernières.
pub fn log(line: &str) {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let Some(path) = journal() else { return };
    let _guard = WRITING.lock();
    // SAFETY: simple lecture de l'heure locale.
    let t = unsafe { GetLocalTime() };
    if COUNT.fetch_add(1, Ordering::Relaxed) % 100 == 0 {
        trim(&path);
    }
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{:02}/{:02} {:02}:{:02}:{:02} · {}", t.wDay, t.wMonth, t.wHour, t.wMinute, t.wSecond, one_line(line));
    }
}

fn trim(path: &Path) {
    let Ok(text) = fs::read_to_string(path) else { return };
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() > LINES {
        let _ = replace(path, &(lines[lines.len() - LINES..].join("\n") + "\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nova-memoire-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn cinquante_souvenirs_au_plus() {
        let dir = place("faits");
        for i in 0..FACTS {
            assert!(matches!(keep(&dir, &format!("souvenir {i}\nsuite")).unwrap(), Kept::Yes));
        }
        assert!(matches!(keep(&dir, "un de trop").unwrap(), Kept::Full));
        assert!(matches!(keep(&dir, "Souvenir 3 suite").unwrap(), Kept::Already));
        assert!(matches!(keep(&dir, &"a".repeat(200)).unwrap(), Kept::TooLong));
        assert_eq!((facts(&dir).len(), facts(&dir)[0].as_str()), (FACTS, "souvenir 0 suite"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cinquante_echanges_puis_le_plus_ancien_s_efface() {
        let dir = place("echanges");
        for i in 0..60 {
            save_talk(&dir, &format!("question {i}"), "réponse\nen deux lignes").unwrap();
        }
        let all = talks(&dir);
        assert_eq!((all.len(), all[0].0.as_str(), all[49].1.as_str()), (50, "question 10", "réponse en deux lignes"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn le_journal_garde_mille_lignes() {
        let dir = place("journal");
        let path = dir.join(JOURNAL_FILE);
        fs::write(&path, (0..1500).map(|i| format!("{i}\n")).collect::<String>()).unwrap();
        trim(&path);
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!((text.lines().count(), text.lines().next()), (1000, Some("500")));
        fs::remove_dir_all(dir).unwrap();
    }
}
