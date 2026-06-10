import { useState, useEffect, useCallback } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Profile, SystemState } from "../types";

/**
 * Hook for profile CRUD operations via Tauri IPC.
 *
 * Provides:
 * - `profiles` — current list of configured profiles
 * - `activeProfile` — the currently active profile name
 * - `applyProfile(name)` — invoke apply_profile IPC command
 * - `loading` / `error` — state tracking
 * - `refresh()` — re-fetch profiles from backend
 */
export function useProfiles() {
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [activeProfile, setActiveProfile] = useState<string>("");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      setError(null);
      const result = await invoke<Profile[]>("get_profiles");
      setProfiles(result);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  // Fetch profiles and active profile on mount
  useEffect(() => {
    refresh();

    // Load the active profile from backend system state
    const loadActiveProfile = async () => {
      try {
        const result = await invoke<SystemState>("get_system_state");
        setActiveProfile(result.current_profile);
      } catch (e) {
        console.warn("useProfiles: failed to load active profile", e);
      }
    };
    loadActiveProfile();
  }, [refresh]);

  const applyProfile = useCallback(async (name: string) => {
    try {
      setError(null);
      await invoke("apply_profile", { name });
      setActiveProfile(name);
      return { success: true, message: `Profile "${name}" applied` } as const;
    } catch (e) {
      const msg = String(e);
      setError(msg);
      return { success: false, message: msg } as const;
    }
  }, []);

  // Listen for tray "Apply Profile" events
  useEffect(() => {
    const unlisten = listen<string>("tray-apply-profile", (event) => {
      applyProfile(event.payload);
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, [applyProfile]);

  return {
    profiles,
    activeProfile,
    loading,
    error,
    refresh,
    applyProfile,
    setActiveProfile,
  };
}
