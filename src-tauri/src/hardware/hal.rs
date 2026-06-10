use crate::config::types::HardwareCapabilities;
use thiserror::Error;

/// Errors that can occur during hardware abstraction layer operations.
#[derive(Debug, Error)]
pub enum HardwareError {
    /// A sysfs read operation failed.
    #[error("sysfs read error: {0}")]
    ReadError(String),

    /// A sysfs write operation failed.
    #[error("sysfs write error: {0}")]
    WriteError(String),

    /// Hardware capability detection failed.
    #[error("capability detection failed: {0}")]
    DetectionError(String),
}

/// Convenience alias for `Result` types returned by HAL operations.
pub type HardwareResult<T> = Result<T, HardwareError>;

/// The Hardware Abstraction Layer trait.
///
/// Provides a uniform interface over sysfs-based hardware control,
/// enabling mocking for unit tests and abstracting MSI model
/// differences behind a single trait.
///
/// # Implementations
///
/// - `MockHardware` (in [`super::mock`]) — in-memory store for unit tests.
/// - `MsiHardware` (planned for PR 2) — real sysfs read/write via `msi-ec`.
pub trait HardwareAbstraction {
    /// Detect hardware capabilities at startup.
    ///
    /// Probes CPU governors, GPU presence, Cooler Boost support,
    /// and available fan zones. No hardware state is changed.
    fn read_capabilities(&self) -> HardwareResult<HardwareCapabilities>;

    /// Read a value from a sysfs path.
    ///
    /// Returns the raw string content of the sysfs file.
    fn read_sysfs(&self, path: &str) -> HardwareResult<String>;

    /// Write a value to a sysfs path.
    ///
    /// Writes the provided string value to the sysfs file.
    fn write_sysfs(&self, path: &str, value: &str) -> HardwareResult<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify that `HardwareError` display formatting is correct.
    #[test]
    fn test_hardware_error_display_read() {
        let err = HardwareError::ReadError("file not found".into());
        assert_eq!(err.to_string(), "sysfs read error: file not found");
    }

    #[test]
    fn test_hardware_error_display_write() {
        let err = HardwareError::WriteError("permission denied".into());
        assert_eq!(err.to_string(), "sysfs write error: permission denied");
    }

    #[test]
    fn test_hardware_error_display_detection() {
        let err = HardwareError::DetectionError("msi-ec module missing".into());
        assert_eq!(
            err.to_string(),
            "capability detection failed: msi-ec module missing"
        );
    }
}
