import { Pill, StatusDot } from "@/components/ui/Badge";
import { cn } from "@/components/ui/cn";
import { InfoPopover } from "@/components/ui/InfoPopover";
import type { ToolId } from "@/ipc/types";
import { fmtK } from "@/lib/format";
import type { useListKeys } from "@/lib/useListKeys";
import { ItemActionButtons } from "./ItemActions";
import {
  describeItemState,
  type ItemAction,
  type ProjectItem,
  statusToneTextClass,
} from "./itemModel";

/** 谁加载，按内核给两份的状态说。内核没分两行给时按工具的规则说。 */
function loadingNote(item: ProjectItem, tool: ToolId): string {
  if (item.peerId) {
    if (item.state === "overridden") return "全局那一份生效，本项目这一份不加载";
    if (item.peerOverridden) return "本项目这一份生效，全局那一份不加载";
    return "两份都会加载";
  }
  if (tool === "antigravity") return "本项目这一份生效，全局那一份不加载";
  if (tool === "codex") return "两份都会加载";
  return "全局那一份生效，本项目这一份不加载";
}

/** 同名两份合成的卡片：统一 1px 语义细描边 + 微染底面，没有行内开关。 */
export function ConflictCard({
  item,
  tool,
  selected,
  readOnly,
  actions,
  rowProps,
  onOpen,
  onOpenItem,
}: {
  item: ProjectItem;
  tool: ToolId;
  selected: boolean;
  readOnly: boolean;
  actions: ItemAction[];
  rowProps: ReturnType<ReturnType<typeof useListKeys>["rowProps"]>;
  onOpen: () => void;
  onOpenItem: (itemId: string) => void;
}) {
  const isAgy = tool === "antigravity";
  const state = describeItemState(item, tool);

  return (
    <div
      data-conflict-card={item.id}
      {...rowProps}
      className={cn(
        "my-1.5 overflow-hidden rounded-md border transition-[border-color,box-shadow] duration-fast ease-out-quart",
        "[&:active:not(:has(button:active))]:bg-fill-2",
        isAgy
          ? "border-ok-border/80 bg-ok-weak/30 dark:bg-ok-weak/25"
          : "border-warn-border/80 bg-warn-weak/30 dark:bg-warn-weak/25",
        selected && "bg-fill-1 dark:bg-fill-1",
      )}
    >
      <div className="fc-ctx-grid px-2.5 py-[9px]">
        <button
          type="button"
          tabIndex={-1}
          onClick={onOpen}
          className="flex w-full min-w-0 flex-col gap-px border-0 bg-transparent p-0 text-left"
        >
          <span className="flex flex-wrap items-center gap-1.5">
            <span className="font-semibold text-tx-1">{item.name}</span>
            <span className="font-mono text-[11px] text-tx-3">
              {item.version} / {item.conflictGlobalVersion}
            </span>
          </span>
          <span className="truncate text-[11.5px] text-tx-3" title={item.source ?? item.location}>
            {item.source ?? item.location}
          </span>
        </button>

        <span>
          <Pill variant="project">同名双份</Pill>
        </span>

        <span
          className={cn(
            "inline-flex min-w-0 items-center gap-1.5 text-[12px]",
            statusToneTextClass(state.tone),
          )}
        >
          <StatusDot tone={state.tone} />
          <span className="truncate" title={state.text}>
            {state.text}
          </span>
          {tool === "claude-code" && item.kind === "skill" ? (
            <InfoPopover label="为什么这里不能直接开关">
              <div>
                在 Claude Code
                中直接停用同名技能会把全局与项目两份一并关掉，因此这里不提供直接开关；请点「解决冲突」选择处理方案。
              </div>
            </InfoPopover>
          ) : null}
        </span>

        <span className="text-right font-mono text-[12px] text-tx-2">
          {item.resident === null ? "大小未知" : fmtK(item.resident)}
        </span>

        <span className="flex flex-wrap items-center justify-end gap-1.5">
          <ItemActionButtons actions={actions} readOnly={readOnly} onOpenItem={onOpenItem} />
        </span>
      </div>

      <div className="flex flex-wrap items-center gap-3 border-t border-line bg-insp/65 px-3 py-1.5 text-[11.5px] text-tx-2">
        <span className="inline-flex items-center gap-1">
          <Pill variant="global">全局</Pill> {item.conflictGlobalVersion}
        </span>
        <span>·</span>
        <span className="inline-flex items-center gap-1">
          <Pill variant="project">本项目</Pill> {item.version}
        </span>
        <span className="text-tx-3">{loadingNote(item, tool)}</span>
      </div>
    </div>
  );
}
