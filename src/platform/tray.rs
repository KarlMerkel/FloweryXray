use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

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

pub struct AppTray {
    tray: TrayIcon,
    id_show: tray_icon::menu::MenuId,
    id_toggle: tray_icon::menu::MenuId,
    id_logs: tray_icon::menu::MenuId,
    id_quit: tray_icon::menu::MenuId,
    current_status: TrayStatus,
}

impl AppTray {
    pub fn new() -> Result<Self, String> {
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

        Ok(Self {
            tray,
            id_show: show.id().clone(),
            id_toggle: toggle.id().clone(),
            id_logs: logs.id().clone(),
            id_quit: quit.id().clone(),
            current_status: TrayStatus::Disconnected,
        })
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
        if let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.id_show {
                return Some(TrayCommand::ShowWindow);
            } else if ev.id == self.id_toggle {
                return Some(TrayCommand::ToggleConnect);
            } else if ev.id == self.id_logs {
                return Some(TrayCommand::OpenLogs);
            } else if ev.id == self.id_quit {
                return Some(TrayCommand::Quit);
            }
        }
        None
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
