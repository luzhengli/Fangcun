import { ChevronRightIcon } from "@/components/Icons";
import { Pill } from "@/components/ui/Badge";
import { cn } from "@/components/ui/cn";
import { EmptyState } from "@/components/ui/EmptyState";
import { useReadOnlyReason } from "@/ipc/queries";
import type { ObservedItem, ToolId } from "@/ipc/types";
import { agentDisplayName, fmtK } from "@/lib/format";
import { useListKeys } from "@/lib/useListKeys";
import type { ProjectDraft } from "@/state/drafts";
import { draftToggleFor, useDrafts } from "@/state/drafts";
import { useModals } from "@/state/modals";
import { ConflictCard } from "./ConflictCard";
import { ItemRow } from "./ItemRow";
import { itemActions, observedKindLabel, type ProjectItem, READ_ONLY_REASON } from "./itemModel";

export type FilterKind = "all" | "issues" | "global";

export interface ContextListProps {
  tool: ToolId;
  projectRoot: string;
  projectName: string;
  /** 合并同名项后的全部行。 */
  items: ProjectItem[];
  /** 筛选和搜索之后要画的行。 */
  visibleItems: ProjectItem[];
  observed: ObservedItem[];
  draft: ProjectDraft | undefined;
  readOnly: boolean;
  /** 占位数据期间不接受开关。 */
  stale: boolean;
  filter: FilterKind;
  query: string;
  /** 「待处理」现在还算不出来时的原因。 */
  issuesUnknown: string | null;
  onClearFilter: () => void;
}

export function ContextList({
  tool,
  projectRoot,
  projectName,
  items,
  visibleItems,
  observed,
  draft,
  readOnly,
  stale,
  filter,
  query,
  issuesUnknown,
  onClearFilter,
}: ContextListProps) {
  const list = useListKeys();
  const readOnlyReason = useReadOnlyReason(READ_ONLY_REASON);
  const drawer = useModals((s) => s.drawer);
  const openDrawer = useModals((s) => s.openDrawer);
  const openModal = useModals((s) => s.openModal);
  const toggleDisable = useDrafts((s) => s.toggleDisable);

  const selectedItemId =
    drawer?.kind === "item" && drawer.projectRoot === projectRoot ? drawer.itemId : null;
  const openItem = (itemId: string) => openDrawer({ kind: "item", projectRoot, itemId, tool });

  const handleToggleGlobal = (item: ProjectItem) => {
    if (readOnly || stale || !item.disable || item.scope !== "global") return;
    if (tool === "antigravity" && item.disable.unsupported) return;

    const persistedEnabled = !item.disable.active;
    const currentOn = draftToggleFor(draft, item)?.nextEnabled ?? persistedEnabled;
    const otherUsed = (item.toolUsage ?? [])
      .filter((u) => u.tool !== tool && u.triggers > 0)
      .map((u) => `${u.toolName} ${u.triggers} 次`)
      .join(" / ");

    toggleDisable(projectRoot, {
      itemName: item.name,
      kind: item.kind,
      names: item.disable.names,
      nextEnabled: !currentOn,
      originalEnabled: persistedEnabled,
      residentTokens: item.manualOnly ? 0 : (item.resident ?? 0),
      touchesOutsideProject: item.kind === "mcp",
      agyNoProjectDisable: item.kind === "mcp",
      otherToolsNote: otherUsed ? `近 30 天 ${otherUsed}` : null,
    });
  };

  const renderGroup = (title: string, groupItems: ProjectItem[]) => {
    if (groupItems.length === 0) return null;
    const hasMcp = groupItems.some((i) => i.kind === "mcp");
    const groupCost = groupItems.reduce((sum, it) => {
      if (it.kind === "mcp") return sum;
      const agyImmune = tool === "antigravity" && Boolean(it.disable?.unsupported);
      const wasCounted = it.counted && !(it.disable?.active && !agyImmune);
      const liveCounted = draftToggleFor(draft, it)?.nextEnabled ?? wasCounted;
      if (!liveCounted || it.manualOnly || it.ruleTrigger === "invalid") return sum;
      return sum + (it.resident ?? 0);
    }, 0);

    return (
      <div key={title}>
        <div className="flex items-center justify-between px-0.5 pt-[13px] pb-[5px] text-[11.5px] font-semibold text-tx-3">
          <span>
            {title} ({groupItems.length})
          </span>
          <span className="text-[11px] font-medium">
            {hasMcp ? "大小未知" : `估算 ${fmtK(groupCost)}`}
          </span>
        </div>

        {groupItems.map((it) => {
          const shared = {
            item: it,
            tool,
            readOnly,
            selected: selectedItemId === it.id,
            actions: itemActions(it, { tool, projectRoot, projectName }),
            rowProps: list.rowProps(() => openItem(it.id)),
            onOpen: () => openItem(it.id),
            onOpenItem: openItem,
          };
          return it.conflictGlobalVersion ? (
            <ConflictCard key={it.id} {...shared} />
          ) : (
            <ItemRow
              key={it.id}
              {...shared}
              draft={draft}
              onToggle={() => handleToggleGlobal(it)}
            />
          );
        })}
      </div>
    );
  };

  const q = query.trim();
  const nothingLoaded = items.length === 0 && observed.length === 0;
  // 只读项没有要处理的事，筛「待处理」时不列。
  const shownObserved = filter === "issues" ? [] : observed;

  return (
    <div {...list.listProps} className="fc-ctx-container">
      {nothingLoaded ? null : (
        <div className="fc-ctx-grid border-b border-line px-2.5 py-1.5 text-[11px] font-semibold text-tx-3">
          <span>名称</span>
          <span>来源</span>
          <span>状态</span>
          <span className="text-right">估算常驻</span>
          <span className="text-right">操作</span>
        </div>
      )}

      {renderGroup(
        tool === "antigravity" ? "指令与规则" : "指令文件",
        visibleItems.filter((i) => i.kind === "instruction"),
      )}
      {renderGroup(
        "Skills",
        visibleItems.filter((i) => i.kind === "skill"),
      )}
      {renderGroup(
        "MCP 服务",
        visibleItems.filter((i) => i.kind === "mcp"),
      )}

      {nothingLoaded ? (
        <EmptyState
          title={`${agentDisplayName(tool)} 在这个项目里没有读到指令、Skills 或 MCP`}
          action={{
            label: "添加资产",
            disabled: readOnly,
            title: readOnly ? readOnlyReason : undefined,
            onClick: () => openModal({ kind: "add-asset", defaultProjectRoot: projectRoot }),
          }}
        />
      ) : visibleItems.length === 0 ? (
        <EmptyState
          title={
            q ? (
              `没有匹配「${q}」的项`
            ) : filter === "issues" && issuesUnknown ? (
              issuesUnknown
            ) : filter === "issues" ? (
              <>
                <span className="block">没有待处理的项</span>
                <span className="block text-[12px] text-tx-3">
                  本地改动、可更新、脚本变更都处理完了
                </span>
              </>
            ) : filter === "global" ? (
              "没有全局带入的项"
            ) : (
              "没有指令、Skills 或 MCP"
            )
          }
          action={q || filter !== "all" ? { label: "清除筛选", onClick: onClearFilter } : undefined}
        />
      ) : null}

      {shownObserved.length > 0 ? (
        <div>
          <div className="flex items-center justify-between px-0.5 pt-[13px] pb-[5px] text-[11.5px] font-semibold text-tx-3">
            <span>其他已加载 · 只读</span>
            <span className="text-[11px] font-medium">点击整行查看脱敏内容</span>
          </div>
          {shownObserved.map((obs) => (
            <button
              key={`${obs.kind}:${obs.location}:${obs.name}`}
              type="button"
              data-observed-row={obs.name}
              {...list.rowProps(() =>
                openDrawer({
                  kind: "observed",
                  projectRoot,
                  name: obs.name,
                  obsKind: observedKindLabel(obs.kind),
                  scope: obs.scope,
                  location: obs.location,
                  note: obs.note,
                }),
              )}
              className={cn(
                "fc-ctx-grid w-full border-0 border-b border-line bg-transparent px-2.5 py-[9px] text-left transition-colors duration-micro ease-fc hover:bg-fill-1 active:bg-fill-2 focus-visible:-outline-offset-2",
                drawer?.kind === "observed" &&
                  drawer.location === obs.location &&
                  drawer.name === obs.name &&
                  "bg-fill-1",
              )}
            >
              <div className="flex min-w-0 flex-col gap-px">
                <span className="flex flex-wrap items-center gap-1.5">
                  <Pill>{observedKindLabel(obs.kind)}</Pill>
                  <span className="font-semibold text-tx-1">{obs.name}</span>
                </span>
                <span className="truncate font-mono text-[11.5px] text-tx-3" title={obs.location}>
                  {obs.location}
                </span>
              </div>
              <span>
                <Pill variant={obs.scope === "global" ? "global" : "project"}>
                  {obs.scope === "global" ? "全局" : "本项目"}
                </Pill>
              </span>
              <span
                className="truncate text-[12px] text-tx-2"
                title={obs.note ?? "只读项 · 点开查看"}
              >
                {obs.note ?? "只读项 · 点开查看"}
              </span>
              <span className="text-right text-[11.5px] text-tx-3">不计入</span>
              <span className="flex items-center justify-end text-tx-3">
                <ChevronRightIcon />
              </span>
            </button>
          ))}
        </div>
      ) : null}
    </div>
  );
}
