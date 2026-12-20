use std::fs;
use std::path::Path;

use crate::core::logger::{AppLogger, LogCategory};
use crate::core::models::AppStateData;

pub fn load_state(path: &Path, logger: &AppLogger) -> AppStateData {
    if !path.exists() {
        logger.info(
            LogCategory::Config,
            "Первый запуск",
            "Файл состояния не найден — созданы настройки по умолчанию",
            Some(path.display().to_string()),
        );
        return AppStateData::default();
    }

    match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<AppStateData>(&text) {
            Ok(mut data) => {
                data.settings.ensure_app_profiles();
                logger.info(
                    LogCategory::Config,
                    "Загрузка настроек",
                    format!(
                        "Загружено: {} подписок, {} серверов",
                        data.subscriptions.len(),
                        data.servers.len()
                    ),
                    Some(path.display().to_string()),
                );
                data
            }
            Err(err) => {
                // Сохраняем битый файл рядом, чтобы пользователь ничего не потерял
                let backup = path.with_extension("json.bak");
                let _ = fs::copy(path, &backup);
                logger.error(
                    LogCategory::Config,
                    "Ошибка чтения state.json",
                    "Файл настроек повреждён — создан бэкап и применены настройки по умолчанию",
                    Some(format!("{err}\nБэкап: {}", backup.display())),
                );
                AppStateData::default()
            }
        },
        Err(err) => {
            logger.error(
                LogCategory::Config,
                "Ошибка доступа к state.json",
                "Не удалось прочитать файл настроек",
                Some(err.to_string()),
            );
            AppStateData::default()
        }
    }
}

pub fn save_state(path: &Path, data: &AppStateData, logger: &AppLogger) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let json = serde_json::to_string_pretty(data).map_err(|e| format!("Ошибка сериализации настроек: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("Ошибка записи временного файла {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("Ошибка сохранения {}: {e}", path.display()))?;
    logger.debug(
        LogCategory::Config,
        "Сохранение настроек",
        format!(
            "Сохранено: {} подписок, {} серверов",
            data.subscriptions.len(),
            data.servers.len()
        ),
        Some(path.display().to_string()),
    );
    Ok(())
}
