use std::collections::BTreeSet;

/// Возвращает отсортированный список имён запущенных пользовательских `.exe` процессов
/// через Win32 ToolHelp API (без PowerShell).
#[cfg(windows)]
pub fn list_running_processes() -> Vec<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let skip = [
        "system",
        "system idle process",
        "registry",
        "smss.exe",
        "csrss.exe",
        "wininit.exe",
        "services.exe",
        "lsass.exe",
        "svchost.exe",
        "conhost.exe",
        "winlogon.exe",
        "dwm.exe",
        "fontdrvhost.exe",
        "sihost.exe",
        "taskhostw.exe",
        "ctfmon.exe",
        "runtimebroker.exe",
        "searchhost.exe",
        "startmenuexperiencehost.exe",
        "shellexperiencehost.exe",
        "textinputhost.exe",
        "dllhost.exe",
        "audiodg.exe",
        "spoolsv.exe",
        "wudfhost.exe",
        "flowery-xray.exe",
        "xray.exe",
        "sing-box.exe",
        "tun2proxy-bin.exe",
    ];

    let mut set = BTreeSet::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return Vec::new();
        };
        let mut entry = PROCESSENTRY32W::default();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                let low = name.to_lowercase();
                if low.ends_with(".exe") && !skip.contains(&low.as_str()) {
                    set.insert(name);
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    set.into_iter().collect()
}

#[cfg(target_os = "linux")]
pub fn list_running_processes() -> Vec<String> {
    let mut set = BTreeSet::new();
    let skip = ["systemd", "kthreadd", "kworker", "flowery-xray", "xray", "sing-box", "tun2proxy-bin"];
    if let Ok(entries) = std::fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let fname = entry.file_name();
            if !fname.to_string_lossy().chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            if let Ok(comm) = std::fs::read_to_string(entry.path().join("comm")) {
                let name = comm.trim().to_string();
                let low = name.to_lowercase();
                if !name.is_empty() && !skip.iter().any(|s| low.starts_with(s)) {
                    set.insert(name);
                }
            }
        }
    }
    set.into_iter().collect()
}

#[cfg(target_os = "macos")]
pub fn list_running_processes() -> Vec<String> {
    let mut set = BTreeSet::new();
    let skip = ["flowery-xray", "xray", "sing-box", "tun2proxy-bin", "kernel_task", "launchd"];
    if let Ok(out) = std::process::Command::new("ps").args(["-axo", "comm"]).output() {
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines().skip(1) {
            let name = std::path::Path::new(line.trim())
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let low = name.to_lowercase();
            if !name.is_empty() && !skip.contains(&low.as_str()) {
                set.insert(name);
            }
        }
    }
    set.into_iter().collect()
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn list_running_processes() -> Vec<String> {
    Vec::new()
}
