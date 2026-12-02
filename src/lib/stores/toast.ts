import { writable, type Readable } from 'svelte/store';

export type ToastType = 'info' | 'success' | 'error' | 'warning';

export interface ToastAction {
  label: string;
  onClick: () => void;
}

export interface ToastState {
  id: number;
  message: string;
  type: ToastType;
  action?: ToastAction;
}

export type ToastStore = Readable<ToastState | null>;

const { subscribe, set, update } = writable<ToastState | null>(null);

let toastId = 0;
let hideTimer: ReturnType<typeof setTimeout> | null = null;

export const toast: ToastStore = {
  subscribe,
};

export function showToast(
  message: unknown,
  type: ToastType = 'info',
  duration = 3000,
  action?: ToastAction,
): void {
  const normalizedMessage = typeof message === 'string' ? message.trim() : '';
  const normalizedLower = normalizedMessage.toLowerCase();

  if (
    !normalizedMessage ||
    normalizedLower === 'undefined' ||
    normalizedLower === 'null'
  ) {
    return;
  }

  toastId += 1;
  const currentId = toastId;

  const normalizedAction =
    action
    && typeof action.label === 'string'
    && action.label.trim()
    && typeof action.onClick === 'function'
      ? { label: action.label.trim(), onClick: action.onClick }
      : undefined;

  set({
    id: currentId,
    message: normalizedMessage,
    type,
    ...(normalizedAction ? { action: normalizedAction } : {}),
  });

  if (hideTimer) {
    clearTimeout(hideTimer);
  }

  hideTimer = setTimeout(() => {
    update((current) => (current?.id === currentId ? null : current));
    hideTimer = null;
  }, duration);
}

export function clearToast(): void {
  if (hideTimer) {
    clearTimeout(hideTimer);
    hideTimer = null;
  }

  set(null);
}
