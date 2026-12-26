import { ChevronRightIcon } from "@/components/Icons";
import { Pill, StatusDot } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { cn } from "@/components/ui/cn";
import { InfoPopover } from "@/components/ui/InfoPopover";
import { Switch } from "@/components/ui/Switch";
import { useReadOnlyReason } from "@/ipc/queries";
import type { ToolId } from "@/ipc/types";
import { fmtK } from "@/lib/format";
import type { useListKeys } from "@/lib/useListKeys";
import { draftToggleFor, type ProjectDraft } from "@/state/drafts";
import { ItemActionButtons } from "./ItemActions";
import {
  describeItemState,
  hasProblemAction,
  type ItemAction,
  type ProjectItem,
  READ_ONLY_REASON,
  secretBlockNote,
  statusToneTextClass,
} from "./itemModel";

function ScopeBadge({ scope }: { scope: ProjectItem["scope"] }) {
  if (scope === "global") return <Pill variant="global">全局</Pill>;
  if (scope === "personal") return <Pill variant="personal">个人</Pill>;
  return <Pill variant="project">本项目</Pill>;
}

export function ItemRow({
  item,
  tool,
  draft,
  selected,
  readOnly,
  actions,
  rowProps,
  onOpen,
  onOpenItem,
  onToggle,
}: {
  item: ProjectItem;
  tool: ToolId;
  draft: ProjectDraft | undefined;
  selected: boolean;
  readOnly: boolean;
  actions: ItemAction[];
  rowProps: ReturnType<ReturnType<typeof useListKeys>["rowProps"]>;
  onOpen: () => void;
  onOpenItem: (itemId: string) => void;
  onToggle: () => void;
}) {
  const readOnlyReason = useReadOnlyReason(READ_ONLY_REASON);
  const draftToggle = draftToggleFor(draft, item);
  const { on, draftChanged, agyImmune, tone, text } = describeItemState(item, tool, draftToggle);
  const canSwitch =
    item.scope === "global" &&
    Boolean(item.disable) &&
    !item.disable?.unsupported &&
    !hasProblemAction(actions);
  // 行里只放第一个动作；其余在详情抽屉里。
  const primary = actions.slice(0, 1);
  const subtitle = item.source ?? (item.aboveRoot ? "上层目录（只读）" : item.location);

  return (
    <div
      data-item-row={item.name}
      {...rowProps}
      className={cn(
        "fc-ctx-grid border-b border-line px-2.5 py-[9px] transition-colors duration-micro ease-fc hover:bg-fill-1 focus-visible:-outline-offset-2",
        "[&:active:not(:has(button:active))]:bg-fill-2",
        selected && "bg-fill-1",
      )}
    >
      <button
        type="button"
        tabIndex={-1}
        onClick={onOpen}
        className="flex w-full min-w-0 flex-col gap-px border-0 bg-transparent p-0 text-left"
      >
        <span className="flex flex-wrap items-center gap-1.5">
          <span className={cn("font-semibold", on ? "text-tx-1" : "text-tx-3 line-through")}>
            {item.name}
          </span>
          {item.version ? (
            <span className="font-mono text-[11px] text-tx-3">{item.version}</span>
          ) : null}
          {draftChanged ? <Pill variant="warn">待写入</Pill> : null}
        </span>
        <span className="truncate text-[11.5px] text-tx-3" title={subtitle}>
          {subtitle}
        </span>
      </button>

      <span>
        <ScopeBadge scope={item.scope} />
      </span>

      <span
        className={cn(
          "inline-flex min-w-0 items-center gap-1.5 text-[12px]",
          statusToneTextClass(tone),
        )}
      >
        <StatusDot tone={tone} />
        <span className="truncate" title={text}>
          {text}
        </span>
        {item.ruleTrigger === "model-decision" ? (
          <InfoPopover label="了解智能按需规则">
            <div>
              Antigravity
              仅在每轮注入此规则的路径与简短描述，正文只在模型判断需要时读取，因此几乎不占常驻上下文。
            </div>
          </InfoPopover>
        ) : null}
        {item.ruleTrigger === "invalid" ? (
          <InfoPopover label="了解规则配置错误">
            <div>
              Antigravity 要求 <code>rules/*.md</code> 顶部声明合法的 <code>trigger</code>
              （如 <code>always_on</code>、<code>model_decision</code>、<code>glob</code> 或{" "}
              <code>manual</code>），缺失或拼写错误会被静默跳过。
            </div>
          </InfoPopover>
        ) : null}
        {item.secretBlocked ? (
          <InfoPopover label="为什么不能迁入钥匙串">
            <div>{secretBlockNote(item.secretBlocked)}</div>
          </InfoPopover>
        ) : null}
        {item.manualOnly ? (
          <InfoPopover label="了解仅手动触发技能">
            <div>该技能声明了仅允许手动触发，不会进入每轮上下文列表，因此常驻占用为 0。</div>
          </InfoPopover>
        ) : null}
        {agyImmune ? (
          <InfoPopover label="为什么全局 MCP 不能按项目关闭">
            <div>
              Antigravity 不支持按项目单独关闭全局
              MCP；如需关闭，请前往左侧「全局与技能库」统一管理。
            </div>
          </InfoPopover>
        ) : null}
      </span>

      <span
        className={cn(
          "text-right",
          item.kind === "mcp" ? "text-[11.5px] text-tx-3" : "font-mono text-[12px] text-tx-2",
        )}
      >
        {item.kind === "mcp"
          ? "大小未知"
          : !on ||
              item.manualOnly ||
              item.ruleTrigger === "invalid" ||
              (!item.counted && !draftToggle?.nextEnabled)
            ? "0.0k"
            : item.resident === null
              ? "大小未知"
              : fmtK(item.resident)}
      </span>

      <span className="flex items-center justify-end gap-1.5">
        <ItemActionButtons actions={primary} readOnly={readOnly} onOpenItem={onOpenItem} />
        {canSwitch ? (
          <Switch
            checked={on}
            disabled={readOnly}
            title={readOnly ? readOnlyReason : undefined}
            draftState={draftChanged ? (on ? "on" : "off") : undefined}
            aria-label={`在本项目启用或停用 ${item.name}`}
            onCheckedChange={onToggle}
          />
        ) : primary.length === 0 ? (
          <Button variant="quiet" size="iconSm" aria-label="查看详情" onClick={onOpen}>
            <ChevronRightIcon />
          </Button>
        ) : null}
      </span>
    </div>
  );
}
