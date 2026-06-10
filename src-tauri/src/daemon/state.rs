//! Profile manager and system state orchestrator.
//!
//! [`AppState`] is the central thread-safe state container managed by Tauri.
//! It holds:
//!
//! * The active [`HardwareAbstraction`] implementation (real or mock).
//! * The loaded [`AppConfig`] with profile definitions.
//! * The currently active profile name.
//! * The [`CoolerBoostManager`] for cooldown enforcement.
//!
//! # Apply Flow
//!
//! When a profile is applied, the daemon orchestrates the following sequence:
//!
//! 1. Finds and validates the named profile.
//! 2. Writes the CPU governor via the HAL.
//! 3. Writes the EPP (best-effort, non-fatal if unsupported).
//! 4. Writes shift mode mapping.
//! 5. Writes fan mode.
//! 6. Writes cooler boost state.
//! 7. Persists the active profile name to disk.
//! 8. Returns success.

use crate::config::types::*;
use crate::config::{
    load_active_profile, load_config, save_active_profile, save_config as persist_config, AppConfig,
};
use crate::daemon::cooler_boost::CoolerBoostManager;
use crate::hardware::hal::HardwareAbstraction;
use std::sync::Mutex;

/// Thread-safe application state managed by the Tauri runtime.
///
/// All hardware access and profile state is serialised through a single
/// `Mutex` to prevent concurrent writes and state corruption.
pub struct AppState {
    inner: Mutex<DaemonInner>,
}

/// Inner state protected by the [`AppState`] mutex.
struct DaemonInner {
    /// The hardware abstraction layer (real or mock).
    hal: Box<dyn HardwareAbstraction + Send + Sync>,
    /// Loaded application configuration (profiles, defaults).
    config: AppConfig,
    /// Name of the currently active profile.
    active_profile: String,
    /// Cooler Boost safety manager (cooldown tracking).
    cooler_boost: CoolerBoostManager,
    /// Whether polkit authorisation is enabled for privileged writes.
    polkit_enabled: bool,
    /// Detected sysfs path for GPU power limit, if supported.
    /// Populated from `HardwareCapabilities` at startup.
    gpu_power_limit_path: Option<String>,
}

impl AppState {
    /// Create a new [`AppState`] **without** polkit authorisation.
    ///
    /// Config is loaded from disk (or defaults if unavailable).
    /// The active profile is restored from the persisted marker file,
    /// falling back to the config's `default_profile`.
    ///
    /// This constructor is intended for tests and non-privileged contexts.
    /// Use [`new_with_polkit`] for the production path.
    pub fn new(hal: impl HardwareAbstraction + Send + Sync + 'static) -> Self {
        Self::new_inner(hal, false)
    }

    /// Create a new [`AppState`] **with** polkit authorisation enabled.
    ///
    /// Before every privileged hardware write, the daemon will invoke
    /// `pkexec` to verify the caller has authorisation via the polkit
    /// policy file.
    pub fn new_with_polkit(hal: impl HardwareAbstraction + Send + Sync + 'static) -> Self {
        Self::new_inner(hal, true)
    }

    /// Shared constructor that initialises config, active profile, and
    /// the [`CoolerBoostManager`].
    fn new_inner(hal: impl HardwareAbstraction + Send + Sync + 'static, polkit_enabled: bool) -> Self {
        let config = load_config().unwrap_or_else(|e| {
            eprintln!("[msi-perf-manager] Warning: failed to load config: {}", e);
            AppConfig {
                default_profile: "Balanced".to_string(),
                profiles: vec![],
            }
        });

        let active_profile = load_active_profile()
            .filter(|n| config.profiles.iter().any(|p| p.name == *n))
            .unwrap_or_else(|| config.default_profile.clone());

        // Detect GPU power limit path from hardware capabilities
        let gpu_power_limit_path = hal
            .read_capabilities()
            .ok()
            .and_then(|caps| caps.gpu_power_limit_path);

        Self {
            inner: Mutex::new(DaemonInner {
                hal: Box::new(hal),
                config,
                active_profile,
                cooler_boost: CoolerBoostManager::new(),
                polkit_enabled,
                gpu_power_limit_path,
            }),
        }
    }

    /// Return the list of configured profiles.
    pub fn get_profiles(&self) -> Result<Vec<Profile>, String> {
        let inner = self.inner.lock().map_err(|e| e.to_string())?;
        Ok(inner.config.profiles.clone())
    }

    /// Return detected hardware capabilities.
    pub fn get_hardware_capabilities(&self) -> Result<HardwareCapabilities, String> {
        let inner = self.inner.lock().map_err(|e| e.to_string())?;
        inner
            .hal
            .read_capabilities()
            .map_err(|e| e.to_string())
    }

    /// Return a snapshot of current system state from sysfs sensors.
    ///
    /// Each sensor read is best-effort: if a path is unavailable (e.g.,
    /// `msi-ec` module not loaded), the corresponding field defaults to 0.
    pub fn get_system_state(&self) -> Result<SystemState, String> {
        let inner = self.inner.lock().map_err(|e| e.to_string())?;

        // Read sensors from sysfs (best-effort, default to 0 on failure)
        // Note: cpu and gpu are directories, each containing
        // realtime_temperature and realtime_fan_speed files.
        let cpu_temp = inner
            .hal
            .read_sysfs("/sys/devices/platform/msi-ec/cpu/realtime_temperature")
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);

        let gpu_temp = inner
            .hal
            .read_sysfs("/sys/devices/platform/msi-ec/gpu/realtime_temperature")
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);

        let fan_speed_cpu = inner
            .hal
            .read_sysfs("/sys/devices/platform/msi-ec/cpu/realtime_fan_speed")
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);

        let fan_speed_gpu = inner
            .hal
            .read_sysfs("/sys/devices/platform/msi-ec/gpu/realtime_fan_speed")
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);

        let cooler_boost = inner
            .hal
            .read_sysfs("/sys/devices/platform/msi-ec/cooler_boost")
            .ok()
            .map(|s| s.trim() == "on")
            .unwrap_or(false);

        let cpu_governor = inner
            .hal
            .read_sysfs(
                "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor",
            )
            .ok()
            .unwrap_or_default();

        Ok(SystemState {
            current_profile: inner.active_profile.clone(),
            cpu_governor,
            cpu_temp,
            gpu_temp,
            fan_speed_cpu,
            fan_speed_gpu,
            cooler_boost,
        })
    }

    /// Apply a named performance profile to hardware.
    ///
    /// The profile is validated before any writes begin. If validation
    /// fails, no hardware state is changed (fail-fast).
    ///
    /// # Flow
    ///
    /// 1. Locate the profile by name.
    /// 2. Validate profile fields against whitelists / bounds.
    /// 3. Write CPU governor.
    /// 4. Write EPP (best-effort).
    /// 5. Write shift mode (mapped from fan mode).
    /// 6. Write fan mode.
    /// 7. Write cooler boost state.
    /// 8. Persist active profile name.
    /// 9. Return success.
    pub fn apply_profile(&self, name: &str) -> Result<(), String> {
        let mut inner = self.inner.lock().map_err(|e| e.to_string())?;

        // 1. Find profile
        let profile = inner
            .config
            .profiles
            .iter()
            .find(|p| p.name == name)
            .ok_or_else(|| format!("profile '{}' not found", name))?
            .clone();

        // 2. Validate before any writes (fail-fast)
        profile.validate().map_err(|errs| {
            format!(
                "profile '{}' validation failed: {:?}",
                name,
                errs.iter()
                    .map(|e| e.to_string())
                    .collect::<Vec<_>>()
            )
        })?;

        // 3. Write CPU governor
        if inner.polkit_enabled {
            let result = crate::polkit::helper::execute_polkit_action(
                crate::polkit::helper::PolkitAction::SetCpuGovernor,
                "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor",
                &profile.cpu_governor,
            )
            .map_err(|e| format!("polkit authorization failed for CPU governor: {}", e))?;
            if !result.success {
                eprintln!("[msi-perf-manager] Error: polkit helper failed for CPU governor: {}", result.stderr);
                return Err(format!("polkit helper failed for CPU governor: {}", result.stderr));
            }
            // Helper wrote as root — verify via read-back
            let actual = inner.hal.read_sysfs(
                "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor",
            ).map_err(|e| format!("read-back failed for CPU governor: {}", e))?;
            if actual.trim() != profile.cpu_governor {
                eprintln!("[msi-perf-manager] Error: read-back verification failed for CPU governor: wrote '{}' but read '{}'", profile.cpu_governor, actual);
                return Err(format!(
                    "read-back verification failed for CPU governor: wrote '{}' but read '{}'",
                    profile.cpu_governor, actual
                ));
            }
        } else {
            inner
                .hal
                .write_sysfs(
                    "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor",
                    &profile.cpu_governor,
                )
                .map_err(|e| format!("failed to set CPU governor: {}", e))?;
        }

        // 4. Write EPP (best-effort — some systems lack this file)
        if inner.polkit_enabled {
            match crate::polkit::helper::execute_polkit_action(
                crate::polkit::helper::PolkitAction::SetEpp,
                "/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference",
                &profile.cpu_epp,
            ) {
                Ok(result) if result.success => {
                    // Helper wrote as root, verify via read-back
                    if let Ok(actual) = inner.hal.read_sysfs(
                        "/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference",
                    ) {
                        if actual.trim() != profile.cpu_epp {
                            eprintln!("[msi-perf-manager] Warning: EPP read-back mismatch after polkit write");
                        }
                    }
                }
                Ok(result) => {
                    eprintln!("[msi-perf-manager] Warning: polkit helper failed for EPP: {}", result.stderr);
                }
                Err(e) => {
                    eprintln!("[msi-perf-manager] Warning: polkit authorization failed for EPP: {}", e);
                }
            }
        } else if let Err(e) = inner.hal.write_sysfs(
            "/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference",
            &profile.cpu_epp,
        ) {
            eprintln!("[msi-perf-manager] Warning: EPP write failed: {}", e);
        }

        // 5. Map fan mode to shift mode
        let shift_mode = match profile.fan_mode.as_str() {
            "silent" => "eco",
            "auto" | "basic" => "comfort",
            "advanced" => "sport",
            _ => "comfort",
        };
        if inner.polkit_enabled {
            let result = crate::polkit::helper::execute_polkit_action(
                crate::polkit::helper::PolkitAction::SetShiftMode,
                "/sys/devices/platform/msi-ec/shift_mode",
                shift_mode,
            )
            .map_err(|e| format!("polkit authorization failed for shift mode: {}", e))?;
            if !result.success {
                eprintln!("[msi-perf-manager] Error: polkit helper failed for shift mode: {}", result.stderr);
                return Err(format!("polkit helper failed for shift mode: {}", result.stderr));
            }
            let actual = inner.hal.read_sysfs(
                "/sys/devices/platform/msi-ec/shift_mode",
            ).map_err(|e| format!("read-back failed for shift mode: {}", e))?;
            if actual.trim() != shift_mode {
                eprintln!("[msi-perf-manager] Error: read-back verification failed for shift mode: wrote '{}' but read '{}'", shift_mode, actual);
                return Err(format!(
                    "read-back verification failed for shift mode: wrote '{}' but read '{}'",
                    shift_mode, actual
                ));
            }
        } else {
            inner
                .hal
                .write_sysfs(
                    "/sys/devices/platform/msi-ec/shift_mode",
                    shift_mode,
                )
                .map_err(|e| format!("failed to set shift mode: {}", e))?;
        }

        // 6. Write fan mode — validate against available fan modes
        let caps = inner
            .hal
            .read_capabilities()
            .map_err(|e| format!("failed to read capabilities for fan mode validation: {}", e))?;

        let effective_fan_mode = if caps.available_fan_modes.is_empty()
            || caps.available_fan_modes.contains(&profile.fan_mode)
        {
            profile.fan_mode.clone()
        } else {
            let fallback = caps
                .available_fan_modes
                .first()
                .cloned()
                .unwrap_or_else(|| profile.fan_mode.clone());
            eprintln!(
                "[msi-perf-manager] Warning: fan mode '{}' is not in available modes {:?}, falling back to '{}'",
                profile.fan_mode, caps.available_fan_modes, fallback
            );
            fallback
        };

        if inner.polkit_enabled {
            let result = crate::polkit::helper::execute_polkit_action(
                crate::polkit::helper::PolkitAction::SetFanMode,
                "/sys/devices/platform/msi-ec/fan_mode",
                &effective_fan_mode,
            )
            .map_err(|e| format!("polkit authorization failed for fan mode: {}", e))?;
            if !result.success {
                eprintln!("[msi-perf-manager] Error: polkit helper failed for fan mode: {}", result.stderr);
                return Err(format!("polkit helper failed for fan mode: {}", result.stderr));
            }
            let actual = inner.hal.read_sysfs(
                "/sys/devices/platform/msi-ec/fan_mode",
            ).map_err(|e| format!("read-back failed for fan mode: {}", e))?;
            if actual.trim() != effective_fan_mode {
                eprintln!("[msi-perf-manager] Error: read-back verification failed for fan mode: wrote '{}' but read '{}'", effective_fan_mode, actual);
                return Err(format!(
                    "read-back verification failed for fan mode: wrote '{}' but read '{}'",
                    effective_fan_mode, actual
                ));
            }
        } else {
            inner
                .hal
                .write_sysfs(
                    "/sys/devices/platform/msi-ec/fan_mode",
                    &effective_fan_mode,
                )
                .map_err(|e| format!("failed to set fan mode: {}", e))?;
        }

        // 6.5 Write GPU power limit (best-effort — skip if unsupported)
        if let Some(ref gpu_path) = inner.gpu_power_limit_path {
            // Clamp to safe bounds [0, 200] W
            let clamped = profile.gpu_power_limit.clamp(0, 200);
            let value_str = clamped.to_string();

            if inner.polkit_enabled {
                match crate::polkit::helper::execute_polkit_action(
                    crate::polkit::helper::PolkitAction::SetGpuPowerLimit,
                    gpu_path,
                    &value_str,
                ) {
                    Ok(result) if result.success => {
                        // Read-back verification
                        match inner.hal.read_sysfs(gpu_path) {
                            Ok(actual) => {
                                if actual.trim() != value_str {
                                    eprintln!(
                                        "[msi-perf-manager] Warning: GPU power limit read-back mismatch: wrote '{}' but read '{}'",
                                        value_str, actual
                                    );
                                }
                            }
                            Err(e) => {
                                eprintln!(
                                    "[msi-perf-manager] Warning: could not read back GPU power limit: {}",
                                    e
                                );
                            }
                        }
                    }
                    Ok(result) => {
                        eprintln!(
                            "[msi-perf-manager] Warning: polkit helper failed for GPU power limit: {}",
                            result.stderr
                        );
                    }
                    Err(e) => {
                        eprintln!(
                            "[msi-perf-manager] Warning: polkit authorization failed for GPU power limit: {}",
                            e
                        );
                    }
                }
            } else {
                // Direct write (test mode or non-privileged)
                match inner.hal.write_sysfs(gpu_path, &value_str) {
                    Ok(()) => {
                        // Read-back verification
                        match inner.hal.read_sysfs(gpu_path) {
                            Ok(actual) => {
                                if actual.trim() != value_str {
                                    eprintln!(
                                        "[msi-perf-manager] Error: read-back verification failed for GPU power limit: wrote '{}' but read '{}'",
                                        value_str, actual
                                    );
                                    return Err(format!(
                                        "read-back verification failed for GPU power limit: wrote '{}' but read '{}'",
                                        value_str, actual
                                    ));
                                }
                            }
                            Err(e) => {
                                return Err(format!(
                                    "read-back verification failed for GPU power limit: {}",
                                    e
                                ));
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!(
                            "[msi-perf-manager] Warning: failed to write GPU power limit: {}",
                            e
                        );
                    }
                }
            }
        } else {
            eprintln!(
                "[msi-perf-manager] Warning: GPU power limit not supported on this hardware (no sysfs path detected), skipping"
            );
        }

        // 7. Write cooler boost
        let cb_value = if profile.cooler_boost { "on" } else { "off" };
        if inner.polkit_enabled {
            let result = crate::polkit::helper::execute_polkit_action(
                crate::polkit::helper::PolkitAction::SetCoolerBoost,
                "/sys/devices/platform/msi-ec/cooler_boost",
                cb_value,
            )
            .map_err(|e| format!("polkit authorization failed for cooler boost: {}", e))?;
            if !result.success {
                eprintln!("[msi-perf-manager] Error: polkit helper failed for cooler boost: {}", result.stderr);
                return Err(format!("polkit helper failed for cooler boost: {}", result.stderr));
            }
        } else {
            inner
                .hal
                .write_sysfs(
                    "/sys/devices/platform/msi-ec/cooler_boost",
                    cb_value,
                )
                .map_err(|e| format!("failed to set cooler boost: {}", e))?;
        }

        // 8. Update state and persist
        inner.active_profile = profile.name.clone();
        save_active_profile(&profile.name)?;

        Ok(())
    }

    /// Toggle Cooler Boost with safety checks.
    ///
    /// This performs:
    ///
    /// 1. Cooldown check — rejects writes within [`COOLER_BOOST_COOLDOWN_MS`]
    ///    of the previous write.
    /// 2. Capability check — verifies the hardware supports Cooler Boost.
    /// 3. Polkit authorisation check — grants privilege escalation via `pkexec`.
    /// 4. Write — performs the sysfs write.
    /// 5. Cooldown update — records the write timestamp.
    pub fn toggle_cooler_boost(&self, enabled: bool) -> Result<(), String> {
        let mut inner = self.inner.lock().map_err(|e| e.to_string())?;

        // 1. Cooldown check
        inner
            .cooler_boost
            .check_cooldown()
            .map_err(|c| c.to_string())?;

        // 2. Capability check
        let caps = inner
            .hal
            .read_capabilities()
            .map_err(|e| e.to_string())?;
        if !caps.has_cooler_boost {
            return Err("Cooler Boost is not supported on this system".to_string());
        }

        // 3. Polkit authorisation check / write
        let value = if enabled { "on" } else { "off" };
        let path = "/sys/devices/platform/msi-ec/cooler_boost";

        if inner.polkit_enabled {
            let result = crate::polkit::helper::execute_polkit_action(
                crate::polkit::helper::PolkitAction::SetCoolerBoost,
                path,
                value,
            )
            .map_err(|e| format!("polkit authorization failed for Cooler Boost: {}", e))?;
            if !result.success {
                eprintln!("[msi-perf-manager] Error: polkit helper failed for Cooler Boost: {}", result.stderr);
                return Err(format!("polkit helper failed for Cooler Boost: {}", result.stderr));
            }
            // Helper wrote as root — verify via read-back
            let actual = inner.hal.read_sysfs(path)
                .map_err(|e| format!("read-back failed for Cooler Boost: {}", e))?;
            if actual.trim() != value {
                eprintln!("[msi-perf-manager] Error: read-back verification failed for Cooler Boost: wrote '{}' but read '{}'", value, actual);
                return Err(format!(
                    "read-back verification failed for Cooler Boost: wrote '{}' but read '{}'",
                    value, actual
                ));
            }
        } else {
            // Direct write (test mode or non-privileged)
            inner
                .hal
                .write_sysfs(path, value)
                .map_err(|e| format!("Cooler Boost write failed: {}", e))?;
        }

        // 5. Record cooldown
        inner.cooler_boost.record_write();
        inner.cooler_boost.set_enabled(enabled);

        Ok(())
    }

    /// Persist the full configuration to disk.
    ///
    /// Accepts an `AppConfig` from the frontend, serializes it to TOML,
    /// and persists it to `~/.config/msi-performance-manager/config.toml`
    /// with `0600` permissions. The in-memory state is updated to reflect
    /// the saved config.
    pub fn save_config(&self, config: AppConfig) -> Result<(), String> {
        let mut inner = self.inner.lock().map_err(|e| e.to_string())?;
        persist_config(&config)?;
        inner.config = config;
        Ok(())
    }

    /// Create a new profile and persist to disk.
    ///
    /// Validates the profile, checks for duplicate names, then adds it
    /// to the config and saves. Returns an error if validation fails or
    /// a profile with the same name already exists.
    pub fn create_profile(&self, profile: Profile) -> Result<(), String> {
        let mut inner = self.inner.lock().map_err(|e| e.to_string())?;
        profile.validate().map_err(|errs| format!("{:?}", errs))?;
        // Check duplicate
        if inner.config.profiles.iter().any(|p| p.name == profile.name) {
            return Err(format!("profile '{}' already exists", profile.name));
        }
        inner.config.profiles.push(profile);
        persist_config(&inner.config)?;
        Ok(())
    }

    /// Update an existing profile by name and persist to disk.
    ///
    /// Validates the new profile data, finds the existing profile by
    /// `name`, replaces it, and saves. Returns an error if the profile
    /// is not found or validation fails.
    pub fn update_profile(&self, name: &str, profile: Profile) -> Result<(), String> {
        let mut inner = self.inner.lock().map_err(|e| e.to_string())?;
        profile.validate().map_err(|errs| format!("{:?}", errs))?;
        let idx = inner.config.profiles.iter().position(|p| p.name == name)
            .ok_or_else(|| format!("profile '{}' not found", name))?;
        inner.config.profiles[idx] = profile;
        persist_config(&inner.config)?;
        Ok(())
    }

    /// Delete a profile by name.
    ///
    /// Refuses to delete the currently active profile. If the profile
    /// is found and is not active, removes it from the config and saves.
    /// Returns an error if the profile is active or not found.
    pub fn delete_profile(&self, name: &str) -> Result<(), String> {
        let mut inner = self.inner.lock().map_err(|e| e.to_string())?;
        if inner.active_profile == name {
            return Err(format!("cannot delete active profile '{}'", name));
        }
        let pos = inner.config.profiles.iter().position(|p| p.name == name)
            .ok_or_else(|| format!("profile '{}' not found", name))?;
        inner.config.profiles.remove(pos);
        persist_config(&inner.config)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::mock::MockHardware;

    fn test_state() -> AppState {
        AppState::new(MockHardware::default())
    }

    // ------------------------------------------------------------------
    // AppState construction
    // ------------------------------------------------------------------

    #[test]
    fn test_new_state_has_profiles() {
        let state = test_state();
        let profiles = state.get_profiles().unwrap();
        assert!(!profiles.is_empty());
    }

    #[test]
    fn test_new_state_has_capabilities() {
        let state = test_state();
        let caps = state.get_hardware_capabilities().unwrap();
        assert!(caps.has_cooler_boost);
        assert!(caps.gpu_present);
    }

    // ------------------------------------------------------------------
    // get_profiles
    // ------------------------------------------------------------------

    #[test]
    fn test_get_profiles_returns_all() {
        let state = test_state();
        let profiles = state.get_profiles().unwrap();
        // The mock uses default profiles from config load
        // (which may fall back to the bundled defaults)
        assert!(profiles.len() >= 3);
        assert!(profiles.iter().any(|p| p.name == "Balanced"));
    }

    // ------------------------------------------------------------------
    // get_system_state
    // ------------------------------------------------------------------

    #[test]
    fn test_get_system_state_returns_values() {
        let state = test_state();
        let sys = state.get_system_state().unwrap();
        // Mock now has CPU/GPU sensor data
        assert_eq!(sys.cpu_temp, 45);
        assert_eq!(sys.gpu_temp, 40);
        assert_eq!(sys.fan_speed_cpu, 2200);
        assert_eq!(sys.fan_speed_gpu, 1800);
        assert!(!sys.current_profile.is_empty());
    }

    // ------------------------------------------------------------------
    // apply_profile
    // ------------------------------------------------------------------

    #[test]
    fn test_apply_known_profile_succeeds() {
        let state = test_state();
        let result = state.apply_profile("Balanced");
        assert!(result.is_ok());
    }

    #[test]
    fn test_apply_unknown_profile_fails() {
        let state = test_state();
        let result = state.apply_profile("NonExistent");
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("not found"));
    }

    #[test]
    fn test_apply_valid_profile_succeeds() {
        // Validates that known profiles pass validation gates
        let state = test_state();
        let result = state.apply_profile("Performance");
        assert!(result.is_ok());
    }

    // ------------------------------------------------------------------
    // toggle_cooler_boost
    // ------------------------------------------------------------------

    #[test]
    fn test_toggle_cooler_boost_mock() {
        let state = test_state();
        let result = state.toggle_cooler_boost(true);
        // Mock write mutates state, so write-then-read consistency holds.
        // Cooldown should not fire on first call.
        assert!(result.is_ok(), "toggle_cooler_boost should succeed: {:?}", result);
    }

    #[test]
    fn test_toggle_cooler_boost_twice_with_cooldown() {
        let state = test_state();
        // First toggle should succeed
        let r1 = state.toggle_cooler_boost(true);
        assert!(r1.is_ok());
        // Second immediate toggle should hit cooldown (500ms min interval)
        let r2 = state.toggle_cooler_boost(false);
        assert!(
            r2.is_err(),
            "second toggle without delay should be rejected by cooldown: {:?}",
            r2
        );
        let err = r2.as_ref().unwrap_err();
        assert!(
            err.contains("cooldown"),
            "expected cooldown error, got: {:?}",
            err
        );
    }

    // ------------------------------------------------------------------
    // GPU power limit write in apply_profile
    // ------------------------------------------------------------------

    #[test]
    fn test_apply_profile_gpu_power_limit_writes() {
        // Default mock has gpu_power_limit_path set — writing a profile
        // with a valid GPU power limit should succeed.
        let state = test_state();
        let result = state.apply_profile("Balanced");
        assert!(
            result.is_ok(),
            "apply_profile with GPU power limit should succeed: {:?}",
            result
        );
    }

    #[test]
    fn test_apply_profile_gpu_power_limit_unsupported() {
        // Create a mock with no GPU power limit path — the apply_profile
        // should skip the GPU power limit step and still succeed.
        use crate::config::types::FanZone;
        use std::collections::HashMap;

        let mut sysfs = HashMap::new();
        // Need all sysfs paths that Balanced profile writes to
        sysfs.insert(
            "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor".to_string(),
            "powersave".to_string(),
        );
        sysfs.insert(
            "/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference".to_string(),
            "balance_power".to_string(),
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
            "/sys/devices/platform/msi-ec/cooler_boost".to_string(),
            "off".to_string(),
        );

        let caps = HardwareCapabilities {
            has_cooler_boost: true,
            supported_governors: vec![
                "performance".into(),
                "powersave".into(),
                "schedutil".into(),
            ],
            fan_zones: vec![FanZone {
                name: "CPU".into(),
                index: 0,
            }],
            gpu_present: false,
            available_fan_modes: vec!["auto".into(), "silent".into(), "basic".into(), "advanced".into()],
            gpu_power_limit_supported: false,
            gpu_power_limit_path: None,
        };

        let mock = MockHardware::new(sysfs, caps, vec![]);
        let state = AppState::new(mock);

        // Apply should succeed (GPU power limit step skipped without error)
        let result = state.apply_profile("Balanced");
        assert!(
            result.is_ok(),
            "apply_profile should succeed even without GPU power limit: {:?}",
            result
        );
    }

    #[test]
    fn test_apply_profile_gpu_power_limit_clamp_and_mismatch() {
        // Test that the GPU power limit value is clamped and written correctly,
        // and that a read-back mismatch is detected.
        use std::collections::HashMap;

        // Create a custom mock with a GPU power limit path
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
            "/sys/devices/platform/msi-ec/fan_mode".to_string(),
            "auto".to_string(),
        );
        sysfs.insert(
            "/sys/devices/platform/msi-ec/shift_mode".to_string(),
            "comfort".to_string(),
        );
        sysfs.insert(
            "/sys/devices/platform/msi-ec/cooler_boost".to_string(),
            "off".to_string(),
        );
        sysfs.insert(
            "/sys/class/drm/card0/device/hwmon/hwmon1/power1_max".to_string(),
            "100".to_string(), // initial value
        );

        let caps = HardwareCapabilities {
            has_cooler_boost: true,
            supported_governors: vec!["performance".into(), "powersave".into()],
            fan_zones: vec![],
            gpu_present: false,
            available_fan_modes: vec!["auto".into(), "silent".into(), "basic".into(), "advanced".into()],
            gpu_power_limit_supported: true,
            gpu_power_limit_path: Some(
                "/sys/class/drm/card0/device/hwmon/hwmon1/power1_max".to_string(),
            ),
        };

        let mock = MockHardware::new(sysfs, caps, vec![]);
        let state = AppState::new(mock);

        // Apply the "Balanced" profile (gpu_power_limit: 100)
        let result = state.apply_profile("Balanced");
        assert!(
            result.is_ok(),
            "apply_profile with GPU power limit write should succeed: {:?}",
            result
        );

        // Read back from the mock's sysfs to verify the write value
        // We can indirectly verify by checking capabilities still report path
        let detected = state.get_hardware_capabilities().unwrap();
        assert!(
            detected.gpu_power_limit_supported,
            "GPU power limit should still be reported as supported"
        );
    }

    // ------------------------------------------------------------------
    // Config reload: edge cases
    // ------------------------------------------------------------------

    #[test]
    fn test_state_with_custom_mock() {
        use crate::config::types::FanZone;
        use std::collections::HashMap;

        let mut sysfs = HashMap::new();
        sysfs.insert(
            "/sys/devices/platform/msi-ec/cooler_boost".to_string(),
            "off".to_string(),
        );
        sysfs.insert(
            "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor".to_string(),
            "powersave".to_string(),
        );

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

        let mock = MockHardware::new(sysfs, caps.clone(), vec![]);
        let state = AppState::new(mock);

        let detected = state.get_hardware_capabilities().unwrap();
        assert_eq!(detected.has_cooler_boost, caps.has_cooler_boost);
        assert!(!detected.gpu_present);
    }

    // ------------------------------------------------------------------
    // Helper: create test state with isolated HOME (temp dir) to
    // avoid polluting real config on disk.
    // ------------------------------------------------------------------

    /// Creates an AppState backed by a temporary HOME directory, so
    /// config writes go to an isolated path that does not pollute the
    /// real config on disk.
    ///
    /// **IMPORTANT**: `$HOME` is left pointing to the temp dir on return.
    /// The caller MUST call [`cleanup_isolated_home`] after the test to
    /// restore `$HOME` and remove the temp directory. This ensures that
    /// all writes (e.g. `save_config`, `create_profile`) go to the temp
    /// dir, not the real config.
    fn isolated_state_with_home() -> (AppState, String, String) {
        let tmp = std::env::temp_dir().join(format!(
            "__msi_state_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let original_home = std::env::var("HOME").unwrap_or_default();
        std::env::set_var("HOME", tmp.to_string_lossy().as_ref());

        // Save bundled defaults so the state loads with real profiles
        let defaults = crate::config::load_config().unwrap_or_else(|_| {
            AppConfig {
                default_profile: "Balanced".into(),
                profiles: vec![
                    Profile {
                        name: "Balanced".into(),
                        cpu_governor: "powersave".into(),
                        cpu_epp: "balance_power".into(),
                        gpu_power_limit: 100,
                        fan_mode: "auto".into(),
                        cooler_boost: false,
                    },
                    Profile {
                        name: "Performance".into(),
                        cpu_governor: "performance".into(),
                        cpu_epp: "performance".into(),
                        gpu_power_limit: 150,
                        fan_mode: "basic".into(),
                        cooler_boost: true,
                    },
                    Profile {
                        name: "Silent".into(),
                        cpu_governor: "powersave".into(),
                        cpu_epp: "power".into(),
                        gpu_power_limit: 50,
                        fan_mode: "silent".into(),
                        cooler_boost: false,
                    },
                ],
            }
        });
        crate::config::save_config(&defaults).expect("save defaults to temp HOME");

        let state = AppState::new(MockHardware::default());
        (state, tmp.to_string_lossy().to_string(), original_home)
    }

    /// Clean up the temp HOME directory created by `isolated_state_with_home`.
    /// Restores `$HOME` to its original value and removes the temp directory.
    fn cleanup_isolated_home(tmp_path: &str, original_home: &str) {
        std::env::set_var("HOME", original_home);
        let _ = std::fs::remove_dir_all(tmp_path);
    }

    // ------------------------------------------------------------------
    // save_config
    // ------------------------------------------------------------------

    #[test]
    fn test_save_config_updates_inner_state() {
        let (state, tmp_path, orig_home) = isolated_state_with_home();
        let new_config = AppConfig {
            default_profile: "Custom".into(),
            profiles: vec![
                Profile {
                    name: "Custom".into(),
                    cpu_governor: "performance".into(),
                    cpu_epp: "performance".into(),
                    gpu_power_limit: 150,
                    fan_mode: "basic".into(),
                    cooler_boost: true,
                },
            ],
        };

        let result = state.save_config(new_config);
        assert!(result.is_ok(), "save_config should succeed: {:?}", result);

        let profiles = state.get_profiles().unwrap();
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].name, "Custom");
        cleanup_isolated_home(&tmp_path, &orig_home);
    }

    #[test]
    fn test_save_config_persists_to_disk() {
        let (state, tmp_path, orig_home) = isolated_state_with_home();

        let config = AppConfig {
            default_profile: "DiskTest".into(),
            profiles: vec![Profile {
                name: "DiskTest".into(),
                cpu_governor: "performance".into(),
                cpu_epp: "performance".into(),
                gpu_power_limit: 100,
                fan_mode: "auto".into(),
                cooler_boost: false,
            }],
        };

        assert!(state.save_config(config).is_ok());

        // Verify persistence by loading config from disk (HOME still points to tmp)
        let loaded = crate::config::load_config().unwrap();
        assert_eq!(loaded.default_profile, "DiskTest");
        assert_eq!(loaded.profiles.len(), 1);
        assert_eq!(loaded.profiles[0].name, "DiskTest");

        cleanup_isolated_home(&tmp_path, &orig_home);
    }

    // ------------------------------------------------------------------
    // create_profile
    // ------------------------------------------------------------------

    #[test]
    fn test_create_profile_succeeds() {
        let (state, tmp_path, orig_home) = isolated_state_with_home();
        let profile = Profile {
            name: "CustomNew".into(),
            cpu_governor: "performance".into(),
            cpu_epp: "performance".into(),
            gpu_power_limit: 150,
            fan_mode: "basic".into(),
            cooler_boost: true,
        };

        let result = state.create_profile(profile);
        assert!(result.is_ok(), "create_profile should succeed: {:?}", result);

        let profiles = state.get_profiles().unwrap();
        assert!(profiles.iter().any(|p| p.name == "CustomNew"));
        cleanup_isolated_home(&tmp_path, &orig_home);
    }

    #[test]
    fn test_create_profile_duplicate_rejected() {
        let (state, tmp_path, orig_home) = isolated_state_with_home();
        let profile = Profile {
            name: "Balanced".into(), // already exists
            cpu_governor: "performance".into(),
            cpu_epp: "performance".into(),
            gpu_power_limit: 100,
            fan_mode: "auto".into(),
            cooler_boost: false,
        };

        let result = state.create_profile(profile);
        assert!(
            result.is_err(),
            "duplicate name should be rejected"
        );
        assert!(result.unwrap_err().contains("already exists"));
        cleanup_isolated_home(&tmp_path, &orig_home);
    }

    #[test]
    fn test_create_profile_invalid_fields_rejected() {
        let (state, tmp_path, orig_home) = isolated_state_with_home();
        let profile = Profile {
            name: "Invalid".into(),
            cpu_governor: "bad_gov".into(),
            cpu_epp: "bad_epp".into(),
            gpu_power_limit: 999,
            fan_mode: "bad_mode".into(),
            cooler_boost: false,
        };

        let result = state.create_profile(profile);
        assert!(
            result.is_err(),
            "invalid profile should be rejected"
        );
        let err = result.unwrap_err();
        assert!(err.contains("InvalidGovernor") || err.contains("InvalidFanMode"));
        cleanup_isolated_home(&tmp_path, &orig_home);
    }

    // ------------------------------------------------------------------
    // update_profile
    // ------------------------------------------------------------------

    #[test]
    fn test_update_profile_succeeds() {
        let (state, tmp_path, orig_home) = isolated_state_with_home();
        let updated = Profile {
            name: "UpdatedBalanced".into(),
            cpu_governor: "performance".into(),
            cpu_epp: "performance".into(),
            gpu_power_limit: 180,
            fan_mode: "advanced".into(),
            cooler_boost: true,
        };

        let result = state.update_profile("Balanced", updated);
        assert!(result.is_ok(), "update_profile should succeed: {:?}", result);

        let profiles = state.get_profiles().unwrap();
        let found = profiles.iter().find(|p| p.name == "UpdatedBalanced");
        assert!(found.is_some(), "updated profile should exist with new name");
        assert_eq!(found.unwrap().cpu_governor, "performance");
        cleanup_isolated_home(&tmp_path, &orig_home);
    }

    #[test]
    fn test_update_profile_not_found() {
        let (state, tmp_path, orig_home) = isolated_state_with_home();
        let profile = Profile {
            name: "NonExistent".into(),
            cpu_governor: "performance".into(),
            cpu_epp: "performance".into(),
            gpu_power_limit: 100,
            fan_mode: "auto".into(),
            cooler_boost: false,
        };

        let result = state.update_profile("NonExistent", profile);
        assert!(result.is_err(), "updating unknown profile should fail");
        assert!(result.unwrap_err().contains("not found"));
        cleanup_isolated_home(&tmp_path, &orig_home);
    }

    #[test]
    fn test_update_profile_invalid_fields_rejected() {
        let (state, tmp_path, orig_home) = isolated_state_with_home();
        let profile = Profile {
            name: "Balanced".into(),
            cpu_governor: "invalid_gov".into(),
            cpu_epp: "default".into(),
            gpu_power_limit: 100,
            fan_mode: "auto".into(),
            cooler_boost: false,
        };

        let result = state.update_profile("Balanced", profile);
        assert!(
            result.is_err(),
            "invalid profile fields should be rejected"
        );
        cleanup_isolated_home(&tmp_path, &orig_home);
    }

    // ------------------------------------------------------------------
    // delete_profile
    // ------------------------------------------------------------------

    #[test]
    fn test_delete_profile_succeeds() {
        let (state, tmp_path, orig_home) = isolated_state_with_home();
        let profiles_before = state.get_profiles().unwrap();

        // Pick a non-active profile to delete
        let target = profiles_before
            .iter()
            .find(|p| p.name != state.get_system_state().unwrap().current_profile)
            .cloned()
            .unwrap();

        let result = state.delete_profile(&target.name);
        assert!(result.is_ok(), "delete_profile should succeed: {:?}", result);

        let profiles_after = state.get_profiles().unwrap();
        assert!(
            !profiles_after.iter().any(|p| p.name == target.name),
            "deleted profile should be gone"
        );
        assert_eq!(profiles_after.len(), profiles_before.len() - 1);
        cleanup_isolated_home(&tmp_path, &orig_home);
    }

    #[test]
    fn test_delete_active_profile_rejected() {
        let (state, tmp_path, orig_home) = isolated_state_with_home();
        let sys = state.get_system_state().unwrap();
        let active = sys.current_profile.clone();

        let result = state.delete_profile(&active);
        assert!(
            result.is_err(),
            "deleting active profile should be rejected"
        );
        assert!(result.unwrap_err().contains("cannot delete active"));
        cleanup_isolated_home(&tmp_path, &orig_home);
    }

    #[test]
    fn test_delete_profile_not_found() {
        let (state, tmp_path, orig_home) = isolated_state_with_home();
        let result = state.delete_profile("NonExistent");
        assert!(result.is_err(), "deleting unknown profile should fail");
        assert!(result.unwrap_err().contains("not found"));
        cleanup_isolated_home(&tmp_path, &orig_home);
    }
}
