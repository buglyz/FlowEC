use chrono::{DateTime, Local};
use serde::{Deserialize, Deserializer, Serialize};

pub const APP_NAME: &str = "FanController";

pub const EC_REG_FAN1: u8 = 0x2C;
pub const EC_REG_FAN2: u8 = 0x2D;
pub const EC_REG_CPU_TEMP: u8 = 0x58;
pub const EC_REG_FAN1_RPM_LOW: u8 = 0xB0;
pub const EC_REG_FAN1_RPM_HIGH: u8 = 0xB1;
pub const EC_REG_FAN2_RPM_LOW: u8 = 0xB2;
pub const EC_REG_FAN2_RPM_HIGH: u8 = 0xB3;
pub const EC_FAN_RELEASE: u8 = 0xFF;

pub const SAMPLES_PER_CYCLE: usize = 6;
pub const HYSTERESIS_TEMP: f64 = 1.5;
pub const PANIC_CPU_TEMP: f64 = 92.0;
pub const PANIC_GPU_TEMP: f64 = 87.0;
pub const PANIC_RELEASE_MARGIN: f64 = 5.0;
pub const SAFETY_RELEASE_VALUE: i32 = 0xFF;
pub const HEARTBEAT_INTERVAL_SECS: u64 = 10;
pub const HISTORY_MAX_SAMPLES: usize = 28_800;
pub const NO_TEMP_FAILSAFE_CYCLES: usize = 3;
pub const CPU_WEIGHT: f64 = 0.7;
pub const CURVE_POINTS: usize = 5;
pub const CURVE_TEMP_MIN: f64 = 30.0;
pub const CURVE_TEMP_MAX: f64 = 100.0;
pub const CURVE_SPEED_MIN: f64 = 0.0;
pub const CURVE_SPEED_MAX: f64 = 100.0;
pub const DEFAULT_STRATEGY: &str = "weighted";

pub const CONTROL_MODE_CURVE: &str = "curve";
pub const CONTROL_MODE_TARGET: &str = "target";

pub const DEFAULT_TARGET_TEMP: f64 = 66.0;
pub const DEFAULT_TARGET_HYSTERESIS: f64 = 4.0;
pub const DEFAULT_TARGET_KP: f64 = 5.0;
pub const DEFAULT_TARGET_BIAS: i32 = 55;
pub const DEFAULT_TARGET_MIN: i32 = 45;
pub const DEFAULT_TARGET_MAX: i32 = 100;
pub const DEFAULT_TARGET_UP_STEP: i32 = 30;
pub const DEFAULT_TARGET_DOWN_STEP: i32 = 10;

pub type Point = [f64; 2];

pub const DEFAULT_CURVE: [Point; CURVE_POINTS] = [
    [40.0, 30.0],
    [55.0, 40.0],
    [70.0, 60.0],
    [80.0, 85.0],
    [90.0, 100.0],
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrategyInfo {
    pub key: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresetInfo {
    pub key: String,
    pub label: String,
    pub curve: Vec<Point>,
    pub strategy: String,
}

pub fn builtin_strategies() -> Vec<StrategyInfo> {
    vec![
        StrategyInfo {
            key: "weighted".to_owned(),
            label: "加权 (0.7·CPU + 0.3·GPU)".to_owned(),
        },
        StrategyInfo {
            key: "max".to_owned(),
            label: "取最大值 max(CPU, GPU)".to_owned(),
        },
        StrategyInfo {
            key: "cpu".to_owned(),
            label: "仅 CPU".to_owned(),
        },
        StrategyInfo {
            key: "gpu".to_owned(),
            label: "仅 GPU".to_owned(),
        },
    ]
}

pub fn builtin_presets() -> Vec<PresetInfo> {
    vec![
        PresetInfo {
            key: "silent".to_owned(),
            label: "静音".to_owned(),
            curve: vec![
                [40.0, 15.0],
                [55.0, 25.0],
                [70.0, 40.0],
                [80.0, 60.0],
                [90.0, 85.0],
            ],
            strategy: "weighted".to_owned(),
        },
        PresetInfo {
            key: "balanced".to_owned(),
            label: "平衡".to_owned(),
            curve: DEFAULT_CURVE.to_vec(),
            strategy: "weighted".to_owned(),
        },
        PresetInfo {
            key: "performance".to_owned(),
            label: "性能".to_owned(),
            curve: vec![
                [40.0, 40.0],
                [55.0, 60.0],
                [65.0, 80.0],
                [75.0, 95.0],
                [85.0, 100.0],
            ],
            strategy: "max".to_owned(),
        },
    ]
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TargetConfig {
    pub temp: f64,
    pub hysteresis: f64,
    pub kp: f64,
    pub bias: i32,
    pub min: i32,
    pub max: i32,
    pub up_step: i32,
    pub down_step: i32,
}

impl Default for TargetConfig {
    fn default() -> Self {
        Self {
            temp: DEFAULT_TARGET_TEMP,
            hysteresis: DEFAULT_TARGET_HYSTERESIS,
            kp: DEFAULT_TARGET_KP,
            bias: DEFAULT_TARGET_BIAS,
            min: DEFAULT_TARGET_MIN,
            max: DEFAULT_TARGET_MAX,
            up_step: DEFAULT_TARGET_UP_STEP,
            down_step: DEFAULT_TARGET_DOWN_STEP,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LatestSnapshot {
    pub cpu: Option<f64>,
    pub gpu: Option<f64>,
    pub target_temp: Option<f64>,
    pub speed: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual_rpm: Option<u16>,
    pub mode: String,
    pub updated_at: DateTime<Local>,
    pub last_ec_write: DateTime<Local>,
}

impl Default for LatestSnapshot {
    fn default() -> Self {
        let now = Local::now();
        Self {
            cpu: None,
            gpu: None,
            target_temp: None,
            speed: None,
            actual_rpm: None,
            mode: "init".to_owned(),
            updated_at: now,
            last_ec_write: now,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct HistorySample {
    pub time: DateTime<Local>,
    pub cpu: Option<f64>,
    pub gpu: Option<f64>,
    pub target_temp: Option<f64>,
    pub speed: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual_rpm: Option<u16>,
}

/// Compact snapshot exposed to TrafficMonitor taskbar/floating/tray UI.
#[derive(Debug, Clone, Default)]
pub struct FanUiSnapshot {
    pub speed_percent: Option<i32>,
    pub cpu_rpm: Option<u16>,
    pub gpu_rpm: Option<u16>,
    pub ec_cpu_temp_c: Option<f32>,
    #[allow(dead_code)]
    pub mode: String,
    pub active_preset_key: String,
    pub active_preset_label: String,
    pub control_mode: String,
    pub target_temp: f64,
    pub manual_enabled: bool,
    pub manual_speed: i32,
    pub oem_released: bool,
    pub hardware_ready: bool,
    pub hardware_error: Option<String>,
    pub presets: Vec<(String, String)>,
    pub preset_speed_ranges: Vec<(i32, i32)>,
}

/// Complete state snapshot used by the native Win32 Fan Control window.
#[derive(Debug, Clone)]
pub struct FanPanelState {
    pub config: super::config::EccConfig,
    pub latest: LatestSnapshot,
    pub cpu_rpm: Option<u16>,
    pub gpu_rpm: Option<u16>,
    pub history: Vec<HistorySample>,
    pub oem_released: bool,
    pub hardware_ready: bool,
    pub hardware_error: Option<String>,
}

/// Deserialize curve points accepting either numeric or string JSON values (matches Go `Point`).
pub fn deserialize_curve<'de, D>(deserializer: D) -> Result<Vec<Point>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw: Vec<Vec<serde_json::Value>> = Vec::deserialize(deserializer)?;
    let mut out = Vec::with_capacity(raw.len());
    for pair in raw {
        if pair.len() != 2 {
            return Err(serde::de::Error::custom(
                "curve point must have exactly 2 values",
            ));
        }
        let t = parse_finite_json_number(&pair[0]).map_err(serde::de::Error::custom)?;
        let s = parse_finite_json_number(&pair[1]).map_err(serde::de::Error::custom)?;
        out.push([t, s]);
    }
    Ok(out)
}

fn parse_finite_json_number(val: &serde_json::Value) -> Result<f64, String> {
    let n = match val {
        serde_json::Value::Number(num) => num
            .as_f64()
            .ok_or_else(|| "invalid JSON number".to_owned())?,
        serde_json::Value::String(s) => s
            .trim()
            .parse::<f64>()
            .map_err(|_| "invalid numeric string".to_owned())?,
        _ => return Err("curve point values must be numbers".to_owned()),
    };
    if !n.is_finite() {
        return Err("curve point values must be finite".to_owned());
    }
    Ok(n)
}
