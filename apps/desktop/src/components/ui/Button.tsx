import { Slot } from "@radix-ui/react-slot";
import { cva, type VariantProps } from "class-variance-authority";
import type { ButtonHTMLAttributes } from "react";
import { cn } from "./cn";

export const buttonVariants = cva(
  "inline-flex items-center justify-center gap-1.5 whitespace-nowrap rounded-sm font-medium transition-colors duration-fast ease-out-quart disabled:opacity-45 disabled:shadow-none",
  {
    variants: {
      variant: {
        default: "border border-line-2 bg-raised text-tx-1 shadow-1 hover:bg-fill-1",
        primary: "border border-cta bg-cta text-on-cta shadow-1 hover:bg-cta-2 hover:border-cta-2",
        danger: "border border-danger-border bg-raised text-danger hover:bg-danger-weak",
        quiet: "border border-transparent bg-transparent text-tx-2 hover:bg-fill-1 hover:text-tx-1",
        activeIcon: "border border-accent-line bg-accent-weak text-accent",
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
}

export function Button({
  className,
  variant,
  size,
  asChild = false,
  type = "button",
  ...props
}: ButtonProps) {
  const Comp = asChild ? Slot : "button";
  return (
    <Comp
      type={asChild ? undefined : type}
      className={cn(buttonVariants({ variant, size }), className)}
      {...props}
    />
  );
}
