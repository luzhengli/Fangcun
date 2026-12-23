import { Slot } from "@radix-ui/react-slot";
import { cva, type VariantProps } from "class-variance-authority";
import type { ButtonHTMLAttributes, ReactNode } from "react";
import { cn } from "./cn";

export const buttonVariants = cva(
  "inline-flex items-center justify-center gap-1.5 whitespace-nowrap rounded-sm font-medium transition-colors duration-fast ease-out-quart disabled:opacity-45 disabled:shadow-none",
  {
    variants: {
      variant: {
        default:
          "border border-line-2 bg-raised text-tx-1 shadow-1 hover:bg-fill-1 active:bg-fill-2",
        primary:
          "border border-cta bg-cta text-on-cta shadow-1 hover:bg-cta-2 hover:border-cta-2 active:bg-cta-2",
        danger:
          "border border-danger-border bg-raised text-danger hover:bg-danger-weak active:bg-fill-2",
        quiet:
          "border border-transparent bg-transparent text-tx-2 hover:bg-fill-1 hover:text-tx-1 active:bg-fill-2",
        activeIcon: "border border-accent-line bg-accent-weak text-accent active:bg-fill-2",
      },
      size: {
        default: "h-[28px] px-[11px] text-[12.5px]",
        sm: "h-[26px] px-[9px] text-[12px]",
        icon: "h-[28px] w-[28px] p-0",
        iconSm: "h-[26px] w-[26px] p-0",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  },
);

export interface ButtonProps
  extends ButtonHTMLAttributes<HTMLButtonElement>,
    VariantProps<typeof buttonVariants> {
  asChild?: boolean;
  busy?: boolean;
  busyLabel?: ReactNode;
}

/**
 * 全站按钮。处理中传 `busy` 和进行时文字：
 * `<Button busy={saving} busyLabel="写入中…">写入</Button>`，
 * 此时禁用、标 `aria-busy`、内容换成 `busyLabel`（缺省「处理中…」）。
 * 图标按钮放不下文字，不传 `busy`；`asChild` 时不支持 `busy`。
 */
export function Button({
  className,
  variant,
  size,
  asChild = false,
  type = "button",
  busy = false,
  busyLabel = "处理中…",
  disabled,
  children,
  ...props
}: ButtonProps) {
  const Comp = asChild ? Slot : "button";
  return (
    <Comp
      type={asChild ? undefined : type}
      className={cn(buttonVariants({ variant, size }), className)}
      disabled={disabled || busy}
      aria-busy={busy || undefined}
      {...props}
    >
      {busy && !asChild ? busyLabel : children}
    </Comp>
  );
}
