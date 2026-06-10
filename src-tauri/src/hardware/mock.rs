use super::hal::{HardwareAbstraction, HardwareError, HardwareResult};
use crate::config::types::{FanZone, HardwareCapabilities, VALID_FAN_MODES, VALID_GOVERNORS};
use std::collections::HashMap;
use std::sync::Mutex;

/// In-memory mock implementation of [`HardwareAbstraction`] for unit tests.
///
/// Stores a fake sysfs filesystem in a `HashMap<String, String>`.
/// All read/write operations are isolated to this map — no real hardware
/// is accessed.
///
/// Unlike PR 1 (where writes were validated but not persisted), this
/// implementation **mutates internal state** on write, enabling realistic
/// write-then-read consistency testing.
///
/// Uses `Mutex` internally to provide `Send + Sync` so the mock can be
/// used in the thread-safe [`AppState`].
///
/// # Examples
///
/// ```
/// use std::collections::HashMap;
/// use msi_perf_manager_lib::hardware::mock::MockHardware;
/// use msi_perf_manager_lib::hardware::hal::HardwareAbstraction;
///
/// let mock = MockHardware::default();
/// let caps = mock.read_capabilities().unwrap();
/// assert!(caps.has_cooler_boost);
/// ```
#[derive(Debug)]
pub struct MockHardware {
    // Note: Clone is intentionally NOT derived because Mutex does not
    // implement Clone. The daemon holds MockHardware behind Arc<Mutex>
    // and never needs to clone it.
    /// Simulated sysfs files: filesystem path → current value.
    /// Uses `Mutex` to allow mutable writes through `&self` while
    /// remaining thread-safe (matching the real HAL's `&self` signature,
    /// since real sysfs writes go through the kernel).
    sysfs: Mutex<HashMap<String, String>>,
    /// Simulated hardware capabilities returned by [`read_capabilities`]
    capabilities: HardwareCapabilities,
    /// Simulated available fan modes returned by [`read_capabilities`].
    /// Overrides the value inside `capabilities.available_fan_modes` at
    /// read time.
    available_fan_modes: Vec<String>,
    /// Simulated GPU power limit support. Overrides the value inside
    /// `capabilities.gpu_power_limit_supported` at read time.
    /// Simulated GPU power limit support. Overrides the value inside
    /// `capabilities.gpu_power_limit_supported` at read time.
    gpu_power_limit_supported: bool,
    /// Simulated GPU power limit sysfs path returned by `read_capabilities()`.
    gpu_power_limit_path: Option<String>,
}

impl Default for MockHardware {
    fn default() -> Self {
        let mut sysfs = HashMap::new();
        sysfs.insert(
            "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor".to_string(),
            "powersave".to_string(),
        );
        sysfs.insert(
            "/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference".to_string(),
            "balance_power".to_string(),
        );
        sysfs.insert(
            "/sys/devices/platform/msi-ec/cooler_boost".to_string(),
            "off".to_string(),
        );
        sysfs.insert(
            "/sys/devices/platform/msi-ec/fan_mode".to_string(),
            "auto".to_string(),
        );
        sysfs.insert(
            "/sys/devices/platform/msi-ec/shift_mode".to_string(),
            "comfort".to_string(),
        );
        sysfs.insert(
            "/sys/devices/platform/msi-ec/fw_version".to_string(),
            "15F3EMS1.110".to_string(),
        );
        // CPU/GPU sensor data (realtime_temperature and realtime_fan_speed
        // are separate files inside cpu/ and gpu/ directories)
        sysfs.insert(
            "/sys/devices/platform/msi-ec/cpu/realtime_temperature".to_string(),
            "45".to_string(),
        );
        sysfs.insert(
            "/sys/devices/platform/msi-ec/cpu/realtime_fan_speed".to_string(),
            "2200".to_string(),
        );
        sysfs.insert(
            "/sys/devices/platform/msi-ec/gpu/realtime_temperature".to_string(),
            "40".to_string(),
        );
        sysfs.insert(
            "/sys/devices/platform/msi-ec/gpu/realtime_fan_speed".to_string(),
            "1800".to_string(),
        );
        // Add a mock GPU power limit path for write-then-read testing
        sysfs.insert(
            "/sys/class/drm/card0/device/hwmon/hwmon1/power1_max".to_string(),
            "15000000".to_string(),
        );

        Self {
            sysfs: Mutex::new(sysfs),
            capabilities: HardwareCapabilities {
                has_cooler_boost: true,
                supported_governors: VALID_GOVERNORS
                    .iter()
                    .map(|s| s.to_string())
                    .collect(),
                fan_zones: vec![
                    FanZone {
                        name: "CPU".to_string(),
                        index: 0,
                    },
                    FanZone {
                        name: "GPU".to_string(),
                        index: 1,
                    },
                ],
                gpu_present: true,
                available_fan_modes: vec![], // overridden by struct field below
                gpu_power_limit_supported: false, // overridden by struct field below
                gpu_power_limit_path: None,   // overridden by struct field below
            },
            available_fan_modes: VALID_FAN_MODES
                .iter()
                .map(|s| s.to_string())
                .collect(),
            gpu_power_limit_supported: false,
            gpu_power_limit_path: Some(
                "/sys/class/drm/card0/device/hwmon/hwmon1/power1_max".to_string(),
            ),
        }
    }
}

impl MockHardware {
    /// Create a new [`MockHardware`] with custom initial sysfs state and capabilities.
    ///
    /// This is useful for testing specific hardware configurations or
    /// edge cases (e.g., no Cooler Boost support, single fan zone).
    pub fn new(
        sysfs: HashMap<String, String>,
        capabilities: HardwareCapabilities,
        available_fan_modes: Vec<String>,
    ) -> Self {
        let gpu_power_limit_supported = capabilities.gpu_power_limit_supported;
        let gpu_power_limit_path = capabilities.gpu_power_limit_path.clone();
        Self {
            sysfs: Mutex::new(sysfs),
            capabilities,
            available_fan_modes,
            gpu_power_limit_supported,
            gpu_power_limit_path,
        }
    }
}

impl HardwareAbstraction for MockHardware {
    fn read_capabilities(&self) -> HardwareResult<HardwareCapabilities> {
        let mut caps = self.capabilities.clone();
        caps.available_fan_modes = self.available_fan_modes.clone();
        caps.gpu_power_limit_supported = self.gpu_power_limit_supported;
        caps.gpu_power_limit_path = self.gpu_power_limit_path.clone();
        Ok(caps)
    }

    fn read_sysfs(&self, path: &str) -> HardwareResult<String> {
        let sysfs = self.sysfs.lock().map_err(|e| {
            HardwareError::ReadError(format!("mock lock poisoned: {}", e))
        })?;
        sysfs
            .get(path)
            .cloned()
            .ok_or_else(|| HardwareError::ReadError(format!("path not found: {}", path)))
    }

    fn write_sysfs(&self, path: &str, value: &str) -> HardwareResult<()> {
        let mut sysfs = self.sysfs.lock().map_err(|e| {
            HardwareError::WriteError(format!("mock lock poisoned: {}", e))
        })?;
        if !sysfs.contains_key(path) {
            return Err(HardwareError::WriteError(format!(
                "path not found: {}",
                path
            )));
        }
        // PR 2: mutate in-memory state to enable write-then-read consistency
        sysfs.insert(path.to_string(), value.to_string());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::types::VALID_GOVERNORS;

    // ------------------------------------------------------------------
    // Default mock tests
    // ------------------------------------------------------------------

    #[test]
    fn test_mock_read_capabilities() {
        let mock = MockHardware::default();
        let caps = mock.read_capabilities().unwrap();
        assert!(caps.has_cooler_boost);
        assert!(caps.gpu_present);
        assert_eq!(caps.fan_zones.len(), 2);
        assert!(caps.supported_governors.len() >= 5);
    }

    #[test]
    fn test_mock_default_governors_match_whitelist() {
        let mock = MockHardware::default();
        let caps = mock.read_capabilities().unwrap();
        for gov in &caps.supported_governors {
            assert!(
                VALID_GOVERNORS.contains(&gov.as_str()),
                "governor '{}' must be in the VALID_GOVERNORS whitelist",
                gov
            );
        }
    }

    // ------------------------------------------------------------------
    // Read tests
    // ------------------------------------------------------------------

    #[test]
    fn test_mock_read_sysfs_existing_path() {
        let mock = MockHardware::default();
        let value = mock
            .read_sysfs("/sys/devices/platform/msi-ec/cooler_boost")
            .unwrap();
        assert_eq!(value, "off");
    }

    #[test]
    fn test_mock_read_sysfs_missing_path_returns_error() {
        let mock = MockHardware::default();
        let result = mock.read_sysfs("/sys/devices/platform/msi-ec/nonexistent");
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, HardwareError::ReadError(_)));
    }

    #[test]
    fn test_mock_read_sysfs_empty_path() {
        let mock = MockHardware::default();
        let result = mock.read_sysfs("");
        assert!(result.is_err());
    }

    // ------------------------------------------------------------------
    // Write tests
    // ------------------------------------------------------------------

    #[test]
    fn test_mock_write_sysfs_existing_path_succeeds() {
        let mock = MockHardware::default();
        // Write "on" to cooler_boost
        let result = mock.write_sysfs(
            "/sys/devices/platform/msi-ec/cooler_boost",
            "on",
        );
        assert!(result.is_ok());

        // PR 2: verify write-then-read consistency
        let value = mock
            .read_sysfs("/sys/devices/platform/msi-ec/cooler_boost")
            .unwrap();
        assert_eq!(value, "on");
    }

    #[test]
    fn test_mock_write_sysfs_missing_path_fails() {
        let mock = MockHardware::default();
        let result = mock.write_sysfs("/sys/devices/platform/msi-ec/nonexistent", "on");
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, HardwareError::WriteError(_)));
    }

    #[test]
    fn test_mock_write_sysfs_empty_path_fails() {
        let mock = MockHardware::default();
        let result = mock.write_sysfs("", "value");
        assert!(result.is_err());
    }

    // ------------------------------------------------------------------
    // Round-trip: write-then-read consistency
    // ------------------------------------------------------------------

    #[test]
    fn test_mock_read_governor() {
        let mock = MockHardware::default();
        let gov = mock
            .read_sysfs("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
            .unwrap();
        assert!(VALID_GOVERNORS.contains(&gov.as_str()));
    }

    #[test]
    fn test_mock_read_firmware_version() {
        let mock = MockHardware::default();
        let fw = mock
            .read_sysfs("/sys/devices/platform/msi-ec/fw_version")
            .unwrap();
        assert!(!fw.is_empty());
    }

    // ------------------------------------------------------------------
    // Custom mock configuration
    // ------------------------------------------------------------------

    #[test]
    fn test_mock_custom_hardware_no_cooler_boost() {
        let mut sysfs = HashMap::new();
        sysfs.insert("test/path".to_string(), "test_value".to_string());
        let caps = HardwareCapabilities {
            has_cooler_boost: false,
            supported_governors: vec!["performance".to_string()],
            fan_zones: vec![],
            gpu_present: false,
            available_fan_modes: vec![],
            gpu_power_limit_supported: false,
            gpu_power_limit_path: None,
        };
        let mock = MockHardware::new(sysfs, caps.clone(), vec![]);

        // Custom capabilities are returned as-is
        let read_caps = mock.read_capabilities().unwrap();
        assert!(!read_caps.has_cooler_boost);
        assert!(!read_caps.gpu_present);
        assert_eq!(read_caps.fan_zones.len(), 0);

        // Custom sysfs paths work for read
        assert_eq!(mock.read_sysfs("test/path").unwrap(), "test_value");
    }

    // ------------------------------------------------------------------
    // Write-then-read consistency (PR 2 enhancement)
    // ------------------------------------------------------------------

    #[test]
    fn test_mock_write_then_read_round_trip() {
        let mock = MockHardware::default();
        let path = "/sys/devices/platform/msi-ec/fan_mode";

        // Write "silent"
        mock.write_sysfs(path, "silent").unwrap();
        assert_eq!(mock.read_sysfs(path).unwrap(), "silent");

        // Write "advanced"
        mock.write_sysfs(path, "advanced").unwrap();
        assert_eq!(mock.read_sysfs(path).unwrap(), "advanced");
    }

    #[test]
    fn test_mock_write_does_not_affect_other_paths() {
        let mock = MockHardware::default();

        let cb_before = mock
            .read_sysfs("/sys/devices/platform/msi-ec/cooler_boost")
            .unwrap();

        // Write to fan_mode
        mock.write_sysfs("/sys/devices/platform/msi-ec/fan_mode", "silent")
            .unwrap();

        // cooler_boost should be unchanged
        let cb_after = mock
            .read_sysfs("/sys/devices/platform/msi-ec/cooler_boost")
            .unwrap();
        assert_eq!(cb_before, cb_after);
    }

    #[test]
    fn test_mock_write_empty_value_is_stored() {
        let mock = MockHardware::default();
        let path = "/sys/devices/platform/msi-ec/fan_mode";
        mock.write_sysfs(path, "").unwrap();
        assert_eq!(mock.read_sysfs(path).unwrap(), "");
    }

    #[test]
    fn test_mock_custom_hardware_missing_sysfs_entry() {
        let sysfs = HashMap::new(); // empty
        let caps = HardwareCapabilities {
            has_cooler_boost: false,
            supported_governors: vec![],
            fan_zones: vec![],
            gpu_present: false,
            available_fan_modes: vec![],
            gpu_power_limit_supported: false,
            gpu_power_limit_path: None,
        };
        let mock = MockHardware::new(sysfs, caps, vec![]);
        let result = mock.read_sysfs("/any/path");
        assert!(result.is_err());
    }
}
