//! Tauri IPC command handlers.
//!
//! This module provides the `#[tauri::command]` functions that the Preact
//! frontend invokes via `invoke()`. Each command delegates to the
//! [`AppState`] managed by Tauri.
//!
//! # Commands
//!
//! | Command | Return | Description |
//! |---|---|---|
//! | `get_profiles` | `Vec<Profile>` | List configured profiles |
//! | `apply_profile` | `Result<(), String>` | Apply a named profile |
//! | `get_hardware_capabilities` | `HardwareCapabilities` | Detect hardware capabilities |
//! | `get_system_state` | `SystemState` | Snapshot of current sensors & state |
//! | `toggle_cooler_boost` | `Result<(), String>` | Toggle Cooler Boost on/off |
//! | `run_diagnostics` | `String` | Run self-check and return report |
//! | `save_config` | `Result<(), String>` | Persist full configuration to disk |
//! | `create_profile` | `Result<(), String>` | Create a new profile with validation |
//! | `update_profile` | `Result<(), String>` | Update an existing profile by name |
//! | `delete_profile` | `Result<(), String>` | Delete a profile (refuses if active) |

use crate::config::types::*;
use crate::config::AppConfig;
use crate::daemon::state::AppState;
use crate::diagnostics;
use tauri::State;

/// Return the list of configured performance profiles from the daemon.
#[tauri::command]
pub fn get_profiles(state: State<'_, AppState>) -> Result<Vec<Profile>, String> {
    state.get_profiles()
}

/// Apply a named performance profile to the system.
///
/// The daemon validates the profile, writes CPU governor, shift mode,
/// fan mode, and cooler boost, then persists the active profile name.
#[tauri::command]
pub fn apply_profile(state: State<'_, AppState>, name: String) -> Result<(), String> {
    state.apply_profile(&name)
}

/// Return detected hardware capabilities.
///
/// Probes Cooler Boost support, available CPU governors, fan zones,
/// and GPU presence. No hardware state is changed during detection.
#[tauri::command]
pub fn get_hardware_capabilities(
    state: State<'_, AppState>,
) -> Result<HardwareCapabilities, String> {
    state.get_hardware_capabilities()
}

/// Return a snapshot of current system state including sensor readings.
///
/// Sensor fields default to 0 if the corresponding sysfs path is
/// unavailable (e.g., `msi-ec` kernel module not loaded).
#[tauri::command]
pub fn get_system_state(state: State<'_, AppState>) -> Result<SystemState, String> {
    state.get_system_state()
}

/// Toggle Cooler Boost mode with full safety checks.
///
/// Enforces:
/// - 500 ms cooldown between writes
/// - Capability detection (must support Cooler Boost)
/// - Read-back verification after write
#[tauri::command]
pub fn toggle_cooler_boost(state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    state.toggle_cooler_boost(enabled)
}

/// Run a self-diagnostics check with persistent logging.
///
/// Uses the [`diagnostics`] module to:
/// - Read the full EC dump via `msi-ec/ec_dump`
/// - Compare current sensor state against expected values
/// - Persist a diagnostic log to `~/.config/msi-performance-manager/diagnostics/`
///
/// Returns a formatted report string with health status and anomalies.
#[tauri::command]
pub fn run_diagnostics(state: State<'_, AppState>) -> Result<String, String> {
    let caps = state.get_hardware_capabilities()?;
    let sys = state.get_system_state()?;
    let profiles = state.get_profiles()?;
    let active_name = sys.current_profile.clone();

    // Run structured diagnostics via the diagnostics module
    let diag = diagnostics::run_diagnostics(
        &sys,
        &active_name,
    );

    let mut report = String::new();
    report.push_str("=== MSI Performance Manager Diagnostics ===\n\n");
    report.push_str(&format!("Timestamp: {}\n", diag.timestamp));
    report.push_str(&format!("Active profile: {}\n", sys.current_profile));
    report.push_str(&format!("CPU governor: {}\n", sys.cpu_governor));
    report.push_str(&format!(
        "Cooler Boost: {}\n",
        if sys.cooler_boost { "ON" } else { "OFF" }
    ));
    report.push_str(&format!("CPU temp: {}°C\n", sys.cpu_temp));
    report.push_str(&format!("GPU temp: {}°C\n", sys.gpu_temp));
    report.push_str(&format!("CPU fan: {} RPM\n", sys.fan_speed_cpu));
    report.push_str(&format!("GPU fan: {} RPM\n", sys.fan_speed_gpu));
    report.push_str(&format!(
        "Cooler Boost supported: {}\n",
        caps.has_cooler_boost
    ));
    report.push_str(&format!("GPU present: {}\n", caps.gpu_present));
    report.push_str(&format!("Supported governors: {:?}\n", caps.supported_governors));
    report.push_str(&format!("Fan zones: {:?}\n", caps.fan_zones));
    report.push_str(&format!("Profiles configured: {}\n", profiles.len()));

    // Anomalies
    if diag.anomalies.is_empty() {
        report.push_str("\nAnomalies: None\n");
    } else {
        report.push_str("\nAnomalies:\n");
        for a in &diag.anomalies {
            report.push_str(&format!("  - {}\n", a));
        }
    }

    // EC dump
    report.push_str("\n--- EC Dump ---\n");
    report.push_str(&diag.ec_dump);
    report.push_str("\n---\n");

    // Log path
    report.push_str(&format!("\nDiagnostic log: {}\n", diag.log_path.display()));

    if diag.healthy {
        report.push_str("\nStatus: OK\n");
    } else {
        report.push_str("\nStatus: ANOMALIES DETECTED\n");
    }

    Ok(report)
}

/// Persist the full configuration to disk.
///
/// Accepts an `AppConfig` from the frontend, serializes it to TOML,
/// and writes it to `~/.config/msi-performance-manager/config.toml`
/// with `0600` permissions. The daemon's in-memory state is updated
/// to match the saved config.
///
/// # Errors
///
/// - Returns `Err` if the config cannot be serialized or written to disk.
/// - Does NOT validate individual profile fields (the frontend should
///   validate before sending; create/update_profile do validate).
#[tauri::command]
pub fn save_config(state: State<'_, AppState>, config: AppConfig) -> Result<(), String> {
    state.save_config(config)
}

/// Create a new performance profile.
///
/// The profile is validated (governor, EPP, fan mode, power limit bounds)
/// before being added. Duplicate profile names are rejected.
///
/// # Errors
///
/// - `Err` if validation fails (list of [`ValidationError`]s).
/// - `Err` if a profile with the same name already exists.
/// - `Err` if the config cannot be written to disk.
#[tauri::command]
pub fn create_profile(state: State<'_, AppState>, profile: Profile) -> Result<(), String> {
    state.create_profile(profile)
}

/// Update an existing performance profile.
///
/// Finds the profile by `name`, replaces it with the new `profile`
/// data, and persists. The new profile data is validated before saving.
///
/// # Errors
///
/// - `Err` if `name` does not match any existing profile.
/// - `Err` if validation of the new profile data fails.
/// - `Err` if the config cannot be written to disk.
#[tauri::command]
pub fn update_profile(state: State<'_, AppState>, name: String, profile: Profile) -> Result<(), String> {
    state.update_profile(&name, profile)
}

/// Delete a performance profile.
///
/// The currently active profile CANNOT be deleted — deactivate it first
/// by applying a different profile.
///
/// # Errors
///
/// - `Err` if the named profile is currently active.
/// - `Err` if the named profile does not exist.
/// - `Err` if the config cannot be written to disk.
#[tauri::command]
pub fn delete_profile(state: State<'_, AppState>, name: String) -> Result<(), String> {
    state.delete_profile(&name)
}
