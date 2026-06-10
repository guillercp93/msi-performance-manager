import { useState, useEffect, useRef } from "preact/hooks";

interface SensorBadgeProps {
  label: string;
  value: string | number;
  unit?: string;
  status?: "good" | "warn" | "critical";
  barPct?: number;
  small?: boolean;
}

/**
 * HUD-style sensor gauge for the dashboard.
 *
 * Displays a label, a large value with optional unit, and a subtle
 * thermometer-style progress bar. Color-coded by status.
 * Pulses briefly when the value changes.
 */
export function SensorBadge({ label, value, unit, status, barPct, small }: SensorBadgeProps) {
  const [pulsing, setPulsing] = useState(false);
  const prevValue = useRef(value);

  // Trigger pulse on value change (effect runs after commit)
  useEffect(() => {
    if (prevValue.current !== value) {
      prevValue.current = value;
      setPulsing(true);
    }
  }, [value]);

  // Clear pulse after animation completes
  useEffect(() => {
    if (!pulsing) return;
    const timer = setTimeout(() => setPulsing(false), 400);
    return () => clearTimeout(timer);
  }, [pulsing]);

  const statusClass = status || "good";
  const valueClass = `sensor-value ${statusClass}${pulsing ? " pulse" : ""}${small ? " small" : ""}`;
  const barColor =
    status === "critical" ? "var(--red-msi)" :
    status === "warn" ? "var(--amber)" :
    "var(--cyan-accent)";

  return (
    <div class={`sensor-badge${small ? " small" : ""}`}>
      <div class="sensor-label">{label}</div>
      <div class={valueClass}>
        {value}
        {unit && <span class="unit">{unit}</span>}
      </div>
      {barPct !== undefined && (
        <div
          class="sensor-bar"
          style={`width: ${barPct}%; background: ${barColor};`}
        />
      )}
    </div>
  );
}
