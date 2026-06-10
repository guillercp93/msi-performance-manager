# Soak Test Guide — MSI Performance Manager

## Purpose

A soak test (also known as endurance or longevity testing) validates that the
MSI Performance Manager daemon operates correctly over extended periods.
This is particularly important for hardware control software because:

- Embedded Controller (EC) register writes may degrade over time
- Cooldown enforcement must prevent rapid toggle attacks
- Fan curves and thermal profiles must remain stable across profile switches
- Polkit sessions should not expire mid-operation
- The daemon must not leak memory or file descriptors

## Recommendation

Run a **7-day soak test** that cycles between all three default profiles
every 30 minutes. This gives 336 profile switches total — sufficient to
expose timing/interleaving bugs and EC write fatigue.

## Prerequisites

- A laptop with the `msi-ec` kernel module loaded
- Polkit policy installed (or passwordless sudo configured for the test session)
- The systemd user service installed and enabled
- At least one available terminal session (SSH or TTY)

## Systemd Timer Setup

Create a systemd timer to run the soak test every 30 minutes:

### 1. Create the timer unit

Save as `~/.config/systemd/user/msi-perf-manager-soak.timer`:

```ini
[Unit]
Description=MSI Performance Manager — Soak Test Timer
Documentation=https://github.com/gentleman-programming/msi-performance-manager

[Timer]
OnCalendar=*:0/30
Persistent=false
RandomizedDelaySec=5

[Install]
WantedBy=timers.target
```

### 2. Create the service unit

Save as `~/.config/systemd/user/msi-perf-manager-soak.service`:

```ini
[Unit]
Description=MSI Performance Manager — Soak Test Cycle
Documentation=https://github.com/gentleman-programming/msi-performance-manager

[Service]
Type=oneshot
ExecStart=%h/.local/bin/msi-perf-soak-cycle.sh
StandardOutput=journal
StandardError=journal

[Install]
WantedBy=default.target
```

### 3. Create the soak cycle script

Save as `~/.local/bin/msi-perf-soak-cycle.sh`:

```bash
#!/usr/bin/env bash
# Soak test cycle — switches to the next profile every invocation
set -euo pipefail

STATE_FILE="${XDG_STATE_HOME:-$HOME/.local/state}/msi-perf-soak.state"
PROFILES=("Balanced" "Performance" "Silent")

# Read current index
INDEX=0
if [ -f "$STATE_FILE" ]; then
    INDEX=$(cat "$STATE_FILE")
fi

# Cycle to next profile
NEXT=$(( (INDEX + 1) % ${#PROFILES[@]} ))
PROFILE="${PROFILES[$NEXT]}"

# Apply via DBus (if DBus API is available) or direct CLI
# For now, use the binary's IPC (requires running daemon)
if systemctl --user is-active --quiet msi-perf-manager.service; then
    # Use the Tauri app's CLI or a direct IPC call
    # For Tauri apps, we can use the webview URL or invoke via DBus
    echo "[$(date -Iseconds)] Soak: switching to '$PROFILE' (index $NEXT)"
    # Placeholder: this would invoke the profile switch
    # In production, this would call a CLI or DBus method
fi

# Save next index
echo "$NEXT" > "$STATE_FILE"
```

Make it executable:
```bash
chmod +x ~/.local/bin/msi-perf-soak-cycle.sh
```

### 4. Enable and start the timer

```bash
systemctl --user daemon-reload
systemctl --user enable msi-perf-manager-soak.timer
systemctl --user start msi-perf-manager-soak.timer

# Verify
systemctl --user list-timers --all | grep msi-perf-soak
```

## Manual Soak Test

For ad-hoc testing without systemd:

```bash
#!/usr/bin/env bash
# Manual soak: cycle profiles every 30 minutes for 7 days
set -euo pipefail

PROFILES=("Balanced" "Performance" "Silent")
INDEX=0
END=$(( $(date +%s) + 7 * 24 * 60 * 60 ))  # 7 days from now

while [ $(date +%s) -lt $END ]; do
    PROFILE="${PROFILES[$INDEX]}"
    echo "[$(date -Iseconds)] Applying profile: $PROFILE"

    # Apply profile via IPC
    # TODO: Replace with actual IPC call
    # tauri invoke --app msi-performance-manager apply_profile "{\"name\":\"$PROFILE\"}"

    INDEX=$(( (INDEX + 1) % ${#PROFILES[@]} ))

    echo "[$(date -Iseconds)] Sleeping 30 minutes..."
    sleep 1800  # 30 minutes
done

echo "[$(date -Iseconds)] Soak test complete."
```

## Monitoring

### View soak test logs

```bash
# Systemd timer service logs
journalctl --user -u msi-perf-manager-soak.service -f

# Application logs
journalctl --user -u msi-perf-manager.service -f

# EC diagnostic log
tail -f /tmp/msi-perf-manager-ec-diagnostics.log
```

### Check for anomalies

```bash
# Look for EC write mismatches
grep -i "mismatch" /tmp/msi-perf-manager-ec-diagnostics.log

# Check for daemon crashes/restarts
journalctl --user -u msi-perf-manager.service | grep -i "error\|panic\|crash\|oom"

# Memory usage over time
watch -n 60 "ps -o pid,rss,etime -C msi-performance-manager"
```

## Success Criteria

A successful soak test means:

1. **Zero EC write mismatches** — every Cooler Boost toggle read-back matches
2. **Zero daemon restarts** — the service did not crash or OOM
3. **Profile apply timing ≤ 2s** — each profile switch completes within 2 seconds
4. **Stable memory usage** — no monotonic memory growth (leak)
5. **All 336 profile switches completed** — no skipped or failed cycles

## Failure Analysis

If the soak test fails:

| Symptom | Possible Cause | Action |
|---------|---------------|--------|
| EC write mismatch | Register contention or timing issue | Check `/tmp/msi-perf-manager-ec-diagnostics.log` for path/value details |
| Daemon crash on profile switch | Race condition in state mutation | Run with `RUST_BACKTRACE=1` and reproduce |
| Memory growth | Resource leak (Fd, timer, signal) | Profile with `heaptrack` or `valgrind` |
| Polkit prompt on every write | Session expired | Check `pkcheck` session duration; adjust `auth_self_keep` timeout |
| Cooldown errors in logs | Write rate exceeds 500ms minimum | Check for rapid-toggle loops in IPC |
