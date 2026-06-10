import { useHardwareState } from "../hooks/useHardwareState";
import { useProfiles } from "../hooks/useProfiles";
import { SensorBadge } from "./SensorBadge";
import { CoolerBoostToggle } from "./CoolerBoostToggle";
import { ProfileList } from "./ProfileList";
import { showToast } from "../utils/toast";

/**
 * Dashboard page — main overview showing sensor readings, current profile,
 * Cooler Boost toggle, and quick profile switching.
 */
export function DashboardPage() {
  const { state, caps, loading, error, toggleCoolerBoost } =
    useHardwareState();
  const { profiles, activeProfile, applyProfile } = useProfiles();

  const handleProfileApply = async (name: string) => {
    const result = await applyProfile(name);
    if (result.success) {
      showToast(result.message, "success");
    } else {
      showToast(result.message, "error");
    }
  };

  const handleCbToggle = async (enabled: boolean) => {
    return toggleCoolerBoost(enabled);
  };

  if (loading) {
    return <div class="loading">Loading system state</div>;
  }

  const tempStatus = (temp: number): "good" | "warn" | "critical" => {
    if (temp < 70) return "good";
    if (temp < 85) return "warn";
    return "critical";
  };

  const tempPct = (temp: number): number => Math.min(100, (temp / 100) * 100);

  return (
    <div>
      <div class="page-title">Dashboard</div>

      {error && <div class="error-banner">{error}</div>}

      {/* Sensor readings */}
      <div class="card">
        <div class="card-header">
          <span class="card-title"><span class="accent">◆</span> Live Sensors</span>
          <span style="font-size: 11px; color: var(--text-dim); font-family: var(--font-display); letter-spacing: 1px;">
            {state ? "REAL TIME" : "—"}
          </span>
        </div>
        <div class="sensor-grid">
          <SensorBadge
            label="CPU Temp"
            value={state?.cpu_temp ?? "—"}
            unit="°C"
            status={tempStatus(state?.cpu_temp ?? 0)}
            barPct={tempPct(state?.cpu_temp ?? 0)}
          />
          <SensorBadge
            label="GPU Temp"
            value={state?.gpu_temp ?? "—"}
            unit="°C"
            status={tempStatus(state?.gpu_temp ?? 0)}
            barPct={tempPct(state?.gpu_temp ?? 0)}
          />
          <SensorBadge
            label="CPU Fan"
            value={state?.fan_speed_cpu ?? "—"}
            unit="RPM"
            barPct={Math.min(100, ((state?.fan_speed_cpu ?? 0) / 7000) * 100)}
          />
          <SensorBadge
            label="GPU Fan"
            value={state?.fan_speed_gpu ?? "—"}
            unit="RPM"
            barPct={Math.min(100, ((state?.fan_speed_gpu ?? 0) / 7000) * 100)}
          />
          <SensorBadge
            label="CPU Governor"
            value={state?.cpu_governor || "—"}
            small
          />
        </div>
      </div>

      {/* Cooler Boost */}
      <CoolerBoostToggle
        enabled={state?.cooler_boost ?? false}
        disabled={caps ? !caps.has_cooler_boost : true}
        onToggle={handleCbToggle}
      />
      {caps && !caps.has_cooler_boost && (
        <p style="font-size: 12px; color: var(--text-muted); margin: -12px 0 20px 4px;">
          Cooler Boost is not supported on this system
        </p>
      )}

      {/* Profile quick switch */}
      <div class="card">
        <div class="card-header">
          <span class="card-title"><span class="accent">▶</span> Active Profile</span>
          {activeProfile && (
            <span style="font-size: 11px; color: var(--text-dim); font-family: var(--font-display); letter-spacing: 1px;">
              {activeProfile}
            </span>
          )}
        </div>
        <ProfileList
          profiles={profiles}
          activeProfile={activeProfile}
          onApply={handleProfileApply}
        />
      </div>
    </div>
  );
}
