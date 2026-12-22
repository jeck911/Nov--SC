//! Le bouton pour parler : une touche, un bouton de souris ou un bouton de manette ou de HOTAS.
//! Il est seulement lu, même quand le jeu est au premier plan. Rien n'est bloqué ni simulé.

use std::{
    collections::HashMap,
    ffi::c_void,
    mem::size_of,
    sync::{Arc, Mutex},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Devices::HumanInterfaceDevice::{
            HidD_GetProductString, HidP_GetUsages, HidP_Input, HIDP_STATUS_SUCCESS, PHIDP_PREPARSED_DATA,
        },
        Foundation::{CloseHandle, HANDLE},
        Storage::FileSystem::{
            CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        },
        UI::{
            Input::{KeyboardAndMouse::*, *},
            WindowsAndMessaging::*,
        },
    },
};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Binding {
    Key { code: u16, name: String },
    Pad { device: String, button: u16, name: String },
}

type Learner = oneshot::Sender<Option<Binding>>;

#[derive(Default)]
struct Shared {
    bindings: Vec<Binding>,
    learner: Option<Learner>,
    changed: bool,
}

#[derive(Clone)]
pub struct Keys(Arc<Mutex<Shared>>);

impl Keys {
    pub fn new(hold: impl Fn(bool) + Send + 'static) -> Self {
        let shared = Arc::new(Mutex::new(Shared::default()));
        std::thread::spawn({
            let shared = shared.clone();
            move || watch(&shared, hold)
        });
        Self(shared)
    }

    /// N'importe lequel de ces boutons fait parler.
    pub fn bind(&self, bindings: Vec<Binding>) {
        let mut shared = self.0.lock().unwrap();
        shared.bindings = bindings;
        shared.changed = true;
    }

    /// Le prochain bouton appuyé. Échap annule.
    pub fn learn(&self) -> oneshot::Receiver<Option<Binding>> {
        let (tx, rx) = oneshot::channel();
        self.0.lock().unwrap().learner = Some(tx);
        rx
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Input {
    Key(u16),
    Pad(String, u16),
}

fn same(binding: &Binding, input: &Input) -> bool {
    match (binding, input) {
        (Binding::Key { code, .. }, Input::Key(k)) => code == k,
        (Binding::Pad { device, button, .. }, Input::Pad(d, b)) => device == d && button == b,
        _ => false,
    }
}

/// Clics gauche et droit exclus, ainsi que les codes qui ne sont pas de vraies touches.
fn usable(code: u16) -> bool {
    !matches!(code, 0..=3 | 7 | 0x0A..=0x0B | 0x0E..=0x12 | 0x15..=0x1A | 0x1C..=0x1F | 0xE5 | 0xE7 | 0xF0..=0xFF)
}

fn keyboard() -> Vec<Input> {
    // SAFETY: simple lecture de l'état des touches.
    let mut down: Vec<u16> =
        (0..=255).filter(|&c| usable(c) && unsafe { GetAsyncKeyState(c.into()) } < 0).collect();
    if down.contains(&VK_RMENU.0) {
        down.retain(|&c| c != VK_LCONTROL.0); // Alt Gr appuie aussi sur Ctrl gauche.
    }
    down.into_iter().map(Input::Key).collect()
}

fn describe(input: &Input) -> Binding {
    match input {
        Input::Key(code) => Binding::Key { code: *code, name: key_name(*code) },
        Input::Pad(device, button) => Binding::Pad {
            device: device.clone(),
            button: *button,
            name: format!("Bouton {button}, {}", product(device)),
        },
    }
}

fn key_name(code: u16) -> String {
    match code {
        4 => return "Bouton central de la souris".into(),
        5 => return "Bouton latéral 1 de la souris".into(),
        6 => return "Bouton latéral 2 de la souris".into(),
        0x7C..=0x87 => return format!("Touche F{}", code - 0x7C + 13),
        _ => {}
    }
    let mut name = [0u16; 64];
    // SAFETY: le tampon et sa taille sont corrects.
    let len = unsafe {
        let scan = MapVirtualKeyW(code.into(), MAPVK_VK_TO_VSC_EX);
        let extended = if scan & 0xFF00 == 0xE000 { 1 << 24 } else { 0 };
        GetKeyNameTextW((((scan & 0xFF) << 16) | extended) as i32, &mut name)
    };
    if len > 0 {
        format!("Touche {}", String::from_utf16_lossy(&name[..len as usize]))
    } else {
        format!("Touche n° {code}")
    }
}

fn product(path: &str) -> String {
    let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let mut name = [0u16; 127];
    // SAFETY: chemin terminé par zéro, ouverture sans droit de lecture ni d'écriture.
    let ok = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .is_ok_and(|file| {
            let ok = HidD_GetProductString(file, name.as_mut_ptr().cast(), 254);
            let _ = CloseHandle(file);
            ok
        })
    };
    let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    if ok && len > 0 {
        String::from_utf16_lossy(&name[..len]).trim().to_owned()
    } else {
        "manette".into()
    }
}

fn device_path(device: HANDLE) -> Option<String> {
    let mut path = [0u16; 512];
    let mut size = path.len() as u32;
    // SAFETY: le tampon et sa taille sont corrects.
    let len = unsafe {
        GetRawInputDeviceInfoW(Some(device), RIDI_DEVICENAME, Some(path.as_mut_ptr().cast()), &mut size)
    };
    (len != u32::MAX && len > 0)
        .then(|| String::from_utf16_lossy(&path[..len as usize]).trim_end_matches('\0').to_owned())
}

struct Pad {
    path: String,
    /// Description du format des messages, alignée sur 8 octets.
    format: Vec<u64>,
    down: Vec<u16>,
}

fn open_pad(device: HANDLE) -> Option<Pad> {
    let mut size = 0;
    // SAFETY: premier appel pour la taille, second avec un tampon de cette taille.
    unsafe {
        GetRawInputDeviceInfoW(Some(device), RIDI_PREPARSEDDATA, None, &mut size);
        let mut format = vec![0u64; (size as usize).div_ceil(8)];
        let len = GetRawInputDeviceInfoW(
            Some(device),
            RIDI_PREPARSEDDATA,
            Some(format.as_mut_ptr().cast()),
            &mut size,
        );
        (size > 0 && len != u32::MAX).then_some(())?;
        Some(Pad { path: device_path(device)?, format, down: Vec::new() })
    }
}

fn read_pad(message: HRAWINPUT, pads: &mut HashMap<isize, Pad>) {
    let header = size_of::<RAWINPUTHEADER>() as u32;
    let mut size = 0;
    // SAFETY: tailles données par Windows et revérifiées avant de lire les données de la manette.
    unsafe {
        GetRawInputData(message, RID_INPUT, None, &mut size, header);
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        let len = GetRawInputData(message, RID_INPUT, Some(buffer.as_mut_ptr().cast()), &mut size, header);
        if len == u32::MAX || (len as usize) < size_of::<RAWINPUTHEADER>() + 8 {
            return;
        }
        let base = buffer.as_mut_ptr().cast::<u8>();
        let head = &*base.cast::<RAWINPUTHEADER>();
        if head.dwType != RIM_TYPEHID.0 {
            return;
        }
        let id = head.hDevice.0 as isize;
        if !pads.contains_key(&id) {
            let Some(pad) = open_pad(head.hDevice) else { return };
            pads.insert(id, pad);
        }
        let Some(pad) = pads.get_mut(&id) else { return };
        let hid = base.add(size_of::<RAWINPUTHEADER>());
        let (report, count) = (hid.cast::<u32>().read() as usize, hid.cast::<u32>().add(1).read() as usize);
        let offset = size_of::<RAWINPUTHEADER>() + 8;
        if report == 0 || report.saturating_mul(count).saturating_add(offset) > len as usize {
            return;
        }
        for i in 0..count {
            let bytes = std::slice::from_raw_parts_mut(base.add(offset + i * report), report);
            let mut usages = [0u16; 256];
            let mut found = usages.len() as u32;
            let status = HidP_GetUsages(
                HidP_Input,
                9, // Page « boutons »
                None,
                usages.as_mut_ptr(),
                &mut found,
                PHIDP_PREPARSED_DATA(pad.format.as_ptr() as isize),
                bytes,
            );
            if status == HIDP_STATUS_SUCCESS {
                pad.down = usages[..found as usize].to_vec();
            }
        }
    }
}

fn watch(shared: &Mutex<Shared>, hold: impl Fn(bool)) {
    // SAFETY: fenêtre invisible de ce fil, qui reçoit les messages des manettes.
    unsafe {
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0), w!("STATIC"), None, WINDOW_STYLE(0), 0, 0, 0, 0,
            Some(HWND_MESSAGE), None, None, None::<*const c_void>,
        );
        if let Ok(window) = window {
            // Joystick, manette, manette à axes multiples.
            let wanted = [4, 5, 8].map(|usage| RAWINPUTDEVICE {
                usUsagePage: 1,
                usUsage: usage,
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: window,
            });
            let _ = RegisterRawInputDevices(&wanted, size_of::<RAWINPUTDEVICE>() as u32);
        }
    }
    let mut pads = HashMap::new();
    let mut held = false;
    // Déjà enfoncé au moment du choix : il faut d'abord relâcher.
    let mut ignored: Vec<Input> = Vec::new();
    let mut learning = false;
    loop {
        // SAFETY: boucle de messages habituelle.
        unsafe {
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_INPUT {
                    read_pad(HRAWINPUT(message.lParam.0 as *mut c_void), &mut pads);
                }
                DispatchMessageW(&message);
            }
        }
        // Une manette débranchée ne doit pas rester « appuyée ».
        pads.retain(|&id, pad| pad.down.is_empty() || device_path(HANDLE(id as *mut c_void)).is_some());
        let mut down = keyboard();
        for pad in pads.values() {
            down.extend(pad.down.iter().map(|&b| Input::Pad(pad.path.clone(), b)));
        }

        let mut state = shared.lock().unwrap();
        if state.learner.is_some() && !learning {
            learning = true;
            ignored = down.clone();
        }
        ignored.retain(|i| down.contains(i));
        let fresh = down.iter().find(|i| !ignored.contains(i));
        if learning {
            if state.learner.as_ref().is_none_or(|l| l.is_closed()) {
                state.learner = None;
                learning = false;
            } else if let Some(input) = fresh {
                let choice = (*input != Input::Key(VK_ESCAPE.0)).then(|| describe(input));
                if let Some(learner) = state.learner.take() {
                    let _ = learner.send(choice);
                }
                learning = false;
                ignored = down.clone();
            }
        }
        if std::mem::take(&mut state.changed) {
            ignored = down.clone();
        }
        let now = !learning
            && state.bindings.iter().any(|b| down.iter().any(|i| same(b, i) && !ignored.contains(i)));
        drop(state);
        if now != held {
            held = now;
            hold(held);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_clics_de_souris_ordinaires_ne_sont_pas_des_raccourcis() {
        assert!(!usable(1) && !usable(2));
        assert!(usable(4) && usable(5) && usable(6) && usable(VK_F13.0) && usable(VK_CAPITAL.0));
    }

    #[test]
    fn un_bouton_de_hotas_est_lie_a_son_appareil() {
        let stick = Binding::Pad { device: "a".into(), button: 40, name: String::new() };
        assert!(same(&stick, &Input::Pad("a".into(), 40)));
        assert!(!same(&stick, &Input::Pad("b".into(), 40)));
        assert!(!same(&stick, &Input::Key(40)));
        let text = serde_json::to_string(&stick).unwrap();
        assert_eq!(serde_json::from_str::<Binding>(&text).unwrap(), stick);
    }

    #[test]
    fn les_touches_ont_un_nom() {
        assert!(key_name(VK_F9.0).contains("F9"));
    }
}
