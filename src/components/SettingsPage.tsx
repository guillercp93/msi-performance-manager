import { useState, useEffect } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import type { Profile, HardwareCapabilities, AppConfig } from "../types";
import { ProfileEditor } from "./ProfileEditor";
import { showToast } from "../utils/toast";

/**
 * Settings page — profile editor and daemon config.
 *
 * Allows editing existing profiles, creating new ones, deleting profiles,
 * and viewing hardware capabilities. Changes are saved via the backend's
 * config persistence IPC commands.
 */
export function SettingsPage() {
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [caps, setCaps] = useState<HardwareCapabilities | null>(null);
  const [editingIndex, setEditingIndex] = useState<number | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    (async () => {
      try {
        const [p, c] = await Promise.all([
          invoke<Profile[]>("get_profiles"),
          invoke<HardwareCapabilities>("get_hardware_capabilities"),
        ]);
        setProfiles(p);
        setCaps(c);
      } catch {
        // best-effort
      } finally {
        setLoading(false);
      }
    })();
  }, []);

  const handleProfileChange = (index: number, updated: Profile) => {
    const next = [...profiles];
    const oldName = next[index].name;
    next[index] = updated;
    setProfiles(next);
    invoke("update_profile", { name: oldName, profile: updated })
      .then(() => {
        showToast(`Profile "${updated.name}" updated`, "success");
      })
      .catch((e) => {
        showToast(`Failed to update profile: ${e}`, "error");
        invoke<Profile[]>("get_profiles").then(setProfiles).catch(() => {});
      });
  };

  const handleSaveConfig = async () => {
    try {
      const config: AppConfig = {
        default_profile: profiles[0]?.name || "Balanced",
        profiles,
      };
      await invoke("save_config", { config });
      showToast("Settings saved", "success");
    } catch (e) {
      showToast(`Failed to save: ${e}`, "error");
    }
  };

  const handleCreateProfile = async () => {
    const newProfile: Profile = {
      name: "New Profile",
      cpu_governor: "powersave",
      cpu_epp: "balance_power",
      gpu_power_limit: 100,
      fan_mode: "auto",
      cooler_boost: false,
    };

    try {
      await invoke("create_profile", { profile: newProfile });
      const updated = await invoke<Profile[]>("get_profiles");
      setProfiles(updated);
      const newIndex = updated.findIndex((p) => p.name === "New Profile");
      if (newIndex >= 0) {
        setEditingIndex(newIndex);
      }
      showToast('Profile "New Profile" created — rename it and adjust settings', "success");
    } catch (e) {
      showToast(`Failed to create profile: ${e}`, "error");
    }
  };

  const handleDeleteProfile = async (name: string) => {
    try {
      await invoke("delete_profile", { name });
      setProfiles((prev) => prev.filter((p) => p.name !== name));
      if (editingIndex !== null && profiles[editingIndex]?.name === name) {
        setEditingIndex(null);
      }
      showToast(`Profile "${name}" deleted`, "success");
    } catch (e) {
      showToast(`Failed to delete profile: ${e}`, "error");
    }
  };

  if (loading) {
    return <div class="loading">Loading settings</div>;
  }

  return (
    <div>
      <div class="page-title">Settings</div>

      {/* Hardware capabilities */}
      {caps && (
        <div class="card">
          <div class="card-header">
            <span class="card-title"><span class="accent">◈</span> Hardware Capabilities</span>
          </div>
          <div
            style="
              display: grid;
              grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
              gap: 8px;
              font-size: 13px;
            "
          >
            {[
              { label: "Cooler Boost", value: caps.has_cooler_boost ? "Supported" : "Not supported", active: caps.has_cooler_boost },
              { label: "GPU", value: caps.gpu_present ? "Detected" : "Not detected", active: caps.gpu_present },
              { label: "GPU Power Limit", value: caps.gpu_power_limit_supported ? "Supported" : "Not supported", active: caps.gpu_power_limit_supported },
            ].map((item) => (
              <div
                style={`
                  padding: 10px 12px;
                  background: var(--bg-inset);
                  border-radius: var(--radius-md);
                  border: 1px solid var(--border);
                  border-left: 2px solid ${item.active ? "var(--red-msi)" : "var(--border)"};
                `}
              >
                <div style="font-size: 10px; font-family: var(--font-display); letter-spacing: 1.2px; text-transform: uppercase; color: var(--text-muted); margin-bottom: 4px;">
                  {item.label}
                </div>
                <div style="color: var(--text-primary); font-weight: 500;">
                  {item.value}
                </div>
              </div>
            ))}
          </div>
          <details style="margin-top: 14px; font-size: 12px; color: var(--text-muted);">
            <summary style="cursor: pointer;">Advanced: governors &amp; fan zones</summary>
            <p style="margin-top: 8px;">
              Governors: {caps.supported_governors.join(", ")}<br />
              Fan Zones: {caps.fan_zones.map((z) => z.name).join(", ") || "None"}
            </p>
          </details>
        </div>
      )}

      {/* Profile editor */}
      <div class="card">
        <div class="card-header">
          <span class="card-title"><span class="accent">▶</span> Profiles</span>
          <button class="btn-ghost btn-sm" onClick={handleCreateProfile}>
            + New
          </button>
        </div>

        {profiles.map((p, i) => (
          <div
            key={p.name}
            class={`profile-accordion ${editingIndex === i ? "open" : ""}`}
          >
            <button
              class="profile-accordion-header"
              onClick={() => setEditingIndex(editingIndex === i ? null : i)}
            >
              <span>{p.name}</span>
              <span class="chevron">▼</span>
            </button>
            {editingIndex === i && (
              <div class="profile-accordion-body">
                <ProfileEditor
                  profile={p}
                  onChange={(updated) => handleProfileChange(i, updated)}
                />
                <div style="display: flex; gap: 8px; margin-top: 16px; padding-top: 14px; border-top: 1px solid var(--border);">
                  <button class="btn-danger btn-sm" onClick={() => handleDeleteProfile(p.name)}>
                    Delete Profile
                  </button>
                </div>
              </div>
            )}
          </div>
        ))}

        {profiles.length === 0 && (
          <div class="empty-state">No profiles configured. Create one above.</div>
        )}
      </div>

      <button class="btn-primary" onClick={handleSaveConfig} style="width:100%;">
        Save Settings
      </button>
    </div>
  );
}
