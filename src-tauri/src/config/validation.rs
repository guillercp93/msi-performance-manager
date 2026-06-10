//! Bounds clamping functions for hardware configuration values.
//!
//! These functions clamp user-provided values to safe operational
//! ranges, preventing accidental damage from out-of-bounds settings.
//!
//! # Safety
//!
//! Clamping is a secondary safety layer. Primary validation occurs
//! in [`crate::config::types::Profile::validate`] which rejects
//! invalid values outright. Clamping handles the case where a value
//! arrives from an untrusted or partially-validated source.

use serde::{Deserialize, Serialize};

/// Maximum safe GPU power limit in watts.
///
/// This is a conservative upper bound suitable for laptop GPUs
/// (typically 150 W TDP or less for mobile SKUs).
pub const MAX_GPU_POWER_LIMIT: u32 = 200;

/// Minimum GPU power limit in watts.
pub const MIN_GPU_POWER_LIMIT: u32 = 0;

/// Minimum safe fan RPM.
pub const MIN_FAN_RPM: u32 = 0;

/// Maximum safe fan RPM.
///
/// Laptop fans typically max out between 5 000 and 6 500 RPM.
/// 7 000 RPM is a safe universal ceiling.
pub const MAX_FAN_RPM: u32 = 7_000;

/// Clamp a GPU power limit to [`MIN_GPU_POWER_LIMIT`] .. [`MAX_GPU_POWER_LIMIT`].
///
/// # Example
///
/// ```
/// use msi_perf_manager_lib::config::validation::clamp_gpu_power_limit;
///
/// assert_eq!(clamp_gpu_power_limit(100), 100);
/// assert_eq!(clamp_gpu_power_limit(500), 200); // clamped
/// ```
pub fn clamp_gpu_power_limit(limit: u32) -> u32 {
    limit.clamp(MIN_GPU_POWER_LIMIT, MAX_GPU_POWER_LIMIT)
}

/// Clamp a fan RPM value to [`MIN_FAN_RPM`] .. [`MAX_FAN_RPM`].
///
/// # Example
///
/// ```
/// use msi_perf_manager_lib::config::validation::clamp_fan_rpm;
///
/// assert_eq!(clamp_fan_rpm(3_500), 3_500);
/// assert_eq!(clamp_fan_rpm(10_000), 7_000); // clamped
/// ```
pub fn clamp_fan_rpm(rpm: u32) -> u32 {
    rpm.clamp(MIN_FAN_RPM, MAX_FAN_RPM)
}

/// Clamp a shift mode to known-valid values, defaulting to `"comfort"`.
///
/// Valid shift modes: `eco`, `comfort`, `sport`, `turbo`.
pub fn clamp_shift_mode(mode: &str) -> &'static str {
    match mode {
        "eco" => "eco",
        "comfort" => "comfort",
        "sport" => "sport",
        "turbo" => "turbo",
        _ => "comfort",
    }
}

/// Clamp a fan mode to known-valid values, defaulting to `"auto"`.
///
/// Valid fan modes: `auto`, `silent`, `basic`, `advanced`.
pub fn clamp_fan_mode(mode: &str) -> &'static str {
    match mode {
        "auto" => "auto",
        "silent" => "silent",
        "basic" => "basic",
        "advanced" => "advanced",
        _ => "auto",
    }
}

/// Configuration bounds used for structured clamping decisions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClampBounds {
    pub min_gpu_power: u32,
    pub max_gpu_power: u32,
    pub min_fan_rpm: u32,
    pub max_fan_rpm: u32,
}

impl Default for ClampBounds {
    fn default() -> Self {
        Self {
            min_gpu_power: MIN_GPU_POWER_LIMIT,
            max_gpu_power: MAX_GPU_POWER_LIMIT,
            min_fan_rpm: MIN_FAN_RPM,
            max_fan_rpm: MAX_FAN_RPM,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------
    // GPU power limit clamping
    // ------------------------------------------------------------------

    #[test]
    fn test_clamp_gpu_power_within_bounds() {
        assert_eq!(clamp_gpu_power_limit(100), 100);
        assert_eq!(clamp_gpu_power_limit(150), 150);
    }

    #[test]
    fn test_clamp_gpu_power_at_min() {
        assert_eq!(clamp_gpu_power_limit(0), 0);
    }

    #[test]
    fn test_clamp_gpu_power_below_min() {
        // Below min is clamped to min
        assert_eq!(clamp_gpu_power_limit(0), MIN_GPU_POWER_LIMIT);
    }

    #[test]
    fn test_clamp_gpu_power_above_max() {
        assert_eq!(clamp_gpu_power_limit(500), MAX_GPU_POWER_LIMIT);
    }

    #[test]
    fn test_clamp_gpu_power_at_max() {
        assert_eq!(
            clamp_gpu_power_limit(MAX_GPU_POWER_LIMIT),
            MAX_GPU_POWER_LIMIT
        );
    }

    #[test]
    fn test_clamp_gpu_power_extreme_low() {
        assert_eq!(clamp_gpu_power_limit(u32::MIN), MIN_GPU_POWER_LIMIT);
    }

    #[test]
    fn test_clamp_gpu_power_extreme_high() {
        assert_eq!(clamp_gpu_power_limit(u32::MAX), MAX_GPU_POWER_LIMIT);
    }

    // ------------------------------------------------------------------
    // Fan RPM clamping
    // ------------------------------------------------------------------

    #[test]
    fn test_clamp_fan_rpm_within_bounds() {
        assert_eq!(clamp_fan_rpm(2_500), 2_500);
        assert_eq!(clamp_fan_rpm(5_000), 5_000);
    }

    #[test]
    fn test_clamp_fan_rpm_at_min() {
        assert_eq!(clamp_fan_rpm(0), 0);
    }

    #[test]
    fn test_clamp_fan_rpm_above_max() {
        assert_eq!(clamp_fan_rpm(10_000), MAX_FAN_RPM);
    }

    #[test]
    fn test_clamp_fan_rpm_at_max() {
        assert_eq!(clamp_fan_rpm(MAX_FAN_RPM), MAX_FAN_RPM);
    }

    #[test]
    fn test_clamp_fan_rpm_extreme_high() {
        assert_eq!(clamp_fan_rpm(u32::MAX), MAX_FAN_RPM);
    }

    // ------------------------------------------------------------------
    // Shift mode clamping
    // ------------------------------------------------------------------

    #[test]
    fn test_clamp_shift_mode_valid_values() {
        assert_eq!(clamp_shift_mode("eco"), "eco");
        assert_eq!(clamp_shift_mode("comfort"), "comfort");
        assert_eq!(clamp_shift_mode("sport"), "sport");
        assert_eq!(clamp_shift_mode("turbo"), "turbo");
    }

    #[test]
    fn test_clamp_shift_mode_invalid_defaults() {
        assert_eq!(clamp_shift_mode("invalid"), "comfort");
        assert_eq!(clamp_shift_mode(""), "comfort");
        assert_eq!(clamp_shift_mode("racing"), "comfort");
    }

    // ------------------------------------------------------------------
    // Fan mode clamping
    // ------------------------------------------------------------------

    #[test]
    fn test_clamp_fan_mode_valid_values() {
        assert_eq!(clamp_fan_mode("auto"), "auto");
        assert_eq!(clamp_fan_mode("silent"), "silent");
        assert_eq!(clamp_fan_mode("basic"), "basic");
        assert_eq!(clamp_fan_mode("advanced"), "advanced");
    }

    #[test]
    fn test_clamp_fan_mode_invalid_defaults() {
        assert_eq!(clamp_fan_mode("custom"), "auto");
        assert_eq!(clamp_fan_mode(""), "auto");
        assert_eq!(clamp_fan_mode("loud"), "auto");
    }

    // ------------------------------------------------------------------
    // ClampBounds default
    // ------------------------------------------------------------------

    #[test]
    fn test_clamp_bounds_default() {
        let bounds = ClampBounds::default();
        assert_eq!(bounds.min_gpu_power, MIN_GPU_POWER_LIMIT);
        assert_eq!(bounds.max_gpu_power, MAX_GPU_POWER_LIMIT);
        assert_eq!(bounds.min_fan_rpm, MIN_FAN_RPM);
        assert_eq!(bounds.max_fan_rpm, MAX_FAN_RPM);
    }
}
