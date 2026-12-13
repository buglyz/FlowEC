use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::Local;
use serde::{Deserialize, Serialize};

use super::logic::{normalize_target_config, valid_control_mode, valid_strategy};
use super::types::{
    APP_NAME, CONTROL_MODE_CURVE, CURVE_POINTS, CURVE_SPEED_MAX, CURVE_SPEED_MIN, CURVE_TEMP_MAX,
    CURVE_TEMP_MIN, DEFAULT_CURVE, DEFAULT_STRATEGY, DEFAULT_TARGET_BIAS, DEFAULT_TARGET_DOWN_STEP,
    DEFAULT_TARGET_HYSTERESIS, DEFAULT_TARGET_KP, DEFAULT_TARGET_MAX, DEFAULT_TARGET_MIN,
    DEFAULT_TARGET_TEMP, DEFAULT_TARGET_UP_STEP, Point, TargetConfig, builtin_presets,
    deserialize_curve,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresetConfig {
    pub label: String,
    #[serde(deserialize_with = "deserialize_curve")]
    pub curve: Vec<Point>,
    pub strategy: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EccConfig {
    #[serde(deserialize_with = "deserialize_curve")]
    pub curve: Vec<Point>,
    pub strategy: String,
    pub control_mode: String,
    pub target_temp: f64,
    pub target_hysteresis: f64,
    pub target_kp: f64,
    pub target_bias: i32,
    pub target_min: i32,
    pub target_max: i32,
    pub target_up_step: i32,
    pub target_down_step: i32,
    pub theme: String,
    pub time_entry: String,
    pub minimize: i32,
    pub manual_enabled: bool,
    pub manual_speed: i32,
    pub active_preset: String,
    pub presets: BTreeMap<String, PresetConfig>,
}

impl Default for EccConfig {
    fn default() -> Self {
        Self {
            curve: DEFAULT_CURVE.to_vec(),
            strategy: DEFAULT_STRATEGY.to_owned(),
            control_mode: CONTROL_MODE_CURVE.to_owned(),
            target_temp: DEFAULT_TARGET_TEMP,
            target_hysteresis: DEFAULT_TARGET_HYSTERESIS,
            target_kp: DEFAULT_TARGET_KP,
            target_bias: DEFAULT_TARGET_BIAS,
            target_min: DEFAULT_TARGET_MIN,
            target_max: DEFAULT_TARGET_MAX,
            target_up_step: DEFAULT_TARGET_UP_STEP,
            target_down_step: DEFAULT_TARGET_DOWN_STEP,
            theme: "light".to_owned(),
            time_entry: "30".to_owned(),
            minimize: 1,
            manual_enabled: false,
            manual_speed: 60,
            active_preset: "balanced".to_owned(),
            presets: default_presets_map(),
        }
    }
}

impl EccConfig {
    pub fn state_dir() -> PathBuf {
        if let Ok(local) = std::env::var("LOCALAPPDATA")
            && !local.is_empty()
        {
            return PathBuf::from(local).join(APP_NAME);
        }
        crate::config::AppConfig::data_dir().join(APP_NAME)
    }

    pub fn config_path() -> PathBuf {
        Self::state_dir().join("config.json")
    }

    pub fn load_or_default(path: &Path) -> (Self, bool) {
        let Ok(raw) = fs::read_to_string(path) else {
            return (Self::default().normalized(), false);
        };
        match serde_json::from_str::<Self>(&raw) {
            Ok(cfg) => (cfg.normalized(), false),
            Err(err) => {
                tracing::warn!("ECC config corrupted ({err}), backing up and using defaults");
                let ts = Local::now().format("%Y%m%d-%H%M%S");
                let backup = path.with_extension(format!("json.corrupted.{ts}"));
                let _ = fs::rename(path, backup);
                (Self::default().normalized(), true)
            }
        }
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, &body)?;
        replace_config_file(&tmp, path)
    }

    pub fn target_config(&self) -> TargetConfig {
        TargetConfig {
            temp: self.target_temp,
            hysteresis: self.target_hysteresis,
            kp: self.target_kp,
            bias: self.target_bias,
            min: self.target_min,
            max: self.target_max,
            up_step: self.target_up_step,
            down_step: self.target_down_step,
        }
    }

    pub fn manual_speed_opt(&self) -> Option<i32> {
        if self.manual_enabled {
            Some(self.manual_speed.clamp(0, 100))
        } else {
            None
        }
    }

    pub fn normalized(mut self) -> Self {
        self.curve = normalize_curve(&self.curve);
        if !valid_strategy(&self.strategy) {
            self.strategy = DEFAULT_STRATEGY.to_owned();
        }
        if !valid_control_mode(&self.control_mode) {
            self.control_mode = CONTROL_MODE_CURVE.to_owned();
        }
        let target = normalize_target_config(self.target_config());
        self.target_temp = target.temp;
        self.target_hysteresis = target.hysteresis;
        self.target_kp = target.kp;
        self.target_bias = target.bias;
        self.target_min = target.min;
        self.target_max = target.max;
        self.target_up_step = target.up_step;
        self.target_down_step = target.down_step;

        if self.theme != "dark" {
            self.theme = "light".to_owned();
        }
        let minutes = self.time_entry.trim().parse::<i32>().unwrap_or(30);
        self.time_entry = minutes.clamp(1, 480).to_string();
        self.manual_speed = self.manual_speed.clamp(0, 100);
        self.presets = normalize_presets(self.presets);
        if !self.presets.contains_key(&self.active_preset) {
            self.active_preset = "balanced".to_owned();
        }
        self
    }

    pub fn apply_preset(&mut self, key: &str) -> bool {
        let Some(preset) = self.presets.get(key).cloned() else {
            return false;
        };
        self.active_preset = key.to_owned();
        self.curve = preset.curve;
        self.strategy = preset.strategy;
        self.control_mode = CONTROL_MODE_CURVE.to_owned();
        self.manual_enabled = false;
        true
    }

    pub fn save_preset(&mut self, key: &str) -> bool {
        let Some(existing) = self.presets.get_mut(key) else {
            return false;
        };
        existing.curve = normalize_curve(&self.curve);
        existing.strategy = self.strategy.clone();
        self.active_preset = key.to_owned();
        true
    }

    pub fn add_preset(&mut self, label: &str) -> bool {
        let clean = sanitize_label(label);
        if clean.is_empty() {
            return false;
        }
        let mut idx = 1usize;
        let key = loop {
            let candidate = format!("custom{idx}");
            if !self.presets.contains_key(&candidate) {
                break candidate;
            }
            idx += 1;
        };
        self.presets.insert(
            key.clone(),
            PresetConfig {
                label: clean,
                curve: normalize_curve(&self.curve),
                strategy: self.strategy.clone(),
            },
        );
        self.active_preset = key;
        true
    }

    pub fn restore_preset(&mut self, key: &str) -> bool {
        let Some(def) = builtin_preset_config(key) else {
            return false;
        };
        self.presets.insert(key.to_owned(), def.clone());
        if self.active_preset == key {
            self.curve = def.curve;
            self.strategy = def.strategy;
            self.control_mode = CONTROL_MODE_CURVE.to_owned();
        }
        true
    }

    pub fn delete_preset(&mut self, key: &str) -> bool {
        if is_builtin_preset(key) || self.presets.remove(key).is_none() {
            return false;
        }
        if self.active_preset == key {
            let _ = self.apply_preset("balanced");
        }
        true
    }

    pub fn ordered_presets(&self) -> Vec<(String, String)> {
        let mut out = Vec::with_capacity(self.presets.len());
        for key in ["silent", "balanced", "performance"] {
            if let Some(p) = self.presets.get(key) {
                out.push((key.to_owned(), p.label.clone()));
            }
        }
        for (k, p) in &self.presets {
            if !is_builtin_preset(k) {
                out.push((k.clone(), p.label.clone()));
            }
        }
        out
    }

    pub fn active_preset_label(&self) -> String {
        self.presets
            .get(&self.active_preset)
            .map(|p| p.label.clone())
            .unwrap_or_else(|| self.active_preset.clone())
    }
}

fn replace_config_file(tmp: &Path, path: &Path) -> io::Result<()> {
    match fs::rename(tmp, path) {
        Ok(()) => Ok(()),
        Err(first_error) if !path.exists() => Err(first_error),
        Err(_) => {
            let backup = config_backup_path(path);
            fs::rename(path, &backup)?;
            match fs::rename(tmp, path) {
                Ok(()) => {
                    let _ = fs::remove_file(backup);
                    Ok(())
                }
                Err(replace_error) => match fs::rename(&backup, path) {
                    Ok(()) => {
                        let _ = fs::remove_file(tmp);
                        Err(replace_error)
                    }
                    Err(restore_error) => Err(io::Error::other(format!(
                        "配置替换失败: {replace_error}; 旧配置仍保存在 {}，恢复失败: {restore_error}",
                        backup.display()
                    ))),
                },
            }
        }
    }
}

fn config_backup_path(path: &Path) -> PathBuf {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    path.with_file_name(format!(
        "{name}.backup-{}-{timestamp}",
        std::process::id()
    ))
}

pub fn is_builtin_preset(key: &str) -> bool {
    matches!(key, "silent" | "balanced" | "performance")
}

fn builtin_preset_config(key: &str) -> Option<PresetConfig> {
    builtin_presets()
        .into_iter()
        .find(|p| p.key == key)
        .map(|p| PresetConfig {
            label: p.label,
            curve: p.curve,
            strategy: p.strategy,
        })
}

fn default_presets_map() -> BTreeMap<String, PresetConfig> {
    let mut map = BTreeMap::new();
    for p in builtin_presets() {
        map.insert(
            p.key,
            PresetConfig {
                label: p.label,
                curve: p.curve,
                strategy: p.strategy,
            },
        );
    }
    map
}

pub fn normalize_curve(raw: &[Point]) -> Vec<Point> {
    if raw.len() != CURVE_POINTS {
        return DEFAULT_CURVE.to_vec();
    }
    let mut points = Vec::with_capacity(CURVE_POINTS);
    for &[t, s] in raw {
        if !t.is_finite() || !s.is_finite() {
            return DEFAULT_CURVE.to_vec();
        }
        let temp = (t.clamp(CURVE_TEMP_MIN, CURVE_TEMP_MAX) * 10.0).round() / 10.0;
        let speed = (s.clamp(CURVE_SPEED_MIN, CURVE_SPEED_MAX) * 10.0).round() / 10.0;
        points.push([temp, speed]);
    }
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    for i in 1..points.len() {
        if points[i][0] <= points[i - 1][0] {
            let next = ((points[i - 1][0] + 0.5).min(CURVE_TEMP_MAX) * 10.0).round() / 10.0;
            if next <= points[i - 1][0] {
                return DEFAULT_CURVE.to_vec();
            }
            points[i][0] = next;
        }
    }
    points
}

fn normalize_presets(raw: BTreeMap<String, PresetConfig>) -> BTreeMap<String, PresetConfig> {
    let defaults = default_presets_map();
    let mut out = BTreeMap::new();
    for (key, preset) in raw {
        if key.is_empty() {
            continue;
        }
        let def = defaults.get(&key);
        let fallback_strategy = def.map(|d| d.strategy.as_str()).unwrap_or(DEFAULT_STRATEGY);
        let label_src = if preset.label.trim().is_empty() {
            def.map(|d| d.label.as_str()).unwrap_or(key.as_str())
        } else {
            preset.label.as_str()
        };
        let label = sanitize_label(label_src);
        let final_label = if label.is_empty() { key.clone() } else { label };
        let strategy = if valid_strategy(&preset.strategy) {
            preset.strategy
        } else {
            fallback_strategy.to_owned()
        };
        out.insert(
            key,
            PresetConfig {
                label: final_label,
                curve: normalize_curve(&preset.curve),
                strategy,
            },
        );
    }
    for (key, def) in defaults {
        out.entry(key).or_insert(def);
    }
    out
}

fn sanitize_label(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(24)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn unique_test_config_path() -> (PathBuf, PathBuf) {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "traffic-monitor-ecc-config-{}-{id}",
            std::process::id()
        ));
        let path = root.join("config.json");
        (root, path)
    }

    #[test]
    fn normalizes_duplicate_temps_and_preserves_builtins() {
        let cfg = EccConfig {
            curve: vec![
                [50.0, 30.0],
                [50.0, 40.0],
                [70.0, 60.0],
                [80.0, 85.0],
                [90.0, 100.0],
            ],
            presets: BTreeMap::new(),
            ..EccConfig::default()
        };
        let norm = cfg.normalized();
        assert!(norm.curve[1][0] > norm.curve[0][0]);
        assert!(norm.presets.contains_key("silent"));
        assert!(norm.presets.contains_key("balanced"));
        assert!(norm.presets.contains_key("performance"));
    }

    #[test]
    fn custom_preset_lifecycle_works() {
        let mut cfg = EccConfig::default();
        assert!(cfg.add_preset("游戏"));
        assert_eq!(cfg.active_preset, "custom1");
        assert!(!cfg.delete_preset("balanced"));
        assert!(cfg.delete_preset("custom1"));
        assert_eq!(cfg.active_preset, "balanced");
    }

    #[test]
    fn saved_web_settings_survive_config_reload() {
        let (root, path) = unique_test_config_path();
        let cfg = EccConfig {
            target_temp: 71.0,
            theme: "dark".to_owned(),
            manual_enabled: true,
            manual_speed: 76,
            ..EccConfig::default()
        };

        let save_result = cfg.save_to(&path);
        assert!(save_result.is_ok(), "save failed: {save_result:?}");

        let (loaded, was_corrupted) = EccConfig::load_or_default(&path);
        assert!(!was_corrupted);
        assert_eq!(loaded.target_temp, 71.0);
        assert_eq!(loaded.theme, "dark");
        assert!(loaded.manual_enabled);
        assert_eq!(loaded.manual_speed, 76);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn failed_config_replacement_preserves_the_previous_file() {
        let (root, path) = unique_test_config_path();
        let create_result = fs::create_dir_all(&root);
        assert!(
            create_result.is_ok(),
            "create directory failed: {create_result:?}"
        );
        let write_result = fs::write(&path, "previous-settings");
        assert!(write_result.is_ok(), "write failed: {write_result:?}");

        let missing_tmp = root.join("missing.json.tmp");
        let replace_result = replace_config_file(&missing_tmp, &path);
        assert!(replace_result.is_err());
        let previous_settings = fs::read_to_string(&path);
        assert_eq!(previous_settings.ok().as_deref(), Some("previous-settings"));
        let backup_left_behind = fs::read_dir(&root).ok().is_some_and(|entries| {
            entries
                .flatten()
                .any(|entry| entry.file_name().to_string_lossy().contains(".backup-"))
        });
        assert!(!backup_left_behind, "unexpected config backup remains");

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn corrupt_config_is_backed_up_before_defaults_are_returned() {
        let (root, path) = unique_test_config_path();
        let create_result = fs::create_dir_all(&root);
        assert!(
            create_result.is_ok(),
            "create directory failed: {create_result:?}"
        );
        let write_result = fs::write(&path, "{ invalid json");
        assert!(write_result.is_ok(), "write failed: {write_result:?}");

        let (loaded, was_corrupted) = EccConfig::load_or_default(&path);
        assert!(was_corrupted);
        assert_eq!(loaded.target_temp, EccConfig::default().target_temp);
        let backup_found = fs::read_dir(&root).ok().is_some_and(|entries| {
            entries.flatten().any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("config.json.corrupted.")
            })
        });
        assert!(backup_found, "corrupt config backup was not created");

        let _ = fs::remove_dir_all(root);
    }
}
