import { useEffect, useRef } from "react";
import { useLocation } from "react-router";
import { useToast } from "@/state/toast";

const TOAST_AUTO_DISMISS_MS = 8000;

/** 8 秒自动消失 + 路由切换即时清理的磨砂悬浮提示条。 */
export function ToastHost() {
  const toast = useToast((s) => s.toast);
  const dismiss = useToast((s) => s.dismiss);
  const location = useLocation();
  const prevPathRef = useRef(location.pathname);

  // 路由切换时即时清理残留提示条
  useEffect(() => {
    if (prevPathRef.current !== location.pathname) {
      prevPathRef.current = location.pathname;
      dismiss();
    }
  }, [location.pathname, dismiss]);

  // 8 秒后自动收起
  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(dismiss, TOAST_AUTO_DISMISS_MS);
    return () => window.clearTimeout(timer);
  }, [toast, dismiss]);

  if (!toast) return null;

  return (
    <div
      role="status"
      aria-live="polite"
      data-testid="toast-host"
      className="fc-glass-float fixed bottom-5 left-1/2 z-[70] flex max-w-[92vw] -translate-x-1/2 items-center gap-2.5 rounded-full border border-pop-border bg-glass-pop py-2 pr-3.5 pl-4 text-[12.5px] text-pop-tx shadow-glass-float"
    >
      <span>{toast.message}</span>
      {toast.actionLabel && toast.onAction ? (
        <button
          type="button"
          onClick={() => {
            const fn = toast.onAction;
            dismiss();
            fn?.();
          }}
          className="rounded-full border border-pop-btn-border bg-pop-btn-bg px-[9px] py-0.5 text-[11.5px] font-semibold text-pop-tx transition-colors duration-fast ease-out-quart hover:bg-pop-btn-hover"
        >
          {toast.actionLabel}
        </button>
      ) : null}
      <button
        type="button"
        onClick={dismiss}
        className="rounded-full border border-pop-btn-border bg-pop-btn-bg px-[9px] py-0.5 text-[11.5px] font-semibold text-pop-tx transition-colors duration-fast ease-out-quart hover:bg-pop-btn-hover"
      >
        好
      </button>
    </div>
  );
}
