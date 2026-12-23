//! Reconnaissance vocale de Windows, en français et sur une liste fermée de phrases : le son
//! est analysé sur ce PC et n'est pas enregistré. Le micro n'est ouvert que pendant l'appui.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use copilot_core::{commands::{self, Kind, COMMANDS}, trade};
use windows::{
    core::{Result, HSTRING},
    Foundation::{TimeSpan, TypedEventHandler},
    Globalization::Language,
    Media::SpeechRecognition::*,
    Storage::StorageFile,
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::{
            eCapture, eConsole, Endpoints::IAudioMeterInformation, IAudioCaptureClient, IAudioClient,
            IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT,
            AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
            AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX, WAVE_FORMAT_PCM,
        },
        System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ},
    },
};

/// L'étiquette des phrases sur les prix et la soute.
pub const PRICES: &str = "commerce";

#[derive(Debug)]
pub struct Heard {
    pub id: String,
    pub text: String,
}

pub enum Ear {
    /// Bouton appuyé : le micro s'ouvre.
    Opening,
    /// Tu peux parler.
    Ready,
    /// Niveau du micro, de 0 à 1.
    Level(f32),
    Heard(Heard),
    /// Bouton relâché. Le texte explique pourquoi rien n'a été entendu.
    Closed(Option<String>),
    /// Autre chose qu'une phrase sûre : le son (WAV, en mémoire) et la phrase la plus proche.
    Speech(Vec<u8>, Option<Heard>, Instant),
}

type Notify = Arc<dyn Fn(Ear) + Send + Sync>;
type Guess = Arc<Mutex<Option<Heard>>>;

pub struct Mic(Sender<bool>);

impl Mic {
    /// `whisper` dit si l'écoute fine est allumée : elle peut alors remplacer celle de Windows.
    pub fn new(whisper: fn() -> bool, notify: impl Fn(Ear) + Send + Sync + 'static) -> Self {
        let (tx, rx) = channel();
        std::thread::spawn(move || run(rx, whisper, Arc::new(notify)));
        Self(tx)
    }

    pub fn hold(&self, down: bool) {
        let _ = self.0.send(down);
    }
}

const HOUR: i64 = 36_000_000_000;
/// On garde la fin du dernier mot si le bouton est relâché un peu tôt.
const TAIL: Duration = Duration::from_millis(300);
const SHORT: Duration = Duration::from_millis(500);
/// Dire seulement « Trix » ne prend pas plus longtemps.
const NAME_ONLY: Duration = Duration::from_secs(2);
const SILENCE: f32 = 0.004;

/// Pourquoi l'écoute de Windows n'a pas démarré.
enum Trouble {
    Windows(windows::core::Error),
    /// Windows a répondu, mais n'a pas pu préparer la liste des phrases.
    Grammar(SpeechRecognitionResultStatus),
}

impl From<windows::core::Error> for Trouble {
    fn from(e: windows::core::Error) -> Self {
        Self::Windows(e)
    }
}

/// Attentes entre deux essais, en millisecondes.
const RETRIES: [u64; 4] = [0, 150, 400, 900];

/// Deux écoutes ouvertes en même temps se gênent : on ferme l'ancienne avant d'en ouvrir une autre.
fn close(ear: Option<SpeechRecognizer>) {
    if let Some(ear) = ear {
        let _ = ear.Close();
    }
}

fn run(rx: Receiver<bool>, whisper: fn() -> bool, notify: Notify) {
    // SAFETY: initialisation COM de ce fil, qui ne sert qu'au micro.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let understood = Arc::new(AtomicBool::new(false));
    let ended = Arc::new(AtomicBool::new(false));
    let guess: Guess = Guess::default();
    let mut ear = open(whisper, &notify, &understood, &ended, &guess).ok();
    let mut device = device_id();
    let mut again = false;
    loop {
        if !std::mem::take(&mut again) {
            match rx.recv() {
                Ok(true) => {}
                Ok(false) => continue,
                Err(_) => return,
            }
        }
        notify(Ear::Opening);
        understood.store(false, Ordering::SeqCst);
        ended.store(false, Ordering::SeqCst);
        guess.lock().unwrap().take();
        // Un autre micro a été choisi dans Windows : l'ancienne écoute ne vaut plus rien.
        let current = device_id();
        if current != device {
            close(ear.take());
            device = current;
        }
        let mut recorder = Recorder::start().ok();
        let backup = whisper() && recorder.is_some();
        let mut trouble = None;
        if ear.as_ref().is_none_or(|r| start(r).is_err()) {
            // Avec l'écoute fine, un seul nouvel essai suffit : elle prend le relais.
            for pause in &RETRIES[..if backup { 1 } else { RETRIES.len() }] {
                close(ear.take());
                std::thread::sleep(Duration::from_millis(*pause));
                match open(whisper, &notify, &understood, &ended, &guess).and_then(|r| {
                    let started = start(&r);
                    ear = Some(r);
                    Ok(started?)
                }) {
                    Ok(()) => {
                        trouble = None;
                        break;
                    }
                    Err(e) => trouble = Some(e),
                }
            }
        }
        if let Some(e) = &trouble {
            close(ear.take());
            if !backup {
                notify(Ear::Closed(Some(explain(e))));
                continue;
            }
        }
        let recognizer = ear.as_ref();
        if recognizer.is_none() {
            ended.store(true, Ordering::SeqCst);
        }
        let (meter, name) = meter().map_or((None, String::new()), |(m, n)| (Some(m), n));
        notify(Ear::Ready);

        let since = Instant::now();
        let mut peak = 0f32;
        let mut release = None;
        while release.is_none_or(|t: Instant| t.elapsed() < TAIL) {
            // SAFETY: interface COM valide, créée sur ce fil.
            let level = meter.as_ref().and_then(|m| unsafe { m.GetPeakValue() }.ok()).unwrap_or(0.);
            peak = peak.max(level);
            notify(Ear::Level(level));
            if let Some(r) = &mut recorder {
                r.read();
            }
            if let Some(recognizer) = recognizer.filter(|_| release.is_none()) {
                if ended.swap(false, Ordering::SeqCst) {
                    let _ = start(recognizer); // Windows a coupé l'écoute pendant l'appui.
                }
            }
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(false) => release = release.or(Some(Instant::now())),
                Ok(true) => release = None,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        let released = Instant::now();
        let held = since.elapsed() - TAIL;
        let sound = recorder.map(Recorder::finish);
        // Déjà compris, ou aucun son : il n'y a plus rien à analyser.
        let nothing_left = understood.load(Ordering::SeqCst) || (meter.is_some() && peak < SILENCE);
        if let Some(recognizer) = recognizer.filter(|_| !ended.load(Ordering::SeqCst)) {
            // L'écoute fine vérifiera : inutile d'attendre longtemps l'avis de Windows.
            let patience = Duration::from_millis(if backup { 350 } else { 1500 });
            let finished = !nothing_left && stop(recognizer, &rx, &understood, &guess, &mut again, patience);
            if !finished {
                let _ = recognizer.ContinuousRecognitionSession().and_then(|s| s.CancelAsync());
            }
            let since = Instant::now();
            while !ended.load(Ordering::SeqCst) && since.elapsed() < Duration::from_millis(500) {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        // Son nom, puis une suite que Windows n'a pas reconnue : répondre « Oui ? » ferait croire que tout va bien.
        let candidate = guess.lock().unwrap().take().filter(|g| !only_name(g) || held < NAME_ONLY);
        let quiet = meter.is_some() && peak < SILENCE;
        if understood.load(Ordering::SeqCst) {
            notify(Ear::Closed(None));
        } else if held < SHORT && candidate.is_none() {
            notify(Ear::Closed(Some("Garde le bouton appuyé pendant que tu parles.".into())));
        } else if quiet {
            notify(Ear::Closed(Some(format!("Je n'entends aucun son. Micro utilisé : {name}."))));
        } else {
            notify(Ear::Closed(None));
            notify(Ear::Speech(sound.unwrap_or_default(), candidate, released));
        }
        if !ended.load(Ordering::SeqCst) {
            close(ear.take()); // Écoute bloquée : on repart de zéro.
            ear = open(whisper, &notify, &understood, &ended, &guess).ok();
        }
    }
}

fn explain(trouble: &Trouble) -> String {
    use SpeechRecognitionResultStatus as S;
    if microphone().is_err() {
        return "Windows ne trouve aucun micro. Branche-le, ou choisis-le dans Paramètres > Système > Son.".into();
    }
    let detail = match trouble {
        Trouble::Windows(e) => match e.code().0 as u32 {
            0x8007_0005 => return "Windows bloque le micro. Autorise-le dans Paramètres > Confidentialité > Microphone.".into(),
            0x8004_5509 => return "Active la reconnaissance vocale dans Paramètres > Confidentialité > Voix.".into(),
            code => format!("0x{code:08X}"),
        },
        Trouble::Grammar(S::MicrophoneUnavailable) => return "Ton micro est déjà pris par un autre programme. Ferme-le, puis réessaie.".into(),
        Trouble::Grammar(status) => format!("état {}", status.0),
    };
    format!("L'écoute de Windows ne répond pas, ton micro n'y est pour rien ({detail}). Réessaie, ou allume Discussion : j'écouterai sans elle.")
}

fn start(recognizer: &SpeechRecognizer) -> Result<()> {
    recognizer.ContinuousRecognitionSession()?.StartAsync()?.get()
}

fn only_name(heard: &Heard) -> bool {
    commands::find(&heard.id).is_some_and(|c| c.kind == Kind::Wake)
}

/// Laisse Windows finir l'analyse. Renvoie « vrai » si elle s'est terminée d'elle-même.
fn stop(recognizer: &SpeechRecognizer, rx: &Receiver<bool>, understood: &AtomicBool, guess: &Guess, again: &mut bool, patience: Duration) -> bool {
    let Ok(stopping) = recognizer.ContinuousRecognitionSession().and_then(|s| s.StopAsync()) else {
        return false;
    };
    let since = Instant::now();
    while since.elapsed() < patience && !understood.load(Ordering::SeqCst) && guess.lock().unwrap().as_ref().is_none_or(only_name) {
        if stopping.Status().is_ok_and(|s| s != windows_future::AsyncStatus::Started) {
            // Le résultat peut arriver juste après l'arrêt.
            std::thread::sleep(Duration::from_millis(100));
            return true;
        }
        // Un nouvel appui passe avant la fin de l'analyse.
        match rx.recv_timeout(Duration::from_millis(10)) {
            Ok(down) => *again = down,
            Err(_) if *again => return false,
            Err(_) => {}
        }
    }
    false
}

/// Le micro par défaut de Windows, celui que la reconnaissance utilise.
fn meter() -> Result<(IAudioMeterInformation, String)> {
    // SAFETY: appels COM simples, sur un fil initialisé.
    unsafe {
        let device = microphone()?;
        let name = device.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?.to_string();
        Ok((device.Activate(CLSCTX_ALL, None)?, name))
    }
}

/// Le micro choisi dans Windows, pour voir s'il a changé.
fn device_id() -> Option<String> {
    // SAFETY: Windows alloue ce texte, rendu juste après la copie.
    unsafe {
        let id = microphone().ok()?.GetId().ok()?;
        let text = id.to_string().ok();
        CoTaskMemFree(Some(id.0 as *const _));
        text
    }
}

fn microphone() -> Result<IMMDevice> {
    // SAFETY: appels COM simples, sur un fil initialisé.
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        all.GetDefaultAudioEndpoint(eCapture, eConsole)
    }
}

const RATE: u32 = 16_000;
const LONGEST: usize = RATE as usize * 60;

/// Le son de l'appui en cours, gardé en mémoire seulement.
struct Recorder {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    samples: Vec<i16>,
}

impl Recorder {
    fn start() -> Result<Self> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        // SAFETY: format valide pendant l'appel ; Windows convertit vers 16 kHz mono.
        unsafe {
            let client: IAudioClient = microphone()?.Activate(CLSCTX_ALL, None)?;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                10_000_000, // Une seconde de marge.
                0,
                &format,
                None,
            )?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self { client, capture, samples: Vec::new() })
        }
    }

    fn read(&mut self) {
        // SAFETY: Windows donne un tampon de `frames` échantillons, rendu juste après la copie.
        unsafe {
            while self.capture.GetNextPacketSize().is_ok_and(|n| n > 0) {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                if self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None).is_err() {
                    return;
                }
                let count = (frames as usize).min(LONGEST - self.samples.len());
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    self.samples.resize(self.samples.len() + count, 0);
                } else {
                    self.samples.extend_from_slice(std::slice::from_raw_parts(data.cast::<i16>(), count));
                }
                if self.capture.ReleaseBuffer(frames).is_err() {
                    return;
                }
            }
        }
    }

    fn finish(mut self) -> Vec<u8> {
        self.read();
        // SAFETY: client valide.
        let _ = unsafe { self.client.Stop() };
        wav(&self.samples)
    }
}

pub fn wav(samples: &[i16]) -> Vec<u8> {
    wav_at(samples, RATE)
}

pub fn wav_at(samples: &[i16], rate: u32) -> Vec<u8> {
    let size = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + size as usize);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

/// Windows ne lit une grammaire que dans un fichier.
fn prices() -> Result<SpeechRecognitionGrammarFileConstraint> {
    let folder = crate::memory::home().map_or_else(std::env::temp_dir, |h| h.to_path_buf());
    let path = folder.join("ecoute-commerce.grxml");
    let _ = std::fs::write(&path, trade::grammar());
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_path()))?.get()?;
    SpeechRecognitionGrammarFileConstraint::CreateWithTag(&file, &HSTRING::from(PRICES))
}

fn open(whisper: fn() -> bool, notify: &Notify, understood: &Arc<AtomicBool>, ended: &Arc<AtomicBool>, guess: &Guess) -> std::result::Result<SpeechRecognizer, Trouble> {
    let recognizer = SpeechRecognizer::Create(&Language::CreateLanguage(&HSTRING::from("fr-FR"))?)?;
    for command in COMMANDS {
        // « Trix » est facultatif : le bouton suffit à montrer que tu lui parles.
        let phrases: Vec<HSTRING> = commands::ways(command)
            .iter()
            .flat_map(|p| match command.kind {
                Kind::Wake => vec![HSTRING::from(p)],
                _ => vec![HSTRING::from(p), HSTRING::from(format!("Trix {p}"))],
            })
            .collect();
        let list = windows_collections::IIterable::<HSTRING>::from(phrases);
        let constraint = SpeechRecognitionListConstraint::CreateWithTag(&list, &HSTRING::from(command.id))?;
        recognizer.Constraints()?.Append(&constraint)?;
    }
    // Les marchandises, pour demander un prix sans Whisper.
    match prices() {
        Ok(constraint) => recognizer.Constraints()?.Append(&constraint)?,
        // Les ordres du vaisseau marchent quand même.
        Err(e) => crate::memory::trace(&format!("Écoute des prix par Windows impossible : {e}")),
    }
    let status = recognizer.CompileConstraintsAsync()?.get()?.Status()?;
    if status != SpeechRecognitionResultStatus::Success {
        close(Some(recognizer));
        return Err(Trouble::Grammar(status));
    }
    recognizer.Timeouts()?.SetInitialSilenceTimeout(TimeSpan { Duration: HOUR })?;
    let session = recognizer.ContinuousRecognitionSession()?;
    session.SetAutoStopSilenceTimeout(TimeSpan { Duration: HOUR })?;
    let ended = ended.clone();
    session.Completed(&TypedEventHandler::new(move |_, _| {
        ended.store(true, Ordering::SeqCst);
        Ok(())
    }))?;
    let (notify, understood, guess) = (notify.clone(), understood.clone(), guess.clone());
    session.ResultGenerated(&TypedEventHandler::new(
        move |_, args: windows::core::Ref<SpeechContinuousRecognitionResultGeneratedEventArgs>| {
            if let Some(args) = args.as_ref() {
                let result = args.Result()?;
                let confidence = result.Confidence()?;
                let sure = confidence == SpeechRecognitionConfidence::High;
                if sure || confidence == SpeechRecognitionConfidence::Medium {
                    let heard = Heard {
                        id: result.Constraint()?.Tag()?.to_string(),
                        text: result.Text()?.to_string(),
                    };
                    if only_name(&heard) {
                        // « Trix… ajoute 15 SCU » : après une pause, la suite arrive à part. On l'attend.
                        guess.lock().unwrap().get_or_insert(heard);
                    } else if sure && !(heard.id == PRICES && whisper()) {
                        // Un nom et un nombre s'entendent mal : si Whisper est là, il vérifie d'abord.
                        understood.store(true, Ordering::SeqCst);
                        notify(Ear::Heard(heard));
                    } else {
                        *guess.lock().unwrap() = Some(heard); // À vérifier avec Whisper.
                    }
                }
            }
            Ok(())
        },
    ))?;
    Ok(recognizer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn son_nom_seul_n_arrete_pas_l_ecoute() {
        let wake = COMMANDS.iter().find(|c| c.kind == Kind::Wake).unwrap().id;
        assert!(only_name(&Heard { id: wake.into(), text: "Trix".into() }));
        assert!(!only_name(&Heard { id: PRICES.into(), text: "Trix ajoute quinze S C U de Savrilium".into() }));
        assert!(!only_name(&Heard { id: "gear_down".into(), text: "Trix sors le train".into() }));
    }

    /// Prépare la liste des phrases, sans ouvrir le micro : cargo test --release liste_de_phrases -- --ignored --nocapture
    #[test]
    #[ignore]
    fn liste_de_phrases() {
        let start = Instant::now();
        let ready = open(|| false, &(Arc::new(|_| {}) as Notify), &Arc::default(), &Arc::default(), &Guess::default());
        println!("prêtes en {:?} ; grammaire des prix : {}", start.elapsed(), prices().is_ok());
        println!("fichier : {}", std::env::temp_dir().join("ecoute-commerce.grxml").display());
        close(Some(ready.unwrap_or_else(|_| panic!("la liste est refusée"))));
    }

    /// Ouvre le vrai micro par courts instants, sans rien enregistrer : cargo test --release --bin Copilot ecoute_repetee -- --ignored --nocapture
    #[test]
    #[ignore]
    fn ecoute_repetee() {
        let (tx, rx) = channel();
        let mic = Mic::new(|| false, move |ear| match ear {
            Ear::Ready => drop(tx.send(Ok(()))),
            Ear::Closed(Some(problem)) if !problem.starts_with("Garde") && !problem.starts_with("Je n'entends") => drop(tx.send(Err(problem))),
            _ => {}
        });
        let mut slowest = Duration::ZERO;
        for i in 0..25 {
            let start = Instant::now();
            mic.hold(true);
            let answer = rx.recv_timeout(Duration::from_secs(20)).unwrap_or_else(|_| panic!("essai {i} : aucune réponse"));
            assert!(answer.is_ok(), "essai {i} : {answer:?}");
            slowest = slowest.max(start.elapsed());
            std::thread::sleep(Duration::from_millis(60));
            mic.hold(false);
            std::thread::sleep(TAIL + Duration::from_millis([30, 150, 700][i % 3]));
        }
        println!("25 écoutes ouvertes, la plus lente en {slowest:?}");
    }
}
