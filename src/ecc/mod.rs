pub mod config;
pub mod controller;
pub mod dashboard;
pub mod logic;
pub mod nl5;
pub mod pawnio;
pub mod types;
pub mod watchdog;

use std::sync::Arc;

use crate::win32::open_url_or_file;

use self::config::EccConfig;
use self::controller::{FanControllerHandle, SharedEccState};
use self::dashboard::DashboardServer;
use self::pawnio::discover_module_path;
use self::types::{CONTROL_MODE_CURVE, CONTROL_MODE_TARGET, FanUiSnapshot, RuntimePathsInfo};
use self::watchdog::HeartbeatHandle;

/// High-level embedded ECC fan controller facade owned by `AppController`.
pub struct EccManager {
    shared: Arc<SharedEccState>,
    controller: FanControllerHandle,
    heartbeat: HeartbeatHandle,
    dashboard: Option<DashboardServer>,
    config_corrupted: bool,
}

impl EccManager {
    pub fn start() -> Self {
        let state_dir = EccConfig::state_dir();
        let config_path = EccConfig::config_path();
        let (cfg, config_corrupted) = EccConfig::load_or_default(&config_path);
        let module_path = discover_module_path()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let startup_target = std::env::current_exe()
            .map(|p| p.display().to_string())
            .unwrap_or_default();

        let runtime_paths = RuntimePathsInfo {
            state_dir: state_dir.display().to_string(),
            config_file: config_path.display().to_string(),
            pawnio_module: module_path,
            startup_target,
        };

        let shared = SharedEccState::new(cfg, config_path, runtime_paths);
        let controller = FanControllerHandle::spawn(Arc::clone(&shared));
        let heartbeat = HeartbeatHandle::start(&state_dir, Arc::clone(&shared));
        let dashboard = match DashboardServer::start(Arc::clone(&shared)) {
            Ok(srv) => Some(srv),
            Err(err) => {
                tracing::warn!("{err}");
                None
            }
        };

        Self {
            shared,
            controller,
            heartbeat,
            dashboard,
            config_corrupted,
        }
    }

    pub fn config_corrupted(&self) -> bool {
        self.config_corrupted
    }

    pub fn feed_temperatures(&self, cpu_c: Option<f32>, gpu_c: Option<f32>) {
        self.shared.update_external_temps(cpu_c, gpu_c);
    }

    pub fn ui_snapshot(&self) -> FanUiSnapshot {
        let cfg = self.shared.config_snapshot();
        let latest = self.shared.latest_snapshot();
        let (cpu_rpm, gpu_rpm) = self.shared.rpms_snapshot();
        FanUiSnapshot {
            speed_percent: latest.speed,
            cpu_rpm,
            gpu_rpm,
            ec_cpu_temp_c: self.shared.ec_cpu_temp_c(),
            mode: latest.mode,
            active_preset_key: cfg.active_preset.clone(),
            active_preset_label: cfg.active_preset_label(),
            control_mode: cfg.control_mode.clone(),
            manual_enabled: cfg.manual_enabled,
            manual_speed: cfg.manual_speed,
            oem_released: self.shared.is_oem_released(),
            hardware_ready: self.shared.is_hardware_ready(),
            hardware_error: self.shared.hardware_error(),
            dashboard_url: self.dashboard_url().to_owned(),
            presets: cfg.ordered_presets(),
        }
    }

    pub fn dashboard_url(&self) -> &str {
        self.dashboard
            .as_ref()
            .map(DashboardServer::url)
            .unwrap_or("")
    }

    pub fn open_dashboard(&self) {
        let url = self.dashboard_url();
        if !url.is_empty() {
            open_url_or_file(url);
        }
    }

    pub fn apply_preset(&self, key: &str) {
        if let Err(err) = self.shared.update_config(|cfg| {
            if cfg.apply_preset(key) {
                Ok(())
            } else {
                Err(format!("preset {key} not found"))
            }
        }) {
            tracing::warn!("切换风扇预设失败: {err}");
        }
    }

    pub fn set_control_mode(&self, mode: &str) {
        let target_mode = if mode == CONTROL_MODE_TARGET {
            CONTROL_MODE_TARGET
        } else {
            CONTROL_MODE_CURVE
        };
        if let Err(err) = self.shared.update_config(|cfg| {
            cfg.control_mode = target_mode.to_owned();
            cfg.manual_enabled = false;
            Ok(())
        }) {
            tracing::warn!("切换风扇控制模式失败: {err}");
        }
    }

    pub fn set_manual_speed(&self, speed: i32) {
        let clamped = speed.clamp(0, 100);
        if let Err(err) = self.shared.update_config(|cfg| {
            cfg.manual_enabled = true;
            cfg.manual_speed = clamped;
            Ok(())
        }) {
            tracing::warn!("设置手动风扇转速失败: {err}");
        }
    }

    pub fn release_to_oem(&self) {
        self.shared.release_to_oem();
    }

    pub fn reclaim_from_oem(&self) {
        self.shared.reclaim_from_oem();
    }

    pub fn has_write_failure(&self) -> bool {
        self.shared.has_write_failure()
    }

    pub fn shutdown(&mut self) {
        if let Some(mut srv) = self.dashboard.take() {
            srv.stop();
        }
        self.controller.stop();
        self.heartbeat.stop();
    }
}

impl Drop for EccManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}
