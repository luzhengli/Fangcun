import * as TabsPrimitive from "@radix-ui/react-tabs";
import type { ComponentPropsWithoutRef, ReactNode } from "react";
import { cn } from "./cn";

export const Tabs = TabsPrimitive.Root;

/** 轻量无脚本下划线页签栏（零布局测量，切换即刻响应）。 */
export function UnderlineTabsList({
  className,
  ...props
}: ComponentPropsWithoutRef<typeof TabsPrimitive.List>) {
  return (
    <TabsPrimitive.List
      className={cn("inline-flex items-center gap-[18px]", className)}
      {...props}
    />
  );
}

export function UnderlineTabTrigger({
  className,
  ...props
}: ComponentPropsWithoutRef<typeof TabsPrimitive.Trigger>) {
  return (
    <TabsPrimitive.Trigger
      className={cn(
        "relative inline-flex items-center gap-[5px] whitespace-nowrap border-0 bg-transparent px-0.5 py-1.5 text-[13px] font-medium text-tx-3 transition-colors duration-fast ease-out-quart hover:text-tx-1 data-[state=active]:font-semibold data-[state=active]:text-tx-1 after:pointer-events-none after:absolute after:right-0 after:bottom-0 after:left-0 after:h-[2px] after:rounded-[2px] after:bg-accent after:opacity-0 data-[state=active]:after:opacity-100",
        className,
      )}
      {...props}
    />
  );
}

export function TabsContent({
  className,
  ...props
}: ComponentPropsWithoutRef<typeof TabsPrimitive.Content>) {
  return <TabsPrimitive.Content className={cn("outline-none", className)} {...props} />;
}

export interface SegmentedFilterOption<T extends string = string> {
  value: T;
  label: ReactNode;
  count?: ReactNode;
  testId?: string;
  title?: string;
}

export interface SegmentedFilterProps<T extends string = string> {
  ariaLabel: string;
  value: T;
  options: ReadonlyArray<SegmentedFilterOption<T>>;
  onChange: (value: T) => void;
  className?: string;
}

/** 轻量分段筛选胶囊（纯 CSS 即时切换，零布局测量延迟）。 */
export function SegmentedFilter<T extends string = string>({
  ariaLabel,
  value,
  options,
  onChange,
  className,
}: SegmentedFilterProps<T>) {
  return (
    <fieldset
      aria-label={ariaLabel}
      className={cn("m-0 inline-flex items-center gap-0.5 border-0 p-0", className)}
    >
      {options.map((opt) => {
        const active = opt.value === value;
        return (
          <button
            key={opt.value}
            type="button"
            title={opt.title}
            data-testid={opt.testId}
            aria-pressed={active}
            onClick={() => onChange(opt.value)}
            className={cn(
              "inline-flex items-center gap-1 whitespace-nowrap rounded-full border-0 px-2.5 py-[3.5px] text-[12px] transition-colors duration-fast ease-out-quart",
              active
                ? "bg-fill-2 font-semibold text-tx-1"
                : "bg-transparent font-medium text-tx-3 hover:text-tx-1",
            )}
          >
            <span>{opt.label}</span>
            {opt.count !== undefined ? (
              <span className="text-[11px] font-medium text-tx-3 tabular-nums">{opt.count}</span>
            ) : null}
          </button>
        );
      })}
    </fieldset>
  );
}
