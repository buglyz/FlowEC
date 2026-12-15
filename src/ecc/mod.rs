pub mod config;
pub mod controller;
pub mod logic;
pub mod nl5;
pub mod pawnio;
pub mod types;
pub mod watchdog;

use std::sync::Arc;

use chrono::Local;

use self::config::EccConfig;
use self::controller::{FanControllerHandle, SharedEccState};
use self::logic::valid_strategy;
use self::types::{CONTROL_MODE_CURVE, CONTROL_MODE_TARGET, FanPanelState, FanUiSnapshot, Point};
use self::watchdog::HeartbeatHandle;

/// Cloneable thread-safe handle to the embedded ECC fan controller state.
/// Allows both `AppController` and the modeless `FanControlWindow` to read/mutate state
/// without `RefCell` re-entrancy conflicts.
#[derive(Clone)]
pub struct EccClient {
    shared: Arc<SharedEccState>,
}

impl EccClient {
    pub fn ui_snapshot(&self) -> FanUiSnapshot {
        let cfg = self.shared.config_snapshot();
        let latest = self.shared.latest_snapshot();
        let (cpu_rpm, gpu_rpm) = self.shared.rpms_snapshot();
        let ordered_presets = cfg.ordered_presets();
        let preset_speed_ranges = ordered_presets
            .iter()
            .map(|(k, _)| {
                cfg.presets
                    .get(k)
                    .map(|p| {
                        let min_s = p
                            .curve
                            .iter()
                            .map(|pt| pt[1].round() as i32)
                            .min()
                            .unwrap_or(0);
                        let max_s = p
                            .curve
                            .iter()
                            .map(|pt| pt[1].round() as i32)
                            .max()
                            .unwrap_or(100);
                        (min_s.clamp(0, 100), max_s.clamp(0, 100))
                    })
                    .unwrap_or((0, 100))
            })
            .collect();
        FanUiSnapshot {
            speed_percent: latest.speed,
            cpu_rpm,
            gpu_rpm,
            ec_cpu_temp_c: self.shared.ec_cpu_temp_c(),
            mode: latest.mode,
            active_preset_key: cfg.active_preset.clone(),
            active_preset_label: cfg.active_preset_label(),
            control_mode: cfg.control_mode.clone(),
            target_temp: cfg.target_temp,
            manual_enabled: cfg.manual_enabled,
            manual_speed: cfg.manual_speed,
            oem_released: self.shared.is_oem_released(),
            hardware_ready: self.shared.is_hardware_ready(),
            hardware_error: self.shared.hardware_error(),
            presets: ordered_presets,
            preset_speed_ranges,
        }
    }

    pub fn panel_state(&self, history_minutes: i64) -> FanPanelState {
        let cutoff = if history_minutes > 0 {
            Some(Local::now() - chrono::Duration::minutes(history_minutes))
        } else {
            None
        };
        let (cpu_rpm, gpu_rpm) = self.shared.rpms_snapshot();
        FanPanelState {
            config: self.shared.config_snapshot(),
            latest: self.shared.latest_snapshot(),
            cpu_rpm,
            gpu_rpm,
            history: self.shared.history_since(cutoff),
            oem_released: self.shared.is_oem_released(),
            hardware_ready: self.shared.is_hardware_ready(),
            hardware_error: self.shared.hardware_error(),
        }
    }

    pub fn apply_preset(&self, key: &str) -> Result<EccConfig, String> {
        self.shared.update_config(|cfg| {
            if cfg.apply_preset(key) {
                Ok(())
            } else {
                Err(format!("预设 {key} 不存在"))
            }
        })
    }

    pub fn save_preset(&self, key: &str) -> Result<EccConfig, String> {
        self.shared.update_config(|cfg| {
            if cfg.save_preset(key) {
                Ok(())
            } else {
                Err(format!("预设 {key} 不存在"))
            }
        })
    }

    pub fn add_preset(&self, label: &str) -> Result<EccConfig, String> {
        self.shared.update_config(|cfg| {
            if cfg.add_preset(label) {
                Ok(())
            } else {
                Err("请输入有效的挡位名称".to_owned())
            }
        })
    }

    pub fn restore_preset(&self, key: &str) -> Result<EccConfig, String> {
        self.shared.update_config(|cfg| {
            if cfg.restore_preset(key) {
                Ok(())
            } else {
                Err("仅内置挡位支持恢复默认".to_owned())
            }
        })
    }

    pub fn delete_preset(&self, key: &str) -> Result<EccConfig, String> {
        self.shared.update_config(|cfg| {
            if cfg.delete_preset(key) {
                Ok(())
            } else {
                Err("内置挡位不可删除".to_owned())
            }
        })
    }

    pub fn set_control_mode(&self, mode: &str) -> Result<EccConfig, String> {
        let target_mode = if mode == CONTROL_MODE_TARGET {
            CONTROL_MODE_TARGET
        } else {
            CONTROL_MODE_CURVE
        };
        self.shared.update_config(|cfg| {
            cfg.control_mode = target_mode.to_owned();
            cfg.manual_enabled = false;
            Ok(())
        })
    }

    pub fn set_manual(&self, enabled: bool, speed: i32) -> Result<EccConfig, String> {
        let clamped = speed.clamp(0, 100);
        self.shared.update_config(|cfg| {
            cfg.manual_enabled = enabled;
            cfg.manual_speed = clamped;
            Ok(())
        })
    }

    pub fn update_curve(&self, curve: Vec<Point>) -> Result<EccConfig, String> {
        self.shared.update_config(|cfg| {
            cfg.curve = curve;
            Ok(())
        })
    }

    pub fn reset_to_balanced_curve(&self) -> Result<EccConfig, String> {
        self.shared.update_config(|cfg| {
            let balanced_curve = cfg
                .presets
                .get("balanced")
                .map(|p| p.curve.clone())
                .ok_or_else(|| "未找到平衡挡位".to_owned())?;
            cfg.curve = balanced_curve;
            Ok(())
        })
    }

    pub fn update_strategy(&self, strategy: &str) -> Result<EccConfig, String> {
        if !valid_strategy(strategy) {
            return Err("无效的合成策略".to_owned());
        }
        self.shared.update_config(|cfg| {
            cfg.strategy = strategy.to_owned();
            Ok(())
        })
    }

    pub fn update_target_params(
        &self,
        temp: f64,
        hysteresis: f64,
        kp: f64,
    ) -> Result<EccConfig, String> {
        self.shared.update_config(|cfg| {
            cfg.target_temp = temp;
            cfg.target_hysteresis = hysteresis;
            cfg.target_kp = kp;
            Ok(())
        })
    }

    pub fn update_time_entry(&self, minutes: i32) -> Result<EccConfig, String> {
        let clamped = minutes.clamp(1, 480);
        self.shared.update_config(|cfg| {
            cfg.time_entry = clamped.to_string();
            Ok(())
        })
    }

    pub fn release_to_oem(&self) {
        self.shared.release_to_oem();
    }

    pub fn reclaim_from_oem(&self) {
        self.shared.reclaim_from_oem();
    }
}

/// High-level embedded ECC fan controller facade owned by `AppController`.
pub struct EccManager {
    shared: Arc<SharedEccState>,
    controller: FanControllerHandle,
    heartbeat: HeartbeatHandle,
    config_corrupted: bool,
}

impl EccManager {
    pub fn start() -> Self {
        let state_dir = EccConfig::state_dir();
        let config_path = EccConfig::config_path();
        let (cfg, config_corrupted) = EccConfig::load_or_default(&config_path);

        let shared = SharedEccState::new(cfg, config_path);
        let controller = FanControllerHandle::spawn(Arc::clone(&shared));
        let heartbeat = HeartbeatHandle::start(&state_dir, Arc::clone(&shared));

        Self {
            shared,
            controller,
            heartbeat,
            config_corrupted,
        }
    }

    pub fn client(&self) -> EccClient {
        EccClient {
            shared: Arc::clone(&self.shared),
        }
    }

    pub fn config_corrupted(&self) -> bool {
        self.config_corrupted
    }

    pub fn feed_temperatures(&self, cpu_c: Option<f32>, gpu_c: Option<f32>) {
        self.shared.update_external_temps(cpu_c, gpu_c);
    }

    pub fn ui_snapshot(&self) -> FanUiSnapshot {
        self.client().ui_snapshot()
    }

    pub fn apply_preset(&self, key: &str) {
        if let Err(err) = self.client().apply_preset(key) {
            tracing::warn!("切换风扇预设失败: {err}");
        }
    }

    pub fn set_control_mode(&self, mode: &str) {
        if let Err(err) = self.client().set_control_mode(mode) {
            tracing::warn!("切换风扇控制模式失败: {err}");
        }
    }

    pub fn set_manual_speed(&self, speed: i32) {
        if let Err(err) = self.client().set_manual(true, speed) {
            tracing::warn!("设置手动风扇转速失败: {err}");
        }
    }

    pub fn release_to_oem(&self) {
        self.client().release_to_oem();
    }

    pub fn reclaim_from_oem(&self) {
        self.client().reclaim_from_oem();
    }

    pub fn has_write_failure(&self) -> bool {
        self.shared.has_write_failure()
    }

    pub fn shutdown(&mut self) {
        self.controller.stop();
        self.heartbeat.stop();
    }
}

impl Drop for EccManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}
