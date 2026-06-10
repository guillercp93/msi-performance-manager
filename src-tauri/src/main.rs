// Prevents an additional console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod daemon;
mod diagnostics;
mod hardware;
mod ipc;
mod polkit;
mod tray;

use daemon::state::AppState;
use hardware::msi::MsiHardware;

// ---------------------------------------------------------------------------
// Polkit Helper Mode
// ---------------------------------------------------------------------------
//
// When the binary is invoked by `pkexec` with `--helper`, it runs as a
// privileged helper that performs a single sysfs write and exits. This is
// the authorisation model: the user grants permission via the polkit dialog,
// then pkexec elevates THIS binary to perform exactly one privileged write.
//
// Arguments (passed by pkexec after authorisation):
//   --helper write --path <sysfs_path> --value <value>
//
// The caller (execute_polkit_action in polkit/helper.rs) has already validated
// the action-to-path mapping before invoking pkexec. We re-validate here as
// a defence-in-depth measure.
// ---------------------------------------------------------------------------

/// Known sysfs prefixes that this helper is allowed to write to.
const ALLOWED_SYSFS_PREFIXES: &[&str] = &[
    "/sys/devices/platform/msi-ec/",
    "/sys/devices/system/cpu/",
    "/sys/class/drm/",
];

/// Known sysfs paths the helper is explicitly allowed to write.
/// Any path not in this list is rejected regardless of prefix.
const ALLOWED_SYSFS_PATHS: &[&str] = &[
    "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor",
    "/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference",
    "/sys/devices/platform/msi-ec/fan_mode",
    "/sys/devices/platform/msi-ec/shift_mode",
    "/sys/devices/platform/msi-ec/cooler_boost",
];

/// Run as a polkit helper: perform one privileged sysfs write and exit.
///
/// Returns Ok(()) on success or a string describing the error.
fn run_helper() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();

    // Expect: [exe, "--helper", "write", "--path", <path>, "--value", <value>]
    if args.len() < 7 {
        return Err(format!(
            "helper: expected 7 args, got {}: {:?}",
            args.len(),
            args
        ));
    }

    // Parse arguments (positional, not by flag name — we know the structure)
    let mode = &args[2];
    let path = &args[4];
    let value = &args[6];

    if mode != "write" {
        return Err(format!("helper: unknown mode '{}', expected 'write'", mode));
    }

    // Validate that the path is one of the explicitly allowed sysfs paths
    // GPU power limit paths are dynamic (under /sys/class/drm/.../power1_max),
    // so we check them separately via is_gpu_power_limit_path.
    let is_gpu_path = crate::polkit::helper::is_gpu_power_limit_path(path).is_ok();
    if !is_gpu_path && !ALLOWED_SYSFS_PATHS.contains(&path.as_str()) {
        return Err(format!(
            "helper: path '{}' is not in the allowed sysfs paths whitelist",
            path
        ));
    }

    // Also validate prefix (defence-in-depth)
    let allowed = ALLOWED_SYSFS_PREFIXES
        .iter()
        .any(|prefix| path.starts_with(prefix));
    if !allowed {
        return Err(format!(
            "helper: path '{}' does not start with an allowed sysfs prefix",
            path
        ));
    }

    // Perform the write
    std::fs::write(path, value).map_err(|e| {
        format!("helper: failed to write '{}': {}", path, e)
    })?;

    Ok(())
}

// ---------------------------------------------------------------------------
// Main Entry Point
// ---------------------------------------------------------------------------

fn main() {
    // Check if running as a polkit helper (privileged write-and-exit mode)
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "--helper" {
        let result = run_helper();
        match result {
            Ok(()) => {
                // Success — exit cleanly
                std::process::exit(0);
            }
            Err(e) => {
                // Write error to stderr so the caller (pkexec) can report it
                eprintln!("{}", e);
                std::process::exit(1);
            }
        }
    }

    // Normal Tauri app startup
    let app_state = AppState::new_with_polkit(MsiHardware);

    // Check polkit policy is installed (non-fatal warning)
    let policy_path = "/usr/share/polkit-1/actions/io.github.msi-perf-manager.policy";
    if !std::path::Path::new(policy_path).exists() {
        eprintln!(
            "[msi-perf-manager] Warning: polkit policy not found at {}. \
             Install it with: sudo cp install/io.github.msi-perf-manager.policy {}",
            policy_path,
            std::path::Path::new(policy_path).parent().unwrap_or(std::path::Path::new("/usr/share/polkit-1/actions/")).display()
        );
    }

    tauri::Builder::default()
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            ipc::get_profiles,
            ipc::apply_profile,
            ipc::get_hardware_capabilities,
            ipc::get_system_state,
            ipc::toggle_cooler_boost,
            ipc::run_diagnostics,
            ipc::save_config,
            ipc::create_profile,
            ipc::update_profile,
            ipc::delete_profile,
        ])
        .on_window_event(|window, event| {
            tray::on_window_event(&window, &event);
        })
        .setup(|app| {
            tray::setup_tray(app.handle())?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running MSI Performance Manager");
}
