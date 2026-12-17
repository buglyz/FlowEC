#[cfg(windows)]
pub mod resources;

#[cfg(windows)]
pub use resources::{
    current_module, load_app_icon, load_small_app_icon, open_url_or_file, pick_color_dialog,
    pick_exe_file_dialog, pick_font_dialog,
};

#[cfg(windows)]
use windows::Win32::Foundation::{
    BOOL, CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM,
};

/// Encode a Rust `&str` as a NUL-terminated UTF-16 vector for Win32 wide APIs.
pub fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Named-mutex guard ensuring only one application instance runs per user session.
pub struct SingleInstanceGuard {
    #[cfg(windows)]
    handle: HANDLE,
}

impl SingleInstanceGuard {
    #[cfg(windows)]
    pub fn try_acquire(name: &str) -> Option<Self> {
        use windows::Win32::System::Threading::CreateMutexW;
        use windows::core::PCWSTR;

        let wide = to_wide(name);
        // SAFETY: `wide` is NUL-terminated; returned handle is closed on Drop or failure.
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(wide.as_ptr())) }.ok()?;
        // SAFETY: `GetLastError` inspects the immediate result of `CreateMutexW`.
        let last_err = unsafe { GetLastError() };
        if last_err == ERROR_ALREADY_EXISTS {
            // SAFETY: Close duplicate handle before exiting.
            let _ = unsafe { CloseHandle(handle) };
            return None;
        }
        Some(Self { handle })
    }

    #[cfg(not(windows))]
    pub fn try_acquire(_name: &str) -> Option<Self> {
        Some(Self {})
    }
}

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            // SAFETY: Handle was created by `CreateMutexW` and owned exclusively by this guard.
            let _ = unsafe { CloseHandle(self.handle) };
        }
    }
}

#[cfg(windows)]
pub fn enable_dpi_awareness() {
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    // SAFETY: Standard process startup call; failure on older Windows builds is harmless.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

#[cfg(not(windows))]
pub fn enable_dpi_awareness() {}

#[cfg(windows)]
pub fn get_window_dpi(hwnd: HWND) -> i32 {
    use windows::Win32::UI::HiDpi::GetDpiForWindow;

    if hwnd.0.is_null() {
        return 96;
    }
    // SAFETY: Queries DPI of a valid window handle.
    let dpi = unsafe { GetDpiForWindow(hwnd) } as i32;
    if dpi > 0 { dpi } else { 96 }
}

pub fn scale_dpi(pixel: i32, dpi: i32) -> i32 {
    pixel * dpi.max(96) / 96
}

#[cfg(windows)]
pub fn open_task_manager() {
    open_url_or_file("taskmgr.exe");
}

/// Direct port of `CWindowsSettingHelper::IsWindows10LightTheme`.
#[cfg(windows)]
pub fn is_system_light_theme() -> bool {
    read_hkcu_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
        "SystemUsesLightTheme",
    )
    .is_some_and(|v| v != 0)
}

#[cfg(not(windows))]
pub fn is_system_light_theme() -> bool {
    false
}

/// Direct port of `CWindowsSettingHelper::IsTaskbarCenterAlign`.
#[cfg(windows)]
pub fn is_taskbar_center_align() -> bool {
    read_hkcu_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced",
        "TaskbarAl",
    )
    .is_none_or(|v| v != 0)
}

/// Direct port of `CWindowsSettingHelper::IsTaskbarWidgetsBtnShown`.
#[cfg(windows)]
pub fn is_taskbar_widgets_shown() -> bool {
    read_hkcu_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced",
        "TaskbarDa",
    )
    .is_some_and(|v| v != 0)
}

/// Direct port of `CWindowsSettingHelper::IsTaskbarShowingInAllDisplays`.
#[cfg(windows)]
pub fn is_taskbar_showing_in_all_displays() -> bool {
    read_hkcu_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced",
        "MMTaskbarEnabled",
    )
    .is_none_or(|v| v != 0)
}

/// Direct port of `CCommon::GetWindowsThemeColor`.
#[cfg(windows)]
pub fn windows_theme_color() -> u32 {
    use windows::Win32::Graphics::Dwm::DwmGetColorizationColor;

    let mut color = 0u32;
    let mut opaque = BOOL(0);
    // SAFETY: Standard DWM color query.
    if unsafe { DwmGetColorizationColor(&mut color, &mut opaque) }.is_ok() {
        let r = ((color >> 16) & 0xFF) as u8;
        let g = ((color >> 8) & 0xFF) as u8;
        let b = (color & 0xFF) as u8;
        crate::config::colorref(r, g, b)
    } else {
        crate::config::colorref(0, 120, 215)
    }
}

/// Direct port of `CTaskbarHelper::GetAllSecondaryDisplayTaskbar`.
#[cfg(windows)]
pub fn secondary_taskbar_handles() -> Vec<HWND> {
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW};

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let mut buf = [0u16; 64];
        // SAFETY: Valid window handle and stack buffer.
        let len = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
        if String::from_utf16_lossy(&buf[..len]) == "Shell_SecondaryTrayWnd" {
            // SAFETY: `lparam` points to caller's `Vec<HWND>`.
            let out = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
            out.push(hwnd);
        }
        BOOL(1)
    }

    let mut result = Vec::new();
    // SAFETY: `result` lives for the entire synchronous `EnumWindows` call.
    let _ = unsafe {
        EnumWindows(
            Some(enum_proc),
            LPARAM((&mut result as *mut Vec<HWND>) as isize),
        )
    };
    result
}

/// Detect Windows 11 (build >= 22000) via registry CurrentBuildNumber.
#[cfg(windows)]
pub fn is_windows_11() -> bool {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, REG_VALUE_TYPE, RegCloseKey, RegOpenKeyExW,
        RegQueryValueExW,
    };
    use windows::core::PCWSTR;

    let subkey = to_wide("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let value_name = to_wide("CurrentBuildNumber");
    let mut hkey = HKEY::default();

    // SAFETY: `subkey` is NUL-terminated.
    if unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        )
    }
    .is_err()
    {
        return false;
    }

    let mut buf = [0u8; 64];
    let mut len = buf.len() as u32;
    let mut kind = REG_VALUE_TYPE::default();
    // SAFETY: `buf` has `len` bytes available and `hkey` is valid.
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(value_name.as_ptr()),
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        )
    }
    .is_ok();
    // SAFETY: Close opened key.
    let _ = unsafe { RegCloseKey(hkey) };

    if !ok || len < 2 {
        return false;
    }
    let u16_len = (len as usize) / 2;
    let mut wide = Vec::with_capacity(u16_len);
    for chunk in buf[..u16_len * 2].as_chunks::<2>().0 {
        let code = u16::from_le_bytes([chunk[0], chunk[1]]);
        if code == 0 {
            break;
        }
        wide.push(code);
    }
    String::from_utf16_lossy(&wide)
        .trim()
        .parse::<u32>()
        .is_ok_and(|build| build >= 22000)
}

#[cfg(not(windows))]
pub fn is_windows_11() -> bool {
    false
}

#[cfg(windows)]
fn read_hkcu_dword(subkey: &str, value_name: &str) -> Option<u32> {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, REG_VALUE_TYPE, RegCloseKey, RegOpenKeyExW,
        RegQueryValueExW,
    };
    use windows::core::PCWSTR;

    let subkey_w = to_wide(subkey);
    let value_w = to_wide(value_name);
    let mut hkey = HKEY::default();

    // SAFETY: `subkey_w` is NUL-terminated.
    if unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        )
    }
    .is_err()
    {
        return None;
    }

    let mut data: u32 = 0;
    let mut len = std::mem::size_of::<u32>() as u32;
    let mut kind = REG_VALUE_TYPE::default();
    // SAFETY: `data` has exact size of u32 and `hkey` is valid.
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(value_w.as_ptr()),
            None,
            Some(&mut kind),
            Some((&mut data as *mut u32).cast::<u8>()),
            Some(&mut len),
        )
    }
    .is_ok();
    // SAFETY: Close opened key.
    let _ = unsafe { RegCloseKey(hkey) };
    ok.then_some(data)
}

/// Ask Windows to reclaim one-time startup/dialog pages from this process's working set.
#[cfg(windows)]
pub fn trim_working_set() {
    use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};

    // SAFETY: Standard Win32 hint (-1, -1) to trim unused pages from current process working set.
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

#[cfg(not(windows))]
pub fn trim_working_set() {}
