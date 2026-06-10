//! Integration tests for config TOML load/validation with mock HAL.
//!
//! These tests verify that the configuration system correctly loads,
//! validates, and persists profiles using the mock hardware abstraction.

use msi_perf_manager_lib::config::types::Profile;
use msi_perf_manager_lib::config::{
    config_dir, config_path, load_active_profile, load_config, save_active_profile, save_config,
    AppConfig,
};
use std::fs;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Run a test with an isolated HOME directory to prevent side effects.
fn with_isolated_home(test: fn()) {
    let tmp = std::env::temp_dir().join(format!(
        "__msi_test_config_int_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));

    let original_home = std::env::var("HOME").ok();
    std::env::set_var("HOME", tmp.to_string_lossy().as_ref());

    test();

    let _ = fs::remove_dir_all(&tmp);
    match original_home {
        Some(h) => std::env::set_var("HOME", h),
        None => std::env::remove_var("HOME"),
    }
}

// ---------------------------------------------------------------------------
// Config load tests
// ---------------------------------------------------------------------------

#[test]
fn test_load_config_defaults() {
    with_isolated_home(|| {
        let config = load_config().expect("should load defaults when no config file exists");
        assert_eq!(config.default_profile, "Balanced");
        assert!(config.profiles.len() >= 3);
    });
}

#[test]
fn test_load_config_valid_toml() {
    with_isolated_home(|| {
        let config = AppConfig {
            default_profile: "Performance".into(),
            profiles: vec![
                Profile {
                    name: "Performance".into(),
                    cpu_governor: "performance".into(),
                    cpu_epp: "performance".into(),
                    gpu_power_limit: 150,
                    fan_mode: "basic".into(),
                    cooler_boost: true,
                },
            ],
        };

        save_config(&config).expect("save should succeed");
        let loaded = load_config().expect("load should succeed");
        assert_eq!(loaded.default_profile, "Performance");
        assert_eq!(loaded.profiles.len(), 1);
        assert_eq!(loaded.profiles[0].cpu_governor, "performance");
    });
}

#[test]
fn test_load_config_invalid_toml_fails() {
    with_isolated_home(|| {
        // Write invalid TOML
        let dir = config_dir();
        fs::create_dir_all(&dir).unwrap();
        fs::write(config_path(), "invalid toml content {{{").unwrap();

        let result = load_config();
        assert!(result.is_err(), "invalid TOML should fail to load");
        assert!(
            result.unwrap_err().contains("failed to parse"),
            "error should mention parse failure"
        );
    });
}

// ---------------------------------------------------------------------------
// Active profile persistence
// ---------------------------------------------------------------------------

#[test]
fn test_active_profile_save_load_roundtrip() {
    with_isolated_home(|| {
        save_active_profile("Performance").expect("save should succeed");
        let loaded = load_active_profile();
        assert_eq!(loaded.as_deref(), Some("Performance"));
    });
}

#[test]
fn test_active_profile_none_when_missing() {
    with_isolated_home(|| {
        // No .active_profile file exists
        assert_eq!(load_active_profile(), None);
    });
}

#[test]
fn test_active_profile_overwrite() {
    with_isolated_home(|| {
        save_active_profile("Silent").expect("first save");
        save_active_profile("Balanced").expect("second save");
        let loaded = load_active_profile();
        assert_eq!(loaded.as_deref(), Some("Balanced"));
    });
}

// ---------------------------------------------------------------------------
// Profile validation via mock
// ---------------------------------------------------------------------------

#[test]
fn test_profile_validate_valid() {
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
fn test_profile_validate_invalid_governor() {
    let profile = Profile {
        name: "Bad".into(),
        cpu_governor: "nonexistent".into(),
        cpu_epp: "default".into(),
        gpu_power_limit: 100,
        fan_mode: "auto".into(),
        cooler_boost: false,
    };
    let err = profile.validate().unwrap_err();
    assert!(
        err.iter().any(|e| matches!(e, msi_perf_manager_lib::config::types::ValidationError::InvalidGovernor(_, _))),
        "should reject unknown governor"
    );
}

#[test]
fn test_profile_validate_power_limit_exceeded() {
    let profile = Profile {
        name: "Over".into(),
        cpu_governor: "performance".into(),
        cpu_epp: "default".into(),
        gpu_power_limit: 500,
        fan_mode: "auto".into(),
        cooler_boost: false,
    };
    let err = profile.validate().unwrap_err();
    assert!(
        err.iter().any(|e| matches!(e, msi_perf_manager_lib::config::types::ValidationError::PowerLimitExceeded(_, _))),
        "should reject power limit over 200W"
    );
}
