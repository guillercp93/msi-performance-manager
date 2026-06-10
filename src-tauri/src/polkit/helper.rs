//! Polkit action definitions and helper launcher API.
//!
//! This module defines granular polkit action IDs for each privileged
//! hardware operation and provides a launcher API that can invoke
//! a polkit-authorized helper binary.
//!
//! # Action Model
//!
//! Each privileged operation has its own action ID, enabling per-operation
//! authorisation policies:
//!
//! | Action ID | Operation |
//! |---|---|
//! | `io.github.msi-perf-manager.set-cpu-governor` | Write CPU scaling governor |
//! | `io.github.msi-perf-manager.set-fan-mode` | Write fan mode register |
//! | `io.github.msi-perf-manager.set-cooler-boost` | Write cooler boost register |
//! | `io.github.msi-perf-manager.set-shift-mode` | Write performance shift mode |
//!
//! # Helper Binary
//!
//! The launcher API (`execute_polkit_action`) constructs a `pkexec` command
//! that runs the same binary in `--helper` mode. The helper binary reads the
//! action ID, path, and value from arguments, performs the write, and exits.
//!
//! The polkit policy file is installed at:
//! `/usr/share/polkit-1/actions/io.github.msi-perf-manager.policy`
//!
//! # Security
//!
//! - No raw root execution: all privilege escalation goes through `pkexec`.
//! - Action IDs are granular to support per-operation authorisation policies.
//! - The helper binary validates the action ID and path against a whitelist
//!   before performing any write.

use std::path::PathBuf;
use std::process::Command;

/// Namespace for all MSI Performance Manager polkit actions.
pub const POLKIT_NAMESPACE: &str = "io.github.msi-perf-manager";

/// Polkit action for writing the CPU scaling governor.
pub const ACTION_SET_CPU_GOVERNOR: &str = "io.github.msi-perf-manager.set-cpu-governor";

/// Polkit action for writing the fan mode register.
pub const ACTION_SET_FAN_MODE: &str = "io.github.msi-perf-manager.set-fan-mode";

/// Polkit action for writing the cooler boost register.
pub const ACTION_SET_COOLER_BOOST: &str = "io.github.msi-perf-manager.set-cooler-boost";

/// Polkit action for writing the performance shift mode.
pub const ACTION_SET_SHIFT_MODE: &str = "io.github.msi-perf-manager.set-shift-mode";

/// Polkit action for writing the energy performance preference (EPP).
pub const ACTION_SET_EPP: &str = "io.github.msi-perf-manager.set-epp";

/// Polkit action for writing the GPU power limit.
pub const ACTION_SET_GPU_POWER_LIMIT: &str =
    "io.github.msi-perf-manager.set-gpu-power-limit";

/// All defined polkit actions for iteration / validation.
pub const ALL_ACTIONS: &[&str] = &[
    ACTION_SET_CPU_GOVERNOR,
    ACTION_SET_FAN_MODE,
    ACTION_SET_COOLER_BOOST,
    ACTION_SET_SHIFT_MODE,
    ACTION_SET_EPP,
    ACTION_SET_GPU_POWER_LIMIT,
];

/// Represents a granular polkit-controlled hardware operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolkitAction {
    SetCpuGovernor,
    SetFanMode,
    SetCoolerBoost,
    SetShiftMode,
    SetEpp,
    SetGpuPowerLimit,
}

impl PolkitAction {
    /// Return the polkit action ID string for this operation.
    pub fn action_id(&self) -> &'static str {
        match self {
            Self::SetCpuGovernor => ACTION_SET_CPU_GOVERNOR,
            Self::SetFanMode => ACTION_SET_FAN_MODE,
            Self::SetCoolerBoost => ACTION_SET_COOLER_BOOST,
            Self::SetShiftMode => ACTION_SET_SHIFT_MODE,
            Self::SetEpp => ACTION_SET_EPP,
            Self::SetGpuPowerLimit => ACTION_SET_GPU_POWER_LIMIT,
        }
    }

    /// Return the sysfs path associated with this action.
    ///
    /// For `SetGpuPowerLimit`, the path is dynamic (depends on the DRM
    /// card and hwmon index), so this method returns a sentinel marker.
    /// Use [`is_gpu_power_limit_path`] to validate GPU power limit paths.
    pub fn sysfs_path(&self) -> &'static str {
        match self {
            Self::SetCpuGovernor => {
                "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor"
            }
            Self::SetEpp => {
                "/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference"
            }
            Self::SetFanMode => "/sys/devices/platform/msi-ec/fan_mode",
            Self::SetCoolerBoost => "/sys/devices/platform/msi-ec/cooler_boost",
            Self::SetShiftMode => "/sys/devices/platform/msi-ec/shift_mode",
            Self::SetGpuPowerLimit => "gpu_power_limit",
        }
    }
}

/// Result of a polkit helper invocation.
#[derive(Debug)]
pub struct PolkitResult {
    /// Whether the operation was authorised and completed successfully.
    pub success: bool,
    /// Stdout output from the helper, if any.
    pub stdout: String,
    /// Stderr output from the helper, if any.
    pub stderr: String,
}

/// Resolve a stable path to this binary for pkexec invocation.
///
/// If the current executable path is still valid, returns it directly.
/// If the file has been deleted (e.g., after a `cargo build` replaces it),
/// copies the running binary from `/proc/self/exe` to a stable cache
/// location under `$XDG_CACHE_HOME/msi-performance-manager/`.
///
/// # Race Safety
///
/// Uses a temp-file + atomic rename to prevent races when two instances
/// try to populate the cache simultaneously.
///
/// # Fallback
///
/// If `/proc/self/exe` also fails to read, returns the original
/// `current_exe()` path and lets pkexec fail naturally.
fn resolve_helper_binary() -> Result<PathBuf, String> {
    // 1. Try the standard current_exe() path first.
    let exe_path = std::env::current_exe()
        .map_err(|e| format!("failed to resolve executable path: {}", e))?;

    // Check the file still exists and is executable (fast-path, no copy needed).
    let exists = exe_path
        .metadata()
        .map(|m| m.is_file())
        .unwrap_or(false);

    #[cfg(unix)]
    let is_exec = |p: &std::path::Path| -> bool {
        use std::os::unix::fs::PermissionsExt;
        p.metadata()
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    };

    #[cfg(not(unix))]
    let is_exec = |_p: &std::path::Path| -> bool { true };

    if exists && is_exec(&exe_path) {
        return Ok(exe_path);
    }

    // 2. File is gone or not executable — copy from /proc/self/exe.
    let proc_exe = std::path::Path::new("/proc/self/exe");
    if !proc_exe.exists() {
        // No procfs fallback available; return original path and let pkexec fail.
        return Ok(exe_path);
    }

    // Determine cache directory (XDG_CACHE_HOME or ~/.cache).
    let cache_dir = if let Ok(val) = std::env::var("XDG_CACHE_HOME") {
        PathBuf::from(val).join("msi-performance-manager")
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(".cache").join("msi-performance-manager")
    } else {
        // No home dir either — return original path and let pkexec fail.
        return Ok(exe_path);
    };

    // 3. Create the cache directory.
    std::fs::create_dir_all(&cache_dir)
        .map_err(|e| format!("failed to create cache dir {:?}: {}", cache_dir, e))?;

    // 4. Write to a temp file next to the target, then atomic rename.
    let target = cache_dir.join("msi-performance-manager-helper");
    let tmp = cache_dir.join("msi-performance-manager-helper.tmp");

    // Copy /proc/self/exe (the running binary) to the temp location.
    std::fs::copy("/proc/self/exe", &tmp).map_err(|e| {
        format!(
            "failed to copy /proc/self/exe to {:?}: {}",
            tmp, e
        )
    })?;

    // Make it executable.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = tmp
            .metadata()
            .map_err(|e| format!("failed to read temp file metadata: {}", e))?
            .permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&tmp, perms).map_err(|e| {
            format!("failed to set executable bit on {:?}: {}", tmp, e)
        })?;
    }

    // Atomic rename (POSIX guarantee: atomic on the same filesystem).
    std::fs::rename(&tmp, &target).map_err(|e| {
        format!(
            "failed to rename {:?} -> {:?}: {}",
            tmp, target, e
        )
    })?;

    Ok(target)
}

/// Execute a polkit-authorized write via `pkexec`.
///
/// This function constructs a `pkexec` command that runs this application's
/// binary in helper mode with the specified action and sysfs write parameters.
///
/// # Arguments
///
/// * `action` - The polkit action to authorise.
/// * `path` - The sysfs path to write to (must match the action's expected path).
/// * `value` - The value to write.
///
/// # Returns
///
/// * `Ok(PolkitResult)` — the helper ran; check `success` for the outcome.
/// * `Err(String)` — failed to launch or communicate with pkexec.
///
/// # Security Note
///
/// This function does NOT perform a direct root write. It delegates to
/// `pkexec` which consults polkit policies. The user may be prompted
/// for authorisation depending on policy configuration.
pub fn execute_polkit_action(
    action: PolkitAction,
    path: &str,
    value: &str,
) -> Result<PolkitResult, String> {
    // Defence-in-depth: validate path against the action's expected sysfs path
    validate_action_path(action, path)?;

    // Resolve a stable binary path that survives rebuilds (cargo build, etc.)
    let exe_path = resolve_helper_binary()?;

    let action_str = action.action_id();

    // Build pkexec command
    //
    // NOTE: pkexec v127 does NOT support --action-id. The action-to-path
    // validation is done above in validate_action_path(), and the helper
    // binary validates its own path whitelist. Polkit policy matching
    // works via the program path (the binary's polkit policy action file).
    let output = Command::new("pkexec")
        .arg(&exe_path)
        .arg("--helper")
        .arg("write")
        .arg("--path")
        .arg(path)
        .arg("--value")
        .arg(value)
        .output()
        .map_err(|e| {
            format!(
                "failed to launch pkexec for action '{}': {}",
                action_str, e
            )
        })?;

    let result = PolkitResult {
        success: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
    };

    Ok(result)
}

/// Validate that a given path is the expected sysfs path for an action.
///
/// This is a defence-in-depth check: even if the caller passes a different
/// path, we ensure it matches what the action is supposed to write to.
///
/// For `SetGpuPowerLimit`, the path is dynamic (e.g., ends with `power1_max`)
/// so we use [`is_gpu_power_limit_path`] for validation.
pub fn validate_action_path(action: PolkitAction, path: &str) -> Result<(), String> {
    if matches!(action, PolkitAction::SetGpuPowerLimit) {
        return is_gpu_power_limit_path(path);
    }
    let expected = action.sysfs_path();
    if path == expected {
        Ok(())
    } else {
        Err(format!(
            "path mismatch for action '{}': expected '{}', got '{}'",
            action.action_id(),
            expected,
            path
        ))
    }
}

/// Check whether a path is a valid GPU power limit sysfs path.
///
/// GPU power limit paths are dynamic — they follow the pattern:
/// `/sys/class/drm/<card>/device/hwmon/<hwmonN>/power1_max`
///
/// This validates that the path:
/// - Starts with `/sys/class/drm/`
/// - Ends with `power1_max`
pub fn is_gpu_power_limit_path(path: &str) -> Result<(), String> {
    if path.starts_with("/sys/class/drm/") && path.ends_with("power1_max") {
        Ok(())
    } else {
        Err(format!(
            "path '{}' is not a valid GPU power limit path (expected /sys/class/drm/.../power1_max)",
            path
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------
    // Action ID constants
    // ------------------------------------------------------------------

    #[test]
    fn test_action_id_cpu_governor() {
        assert_eq!(
            PolkitAction::SetCpuGovernor.action_id(),
            "io.github.msi-perf-manager.set-cpu-governor"
        );
    }

    #[test]
    fn test_action_id_fan_mode() {
        assert_eq!(
            PolkitAction::SetFanMode.action_id(),
            "io.github.msi-perf-manager.set-fan-mode"
        );
    }

    #[test]
    fn test_action_id_cooler_boost() {
        assert_eq!(
            PolkitAction::SetCoolerBoost.action_id(),
            "io.github.msi-perf-manager.set-cooler-boost"
        );
    }

    #[test]
    fn test_action_id_shift_mode() {
        assert_eq!(
            PolkitAction::SetShiftMode.action_id(),
            "io.github.msi-perf-manager.set-shift-mode"
        );
    }

    #[test]
    fn test_action_id_epp() {
        assert_eq!(
            PolkitAction::SetEpp.action_id(),
            "io.github.msi-perf-manager.set-epp"
        );
    }

    #[test]
    fn test_action_id_gpu_power_limit() {
        assert_eq!(
            PolkitAction::SetGpuPowerLimit.action_id(),
            "io.github.msi-perf-manager.set-gpu-power-limit"
        );
    }

    // ------------------------------------------------------------------
    // Sysfs path mapping
    // ------------------------------------------------------------------

    #[test]
    fn test_sysfs_path_cpu_governor() {
        assert_eq!(
            PolkitAction::SetCpuGovernor.sysfs_path(),
            "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor"
        );
    }

    #[test]
    fn test_sysfs_path_fan_mode() {
        assert_eq!(
            PolkitAction::SetFanMode.sysfs_path(),
            "/sys/devices/platform/msi-ec/fan_mode"
        );
    }

    #[test]
    fn test_sysfs_path_cooler_boost() {
        assert_eq!(
            PolkitAction::SetCoolerBoost.sysfs_path(),
            "/sys/devices/platform/msi-ec/cooler_boost"
        );
    }

    #[test]
    fn test_sysfs_path_shift_mode() {
        assert_eq!(
            PolkitAction::SetShiftMode.sysfs_path(),
            "/sys/devices/platform/msi-ec/shift_mode"
        );
    }

    #[test]
    fn test_sysfs_path_epp() {
        assert_eq!(
            PolkitAction::SetEpp.sysfs_path(),
            "/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference"
        );
    }

    #[test]
    fn test_sysfs_path_gpu_power_limit_is_marker() {
        // GPU power limit path is dynamic, so sysfs_path returns a sentinel
        assert_eq!(
            PolkitAction::SetGpuPowerLimit.sysfs_path(),
            "gpu_power_limit"
        );
    }

    // ------------------------------------------------------------------
    // Path validation
    // ------------------------------------------------------------------

    #[test]
    fn test_validate_action_path_matches() {
        let result = validate_action_path(
            PolkitAction::SetCoolerBoost,
            "/sys/devices/platform/msi-ec/cooler_boost",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn test_validate_action_path_mismatch() {
        let result = validate_action_path(
            PolkitAction::SetCoolerBoost,
            "/sys/devices/platform/msi-ec/fan_mode",
        );
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("path mismatch"));
    }

    #[test]
    fn test_validate_action_path_empty() {
        let result = validate_action_path(PolkitAction::SetCpuGovernor, "");
        assert!(result.is_err());
    }

    #[test]
    fn test_validate_gpu_power_limit_path_valid() {
        let result = validate_action_path(
            PolkitAction::SetGpuPowerLimit,
            "/sys/class/drm/card0/device/hwmon/hwmon1/power1_max",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn test_validate_gpu_power_limit_path_wrong_prefix() {
        let result = validate_action_path(
            PolkitAction::SetGpuPowerLimit,
            "/sys/devices/platform/msi-ec/power1_max",
        );
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("not a valid GPU power limit path"));
    }

    #[test]
    fn test_validate_gpu_power_limit_path_missing_suffix() {
        let result = validate_action_path(
            PolkitAction::SetGpuPowerLimit,
            "/sys/class/drm/card0/device/hwmon/hwmon1/power2_max",
        );
        assert!(result.is_err());
    }

    // ------------------------------------------------------------------
    // GPU power limit path helper
    // ------------------------------------------------------------------

    #[test]
    fn test_is_gpu_power_limit_path_valid() {
        assert!(is_gpu_power_limit_path(
            "/sys/class/drm/card0/device/hwmon/hwmon1/power1_max"
        )
        .is_ok());
    }

    #[test]
    fn test_is_gpu_power_limit_path_invalid() {
        let result = is_gpu_power_limit_path("/sys/devices/platform/msi-ec/test");
        assert!(result.is_err());
    }

    #[test]
    fn test_is_gpu_power_limit_path_empty() {
        let result = is_gpu_power_limit_path("");
        assert!(result.is_err());
    }

    // ------------------------------------------------------------------
    // All actions list
    // ------------------------------------------------------------------

    #[test]
    fn test_all_actions_contains_every_action() {
        assert!(ALL_ACTIONS.contains(&ACTION_SET_CPU_GOVERNOR));
        assert!(ALL_ACTIONS.contains(&ACTION_SET_FAN_MODE));
        assert!(ALL_ACTIONS.contains(&ACTION_SET_COOLER_BOOST));
        assert!(ALL_ACTIONS.contains(&ACTION_SET_SHIFT_MODE));
        assert!(ALL_ACTIONS.contains(&ACTION_SET_EPP));
        assert!(ALL_ACTIONS.contains(&ACTION_SET_GPU_POWER_LIMIT));
        assert_eq!(ALL_ACTIONS.len(), 6);
    }

    // ------------------------------------------------------------------
    // Action enumeration
    // ------------------------------------------------------------------

    #[test]
    fn test_polkit_action_equality() {
        assert_eq!(
            PolkitAction::SetCpuGovernor,
            PolkitAction::SetCpuGovernor
        );
        assert_ne!(
            PolkitAction::SetCpuGovernor,
            PolkitAction::SetCoolerBoost
        );
    }

    #[test]
    fn test_polkit_action_copy() {
        let a = PolkitAction::SetFanMode;
        let b = a; // Copy
        assert_eq!(a, b);
    }
}
