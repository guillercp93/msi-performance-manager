import { useComputed } from "@preact/signals";
import { toasts } from "../utils/toast";

/**
 * Toast notification container.
 *
 * Renders a stack of toasts in the top-right corner with animated
 * entrance via CSS. Themed for success (cyan), error (red), info (amber).
 */
export function ToastContainer() {
  const items = useComputed(() => toasts.value);

  if (items.value.length === 0) return null;

  return (
    <div class="toast-container">
      {items.value.map((t) => (
        <div key={t.id} class={`toast ${t.type}`}>
          {t.message}
        </div>
      ))}
    </div>
  );
}
