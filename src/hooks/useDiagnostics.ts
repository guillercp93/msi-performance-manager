import { useState, useCallback } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";

/**
 * Hook for running system diagnostics via `run_diagnostics` IPC command.
 */
export function useDiagnostics() {
  const [report, setReport] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const runDiagnostics = useCallback(async () => {
    try {
      setRunning(true);
      setError(null);
      const result = await invoke<string>("run_diagnostics");
      setReport(result);
      return { success: true, message: "Diagnostics completed" } as const;
    } catch (e) {
      const msg = String(e);
      setError(msg);
      setReport(null);
      return { success: false, message: msg } as const;
    } finally {
      setRunning(false);
    }
  }, []);

  return { report, running, error, runDiagnostics };
}
