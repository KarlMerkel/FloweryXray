use sha2::{Digest, Sha256};

#[derive(Debug, Clone)]
pub struct DeviceIdentity {
    pub hwid: String,
    pub os_version: String,
    pub device_model: String,
}

impl DeviceIdentity {
    pub fn load() -> Self {
        let machine_guid = read_machine_guid().unwrap_or_else(|| "fallback-flowery-win-host".into());
        let mut hasher = Sha256::new();
        hasher.update(machine_guid.as_bytes());
        hasher.update(b":FloweryXray");
        let digest = hasher.finalize();
        let hwid: String = digest.iter().take(12).map(|b| format!("{b:02x}")).collect();

        let os_version = read_os_version().unwrap_or_else(|| {
            if cfg!(target_os = "macos") {
                "macOS".into()
            } else if cfg!(target_os = "linux") {
                "Linux".into()
            } else {
                "Windows 11".into()
            }
        });
        let device_model = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .or_else(|_| std::fs::read_to_string("/etc/hostname").map(|s| s.trim().to_string()))
            .unwrap_or_else(|_| "Desktop".into());

        Self {
            hwid,
            os_version,
            device_model,
        }
    }
}

#[cfg(windows)]
fn read_machine_guid() -> Option<String> {
    read_reg_string(
        windows::Win32::System::Registry::HKEY_LOCAL_MACHINE,
        "SOFTWARE\\Microsoft\\Cryptography",
        "MachineGuid",
    )
}

#[cfg(windows)]
fn read_os_version() -> Option<String> {
    let build = read_reg_string(
        windows::Win32::System::Registry::HKEY_LOCAL_MACHINE,
        "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion",
        "CurrentBuild",
    )?;
    let build_num: u32 = build.parse().unwrap_or(0);
    if build_num >= 22000 {
        Some(format!("11.{build}"))
    } else {
        Some(format!("10.{build}"))
    }
}

#[cfg(windows)]
fn read_reg_string(
    root: windows::Win32::System::Registry::HKEY,
    subkey: &str,
    value_name: &str,
) -> Option<String> {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, KEY_READ, REG_VALUE_TYPE,
    };

    unsafe {
        let mut hkey = windows::Win32::System::Registry::HKEY::default();
        let sub = HSTRING::from(subkey);
        if RegOpenKeyExW(root, &sub, 0, KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let val = HSTRING::from(value_name);
        let mut buf = vec![0u8; 512];
        let mut len = buf.len() as u32;
        let mut kind = REG_VALUE_TYPE::default();
        let ok = RegQueryValueExW(
            hkey,
            &val,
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

#[cfg(target_os = "macos")]
fn read_machine_guid() -> Option<String> {
    let out = std::process::Command::new("ioreg")
        .args(["-rd1", "-c", "IOPlatformExpertDevice"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if line.contains("IOPlatformUUID") {
            let val = line.split('"').nth(3)?;
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn read_os_version() -> Option<String> {
    let out = std::process::Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()?;
    let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!ver.is_empty()).then(|| format!("macOS {ver}"))
}

#[cfg(target_os = "linux")]
fn read_machine_guid() -> Option<String> {
    std::fs::read_to_string("/etc/machine-id")
        .or_else(|_| std::fs::read_to_string("/var/lib/dbus/machine-id"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(target_os = "linux")]
fn read_os_version() -> Option<String> {
    let text = std::fs::read_to_string("/etc/os-release").ok()?;
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
            return Some(v.trim_matches('"').to_string());
        }
    }
    Some("Linux".into())
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn read_machine_guid() -> Option<String> {
    None
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn read_os_version() -> Option<String> {
    None
}
