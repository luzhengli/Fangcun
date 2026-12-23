import { create } from "zustand";

export interface ToastItem {
  id: number;
  message: string;
  actionLabel?: string;
  onAction?: () => void;
}

export interface ErrorToastItem {
  id: number;
  message: string;
  onRetry?: () => void;
}

interface ToastState {
  /** 成功提示：8 秒收起、换页即清，同时只有一条。 */
  toast: ToastItem | null;
  /** 失败提示：留到用户关掉（7.8）。 */
  errors: ErrorToastItem[];
  show: (message: string, opts?: { actionLabel?: string; onAction?: () => void }) => void;
  /**
   * 弹窗外的写入失败用它（弹窗里用 `ModalDialog` 的 `error`）。
   * 文字写失败的对象、磁盘现在的样子、下一步；写入失败可以用 `describeWriteFailure` 拼。
   * 能重试就传 `onRetry`，点「重试」时这条先收起。
   */
  showError: (message: string, opts?: { onRetry?: () => void }) => void;
  dismiss: () => void;
  dismissError: (id: number) => void;
}

let nextToastId = 1;

export const useToast = create<ToastState>((set) => ({
  toast: null,
  errors: [],
  show: (message, opts) =>
    set({
      toast: {
        id: nextToastId++,
        message,
        actionLabel: opts?.actionLabel,
        onAction: opts?.onAction,
      },
    }),
  showError: (message, opts) =>
    set((state) => ({
      errors: [
        ...state.errors.filter((e) => e.message !== message),
        { id: nextToastId++, message, onRetry: opts?.onRetry },
      ],
    })),
  dismiss: () => set({ toast: null }),
  dismissError: (id) => set((state) => ({ errors: state.errors.filter((e) => e.id !== id) })),
}));
