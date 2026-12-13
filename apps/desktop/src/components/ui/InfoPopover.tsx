import * as PopoverPrimitive from "@radix-ui/react-popover";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { InfoIcon } from "../Icons";
import { cn } from "./cn";

export interface InfoPopoverProps {
  label?: string;
  children: ReactNode;
  className?: string;
  side?: "top" | "bottom" | "left" | "right";
  align?: "start" | "center" | "end";
}

/**
 * 全站统一圆形 ⓘ 浮现说明气泡：
 * - 悬停预览 + 点击固定阅读（不会因 mouseenter 后紧接 click 闪烁关闭）；
 * - Radix 视口防裁切碰撞定位（collisionPadding=12）；
 * - 高对比深色气泡面，支持结构化快捷键与简明段落。
 */
export function InfoPopover({
  label = "查看补充说明",
  children,
  className,
  side = "bottom",
  align = "start",
}: InfoPopoverProps) {
  const [open, setOpen] = useState(false);
  const [pinned, setPinned] = useState(false);
  const closeTimer = useRef<number | undefined>(undefined);

  const clearTimer = () => {
    if (closeTimer.current !== undefined) {
      window.clearTimeout(closeTimer.current);
      closeTimer.current = undefined;
    }
  };

  useEffect(
    () => () => {
      if (closeTimer.current !== undefined) {
        window.clearTimeout(closeTimer.current);
        closeTimer.current = undefined;
      }
    },
    [],
  );

  const scheduleHoverClose = () => {
    clearTimer();
    closeTimer.current = window.setTimeout(() => {
      if (!pinned) setOpen(false);
    }, 120);
  };

  return (
    <PopoverPrimitive.Root
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (!next) setPinned(false);
      }}
    >
      <PopoverPrimitive.Trigger asChild>
        <button
          type="button"
          aria-label={label}
          aria-expanded={open}
          onMouseEnter={() => {
            clearTimer();
            if (!pinned) setOpen(true);
          }}
          onMouseLeave={scheduleHoverClose}
          onFocus={() => {
            clearTimer();
            if (!pinned) setOpen(true);
          }}
          onClick={(e) => {
            e.stopPropagation();
            e.preventDefault();
            clearTimer();
            if (pinned && open) {
              setPinned(false);
              setOpen(false);
            } else {
              setPinned(true);
              setOpen(true);
            }
          }}
          className={cn(
            "inline-flex h-[17px] w-[17px] shrink-0 items-center justify-center rounded-full border-0 bg-transparent p-0 align-middle text-tx-3 transition-colors duration-fast ease-out-quart hover:bg-fill-2 hover:text-tx-1 focus-visible:bg-fill-2 focus-visible:text-tx-1 aria-expanded:bg-fill-2 aria-expanded:text-tx-1",
            className,
          )}
        >
          <InfoIcon />
        </button>
      </PopoverPrimitive.Trigger>
      <PopoverPrimitive.Portal>
        <PopoverPrimitive.Content
          side={side}
          align={align}
          sideOffset={7}
          collisionPadding={12}
          onMouseEnter={clearTimer}
          onMouseLeave={scheduleHoverClose}
          onOpenAutoFocus={(e) => e.preventDefault()}
          className="fc-glass-float z-[90] flex min-w-[180px] max-w-[310px] flex-col gap-[5px] rounded-[10px] border border-pop-border bg-glass-pop px-3 py-[9px] text-[12px] leading-[1.5] text-pop-tx shadow-glass-float outline-none"
        >
          {children}
        </PopoverPrimitive.Content>
      </PopoverPrimitive.Portal>
    </PopoverPrimitive.Root>
  );
}

export function PopRow({ shortcut, desc }: { shortcut: string; desc: string }) {
  return (
    <div className="flex items-baseline gap-2">
      <span className="min-w-[34px] shrink-0 font-mono text-[11px] font-semibold text-pop-key">
        {shortcut}
      </span>
      <span className="text-pop-tx">{desc}</span>
    </div>
  );
}

export function PopMuted({ children }: { children: ReactNode }) {
  return <div className="text-[11.5px] text-pop-sub">{children}</div>;
}

export function PopCode({ children }: { children: ReactNode }) {
  return (
    <div className="break-all rounded-[5px] bg-pop-code-bg px-1.5 py-[3px] font-mono text-[11px] text-pop-code-tx">
      {children}
    </div>
  );
}
