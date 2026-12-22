import { reactive } from "vue";

export type ToastKind = "info" | "success" | "warning";

export interface ToastItem {
  id: number;
  message: string;
  kind: ToastKind;
}

export const toasts = reactive<ToastItem[]>([]);

let seq = 0;

export function toast(message: string, kind: ToastKind = "info", duration = 3000) {
  const id = ++seq;
  toasts.push({ id, message, kind });
  window.setTimeout(() => {
    const index = toasts.findIndex((t) => t.id === id);
    if (index >= 0) toasts.splice(index, 1);
  }, duration);
}