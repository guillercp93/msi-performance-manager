#!/usr/bin/env bash

# ---------------------------------------------------------------------------
# MSI Performance Manager - Interactive Installer
# ---------------------------------------------------------------------------
# This script facilitates the installation of the MSI Performance Manager.
# It follows a strict "Ask-First" policy: no system files are modified 
# without explicit user confirmation.
# ---------------------------------------------------------------------------

set -euo pipefail

# Colors for feedback
GREEN='\033[0;32m'
CYAN='\033[0;36m'
YELLOW='\033[1;33m'
RED='\033[0;31m'
NC='\033[0m' # No Color

# Constants
BIN_NAME="msi-performance-manager"
INSTALL_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$INSTALL_DIR/.." && pwd)"
CONFIG_DIR="$HOME/.config/msi-performance-manager"
SERVICE_DEST="$HOME/.config/systemd/user"
POLICY_DEST="/usr/share/polkit-1/actions"
UDEV_DEST="/etc/udev/rules.d/99-msi-ec.rules"

# ---------------------------------------------------------------------------
# Helper Functions
# ---------------------------------------------------------------------------

log_info() { echo -e "${CYAN}INFO:${NC} $1"; }
log_success() { echo -e "${GREEN}SUCCESS:${NC} $1"; }
log_warn() { echo -e "${YELLOW}WARN:${NC} $1"; }
log_error() { echo -e "${RED}ERROR:${NC} $1"; }

ask_confirm() {
    local prompt="$1"
    read -p "$prompt [y/N]: " response
    case "$response" in
        [yY][eE][sS]|[yY]) return 0 ;;
        *) return 1 ;;
    esac
}

# ---------------------------------------------------------------------------
# Pre-flight Checks
# ---------------------------------------------------------------------------

echo -e "\n${CYAN}=== MSI Performance Manager Installer ===${NC}\n"

# 1. Check for binary
BINARY_PATH="$PROJECT_ROOT/src-tauri/target/release/$BIN_NAME"
if [ ! -f "$BINARY_PATH" ]; then
    # Fallback to current dir if binary is already moved
    if [ -f "./$BIN_NAME" ]; then
        BINARY_PATH="./$BIN_NAME"
    else
        log_error "Binary '$BIN_NAME' not found. Please build the project first:"
        echo "  npm run build && cargo tauri build"
        exit 1
    fi
fi
log_success "Binary found: $BINARY_PATH"

# 2. Kernel Module Check
if ! lsmod | grep -q msi_ec; then
    log_warn "The 'msi-ec' kernel module is not loaded."
    if ask_confirm "Would you like to attempt to load it now? (requires sudo)"; then
        if sudo modprobe msi-ec; then
            log_success "msi-ec module loaded successfully."
        else
            log_error "Failed to load msi-ec. Please check if your kernel supports it."
            exit 1
        fi
    else
        log_warn "Continuing without loading msi-ec. The app may not be able to write to hardware."
    fi
else
    log_success "msi-ec kernel module is already loaded."
fi

# ---------------------------------------------------------------------------
# Interactive Installation
# ---------------------------------------------------------------------------

# A. Binary Installation
if ask_confirm "Would you like to install the binary to /usr/local/bin? (requires sudo)"; then
    if sudo cp "$BINARY_PATH" "/usr/local/bin/$BIN_NAME"; then
        log_success "Binary installed to /usr/local/bin/$BIN_NAME"
    else
        log_error "Failed to install binary."
    fi
fi

# B. Polkit Policy Installation
if ask_confirm "Install Polkit policy for privileged hardware access? (requires sudo)"; then
    POLICY_FILE="$INSTALL_DIR/io.github.msi-perf-manager.policy"
    if [ -f "$POLICY_FILE" ]; then
        if sudo cp "$POLICY_FILE" "$POLICY_DEST/"; then
            log_success "Polkit policy installed to $POLICY_DEST"
            # Verify polkit policy installation
            if [ -f "$POLICY_DEST/io.github.msi-perf-manager.policy" ]; then
                echo -e "  ${GREEN}✓${NC} Polkit policy verified at $POLICY_DEST"
            else
                echo -e "  ${YELLOW}⚠${NC} WARNING: Polkit policy not found at $POLICY_DEST after copy"
                echo "       Run: sudo cp install/io.github.msi-perf-manager.policy $POLICY_DEST/"
            fi
        else
            log_error "Failed to install Polkit policy."
        fi
    else
        log_error "Policy file not found at $POLICY_FILE"
    fi
fi

# C. Systemd User Service Installation
if ask_confirm "Enable auto-start via systemd user service?"; then
    SERVICE_FILE="$INSTALL_DIR/msi-perf-manager.service"
    if [ -f "$SERVICE_FILE" ]; then
        mkdir -p "$SERVICE_DEST"
        if cp "$SERVICE_FILE" "$SERVICE_DEST/"; then
            systemctl --user daemon-reload
            systemctl --user enable msi-perf-manager.service
            log_success "Systemd user service installed and enabled."
        else
            log_error "Failed to install systemd service."
        fi
    else
        log_error "Service file not found at $SERVICE_FILE"
    fi
fi

# D. Udev Rules Installation
if ask_confirm "Install udev rules for non-root read access to EC? (requires sudo)"; then
    # Creating the rule on the fly since it's a simple line
    RULE="SUBSYSTEM==\"platform\", DRIVER==\"msi-ec\", MODE=\"0660\", GROUP=\"wheel\""
    if echo "$RULE" | sudo tee "$UDEV_DEST" > /dev/null; then
        sudo udevadm control --reload-rules && sudo udevadm trigger
        log_success "Udev rules installed and triggered."
    else
        log_error "Failed to install udev rules."
    fi
fi

# E. Initial Config Setup
if [ ! -d "$CONFIG_DIR" ]; then
    if ask_confirm "Create default configuration directory and files?"; then
        mkdir -p "$CONFIG_DIR"
        if [ -d "$INSTALL_DIR/config" ]; then
            cp -r "$INSTALL_DIR/config/"* "$CONFIG_DIR/"
            log_success "Default configuration created at $CONFIG_DIR"
        else
            log_error "Default config templates not found in $INSTALL_DIR/config"
        fi
    fi
fi

# ---------------------------------------------------------------------------
# Final Summary
# ---------------------------------------------------------------------------

echo -e "\n${CYAN}=== Installation Summary ===${NC}"
echo "Binary: $BINARY_PATH"
echo "Config: $CONFIG_DIR"
echo "Polkit: $POLICY_DEST"
echo "Service: $SERVICE_DEST/msi-perf-manager.service"
echo "Udev: $UDEV_DEST"
echo -e "\n${GREEN}Setup complete!${NC}"
echo "You can now launch the application: $BIN_NAME"
echo "Check status with: systemctl --user status msi-perf-manager.service"
echo -e "\n"
