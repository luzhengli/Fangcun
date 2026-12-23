import * as DialogPrimitive from "@radix-ui/react-dialog";
import { type ReactNode, useEffect, useRef } from "react";
import { CloseIcon } from "../Icons";
import { Button } from "./Button";
import { cn } from "./cn";
import { keepOpenForToast } from "./Dialog";

export interface SheetProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  eyebrow?: ReactNode;
  title: ReactNode;
  children: ReactNode;
  className?: string;
}

/** 440px 按需右侧滑出详情抽屉（窄屏下自动覆盖主区，关闭后归还焦点）。 */
export function Sheet({ open, onOpenChange, eyebrow, title, children, className }: SheetProps) {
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
        <DialogPrimitive.Overlay className="fixed inset-0 z-40 bg-veil-soft backdrop-blur-[4px]" />
        <DialogPrimitive.Content
          onInteractOutside={keepOpenForToast}
          onCloseAutoFocus={(event) => {
            const target = previousFocusRef.current;
            if (target?.isConnected) {
              event.preventDefault();
              target.focus();
            }
          }}
          className={cn(
            "fc-glass-modal fixed top-0 right-0 bottom-0 z-40 flex w-[440px] max-w-[100vw] flex-col border-l border-line-2 bg-glass-panel shadow-pop outline-none",
            className,
          )}
        >
          <div className="flex shrink-0 items-start justify-between gap-3 border-b border-line px-[18px] pt-[15px] pb-3">
            <div className="min-w-0">
              {eyebrow ? <div className="mb-1 flex items-center gap-1.5">{eyebrow}</div> : null}
              <DialogPrimitive.Title className="m-0 text-[15.5px] font-bold text-tx-1 break-words">
                {title}
              </DialogPrimitive.Title>
              <DialogPrimitive.Description className="sr-only">
                资产或只读项详情
              </DialogPrimitive.Description>
            </div>
            <DialogPrimitive.Close asChild>
              <Button variant="quiet" size="iconSm" aria-label="关闭详情">
                <CloseIcon />
              </Button>
            </DialogPrimitive.Close>
          </div>

          <div className="flex flex-1 flex-col gap-3 overflow-y-auto px-[18px] pt-3.5 pb-6">
            {children}
          </div>
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
