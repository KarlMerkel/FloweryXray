use std::process::Command;

use crate::core::logger::{AppLogger, LogCategory};

const TASK_NAME: &str = "FloweryXrayAutostart";

/// Настраивает автозапуск без UAC-окна через Планировщик задач Windows (/RL HIGHEST).
pub fn set_autostart(enabled: bool, logger: &AppLogger) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("Не удалось определить путь к exe: {e}"))?;
            let tr = format!("\"{}\" --minimized", exe.display());
            let out = Command::new("schtasks")
                .args([
                    "/Create",
                    "/TN",
                    TASK_NAME,
                    "/TR",
                    &tr,
                    "/SC",
                    "ONLOGON",
                    "/RL",
                    "HIGHEST",
                    "/F",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| format!("Ошибка запуска schtasks: {e}"))?;

            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                logger.error(
                    LogCategory::Windows,
                    "Ошибка автозапуска",
                    "Не удалось создать задачу в Планировщике задач Windows",
                    Some(err.clone()),
                );
                return Err(format!("schtasks: {err}"));
            }
            logger.info(
                LogCategory::Windows,
                "Автозапуск включён",
                "Создана задача Планировщика с высокими правами (без окна UAC)",
                Some(tr),
            );
        } else {
            let out = Command::new("schtasks")
                .args(["/Delete", "/TN", TASK_NAME, "/F"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| format!("Ошибка запуска schtasks: {e}"))?;
            if out.status.success() {
                logger.info(
                    LogCategory::Windows,
                    "Автозапуск выключен",
                    "Задача Планировщика удалена",
                    None,
                );
            } else {
                logger.debug(
                    LogCategory::Windows,
                    "Удаление задачи автозапуска",
                    "Задача уже отсутствовала",
                    None,
                );
            }
        }
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        let home = std::env::var_os("HOME").ok_or("Переменная HOME не задана")?;
        let dir = std::path::PathBuf::from(home).join(".config/autostart");
        let file = dir.join("flowery-xray.desktop");
        if enabled {
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("Не удалось создать {}: {e}", dir.display()))?;
            let exe = std::env::current_exe()
                .map_err(|e| format!("Не удалось определить путь к бинарнику: {e}"))?;
            let content = format!(
                "[Desktop Entry]\nType=Application\nName=FloweryXray\nExec=\"{}\" --minimized\nX-GNOME-Autostart-enabled=true\n",
                exe.display()
            );
            std::fs::write(&file, content)
                .map_err(|e| format!("Не удалось записать {}: {e}", file.display()))?;
            logger.info(
                LogCategory::Windows,
                "Автозапуск включён",
                "Создан файл ~/.config/autostart/flowery-xray.desktop",
                Some(file.display().to_string()),
            );
        } else if file.exists() {
            let _ = std::fs::remove_file(&file);
            logger.info(
                LogCategory::Windows,
                "Автозапуск выключен",
                "Файл автозапуска удалён",
                Some(file.display().to_string()),
            );
        }
        let _ = TASK_NAME;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME").ok_or("Переменная HOME не задана")?;
        let dir = std::path::PathBuf::from(home).join("Library/LaunchAgents");
        let file = dir.join("com.floweryxray.app.plist");
        if enabled {
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("Не удалось создать {}: {e}", dir.display()))?;
            let exe = std::env::current_exe()
                .map_err(|e| format!("Не удалось определить путь к бинарнику: {e}"))?;
            let plist = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>com.floweryxray.app</string>
  <key>ProgramArguments</key><array><string>{}</string><string>--minimized</string></array>
  <key>RunAtLoad</key><true/>
</dict></plist>
"#,
                exe.display()
            );
            std::fs::write(&file, plist)
                .map_err(|e| format!("Не удалось записать {}: {e}", file.display()))?;
            logger.info(
                LogCategory::Windows,
                "Автозапуск включён",
                "Создан LaunchAgent com.floweryxray.app.plist",
                Some(file.display().to_string()),
            );
        } else if file.exists() {
            let _ = std::fs::remove_file(&file);
            logger.info(
                LogCategory::Windows,
                "Автозапуск выключен",
                "LaunchAgent удалён",
                Some(file.display().to_string()),
            );
        }
        let _ = TASK_NAME;
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        let _ = (enabled, logger, TASK_NAME);
        Ok(())
    }
}
