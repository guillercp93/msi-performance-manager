import { signal } from "@preact/signals";

export interface Toast {
  id: number;
  message: string;
  type: "success" | "error" | "info";
}

let toastId = 0;
export const toasts = signal<Toast[]>([]);

/**
 * Show a toast notification. Auto-dismisses after 3 seconds.
 */
export function showToast(message: string, type: Toast["type"] = "info") {
  const id = ++toastId;
  toasts.value = [...toasts.value, { id, message, type }];

  setTimeout(() => {
    toasts.value = toasts.value.filter((t) => t.id !== id);
  }, 3_000);
}
