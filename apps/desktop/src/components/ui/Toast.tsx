import { useEffect, useRef, useState } from "react";
import { useLocation } from "react-router";
import { type ToastItem, useToast } from "@/state/toast";
import { AlertCircleIcon } from "../Icons";

const TOAST_AUTO_DISMISS_MS = 8000;

const TOAST_BUTTON_CLASS =
  "shrink-0 rounded-full border border-pop-btn-border bg-pop-btn-bg px-[9px] py-0.5 text-[11.5px] font-semibold text-pop-tx transition-colors duration-fast ease-out-quart hover:bg-pop-btn-hover";

/** 离窗口底的距离：让开待写入条，条很高时也不顶出窗口。 */
function toastBottom(extra: number): string {
  return `min(calc(var(--fc-dock-height, -4px) + ${24 + extra}px), calc(100vh - ${160 - extra}px))`;
}

let carried: { id: number; to: string } | null = null;

const samePath = (a: string, b: string) => decodeURI(a) === decodeURI(b);

/**
 * 写完要跳到别的页时，在 `show` 之后调一次：让刚发的那条成功提示跟到 `to`，不被换页清掉。
 */
export function keepToastOnNavigate(to: string) {
  const id = useToast.getState().toast?.id;
  carried = id === undefined ? null : { id, to };
}

/**
 * 悬浮提示条。成功提示 8 秒收起、换页即清，鼠标停在上面或焦点在里面时不计时；
 * 失败提示单独成条，不自动消失、换页不清。位置让开待写入条。
 */
export function ToastHost() {
  const toast = useToast((s) => s.toast);
  const errors = useToast((s) => s.errors);
  const dismiss = useToast((s) => s.dismiss);
  const dismissError = useToast((s) => s.dismissError);
  const location = useLocation();
  const prevPathRef = useRef(location.pathname);

  // 路由切换时即时清理残留的成功提示
  useEffect(() => {
    if (prevPathRef.current !== location.pathname) {
      prevPathRef.current = location.pathname;
      const current = useToast.getState().toast;
      const keep =
        carried !== null && carried.id === current?.id && samePath(carried.to, location.pathname);
      carried = null;
      if (!keep) dismiss();
    }
  }, [location.pathname, dismiss]);

  return (
    <>
      {errors.length > 0 ? (
        // 层级在弹窗遮罩（z-50）之下：常驻的失败提示不能挡住弹窗底栏。弹窗自己的失败走它的 `error`。
        <div
          data-fc-toast=""
          className="fixed left-1/2 z-[45] flex max-h-[50vh] w-max max-w-[92vw] -translate-x-1/2 flex-col items-center gap-2 overflow-y-auto"
          style={{ bottom: toastBottom(toast ? 48 : 0) }}
        >
          {errors.map((item) => (
            <div
              key={item.id}
              role="alert"
              className="fc-glass-float pointer-events-auto flex max-w-[640px] items-center gap-2.5 rounded-md border border-danger-border bg-glass-pop py-2 pr-3 pl-3.5 text-[12.5px] text-pop-tx shadow-glass-float"
            >
              <AlertCircleIcon className="shrink-0" />
              <span className="min-w-0 select-text whitespace-pre-wrap break-words">
                {item.message}
              </span>
              {item.onRetry ? (
                <button
                  type="button"
                  className={TOAST_BUTTON_CLASS}
                  onClick={() => {
                    dismissError(item.id);
                    item.onRetry?.();
                  }}
                >
                  重试
                </button>
              ) : null}
              <button
                type="button"
                className={TOAST_BUTTON_CLASS}
                onClick={() => dismissError(item.id)}
              >
                关闭
              </button>
            </div>
          ))}
        </div>
      ) : null}
      {toast ? (
        <div
          data-fc-toast=""
          className="fixed left-1/2 z-[70] flex w-max max-w-[92vw] -translate-x-1/2 justify-center"
          style={{ bottom: toastBottom(0) }}
        >
          <SuccessToast key={toast.id} toast={toast} onDismiss={dismiss} />
        </div>
      ) : null}
    </>
  );
}

function SuccessToast({ toast, onDismiss }: { toast: ToastItem; onDismiss: () => void }) {
  const [hovered, setHovered] = useState(false);
  const [focused, setFocused] = useState(false);
  const paused = hovered || focused;
  const remaining = useRef(TOAST_AUTO_DISMISS_MS);

  useEffect(() => {
    if (paused) return;
    const started = Date.now();
    const timer = window.setTimeout(onDismiss, remaining.current);
    return () => {
      window.clearTimeout(timer);
      remaining.current -= Date.now() - started;
    };
  }, [paused, onDismiss]);

  return (
    <div
      role="status"
      aria-live="polite"
      data-testid="toast-host"
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      onFocus={() => setFocused(true)}
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) setFocused(false);
      }}
      className="fc-glass-float pointer-events-auto flex max-w-full shrink-0 items-center gap-2.5 rounded-full border border-pop-border bg-glass-pop py-2 pr-3.5 pl-4 text-[12.5px] text-pop-tx shadow-glass-float"
    >
      <span>{toast.message}</span>
      {toast.actionLabel && toast.onAction ? (
        <button
          type="button"
          onClick={() => {
            const fn = toast.onAction;
            onDismiss();
            fn?.();
          }}
          className={TOAST_BUTTON_CLASS}
        >
          {toast.actionLabel}
        </button>
      ) : null}
      <button type="button" onClick={onDismiss} className={TOAST_BUTTON_CLASS}>
        好
      </button>
    </div>
  );
}
