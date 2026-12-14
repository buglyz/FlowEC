//! PawnIO ACPI EC access (`LpcACPIEC.bin`) for Hasee QNLXS / NL5 laptops.
//! Direct Win32 `DeviceIoControl` implementation with SHA-256 verification and `Global\Access_EC` mutex.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// LpcACPIEC.bin from PawnIO.Modules 0.2.11 (LGPL-2.1).
pub const MODULE_SHA256: &str = "c38fd116e7aff4d1fdb0a494e296be0a6708e5a22fc72f14587442fb7f8f7906";

/// Embedded copy of `LpcACPIEC.bin` so the compiled binary runs standalone as a single `.exe`.
pub const EMBEDDED_LPC_ACPI_EC: &[u8] = include_bytes!("../../assets/pawnio/LpcACPIEC.bin");

/// Discover an optional external `LpcACPIEC.bin` override next to the executable or working dir.
pub fn discover_module_path() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("pawnio").join("LpcACPIEC.bin"));
        candidates.push(dir.join("assets").join("pawnio").join("LpcACPIEC.bin"));
        candidates.push(dir.join("LpcACPIEC.bin"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("assets").join("pawnio").join("LpcACPIEC.bin"));
        candidates.push(cwd.join("pawnio").join("LpcACPIEC.bin"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

pub fn verify_module_bytes(data: &[u8]) -> Result<(), String> {
    let digest = Sha256::digest(data);
    let hex = encode_hex(&digest);
    if !hex.eq_ignore_ascii_case(MODULE_SHA256) {
        return Err(format!(
            "PawnIO 模块哈希不符: got {hex}, want {MODULE_SHA256}"
        ));
    }
    Ok(())
}

pub fn load_verified_module(path: &Path) -> Result<Vec<u8>, String> {
    let data = std::fs::read(path).map_err(|e| format!("读取 PawnIO 模块失败: {e}"))?;
    verify_module_bytes(&data)?;
    Ok(data)
}

/// Load `LpcACPIEC.bin` from an external override path if present, otherwise use the embedded copy.
pub fn load_default_verified_module() -> Result<(Vec<u8>, String), String> {
    if let Some(path) = discover_module_path() {
        let data = load_verified_module(&path)?;
        return Ok((data, path.display().to_string()));
    }
    verify_module_bytes(EMBEDDED_LPC_ACPI_EC)?;
    Ok((
        EMBEDDED_LPC_ACPI_EC.to_vec(),
        "embedded:LpcACPIEC.bin".to_owned(),
    ))
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use std::sync::Mutex;
    use std::thread;
    use std::time::Duration;

    use windows::Win32::Foundation::{
        CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0,
        WAIT_TIMEOUT,
    };
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::IO::DeviceIoControl;
    use windows::Win32::System::Threading::{
        CREATE_NO_WINDOW, CreateMutexW, ReleaseMutex, WaitForSingleObject,
    };
    use windows::core::PCWSTR;

    use crate::ecc::types::{
        EC_FAN_RELEASE, EC_REG_CPU_TEMP, EC_REG_FAN1, EC_REG_FAN1_RPM_HIGH, EC_REG_FAN1_RPM_LOW,
        EC_REG_FAN2, EC_REG_FAN2_RPM_HIGH, EC_REG_FAN2_RPM_LOW,
    };
    use crate::win32::to_wide;

    use super::load_verified_module;

    const PAWN_DEVICE_TYPE: u32 = 41394 << 16;
    const IOCTL_LOAD_BIN: u32 = PAWN_DEVICE_TYPE | (0x821 << 2);
    const IOCTL_EXECUTE: u32 = PAWN_DEVICE_TYPE | (0x841 << 2);

    const FN_NAME_LEN: usize = 32;
    const EC_CMD_PORT: u8 = 0x66;
    const EC_DATA_PORT: u8 = 0x62;
    const EC_CMD_READ: u8 = 0x80;
    const EC_CMD_WRITE: u8 = 0x81;
    const EC_OBF: u8 = 0x01;
    const EC_IBF: u8 = 0x02;

    struct InnerState {
        obf_used: Option<bool>,
    }

    pub struct PawnIoDevice {
        handle: HANDLE,
        ec_mutex: HANDLE,
        state: Mutex<InnerState>,
    }

    // SAFETY: All Win32 handles are protected by `self.state` Mutex during IO operations
    // and closed once on Drop.
    unsafe impl Send for PawnIoDevice {}
    unsafe impl Sync for PawnIoDevice {}

    impl PawnIoDevice {
        pub fn open_default() -> Result<(Self, String), String> {
            let (module, source) = load_default_verified_module()?;
            let dev = Self::open_with_bytes(&module)?;
            Ok((dev, source))
        }

        fn open_with_bytes(module: &[u8]) -> Result<Self, String> {
            let handle = match open_pawn_device() {
                Ok(h) => h,
                Err(_) => {
                    start_pawnio_service();
                    thread::sleep(Duration::from_millis(500));
                    open_pawn_device().map_err(|e| format!("打开 PawnIO 设备失败: {e}"))?
                }
            };

            if let Err(err) = device_io_control(handle, IOCTL_LOAD_BIN, module, &mut []) {
                // SAFETY: Closing freshly opened device handle on initialization error.
                let _ = unsafe { CloseHandle(handle) };
                return Err(format!("加载 LpcACPIEC.bin 失败: {err}"));
            }

            let ec_mutex = match acquire_ec_mutex() {
                Ok(m) => m,
                Err(err) => {
                    // SAFETY: Closing device handle on mutex acquisition error.
                    let _ = unsafe { CloseHandle(handle) };
                    return Err(err);
                }
            };

            Ok(Self {
                handle,
                ec_mutex,
                state: Mutex::new(InnerState { obf_used: None }),
            })
        }

        pub fn read_ec(&self, reg: u8) -> Result<u8, String> {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| "PawnIO 锁已中毒".to_owned())?;

            for _attempt in 0..5 {
                let mut s0 = self.port_read(EC_CMD_PORT)?;
                if (s0 & EC_OBF) != 0 {
                    let _ = self.port_read(EC_DATA_PORT);
                    spin();
                    s0 = self.port_read(EC_CMD_PORT).unwrap_or(s0);
                }
                if (s0 & EC_IBF) != 0 {
                    spin();
                    continue;
                }
                self.port_write(EC_CMD_PORT, EC_CMD_READ)?;
                if let Ok(s1) = self.port_read(EC_CMD_PORT)
                    && (s1 & EC_IBF) != 0
                {
                    spin();
                    continue;
                }
                self.port_write(EC_DATA_PORT, reg)?;
                if self.wait_read_ready(&mut guard.obf_used) {
                    return self.port_read(EC_DATA_PORT);
                }
                spin();
            }
            Err(format!("EC 读取 0x{reg:02X} 超时"))
        }

        pub fn write_ec(&self, reg: u8, val: u8) -> Result<(), String> {
            let _guard = self
                .state
                .lock()
                .map_err(|_| "PawnIO 锁已中毒".to_owned())?;

            for _attempt in 0..5 {
                if !self.wait_ibf_clear() {
                    continue;
                }
                self.port_write(EC_CMD_PORT, EC_CMD_WRITE)?;
                if !self.wait_ibf_clear() {
                    continue;
                }
                self.port_write(EC_DATA_PORT, reg)?;
                if !self.wait_ibf_clear() {
                    continue;
                }
                self.port_write(EC_DATA_PORT, val)?;
                return Ok(());
            }
            Err(format!("EC 写入 0x{reg:02X}=0x{val:02X} 超时"))
        }

        pub fn read_cpu_temp(&self) -> Option<f64> {
            let raw = self.read_ec(EC_REG_CPU_TEMP).ok()?;
            if (10..=115).contains(&raw) {
                Some(f64::from(raw))
            } else {
                None
            }
        }

        pub fn read_fan_rpms(&self) -> (Option<u16>, Option<u16>) {
            let cpu = self.read_u16_le(EC_REG_FAN1_RPM_LOW, EC_REG_FAN1_RPM_HIGH);
            let gpu = self.read_u16_le(EC_REG_FAN2_RPM_LOW, EC_REG_FAN2_RPM_HIGH);
            (cpu, gpu)
        }

        pub fn write_fan_speed(&self, speed: i32) -> bool {
            let val = if speed >= 0xFF {
                EC_FAN_RELEASE
            } else {
                speed.clamp(0, 100) as u8
            };
            let ok1 = self.write_ec(EC_REG_FAN1, val).is_ok();
            let ok2 = self.write_ec(EC_REG_FAN2, val).is_ok();
            ok1 && ok2
        }

        pub fn release_fans(&self) -> bool {
            let ok1 = self.write_ec(EC_REG_FAN1, EC_FAN_RELEASE).is_ok();
            let ok2 = self.write_ec(EC_REG_FAN2, EC_FAN_RELEASE).is_ok();
            ok1 && ok2
        }

        fn read_u16_le(&self, reg_lo: u8, reg_hi: u8) -> Option<u16> {
            let lo = self.read_ec(reg_lo).ok()?;
            let hi = self.read_ec(reg_hi).ok()?;
            let rpm = u16::from_le_bytes([lo, hi]);
            if rpm == 0xFFFF { None } else { Some(rpm) }
        }

        fn execute(&self, name: &str, args: &[i64], out_len: usize) -> Result<Vec<i64>, String> {
            let mut input = vec![0u8; FN_NAME_LEN + args.len() * 8];
            let name_bytes = name.as_bytes();
            let copy_len = name_bytes.len().min(FN_NAME_LEN - 1);
            input[..copy_len].copy_from_slice(&name_bytes[..copy_len]);
            for (idx, &arg) in args.iter().enumerate() {
                let offset = FN_NAME_LEN + idx * 8;
                input[offset..offset + 8].copy_from_slice(&(arg as u64).to_le_bytes());
            }

            let out_bytes_len = (out_len * 8).max(8);
            let mut output = vec![0u8; out_bytes_len];
            let returned = device_io_control(self.handle, IOCTL_EXECUTE, &input, &mut output)
                .map_err(|e| format!("PawnIO 执行 {name} 失败: {e}"))?;

            let count = ((returned as usize) / 8).min(out_len);
            let mut res = vec![0i64; out_len];
            for (i, slot) in res.iter_mut().enumerate().take(count) {
                let offset = i * 8;
                let mut chunk = [0u8; 8];
                chunk.copy_from_slice(&output[offset..offset + 8]);
                *slot = u64::from_le_bytes(chunk) as i64;
            }
            Ok(res)
        }

        fn port_read(&self, port: u8) -> Result<u8, String> {
            let res = self.execute("ioctl_pio_read", &[i64::from(port)], 1)?;
            Ok((res.first().copied().unwrap_or(0) & 0xFF) as u8)
        }

        fn port_write(&self, port: u8, val: u8) -> Result<(), String> {
            let _ = self.execute("ioctl_pio_write", &[i64::from(port), i64::from(val)], 0)?;
            Ok(())
        }

        fn wait_ibf_clear(&self) -> bool {
            for _ in 0..2000 {
                let Ok(st) = self.port_read(EC_CMD_PORT) else {
                    return false;
                };
                if (st & EC_IBF) == 0 {
                    return true;
                }
                spin();
            }
            false
        }

        fn wait_read_ready(&self, obf_used: &mut Option<bool>) -> bool {
            if obf_used.unwrap_or(true) {
                for _ in 0..5 {
                    let Ok(st) = self.port_read(EC_CMD_PORT) else {
                        return false;
                    };
                    if (st & EC_OBF) != 0 {
                        *obf_used = Some(true);
                        return true;
                    }
                    spin();
                }
                *obf_used = Some(false);
            }
            self.wait_ibf_clear()
        }
    }

    impl Drop for PawnIoDevice {
        fn drop(&mut self) {
            if !self.ec_mutex.is_invalid() {
                // SAFETY: Releasing and closing owned `Global\Access_EC` mutex handle.
                unsafe {
                    let _ = ReleaseMutex(self.ec_mutex);
                    let _ = CloseHandle(self.ec_mutex);
                }
                self.ec_mutex = HANDLE::default();
            }
            if !self.handle.is_invalid() {
                // SAFETY: Closing owned PawnIO device handle.
                let _ = unsafe { CloseHandle(self.handle) };
                self.handle = HANDLE::default();
            }
        }
    }

    fn spin() {
        thread::sleep(Duration::from_micros(100));
    }

    fn open_pawn_device() -> Result<HANDLE, String> {
        let path_w = to_wide(r"\\?\GLOBALROOT\Device\PawnIO");
        // SAFETY: Opening kernel device node with NUL-terminated UTF-16 path.
        let handle = unsafe {
            CreateFileW(
                PCWSTR(path_w.as_ptr()),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                HANDLE::default(),
            )
        }
        .map_err(|e| e.to_string())?;
        if handle.is_invalid() {
            return Err("invalid PawnIO handle".to_owned());
        }
        Ok(handle)
    }

    fn start_pawnio_service() {
        let out = Command::new("sc.exe")
            .args(["start", "PawnIO"])
            .creation_flags(CREATE_NO_WINDOW.0)
            .output();
        match out {
            Ok(res) if res.status.success() => tracing::info!("已启动 PawnIO 服务"),
            Ok(res) => tracing::warn!(
                "启动 PawnIO 服务返回 {:?}: {}",
                res.status.code(),
                String::from_utf8_lossy(&res.stdout).trim()
            ),
            Err(err) => tracing::warn!("无法执行 sc.exe start PawnIO: {err}"),
        }
    }

    fn acquire_ec_mutex() -> Result<HANDLE, String> {
        let name_w = to_wide(r"Global\Access_EC");
        // SAFETY: Creating/opening global ACPI EC coordination mutex.
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(name_w.as_ptr())) }
            .map_err(|e| format!("创建 Access_EC 互斥体失败: {e}"))?;
        // SAFETY: Waiting up to 2s on valid mutex handle so retry loop stays responsive.
        let wait = unsafe { WaitForSingleObject(handle, 2_000) };
        if wait != WAIT_OBJECT_0 && wait != WAIT_ABANDONED {
            // SAFETY: Closing handle on failed wait.
            let _ = unsafe { CloseHandle(handle) };
            if wait == WAIT_TIMEOUT {
                return Err("EC 互斥体被占用（请先退出旧版 ecc）".to_owned());
            }
            return Err(format!("等待 Access_EC 互斥体失败: {:?}", wait));
        }
        Ok(handle)
    }

    fn device_io_control(
        handle: HANDLE,
        code: u32,
        input: &[u8],
        output: &mut [u8],
    ) -> Result<u32, String> {
        let mut returned = 0u32;
        let in_ptr = if input.is_empty() {
            None
        } else {
            Some(input.as_ptr().cast::<c_void>())
        };
        let out_ptr = if output.is_empty() {
            None
        } else {
            Some(output.as_mut_ptr().cast::<c_void>())
        };
        // SAFETY: Pointers and lengths match `input` / `output` slices for synchronous IOCTL.
        unsafe {
            DeviceIoControl(
                handle,
                code,
                in_ptr,
                input.len() as u32,
                out_ptr,
                output.len() as u32,
                Some(&mut returned),
                None,
            )
        }
        .map_err(|e| e.to_string())?;
        Ok(returned)
    }
}

#[cfg(windows)]
pub use win::PawnIoDevice;

#[cfg(not(windows))]
pub struct PawnIoDevice;

#[cfg(not(windows))]
impl PawnIoDevice {
    pub fn open_default() -> Result<(Self, String), String> {
        Err("PawnIO is only supported on Windows".to_owned())
    }

    pub fn read_cpu_temp(&self) -> Option<f64> {
        None
    }

    pub fn read_fan_rpms(&self) -> (Option<u16>, Option<u16>) {
        (None, None)
    }

    pub fn write_fan_speed(&self, _speed: i32) -> bool {
        false
    }

    pub fn release_fans(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::{EMBEDDED_LPC_ACPI_EC, verify_module_bytes};

    #[test]
    fn embedded_pawnio_module_matches_expected_sha256() {
        assert_eq!(verify_module_bytes(EMBEDDED_LPC_ACPI_EC), Ok(()));
    }
}
