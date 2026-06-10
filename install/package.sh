#!/usr/bin/env bash
# ---------------------------------------------------------------------------
# Packaging script for MSI Performance Manager
# ---------------------------------------------------------------------------
#
# Creates a release tarball containing:
#   - msi-performance-manager binary
#   - Systemd user service unit
#   - Polkit policy file
#   - README with install instructions
#
# Usage:
#   ./install/package.sh [--release-dir <path>]
#
# Options:
#   --release-dir  Path to the release build directory (default: src-tauri/target/release)
#   --output       Output directory for the tarball (default: dist/)
#   --help         Show this message
#
# Examples:
#   ./install/package.sh
#   ./install/package.sh --release-dir src-tauri/target/release --output ./dist
# ---------------------------------------------------------------------------

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

RELEASE_DIR="${RELEASE_DIR:-"$PROJECT_DIR/src-tauri/target/release"}"
OUTPUT_DIR="${OUTPUT_DIR:-"$PROJECT_DIR/dist"}"
VERSION="${VERSION:-"0.1.0"}"
PACKAGE_NAME="msi-performance-manager-${VERSION}"

# Colors
GREEN='\033[0;32m'
CYAN='\033[0;36m'
NC='\033[0m'

# Parse arguments
while [[ $# -gt 0 ]]; do
    case "$1" in
        --release-dir) RELEASE_DIR="$2"; shift 2 ;;
        --output) OUTPUT_DIR="$2"; shift 2 ;;
        --help)
            sed -n '2,/^$/p' "${BASH_SOURCE[0]}" | sed 's/^# //' | sed 's/^#$//'
            exit 0
            ;;
        *) echo "Unknown option: $1"; exit 1 ;;
    esac
done

echo -e "${CYAN}Packaging MSI Performance Manager v${VERSION}${NC}"
echo "  Release dir: $RELEASE_DIR"
echo "  Output dir:  $OUTPUT_DIR"
echo

# ---------------------------------------------------------------------------
# Verify release binary exists
# ---------------------------------------------------------------------------

BINARY="$RELEASE_DIR/msi-performance-manager"
if [ ! -f "$BINARY" ]; then
    echo "ERROR: Release binary not found at '$BINARY'"
    echo "  Build first with: cargo tauri build"
    exit 1
fi

if [ ! -x "$BINARY" ]; then
    echo "ERROR: Release binary is not executable: '$BINARY'"
    exit 1
fi

echo -e "  ${GREEN}✓${NC} Binary found: $BINARY"

# ---------------------------------------------------------------------------
# Verify install files exist
# ---------------------------------------------------------------------------

SERVICE_FILE="$SCRIPT_DIR/msi-perf-manager.service"
POLICY_FILE="$SCRIPT_DIR/io.github.msi-perf-manager.policy"
CONFIG_DIR="$SCRIPT_DIR/config"
README_FILE="$PROJECT_DIR/README.md"

for f in "$SERVICE_FILE" "$POLICY_FILE" "$README_FILE"; do
    if [ ! -f "$f" ]; then
        echo "ERROR: Required file not found: $f"
        exit 1
    fi
done

if [ ! -d "$CONFIG_DIR" ]; then
    echo "ERROR: Config directory not found: $CONFIG_DIR"
    exit 1
fi

echo -e "  ${GREEN}✓${NC} Install files found"

# ---------------------------------------------------------------------------
# Create package directory
# ---------------------------------------------------------------------------

mkdir -p "$OUTPUT_DIR"
PACKAGE_DIR="$(mktemp -d "/tmp/${PACKAGE_NAME}-XXXXXX")"
TARGET_DIR="$PACKAGE_DIR/$PACKAGE_NAME"
mkdir -p "$TARGET_DIR"

echo -e "  ${GREEN}✓${NC} Created package directory"

# ---------------------------------------------------------------------------
# Copy files
# ---------------------------------------------------------------------------

# Binary
cp "$BINARY" "$TARGET_DIR/msi-performance-manager"
strip "$TARGET_DIR/msi-performance-manager" 2>/dev/null || true

# Install files
mkdir -p "$TARGET_DIR/install"
cp "$SERVICE_FILE" "$TARGET_DIR/install/"
cp "$POLICY_FILE" "$TARGET_DIR/install/"
cp -r "$CONFIG_DIR" "$TARGET_DIR/install/config"

# Docs
cp "$README_FILE" "$TARGET_DIR/"

echo -e "  ${GREEN}✓${NC} Files copied"

# ---------------------------------------------------------------------------
# Create tarball
# ---------------------------------------------------------------------------

TARBALL="$OUTPUT_DIR/${PACKAGE_NAME}.tar.gz"

cd "$PACKAGE_DIR"
tar czf "$TARBALL" "$PACKAGE_NAME/"
cd "$PROJECT_DIR"

# Cleanup
rm -rf "$PACKAGE_DIR"

echo -e "  ${GREEN}✓${NC} Tarball created: $TARBALL"

# ---------------------------------------------------------------------------
# Show package contents
# ---------------------------------------------------------------------------

echo
echo "Package contents:"
tar tzf "$TARBALL" | sed 's/^/  /'

# ---------------------------------------------------------------------------
# Calculate checksums
# ---------------------------------------------------------------------------

echo
echo "Checksums:"
shasum -a 256 "$TARBALL" | sed 's/^/  SHA256: /'
sha1sum "$TARBALL" | sed 's/^/  SHA1:   /'

echo
echo -e "${GREEN}Package created successfully:${NC}"
echo "  $TARBALL"
echo
echo "Install:"
echo "  tar xzf $TARBALL"
echo "  cd ${PACKAGE_NAME}"
echo "  sudo cp install/io.github.msi-perf-manager.policy /usr/share/polkit-1/actions/"
echo "  mkdir -p ~/.config/systemd/user/"
echo "  cp install/msi-perf-manager.service ~/.config/systemd/user/"
echo "  systemctl --user daemon-reload"
echo "  systemctl --user enable msi-perf-manager.service"
echo "  # Run:"
echo "  ./msi-performance-manager"
