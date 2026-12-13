use super::types::{
    CONTROL_MODE_CURVE, CONTROL_MODE_TARGET, CPU_WEIGHT, CURVE_SPEED_MAX, CURVE_SPEED_MIN,
    DEFAULT_TARGET_DOWN_STEP, DEFAULT_TARGET_HYSTERESIS, DEFAULT_TARGET_KP, DEFAULT_TARGET_MAX,
    DEFAULT_TARGET_TEMP, DEFAULT_TARGET_UP_STEP, PANIC_CPU_TEMP, PANIC_GPU_TEMP,
    PANIC_RELEASE_MARGIN, Point, TargetConfig, builtin_strategies,
};

pub fn valid_strategy(strategy: &str) -> bool {
    builtin_strategies().iter().any(|s| s.key == strategy)
}

pub fn valid_control_mode(mode: &str) -> bool {
    mode == CONTROL_MODE_CURVE || mode == CONTROL_MODE_TARGET
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FanControlPriority {
    ThermalSafetyRelease,
    Manual,
    Automatic,
}

/// Thermal protection always takes priority, including when a manual speed is configured.
pub fn fan_control_priority(
    manual_enabled: bool,
    max_cpu: f64,
    max_gpu: f64,
) -> FanControlPriority {
    if panic_temp_reached(max_cpu, max_gpu) {
        FanControlPriority::ThermalSafetyRelease
    } else if manual_enabled {
        FanControlPriority::Manual
    } else {
        FanControlPriority::Automatic
    }
}

pub fn interpolate_curve(curve: &[Point], temp: f64) -> f64 {
    if curve.is_empty() {
        return 0.0;
    }
    if curve.len() == 1 {
        return curve[0][1];
    }

    let strictly_increasing = curve.windows(2).all(|w| w[1][0] > w[0][0]);
    if strictly_increasing {
        return interpolate_sorted(curve, temp);
    }

    let mut sorted = curve.to_vec();
    sorted.sort_by(|a, b| a[0].total_cmp(&b[0]));
    interpolate_sorted(&sorted, temp)
}

fn interpolate_sorted(points: &[Point], temp: f64) -> f64 {
    let Some(first) = points.first() else {
        return 0.0;
    };
    let Some(last) = points.last() else {
        return 0.0;
    };
    if temp <= first[0] {
        return first[1];
    }
    if temp >= last[0] {
        return last[1];
    }
    for pair in points.windows(2) {
        let (t1, s1) = (pair[0][0], pair[0][1]);
        let (t2, s2) = (pair[1][0], pair[1][1]);
        if t1 <= temp && temp <= t2 {
            if (t2 - t1).abs() < f64::EPSILON {
                return s2;
            }
            return s1 + (temp - t1) / (t2 - t1) * (s2 - s1);
        }
    }
    last[1]
}

pub fn combine_temps(strategy: &str, cpu: Option<f64>, gpu: Option<f64>) -> Option<f64> {
    match (cpu, gpu) {
        (None, None) => None,
        (Some(c), None) => Some(c),
        (None, Some(g)) => Some(g),
        (Some(c), Some(g)) => match strategy {
            "cpu" => Some(c),
            "gpu" => Some(g),
            "max" => Some(c.max(g)),
            _ => Some((c - g) * CPU_WEIGHT + g),
        },
    }
}

pub fn clamp_speed(speed: f64) -> i32 {
    speed.round().clamp(CURVE_SPEED_MIN, CURVE_SPEED_MAX) as i32
}

pub fn normalize_target_config(mut t: TargetConfig) -> TargetConfig {
    if t.temp == 0.0 && t.hysteresis == 0.0 && t.kp == 0.0 && t.max == 0 {
        return TargetConfig::default();
    }
    if t.temp == 0.0 || !t.temp.is_finite() {
        t.temp = DEFAULT_TARGET_TEMP;
    }
    t.temp = t.temp.clamp(40.0, 95.0);

    if t.hysteresis == 0.0 || !t.hysteresis.is_finite() {
        t.hysteresis = DEFAULT_TARGET_HYSTERESIS;
    }
    t.hysteresis = t.hysteresis.clamp(1.0, 10.0);

    if t.kp == 0.0 || !t.kp.is_finite() {
        t.kp = DEFAULT_TARGET_KP;
    }
    t.kp = t.kp.clamp(1.0, 20.0);

    t.bias = t.bias.clamp(0, 100);
    t.min = t.min.clamp(0, 100);
    if t.max <= 0 {
        t.max = DEFAULT_TARGET_MAX;
    }
    t.max = t.max.clamp(t.min, 100);
    if t.up_step <= 0 {
        t.up_step = DEFAULT_TARGET_UP_STEP;
    }
    if t.down_step <= 0 {
        t.down_step = DEFAULT_TARGET_DOWN_STEP;
    }
    t.up_step = t.up_step.clamp(1, 100);
    t.down_step = t.down_step.clamp(1, 100);
    t
}

pub fn target_control_step(current: i32, temp: f64, cfg: TargetConfig, applied: bool) -> i32 {
    let base = if applied { current } else { cfg.bias };
    if (temp - cfg.temp).abs() <= cfg.hysteresis {
        return base.clamp(0, 100);
    }

    let raw = f64::from(cfg.bias) + cfg.kp * (temp - cfg.temp);
    let mut desired = (raw.round() as i32).clamp(cfg.min, cfg.max);
    if desired > base {
        if desired - base > cfg.up_step {
            desired = base + cfg.up_step;
        }
    } else if desired < base && base - desired > cfg.down_step {
        desired = base - cfg.down_step;
    }
    desired.clamp(0, 100)
}

pub fn panic_temp_reached(max_cpu: f64, max_gpu: f64) -> bool {
    max_cpu >= PANIC_CPU_TEMP || max_gpu >= PANIC_GPU_TEMP
}

pub fn panic_release_reached(max_cpu: f64, max_gpu: f64) -> bool {
    max_cpu < PANIC_CPU_TEMP - PANIC_RELEASE_MARGIN
        && max_gpu < PANIC_GPU_TEMP - PANIC_RELEASE_MARGIN
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ecc::types::DEFAULT_CURVE;

    #[test]
    fn interpolates_curve_boundaries_and_midpoint() {
        assert!((interpolate_curve(&DEFAULT_CURVE, 20.0) - 30.0).abs() < 1e-6);
        assert!((interpolate_curve(&DEFAULT_CURVE, 95.0) - 100.0).abs() < 1e-6);
        assert!((interpolate_curve(&DEFAULT_CURVE, 62.5) - 50.0).abs() < 1e-6);
    }

    #[test]
    fn interpolation_handles_empty_single_and_unsorted_curves() {
        assert_eq!(interpolate_curve(&[], 50.0), 0.0);
        assert_eq!(interpolate_curve(&[[60.0, 75.0]], 20.0), 75.0);
        assert_eq!(
            interpolate_curve(&[[80.0, 90.0], [40.0, 30.0]], 60.0),
            60.0
        );
    }

    #[test]
    fn combines_temps_per_strategy() {
        let weighted = combine_temps("weighted", Some(80.0), Some(60.0));
        assert!(weighted.is_some_and(|v| (v - 74.0).abs() < 1e-6));
        assert_eq!(combine_temps("max", Some(70.0), Some(82.0)), Some(82.0));
        assert_eq!(combine_temps("cpu", Some(70.0), Some(82.0)), Some(70.0));
        assert_eq!(combine_temps("gpu", Some(70.0), Some(82.0)), Some(82.0));
        assert_eq!(combine_temps("weighted", None, None), None);
    }

    #[test]
    fn target_control_respects_deadband_and_step_limits() {
        let cfg = TargetConfig::default();
        assert_eq!(target_control_step(50, 68.0, cfg, true), 50);
        assert_eq!(target_control_step(50, 80.0, cfg, true), 80);
        assert_eq!(target_control_step(80, 50.0, cfg, true), 70);
    }

    #[test]
    fn panic_thresholds_use_hysteresis() {
        assert!(panic_temp_reached(92.0, 60.0));
        assert!(panic_temp_reached(70.0, 87.0));
        assert!(!panic_release_reached(88.0, 70.0));
        assert!(panic_release_reached(86.0, 81.0));
    }

    #[test]
    fn thermal_safety_release_overrides_manual_control() {
        assert_eq!(
            fan_control_priority(true, 92.0, 40.0),
            FanControlPriority::ThermalSafetyRelease
        );
        assert_eq!(
            fan_control_priority(true, 70.0, 87.0),
            FanControlPriority::ThermalSafetyRelease
        );
        assert_eq!(
            fan_control_priority(true, 91.9, 86.9),
            FanControlPriority::Manual
        );
        assert_eq!(
            fan_control_priority(false, 70.0, 60.0),
            FanControlPriority::Automatic
        );
    }
}
