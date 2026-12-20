/// Защита от повторного запуска второго экземпляра FloweryXray.
pub struct SingleInstanceGuard {
    #[cfg(windows)]
    handle: windows::Win32::Foundation::HANDLE,
    #[cfg(not(windows))]
    lock_path: Option<std::path::PathBuf>,
    pub already_running: bool,
}

impl SingleInstanceGuard {
    #[cfg(windows)]
    pub fn acquire(name: &str) -> Self {
        use windows::core::HSTRING;
        use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
        use windows::Win32::System::Threading::CreateMutexW;

        unsafe {
            let wide = HSTRING::from(name);
            let handle = CreateMutexW(None, false, &wide).unwrap_or_default();
            let already_running = GetLastError() == ERROR_ALREADY_EXISTS;
            Self {
                handle,
                already_running,
            }
        }
    }

    #[cfg(not(windows))]
    pub fn acquire(_name: &str) -> Self {
        let path = std::env::temp_dir().join("flowery-xray.lock");
        if let Ok(pid_str) = std::fs::read_to_string(&path) {
            if let Ok(pid) = pid_str.trim().parse::<u32>() {
                let alive = if cfg!(target_os = "linux") {
                    std::path::Path::new(&format!("/proc/{pid}")).exists()
                } else {
                    std::process::Command::new("ps")
                        .args(["-p", &pid.to_string()])
                        .output()
                        .is_ok_and(|o| o.status.success())
                };
                if alive {
                    return Self {
                        lock_path: None,
                        already_running: true,
                    };
                }
            }
        }
        let _ = std::fs::write(&path, std::process::id().to_string());
        Self {
            lock_path: Some(path),
            already_running: false,
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            if !self.handle.is_invalid() {
                let _ = windows::Win32::Foundation::CloseHandle(self.handle);
            }
        }
        #[cfg(not(windows))]
        if let Some(p) = &self.lock_path {
            let _ = std::fs::remove_file(p);
        }
    }
}
