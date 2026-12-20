use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::core::logger::{AppLogger, LogCategory};

const INET_SETTINGS_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";
const DEFAULT_BYPASS: &str = "localhost;127.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*;192.168.*;<local>";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyBackup {
    pub enable: u32,
    pub server: String,
    pub override_list: String,
}

/// Сохраняет текущие настройки системного прокси (если бэкапа ещё нет) и включает локальный HTTP-прокси
#[cfg(windows)]
pub fn enable_system_proxy(http_port: u16, backup_path: &Path, logger: &AppLogger) -> Result<(), String> {
    if !backup_path.exists() {
        let current = read_current_proxy();
        if let Ok(json) = serde_json::to_string_pretty(&current) {
            let _ = fs::write(backup_path, json);
            logger.debug(
                LogCategory::Proxy,
                "Бэкап системного прокси",
                format!("Сохранён исходный ProxyEnable={}", current.enable),
                Some(format!("server='{}'", current.server)),
            );
        }
    }

    let addr = format!("127.0.0.1:{http_port}");
    write_dword("ProxyEnable", 1)?;
    write_string("ProxyServer", &addr)?;
    write_string("ProxyOverride", DEFAULT_BYPASS)?;
    notify_inet_change();

    logger.info(
        LogCategory::Proxy,
        "Системный прокси включён",
        format!("Трафик браузеров и приложений направлен на {addr}"),
        None,
    );
    Ok(())
}

/// Восстанавливает системный прокси из бэкапа (или полностью выключает, если бэкапа нет)
#[cfg(windows)]
pub fn restore_system_proxy(backup_path: &Path, logger: &AppLogger) {
    let target = if backup_path.exists() {
        fs::read_to_string(backup_path)
            .ok()
            .and_then(|s| serde_json::from_str::<ProxyBackup>(&s).ok())
    } else {
        None
    };

    match target {
        Some(b) => {
            let _ = write_dword("ProxyEnable", b.enable);
            let _ = write_string("ProxyServer", &b.server);
            let _ = write_string("ProxyOverride", &b.override_list);
            let _ = fs::remove_file(backup_path);
            notify_inet_change();
            logger.info(
                LogCategory::Proxy,
                "Системный прокси восстановлен",
                format!("Возвращено исходное состояние (ProxyEnable={})", b.enable),
                None,
            );
        }
        None => {
            let _ = write_dword("ProxyEnable", 0);
            notify_inet_change();
            logger.debug(
                LogCategory::Proxy,
                "Сброс системного прокси",
                "ProxyEnable установлен в 0",
                None,
            );
        }
    }
}

#[cfg(windows)]
fn read_current_proxy() -> ProxyBackup {
    ProxyBackup {
        enable: read_dword("ProxyEnable").unwrap_or(0),
        server: read_string("ProxyServer").unwrap_or_default(),
        override_list: read_string("ProxyOverride").unwrap_or_default(),
    }
}

#[cfg(windows)]
fn write_dword(name: &str, value: u32) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_DWORD, REG_OPTION_NON_VOLATILE,
    };

    unsafe {
        let mut hkey = HKEY::default();
        let sub = HSTRING::from(INET_SETTINGS_KEY);
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &sub,
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        )
        .ok()
        .map_err(|e| format!("Ошибка открытия реестра Internet Settings: {e}"))?;
        let val_name = HSTRING::from(name);
        let bytes = value.to_le_bytes();
        let res = RegSetValueExW(hkey, &val_name, 0, REG_DWORD, Some(&bytes))
            .ok()
            .map_err(|e| format!("Ошибка записи {name}: {e}"));
        let _ = RegCloseKey(hkey);
        res
    }
}

#[cfg(windows)]
fn write_string(name: &str, value: &str) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    unsafe {
        let mut hkey = HKEY::default();
        let sub = HSTRING::from(INET_SETTINGS_KEY);
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &sub,
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        )
        .ok()
        .map_err(|e| format!("Ошибка открытия реестра Internet Settings: {e}"))?;
        let val_name = HSTRING::from(name);
        let wide: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
        let res = RegSetValueExW(hkey, &val_name, 0, REG_SZ, Some(bytes))
            .ok()
            .map_err(|e| format!("Ошибка записи {name}: {e}"));
        let _ = RegCloseKey(hkey);
        res
    }
}

#[cfg(windows)]
fn read_dword(name: &str) -> Option<u32> {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
        REG_VALUE_TYPE,
    };
    unsafe {
        let mut hkey = HKEY::default();
        let sub = HSTRING::from(INET_SETTINGS_KEY);
        if RegOpenKeyExW(HKEY_CURRENT_USER, &sub, 0, KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let val_name = HSTRING::from(name);
        let mut buf = [0u8; 4];
        let mut len = 4u32;
        let mut kind = REG_VALUE_TYPE::default();
        let ok = RegQueryValueExW(
            hkey,
            &val_name,
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        ok.then_some(u32::from_le_bytes(buf))
    }
}

#[cfg(windows)]
fn read_string(name: &str) -> Option<String> {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
        REG_VALUE_TYPE,
    };
    unsafe {
        let mut hkey = HKEY::default();
        let sub = HSTRING::from(INET_SETTINGS_KEY);
        if RegOpenKeyExW(HKEY_CURRENT_USER, &sub, 0, KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let val_name = HSTRING::from(name);
        let mut buf = vec![0u8; 2048];
        let mut len = buf.len() as u32;
        let mut kind = REG_VALUE_TYPE::default();
        let ok = RegQueryValueExW(
            hkey,
            &val_name,
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if !ok || len < 2 {
            return None;
        }
        let u16s: Vec<u16> = buf[..len as usize]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&c| c != 0)
            .collect();
        Some(String::from_utf16_lossy(&u16s))
    }
}

#[cfg(windows)]
fn notify_inet_change() {
    use windows::Win32::Networking::WinInet::{
        InternetSetOptionW, INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED,
    };
    unsafe {
        let _ = InternetSetOptionW(None, INTERNET_OPTION_SETTINGS_CHANGED, None, 0);
        let _ = InternetSetOptionW(None, INTERNET_OPTION_REFRESH, None, 0);
    }
}

#[cfg(not(windows))]
pub fn enable_system_proxy(_http_port: u16, _backup_path: &Path, _logger: &AppLogger) -> Result<(), String> {
    Ok(())
}

#[cfg(not(windows))]
pub fn restore_system_proxy(_backup_path: &Path, _logger: &AppLogger) {}
