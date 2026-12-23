import { cva, type VariantProps } from "class-variance-authority";
import type { HTMLAttributes, ReactNode } from "react";
import { AlertCircleIcon, AlertTriangleIcon, CheckCircleIcon, InfoIcon } from "../Icons";
import { cn } from "./cn";

export type SemanticTone = "ok" | "warn" | "info" | "danger" | "unk" | "muted" | "hollow";

const pillVariants = cva(
  "inline-flex items-center gap-1 rounded-full px-[7px] py-px text-[11px] font-medium whitespace-nowrap",
  {
    variants: {
      variant: {
        default: "bg-fill-1 text-tx-2",
        global: "bg-info-weak text-info",
        project: "bg-fill-2 text-tx-1",
        personal: "bg-unk-weak text-unk",
        warn: "bg-warn-weak text-warn",
        danger: "bg-danger-weak text-danger",
        ok: "bg-ok-weak text-ok",
        info: "bg-info-weak text-info",
        unk: "bg-unk-weak text-unk",
        draft: "bg-accent-weak text-accent text-[10.5px] font-semibold",
      },
    },
    defaultVariants: {
      variant: "default",
    },
  },
);

export interface PillProps
  extends HTMLAttributes<HTMLSpanElement>,
    VariantProps<typeof pillVariants> {}

export function Pill({ className, variant, ...props }: PillProps) {
  return <span className={cn(pillVariants({ variant }), className)} {...props} />;
}

const DOT_TONE_CLASS: Record<SemanticTone, string> = {
  ok: "bg-ok-dot",
  warn: "bg-warn-dot",
  info: "bg-info-dot",
  danger: "bg-danger-dot",
  unk: "bg-unk-dot",
  muted: "bg-muted-dot",
  hollow: "bg-transparent border-[1.5px] border-muted-dot",
};

/**
 * 状态圆点。旁边没有状态文字时传 `label`，读屏和悬停能读到状态名；有文字时不传。
 */
export function StatusDot({
  tone = "muted",
  label,
  className,
}: {
  tone?: SemanticTone;
  label?: string;
  className?: string;
}) {
  return (
    <span
      {...(label ? { role: "img", "aria-label": label, title: label } : { "aria-hidden": true })}
      className={cn(
        "inline-block h-[7px] w-[7px] shrink-0 rounded-full",
        DOT_TONE_CLASS[tone],
        className,
      )}
    />
  );
}

const OP_TAG_CLASS = {
  mod: "bg-info-weak text-info",
  add: "bg-ok-weak text-ok",
  del: "bg-danger-weak text-danger",
} as const;

export function OpTag({
  op,
  children,
  className,
}: {
  op: "mod" | "add" | "del";
  children: ReactNode;
  className?: string;
}) {
  return (
    <span
      className={cn(
        "shrink-0 rounded-[4px] px-[5px] font-mono text-[11px] font-semibold",
        OP_TAG_CLASS[op],
        className,
      )}
    >
      {children}
    </span>
  );
}

export function Kbd({
  children,
  className,
  onAccent = false,
}: {
  children: ReactNode;
  className?: string;
  onAccent?: boolean;
}) {
  return (
    <kbd
      className={cn(
        "rounded-[4px] border px-1 py-px font-mono text-[10.5px]",
        onAccent
          ? "border-on-cta-border bg-on-cta-muted text-on-cta"
          : "border-line bg-fill-1 text-tx-3",
        className,
      )}
    >
      {children}
    </kbd>
  );
}

export type NoticeTone = "info" | "warn" | "danger" | "ok";

const NOTICE_STYLES: Record<
  NoticeTone,
  {
    surface: string;
    badge: string;
    iconText: string;
  }
> = {
  info: {
    surface: "border-info-border/75 bg-info-weak/55 dark:bg-info-weak/45",
    badge: "bg-info-weak text-info ring-1 ring-inset ring-info-border/60",
    iconText: "text-info",
  },
  warn: {
    surface: "border-warn-border/75 bg-warn-weak/55 dark:bg-warn-weak/45",
    badge: "bg-warn-weak text-warn ring-1 ring-inset ring-warn-border/60",
    iconText: "text-warn",
  },
  danger: {
    surface: "border-danger-border/75 bg-danger-weak/55 dark:bg-danger-weak/45",
    badge: "bg-danger-weak text-danger ring-1 ring-inset ring-danger-border/60",
    iconText: "text-danger",
  },
  ok: {
    surface: "border-ok-border/75 bg-ok-weak/55 dark:bg-ok-weak/45",
    badge: "bg-ok-weak text-ok ring-1 ring-inset ring-ok-border/60",
    iconText: "text-ok",
  },
};

function NoticeIcon({ tone, className }: { tone: NoticeTone; className?: string }) {
  if (tone === "warn") return <AlertTriangleIcon className={className} />;
  if (tone === "danger") return <AlertCircleIcon className={className} />;
  if (tone === "ok") return <CheckCircleIcon className={className} />;
  return <InfoIcon className={className} />;
}

export interface NoticeRowProps {
  tone?: NoticeTone;
  density?: "default" | "compact";
  children: ReactNode;
  action?: ReactNode;
  className?: string;
  role?: "alert" | "status";
}

/**
 * 墨格 2.0 统一提示卡（Callout / NoticeRow）：
 * - 摒弃生硬的 3px 左侧彩条 + 冗余双色圆点，改用全周 1px 语义细描边 + 轻透语义底面 + 顶部对齐单色语义图标徽章；
 * - `density="default"` 匹配外层卡片 `rounded-md`（10px）；`density="compact"` 采用 `rounded-sm`（6px）同心嵌套于浮层 Dock 等紧凑容器。
 */
export function NoticeRow({
  tone = "info",
  density = "default",
  children,
  action,
  className,
  role,
}: NoticeRowProps) {
  const style = NOTICE_STYLES[tone];
  const compact = density === "compact";

  return (
    <div
      role={role}
      data-notice-tone={tone}
      data-notice-density={density}
      className={cn(
        "flex flex-wrap items-start border text-tx-1 transition-colors duration-fast ease-out-quart",
        compact
          ? "gap-2 rounded-sm px-2.5 py-[7px] text-[12px]"
          : "gap-2.5 rounded-md px-3 py-2.5 text-[12.5px]",
        style.surface,
        className,
      )}
    >
      {compact ? (
        <span
          aria-hidden="true"
          className={cn(
            "mt-[2px] inline-flex shrink-0 items-center justify-center",
            style.iconText,
          )}
        >
          <NoticeIcon tone={tone} className="h-3.5 w-3.5" />
        </span>
      ) : (
        <span
          aria-hidden="true"
          className={cn(
            "mt-px inline-flex h-5 w-5 shrink-0 items-center justify-center rounded-[5px]",
            style.badge,
          )}
        >
          <NoticeIcon tone={tone} className="h-3.5 w-3.5" />
        </span>
      )}
      <div
        className={cn(
          "flex-1",
          compact ? "min-w-[180px] leading-[1.45]" : "min-w-[200px] leading-[1.5]",
        )}
      >
        {children}
      </div>
      {action ? <div className="shrink-0 self-center">{action}</div> : null}
    </div>
  );
}

export const Callout = NoticeRow;
