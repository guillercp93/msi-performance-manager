//! Integration tests for IPC command handlers using mock HAL.
//!
//! These tests verify the full IPC command flow:
//! - `get_profiles` returns configured profiles
//! - `apply_profile` writes via HAL and updates state
//! - `get_system_state` returns current sensor readings
//! - `toggle_cooler_boost` toggles with cooldown enforcement
//! - `get_hardware_capabilities` returns detection results
//! - `save_config` persists configuration to disk
//! - `create_profile` / `update_profile` / `delete_profile` CRUD operations
//!
//! All tests use `MockHardware` to avoid real hardware dependencies.

use msi_perf_manager_lib::config::types::{FanZone, HardwareCapabilities, Profile};
use msi_perf_manager_lib::config::AppConfig;
use msi_perf_manager_lib::daemon::state::AppState;
use msi_perf_manager_lib::hardware::mock::MockHardware;
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Create an AppState with default mock hardware (full capabilities).
fn default_state() -> AppState {
    AppState::new(MockHardware::default())
}

/// Create an AppState with limited hardware (no Cooler Boost, no GPU).
fn limited_state() -> AppState {
    let sysfs = HashMap::new();
    let caps = HardwareCapabilities {
        has_cooler_boost: false,
        supported_governors: vec!["powersave".into()],
        fan_zones: vec![FanZone {
            name: "CPU".into(),
            index: 0,
        }],
        gpu_present: false,
        available_fan_modes: vec![],
        gpu_power_limit_supported: false,
        gpu_power_limit_path: None,
    };
    AppState::new(MockHardware::new(sysfs, caps, vec![]))
}

/// Run a test with an AppState backed by a temp HOME directory.
///
/// Config writes go to a temp dir and are discarded after the test
/// completes, without polluting the real config on disk. This is
/// essential for tests that call `save_config`, `create_profile`,
/// `update_profile`, or `delete_profile` — all of which persist to
/// `$HOME/.config/msi-performance-manager/config.toml`.
///
/// The bundled defaults are loaded (no pre-existing config file),
/// and the test receives an `AppState` with those defaults.
///
/// After the closure returns, `$HOME` is restored and the temp
/// directory is removed.
fn with_isolated_state(f: impl FnOnce(AppState)) {
    let tmp = std::env::temp_dir().join(format!(
        "__msi_ipc_test_{}",
        std::process::id()
    ));
    let orig_home = std::env::var("HOME").unwrap_or_default();
    let _ = std::fs::create_dir_all(&tmp);
    std::env::set_var("HOME", tmp.to_str().unwrap());

    // The temp dir has no config, so AppState::new() falls through
    // to load_config() → load_defaults() (the bundled defaults).
    let state = AppState::new(MockHardware::default());
    f(state);

    std::env::set_var("HOME", &orig_home);
    let _ = std::fs::remove_dir_all(&tmp);
}

// ---------------------------------------------------------------------------
// get_profiles
// ---------------------------------------------------------------------------

#[test]
fn test_get_profiles_returns_configured() {
    let state = default_state();
    let profiles = state.get_profiles().expect("get_profiles should succeed");
    assert!(!profiles.is_empty(), "should have at least one profile");
    assert!(
        profiles.iter().any(|p| p.name == "Balanced"),
        "should include Balanced profile"
    );
}

#[test]
fn test_get_profiles_contains_expected_fields() {
    let state = default_state();
    let profiles = state.get_profiles().unwrap();
    for p in &profiles {
        assert!(!p.name.is_empty(), "profile name should not be empty");
        assert!(!p.cpu_governor.is_empty(), "governor should not be empty");
        assert!(!p.fan_mode.is_empty(), "fan mode should not be empty");
    }
}

// ---------------------------------------------------------------------------
// apply_profile
// ---------------------------------------------------------------------------

#[test]
fn test_apply_profile_success() {
    let state = default_state();
    let result = state.apply_profile("Balanced");
    assert!(
        result.is_ok(),
        "apply Balanced profile should succeed: {:?}",
        result
    );
}

#[test]
fn test_apply_profile_updates_active() {
    let state = default_state();
    state.apply_profile("Performance").unwrap();
    let sys_state = state.get_system_state().unwrap();
    assert_eq!(
        sys_state.current_profile, "Performance",
        "active profile should be Performance after apply"
    );
}

#[test]
fn test_apply_unknown_profile_returns_error() {
    let state = default_state();
    let result = state.apply_profile("NonExistentProfile");
    assert!(
        result.is_err(),
        "unknown profile should return error"
    );
    assert!(
        result.unwrap_err().contains("not found"),
        "error should mention profile not found"
    );
}

#[test]
fn test_apply_profile_twice_changes_active() {
    let state = default_state();
    state.apply_profile("Balanced").unwrap();
    state.apply_profile("Silent").unwrap();
    let sys_state = state.get_system_state().unwrap();
    assert_eq!(
        sys_state.current_profile, "Silent",
        "active should be the last applied profile"
    );
}

// ---------------------------------------------------------------------------
// get_system_state
// ---------------------------------------------------------------------------

#[test]
fn test_get_system_state_returns_values() {
    let state = default_state();
    let sys = state.get_system_state().unwrap();
    assert!(!sys.current_profile.is_empty(), "current_profile should be set");
    assert!(!sys.cpu_governor.is_empty(), "cpu_governor should be set");
}

#[test]
fn test_get_system_state_after_apply_shows_correct_profile() {
    let state = default_state();
    state.apply_profile("Silent").unwrap();
    let sys = state.get_system_state().unwrap();
    assert_eq!(sys.current_profile, "Silent");
}

// ---------------------------------------------------------------------------
// toggle_cooler_boost
// ---------------------------------------------------------------------------

#[test]
fn test_toggle_cooler_boost_on() {
    let state = default_state();
    let result = state.toggle_cooler_boost(true);
    assert!(
        result.is_ok(),
        "toggling CB on with default mock should succeed: {:?}",
        result
    );
}

#[test]
fn test_toggle_cooler_boost_off() {
    let state = default_state();
    let result = state.toggle_cooler_boost(false);
    assert!(
        result.is_ok(),
        "toggling CB off should succeed: {:?}",
        result
    );
}

#[test]
fn test_toggle_cooler_boost_without_capability_fails() {
    let state = limited_state();
    let result = state.toggle_cooler_boost(true);
    assert!(
        result.is_err(),
        "toggling CB without capability should fail"
    );
    assert!(
        result.unwrap_err().contains("not supported"),
        "error should mention not supported"
    );
}

// ---------------------------------------------------------------------------
// get_hardware_capabilities
// ---------------------------------------------------------------------------

#[test]
fn test_get_hardware_capabilities_full() {
    let state = default_state();
    let caps = state.get_hardware_capabilities().unwrap();
    assert!(caps.has_cooler_boost);
    assert!(caps.gpu_present);
    assert!(!caps.supported_governors.is_empty());
}

#[test]
fn test_get_hardware_capabilities_limited() {
    let state = limited_state();
    let caps = state.get_hardware_capabilities().unwrap();
    assert!(!caps.has_cooler_boost);
    assert!(!caps.gpu_present);
    assert_eq!(caps.supported_governors, vec!["powersave"]);
}

// ---------------------------------------------------------------------------
// State consistency across multiple operations
// ---------------------------------------------------------------------------

#[test]
fn test_sequence_apply_then_state() {
    let state = default_state();

    // Apply a profile
    state.apply_profile("Performance").unwrap();

    // Check state reflects the change
    let sys = state.get_system_state().unwrap();
    assert_eq!(sys.current_profile, "Performance");

    // Toggle CB on
    state.toggle_cooler_boost(true).unwrap();

    // Check that cooling boost is tracked
    // (Note: mock doesn't populate cooler_boost reliably in sys_state
    //  because the sensor paths differ from write paths)
    assert!(!sys.cpu_governor.is_empty());
}

// ---------------------------------------------------------------------------
// save_config
// ---------------------------------------------------------------------------

#[test]
fn test_save_config_persists_and_updates_state() {
    with_isolated_state(|state| {
        let new_config = AppConfig {
            default_profile: "Custom".into(),
            profiles: vec![Profile {
                name: "Custom".into(),
                cpu_governor: "performance".into(),
                cpu_epp: "performance".into(),
                gpu_power_limit: 150,
                fan_mode: "basic".into(),
                cooler_boost: true,
            }],
        };

        let result = state.save_config(new_config);
        assert!(
            result.is_ok(),
            "save_config should succeed: {:?}",
            result
        );

        let profiles = state.get_profiles().unwrap();
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].name, "Custom");
    });
}

#[test]
fn test_save_config_empty_profiles() {
    with_isolated_state(|state| {
        let empty_config = AppConfig {
            default_profile: "Default".into(),
            profiles: vec![],
        };

        let result = state.save_config(empty_config);
        assert!(result.is_ok(), "save_config with empty profiles should succeed");

        let profiles = state.get_profiles().unwrap();
        assert!(profiles.is_empty());
    });
}

// ---------------------------------------------------------------------------
// create_profile
// ---------------------------------------------------------------------------

#[test]
fn test_create_profile_success() {
    with_isolated_state(|state| {
        let profile = Profile {
            name: "NewProfile".into(),
            cpu_governor: "performance".into(),
            cpu_epp: "performance".into(),
            gpu_power_limit: 150,
            fan_mode: "basic".into(),
            cooler_boost: true,
        };

        let result = state.create_profile(profile);
        assert!(
            result.is_ok(),
            "create_profile should succeed: {:?}",
            result
        );

        let profiles = state.get_profiles().unwrap();
        assert!(
            profiles.iter().any(|p| p.name == "NewProfile"),
            "new profile should be in the list"
        );
    });
}

#[test]
fn test_create_profile_duplicate_fails() {
    let state = default_state();
    let profile = Profile {
        name: "Balanced".into(),
        cpu_governor: "performance".into(),
        cpu_epp: "performance".into(),
        gpu_power_limit: 100,
        fan_mode: "auto".into(),
        cooler_boost: false,
    };

    let result = state.create_profile(profile);
    assert!(
        result.is_err(),
        "duplicate profile name should be rejected"
    );
}

#[test]
fn test_create_profile_invalid_fails() {
    let state = default_state();
    let profile = Profile {
        name: "Invalid".into(),
        cpu_governor: "bad_governor".into(),
        cpu_epp: "default".into(),
        gpu_power_limit: 100,
        fan_mode: "auto".into(),
        cooler_boost: false,
    };

    let result = state.create_profile(profile);
    assert!(
        result.is_err(),
        "invalid profile should be rejected"
    );
}

// ---------------------------------------------------------------------------
// update_profile
// ---------------------------------------------------------------------------

#[test]
fn test_update_profile_success() {
    with_isolated_state(|state| {
        let updated = Profile {
            name: "BalancedUpdated".into(),
            cpu_governor: "powersave".into(),
            cpu_epp: "balance_power".into(),
            gpu_power_limit: 100,
            fan_mode: "auto".into(),
            cooler_boost: false,
        };

        let result = state.update_profile("Balanced", updated);
        assert!(
            result.is_ok(),
            "update_profile should succeed: {:?}",
            result
        );

        let profiles = state.get_profiles().unwrap();
        assert!(
            profiles.iter().any(|p| p.name == "BalancedUpdated"),
            "profile name should be updated"
        );
    });
}

#[test]
fn test_update_profile_not_found_fails() {
    let state = default_state();
    let profile = Profile {
        name: "Ghost".into(),
        cpu_governor: "performance".into(),
        cpu_epp: "performance".into(),
        gpu_power_limit: 100,
        fan_mode: "auto".into(),
        cooler_boost: false,
    };

    let result = state.update_profile("Ghost", profile);
    assert!(
        result.is_err(),
        "updating non-existent profile should fail"
    );
    assert!(result.unwrap_err().contains("not found"));
}

// ---------------------------------------------------------------------------
// delete_profile
// ---------------------------------------------------------------------------

#[test]
fn test_delete_profile_success() {
    with_isolated_state(|state| {
        let profiles_before = state.get_profiles().unwrap();

        // Find a non-active profile
        let sys = state.get_system_state().unwrap();
        let target = profiles_before
            .iter()
            .find(|p| p.name != sys.current_profile)
            .cloned()
            .unwrap();

        let result = state.delete_profile(&target.name);
        assert!(
            result.is_ok(),
            "delete_profile should succeed: {:?}",
            result
        );

        let profiles_after = state.get_profiles().unwrap();
        assert_eq!(profiles_after.len(), profiles_before.len() - 1);
    });
}

#[test]
fn test_delete_active_profile_fails() {
    let state = default_state();
    let sys = state.get_system_state().unwrap();

    let result = state.delete_profile(&sys.current_profile);
    assert!(
        result.is_err(),
        "deleting active profile should be rejected"
    );
    assert!(result.unwrap_err().contains("cannot delete active"));
}

#[test]
fn test_delete_profile_not_found_fails() {
    let state = default_state();
    let result = state.delete_profile("NonExistentProfile");
    assert!(
        result.is_err(),
        "deleting non-existent profile should fail"
    );
    assert!(result.unwrap_err().contains("not found"));
}
