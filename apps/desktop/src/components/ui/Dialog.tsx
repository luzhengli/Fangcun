import * as DialogPrimitive from "@radix-ui/react-dialog";
import { type ReactNode, useEffect, useId, useRef } from "react";
import { CloseIcon } from "../Icons";
import { NoticeRow } from "./Badge";
import { Button } from "./Button";
import { cn } from "./cn";

export interface DialogPrimaryAction {
  label: ReactNode;
  /** 处理中的文字，例如「写入中…」。 */
  busyLabel?: string;
  busy?: boolean;
  disabled?: boolean;
  /** 为什么点不了；`disabled` 时显示在底栏。 */
  disabledReason?: string;
  /** 点击和 `⌘↩` 走的同一个函数。 */
  onAction: () => void;
  /** 缺省 `primary`。 */
  tone?: "primary" | "danger";
  /** 按钮上的测试锚点。 */
  testId?: string;
}

export interface DialogError {
  message: ReactNode;
  onRetry?: () => void;
}

export interface ModalDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: ReactNode;
  subtitle?: ReactNode;
  children: ReactNode;
  footerLeft?: ReactNode;
  /** 底栏右侧，放「取消」等次要按钮；`primaryAction` 排在它后面。 */
  footerRight?: ReactNode;
  primaryAction?: DialogPrimaryAction;
  /** 失败留在原处：显示在弹窗底部，弹窗不关。 */
  error?: DialogError | null;
  hideFooter?: boolean;
  compact?: boolean;
  className?: string;
}

/** 打开着的弹窗，后开的在后。只有最后一个响应 `⌘↩`。 */
const openDialogs: symbol[] = [];

/** 刚关掉的弹窗的触发元素。同一帧里接着打开的弹窗接过去。 */
let handedOver: HTMLElement | null = null;

/**
 * 记住打开弹窗的元素，关闭后把焦点还给它（7.9）。返回值接 `onCloseAutoFocus`。
 * 从一个弹窗换到另一个时，当时的焦点跟着前一个弹窗一起消失，所以沿用它的触发元素。
 */
export function useReturnFocus(open: boolean) {
  const opener = useRef<HTMLElement | null>(null);
  useEffect(() => {
    if (!open) return;
    const active = document.activeElement;
    opener.current = handedOver ?? (active instanceof HTMLElement ? active : null);
    return () => {
      handedOver = opener.current;
      setTimeout(() => {
        handedOver = null;
      });
    };
  }, [open]);
  return (event: Event) => {
    if (opener.current?.isConnected) {
      event.preventDefault();
      opener.current.focus();
    }
  };
}

/** 点提示条（在弹窗之外）不算点到外面，弹窗不关。 */
export function keepOpenForToast(event: {
  target: EventTarget | null;
  preventDefault: () => void;
}) {
  if (event.target instanceof Element && event.target.closest("[data-fc-toast]")) {
    event.preventDefault();
  }
}

/**
 * 居中浮现弹层：
 * - 决策确认弹层默认 720px 宽，粘底操作栏；
 * - 设置浮现页与轻量确认使用 `compact`（460px 宽），悬浮于当前页面之上，不跳转路由；
 * - 打开后焦点落在弹窗容器，关闭后回到打开它的元素（7.9）。
 *
 * 写入类弹窗这样用：
 *
 * ```tsx
 * <ModalDialog open onOpenChange={close} title="移除技能"
 *   footerRight={<Button onClick={close}>取消</Button>}
 *   primaryAction={{ label: "移除", busyLabel: "写入中…", busy, disabled: !plan,
 *     disabledReason: "正在计算会改哪些文件", onAction: submit }}
 *   error={failure ? { message: failure, onRetry: replan } : null}>
 *   <ChangeSummary changes={plan?.changes} />
 * </ModalDialog>
 * ```
 */
export function ModalDialog({
  open,
  onOpenChange,
  title,
  subtitle,
  children,
  footerLeft,
  footerRight,
  primaryAction,
  error,
  hideFooter = false,
  compact = false,
  className,
}: ModalDialogProps) {
  const returnFocus = useReturnFocus(open);
  const contentRef = useRef<HTMLDivElement>(null);
  const actionRef = useRef(primaryAction);
  actionRef.current = primaryAction;
  const reasonId = useId();

  useEffect(() => {
    if (!open) return;
    const id = Symbol("dialog");
    openDialogs.push(id);
    // 捕获阶段处理：焦点在搜索框、「取消」按钮上时，也只触发主按钮。
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Enter" || !(event.metaKey || event.ctrlKey)) return;
      const action = actionRef.current;
      if (!action || openDialogs[openDialogs.length - 1] !== id) return;
      event.preventDefault();
      event.stopPropagation();
      if (!event.repeat && !action.disabled && !action.busy) action.onAction();
    };
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      openDialogs.splice(openDialogs.indexOf(id), 1);
    };
  }, [open]);

  const reason =
    primaryAction?.disabled && !primaryAction.busy ? primaryAction.disabledReason : undefined;
  const showFooter = !hideFooter && Boolean(footerLeft || footerRight || primaryAction);

  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className="fixed inset-0 z-50 bg-veil backdrop-blur-[6px]" />
        <DialogPrimitive.Content
          ref={contentRef}
          onOpenAutoFocus={(event) => {
            event.preventDefault();
            contentRef.current?.focus();
          }}
          onInteractOutside={keepOpenForToast}
          onCloseAutoFocus={returnFocus}
          className={cn(
            "fc-glass-modal fixed top-1/2 left-1/2 z-50 flex max-h-[calc(100vh-48px)] max-w-[calc(100vw-32px)] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-lg border border-line-2 bg-glass-panel shadow-pop outline-none",
            compact ? "w-[460px]" : "w-[720px]",
            className,
          )}
        >
          <div className="flex shrink-0 items-start justify-between gap-3 border-b border-line px-5 pt-4 pb-[13px]">
            <div className="min-w-0">
              <DialogPrimitive.Title className="m-0 flex items-center gap-2 text-[15.5px] font-bold text-tx-1">
                {title}
              </DialogPrimitive.Title>
              {subtitle ? (
                <DialogPrimitive.Description className="mt-[3px] mb-0 text-[12px] text-tx-2">
                  {subtitle}
                </DialogPrimitive.Description>
              ) : (
                <DialogPrimitive.Description className="sr-only">
                  对话框内容
                </DialogPrimitive.Description>
              )}
            </div>
            <DialogPrimitive.Close asChild>
              <Button variant="quiet" size="iconSm" aria-label="关闭弹窗">
                <CloseIcon />
              </Button>
            </DialogPrimitive.Close>
          </div>

          <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-5 py-4">
            {children}
          </div>

          {error ? (
            <div className="max-h-[30vh] shrink-0 overflow-y-auto border-t border-line px-5 py-2.5">
              <NoticeRow
                tone="danger"
                density="compact"
                role="alert"
                action={
                  error.onRetry ? (
                    <Button size="sm" onClick={error.onRetry}>
                      重试
                    </Button>
                  ) : undefined
                }
              >
                {error.message}
              </NoticeRow>
            </div>
          ) : null}

          {showFooter ? (
            <div className="flex shrink-0 flex-wrap items-center justify-between gap-2.5 border-t border-line bg-insp/80 px-5 py-3">
              <div className="min-w-0 text-[12px] text-tx-3">
                {footerLeft}
                {reason ? (
                  <div id={reasonId} className="text-tx-2">
                    {reason}
                  </div>
                ) : null}
              </div>
              <div className="ml-auto flex items-center gap-2">
                {footerRight}
                {primaryAction ? (
                  <Button
                    variant={primaryAction.tone ?? "primary"}
                    data-dialog-primary=""
                    data-testid={primaryAction.testId}
                    busy={primaryAction.busy}
                    busyLabel={primaryAction.busyLabel}
                    disabled={primaryAction.disabled}
                    aria-describedby={reason ? reasonId : undefined}
                    onClick={() => actionRef.current?.onAction()}
                  >
                    {primaryAction.label}
                  </Button>
                ) : null}
              </div>
            </div>
          ) : null}
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
