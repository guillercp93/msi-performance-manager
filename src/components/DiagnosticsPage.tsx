import { useDiagnostics } from "../hooks/useDiagnostics";
import { showToast } from "../utils/toast";

/**
 * Diagnostics page — health check and EC dump viewer.
 *
 * Runs the `run_diagnostics` IPC command and displays the report
 * in a terminal-styled output panel.
 */
export function DiagnosticsPage() {
  const { report, running, error, runDiagnostics } = useDiagnostics();

  const handleRun = async () => {
    const result = await runDiagnostics();
    if (result.success) {
      showToast(result.message, "success");
    } else {
      showToast(result.message, "error");
    }
  };

  return (
    <div>
      <div class="page-title">Diagnostics</div>

      {error && <div class="error-banner">{error}</div>}

      <div class="card">
        <div class="card-header">
          <span class="card-title"><span class="accent">◈</span> Health Check</span>
        </div>
        <p class="card-subtitle">
          Run a system health check to validate current hardware settings
          against the active profile and detect any anomalies.
        </p>
        <button
          class="btn-primary"
          onClick={handleRun}
          disabled={running}
        >
          {running ? "Running..." : "Run Health Check"}
        </button>
      </div>

      {report && (
        <div class="card">
          <div class="card-header">
            <span class="card-title"><span class="accent">▶</span> Diagnostic Report</span>
            <span style="font-size: 10px; color: var(--text-dim); font-family: var(--font-display); letter-spacing: 1px;">
              EC DUMP
            </span>
          </div>
          <div class="diag-report">{report}</div>
        </div>
      )}
    </div>
  );
}
