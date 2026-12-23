import type { KeyboardEvent, MouseEvent } from "react";

const CONTROL_SELECTOR =
  'button, a[href], input, select, textarea, label, summary, [role="switch"], [role="button"], [role="checkbox"], [role="menuitem"]';

/** 事件是否落在行本身的空白或文字上：行内控件和从行里弹出去的浮层都不算。 */
function onControl(row: Element, target: EventTarget): boolean {
  if (!(target instanceof Element) || !row.contains(target)) return true;
  const control = target.closest(CONTROL_SELECTOR);
  return control !== null && control !== row && row.contains(control);
}

function moveFocus(row: HTMLElement, step: 1 | -1) {
  const list = row.closest("[data-list]");
  if (!list) return;
  const rows = [...list.querySelectorAll<HTMLElement>("[data-list-row]")];
  rows[rows.indexOf(row) + step]?.focus();
}

/**
 * 列表键盘与整行点击（7.9）：`↑↓` 移动、`↩` 打开，整行可点，行内按钮和开关不触发整行。
 *
 * ```tsx
 * const list = useListKeys();
 * <div {...list.listProps}>
 *   {items.map((it) => (
 *     <div key={it.id} {...list.rowProps(() => open(it))}>…</div>
 *   ))}
 * </div>
 * ```
 *
 * 选中行的底色（`bg-fill-1`）由调用方按自己的选中状态加。
 */
export function useListKeys() {
  return {
    listProps: { "data-list": "" },
    rowProps: (onOpen: () => void) => ({
      "data-list-row": "",
      tabIndex: 0,
      onClick: (event: MouseEvent<HTMLElement>) => {
        if (!onControl(event.currentTarget, event.target)) onOpen();
      },
      onKeyDown: (event: KeyboardEvent<HTMLElement>) => {
        const row = event.currentTarget;
        const target = event.target as Element;
        if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return;
        if (!row.contains(target)) return;
        if (event.key === "ArrowDown" || event.key === "ArrowUp") {
          if (target.matches("input, select, textarea")) return;
          event.preventDefault();
          moveFocus(row, event.key === "ArrowDown" ? 1 : -1);
        } else if (event.key === "Enter" && target === row && row.tagName !== "BUTTON") {
          event.preventDefault();
          onOpen();
        }
      },
    }),
  };
}
