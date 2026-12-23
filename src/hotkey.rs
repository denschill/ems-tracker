use eframe::egui::{Event, Key};
use std::{
    fs,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::Duration,
};
use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    mods: u32,
    key: u32,
}
impl Default for Binding {
    fn default() -> Self {
        Self {
            mods: MOD_CONTROL | MOD_SHIFT,
            key: VK_F10 as u32,
        }
    }
}
impl Binding {
    fn key_name(self) -> Option<String> {
        Some(match self.key {
            0x70..=0x87 => format!("F{}", self.key - 0x6f),
            0x41..=0x5a | 0x30..=0x39 if self.mods != 0 => (self.key as u8 as char).to_string(),
            0x2d => "Insert".into(),
            0x2e => "Delete".into(),
            0x24 => "Home".into(),
            0x23 => "End".into(),
            0x21 => "Page Up".into(),
            0x22 => "Page Down".into(),
            _ => return None,
        })
    }
    fn valid(self) -> bool {
        self.mods & !7 == 0
            && self.key_name().is_some()
            && !matches!((self.mods, self.key), (1, 0x73) | (3, 0x2e))
    }
    pub fn label(self) -> String {
        let mut label = String::new();
        for (m, t) in [
            (MOD_CONTROL, "Ctrl + "),
            (MOD_SHIFT, "Shift + "),
            (MOD_ALT, "Alt + "),
        ] {
            if self.mods & m != 0 {
                label.push_str(t)
            }
        }
        label + &self.key_name().unwrap_or_default()
    }
    pub fn load(home: &Path) -> Self {
        let Ok(s) = fs::read_to_string(home.join("hotkey.cfg")) else {
            return Self::default();
        };
        let Some((m, k)) = s.trim().split_once(' ') else {
            return Self::default();
        };
        let b = Self {
            mods: m.parse().unwrap_or(99),
            key: k.parse().unwrap_or(0),
        };
        if b.valid() {
            b
        } else {
            Self::default()
        }
    }
    pub fn save(self, home: &Path) -> std::io::Result<()> {
        fs::write(
            home.join("hotkey.cfg"),
            format!("{} {}", self.mods, self.key),
        )
    }
    pub fn capture(e: &Event) -> Option<Result<Option<Self>, &'static str>> {
        let Event::Key {
            key,
            physical_key,
            pressed: true,
            repeat: false,
            modifiers,
            ..
        } = e
        else {
            return None;
        };
        let key = physical_key.unwrap_or(*key);
        if key == Key::Escape {
            return Some(Ok(None));
        }
        let mods = (modifiers.ctrl as u32) * MOD_CONTROL
            | (modifiers.shift as u32) * MOD_SHIFT
            | (modifiers.alt as u32) * MOD_ALT;
        let code = match key {
            Key::Home => 0x24,
            Key::End => 0x23,
            Key::PageUp => 0x21,
            Key::PageDown => 0x22,
            Key::Insert => 0x2d,
            Key::Delete => 0x2e,
            k if k >= Key::F1 && k <= Key::F24 => 0x6f + k.name()[1..].parse::<u32>().unwrap_or(0),
            k if k.name().len() == 1 => k.name().as_bytes()[0] as u32,
            _ => 0,
        };
        let b = Self { mods, key: code };
        Some(if b.valid() {
            Ok(Some(b))
        } else {
            Err("Выберите другую клавишу. Для букв и цифр добавьте Ctrl, Alt или Shift.")
        })
    }
    pub fn listen(self) -> Result<Listener, String> {
        self.listen_for_shift(None)
    }
    pub fn listen_for_shift(
        self,
        wake: Option<(Arc<AtomicBool>, eframe::egui::Context)>,
    ) -> Result<Listener, String> {
        let trigger = Arc::new(AtomicBool::new(false));
        let signal = trigger.clone();
        let (ready, started) = mpsc::sync_channel(1);
        let (cancel, rx) = mpsc::channel::<()>();
        let worker = thread::spawn(move || unsafe {
            let hwnd = std::ptr::null_mut();
            if RegisterHotKey(hwnd, 1, self.mods | MOD_NOREPEAT, self.key) == 0 {
                let _ = ready.send(false);
                return;
            }
            let _ = ready.send(true);
            let mut msg = std::mem::zeroed();
            while let Err(mpsc::RecvTimeoutError::Timeout) =
                rx.recv_timeout(Duration::from_millis(20))
            {
                if PeekMessageW(&mut msg, hwnd, WM_HOTKEY, WM_HOTKEY, PM_REMOVE) != 0 {
                    signal.store(true, Ordering::Release);
                    if let Some((flag, ctx)) = &wake {
                        flag.store(true, Ordering::Release);
                        ctx.request_repaint();
                    }
                    break;
                }
            }
            UnregisterHotKey(hwnd, 1);
        });
        if started.recv() != Ok(true) {
            return Err(format!(
                "{} занято или недоступно. Выберите другое сочетание в настройках.",
                self.label()
            ));
        }
        Ok(Listener {
            trigger,
            cancel,
            worker: Some(worker),
        })
    }
}
pub struct Listener {
    trigger: Arc<AtomicBool>,
    cancel: mpsc::Sender<()>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Listener {
    pub fn pressed(&self) -> bool {
        self.trigger.swap(false, Ordering::AcqRel)
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.cancel.send(());
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn binding() {
        let dir = std::env::temp_dir().join(format!("ems-keys-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(Binding::default().label(), "Ctrl + Shift + F10");
        let b = Binding {
            mods: MOD_ALT | MOD_CONTROL,
            key: 0x78,
        };
        assert_eq!(b.label(), "Ctrl + Alt + F9");
        b.save(&dir).unwrap();
        assert_eq!(Binding::load(&dir), b);
        fs::write(dir.join("hotkey.cfg"), "0 0").unwrap();
        assert_eq!(Binding::load(&dir), Binding::default());
        fs::remove_file(dir.join("hotkey.cfg")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn register_release() {
        let b = Binding { mods: 7, key: 0x86 };
        let first = b.listen().unwrap();
        assert!(b.listen().is_err());
        drop(first);
        assert!(b.listen().is_ok())
    }
}
#[cfg(test)]
mod input_tests {
    use super::*;
    #[test]
    fn record_key() {
        let event = |key, mods| Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: mods,
        };
        let mods = eframe::egui::Modifiers::CTRL | eframe::egui::Modifiers::SHIFT;
        assert_eq!(
            Binding::capture(&event(Key::F10, mods)),
            Some(Ok(Some(Binding::default())))
        );
        assert_eq!(Binding::capture(&event(Key::Escape, mods)), Some(Ok(None)));
        assert_eq!(
            Binding::capture(&event(Key::G, mods))
                .unwrap()
                .unwrap()
                .unwrap()
                .label(),
            "Ctrl + Shift + G"
        );
        assert!(Binding::capture(&event(Key::G, Default::default()))
            .unwrap()
            .is_err());
    }
}
