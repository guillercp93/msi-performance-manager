import { useState, useEffect, useCallback, useRef } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { HardwareCapabilities, SystemState } from "../types";

const POLL_INTERVAL_MS = 3_000; // refresh sensors every 3 seconds

/**
 * Hook that provides live hardware state and capabilities.
 *
 * - Polls `get_system_state` every 3s for sensor data
 - - Fetches `get_hardware_capabilities` once on mount
 * - Provides `toggleCoolerBoost(enabled)` to invoke the IPC command
 * - Provides `refresh()` for manual refresh
 */
export function useHardwareState() {
  const [state, setState] = useState<SystemState | null>(null);
  const [caps, setCaps] = useState<HardwareCapabilities | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const intervalRef = useRef<ReturnType<typeof setInterval> | null>(null);
  const stateRef = useRef<SystemState | null>(null);

  const refreshState = useCallback(async () => {
    try {
      setError(null);
      const result = await invoke<SystemState>("get_system_state");
      setState(result);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  const refreshCaps = useCallback(async () => {
    try {
      const result = await invoke<HardwareCapabilities>(
        "get_hardware_capabilities",
      );
      setCaps(result);
    } catch {
      // capabilities are best-effort
    }
  }, []);

  // Initial fetch + polling
  useEffect(() => {
    refreshState();
    refreshCaps();

    intervalRef.current = setInterval(refreshState, POLL_INTERVAL_MS);

    return () => {
      if (intervalRef.current) {
        clearInterval(intervalRef.current);
      }
    };
  }, [refreshState, refreshCaps]);

  // Keep latest state in ref for event listeners
  useEffect(() => {
    stateRef.current = state;
  }, [state]);

  const toggleCoolerBoost = useCallback(
    async (enabled: boolean): Promise<{ success: boolean; message: string }> => {
      try {
        setError(null);
        await invoke("toggle_cooler_boost", { enabled });
        // Optimistically update local state
        setState((prev) => (prev ? { ...prev, cooler_boost: enabled } : prev));
        return {
          success: true,
          message: `Cooler Boost ${enabled ? "ON" : "OFF"}`,
        };
      } catch (e) {
        const msg = String(e);
        setError(msg);
        return { success: false, message: msg };
      }
    },
    [],
  );

  // Listen for tray "Toggle Cooler Boost" events
  useEffect(() => {
    const unlisten = listen("tray-toggle-cb", () => {
      const current = stateRef.current;
      if (current) {
        toggleCoolerBoost(!current.cooler_boost);
      }
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, [toggleCoolerBoost]);

  return {
    state,
    caps,
    loading,
    error,
    refresh: refreshState,
    toggleCoolerBoost,
  };
}
