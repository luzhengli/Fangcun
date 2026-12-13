import * as DropdownMenuPrimitive from "@radix-ui/react-dropdown-menu";
import { AgentIcon, CheckIcon, ChevronDownIcon } from "../Icons";
import { cn } from "./cn";

export interface AgentOption {
  id: string;
  name: string;
  desc: string;
}

export interface AgentDropdownProps {
  value: string;
  options: AgentOption[];
  onChange: (id: string) => void;
  align?: "start" | "end";
  triggerId?: string;
  className?: string;
}

/** 紧凑折叠 Agent 下拉选择器（28px 统一顶栏基准，磨砂玻璃浮层）。 */
export function AgentDropdown({
  value,
  options,
  onChange,
  align = "start",
  triggerId,
  className,
}: AgentDropdownProps) {
  const current = options.find((o) => o.id === value) ?? options[0];

  return (
    <DropdownMenuPrimitive.Root>
      <DropdownMenuPrimitive.Trigger asChild>
        <button
          id={triggerId}
          type="button"
          title="切换查看的 Agent 应用"
          className={cn(
            "inline-flex h-[28px] w-[140px] items-center justify-between gap-1.5 whitespace-nowrap rounded-sm border border-line-2 bg-raised px-2.5 text-[12px] font-medium text-tx-1 shadow-1 transition-colors duration-fast ease-out-quart hover:bg-fill-1",
            className,
          )}
        >
          <span className="inline-flex min-w-0 items-center gap-1.5">
            {current ? <AgentIcon tool={current.id} /> : null}
            <span className="truncate">{current?.name ?? value}</span>
          </span>
          <ChevronDownIcon className="shrink-0 text-tx-3" />
        </button>
      </DropdownMenuPrimitive.Trigger>
      <DropdownMenuPrimitive.Portal>
        <DropdownMenuPrimitive.Content
          align={align}
          sideOffset={5}
          collisionPadding={12}
          className="fc-glass-float z-50 flex min-w-[238px] flex-col gap-px rounded-md border border-line-2 bg-glass-raised p-1 shadow-glass-float outline-none"
        >
          {options.map((opt) => {
            const selected = opt.id === value;
            return (
              <DropdownMenuPrimitive.Item
                key={opt.id}
                onSelect={() => onChange(opt.id)}
                className={cn(
                  "flex w-full cursor-pointer items-center gap-2 rounded-sm px-[9px] py-[7px] text-left text-[12.5px] outline-none transition-colors duration-fast ease-out-quart",
                  selected
                    ? "bg-accent-weak font-semibold text-accent"
                    : "text-tx-1 hover:bg-fill-1 focus:bg-fill-1",
                )}
              >
                <AgentIcon tool={opt.id} />
                <span className="flex min-w-0 flex-1 flex-col gap-px">
                  <span>{opt.name}</span>
                  <span className="text-[11px] font-normal text-tx-3">{opt.desc}</span>
                </span>
                {selected ? (
                  <span className="ml-auto shrink-0 text-accent">
                    <CheckIcon />
                  </span>
                ) : null}
              </DropdownMenuPrimitive.Item>
            );
          })}
        </DropdownMenuPrimitive.Content>
      </DropdownMenuPrimitive.Portal>
    </DropdownMenuPrimitive.Root>
  );
}
