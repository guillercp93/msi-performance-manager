import type { Profile } from "../types";

interface ProfileListProps {
  profiles: Profile[];
  activeProfile: string;
  onApply: (name: string) => void;
  disabled?: boolean;
}

/**
 * List of available performance profiles.
 *
 * Each item shows profile name, CPU governor, fan mode, and GPU power limit
 * in a compact spec-style layout. The active profile is highlighted.
 */
export function ProfileList({
  profiles,
  activeProfile,
  onApply,
  disabled = false,
}: ProfileListProps) {
  if (profiles.length === 0) {
    return <div class="empty-state">No profiles configured.</div>;
  }

  return (
    <div class="profile-list">
      {profiles.map((p) => {
        const isActive = p.name === activeProfile;
        return (
          <div
            key={p.name}
            class={`profile-item ${isActive ? "active" : ""}`}
          >
            <div class="profile-info">
              <div class="profile-name">{p.name}</div>
              <div class="profile-meta">
                <span>
                  CPU <span class="tag">{p.cpu_governor}</span>
                </span>
                <span>
                  Fan <span class="tag">{p.fan_mode}</span>
                </span>
                <span>
                  GPU <span class="tag">{p.gpu_power_limit}W</span>
                </span>
              </div>
            </div>
            {isActive ? (
              <span class="profile-active-badge">Active</span>
            ) : (
              <button
                class="btn-secondary btn-sm"
                disabled={disabled}
                onClick={() => onApply(p.name)}
              >
                Apply
              </button>
            )}
          </div>
        );
      })}
    </div>
  );
}
