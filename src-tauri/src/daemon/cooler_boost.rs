//! Cooler Boost safety manager.
//!
//! Enforces safe write patterns for the Cooler Boost EC register (0x98, bit 7):
//!
//! - **Register whitelist**: only the known-safe address 0x98 bit 7 may be written.
//! - **500 ms cooldown**: at least 500 milliseconds must elapse between consecutive
//!   writes to prevent EC overload.
//! - **State tracking**: tracks whether cooler boost is currently enabled.
//!
//! These protections prevent rapid toggle attacks (accidental or malicious)
//! that could destabilise the Embedded Controller.

use std::time::{Duration, Instant};

/// Minimum delay between Cooler Boost EC register writes (milliseconds).
pub const COOLER_BOOST_COOLDOWN_MS: u64 = 500;

/// The EC register address for Cooler Boost.
pub const COOLER_BOOST_REGISTER: u8 = 0x98;

/// The bit within the register that controls Cooler Boost.
pub const COOLER_BOOST_BIT: u8 = 7;

/// Register whitelist: only `0x98` is permitted for Cooler Boost writes.
///
/// The kernel module `msi-ec` validates this at the driver level, but we
/// enforce it in userspace as a defence-in-depth measure.
pub const WRITABLE_REGISTERS: &[u8] = &[0x98];

/// Error returned when a Cooler Boost write would violate the cooldown.
#[derive(Debug, Clone)]
pub struct CooldownActive {
    /// Milliseconds remaining until the next write is allowed.
    pub remaining_ms: u128,
}

impl std::fmt::Display for CooldownActive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Cooler Boost cooldown active: {} ms remaining",
            self.remaining_ms
        )
    }
}

/// Manages Cooler Boost safety constraints.
///
/// # Example
///
/// ```
/// use msi_perf_manager_lib::daemon::cooler_boost::CoolerBoostManager;
///
/// let mut mgr = CoolerBoostManager::new();
/// assert!(mgr.check_cooldown().is_ok()); // first write always allowed
///
/// mgr.record_write();
/// // Subsequent writes within 500 ms will fail cooldown check
/// ```
#[derive(Debug, Clone)]
pub struct CoolerBoostManager {
    /// Timestamp of the most recent write.
    last_write: Instant,
    /// Whether cooler boost is currently enabled (tracked state).
    enabled: bool,
}

impl CoolerBoostManager {
    /// Create a new manager with no pending cooldown.
    ///
    /// The initial `last_write` is set sufficiently far in the past
    /// so that the first `check_cooldown()` always succeeds.
    pub fn new() -> Self {
        Self {
            last_write: Instant::now()
                .checked_sub(Duration::from_secs(10))
                .unwrap_or_else(Instant::now),
            enabled: false,
        }
    }

    /// Check whether a write is permitted based on cooldown.
    ///
    /// Returns `Ok(())` if enough time has elapsed since the last write,
    /// or `Err(CooldownActive)` with the remaining wait time.
    pub fn check_cooldown(&self) -> Result<(), CooldownActive> {
        let elapsed = self.last_write.elapsed();
        let cooldown = Duration::from_millis(COOLER_BOOST_COOLDOWN_MS);

        if elapsed >= cooldown {
            Ok(())
        } else {
            let remaining = cooldown - elapsed;
            Err(CooldownActive {
                remaining_ms: remaining.as_millis(),
            })
        }
    }

    /// Record that a write was performed (updates cooldown timer).
    pub fn record_write(&mut self) {
        self.last_write = Instant::now();
    }

    /// Get the current enabled state.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Set the enabled state.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }
}

impl Default for CoolerBoostManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;

    // ------------------------------------------------------------------
    // Cooldown enforcement
    // ------------------------------------------------------------------

    #[test]
    fn test_fresh_manager_allows_write() {
        let mgr = CoolerBoostManager::new();
        assert!(mgr.check_cooldown().is_ok());
    }

    #[test]
    fn test_cooldown_blocks_immediate_second_write() {
        let mut mgr = CoolerBoostManager::new();
        mgr.record_write();
        let result = mgr.check_cooldown();
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.remaining_ms > 0);
        assert!(err.remaining_ms <= COOLER_BOOST_COOLDOWN_MS as u128);
    }

    #[test]
    fn test_cooldown_expires_after_wait() {
        let mut mgr = CoolerBoostManager::new();
        mgr.record_write();
        // Wait just over the cooldown period
        sleep(Duration::from_millis(COOLER_BOOST_COOLDOWN_MS + 50));
        assert!(mgr.check_cooldown().is_ok());
    }

    #[test]
    fn test_multiple_writes_reset_cooldown() {
        let mut mgr = CoolerBoostManager::new();
        mgr.record_write();

        // Wait half the cooldown
        sleep(Duration::from_millis(COOLER_BOOST_COOLDOWN_MS / 2));
        assert!(mgr.check_cooldown().is_err()); // still cooling down

        mgr.record_write(); // reset timer
        assert!(mgr.check_cooldown().is_err()); // should still fail (just reset)
    }

    // ------------------------------------------------------------------
    // State tracking
    // ------------------------------------------------------------------

    #[test]
    fn test_default_enabled_state() {
        let mgr = CoolerBoostManager::new();
        assert!(!mgr.is_enabled());
    }

    #[test]
    fn test_set_enabled_state() {
        let mut mgr = CoolerBoostManager::new();
        mgr.set_enabled(true);
        assert!(mgr.is_enabled());
        mgr.set_enabled(false);
        assert!(!mgr.is_enabled());
    }

    // ------------------------------------------------------------------
    // CooldownActive display
    // ------------------------------------------------------------------

    #[test]
    fn test_cooldown_active_display() {
        let err = CooldownActive { remaining_ms: 350 };
        let msg = err.to_string();
        assert!(msg.contains("350"));
        assert!(msg.contains("cooldown"));
    }
}
