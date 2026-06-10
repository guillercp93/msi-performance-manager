# MSI Performance Manager

> Wayland-compatible hardware profile manager for MSI gaming laptops.
> Control CPU governors, fan modes, Cooler Boost, and GPU power limits
> through a clean dashboard UI or system tray.

## Features

- **Profile Management** — create, edit, delete, and switch between performance profiles (CPU governor, EPP, fan mode, GPU power limit, Cooler Boost)
- **GPU Power Limit** — dynamic sysfs detection, Polkit-authorized writes, and 0–200 W clamping
- **Config Persistence** — all settings persist to `~/.config/msi-performance-manager/config.toml` with `0600` permissions
- **Cooler Boost** — toggle with 500ms cooldown, read-back verification, and Polkit authorization
- **Live Sensors** — CPU/GPU temperatures and fan speeds (polled every 3s) with pulse animation on value change
- **System Tray** — Wayland-compatible StatusNotifierItem with quick profile switching and Cooler Boost toggle
- **Diagnostics** — health check, EC dump, and persistent diagnostic logging
- **Polkit Integration** — six granular Polkit actions for each hardware write operation
- **Cyber-Red Industrial UI** — dark HUD theme with Orbitron display font, DM Sans body font, and backdrop-filter transparency for Omarchy/CachyOS integration
- **Animation Consistency** — unified CSS custom properties for durations and easing, `prefers-reduced-motion` support

## Prerequisites

- **Linux** with kernel 6.4+ (tested on CachyOS, Arch, Fedora)
- **MSI laptop** with EC firmware compatible with the `msi-ec` kernel module
  - Crosshair 15 (tested), but works across all MSI models supported by `msi-ec`
- **msi-ec kernel module** loaded:
  ```bash
  sudo modprobe msi-ec
  # Verify:
  ls /sys/devices/platform/msi-ec/
  ```
- **Rust toolchain** (1.75+):
  ```bash
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
  ```
- **Node.js** (18+):
  ```bash
  # Via your package manager, e.g.:
  sudo pacman -S nodejs npm     # Arch/CachyOS
  sudo dnf install nodejs npm   # Fedora
  ```
- **System dependencies**:
  ```bash
  # Arch/CachyOS:
  sudo pacman -S webkit2gtk base-devel cmake ninja
  
  # Fedora:
  sudo dnf install webkit2gtk4.1-devel gcc-c++ cmake ninja-build
  ```
- **Polkit** (usually installed by default):
  ```bash
  sudo pacman -S polkit   # Arch/CachyOS
  sudo dnf install polkit # Fedora
  ```
- **Tauri CLI** (for `cargo tauri dev` / `cargo tauri build`):
  ```bash
  # Install globally via cargo:
  cargo install tauri-cli --version "^2"
  # Or use the local version via npx (avoiding the cargo install):
  npx tauri dev
  ```

## Build

```bash
# 1. Clone and enter the project
git clone https://github.com/gentleman-programming/msi-performance-manager.git
cd msi-performance-manager

# 2. Install frontend dependencies
npm install

# 3. Build the Tauri app
npm run build
cargo tauri build          # Release build
# OR during development:
cargo tauri dev            # Dev mode with hot-reload
```

The compiled binary will be at:
- `src-tauri/target/release/msi-performance-manager` (dev build)
- `src-tauri/target/release/bundle/` (production bundle)

## Install

### 🚀 Recommended: Interactive Installation

The easiest way to install the application and its system integration is using the interactive installer. It will guide you through each step and ask for confirmation before modifying any system files.

```bash
chmod +x install/install.sh
./install/install.sh
```

The installer will handle:
- Binary installation to `/usr/local/bin`
- Polkit policy installation for privileged writes
- Systemd user service setup for auto-start
- Optional udev rules for non-root read access
- Initial configuration setup

### 🛠 Advanced: Manual Installation

If you prefer to handle the installation manually:

**1. Systemd User Service**
Enable the daemon to start automatically on login:
```bash
mkdir -p ~/.config/systemd/user/
cp install/msi-perf-manager.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable msi-perf-manager.service
systemctl --user start msi-perf-manager.service
```

**2. Polkit Policy**
Install the Polkit policy file for privileged hardware writes:
```bash
sudo cp install/io.github.msi-perf-manager.policy /usr/share/polkit-1/actions/
```

**3. (Optional) Udev Rules**
If you want non-root read access to EC registers:
```bash
echo 'SUBSYSTEM=="platform", DRIVER=="msi-ec", MODE="0660", GROUP="wheel"' | sudo tee /etc/udev/rules.d/99-msi-ec.rules
sudo udevadm control --reload-rules
sudo udevadm trigger
```

## First Run

1. Ensure `msi-ec` kernel module is loaded:
   ```bash
   sudo modprobe msi-ec
   ```

2. Launch the application:
   ```bash
   ./msi-performance-manager
   ```
   Or from the systemd service:
   ```bash
   systemctl --user start msi-perf-manager.service
   ```

3. The application starts in the system tray. Click to open the dashboard.

4. Switch between profiles (Balanced, Performance, Silent) or create your own.

## Usage

### Dashboard
- **Live Sensors**: CPU/GPU temps and fan speeds update every 3 seconds
- **Cooler Boost**: Flip the toggle to enable/disable (requires Polkit auth)
- **Profiles**: Click "Apply" on any profile to switch instantly

### Settings
- Edit existing profiles: governor, EPP, fan mode, GPU power limit
- Create and delete profiles
- Changes save immediately per profile (via `update_profile` IPC) and also persist on "Save Settings" (via `save_config` IPC)
- View detected hardware capabilities including GPU power limit support

### Diagnostics
- Run health check to validate current settings
- View EC dump and system state
- Diagnostic logs saved to `~/.config/msi-performance-manager/diagnostics/`

### System Tray
- **Left-click**: Show/hide dashboard window
- **Menu → Switch Profile**: Quick profile switching
- **Menu → Toggle Cooler Boost**: Quick toggle
- **Menu → Quit**: Exit application

## Project Structure

```
msi-performance-manager/
├── src/                        # Preact frontend (TypeScript)
│   ├── App.tsx                 # Root component with navigation
│   ├── main.tsx                # Entry point
│   ├── components/             # UI components (Dashboard, Settings, etc.)
│   ├── hooks/                  # IPC hooks (useProfiles, useHardwareState, etc.)
│   └── utils/                  # Toast notifications, helpers
├── src-tauri/                  # Rust backend
│   ├── src/
│   │   ├── main.rs             # Tauri app setup + tray integration
│   │   ├── config/             # TOML config parsing and validation
│   │   ├── daemon/             # Profile/state management + Cooler Boost safety + Profiles CRUD
│   │   ├── diagnostics/        # Health checks, EC dump, logging
│   │   ├── hardware/           # HAL trait, MsiHardware (sysfs), MockHardware
│   │   ├── ipc/                # Tauri IPC command handlers
│   │   ├── polkit/             # Polkit action definitions and helpers
│   │   └── tray/               # System tray (StatusNotifierItem)
│   └── tests/                  # Integration and security tests
├── install/                    # System integration files
│   ├── install.sh              # Interactive installer
│   ├── msi-perf-manager.service    # Systemd user service
│   ├── io.github.msi-perf-manager.policy  # Polkit policy
│   └── config/defaults.toml    # Default profiles
└── tests/e2e/                  # E2E test harness with mock sysfs
```

## Architecture

```
[ Preact UI ] ←— IPC invoke ——→ [ Rust Daemon ]
                                        │
               [ Config/Profiles CRUD ]  [ HAL → sysfs/msi-ec + /sys/class/drm/ ]
                                        │
                            [ Polkit Helper ] → [ /sys/devices/platform/msi-ec/ , /sys/class/drm/.../power1_max ]
```

### IPC Commands

| Command | Payload | Return | Description |
|---------|---------|--------|-------------|
| `get_profiles` | — | `Vec<Profile>` | List configured profiles |
| `apply_profile` | `name: String` | `Result<(), String>` | Apply a named profile (CPU, fan, GPU, CB) |
| `get_hardware_capabilities` | — | `HardwareCapabilities` | Detect HW capabilities (CB, GPU, governors, fan zones) |
| `get_system_state` | — | `SystemState` | Snapshot of live sensors |
| `toggle_cooler_boost` | `enabled: bool` | `Result<(), String>` | Toggle Cooler Boost with cooldown |
| `run_diagnostics` | — | `String` | Health check + EC dump |
| `save_config` | `config: AppConfig` | `Result<(), String>` | Persist full config to disk |
| `create_profile` | `profile: Profile` | `Result<(), String>` | Create a new profile (validated) |
| `update_profile` | `name: String, profile: Profile` | `Result<(), String>` | Update existing profile by name |
| `delete_profile` | `name: String` | `Result<(), String>` | Delete a profile (refuses if active) |

### Polkit Actions

| Action | Purpose |
|--------|---------|
| `io.github.msi-perf-manager.set-cpu-governor` | CPU governor write |
| `io.github.msi-perf-manager.set-epp` | Energy Performance Preference write |
| `io.github.msi-perf-manager.set-shift-mode` | Shift mode write |
| `io.github.msi-perf-manager.set-fan-mode` | Fan mode write |
| `io.github.msi-perf-manager.set-cooler-boost` | Cooler Boost toggle |
| `io.github.msi-perf-manager.set-gpu-power-limit` | GPU power limit write |

## Security

- **No Unsafe Rust** — entire codebase is safe Rust; zero `unsafe` blocks
- **Granular Polkit** — six Polkit actions for each hardware write operation
- **Read-back Verification** — every write is verified; mismatches are logged
- **Input Validation** — profile validation before any hardware writes; fail-fast pattern
- **Cooldown** — 500ms minimum interval between EC writes
- **Config Permissions** — directory `0700`, files `0600` (owner-only)
- **Path Validation** — whitelist-based validation for sysfs paths; GPU power limit paths validated dynamically
- **Defence-in-Depth** — register whitelisting for Cooler Boost (`0x98`), GPU power limit clamped to 0–200 W

## Testing

327 passing tests across unit, integration, and E2E suites.

```bash
# Unit tests + integration tests
cargo test --workspace

# With specific test filter
cargo test config

# E2E tests (mock sysfs environment)
./tests/e2e/mock_sysfs/setup.sh

# Run all tests
cargo test --workspace && ./tests/e2e/mock_sysfs/setup.sh
```

## Troubleshooting

| Problem | Likely Cause | Solution |
|---------|-------------|----------|
| "msi-ec path not found" | Kernel module not loaded | `sudo modprobe msi-ec` |
| "Permission denied" on write | Missing Polkit policy | Install policy file (see Install) |
| Tray icon not showing | Missing SNI backend | Install `libappindicator-gtk3` or use KDE |
| WebView not loading | Missing WebKitGTK | Install `webkit2gtk` |
| Config errors | Corrupted config file | Delete `~/.config/msi-performance-manager/config.toml` |

## License

MIT
