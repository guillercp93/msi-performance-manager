pub mod types;
pub mod validation;

use types::Profile;
use std::path::PathBuf;
use std::fs;
use std::os::unix::fs::PermissionsExt;

/// Application configuration loaded from TOML.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct AppConfig {
    pub default_profile: String,
    pub profiles: Vec<Profile>,
}

/// Get the config directory path (`~/.config/msi-performance-manager/`).
pub fn config_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home).join(".config").join("msi-performance-manager")
}

/// Get the full path to the config TOML file.
pub fn config_path() -> PathBuf {
    config_dir().join("config.toml")
}

/// Get the path to the active-profile marker file.
pub fn active_profile_path() -> PathBuf {
    config_dir().join(".active_profile")
}

/// Ensure the config directory exists with `0700` permissions.
///
/// Creates the directory (and parents) if absent, then enforces
/// `0700` (owner-only rwx).
pub fn ensure_config_dir() -> Result<PathBuf, String> {
    let dir = config_dir();
    if !dir.exists() {
        fs::create_dir_all(&dir)
            .map_err(|e| format!("failed to create config dir '{}': {}", dir.display(), e))?;
    }
    // Set 0700 permissions on the config directory.
    // We avoid a separate metadata() call to reduce the TOCTOU window
    // (another process could swap the directory between stat and chmod).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = std::fs::Permissions::from_mode(0o700);
        fs::set_permissions(&dir, perms)
            .map_err(|e| format!("failed to set config dir permissions: {}", e))?;
    }
    Ok(dir)
}

/// Load configuration from disk, falling back to bundled defaults.
///
/// If the config file does not exist, the bundled `defaults.toml` is
/// parsed and returned. If parsing fails, the error is propagated.
pub fn load_config() -> Result<AppConfig, String> {
    let path = config_path();
    if path.exists() {
        let content =
            fs::read_to_string(&path).map_err(|e| format!("failed to read config: {}", e))?;
        toml::from_str(&content).map_err(|e| format!("failed to parse config: {}", e))
    } else {
        load_defaults()
    }
}

/// Load the bundled default profiles.
fn load_defaults() -> Result<AppConfig, String> {
    let content = include_str!("../../../install/config/defaults.toml");
    toml::from_str(content).map_err(|e| format!("failed to parse default config: {}", e))
}

/// Save configuration to disk with `0600` file permissions.
///
/// The file is written with owner-only read/write permissions.
pub fn save_config(config: &AppConfig) -> Result<(), String> {
    let dir = ensure_config_dir()?;
    let path = dir.join("config.toml");

    let content =
        toml::to_string_pretty(config).map_err(|e| format!("failed to serialize config: {}", e))?;
    fs::write(&path, &content).map_err(|e| format!("failed to write config: {}", e))?;

    // Enforce 0600 permissions on the file
    let meta = path
        .metadata()
        .map_err(|e| format!("failed to read config file metadata: {}", e))?;
    let mut perms = meta.permissions();
    perms.set_mode(0o600);
    fs::set_permissions(&path, perms)
        .map_err(|e| format!("failed to set config file permissions: {}", e))?;

    Ok(())
}

/// Persist the active profile name to the marker file (`0600`).
pub fn save_active_profile(name: &str) -> Result<(), String> {
    let dir = ensure_config_dir()?;
    let path = dir.join(".active_profile");

    fs::write(&path, name).map_err(|e| format!("failed to write active profile: {}", e))?;

    let meta = path
        .metadata()
        .map_err(|e| format!("failed to read active profile metadata: {}", e))?;
    let mut perms = meta.permissions();
    perms.set_mode(0o600);
    fs::set_permissions(&path, perms)
        .map_err(|e| format!("failed to set active profile permissions: {}", e))?;

    Ok(())
}

/// Read the persisted active profile name, if it exists.
pub fn load_active_profile() -> Option<String> {
    let path = active_profile_path();
    if path.exists() {
        fs::read_to_string(&path)
            .ok()
            .map(|s| s.trim().to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    // ------------------------------------------------------------------
    // Config directory / path helpers
    // ------------------------------------------------------------------

    #[test]
    fn test_config_dir_ends_with_msi() {
        let dir = config_dir();
        assert!(dir.to_string_lossy().ends_with("msi-performance-manager"));
    }

    #[test]
    fn test_config_path_is_toml() {
        let path = config_path();
        assert!(path.to_string_lossy().ends_with("config.toml"));
    }

    // ------------------------------------------------------------------
    // AppConfig deserialization
    // ------------------------------------------------------------------

    #[test]
    fn test_app_config_deserialize() {
        let toml_str = r#"
default_profile = "Balanced"

[[profiles]]
name = "Test"
cpu_governor = "performance"
cpu_epp = "performance"
gpu_power_limit = 150
fan_mode = "basic"
cooler_boost = true
"#;
        let config: AppConfig = toml::from_str(toml_str).unwrap();
        assert_eq!(config.default_profile, "Balanced");
        assert_eq!(config.profiles.len(), 1);
        assert_eq!(config.profiles[0].name, "Test");
    }

    #[test]
    fn test_app_config_round_trip() {
        let config = AppConfig {
            default_profile: "Balanced".into(),
            profiles: vec![
                Profile {
                    name: "Test".into(),
                    cpu_governor: "performance".into(),
                    cpu_epp: "performance".into(),
                    gpu_power_limit: 150,
                    fan_mode: "basic".into(),
                    cooler_boost: false,
                },
            ],
        };

        let toml_str = toml::to_string_pretty(&config).unwrap();
        let deserialized: AppConfig = toml::from_str(&toml_str).unwrap();
        assert_eq!(deserialized.default_profile, config.default_profile);
        assert_eq!(deserialized.profiles.len(), config.profiles.len());
        assert_eq!(deserialized.profiles[0].name, config.profiles[0].name);
    }

    // ------------------------------------------------------------------
    // File I/O: ensure_config_dir
    // ------------------------------------------------------------------

    #[test]
    fn test_ensure_config_dir_creates_and_perms() {
        // Use a temp directory instead of real ~/.config
        let tmp = std::env::temp_dir().join(format!(
            "__msi_test_config_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));

        // Temporarily override HOME
        let original_home = std::env::var("HOME").ok();
        std::env::set_var("HOME", tmp.to_string_lossy().as_ref());

        let result = ensure_config_dir();
        assert!(result.is_ok(), "ensure_config_dir failed: {:?}", result);
        let dir = config_dir();
        assert!(dir.exists(), "config dir should exist");

        // Check permissions are 0700
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let meta = fs::metadata(&dir).unwrap();
            let mode = meta.permissions().mode();
            assert_eq!(mode & 0o777, 0o700, "expected 0700 perms, got {:o}", mode);
        }

        // Cleanup
        let _ = fs::remove_dir_all(&tmp);
        match original_home {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
    }

    #[test]
    fn test_save_and_load_config_round_trip() {
        let tmp = std::env::temp_dir().join(format!(
            "__msi_test_saveload_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));

        let original_home = std::env::var("HOME").ok();
        std::env::set_var("HOME", tmp.to_string_lossy().as_ref());

        let config = AppConfig {
            default_profile: "Performance".into(),
            profiles: vec![Profile {
                name: "Performance".into(),
                cpu_governor: "performance".into(),
                cpu_epp: "performance".into(),
                gpu_power_limit: 150,
                fan_mode: "basic".into(),
                cooler_boost: true,
            }],
        };

        // Save
        assert!(save_config(&config).is_ok(), "save_config should succeed");

        // Check file permissions (unix only)
        #[cfg(unix)]
        {
            let path = config_path();
            let meta = fs::metadata(&path).unwrap();
            let mode = meta.permissions().mode();
            assert_eq!(
                mode & 0o777, 0o600,
                "expected 0600 perms, got {:o}",
                mode
            );
        }

        // Load and verify
        let loaded = load_config().unwrap();
        assert_eq!(loaded.default_profile, config.default_profile);
        assert_eq!(loaded.profiles[0].cpu_governor, "performance");

        let _ = fs::remove_dir_all(&tmp);
        match original_home {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
    }

    // ------------------------------------------------------------------
    // Active profile persistence
    // ------------------------------------------------------------------

    #[test]
    fn test_save_and_load_active_profile() {
        let tmp = std::env::temp_dir().join(format!(
            "__msi_test_active_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));

        let original_home = std::env::var("HOME").ok();
        std::env::set_var("HOME", tmp.to_string_lossy().as_ref());

        assert!(save_active_profile("Performance").is_ok());
        let loaded = load_active_profile();
        assert_eq!(loaded.as_deref(), Some("Performance"));

        // File permissions check
        #[cfg(unix)]
        {
            let path = active_profile_path();
            let meta = fs::metadata(&path).unwrap();
            let mode = meta.permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "expected 0600 perms, got {:o}", mode);
        }

        let _ = fs::remove_dir_all(&tmp);
        match original_home {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
    }

    #[test]
    fn test_load_active_profile_nonexistent() {
        let tmp = std::env::temp_dir().join(format!(
            "__msi_test_missing_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));

        let original_home = std::env::var("HOME").ok();
        std::env::set_var("HOME", tmp.to_string_lossy().as_ref());

        // No active profile file exists
        assert_eq!(load_active_profile(), None);

        let _ = fs::remove_dir_all(&tmp);
        match original_home {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
    }

    // ------------------------------------------------------------------
    // Config load fallback
    // ------------------------------------------------------------------

    #[test]
    fn test_load_config_falls_back_to_defaults() {
        let tmp = std::env::temp_dir().join(format!(
            "__msi_test_defaults_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));

        let original_home = std::env::var("HOME").ok();
        std::env::set_var("HOME", tmp.to_string_lossy().as_ref());

        // No config file exists, should load bundled defaults
        let config = load_config().unwrap();
        assert_eq!(config.default_profile, "Balanced");
        assert!(config.profiles.len() >= 3);

        let _ = fs::remove_dir_all(&tmp);
        match original_home {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
    }
}

