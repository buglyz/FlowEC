use crate::error::{AppError, AppResult};

#[cfg(windows)]
const TASK_NAME: &str = "TrafficMonitorECC";
#[cfg(windows)]
const LEGACY_RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const LEGACY_RUN_VALUE: &str = "TrafficMonitorRS";

/// Configure or remove the elevated Windows Scheduled Task (`ONLOGON` + `HighestAvailable`)
/// via Task Scheduler XML so laptops run cleanly on battery with no 72h execution time limit.
#[cfg(windows)]
pub fn set_auto_start(enabled: bool) -> AppResult<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use windows::Win32::System::Threading::CREATE_NO_WINDOW;

    remove_legacy_hkcu_run();

    if enabled {
        let exe_path = std::env::current_exe()?;
        let exe_str = exe_path.display().to_string();
        let work_dir = exe_path
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let xml = build_task_xml(&exe_str, &work_dir, &current_user_id());
        let tmp_xml = std::env::temp_dir().join(format!(
            "traffic-monitor-ecc-task-{}.xml",
            std::process::id()
        ));
        write_utf16le_bom(&tmp_xml, &xml)?;
        let xml_path = tmp_xml.display().to_string();
        let output = Command::new("schtasks.exe")
            .args(["/Create", "/TN", TASK_NAME, "/XML", &xml_path, "/F"])
            .creation_flags(CREATE_NO_WINDOW.0)
            .output();
        let _ = std::fs::remove_file(&tmp_xml);
        let output = output?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(AppError::Win32(format!("schtasks /Create 失败: {stderr}")));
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
            return Err(AppError::Win32(format!("schtasks /Delete 失败: {stderr}")));
        }
        Ok(())
    }
}

#[cfg(windows)]
fn write_utf16le_bom(path: &std::path::Path, content: &str) -> std::io::Result<()> {
    let mut bytes = Vec::with_capacity(2 + content.len() * 2);
    bytes.extend_from_slice(&[0xFF, 0xFE]);
    for unit in content.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    std::fs::write(path, bytes)
}

#[cfg(windows)]
fn current_user_id() -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    let domain = std::env::var("USERDOMAIN").unwrap_or_default();
    if !domain.is_empty() && !user.is_empty() {
        format!("{domain}\\{user}")
    } else {
        user
    }
}

#[cfg(windows)]
fn build_task_xml(exe_path: &str, work_dir: &str, user_id: &str) -> String {
    let exe = escape_xml(exe_path);
    let dir = escape_xml(work_dir);
    let user_elem = if user_id.is_empty() {
        String::new()
    } else {
        format!("\n      <UserId>{}</UserId>", escape_xml(user_id))
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">{user_elem}
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{exe}</Command>
      <WorkingDirectory>{dir}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"#
    )
}

#[cfg(windows)]
fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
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
