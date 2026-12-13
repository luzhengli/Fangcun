import { create } from "zustand";

export interface ToastItem {
  id: number;
  message: string;
  actionLabel?: string;
  onAction?: () => void;
}

interface ToastState {
  toast: ToastItem | null;
  show: (message: string, opts?: { actionLabel?: string; onAction?: () => void }) => void;
  dismiss: () => void;
}

let nextToastId = 1;

export const useToast = create<ToastState>((set) => ({
  toast: null,
  show: (message, opts) =>
    set({
      toast: {
        id: nextToastId++,
        message,
        actionLabel: opts?.actionLabel,
        onAction: opts?.onAction,
      },
    }),
  dismiss: () => set({ toast: null }),
}));
