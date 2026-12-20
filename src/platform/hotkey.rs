use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

pub struct HotkeyController {
    manager: GlobalHotKeyManager,
    registered: Option<HotKey>,
}

impl HotkeyController {
    pub fn new(combo: &str) -> Result<Self, String> {
        let manager = GlobalHotKeyManager::new().map_err(|e| format!("Ошибка hotkeys: {e}"))?;
        let mut ctrl = Self {
            manager,
            registered: None,
        };
        if !combo.trim().is_empty() {
            ctrl.update(combo)?;
        }
        Ok(ctrl)
    }

    pub fn update(&mut self, combo: &str) -> Result<(), String> {
        if let Some(old) = self.registered.take() {
            let _ = self.manager.unregister(old);
        }
        if combo.trim().is_empty() {
            return Ok(());
        }
        let hk = parse_hotkey(combo)?;
        self.manager
            .register(hk)
            .map_err(|e| format!("Не удалось зарегистрировать хоткей '{combo}': {e}"))?;
        self.registered = Some(hk);
        Ok(())
    }

    pub fn poll_triggered(&self) -> bool {
        let Some(hk) = self.registered else {
            return false;
        };
        if let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
            return ev.id == hk.id() && ev.state == HotKeyState::Pressed;
        }
        false
    }
}

fn parse_hotkey(s: &str) -> Result<HotKey, String> {
    let mut mods = Modifiers::empty();
    let mut key: Option<Code> = None;

    for part in s.split('+') {
        let p = part.trim().to_uppercase();
        match p.as_str() {
            "CTRL" | "CONTROL" => mods |= Modifiers::CONTROL,
            "SHIFT" => mods |= Modifiers::SHIFT,
            "ALT" => mods |= Modifiers::ALT,
            "WIN" | "SUPER" | "META" => mods |= Modifiers::SUPER,
            "V" => key = Some(Code::KeyV),
            "X" => key = Some(Code::KeyX),
            "Z" => key = Some(Code::KeyZ),
            "C" => key = Some(Code::KeyC),
            "P" => key = Some(Code::KeyP),
            "Q" => key = Some(Code::KeyQ),
            "T" => key = Some(Code::KeyT),
            "S" => key = Some(Code::KeyS),
            "SPACE" => key = Some(Code::Space),
            "F8" => key = Some(Code::F8),
            "F9" => key = Some(Code::F9),
            "F10" => key = Some(Code::F10),
            "F11" => key = Some(Code::F11),
            "F12" => key = Some(Code::F12),
            other => {
                if other.len() == 1 {
                    let ch = other.chars().next().unwrap();
                    if ch.is_ascii_uppercase() {
                        key = match ch {
                            'A' => Some(Code::KeyA),
                            'B' => Some(Code::KeyB),
                            'D' => Some(Code::KeyD),
                            'E' => Some(Code::KeyE),
                            'F' => Some(Code::KeyF),
                            'G' => Some(Code::KeyG),
                            'H' => Some(Code::KeyH),
                            'I' => Some(Code::KeyI),
                            'J' => Some(Code::KeyJ),
                            'K' => Some(Code::KeyK),
                            'L' => Some(Code::KeyL),
                            'M' => Some(Code::KeyM),
                            'N' => Some(Code::KeyN),
                            'O' => Some(Code::KeyO),
                            'R' => Some(Code::KeyR),
                            'U' => Some(Code::KeyU),
                            'W' => Some(Code::KeyW),
                            'Y' => Some(Code::KeyY),
                            _ => None,
                        };
                    }
                }
                if key.is_none() {
                    return Err(format!("Неизвестная клавиша: {other}"));
                }
            }
        }
    }

    let code = key.ok_or("В хоткее не указана основная клавиша")?;
    let m = (!mods.is_empty()).then_some(mods);
    Ok(HotKey::new(m, code))
}
