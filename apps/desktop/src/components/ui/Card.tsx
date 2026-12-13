import type { HTMLAttributes, ReactNode } from "react";
import { OpTag } from "./Badge";
import { cn } from "./cn";

export function CardBox({ className, ...props }: HTMLAttributes<HTMLDivElement>) {
  return (
    <div
      className={cn(
        "flex flex-col gap-[9px] rounded-md border border-line bg-insp px-[15px] py-[13px]",
        className,
      )}
      {...props}
    />
  );
}

export function ChoiceCard({
  as = "label",
  radioName,
  selected,
  disabled,
  onClick,
  children,
  className,
}: {
  as?: "label" | "button";
  radioName?: string;
  selected?: boolean;
  disabled?: boolean;
  onClick?: () => void;
  children: ReactNode;
  className?: string;
}) {
  const styles = cn(
    "flex w-full items-start gap-2.5 rounded-sm border px-3 py-2.5 text-left transition-colors duration-fast ease-out-quart",
    disabled
      ? "cursor-not-allowed border-line-2 bg-sunken opacity-50"
      : selected
        ? "cursor-pointer border-accent bg-accent-weak"
        : "cursor-pointer border-line-2 bg-raised hover:border-line-2 hover:bg-fill-1",
    className,
  );
  if (as === "button") {
    return (
      <button type="button" disabled={disabled} onClick={onClick} className={styles}>
        {children}
      </button>
    );
  }
  return (
    <label className={styles}>
      <input
        type="radio"
        name={radioName}
        checked={Boolean(selected)}
        disabled={disabled}
        onChange={() => {
          if (!disabled) onClick?.();
        }}
        className="mt-[3px]"
      />
      {children}
    </label>
  );
}

export interface DiffEntry {
  kind: "hunk" | "add" | "del" | "ctx";
  text: string;
}

export function DiffBox({ lines, className }: { lines: DiffEntry[]; className?: string }) {
  const seen = new Map<string, number>();
  const keyed = lines.map((line) => {
    const base = `${line.kind}:${line.text}`;
    const count = (seen.get(base) ?? 0) + 1;
    seen.set(base, count);
    return { line, key: `${base}#${count}` };
  });
  return (
    <div
      className={cn(
        "overflow-x-auto rounded-sm border border-line bg-code py-[7px] font-mono text-[12px]",
        className,
      )}
    >
      {keyed.map(({ line, key }) => (
        <div
          key={key}
          className={cn(
            "px-3 py-px whitespace-pre",
            line.kind === "add" && "bg-add text-add-tx",
            line.kind === "del" && "bg-del text-del-tx",
            line.kind === "hunk" && "text-tx-3",
            line.kind === "ctx" && "text-tx-1",
          )}
        >
          {line.text}
        </div>
      ))}
    </div>
  );
}

export function FileChangeLine({
  op,
  opLabel,
  path,
  detail,
}: {
  op: "mod" | "add" | "del";
  opLabel?: string;
  path: string;
  detail?: string;
}) {
  const label = opLabel ?? (op === "add" ? "新增" : op === "del" ? "移除" : "修改");
  return (
    <div className="flex items-baseline gap-2 text-[12px]">
      <OpTag op={op}>{label}</OpTag>
      <code className="break-all font-mono text-[12px] text-tx-1">{path}</code>
      {detail ? <span className="text-tx-2">{detail}</span> : null}
    </div>
  );
}

export function SettingRow({
  title,
  desc,
  control,
  last = false,
}: {
  title: ReactNode;
  desc?: ReactNode;
  control: ReactNode;
  last?: boolean;
}) {
  return (
    <div
      className={cn(
        "flex items-center justify-between gap-3 py-[9px] first:pt-0",
        last ? "border-b-0 pb-0" : "border-b border-line",
      )}
    >
      <div className="min-w-0">
        <div className="flex items-center gap-1.5 text-[13px] font-semibold text-tx-1">{title}</div>
        {desc ? <div className="mt-px text-[12px] text-tx-3">{desc}</div> : null}
      </div>
      <div className="shrink-0">{control}</div>
    </div>
  );
}
