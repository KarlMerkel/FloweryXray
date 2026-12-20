use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use tokio::sync::Mutex;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::core::logger::{AppLogger, LogCategory};
use crate::core::process::RunningTunnel;
use crate::platform::dwm::show_and_focus_window;
use crate::platform::sysproxy::restore_system_proxy;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayStatus {
    Disconnected,
    Connecting,
    Connected,
    Error,
}

#[derive(Debug, Clone)]
pub enum TrayCommand {
    ShowWindow,
    ToggleConnect,
    OpenLogs,
    Quit,
}

pub struct TrayCallbacks {
    pub ctx: egui::Context,
    pub hwnd: Arc<AtomicIsize>,
    pub sysproxy_backup: PathBuf,
    pub running_tunnel: Arc<Mutex<Option<RunningTunnel>>>,
    pub rt: tokio::runtime::Handle,
    pub logger: AppLogger,
}

pub struct AppTray {
    tray: TrayIcon,
    rx: mpsc::Receiver<TrayCommand>,
    hwnd: Arc<AtomicIsize>,
    current_status: TrayStatus,
}

impl AppTray {
    pub fn new(cb: TrayCallbacks) -> Result<Self, String> {
        let menu = Menu::new();
        let show = MenuItem::new("Открыть FloweryXray", true, None);
        let toggle = MenuItem::new("Подключить / Отключить", true, None);
        let logs = MenuItem::new("Журнал и ошибки", true, None);
        let quit = MenuItem::new("Выйти", true, None);
        let sep = PredefinedMenuItem::separator();

        menu.append(&show).map_err(|e| e.to_string())?;
        menu.append(&toggle).map_err(|e| e.to_string())?;
        menu.append(&logs).map_err(|e| e.to_string())?;
        menu.append(&sep).map_err(|e| e.to_string())?;
        menu.append(&quit).map_err(|e| e.to_string())?;

        let icon = make_status_icon(TrayStatus::Disconnected)?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("FloweryXray — отключено")
            .with_icon(icon)
            .build()
            .map_err(|e| format!("Ошибка создания иконки трея: {e}"))?;

        let (tx, rx) = mpsc::channel();
        let id_show = show.id().clone();
        let id_toggle = toggle.id().clone();
        let id_logs = logs.id().clone();
        let id_quit = quit.id().clone();

        let hwnd_menu = cb.hwnd.clone();
        let ctx_menu = cb.ctx.clone();
        let tx_menu = tx.clone();
        let backup = cb.sysproxy_backup;
        let tunnel_slot = cb.running_tunnel;
        let rt = cb.rt;
        let logger = cb.logger;

        // Обрабатываем клики меню трея сразу в системном обработчике — работает даже
        // когда окно скрыто и eframe/winit приостановил цикл отрисовки update().
        MenuEvent::set_event_handler(Some(move |ev: MenuEvent| {
            let hwnd_val = hwnd_menu.load(Ordering::SeqCst);
            if ev.id == id_show {
                show_and_focus_window(hwnd_val);
                let _ = tx_menu.send(TrayCommand::ShowWindow);
                ctx_menu.request_repaint();
            } else if ev.id == id_logs {
                let _ = tx_menu.send(TrayCommand::OpenLogs);
                show_and_focus_window(hwnd_val);
                ctx_menu.request_repaint();
            } else if ev.id == id_toggle {
                let _ = tx_menu.send(TrayCommand::ToggleConnect);
                ctx_menu.request_repaint();
            } else if ev.id == id_quit {
                logger.info(LogCategory::App, "Выход", "Запрошен выход из меню трея", None);
                let _ = tx_menu.send(TrayCommand::Quit);
                // Гарантированная чистая остановка ядра и восстановление системного прокси
                // прямо здесь, не дожидаясь кадра скрытого окна.
                let backup = backup.clone();
                let tunnel_slot = tunnel_slot.clone();
                let rt = rt.clone();
                let logger = logger.clone();
                std::thread::spawn(move || {
                    restore_system_proxy(&backup, &logger);
                    rt.block_on(async move {
                        let _ = tokio::time::timeout(Duration::from_secs(2), async {
                            if let Some(mut t) = tunnel_slot.lock().await.take() {
                                t.stop(&logger).await;
                            }
                        })
                        .await;
                    });
                    std::process::exit(0);
                });
            }
        }));

        // Левый клик или двойной клик по иконке трея сразу открывает окно
        let hwnd_icon = cb.hwnd.clone();
        let ctx_icon = cb.ctx;
        TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
            let should_open = matches!(
                ev,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                }
            );
            if should_open {
                let hwnd_val = hwnd_icon.load(Ordering::SeqCst);
                show_and_focus_window(hwnd_val);
                let _ = tx.send(TrayCommand::ShowWindow);
                ctx_icon.request_repaint();
            }
        }));

        Ok(Self {
            tray,
            rx,
            hwnd: cb.hwnd,
            current_status: TrayStatus::Disconnected,
        })
    }

    pub fn set_hwnd(&self, hwnd_raw: isize) {
        self.hwnd.store(hwnd_raw, Ordering::SeqCst);
    }

    pub fn set_status(&mut self, status: TrayStatus, tooltip: &str) {
        let _ = self.tray.set_tooltip(Some(tooltip));
        if self.current_status != status {
            if let Ok(icon) = make_status_icon(status) {
                let _ = self.tray.set_icon(Some(icon));
            }
            self.current_status = status;
        }
    }

    pub fn poll_command(&self) -> Option<TrayCommand> {
        self.rx.try_recv().ok()
    }
}

const TRAY_IDLE_RGBA: &[u8] = include_bytes!("../../assets/tray_idle.rgba");
const TRAY_CONNECTING_RGBA: &[u8] = include_bytes!("../../assets/tray_connecting.rgba");
const TRAY_CONNECTED_RGBA: &[u8] = include_bytes!("../../assets/tray_connected.rgba");
const TRAY_ERROR_RGBA: &[u8] = include_bytes!("../../assets/tray_error.rgba");

fn make_status_icon(status: TrayStatus) -> Result<Icon, String> {
    let bytes = match status {
        TrayStatus::Disconnected => TRAY_IDLE_RGBA,
        TrayStatus::Connecting => TRAY_CONNECTING_RGBA,
        TrayStatus::Connected => TRAY_CONNECTED_RGBA,
        TrayStatus::Error => TRAY_ERROR_RGBA,
    };
    Icon::from_rgba(bytes.to_vec(), 32, 32).map_err(|e| format!("Ошибка загрузки иконки: {e}"))
}
