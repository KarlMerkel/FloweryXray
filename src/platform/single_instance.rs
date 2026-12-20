/// Named mutex для защиты от повторного запуска второго экземпляра FloweryXray.
pub struct SingleInstanceGuard {
    #[cfg(windows)]
    handle: windows::Win32::Foundation::HANDLE,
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
        Self {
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
    }
}
