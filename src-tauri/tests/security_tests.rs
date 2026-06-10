//! Security tests — property-based and edge-case validation.
//!
//! This module tests:
//!
//! 1. **Input clamping**: numeric bounds for GPU power limit, fan RPM,
//!    shift mode, and fan mode. Ensures all values are clamped to safe ranges.
//! 2. **Polkit action gating**: verifies that action IDs are correct,
//!    sysfs paths match expected values, and path validation rejects
//!    mismatched paths (defence-in-depth).

use msi_perf_manager_lib::config::validation::{
    clamp_fan_mode, clamp_fan_rpm, clamp_gpu_power_limit, clamp_shift_mode, ClampBounds,
    MAX_FAN_RPM, MAX_GPU_POWER_LIMIT, MIN_FAN_RPM, MIN_GPU_POWER_LIMIT,
};
use msi_perf_manager_lib::polkit::helper::{
    validate_action_path, PolkitAction, ACTION_SET_COOLER_BOOST, ACTION_SET_CPU_GOVERNOR,
    ACTION_SET_EPP, ACTION_SET_FAN_MODE, ACTION_SET_SHIFT_MODE, ALL_ACTIONS,
};

// ===========================================================================
// 1. Property-based: Clamping tests
// ===========================================================================
//
// These tests verify the clamping functions behave correctly across
// the entire input range by testing boundary values systematically.

// ---------------------------------------------------------------------------
// GPU power limit clamping (range: 0..200)
// ---------------------------------------------------------------------------

#[test]
fn test_clamp_gpu_power_all_values_in_range() {
    // Test every value from 0 to 200 — all should pass through unchanged
    for i in 0..=200 {
        assert_eq!(
            clamp_gpu_power_limit(i),
            i,
            "GPU power {} should pass through unchanged",
            i
        );
    }
}

#[test]
fn test_clamp_gpu_power_above_range() {
    // Values above 200 should clamp to 200
    for i in [201, 250, 500, 1000, u32::MAX].iter() {
        assert_eq!(
            clamp_gpu_power_limit(*i),
            MAX_GPU_POWER_LIMIT,
            "GPU power {} should clamp to {}",
            i,
            MAX_GPU_POWER_LIMIT
        );
    }
}

#[test]
fn test_clamp_gpu_power_below_range() {
    // Values below 0 are impossible with u32; verify 0 is minimum
    assert_eq!(
        clamp_gpu_power_limit(0),
        MIN_GPU_POWER_LIMIT,
        "GPU power 0 should be at minimum"
    );
}

// ---------------------------------------------------------------------------
// Fan RPM clamping (range: 0..7000)
// ---------------------------------------------------------------------------

#[test]
fn test_clamp_fan_rpm_all_values_in_range() {
    // Test every 100th RPM value from 0 to 7000
    for i in (0..=7000).step_by(100) {
        assert_eq!(
            clamp_fan_rpm(i),
            i,
            "Fan RPM {} should pass through unchanged",
            i
        );
    }
}

#[test]
fn test_clamp_fan_rpm_edge_values() {
    assert_eq!(clamp_fan_rpm(0), 0, "0 RPM should be valid minimum");
    assert_eq!(
        clamp_fan_rpm(7000), 7000,
        "7000 RPM should be valid maximum"
    );
}

#[test]
fn test_clamp_fan_rpm_above_max() {
    for i in [7001, 10000, 99999, u32::MAX].iter() {
        assert_eq!(
            clamp_fan_rpm(*i),
            MAX_FAN_RPM,
            "Fan RPM {} should clamp to {}",
            i,
            MAX_FAN_RPM
        );
    }
}

// ---------------------------------------------------------------------------
// Shift mode clamping
// ---------------------------------------------------------------------------

#[test]
fn test_clamp_shift_mode_exhaustive() {
    // All valid modes
    assert_eq!(clamp_shift_mode("eco"), "eco");
    assert_eq!(clamp_shift_mode("comfort"), "comfort");
    assert_eq!(clamp_shift_mode("sport"), "sport");
    assert_eq!(clamp_shift_mode("turbo"), "turbo");
}

#[test]
fn test_clamp_shift_mode_invalid_defaults_to_comfort() {
    // Invalid modes should default to "comfort"
    let invalid_modes = [
        "", "racing", "power", "powersave", "performance", "invalid",
        "ECO", "COMFORT", "SPORT", "TURBO", // case-sensitive check
        " eco", "comfort ", // whitespace
        "eco\n", "\tcomfort",
    ];

    for mode in &invalid_modes {
        assert_eq!(
            clamp_shift_mode(mode),
            "comfort",
            "shift mode '{}' should default to 'comfort'",
            mode
        );
    }
}

// ---------------------------------------------------------------------------
// Fan mode clamping
// ---------------------------------------------------------------------------

#[test]
fn test_clamp_fan_mode_exhaustive() {
    assert_eq!(clamp_fan_mode("auto"), "auto");
    assert_eq!(clamp_fan_mode("silent"), "silent");
    assert_eq!(clamp_fan_mode("basic"), "basic");
    assert_eq!(clamp_fan_mode("advanced"), "advanced");
}

#[test]
fn test_clamp_fan_mode_invalid_defaults_to_auto() {
    let invalid_modes = [
        "", "custom", "loud", "quiet", "invalid", "AUTO",
        " auto", "auto\n", "\tbasic",
    ];

    for mode in &invalid_modes {
        assert_eq!(
            clamp_fan_mode(mode),
            "auto",
            "fan mode '{}' should default to 'auto'",
            mode
        );
    }
}

// ---------------------------------------------------------------------------
// ClampBounds defaults
// ---------------------------------------------------------------------------

#[test]
fn test_clamp_bounds_default_values() {
    let bounds = ClampBounds::default();
    assert_eq!(bounds.min_gpu_power, MIN_GPU_POWER_LIMIT);
    assert_eq!(bounds.max_gpu_power, MAX_GPU_POWER_LIMIT);
    assert_eq!(bounds.min_fan_rpm, MIN_FAN_RPM);
    assert_eq!(bounds.max_fan_rpm, MAX_FAN_RPM);
}

// ===========================================================================
// 2. Polkit action gating — action IDs and path validation
// ===========================================================================

// ---------------------------------------------------------------------------
// Action ID correctness
// ---------------------------------------------------------------------------

#[test]
fn test_polkit_all_action_ids_valid_format() {
    // Every action ID must start with the namespace prefix
    for action in ALL_ACTIONS {
        assert!(
            action.starts_with("io.github.msi-perf-manager."),
            "action ID '{}' must start with namespace prefix",
            action
        );
        // Must not contain spaces
        assert!(!action.contains(' '), "action ID '{}' must not contain spaces", action);
        // Must not be empty after namespace
        assert!(
            action.len() > "io.github.msi-perf-manager.".len(),
            "action ID '{}' must have action name after namespace",
            action
        );
    }
}

#[test]
fn test_polkit_no_duplicate_action_ids() {
    use std::collections::HashSet;
    let mut seen = HashSet::new();
    for action in ALL_ACTIONS {
        assert!(
            seen.insert(action),
            "duplicate action ID found: '{}'",
            action
        );
    }
    assert_eq!(seen.len(), 6, "expected exactly 6 unique action IDs");
}

// ---------------------------------------------------------------------------
// Action → sysfs path mapping
// ---------------------------------------------------------------------------

#[test]
fn test_polkit_every_action_has_valid_sysfs_path() {
    let actions = [
        PolkitAction::SetCpuGovernor,
        PolkitAction::SetFanMode,
        PolkitAction::SetCoolerBoost,
        PolkitAction::SetShiftMode,
    ];

    for action in &actions {
        let path = action.sysfs_path();
        assert!(
            path.starts_with("/sys/"),
            "path '{}' for action '{:?}' must start with /sys/",
            path,
            action
        );
        // Path must exist in the action enum (not empty)
        assert!(!path.is_empty(), "path for action '{:?}' must not be empty", action);
    }
}

// ---------------------------------------------------------------------------
// Path validation (defence-in-depth)
// ---------------------------------------------------------------------------

#[test]
fn test_validate_action_path_correct_paths() {
    // Each action's own path must validate
    assert!(
        validate_action_path(
            PolkitAction::SetCpuGovernor,
            "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor",
        )
        .is_ok()
    );
    assert!(
        validate_action_path(
            PolkitAction::SetFanMode,
            "/sys/devices/platform/msi-ec/fan_mode",
        )
        .is_ok()
    );
    assert!(
        validate_action_path(
            PolkitAction::SetCoolerBoost,
            "/sys/devices/platform/msi-ec/cooler_boost",
        )
        .is_ok()
    );
    assert!(
        validate_action_path(
            PolkitAction::SetShiftMode,
            "/sys/devices/platform/msi-ec/shift_mode",
        )
        .is_ok()
    );
}

#[test]
fn test_validate_action_path_wrong_action_rejected() {
    // Cross-action path checks: a path meant for one action must NOT
    // validate for another
    let cooler_boost_path = "/sys/devices/platform/msi-ec/cooler_boost";

    assert!(
        validate_action_path(PolkitAction::SetCpuGovernor, cooler_boost_path).is_err(),
        "SetCpuGovernor should reject cooler_boost path"
    );
    assert!(
        validate_action_path(PolkitAction::SetFanMode, cooler_boost_path).is_err(),
        "SetFanMode should reject cooler_boost path"
    );
    assert!(
        validate_action_path(PolkitAction::SetShiftMode, cooler_boost_path).is_err(),
        "SetShiftMode should reject cooler_boost path"
    );
}

#[test]
fn test_validate_action_path_empty_path_rejected() {
    for action in &[
        PolkitAction::SetCpuGovernor,
        PolkitAction::SetFanMode,
        PolkitAction::SetCoolerBoost,
        PolkitAction::SetShiftMode,
    ] {
        assert!(
            validate_action_path(*action, "").is_err(),
            "action '{:?}' should reject empty path",
            action
        );
    }
}

#[test]
fn test_validate_action_path_invalid_prefix_rejected() {
    // Paths not starting with /sys/ should be rejected
    let invalid_paths = [
        "/etc/passwd",
        "/dev/sda",
        "/proc/self/mem",
        "../config.toml",
        "relative/path",
    ];

    for &action in &[
        PolkitAction::SetCpuGovernor,
        PolkitAction::SetFanMode,
        PolkitAction::SetCoolerBoost,
        PolkitAction::SetShiftMode,
        PolkitAction::SetEpp,
    ] {
        for path in &invalid_paths {
            // validate_action_path only checks equality to the expected path,
            // not prefix. So these will all fail (which is fine — the
            // defence-in-depth is path equality, not prefix matching)
            assert!(
                validate_action_path(action, path).is_err(),
                "action '{:?}' should reject path '{}'",
                action,
                path
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Action ID constants match enum values
// ---------------------------------------------------------------------------

#[test]
fn test_polkit_action_id_constants_match_enum() {
    assert_eq!(
        PolkitAction::SetCpuGovernor.action_id(),
        ACTION_SET_CPU_GOVERNOR
    );
    assert_eq!(PolkitAction::SetFanMode.action_id(), ACTION_SET_FAN_MODE);
    assert_eq!(
        PolkitAction::SetCoolerBoost.action_id(),
        ACTION_SET_COOLER_BOOST
    );
    assert_eq!(
        PolkitAction::SetShiftMode.action_id(),
        ACTION_SET_SHIFT_MODE
    );
    assert_eq!(PolkitAction::SetEpp.action_id(), ACTION_SET_EPP);
}

// ---------------------------------------------------------------------------
// ALL_ACTIONS list is complete
// ---------------------------------------------------------------------------

#[test]
fn test_all_actions_is_exhaustive() {
    // Every PolkitAction variant must appear in ALL_ACTIONS
    let expected: Vec<&str> = [
        PolkitAction::SetCpuGovernor.action_id(),
        PolkitAction::SetFanMode.action_id(),
        PolkitAction::SetCoolerBoost.action_id(),
        PolkitAction::SetShiftMode.action_id(),
        PolkitAction::SetEpp.action_id(),
        PolkitAction::SetGpuPowerLimit.action_id(),
    ]
    .into();

    for expected_action in &expected {
        assert!(
            ALL_ACTIONS.contains(expected_action),
            "ALL_ACTIONS must include '{}'",
            expected_action
        );
    }
    assert_eq!(ALL_ACTIONS.len(), expected.len());
}
