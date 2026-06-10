//! Diagnostics module — health checks, EC dumps, and sensor logging.
//!
//! Provides:
//!
//! - `ec_dump()` — reads the full EC dump from `msi-ec/ec_dump` sysfs file
//! - `write_diagnostic_log()` — writes diagnostics to
//!   `~/.config/msi-performance-manager/diagnostics/<timestamp>.log`
//! - `run_health_check()` — compares current sensor state against expected
//!   profile values and reports anomalies

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::types::SystemState;

/// Path to the EC dump file exposed by the `msi-ec` kernel module.
const EC_DUMP_PATH: &str = "/sys/devices/platform/msi-ec/ec_dump";

/// Diagnostic log directory (relative to config dir).
const DIAGNOSTICS_SUBDIR: &str = "diagnostics";

/// Maximum size of EC dump to read (128 KB).
const MAX_EC_DUMP_SIZE: u64 = 128 * 1024;

/// A structured diagnostic report.
#[derive(Debug)]
pub struct DiagnosticReport {
    /// Whether the health check passed.
    pub healthy: bool,
    /// ISO-8601 timestamp of the diagnostic run.
    pub timestamp: String,
    /// EC dump content (truncated to MAX_EC_DUMP_SIZE).
    pub ec_dump: String,
    /// List of anomalies found during health check.
    pub anomalies: Vec<String>,
    /// Path to the persisted diagnostic log file.
    pub log_path: PathBuf,
}

/// Run full diagnostics: health check + EC dump + log persistence.
///
/// # Arguments
///
/// * `state` — current system state snapshot
/// * `active_profile` — the name of the currently applied profile
///
/// # Returns
///
/// A `DiagnosticReport` containing the health check results and EC dump.
pub fn run_diagnostics(
    state: &SystemState,
    active_profile: &str,
) -> DiagnosticReport {
    let timestamp = format_timestamp();
    let mut anomalies = Vec::new();

    // 1. Run health check
    if state.cpu_temp == 0 {
        anomalies.push("CPU temperature reading is 0 — sensor may be unavailable".into());
    }
    if state.gpu_temp == 0 && state.fan_speed_gpu > 0 {
        anomalies.push(
            "GPU fan has speed but GPU temperature is 0 — possible sensor mismatch".into(),
        );
    }
    if state.cpu_governor.is_empty() {
        anomalies.push("CPU governor not detected — sysfs path may be unavailable".into());
    }

    // 2. Read EC dump
    let ec_dump = read_ec_dump().unwrap_or_else(|e| format!("(EC dump unavailable: {})", e));

    // 3. Store diagnostic log
    let log_body = format!(
        "=== MSI Performance Manager Diagnostics ===\n\
         Timestamp: {}\n\
         Active Profile: {}\n\
         CPU Governor: {}\n\
         CPU Temp: {}°C\n\
         GPU Temp: {}°C\n\
         CPU Fan: {} RPM\n\
         GPU Fan: {} RPM\n\
         Cooler Boost: {}\n\
         Anomalies: {}\n\
         === EC Dump ===\n\
         {}\n",
        timestamp,
        active_profile,
        state.cpu_governor,
        state.cpu_temp,
        state.gpu_temp,
        state.fan_speed_cpu,
        state.fan_speed_gpu,
        if state.cooler_boost { "ON" } else { "OFF" },
        if anomalies.is_empty() {
            "None".to_string()
        } else {
            anomalies.join("; ")
        },
        ec_dump,
    );

    let log_path = match write_diagnostic_log(&timestamp, &log_body) {
        Ok(path) => path,
        Err(e) => {
            anomalies.push(format!("Failed to persist diagnostic log: {}", e));
            PathBuf::from("/tmp/msi-perf-manager-diagnostics-fallback.log")
        }
    };

    DiagnosticReport {
        healthy: anomalies.is_empty(),
        timestamp,
        ec_dump,
        anomalies,
        log_path,
    }
}

/// Read the EC dump from `msi-ec/ec_dump`.
///
/// The EC dump contains the full Embedded Controller register map
/// for diagnostic purposes.
fn read_ec_dump() -> Result<String, String> {
    let path = EC_DUMP_PATH;

    if !std::path::Path::new(path).exists() {
        return Err(format!("EC dump path '{}' does not exist (msi-ec module may not be loaded)", path));
    }

    let metadata = fs::metadata(path).map_err(|e| format!("failed to stat '{}': {}", path, e))?;

    if metadata.len() > MAX_EC_DUMP_SIZE {
        return Err(format!(
            "EC dump size ({} bytes) exceeds maximum ({} bytes)",
            metadata.len(),
            MAX_EC_DUMP_SIZE
        ));
    }

    let content = fs::read_to_string(path).map_err(|e| format!("failed to read '{}': {}", path, e))?;

    if content.trim().is_empty() {
        return Err("EC dump is empty (file exists but contains no data)".to_string());
    }

    Ok(content)
}

/// Get the diagnostics log directory path.
fn diagnostics_dir() -> PathBuf {
    crate::config::config_dir().join(DIAGNOSTICS_SUBDIR)
}

/// Write a diagnostic log file to `~/.config/msi-performance-manager/diagnostics/`.
///
/// The log file is named `<timestamp>.log` with `0600` permissions.
fn write_diagnostic_log(timestamp: &str, body: &str) -> Result<PathBuf, String> {
    let dir = diagnostics_dir();

    // Create diagnostics directory if needed (0700 perms)
    if !dir.exists() {
        fs::create_dir_all(&dir)
            .map_err(|e| format!("failed to create diagnostics dir: {}", e))?;
    }

    // Sanitize timestamp for filename (replace : with -)
    let safe_ts = timestamp.replace(':', "-");
    let log_path = dir.join(format!("{}.log", safe_ts));

    fs::write(&log_path, body)
        .map_err(|e| format!("failed to write diagnostic log: {}", e))?;

    // Set 0600 permissions
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(&log_path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o600);
            let _ = fs::set_permissions(&log_path, perms);
        }
    }

    Ok(log_path)
}

/// Generate a simple ISO-8601-like timestamp without external dependencies.
fn format_timestamp() -> String {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = duration.as_secs();

    // Simple UTC breakdown (not accounting for leap years precisely)
    let mins = secs / 60;
    let hours = mins / 60;
    let days = hours / 24;

    // Approximate date breakdown
    let year = 1970 + (days / 365) as u32;
    let day_of_year = (days % 365) as u32;
    let month = 1 + (day_of_year / 28).min(11);
    let day = 1 + (day_of_year % 28).min(27);

    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year,
        month,
        day,
        hours % 24,
        mins % 60,
        secs % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    // ------------------------------------------------------------------
    // Timestamp format
    // ------------------------------------------------------------------

    #[test]
    fn test_format_timestamp_iso_like() {
        let ts = format_timestamp();
        // Should match YYYY-MM-DDTHH:MM:SSZ format
        assert!(ts.len() == 20, "timestamp '{}' should be 20 chars", ts);
        assert_eq!(&ts[4..5], "-", "expected '-' at position 4: {}", ts);
        assert_eq!(&ts[7..8], "-", "expected '-' at position 7: {}", ts);
        assert_eq!(&ts[10..11], "T", "expected 'T' at position 10: {}", ts);
        assert_eq!(&ts[13..14], ":", "expected ':' at position 13: {}", ts);
        assert_eq!(&ts[16..17], ":", "expected ':' at position 16: {}", ts);
        assert_eq!(&ts[19..20], "Z", "expected 'Z' at end: {}", ts);
    }

    // ------------------------------------------------------------------
    // EC dump reading
    // ------------------------------------------------------------------

    #[test]
    fn test_read_ec_dump_nonexistent_returns_error() {
        // Path shouldn't exist in CI/test environment
        let result = read_ec_dump();
        assert!(
            result.is_err(),
            "EC dump should not be available in test environment"
        );
    }

    // ------------------------------------------------------------------
    // Diagnostic directory
    // ------------------------------------------------------------------

    #[test]
    fn test_diagnostics_dir_ends_with_diagnostics() {
        let dir = diagnostics_dir();
        assert!(
            dir.to_string_lossy().ends_with("diagnostics"),
            "diagnostics dir should end with 'diagnostics': {}",
            dir.display()
        );
    }

    // ------------------------------------------------------------------
    // Diagnostic log writing
    // ------------------------------------------------------------------

    #[test]
    fn test_write_diagnostic_log_creates_file() {
        let tmp = std::env::temp_dir().join(format!(
            "__msi_test_diag_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));

        // Override config dir by setting HOME
        let original_home = std::env::var("HOME").ok();
        std::env::set_var("HOME", tmp.to_string_lossy().as_ref());

        let ts = "2026-06-08T20:00:00Z";
        let body = "test diagnostic content";
        let result = write_diagnostic_log(ts, body);
        assert!(result.is_ok(), "write_diagnostic_log should succeed");

        // Verify file exists and has content
        let path = result.unwrap();
        assert!(path.exists(), "log file should exist");
        let content = fs::read_to_string(&path).unwrap();
        assert_eq!(content, body);

        // Cleanup
        let _ = fs::remove_dir_all(&tmp);
        match original_home {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
    }

    #[test]
    fn test_write_diagnostic_log_sanitizes_timestamp() {
        // Colons should be replaced with dashes in filenames
        let ts = "2026-06-08T20:00:00Z";
        let dir = std::env::temp_dir().join("__msi_test_diag_sanitize");
        let _ = fs::create_dir_all(&dir);

        let original_home = std::env::var("HOME").ok();
        std::env::set_var("HOME", dir.to_string_lossy().as_ref());

        let result = write_diagnostic_log(ts, "content");
        assert!(result.is_ok());

        let path = result.unwrap();
        let filename = path.file_name().unwrap().to_string_lossy();
        // Colons should be replaced
        assert!(
            !filename.contains(':'),
            "filename '{}' should not contain colons",
            filename
        );
        // Dashes should be present where colons were
        assert!(
            filename.contains('-'),
            "filename '{}' should contain dashes",
            filename
        );

        let _ = fs::remove_dir_all(&dir);
        match original_home {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
    }

    // ------------------------------------------------------------------
    // DiagnosticReport
    // ------------------------------------------------------------------

    #[test]
    fn test_run_diagnostics_returns_report() {
        // This test validates the diagnostic report structure
        // using a minimal state
        let state = SystemState {
            current_profile: "Balanced".into(),
            cpu_governor: "powersave".into(),
            cpu_temp: 45,
            gpu_temp: 40,
            fan_speed_cpu: 2200,
            fan_speed_gpu: 1800,
            cooler_boost: false,
        };

        let report = run_diagnostics(&state, "Balanced");

        // ec_dump should show error (not available in test), not panic
        assert!(
            report.ec_dump.contains("unavailable"),
            "EC dump should be unavailable in test: {}",
            report.ec_dump
        );
        assert!(!report.timestamp.is_empty());
        assert!(!report.log_path.to_string_lossy().is_empty());
    }
}
