use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use chrono::{DateTime, Local};

use super::config::EccConfig;
use super::logic::{
    FanControlPriority, clamp_speed, combine_temps, fan_control_priority, interpolate_curve,
    panic_release_reached, target_control_step,
};
use super::nl5;
use super::pawnio::{PawnIoDevice, discover_module_path};
use super::types::{
    CONTROL_MODE_TARGET, HEARTBEAT_INTERVAL_SECS, HISTORY_MAX_SAMPLES, HYSTERESIS_TEMP,
    HistorySample, LatestSnapshot, NO_TEMP_FAILSAFE_CYCLES, RuntimePathsInfo, SAFETY_RELEASE_VALUE,
    SAMPLES_PER_CYCLE,
};

const POLL_INTERVAL: Duration = Duration::from_secs(1);
const LOOP_DRIFT_TOLERANCE: Duration = Duration::from_secs(5);
const EXPECTED_CYCLE_JITTER: Duration = Duration::from_millis(1300);

pub struct SharedEccState {
    config_path: PathBuf,
    runtime_paths: RuntimePathsInfo,
    cfg: RwLock<EccConfig>,
    latest: RwLock<LatestSnapshot>,
    rpms: RwLock<(Option<u16>, Option<u16>)>,
    ec_cpu_temp: RwLock<Option<f32>>,
    history: RwLock<VecDeque<HistorySample>>,
    ext_temps: Mutex<(Option<f64>, Option<f64>)>,
    version: AtomicU64,
    oem_released: AtomicBool,
    hardware_ready: AtomicBool,
    hardware_error: RwLock<Option<String>>,
    write_failed: AtomicBool,
    stop: AtomicBool,
    nudge_lock: Mutex<u64>,
    nudge_cv: Condvar,
}

impl SharedEccState {
    pub fn new(cfg: EccConfig, config_path: PathBuf, runtime_paths: RuntimePathsInfo) -> Arc<Self> {
        Arc::new(Self {
            config_path,
            runtime_paths,
            cfg: RwLock::new(cfg),
            latest: RwLock::new(LatestSnapshot::default()),
            rpms: RwLock::new((None, None)),
            ec_cpu_temp: RwLock::new(None),
            history: RwLock::new(VecDeque::with_capacity(2048)),
            ext_temps: Mutex::new((None, None)),
            version: AtomicU64::new(1),
            oem_released: AtomicBool::new(false),
            hardware_ready: AtomicBool::new(false),
            hardware_error: RwLock::new(None),
            write_failed: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            nudge_lock: Mutex::new(0),
            nudge_cv: Condvar::new(),
        })
    }

    pub fn runtime_paths(&self) -> RuntimePathsInfo {
        self.runtime_paths.clone()
    }

    pub fn config_snapshot(&self) -> EccConfig {
        self.cfg.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn latest_snapshot(&self) -> LatestSnapshot {
        self.latest.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn rpms_snapshot(&self) -> (Option<u16>, Option<u16>) {
        self.rpms.read().map(|g| *g).unwrap_or((None, None))
    }

    pub fn ec_cpu_temp_c(&self) -> Option<f32> {
        self.ec_cpu_temp.read().ok().and_then(|g| *g)
    }

    pub fn is_oem_released(&self) -> bool {
        self.oem_released.load(Ordering::Relaxed)
    }

    pub fn is_hardware_ready(&self) -> bool {
        self.hardware_ready.load(Ordering::Relaxed)
    }

    pub fn hardware_error(&self) -> Option<String> {
        self.hardware_error.read().ok().and_then(|g| g.clone())
    }

    fn set_hardware_status(&self, ready: bool, err: Option<String>) {
        self.hardware_ready.store(ready, Ordering::SeqCst);
        if let Ok(mut guard) = self.hardware_error.write() {
            *guard = err;
        }
    }

    pub fn has_write_failure(&self) -> bool {
        self.write_failed.load(Ordering::Relaxed)
    }

    pub fn update_external_temps(&self, cpu_c: Option<f32>, gpu_c: Option<f32>) {
        if let Ok(mut guard) = self.ext_temps.lock() {
            *guard = (cpu_c.map(f64::from), gpu_c.map(f64::from));
        }
    }

    pub fn history_since(&self, cutoff: Option<DateTime<Local>>) -> Vec<HistorySample> {
        let Ok(guard) = self.history.read() else {
            return Vec::new();
        };
        match cutoff {
            Some(since) => guard.iter().filter(|s| s.time >= since).cloned().collect(),
            None => guard.iter().cloned().collect(),
        }
    }

    /// Atomically mutate, normalize, save to disk, and wake the control loop.
    pub fn update_config<F>(&self, mutate: F) -> Result<EccConfig, String>
    where
        F: FnOnce(&mut EccConfig) -> Result<(), String>,
    {
        let mut guard = self
            .cfg
            .write()
            .map_err(|_| "ECC config lock poisoned".to_owned())?;
        let mut next = guard.clone();
        mutate(&mut next)?;
        let normalized = next.normalized();
        normalized
            .save_to(&self.config_path)
            .map_err(|e| format!("保存配置失败: {e}"))?;
        *guard = normalized.clone();
        drop(guard);

        // User actively changed fan config/preset: reclaim control from OEM if previously paused.
        if self.oem_released.swap(false, Ordering::SeqCst) {
            let _ = nl5::set_fan_control_status(0);
        }
        self.version.fetch_add(1, Ordering::SeqCst);
        self.kick();
        Ok(normalized)
    }

    pub fn release_to_oem(&self) {
        self.oem_released.store(true, Ordering::SeqCst);
        self.version.fetch_add(1, Ordering::SeqCst);
        self.kick();
    }

    pub fn reclaim_from_oem(&self) {
        let _ = nl5::set_fan_control_status(0);
        self.oem_released.store(false, Ordering::SeqCst);
        self.version.fetch_add(1, Ordering::SeqCst);
        self.kick();
    }

    pub fn kick(&self) {
        if let Ok(mut seq) = self.nudge_lock.lock() {
            *seq = seq.wrapping_add(1);
            self.nudge_cv.notify_all();
        }
    }

    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.kick();
    }

    pub fn is_loop_healthy(&self, start: DateTime<Local>) -> bool {
        if self.oem_released.load(Ordering::Relaxed) || !self.hardware_ready.load(Ordering::Relaxed)
        {
            return true;
        }
        let now = Local::now();
        let updated = self.latest_snapshot().updated_at;
        let age_secs = (now - updated).num_seconds();
        if age_secs < 30 {
            return true;
        }
        (now - start).num_seconds() < 20
    }

    fn wait_interval(&self, dur: Duration, last_seq: &mut u64) -> bool {
        let Ok(guard) = self.nudge_lock.lock() else {
            thread::sleep(dur);
            return false;
        };
        if *guard != *last_seq {
            *last_seq = *guard;
            return true;
        }
        let Ok((guard, _)) = self.nudge_cv.wait_timeout(guard, dur) else {
            return false;
        };
        if *guard != *last_seq {
            *last_seq = *guard;
            true
        } else {
            false
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn record_sample(
        &self,
        cpu: Option<f64>,
        gpu: Option<f64>,
        target_temp: Option<f64>,
        speed: i32,
        rpms: (Option<u16>, Option<u16>),
        mode: &str,
        last_ec_write: DateTime<Local>,
    ) {
        let now = Local::now();
        let primary_rpm = rpms.0.or(rpms.1);
        if let Ok(mut r) = self.rpms.write() {
            *r = rpms;
        }
        if let Ok(mut latest) = self.latest.write() {
            *latest = LatestSnapshot {
                cpu,
                gpu,
                target_temp,
                speed: Some(speed),
                actual_rpm: primary_rpm,
                mode: mode.to_owned(),
                updated_at: now,
                last_ec_write,
            };
        }
        if let Ok(mut hist) = self.history.write() {
            if hist.len() >= HISTORY_MAX_SAMPLES {
                let _ = hist.pop_front();
            }
            hist.push_back(HistorySample {
                time: now,
                cpu,
                gpu,
                target_temp,
                speed,
                actual_rpm: primary_rpm,
            });
        }
    }
}

pub struct FanControllerHandle {
    worker: Option<JoinHandle<()>>,
    shared: Arc<SharedEccState>,
}

impl FanControllerHandle {
    pub fn spawn(shared: Arc<SharedEccState>) -> Self {
        let shared_bg = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("ecc-fan-controller".to_owned())
            .spawn(move || run_control_loop(shared_bg))
            .ok();
        Self { worker, shared }
    }

    pub fn stop(&mut self) {
        self.shared.request_stop();
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for FanControllerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

fn try_open_pawnio(shared: &SharedEccState) -> Option<PawnIoDevice> {
    let Some(path) = discover_module_path() else {
        shared.set_hardware_status(false, Some("缺少 pawnio/LpcACPIEC.bin".to_owned()));
        return None;
    };
    match PawnIoDevice::open(&path) {
        Ok(dev) => {
            tracing::info!("PawnIO EC 已就绪: {}", path.display());
            shared.set_hardware_status(true, None);
            if let Some(status) = nl5::fan_control_status()
                && status != 0
            {
                if nl5::set_fan_control_status(0) {
                    tracing::info!("已将 NL5 FanControlStatus 置 0，避免原厂 daemon 争抢 EC");
                } else {
                    tracing::warn!("无法写入 NL5 FanControlStatus");
                }
            }
            Some(dev)
        }
        Err(err) => {
            tracing::warn!("PawnIO 初始化失败（将自动重试）: {err}");
            shared.set_hardware_status(false, Some(err));
            None
        }
    }
}

fn run_control_loop(shared: Arc<SharedEccState>) {
    let mut device = try_open_pawnio(&shared);
    let mut last_open_retry = Instant::now();

    let mut nudge_seq = shared.nudge_lock.lock().map(|g| *g).unwrap_or(0);
    if shared.wait_interval(POLL_INTERVAL, &mut nudge_seq) && shared.stop.load(Ordering::Relaxed) {
        release_on_exit(device.as_ref());
        return;
    }

    let init_cfg = shared.config_snapshot();
    let mut current_speed = init_cfg.manual_speed_opt().unwrap_or(40);
    let mut applied = false;
    let mut last_write_inst = Instant::now();
    let mut last_write_dt = Local::now();
    let mut last_oem_check = Instant::now();

    if let Some(manual) = init_cfg.manual_speed_opt()
        && !shared.is_oem_released()
        && let Some(ref dev) = device
        && dev.write_fan_speed(manual)
    {
        current_speed = manual;
        applied = true;
        last_write_inst = Instant::now();
        last_write_dt = Local::now();
        shared.write_failed.store(false, Ordering::Relaxed);
    }

    let mut cycle_start = Instant::now();
    let mut last_committed_temp: Option<f64> = None;
    let mut last_applied_version = 0u64;
    let mut no_temp_cycles = 0usize;
    let mut failsafe = false;
    let mut safety_hold = false;
    let expected_cycle = POLL_INTERVAL * (SAMPLES_PER_CYCLE as u32) + EXPECTED_CYCLE_JITTER;

    while !shared.stop.load(Ordering::Relaxed) {
        if device.is_none() && last_open_retry.elapsed() >= Duration::from_secs(5) {
            last_open_retry = Instant::now();
            device = try_open_pawnio(&shared);
        }
        let hw_ok = device.is_some();

        let mut cycle_temps = Vec::with_capacity(SAMPLES_PER_CYCLE);
        let mut interrupted = false;
        let mut max_cpu = -1.0_f64;
        let mut max_gpu = -1.0_f64;

        let cfg = shared.config_snapshot();
        let oem_paused = shared.is_oem_released();
        let mode_label = if oem_paused {
            "oem".to_owned()
        } else if failsafe || safety_hold {
            "safety".to_owned()
        } else {
            mode_name(&cfg)
        };

        for _ in 0..SAMPLES_PER_CYCLE {
            if shared.stop.load(Ordering::Relaxed) {
                release_on_exit(device.as_ref());
                return;
            }

            // Periodic OEM ownership check every 5s.
            if hw_ok
                && !shared.is_oem_released()
                && last_oem_check.elapsed() >= Duration::from_secs(5)
            {
                last_oem_check = Instant::now();
                if nl5::fan_control_status() == Some(1) {
                    tracing::warn!(
                        "检测到原厂 ControlCenter 重新接管风扇控制，ECC 暂停写入并释放 0xFF"
                    );
                    shared.oem_released.store(true, Ordering::SeqCst);
                    if let Some(ref dev) = device {
                        let _ = dev.release_fans();
                    }
                    applied = false;
                    interrupted = true;
                    break;
                }
            }

            let ec_cpu = device.as_ref().and_then(PawnIoDevice::read_cpu_temp);
            if let Ok(mut guard) = shared.ec_cpu_temp.write() {
                *guard = ec_cpu.map(|v| v as f32);
            }
            let (ext_cpu, ext_gpu) = shared.ext_temps.lock().map(|g| *g).unwrap_or((None, None));
            let cpu_temp = ec_cpu.or(ext_cpu);
            let gpu_temp = ext_gpu;

            if let Some(c) = cpu_temp
                && c > max_cpu
            {
                max_cpu = c;
            }
            if let Some(g) = gpu_temp
                && g > max_gpu
            {
                max_gpu = g;
            }

            let target_temp = combine_temps(&cfg.strategy, cpu_temp, gpu_temp);
            if let Some(t) = target_temp {
                cycle_temps.push(t);
            }

            let rpms = device
                .as_ref()
                .map(PawnIoDevice::read_fan_rpms)
                .unwrap_or((None, None));

            shared.record_sample(
                cpu_temp,
                gpu_temp,
                target_temp,
                if shared.is_oem_released() {
                    SAFETY_RELEASE_VALUE
                } else {
                    current_speed
                },
                rpms,
                &mode_label,
                last_write_dt,
            );

            if shared.wait_interval(POLL_INTERVAL, &mut nudge_seq) {
                if shared.stop.load(Ordering::Relaxed) {
                    release_on_exit(device.as_ref());
                    return;
                }
                interrupted = true;
                break;
            }
        }

        // If OEM mode is active, release once and skip EC speed writes.
        if shared.is_oem_released() {
            if applied {
                if let Some(ref dev) = device {
                    let _ = dev.release_fans();
                }
                applied = false;
                last_write_inst = Instant::now();
                last_write_dt = Local::now();
            }
            last_committed_temp = None;
            safety_hold = false;
            failsafe = false;
            cycle_start = Instant::now();
            continue;
        }

        let Some(ref dev) = device else {
            cycle_start = Instant::now();
            continue;
        };

        let elapsed = cycle_start.elapsed();
        let drifted = elapsed.abs_diff(expected_cycle) > LOOP_DRIFT_TOLERANCE;
        let heartbeat_due =
            last_write_inst.elapsed() >= Duration::from_secs(HEARTBEAT_INTERVAL_SECS);
        let cfg = shared.config_snapshot();
        let cur_version = shared.version.load(Ordering::SeqCst);
        let mut avg_temp: Option<f64> = None;
        let mut target = current_speed;

        let panic_now = fan_control_priority(cfg.manual_speed_opt().is_some(), max_cpu, max_gpu)
            == FanControlPriority::ThermalSafetyRelease;
        if panic_now {
            if !safety_hold {
                tracing::warn!(
                    "高温保护触发: CPU={max_cpu:.1} GPU={max_gpu:.1}，释放 EC 上限 0xFF"
                );
            }
            safety_hold = true;
        }

        if safety_hold {
            if panic_now || !panic_release_reached(max_cpu, max_gpu) {
                target = SAFETY_RELEASE_VALUE;
                last_committed_temp = None;
                no_temp_cycles = 0;
                failsafe = false;
                if max_cpu >= 0.0 || max_gpu >= 0.0 {
                    avg_temp = Some(max_cpu.max(max_gpu));
                }
            } else {
                safety_hold = false;
                tracing::info!("高温保护解除: CPU={max_cpu:.1} GPU={max_gpu:.1}");
                if current_speed > 100 {
                    current_speed = 100;
                }
            }
        }

        if !safety_hold {
            if let Some(manual) = cfg.manual_speed_opt() {
                target = manual;
                last_committed_temp = None;
                no_temp_cycles = 0;
                failsafe = false;
            } else if cfg.control_mode == CONTROL_MODE_TARGET && !cycle_temps.is_empty() {
                no_temp_cycles = 0;
                failsafe = false;
                let ctrl_temp = if max_cpu >= 0.0 || max_gpu >= 0.0 {
                    max_cpu.max(max_gpu)
                } else {
                    average(&cycle_temps)
                };
                avg_temp = Some(ctrl_temp);
                target =
                    target_control_step(current_speed, ctrl_temp, cfg.target_config(), applied);
                last_committed_temp = None;
            } else if !cycle_temps.is_empty() {
                if no_temp_cycles >= NO_TEMP_FAILSAFE_CYCLES {
                    tracing::info!("温度数据恢复，重新接管风扇控制");
                }
                no_temp_cycles = 0;
                failsafe = false;
                let avg = average(&cycle_temps);
                avg_temp = Some(avg);
                let temp_settled = last_committed_temp
                    .is_some_and(|last| (avg - last).abs() < HYSTERESIS_TEMP)
                    && last_applied_version == cur_version;
                if temp_settled && !(drifted || heartbeat_due) {
                    cycle_start = Instant::now();
                    continue;
                }
                target = clamp_speed(interpolate_curve(&cfg.curve, avg));
            } else {
                if interrupted {
                    cycle_start = Instant::now();
                    continue;
                }
                no_temp_cycles += 1;
                if no_temp_cycles == NO_TEMP_FAILSAFE_CYCLES && !failsafe {
                    failsafe = true;
                    if applied {
                        tracing::warn!("连续 {no_temp_cycles} 个周期无有效温度，释放 EC 交还固件");
                        let _ = dev.release_fans();
                        applied = false;
                        last_write_inst = Instant::now();
                        last_write_dt = Local::now();
                    }
                    shared.write_failed.store(true, Ordering::Relaxed);
                }
                cycle_start = Instant::now();
                continue;
            }
        }

        let version_changed = last_applied_version != cur_version;
        if !applied || target != current_speed || drifted || heartbeat_due || version_changed {
            if shared.stop.load(Ordering::Relaxed) {
                release_on_exit(device.as_ref());
                return;
            }
            if dev.write_fan_speed(target) {
                applied = true;
                current_speed = target;
                last_write_inst = Instant::now();
                last_write_dt = Local::now();
                last_applied_version = cur_version;
                shared.write_failed.store(false, Ordering::Relaxed);
                if let Some(t) = avg_temp {
                    last_committed_temp = Some(t);
                }
                tracing::debug!(
                    "EC 风扇转速已写入: target={target} drifted={drifted} heartbeat={heartbeat_due}"
                );
            } else {
                last_committed_temp = None;
                shared.write_failed.store(true, Ordering::Relaxed);
                tracing::warn!("EC 风扇转速写入失败: target={target}");
            }
        }
        cycle_start = Instant::now();
    }

    release_on_exit(device.as_ref());
}

fn release_on_exit(device: Option<&PawnIoDevice>) {
    if let Some(dev) = device {
        tracing::info!("退出风扇控制器，释放 EC 上限 0xFF/0xFF");
        let _ = dev.release_fans();
    }
}

fn mode_name(cfg: &EccConfig) -> String {
    if cfg.manual_enabled {
        "manual".to_owned()
    } else if cfg.control_mode == CONTROL_MODE_TARGET {
        CONTROL_MODE_TARGET.to_owned()
    } else {
        format!("auto:{}", cfg.strategy)
    }
}

fn average(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.iter().sum::<f64>() / (values.len() as f64)
}
