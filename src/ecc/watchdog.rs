//! Detached watchdog process ensuring EC fan registers (`0x2C`/`0x2D`) are reset to `0xFF`
//! if the main TrafficMonitor process is forcibly killed or stalls for >30 seconds.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

use chrono::Local;

use super::controller::SharedEccState;
use super::pawnio::{PawnIoDevice, discover_module_path};

pub const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5);
pub const DEFAULT_WATCHDOG_TIMEOUT_SECS: u64 = 30;

/// Check CLI arguments early in `main()`. If `--ecc-watchdog` is present, run the watchdog loop
/// and return `Some(())` so normal UI startup does not execute.
pub fn maybe_run_watchdog_mode() -> bool {
    let args: Vec<String> = std::env::args().collect();
    if !args.iter().any(|a| a == "--ecc-watchdog") {
        return false;
    }

    let mut heartbeat_path = PathBuf::new();
    let mut timeout_secs = DEFAULT_WATCHDOG_TIMEOUT_SECS;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--heartbeat" && i + 1 < args.len() {
            heartbeat_path = PathBuf::from(&args[i + 1]);
            i += 2;
        } else if args[i] == "--timeout" && i + 1 < args.len() {
            timeout_secs = args[i + 1]
                .parse::<u64>()
                .unwrap_or(DEFAULT_WATCHDOG_TIMEOUT_SECS)
                .max(10);
            i += 2;
        } else {
            i += 1;
        }
    }

    run_watchdog_loop(&heartbeat_path, Duration::from_secs(timeout_secs));
    true
}

fn run_watchdog_loop(heartbeat_path: &Path, timeout: Duration) {
    if heartbeat_path.as_os_str().is_empty() {
        return;
    }
    let start = SystemTime::now();
    loop {
        match fs::metadata(heartbeat_path) {
            Err(_) => {
                if start.elapsed().unwrap_or_default() > Duration::from_secs(20) {
                    return;
                }
                thread::sleep(HEARTBEAT_INTERVAL);
            }
            Ok(meta) => {
                let age = meta
                    .modified()
                    .ok()
                    .and_then(|m| SystemTime::now().duration_since(m).ok())
                    .unwrap_or_default();
                if age <= timeout {
                    thread::sleep(HEARTBEAT_INTERVAL);
                    continue;
                }
                tracing::warn!(
                    "ECC 看门狗：心跳已过期 {}s，强制释放 EC 风扇上限 0xFF/0xFF",
                    age.as_secs()
                );
                if let Some(mod_path) = discover_module_path()
                    && let Ok(dev) = PawnIoDevice::open(&mod_path)
                {
                    let _ = dev.release_fans();
                }
                let _ = fs::remove_file(heartbeat_path);
                return;
            }
        }
    }
}

pub struct HeartbeatHandle {
    path: PathBuf,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl HeartbeatHandle {
    pub fn start(state_dir: &Path, shared: Arc<SharedEccState>) -> Self {
        let _ = fs::create_dir_all(state_dir);
        let path = state_dir.join(format!("watchdog-{}.heartbeat", std::process::id()));
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let path_bg = path.clone();

        let _ = fs::write(&path, Local::now().to_rfc3339());
        spawn_detached_watchdog(&path, DEFAULT_WATCHDOG_TIMEOUT_SECS);

        let worker = thread::Builder::new()
            .name("ecc-heartbeat".to_owned())
            .spawn(move || {
                let started = Local::now();
                while !stop_bg.load(Ordering::Relaxed) {
                    if shared.is_loop_healthy(started) {
                        let _ = fs::write(&path_bg, Local::now().to_rfc3339());
                    }
                    for _ in 0..50 {
                        if stop_bg.load(Ordering::Relaxed) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            })
            .ok();

        Self { path, stop, worker }
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        let _ = fs::remove_file(&self.path);
    }
}

impl Drop for HeartbeatHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(windows)]
fn spawn_detached_watchdog(heartbeat_path: &Path, timeout_secs: u64) {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use windows::Win32::System::Threading::{
        CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, DETACHED_PROCESS,
    };

    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let flags = DETACHED_PROCESS.0 | CREATE_NEW_PROCESS_GROUP.0 | CREATE_NO_WINDOW.0;
    let res = Command::new(exe)
        .args([
            "--ecc-watchdog",
            "--heartbeat",
            &heartbeat_path.to_string_lossy(),
            "--timeout",
            &timeout_secs.to_string(),
        ])
        .creation_flags(flags)
        .spawn();
    if let Err(err) = res {
        tracing::warn!("启动 ECC 看门狗进程失败: {err}");
    }
}

#[cfg(not(windows))]
fn spawn_detached_watchdog(_heartbeat_path: &Path, _timeout_secs: u64) {}
