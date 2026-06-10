import { showToast } from "../utils/toast";

interface CoolerBoostToggleProps {
  enabled: boolean;
  disabled?: boolean;
  onToggle: (enabled: boolean) => Promise<{ success: boolean; message: string }>;
}

/**
 * Cooler Boost toggle — animated power switch with cyber-red styling.
 *
 * Shows a slider toggle that invokes `toggle_cooler_boost` IPC via the
 * parent's `onToggle` callback. The entire card glows when active.
 */
export function CoolerBoostToggle({
  enabled,
  disabled = false,
  onToggle,
}: CoolerBoostToggleProps) {
  const handleChange = async () => {
    const result = await onToggle(!enabled);
    if (result.success) {
      showToast(result.message, "success");
    } else {
      showToast(result.message, "error");
    }
  };

  return (
    <div class={`cb-card ${enabled ? "active" : ""}`}>
      <div class="cb-info">
        <span class="cb-label">Cooler Boost</span>
        <span class={`cb-status ${enabled ? "on" : ""}`}>
          {enabled ? "ACTIVE — Maximum cooling engaged" : "Inactive"}
        </span>
      </div>
      <label class="power-switch" onClick={(e) => e.stopPropagation()}>
        <input
          type="checkbox"
          checked={enabled}
          disabled={disabled}
          onChange={handleChange}
        />
        <span class="track" />
      </label>
    </div>
  );
}
