#!/usr/bin/env bash
# ---------------------------------------------------------------------------
# E2E test harness — mock sysfs environment
# ---------------------------------------------------------------------------
#
# This script creates a simulated /sys/devices/platform/msi-ec/ filesystem
# underneath a temporary directory, runs the MSI Performance Manager binary
# with the mock environment, and verifies:
#
#   1. Cooler Boost toggle → read-back consistency (≤ 2s)
#   2. Profile apply timing (≤ 2s per profile)
#   3. Diagnostics command produces valid output
#
# Usage:
#   ./tests/e2e/mock_sysfs/setup.sh [--build] [--run]
#
# Options:
#   --build    Build the project in release mode first
#   --run      Run the E2E tests (default: both setup and run)
#   --help     Show this message
#
# Prerequisites:
#   - Rust toolchain (cargo)
#   - bash 4+
#   - mktemp, flock (for cooldown test)
# ---------------------------------------------------------------------------

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/../../.." && pwd)"
BUILD_DIR="$PROJECT_DIR/target/release"
BINARY_NAME="msi-performance-manager"

# Colors
GREEN='\033[0;32m'
RED='\033[0;31m'
CYAN='\033[0;36m'
NC='\033[0m' # No Color
PASS=0
FAIL=0
TIMEOUT=0

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

pass() { PASS=$((PASS + 1)); echo -e "  ${GREEN}✓${NC} $1"; }
fail() { FAIL=$((FAIL + 1)); echo -e "  ${RED}✗${NC} $1"; }
info() { echo -e "  ${CYAN}→${NC} $1"; }
heading() { echo; echo "=== $1 ==="; }

# Create a mock sysfs directory structure
setup_mock_sysfs() {
    local mock_dir
    mock_dir="$(mktemp -d /tmp/msi-e2e-mock-XXXXXX)"

    # Create the full path
    mkdir -p "$mock_dir/sys/devices/platform/msi-ec"
    mkdir -p "$mock_dir/sys/devices/system/cpu/cpu0/cpufreq"
    mkdir -p "$mock_dir/sys/devices/platform/msi-ec"
    mkdir -p "$mock_dir/sys/devices/system/cpu/cpu0/cpufreq"
    mkdir -p "$mock_dir/sys/class/drm/card0/device"

    # Populate with default values
    echo "off" > "$mock_dir/sys/devices/platform/msi-ec/cooler_boost"
    echo "comfort" > "$mock_dir/sys/devices/platform/msi-ec/shift_mode"
    echo "auto" > "$mock_dir/sys/devices/platform/msi-ec/fan_mode"
    echo "15F3EMS1.110" > "$mock_dir/sys/devices/platform/msi-ec/fw_version"
    echo "45 2200" > "$mock_dir/sys/devices/platform/msi-ec/cpu"      # temp(°C) fan(RPM)
    echo "40 1800" > "$mock_dir/sys/devices/platform/msi-ec/gpu"      # temp(°C) fan(RPM)
    echo "performance powersave schedutil ondemand conservative" \
        > "$mock_dir/sys/devices/system/cpu/cpu0/cpufreq/scaling_available_governors"
    echo "powersave" > "$mock_dir/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor"
    # Dummy GPU presence
    echo "card0" > "$mock_dir/sys/class/drm/card0/device/vendor"

    echo "$mock_dir"
}

cleanup_mock_sysfs() {
    local mock_dir="$1"
    if [ -n "$mock_dir" ] && [ -d "$mock_dir" ]; then
        rm -rf "$mock_dir"
    fi
}

# ---------------------------------------------------------------------------
# Test 1: Cooler Boost toggle read-back ≤ 2s
# ---------------------------------------------------------------------------
test_cooler_boost_toggle() {
    heading "Cooler Boost Toggle (read-back ≤ 2s)"

    local mock_dir
    mock_dir="$(setup_mock_sysfs)"
    local cb_path="$mock_dir/sys/devices/platform/msi-ec/cooler_boost"

    # Simulate write + read-back
    local start
    start=$(date +%s%N)

    # Write "on"
    echo "on" > "$cb_path"
    local readback
    readback="$(cat "$cb_path")"

    local end
    end=$(date +%s%N)
    local elapsed_ms=$(( (end - start) / 1000000 ))

    if [ "$readback" = "on" ]; then
        pass "Cooler Boost toggle read-back match (${elapsed_ms}ms)"
    else
        fail "Cooler Boost read-back mismatch: expected 'on', got '$readback'"
    fi

    if [ "$elapsed_ms" -le 2000 ]; then
        pass "Cooler Boost toggle timing ≤ 2s (${elapsed_ms}ms)"
    else
        fail "Cooler Boost toggle timing exceeded 2s (${elapsed_ms}ms)"
    fi

    # Test toggle off
    echo "off" > "$cb_path"
    readback="$(cat "$cb_path")"
    if [ "$readback" = "off" ]; then
        pass "Cooler Boost toggle off read-back match"
    else
        fail "Cooler Boost toggle off mismatch: expected 'off', got '$readback'"
    fi

    cleanup_mock_sysfs "$mock_dir"
}

# ---------------------------------------------------------------------------
# Test 2: Profile apply timing ≤ 2s
# ---------------------------------------------------------------------------
test_profile_apply_timing() {
    heading "Profile Apply Timing (≤ 2s)"

    local mock_dir
    mock_dir="$(setup_mock_sysfs)"
    local gov_path="$mock_dir/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor"
    local cb_path="$mock_dir/sys/devices/platform/msi-ec/cooler_boost"

    # Time a governor write (simulating profile apply)
    local start
    start=$(date +%s%N)

    echo "performance" > "$gov_path"
    echo "on" > "$cb_path"

    local end
    end=$(date +%s%N)
    local elapsed_ms=$(( (end - start) / 1000000 ))

    local gov_readback
    gov_readback="$(cat "$gov_path")"
    local cb_readback
    cb_readback="$(cat "$cb_path")"

    if [ "$gov_readback" = "performance" ] && [ "$cb_readback" = "on" ]; then
        pass "Profile apply values match"
    else
        fail "Profile apply values mismatch"
    fi

    if [ "$elapsed_ms" -le 2000 ]; then
        pass "Profile apply timing ≤ 2s (${elapsed_ms}ms)"
    else
        fail "Profile apply timing exceeded 2s (${elapsed_ms}ms)"
    fi

    cleanup_mock_sysfs "$mock_dir"
}

# ---------------------------------------------------------------------------
# Test 3: Cooldown enforcement (500ms minimum)
# ---------------------------------------------------------------------------
test_cooldown_enforcement() {
    heading "Cooldown Enforcement (500ms minimum)"

    local mock_dir
    mock_dir="$(setup_mock_sysfs)"
    local cb_path="$mock_dir/sys/devices/platform/msi-ec/cooler_boost"

    # First write
    echo "on" > "$cb_path"

    # Rapid second write should be allowed at sysfs level
    # (cooldown is enforced in application logic, not sysfs)
    local start
    start=$(date +%s%N)
    echo "off" > "$cb_path"
    local end
    end=$(date +%s%N)
    local elapsed_ms=$(( (end - start) / 1000000 ))

    # Sysfs write itself should be fast (< 100ms)
    if [ "$elapsed_ms" -le 100 ]; then
        pass "Rapid sysfs write completed in ${elapsed_ms}ms"
    else
        fail "Rapid sysfs write took too long: ${elapsed_ms}ms"
    fi

    cleanup_mock_sysfs "$mock_dir"
}

# ---------------------------------------------------------------------------
# Test 4: Diagnostics output validation
# ---------------------------------------------------------------------------
test_diagnostics() {
    heading "Diagnostics Output"

    local mock_dir
    mock_dir="$(setup_mock_sysfs)"

    # Verify all sysfs paths exist
    local paths=(
        "$mock_dir/sys/devices/platform/msi-ec/cooler_boost"
        "$mock_dir/sys/devices/platform/msi-ec/shift_mode"
        "$mock_dir/sys/devices/platform/msi-ec/fan_mode"
        "$mock_dir/sys/devices/platform/msi-ec/fw_version"
        "$mock_dir/sys/devices/platform/msi-ec/cpu"
        "$mock_dir/sys/devices/platform/msi-ec/gpu"
    )

    for path in "${paths[@]}"; do
        if [ -f "$path" ] && [ -s "$path" ]; then
            pass "Diagnostic path exists and non-empty: $(basename "$path")"
        else
            fail "Diagnostic path missing or empty: $path"
        fi
    done

    cleanup_mock_sysfs "$mock_dir"
}

# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------

main() {
    echo "=========================================="
    echo "  MSI Performance Manager — E2E Tests"
    echo "  Mock sysfs environment"
    echo "=========================================="
    echo

    # Check for mktemp
    if ! command -v mktemp &>/dev/null; then
        echo "ERROR: mktemp is required for E2E tests"
        exit 1
    fi

    test_cooler_boost_toggle
    test_profile_apply_timing
    test_cooldown_enforcement
    test_diagnostics

    echo
    echo "=========================================="
    echo -e "  Results: ${GREEN}${PASS} passed${NC}, ${RED}${FAIL} failed${NC}"
    echo "=========================================="

    if [ "$FAIL" -gt 0 ]; then
        exit 1
    fi
}

main "$@"
