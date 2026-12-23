//! Les moteurs fournis avec Trix : l'IA (llama.cpp), l'écoute (whisper.cpp) et la voix (voir `tts.rs`).
//! Trix les lance sans fenêtre, sur ce PC seulement, et Windows les arrête avec elle.

use std::{
    fs,
    net::TcpListener,
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use windows::Win32::{
    Foundation::HANDLE,
    System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    },
    System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
};

use crate::memory;

const NO_WINDOW: u32 = 0x0800_0000;
const PATIENCE: Duration = Duration::from_secs(90);

/// Un dossier de « moteurs », à côté du programme ou un peu plus haut pendant le développement.
pub fn folder(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let depth = if cfg!(test) { 8 } else { 4 };
    exe.ancestors().skip(1).take(depth).map(|p| p.join("moteurs").join(name)).find(|p| p.is_dir())
}

/// La mémoire libre du PC, en octets.
pub fn free_memory() -> u64 {
    let mut state = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    match unsafe { GlobalMemoryStatusEx(&mut state) } {
        Ok(()) => state.ullAvailPhys,
        Err(_) => u64::MAX,
    }
}

/// La moitié des cœurs au plus : le jeu garde le reste.
pub fn threads() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get() / 2).clamp(2, 8)
}

pub struct Motor {
    folder: &'static str,
    program: &'static str,
    model: &'static str,
    options: fn() -> &'static [&'static str],
    running: Mutex<Option<(Child, u16)>>,
}

pub static MIND: Motor = Motor {
    folder: "ia",
    program: "llama-server.exe",
    model: "gguf",
    options: mind_options,
    running: Mutex::new(None),
};
pub static EARS: Motor = Motor {
    folder: "ecoute",
    program: "whisper-server.exe",
    model: "bin",
    options: || &["--language", "fr"],
    running: Mutex::new(None),
};

/// Assez de mémoire libre pour la version rapide de l'IA (3,4 Go), l'écoute, et une marge pour le jeu.
const ROOMY: u64 = 6_000_000_000;

/// L'IA travaille sur le processeur : en jeu, la carte graphique est déjà pleine, et l'IA y attendait son tour 10 à 25 secondes.
/// Sans réserve d'anciennes conversations (8 Go possibles).
fn mind_options() -> &'static [&'static str] {
    if free_memory() >= ROOMY {
        &["--ctx-size", "4096", "--parallel", "1", "--no-webui", "--cache-ram", "0", "--device", "none", "--gpu-layers", "0", "--load-mode", "none"]
    } else {
        // Un peu plus lente, mais 0,9 Go seulement lui est réservé : Windows peut reprendre le reste pour le jeu.
        &["--ctx-size", "4096", "--parallel", "1", "--no-webui", "--cache-ram", "0", "--device", "none", "--gpu-layers", "0", "--load-mode", "mmap", "--no-repack"]
    }
}

impl Motor {
    #[cfg(test)]
    pub fn running(&self) -> bool {
        self.running.lock().unwrap().is_some()
    }

    /// Vivant ou tombé ; « None » s'il n'a pas encore démarré ou s'il charge. N'attend jamais.
    pub fn alive(&self) -> Option<bool> {
        let mut running = self.running.try_lock().ok()?;
        running.as_mut().map(|(child, _)| matches!(child.try_wait(), Ok(None)))
    }

    /// Arrête le moteur et rend sa mémoire.
    pub fn stop(&self) {
        if let Some((mut child, _)) = self.running.lock().ok().and_then(|mut r| r.take()) {
            memory::trace(&format!("Moteur {} : arrêté", self.program));
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// L'adresse du moteur, démarré si besoin. Bloquant pendant le chargement.
    pub fn address(&self) -> Result<String, String> {
        let mut running = self.running.lock().map_err(|e| e.to_string())?;
        if let Some((child, port)) = running.as_mut() {
            if matches!(child.try_wait(), Ok(None)) {
                return Ok(format!("http://127.0.0.1:{port}"));
            }
            memory::trace(&format!("Moteur {} : il s'était arrêté tout seul, je le relance", self.program));
        }
        *running = None;
        let (child, port) = self.start()?;
        *running = Some((child, port));
        Ok(format!("http://127.0.0.1:{port}"))
    }

    fn start(&self) -> Result<(Child, u16), String> {
        let folder = folder(self.folder).ok_or_else(|| format!("Le dossier « moteurs/{} » manque.", self.folder))?;
        let model = fs::read_dir(&folder)
            .map_err(|e| e.to_string())?
            .filter_map(|f| Some(f.ok()?.path()))
            .find(|p| p.extension().is_some_and(|x| x == self.model))
            .ok_or_else(|| format!("Le modèle manque dans « moteurs/{} ».", self.folder))?;
        let mut command = Command::new(folder.join(self.program));
        command
            .current_dir(&folder)
            .arg("--model").arg(model)
            .args(["--threads", &threads().to_string()])
            .args((self.options)())
            .env("LLAMA_API_KEY", secret());
        launch(command, self.program)
    }
}

/// Lance un moteur sans fenêtre, sur un port libre de ce PC, et attend qu'il réponde.
pub fn launch(command: Command, name: &str) -> Result<(Child, u16), String> {
    let (start, before) = (Instant::now(), free_memory());
    let done = run(command, name);
    let result = match &done {
        Ok(_) => "prêt",
        Err(e) => e,
    };
    memory::trace(&format!("Moteur {name} : {result}, en {:.1} s · mémoire libre {:.1} Go avant, {:.1} Go après", start.elapsed().as_secs_f32(), before as f64 / 1e9, free_memory() as f64 / 1e9));
    done
}

fn run(mut command: Command, name: &str) -> Result<(Child, u16), String> {
    let port = TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| e.to_string())?.port();
    let mut child = command
        .args(["--host", "127.0.0.1", "--port", &port.to_string()])
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .creation_flags(NO_WINDOW)
        .spawn()
        .map_err(|e| format!("{name} : {e}"))?;
    leash(&child);
    let ping: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(2))).build().into();
    let start = Instant::now();
    while ping.get(format!("http://127.0.0.1:{port}/health")).call().is_err() {
        if !matches!(child.try_wait(), Ok(None)) || start.elapsed() > PATIENCE {
            let _ = child.kill();
            return Err(format!("{name} n'a pas démarré."));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok((child, port))
}

/// Un mot de passe tiré à chaque lancement : une page web ne peut pas utiliser l'IA à l'insu du joueur.
pub fn secret() -> &'static str {
    static SECRET: OnceLock<String> = OnceLock::new();
    SECRET.get_or_init(|| {
        use std::hash::{BuildHasher, RandomState};
        (0..4).map(|i| format!("{:016x}", RandomState::new().hash_one(i))).collect()
    })
}

/// Attache le moteur à Trix : même si elle plante, Windows l'arrête.
fn leash(child: &Child) {
    static JOB: OnceLock<Option<usize>> = OnceLock::new();
    let job = JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(None, None).ok()?;
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, &limits as *const _ as _, size_of_val(&limits) as u32).ok()?;
        Some(job.0 as usize)
    });
    if let Some(job) = job {
        unsafe {
            let _ = AssignProcessToJobObject(HANDLE(*job as _), HANDLE(child.as_raw_handle()));
        }
    }
}
