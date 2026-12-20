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

#[cfg(not(windows))]
pub fn list_running_processes() -> Vec<String> {
    Vec::new()
}
