import { useEffect, useRef } from "react";
import { CloseIcon, SearchIcon } from "../Icons";
import { cn } from "./cn";

export interface SearchInputProps {
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  ariaLabel?: string;
  className?: string;
  onEnter?: () => void;
  autoFocus?: boolean;
  /** 聚焦时横向平滑微展（用于独立工具栏，不挤压固定邻接控件）。 */
  expandOnFocus?: boolean;
}

/**
 * 全站统一紧凑搜索框（28px 高度，macOS 工具栏密度）：
 * - 精炼紧凑尺寸（184×28px 默认）、1px 细边框、石青绿聚焦环、12.5px 放大镜图标与轻盈清空按钮；
 * - 按 `Esc` 时若非空则清空并阻止冒泡，否则失焦。
 */
export function SearchInput({
  value,
  onChange,
  placeholder = "搜索…",
  ariaLabel,
  className,
  onEnter,
  autoFocus = false,
  expandOnFocus = false,
}: SearchInputProps) {
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!autoFocus) return;
    const frame = requestAnimationFrame(() => {
      inputRef.current?.focus();
    });
    return () => cancelAnimationFrame(frame);
  }, [autoFocus]);

  return (
    <div
      data-unified-search=""
      className={cn(
        "group relative inline-flex h-[28px] w-[184px] max-w-full items-center rounded-sm border border-line-2 bg-sunken/70 transition-[width,background-color,border-color,box-shadow] duration-fast ease-out-quart",
        "hover:border-tx-4 focus-within:border-accent focus-within:bg-win focus-within:ring-2 focus-within:ring-accent-line",
        expandOnFocus && "focus-within:w-[224px]",
        className,
      )}
    >
      <SearchIcon
        size="sm"
        className="pointer-events-none absolute left-2 h-[12.5px] w-[12.5px] text-tx-3 transition-colors duration-fast ease-out-quart group-focus-within:text-accent"
      />
      <input
        ref={inputRef}
        type="text"
        value={value}
        aria-label={ariaLabel ?? placeholder}
        placeholder={placeholder}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            if (value) {
              e.stopPropagation();
              onChange("");
            } else {
              inputRef.current?.blur();
            }
          } else if (e.key === "Enter" && onEnter) {
            e.preventDefault();
            onEnter();
          }
        }}
        className={cn(
          "h-full w-full min-w-0 border-0 bg-transparent pl-[26px] text-[12px] leading-none text-tx-1 outline-none placeholder:text-tx-4",
          value.length > 0 ? "pr-[24px]" : "pr-2",
        )}
      />
      {value.length > 0 ? (
        <button
          type="button"
          aria-label="清空搜索"
          onClick={() => {
            onChange("");
            inputRef.current?.focus();
          }}
          className="absolute right-1 inline-flex h-[18px] w-[18px] shrink-0 items-center justify-center rounded-full border-0 bg-transparent p-0 text-tx-3 transition-colors duration-fast ease-out-quart hover:bg-fill-2 hover:text-tx-1"
        >
          <CloseIcon size="sm" className="h-[11px] w-[11px]" />
        </button>
      ) : null}
    </div>
  );
}
