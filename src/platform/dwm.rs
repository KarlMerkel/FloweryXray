use crate::core::logger::{AppLogger, LogCategory};
use crate::core::models::ThemeMode;

/// Применяет нативный эффект Liquid Glass (Windows 11 DWM Acrylic/Mica + скругление углов).
#[cfg(windows)]
pub fn apply_window_glass(
    hwnd_raw: isize,
    theme: ThemeMode,
    logger: &AppLogger,
) {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE,
        DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    };
    use windows::Win32::UI::Controls::MARGINS;

    let hwnd = HWND(hwnd_raw as *mut c_void);

    unsafe {
        // 1. Тёмная/светлая системная рамка
        let dark: i32 = match theme {
            ThemeMode::Dark => 1,
            ThemeMode::Light => 0,
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );

        // 2. Скругление углов (DWMWCP_ROUND = 2)
        let round: i32 = 2;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &round as *const _ as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );

        // 3. Расширяем DWM-рамку на всю клиентскую область для настоящего прозрачного стекла
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);

        // 4. DWMSBT_TRANSIENTWINDOW = 3 (Acrylic) для выраженного Liquid Glass, fallback на Mica = 2
        let backdrop_acrylic: i32 = 3;
        let r = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop_acrylic as *const _ as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
        if r.is_ok() {
            logger.debug(
                LogCategory::Windows,
                "Liquid Glass (DWM)",
                format!("Применён Acrylic backdrop ({theme:?})"),
                None,
            );
        } else {
            let backdrop_mica: i32 = 2;
            let r2 = DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                &backdrop_mica as *const _ as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
            if r2.is_ok() {
                logger.debug(
                    LogCategory::Windows,
                    "Liquid Glass (DWM)",
                    "Применён Mica backdrop (fallback)",
                    None,
                );
            } else {
                logger.debug(
                    LogCategory::Windows,
                    "Liquid Glass (DWM)",
                    "DWM SystemBackdrop не поддерживается этой версией Windows — используется полупрозрачная графитовая тема",
                    None,
                );
            }
        }
    }
}

#[cfg(not(windows))]
pub fn apply_window_glass(_hwnd_raw: isize, _theme: ThemeMode, _logger: &AppLogger) {}

#[cfg(windows)]
pub fn extract_hwnd(handle: raw_window_handle::WindowHandle<'_>) -> Option<isize> {
    match handle.as_raw() {
        raw_window_handle::RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

#[cfg(not(windows))]
pub fn extract_hwnd(_handle: raw_window_handle::WindowHandle<'_>) -> Option<isize> {
    None
}

#[cfg(windows)]
pub fn show_and_focus_window(hwnd_raw: isize) {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = ShowWindow(hwnd, SW_RESTORE);
        let _ = SetForegroundWindow(hwnd);
    }
}

#[cfg(windows)]
pub fn hide_window(hwnd_raw: isize) {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

#[cfg(not(windows))]
pub fn show_and_focus_window(_hwnd_raw: isize) {}

#[cfg(not(windows))]
pub fn hide_window(_hwnd_raw: isize) {}
