//! NL5 / Hasee ControlCenter ownership arbitration via registry.
//! Prevents ECC and OEM ControlCenter daemon from writing EC simultaneously.

#[cfg(windows)]
mod win {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, REG_DWORD, REG_VALUE_TYPE, RegCloseKey,
        RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    use windows::core::PCWSTR;

    use crate::win32::to_wide;

    const KEY_PATH: &str = r"SOFTWARE\WOW6432Node\NL5\ControlCenter";
    const VALUE_FAN_CONTROL_STATUS: &str = "FanControlStatus";

    pub fn fan_control_status() -> Option<u32> {
        let path_w = to_wide(KEY_PATH);
        let name_w = to_wide(VALUE_FAN_CONTROL_STATUS);
        let mut hkey = HKEY::default();

        // SAFETY: `path_w` is NUL-terminated; `hkey` receives the opened registry handle.
        let open_res = unsafe {
            RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(path_w.as_ptr()),
                0,
                KEY_READ,
                &mut hkey,
            )
        };
        if open_res.is_err() {
            return None;
        }

        let mut reg_type = REG_VALUE_TYPE(0);
        let mut value = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        // SAFETY: `value` is a 4-byte buffer matching `size`; handle is closed immediately after.
        let query_res = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR(name_w.as_ptr()),
                None,
                Some(&mut reg_type),
                Some((&mut value as *mut u32).cast::<u8>()),
                Some(&mut size),
            )
        };
        // SAFETY: `hkey` was opened successfully above.
        let _ = unsafe { RegCloseKey(hkey) };

        if query_res.is_ok() && reg_type == REG_DWORD && size == 4 {
            Some(value)
        } else {
            None
        }
    }

    pub fn set_fan_control_status(value: u32) -> bool {
        let path_w = to_wide(KEY_PATH);
        let name_w = to_wide(VALUE_FAN_CONTROL_STATUS);
        let mut hkey = HKEY::default();

        // SAFETY: `path_w` is NUL-terminated; `hkey` receives the opened handle.
        let open_res = unsafe {
            RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(path_w.as_ptr()),
                0,
                KEY_READ | KEY_SET_VALUE,
                &mut hkey,
            )
        };
        if open_res.is_err() {
            return false;
        }

        let bytes = value.to_le_bytes();
        // SAFETY: `bytes` is a 4-byte little-endian DWORD buffer for `REG_DWORD`.
        let set_res = unsafe {
            RegSetValueExW(
                hkey,
                PCWSTR(name_w.as_ptr()),
                0,
                REG_DWORD,
                Some(&bytes),
            )
        };
        // SAFETY: `hkey` was opened successfully above.
        let _ = unsafe { RegCloseKey(hkey) };
        set_res.is_ok()
    }
}

#[cfg(windows)]
pub use win::{fan_control_status, set_fan_control_status};

#[cfg(not(windows))]
pub fn fan_control_status() -> Option<u32> {
    None
}

#[cfg(not(windows))]
pub fn set_fan_control_status(_value: u32) -> bool {
    false
}
