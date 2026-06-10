import { useState } from "preact/hooks";
import { DashboardPage } from "./components/DashboardPage";
import { SettingsPage } from "./components/SettingsPage";
import { DiagnosticsPage } from "./components/DiagnosticsPage";
import { ToastContainer } from "./components/ToastContainer";

type Page = "dashboard" | "settings" | "diagnostics";

const NAV_ITEMS: { id: Page; label: string; icon: string }[] = [
  { id: "dashboard", label: "Dashboard", icon: "◆" },
  { id: "settings", label: "Settings", icon: "⚙" },
  { id: "diagnostics", label: "Diagnostics", icon: "◈" },
];

/**
 * Root application component.
 *
 * Manages page navigation with a sticky header. Uses simple state-based
 * routing (no external router needed for Tauri).
 */
export default function App() {
  const [page, setPage] = useState<Page>("dashboard");

  const renderPage = () => {
    switch (page) {
      case "dashboard":
        return <DashboardPage />;
      case "settings":
        return <SettingsPage />;
      case "diagnostics":
        return <DiagnosticsPage />;
    }
  };

  return (
    <>
      <ToastContainer />
      <header class="app-header">
        <div class="brand">
          <div class="brand-icon">M</div>
          <h1>
            <span>MSI</span> Performance
          </h1>
        </div>
        <nav>
          {NAV_ITEMS.map((item) => (
            <a
              key={item.id}
              class={page === item.id ? "active" : ""}
              onClick={() => setPage(item.id)}
            >
              {item.label}
            </a>
          ))}
        </nav>
      </header>
      <main class="app-content">{renderPage()}</main>
    </>
  );
}
