import * as SwitchPrimitive from "@radix-ui/react-switch";
import type { ComponentPropsWithoutRef } from "react";
import { cn } from "./cn";

export interface SwitchProps extends ComponentPropsWithoutRef<typeof SwitchPrimitive.Root> {
  draftState?: "on" | "off";
}

export function Switch({ className, draftState, ...props }: SwitchProps) {
  return (
    <SwitchPrimitive.Root
      className={cn(
        "relative inline-flex h-[18px] w-[32px] shrink-0 items-center rounded-full border-0 bg-fill-3 p-[2px] transition-colors duration-fast ease-out-quart data-[state=checked]:bg-accent disabled:opacity-40",
        draftState === "off" && "ring-2 ring-warn-dot",
        draftState === "on" && "ring-2 ring-accent",
        className,
      )}
      {...props}
    >
      <SwitchPrimitive.Thumb
        className={cn(
          "block h-[14px] w-[14px] rounded-full shadow-switch transition-transform duration-fast ease-out-quart data-[state=checked]:translate-x-[14px] data-[state=checked]:bg-on-accent data-[state=unchecked]:translate-x-0 data-[state=unchecked]:bg-raised dark:data-[state=unchecked]:bg-tx-1",
        )}
      />
    </SwitchPrimitive.Root>
  );
}
