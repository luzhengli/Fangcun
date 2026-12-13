import * as DialogPrimitive from "@radix-ui/react-dialog";
import { type ReactNode, useEffect, useRef } from "react";
import { CloseIcon } from "../Icons";
import { Button } from "./Button";
import { cn } from "./cn";

export interface ModalDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: ReactNode;
  subtitle?: ReactNode;
  children: ReactNode;
  footerLeft?: ReactNode;
  footerRight?: ReactNode;
  hideFooter?: boolean;
  compact?: boolean;
  className?: string;
}

/**
 * 居中浮现弹层：
 * - 决策确认弹层默认 720px 宽，粘底操作栏；
 * - 设置浮现页与轻量确认使用 `compact`（460px 宽），悬浮于当前页面之上，不跳转路由；
 * - 记录打开前的焦点元素并在关闭后稳妥恢复。
 */
export function ModalDialog({
  open,
  onOpenChange,
  title,
  subtitle,
  children,
  footerLeft,
  footerRight,
  hideFooter = false,
  compact = false,
  className,
}: ModalDialogProps) {
  const previousFocusRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (open) {
      const active = document.activeElement;
      if (active instanceof HTMLElement) {
        previousFocusRef.current = active;
      }
    }
  }, [open]);

  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className="fixed inset-0 z-50 bg-veil backdrop-blur-[6px]" />
        <DialogPrimitive.Content
          onCloseAutoFocus={(event) => {
            const target = previousFocusRef.current;
            if (target?.isConnected) {
              event.preventDefault();
              target.focus();
            }
          }}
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

          {!hideFooter && (footerLeft || footerRight) ? (
            <div className="flex shrink-0 flex-wrap items-center justify-between gap-2.5 border-t border-line bg-insp/80 px-5 py-3">
              <div className="text-[12px] text-tx-3">{footerLeft}</div>
              <div className="flex items-center gap-2">{footerRight}</div>
            </div>
          ) : null}
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
