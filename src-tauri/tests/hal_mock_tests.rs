//! Integration tests for mock HAL read/write and read-back mismatch behaviour.
//!
//! These tests verify that the MockHardware implementation correctly simulates
//! sysfs operations including write-then-read consistency, path existence checks,
//! and mutex-based thread safety.

use msi_perf_manager_lib::config::types::{FanZone, HardwareCapabilities};
use msi_perf_manager_lib::hardware::hal::HardwareAbstraction;
use msi_perf_manager_lib::hardware::mock::MockHardware;
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Default mock
// ---------------------------------------------------------------------------

#[test]
fn test_default_mock_capabilities() {
    let mock = MockHardware::default();
    let caps = mock.read_capabilities().unwrap();
    assert!(caps.has_cooler_boost);
    assert!(caps.gpu_present);
    assert!(!caps.supported_governors.is_empty());
    assert_eq!(caps.fan_zones.len(), 2);
}

#[test]
fn test_default_mock_sysfs_paths_exist() {
    let mock = MockHardware::default();
    let paths = [
        "/sys/devices/platform/msi-ec/cooler_boost",
        "/sys/devices/platform/msi-ec/fan_mode",
        "/sys/devices/platform/msi-ec/shift_mode",
        "/sys/devices/platform/msi-ec/fw_version",
        "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor",
        "/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference",
    ];

    for path in &paths {
        let result = mock.read_sysfs(path);
        assert!(
            result.is_ok(),
            "expected path '{}' to exist in default mock",
            path
        );
        assert!(!result.unwrap().is_empty(), "path '{}' should not be empty", path);
    }
}

// ---------------------------------------------------------------------------
// Write-then-read consistency
// ---------------------------------------------------------------------------

#[test]
fn test_write_then_read_cooler_boost() {
    let mock = MockHardware::default();
    let path = "/sys/devices/platform/msi-ec/cooler_boost";

    // Initially "off"
    assert_eq!(mock.read_sysfs(path).unwrap(), "off");

    // Write "on" and verify
    mock.write_sysfs(path, "on").unwrap();
    assert_eq!(mock.read_sysfs(path).unwrap(), "on");

    // Write "off" back
    mock.write_sysfs(path, "off").unwrap();
    assert_eq!(mock.read_sysfs(path).unwrap(), "off");
}

#[test]
fn test_write_then_read_governor() {
    let mock = MockHardware::default();
    let path = "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor";

    mock.write_sysfs(path, "performance").unwrap();
    assert_eq!(mock.read_sysfs(path).unwrap(), "performance");

    mock.write_sysfs(path, "powersave").unwrap();
    assert_eq!(mock.read_sysfs(path).unwrap(), "powersave");
}

// ---------------------------------------------------------------------------
// Read-back mismatch simulation
// ---------------------------------------------------------------------------

#[test]
fn test_custom_mock_read_back_mismatch() {
    // Create a mock where cooler_boost starts as "off"
    let mut sysfs = HashMap::new();
    sysfs.insert(
        "/sys/devices/platform/msi-ec/cooler_boost".to_string(),
        "off".to_string(),
    );

    let caps = HardwareCapabilities {
        has_cooler_boost: true,
        supported_governors: vec!["performance".into()],
        fan_zones: vec![],
        gpu_present: false,
        available_fan_modes: vec![],
        gpu_power_limit_supported: false,
        gpu_power_limit_path: None,
    };

    let mock = MockHardware::new(sysfs, caps, vec![]);

    // Write "on" — should succeed and read back "on"
    mock.write_sysfs("/sys/devices/platform/msi-ec/cooler_boost", "on")
        .unwrap();
    assert_eq!(
        mock.read_sysfs("/sys/devices/platform/msi-ec/cooler_boost")
            .unwrap(),
        "on"
    );
}

// ---------------------------------------------------------------------------
// Missing path handling
// ---------------------------------------------------------------------------

#[test]
fn test_write_to_missing_path_fails() {
    let mock = MockHardware::default();
    let result = mock.write_sysfs("/sys/devices/platform/msi-ec/nonexistent", "value");
    assert!(
        result.is_err(),
        "writing to non-existent path should fail"
    );
}

#[test]
fn test_read_from_missing_path_fails() {
    let mock = MockHardware::default();
    let result = mock.read_sysfs("/sys/devices/platform/msi-ec/nonexistent");
    assert!(result.is_err(), "reading non-existent path should fail");
}

// ---------------------------------------------------------------------------
// Custom mock capabilities
// ---------------------------------------------------------------------------

#[test]
fn test_custom_mock_no_cooler_boost() {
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

    let mock = MockHardware::new(sysfs, caps, vec![]);
    let detected = mock.read_capabilities().unwrap();
    assert!(!detected.has_cooler_boost);
    assert!(!detected.gpu_present);
    assert_eq!(detected.fan_zones.len(), 1);
    assert_eq!(detected.supported_governors, vec!["powersave"]);
}

// ---------------------------------------------------------------------------
// Thread safety (Send + Sync)
// ---------------------------------------------------------------------------

#[test]
fn test_mock_is_send_sync() {
    // Compile-time check: MockHardware must implement Send + Sync for use in AppState
    fn assert_send<T: Send>() {}
    fn assert_sync<T: Sync>() {}
    assert_send::<MockHardware>();
    assert_sync::<MockHardware>();
}
