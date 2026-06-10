import type { Profile } from "../types";
import { VALID_GOVERNORS, VALID_EPP, VALID_FAN_MODES } from "../types";

interface ProfileEditorProps {
  profile: Profile;
  onChange: (updated: Profile) => void;
}

/**
 * Form for editing a single profile's fields.
 *
 * All inputs are validated client-side against the same whitelists
 * used by the Rust backend. Uses an inline compact layout.
 */
export function ProfileEditor({ profile, onChange }: ProfileEditorProps) {
  const set = <K extends keyof Profile>(key: K, value: Profile[K]) => {
    onChange({ ...profile, [key]: value });
  };

  return (
    <div>
      <div class="form-group">
        <label>Profile Name</label>
        <input
          type="text"
          value={profile.name}
          onInput={(e) => set("name", (e.target as HTMLInputElement).value)}
        />
      </div>

      <div class="form-row">
        <div class="form-group">
          <label>CPU Governor</label>
          <select
            value={profile.cpu_governor}
            onChange={(e) =>
              set("cpu_governor", (e.target as HTMLSelectElement).value)
            }
          >
            {VALID_GOVERNORS.map((g) => (
              <option key={g} value={g}>
                {g}
              </option>
            ))}
          </select>
        </div>
        <div class="form-group">
          <label>CPU EPP</label>
          <select
            value={profile.cpu_epp}
            onChange={(e) =>
              set("cpu_epp", (e.target as HTMLSelectElement).value)
            }
          >
            {VALID_EPP.map((e) => (
              <option key={e} value={e}>
                {e}
              </option>
            ))}
          </select>
        </div>
      </div>

      <div class="form-row">
        <div class="form-group">
          <label>GPU Power Limit (W)</label>
          <input
            type="number"
            min={0}
            max={200}
            value={profile.gpu_power_limit}
            onInput={(e) =>
              set(
                "gpu_power_limit",
                Math.min(200, Math.max(0, Number((e.target as HTMLInputElement).value) || 0)),
              )
            }
          />
        </div>
        <div class="form-group">
          <label>Fan Mode</label>
          <select
            value={profile.fan_mode}
            onChange={(e) =>
              set("fan_mode", (e.target as HTMLSelectElement).value)
            }
          >
            {VALID_FAN_MODES.map((m) => (
              <option key={m} value={m}>
                {m}
              </option>
            ))}
          </select>
        </div>
      </div>

      <div class="toggle-row">
        <span>Enable Cooler Boost on apply</span>
        <label class="toggle-switch">
          <input
            type="checkbox"
            checked={profile.cooler_boost}
            onChange={(e) =>
              set("cooler_boost", (e.target as HTMLInputElement).checked)
            }
          />
          <span class="toggle-slider" />
        </label>
      </div>
    </div>
  );
}
