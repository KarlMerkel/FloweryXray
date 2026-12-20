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

/// Генерирует чистую 32×32 RGBA-иконку «оптического кольца» под цвет статуса (без внешних .ico файлов)
pub fn make_status_rgba(size: usize, color: [u8; 4]) -> Vec<u8> {
    let mut rgba = vec![0u8; size * size * 4];
    let cx = (size as f32 - 1.0) / 2.0;
    let cy = (size as f32 - 1.0) / 2.0;
    let outer = size as f32 * 0.44;
    let inner = size as f32 * 0.28;
    let core_r = size as f32 * 0.14;

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let d = (dx * dx + dy * dy).sqrt();
            let idx = (y * size + x) * 4;

            // Тёмный стеклянный диск + светлое кольцо + центральная точка статуса
            let mut a = 0.0f32;
            let mut rgb = [20u8, 22u8, 26u8];

            if d <= outer + 0.8 {
                let bg_alpha = ((outer + 0.8 - d) / 1.2).clamp(0.0, 1.0);
                a = bg_alpha * 0.94;
            }
            // Внешний тонкий ободок
            if d >= outer - 2.0 && d <= outer + 0.6 {
                let ring = (1.0 - (d - (outer - 0.8)).abs() / 1.5).clamp(0.0, 1.0);
                rgb = [
                    (rgb[0] as f32 * (1.0 - ring) + color[0] as f32 * ring) as u8,
                    (rgb[1] as f32 * (1.0 - ring) + color[1] as f32 * ring) as u8,
                    (rgb[2] as f32 * (1.0 - ring) + color[2] as f32 * ring) as u8,
                ];
                a = a.max(ring);
            }
            // Внутренняя оптическая точка
            if d <= core_r + 0.8 {
                let dot = ((core_r + 0.8 - d) / 1.2).clamp(0.0, 1.0);
                rgb = [
                    (rgb[0] as f32 * (1.0 - dot) + color[0] as f32 * dot) as u8,
                    (rgb[1] as f32 * (1.0 - dot) + color[1] as f32 * dot) as u8,
                    (rgb[2] as f32 * (1.0 - dot) + color[2] as f32 * dot) as u8,
                ];
                a = a.max(dot);
            }
            let _ = inner;
            rgba[idx] = rgb[0];
            rgba[idx + 1] = rgb[1];
            rgba[idx + 2] = rgb[2];
            rgba[idx + 3] = (a * 255.0) as u8;
        }
    }
    rgba
}

fn make_status_icon(status: TrayStatus) -> Result<Icon, String> {
    let color = match status {
        TrayStatus::Disconnected => [140, 145, 155, 255],
        TrayStatus::Connecting => [86, 182, 230, 255],
        TrayStatus::Connected => [76, 195, 138, 255],
        TrayStatus::Error => [229, 72, 77, 255],
    };
    let rgba = make_status_rgba(32, color);
    Icon::from_rgba(rgba, 32, 32).map_err(|e| format!("Ошибка генерации иконки: {e}"))
}
