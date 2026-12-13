use crate::error::{AppError, AppResult};

#[cfg(windows)]
const TASK_NAME: &str = "TrafficMonitorECC";
#[cfg(windows)]
const LEGACY_RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const LEGACY_RUN_VALUE: &str = "TrafficMonitorRS";

/// Configure or remove the elevated Windows Scheduled Task (`ONLOGON` + `HIGHEST`)
/// so TrafficMonitor-ECC starts on logon without UAC prompts.
#[cfg(windows)]
pub fn set_auto_start(enabled: bool) -> AppResult<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use windows::Win32::System::Threading::CREATE_NO_WINDOW;

    remove_legacy_hkcu_run();

    if enabled {
        let exe_path = std::env::current_exe()?;
        let tr = format!("\"{}\"", exe_path.display());
        let output = Command::new("schtasks.exe")
            .args([
                "/Create",
                "/TN",
                TASK_NAME,
                "/TR",
                &tr,
                "/SC",
                "ONLOGON",
                "/RL",
                "HIGHEST",
                "/F",
            ])
            .creation_flags(CREATE_NO_WINDOW.0)
            .output()?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(AppError::Win32(format!(
                "schtasks /Create 失败: {stderr}"
            )));
        }
        Ok(())
    } else {
        if !is_auto_start_enabled() {
            return Ok(());
        }
        let output = Command::new("schtasks.exe")
            .args(["/Delete", "/TN", TASK_NAME, "/F"])
            .creation_flags(CREATE_NO_WINDOW.0)
            .output()?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(AppError::Win32(format!(
                "schtasks /Delete 失败: {stderr}"
            )));
        }
        Ok(())
    }
}

/// Query whether the elevated logon scheduled task is registered.
#[cfg(windows)]
pub fn is_auto_start_enabled() -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use windows::Win32::System::Threading::CREATE_NO_WINDOW;

    Command::new("schtasks.exe")
        .args(["/Query", "/TN", TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW.0)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[cfg(windows)]
fn remove_legacy_hkcu_run() {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
    };
    use windows::core::PCWSTR;

    let subkey_wide = crate::win32::to_wide(LEGACY_RUN_SUBKEY);
    let value_wide = crate::win32::to_wide(LEGACY_RUN_VALUE);
    let mut hkey = HKEY::default();
    // SAFETY: Cleaning up any legacy non-elevated HKCU Run entry.
    let open_res = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_wide.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if open_res.is_ok() {
        // SAFETY: `hkey` is valid; missing entry error is harmless.
        unsafe {
            let _ = RegDeleteValueW(hkey, PCWSTR(value_wide.as_ptr()));
            let _ = RegCloseKey(hkey);
        }
    }
}

#[cfg(not(windows))]
pub fn set_auto_start(_enabled: bool) -> AppResult<()> {
    Err(AppError::Config(
        "auto-start is only supported on Windows".to_owned(),
    ))
}

#[cfg(not(windows))]
pub fn is_auto_start_enabled() -> bool {
    false
}
