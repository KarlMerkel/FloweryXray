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
    #[cfg(not(windows))]
    {
        let _ = (enabled, logger);
        Ok(())
    }
}
