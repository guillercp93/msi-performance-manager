use serde::{Deserialize, Serialize};

/// A named performance profile with CPU/GPU/fan settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub cpu_governor: String,
    pub cpu_epp: String,
    pub gpu_power_limit: u32,
    pub fan_mode: String,
    pub cooler_boost: bool,
}

/// A fan zone descriptor returned from hardware detection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FanZone {
    pub name: String,
    pub index: u32,
}

/// Capabilities detected at startup by the hardware abstraction layer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareCapabilities {
    pub has_cooler_boost: bool,
    pub supported_governors: Vec<String>,
    pub fan_zones: Vec<FanZone>,
    pub gpu_present: bool,
    /// Fan modes available on this hardware, detected from the
    /// `msi-ec` kernel module's `available_fan_modes` sysfs file.
    /// Falls back to [`VALID_FAN_MODES`] when the file is missing.
    #[serde(default)]
    pub available_fan_modes: Vec<String>,
    /// Whether GPU power limit control is supported on this hardware.
    /// Detected by probing `/proc/driver/nvidia` and common AMD/Intel
    /// hwmon sysfs paths during `read_capabilities()`.
    #[serde(default)]
    pub gpu_power_limit_supported: bool,
    /// The detected sysfs path for the GPU power limit (e.g.,
    /// `/sys/class/drm/card0/device/hwmon/hwmon1/power1_max`).
    /// `None` when the hardware does not support GPU power limiting
    /// or the path could not be determined.
    #[serde(default)]
    pub gpu_power_limit_path: Option<String>,
}

/// Current live system state (sensor snapshot).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemState {
    pub current_profile: String,
    pub cpu_governor: String,
    pub cpu_temp: u32,
    pub gpu_temp: u32,
    pub fan_speed_cpu: u32,
    pub fan_speed_gpu: u32,
    pub cooler_boost: bool,
}

/// Errors that can occur during profile field validation.
#[derive(Debug, Clone, thiserror::Error)]
pub enum ValidationError {
    #[error("invalid governor '{0}': must be one of {1:?}")]
    InvalidGovernor(String, Vec<String>),

    #[error("invalid EPP '{0}': must be one of {1:?}")]
    InvalidEpp(String, Vec<String>),

    #[error("GPU power limit {0} exceeds maximum {1}")]
    PowerLimitExceeded(u32, u32),

    #[error("fan mode '{0}' is not recognized")]
    InvalidFanMode(String),
}

/// Whitelist of valid CPU governors accepted by the system.
pub const VALID_GOVERNORS: &[&str] = &[
    "performance",
    "powersave",
    "schedutil",
    "ondemand",
    "conservative",
];

/// Whitelist of valid Energy Performance Preference values.
pub const VALID_EPP: &[&str] = &[
    "performance",
    "balance_performance",
    "default",
    "balance_power",
    "power",
];

/// Whitelist of valid fan operation modes.
pub const VALID_FAN_MODES: &[&str] = &["auto", "silent", "basic", "advanced"];

impl Profile {
    /// Validate all profile fields against whitelists and numeric bounds.
    ///
    /// Returns `Ok(())` if all fields are valid, or `Err` with a list of
    /// every validation failure found.
    pub fn validate(&self) -> Result<(), Vec<ValidationError>> {
        let mut errors = Vec::new();

        if !VALID_GOVERNORS.contains(&self.cpu_governor.as_str()) {
            errors.push(ValidationError::InvalidGovernor(
                self.cpu_governor.clone(),
                VALID_GOVERNORS.iter().map(|s| s.to_string()).collect(),
            ));
        }

        if !VALID_EPP.contains(&self.cpu_epp.as_str()) {
            errors.push(ValidationError::InvalidEpp(
                self.cpu_epp.clone(),
                VALID_EPP.iter().map(|s| s.to_string()).collect(),
            ));
        }

        if !VALID_FAN_MODES.contains(&self.fan_mode.as_str()) {
            errors.push(ValidationError::InvalidFanMode(self.fan_mode.clone()));
        }

        // GPU power limit: clamp to a safe default maximum of 200 W
        // (model-specific bounds will be applied in PR 2)
        if self.gpu_power_limit > 200 {
            errors.push(ValidationError::PowerLimitExceeded(
                self.gpu_power_limit,
                200,
            ));
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------
    // Governor whitelist tests
    // ------------------------------------------------------------------

    #[test]
    fn test_valid_governor_is_accepted() {
        let profile = Profile {
            name: "Test".into(),
            cpu_governor: "performance".into(),
            cpu_epp: "default".into(),
            gpu_power_limit: 100,
            fan_mode: "auto".into(),
            cooler_boost: false,
        };
        assert!(profile.validate().is_ok());
    }

    #[test]
    fn test_invalid_governor_is_rejected() {
        let profile = Profile {
            name: "Test".into(),
            cpu_governor: "userspace".into(),
            cpu_epp: "default".into(),
            gpu_power_limit: 100,
            fan_mode: "auto".into(),
            cooler_boost: false,
        };
        let err = profile.validate().unwrap_err();
        assert!(err.iter().any(|e| matches!(e, ValidationError::InvalidGovernor(_, _))));
    }

    #[test]
    fn test_all_valid_governors_pass() {
        for &gov in VALID_GOVERNORS {
            let profile = Profile {
                name: "Test".into(),
                cpu_governor: gov.to_string(),
                cpu_epp: "default".into(),
                gpu_power_limit: 100,
                fan_mode: "auto".into(),
                cooler_boost: false,
            };
            assert!(
                profile.validate().is_ok(),
                "governor '{}' should be valid",
                gov
            );
        }
    }

    // ------------------------------------------------------------------
    // EPP whitelist tests
    // ------------------------------------------------------------------

    #[test]
    fn test_invalid_epp_is_rejected() {
        let profile = Profile {
            name: "Test".into(),
            cpu_governor: "performance".into(),
            cpu_epp: "invalid_epp_value".into(),
            gpu_power_limit: 100,
            fan_mode: "auto".into(),
            cooler_boost: false,
        };
        let err = profile.validate().unwrap_err();
        assert!(err.iter().any(|e| matches!(e, ValidationError::InvalidEpp(_, _))));
    }

    #[test]
    fn test_all_valid_epp_values_pass() {
        for &epp in VALID_EPP {
            let profile = Profile {
                name: "Test".into(),
                cpu_governor: "performance".into(),
                cpu_epp: epp.to_string(),
                gpu_power_limit: 100,
                fan_mode: "auto".into(),
                cooler_boost: false,
            };
            assert!(
                profile.validate().is_ok(),
                "EPP '{}' should be valid",
                epp
            );
        }
    }

    // ------------------------------------------------------------------
    // Fan mode tests
    // ------------------------------------------------------------------

    #[test]
    fn test_invalid_fan_mode_is_rejected() {
        let profile = Profile {
            name: "Test".into(),
            cpu_governor: "performance".into(),
            cpu_epp: "default".into(),
            gpu_power_limit: 100,
            fan_mode: "custom".into(),
            cooler_boost: false,
        };
        let err = profile.validate().unwrap_err();
        assert!(err.iter().any(|e| matches!(e, ValidationError::InvalidFanMode(_))));
    }

    #[test]
    fn test_all_valid_fan_modes_pass() {
        for &mode in VALID_FAN_MODES {
            let profile = Profile {
                name: "Test".into(),
                cpu_governor: "performance".into(),
                cpu_epp: "default".into(),
                gpu_power_limit: 100,
                fan_mode: mode.to_string(),
                cooler_boost: false,
            };
            assert!(
                profile.validate().is_ok(),
                "fan mode '{}' should be valid",
                mode
            );
        }
    }

    // ------------------------------------------------------------------
    // Numeric bounds tests
    // ------------------------------------------------------------------

    #[test]
    fn test_gpu_power_limit_within_bounds() {
        let profile = Profile {
            name: "Test".into(),
            cpu_governor: "performance".into(),
            cpu_epp: "default".into(),
            gpu_power_limit: 200,
            fan_mode: "auto".into(),
            cooler_boost: false,
        };
        assert!(profile.validate().is_ok());
    }

    #[test]
    fn test_gpu_power_limit_exceeded() {
        let profile = Profile {
            name: "Test".into(),
            cpu_governor: "performance".into(),
            cpu_epp: "default".into(),
            gpu_power_limit: 250,
            fan_mode: "auto".into(),
            cooler_boost: false,
        };
        let err = profile.validate().unwrap_err();
        assert!(err.iter().any(|e| matches!(e, ValidationError::PowerLimitExceeded(_, _))));
    }

    #[test]
    fn test_zero_gpu_power_limit_is_valid() {
        let profile = Profile {
            name: "Test".into(),
            cpu_governor: "performance".into(),
            cpu_epp: "default".into(),
            gpu_power_limit: 0,
            fan_mode: "auto".into(),
            cooler_boost: false,
        };
        assert!(profile.validate().is_ok());
    }

    // ------------------------------------------------------------------
    // Multiple validation errors
    // ------------------------------------------------------------------

    #[test]
    fn test_multiple_validation_errors() {
        let profile = Profile {
            name: "Bad".into(),
            cpu_governor: "invalid_gov".into(),
            cpu_epp: "invalid_epp".into(),
            gpu_power_limit: 300,
            fan_mode: "bad_mode".into(),
            cooler_boost: false,
        };
        let errs = profile.validate().unwrap_err();
        // Should collect all 4 errors in one pass
        assert_eq!(errs.len(), 4);
    }

    // ------------------------------------------------------------------
    // Serialization / deserialization tests
    // ------------------------------------------------------------------

    #[test]
    fn test_profile_round_trip_serialization() {
        let original = Profile {
            name: "Balanced".into(),
            cpu_governor: "powersave".into(),
            cpu_epp: "balance_power".into(),
            gpu_power_limit: 100,
            fan_mode: "auto".into(),
            cooler_boost: false,
        };

        let json = serde_json::to_string(&original).expect("serialize to JSON");
        let deserialized: Profile = serde_json::from_str(&json).expect("deserialize from JSON");

        assert_eq!(original.name, deserialized.name);
        assert_eq!(original.cpu_governor, deserialized.cpu_governor);
        assert_eq!(original.cpu_epp, deserialized.cpu_epp);
        assert_eq!(original.gpu_power_limit, deserialized.gpu_power_limit);
        assert_eq!(original.fan_mode, deserialized.fan_mode);
        assert_eq!(original.cooler_boost, deserialized.cooler_boost);
    }

    #[test]
    fn test_hardware_capabilities_serialization() {
        let caps = HardwareCapabilities {
            has_cooler_boost: true,
            supported_governors: vec!["performance".into(), "powersave".into()],
            fan_zones: vec![FanZone {
                name: "CPU".into(),
                index: 0,
            }],
            gpu_present: true,
            available_fan_modes: vec![],
            gpu_power_limit_supported: true,
            gpu_power_limit_path: Some("/sys/class/drm/card0/device/hwmon/hwmon1/power1_max".into()),
        };

        let toml_out = toml::to_string(&caps).expect("serialize to TOML");
        let deserialized: HardwareCapabilities =
            toml::from_str(&toml_out).expect("deserialize from TOML");

        assert_eq!(caps.has_cooler_boost, deserialized.has_cooler_boost);
        assert_eq!(caps.supported_governors, deserialized.supported_governors);
        assert_eq!(caps.fan_zones.len(), deserialized.fan_zones.len());
        assert_eq!(caps.gpu_present, deserialized.gpu_present);
        assert_eq!(caps.available_fan_modes, deserialized.available_fan_modes);
        assert_eq!(caps.gpu_power_limit_supported, deserialized.gpu_power_limit_supported);
        assert_eq!(caps.gpu_power_limit_path, deserialized.gpu_power_limit_path);
    }

    #[test]
    fn test_hardware_capabilities_backward_compat() {
        // Old serialized data (without gpu_power_limit_supported) must
        // deserialize with the field defaulting to false.
        let old_toml = r#"
has_cooler_boost = true
supported_governors = ["performance"]
fan_zones = []
gpu_present = false
available_fan_modes = ["auto", "silent"]
"#;
        let caps: HardwareCapabilities = toml::from_str(old_toml)
            .expect("old config without gpu_power_limit_supported should deserialize");
        assert!(!caps.gpu_power_limit_supported, "missing field should default to false");
        assert!(caps.has_cooler_boost);
        assert_eq!(caps.supported_governors, vec!["performance"]);
    }

    #[test]
    fn test_system_state_serialization() {
        let state = SystemState {
            current_profile: "Balanced".into(),
            cpu_governor: "powersave".into(),
            cpu_temp: 45,
            gpu_temp: 40,
            fan_speed_cpu: 2200,
            fan_speed_gpu: 1800,
            cooler_boost: false,
        };

        let json = serde_json::to_string(&state).expect("serialize");
        let deserialized: SystemState = serde_json::from_str(&json).expect("deserialize");

        assert_eq!(state.cpu_temp, deserialized.cpu_temp);
        assert_eq!(state.gpu_temp, deserialized.gpu_temp);
        assert_eq!(state.fan_speed_cpu, deserialized.fan_speed_cpu);
    }

    #[test]
    fn test_profile_deserialize_invalid_rejected_by_validate() {
        // Even if deserialization succeeds semantically, validate must catch bad values
        let profile = Profile {
            name: "Hacked".into(),
            cpu_governor: "evil".into(),
            cpu_epp: "evil".into(),
            gpu_power_limit: 9999,
            fan_mode: "broken".into(),
            cooler_boost: true,
        };
        assert!(profile.validate().is_err());
    }
}
