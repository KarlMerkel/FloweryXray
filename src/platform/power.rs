use std::path::PathBuf;
use std::sync::{mpsc, Mutex, OnceLock};

use crate::core::logger::{AppLogger, LogCategory};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerEvent {
    Suspend,
    Resume,
    SessionEnding,
}

pub struct PowerMonitor {
    rx: mpsc::Receiver<PowerEvent>,
}

static POWER_TX: OnceLock<Mutex<Option<mpsc::Sender<PowerEvent>>>> = OnceLock::new();
static PROXY_GUARD: OnceLock<Mutex<Option<(PathBuf, AppLogger)>>> = OnceLock::new();

impl PowerMonitor {
    #[cfg(windows)]
    pub fn start(sysproxy_backup: PathBuf, logger: AppLogger) -> Result<Self, String> {
        let (tx, rx) = mpsc::channel();
        *POWER_TX
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(tx);
        *PROXY_GUARD
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some((sysproxy_backup, logger.clone()));

        std::thread::Builder::new()
            .name("flowery-power-monitor".into())
            .spawn(move || {
                if let Err(e) = run_power_window_loop() {
                    logger.warn(LogCategory::Windows, "Монитор сна", e, None);
                }
            })
            .map_err(|e| format!("Не удалось запустить поток монитора сна: {e}"))?;

        Ok(Self { rx })
    }

    #[cfg(not(windows))]
    pub fn start(_sysproxy_backup: PathBuf, _logger: AppLogger) -> Result<Self, String> {
        let (_tx, rx) = mpsc::channel();
        Ok(Self { rx })
    }

    pub fn poll(&self) -> Vec<PowerEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            out.push(ev);
        }
        out
    }
}

#[cfg(windows)]
fn run_power_window_loop() -> Result<(), String> {
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
        TranslateMessage, MSG, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND,
        WINDOW_EX_STYLE, WM_ENDSESSION, WM_POWERBROADCAST, WNDCLASSW, WS_OVERLAPPED,
    };

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_POWERBROADCAST => {
                let code = wparam.0 as u32;
                let ev = match code {
                    PBT_APMSUSPEND => Some(PowerEvent::Suspend),
                    PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => Some(PowerEvent::Resume),
                    _ => None,
                };
                if let Some(ev) = ev {
                    if let Some(lock) = POWER_TX.get() {
                        if let Ok(guard) = lock.lock() {
                            if let Some(tx) = guard.as_ref() {
                                let _ = tx.send(ev);
                            }
                        }
                    }
                }
                LRESULT(1)
            }
            WM_ENDSESSION => {
                if wparam.0 != 0 {
                    // Синхронно восстанавливаем системный прокси до завершения сеанса Windows
                    if let Some(lock) = PROXY_GUARD.get() {
                        if let Ok(guard) = lock.lock() {
                            if let Some((backup, logger)) = guard.as_ref() {
                                crate::platform::sysproxy::restore_system_proxy(backup, logger);
                            }
                        }
                    }
                    if let Some(lock) = POWER_TX.get() {
                        if let Ok(guard) = lock.lock() {
                            if let Some(tx) = guard.as_ref() {
                                let _ = tx.send(PowerEvent::SessionEnding);
                            }
                        }
                    }
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe {
        let hinstance = GetModuleHandleW(None)
            .map_err(|e| format!("GetModuleHandleW: {e}"))?;
        let class_name = w!("FloweryXrayPowerMonitor");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);

        // Создаём скрытое top-level окно (не HWND_MESSAGE), чтобы Windows доставляла broadcast-сообщения
        // WM_POWERBROADCAST и WM_ENDSESSION.
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            w!("FloweryXray Power"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            hinstance,
            None,
        )
        .map_err(|e| format!("CreateWindowExW: {e}"))?;
        if hwnd.0.is_null() {
            return Err("Не удалось создать скрытое окно монитора питания".into());
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}
