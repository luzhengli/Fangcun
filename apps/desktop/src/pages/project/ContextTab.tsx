import { useMemo } from "react";
import { CopyIcon } from "@/components/Icons";
import { NoticeRow } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { SegmentedFilter } from "@/components/ui/Tabs";
import { useCheckup } from "@/ipc/queries";
import type { EffectiveContextExt, ToolId } from "@/ipc/types";
import { copyAndReport } from "@/lib/copy";
import { errorText } from "@/lib/format";
import type { ProjectDraft } from "@/state/drafts";
import { useModals } from "@/state/modals";
import { BudgetStrip } from "./BudgetStrip";
import { ContextList, type FilterKind } from "./ContextList";
import { isItemPendingIssue, mergeConflictItems, pendingFindingsFor } from "./itemModel";

export interface ContextTabProps {
  tool: ToolId;
  projectRoot: string;
  context: EffectiveContextExt;
  draft: ProjectDraft | undefined;
  readOnly: boolean;
  stale: boolean;
  /** 侧栏给这个项目记的待处理件数（全部工具）。 */
  projectPending: number;
  filter: FilterKind;
  onFilterChange: (filter: FilterKind) => void;
  query: string;
  onQueryChange: (query: string) => void;
}

/** 「生效上下文」页签：预算条、工具提示、筛选和列表。 */
export function ContextTab({
  tool,
  projectRoot,
  context,
  draft,
  readOnly,
  stale,
  projectPending,
  filter,
  onFilterChange,
  query,
  onQueryChange,
}: ContextTabProps) {
  const openDrawer = useModals((s) => s.openDrawer);
  const openModal = useModals((s) => s.openModal);

  const items = useMemo(() => mergeConflictItems(context.items, tool), [context.items, tool]);
  const checkup = useCheckup();
  const pending = checkup.data ? pendingFindingsFor(checkup.data, projectRoot, tool) : undefined;
  const isIssue = (it: (typeof items)[number]) => isItemPendingIssue(it, pending ?? []);
  const issueCount = pending ? items.filter(isIssue).length : undefined;
  // 体检结果没读到时不知道哪些算待处理，不能说「没有」。
  const issuesUnknown = pending
    ? null
    : checkup.isError
      ? `读取体检结果失败：${errorText(checkup.error)}`
      : "正在读取体检结果";
  const globalCount = items.filter((it) => it.scope === "global").length;

  const filterOptions = [
    { value: "all" as const, label: "全部", count: items.length },
    {
      value: "issues" as const,
      label: "待处理",
      testId: "project-filter-issues",
      title: issuesUnknown ?? undefined,
      // 一行可能对着几件，别的工具下还有看不到的：件数和收件箱、侧栏一致时才不用多写。
      count:
        issueCount !== undefined && projectPending > issueCount ? (
          <>
            {issueCount}
            <span className="ml-0.5 font-normal text-tx-3">（本项目共 {projectPending} 件）</span>
          </>
        ) : (
          issueCount
        ),
    },
    { value: "global" as const, label: "全局带入", count: globalCount },
  ];

  const q = query.trim().toLowerCase();
  const visibleItems = items.filter((it) => {
    if (filter === "issues" && !isIssue(it)) return false;
    if (filter === "global" && it.scope !== "global") return false;
    if (q) {
      const hay = `${it.name} ${it.source ?? ""} ${it.label} ${it.location}`.toLowerCase();
      if (!hay.includes(q)) return false;
    }
    return true;
  });

  const hasTruncated = context.items.some((i) => i.truncated);
  // 内核没有「项目受不受信任」的字段，只在各项的说明里写原因。
  const codexUntrusted =
    tool === "codex" &&
    context.items.some(
      (i) =>
        i.reason.includes("信任") ||
        Boolean(i.disable?.unsupported?.includes("信任")) ||
        Boolean(i.disable?.note?.includes("信任")),
    );

  return (
    <>
      <BudgetStrip
        tool={tool}
        items={context.items}
        baseLimit={context.budget.limit}
        draft={draft}
        readOnly={readOnly}
        onInspectItem={(itemId) => openDrawer({ kind: "item", projectRoot, itemId, tool })}
        onOpenBudget={() =>
          openModal({
            kind: "budget",
            projectRoot,
            projectName: context.projectName,
            currentBudget: draft?.budget ?? context.budget.limit,
          })
        }
      />

      {codexUntrusted ? (
        <NoticeRow
          tone="warn"
          role="alert"
          className="mb-2.5"
          action={
            <Button
              size="sm"
              onClick={() =>
                void copyAndReport(
                  `[projects."${projectRoot}"]\ntrust_level = "trusted"`,
                  "✓ 已复制受信任工作区配置片段",
                )
              }
            >
              <CopyIcon />
              <span>复制信任配置</span>
            </Button>
          }
        >
          <strong>Codex 尚未信任此项目</strong>
          ：未设为受信任工作区前，项目内的 MCP 与停用设置不会生效。
        </NoticeRow>
      ) : null}

      {tool === "codex" && hasTruncated ? (
        <NoticeRow tone="danger" role="alert" className="mb-2.5">
          <strong>指令超过 Codex 32 KiB 上限</strong>
          ：尾部规则会被截断，建议拆分为按需技能。
        </NoticeRow>
      ) : null}

      {tool === "antigravity" && hasTruncated ? (
        <NoticeRow tone="danger" role="alert" className="mb-2.5">
          <strong>AGENTS.md 超过 Antigravity 单文件 24 KB 上限</strong>
          ：建议拆为多个 <code>.agents/rules/*.md</code> 并按需触发。
        </NoticeRow>
      ) : null}

      <div className="mb-2 flex flex-wrap items-center gap-2.5">
        <SegmentedFilter
          ariaLabel="列表筛选"
          value={filter}
          options={filterOptions}
          onChange={onFilterChange}
        />
        <span className="flex-1" />
        {q ? <span className="text-[12px] text-tx-3">匹配 {visibleItems.length} 项</span> : null}
      </div>

      <ContextList
        tool={tool}
        projectRoot={projectRoot}
        projectName={context.projectName}
        items={items}
        visibleItems={visibleItems}
        observed={context.observed}
        draft={draft}
        readOnly={readOnly}
        stale={stale}
        filter={filter}
        query={query}
        issuesUnknown={issuesUnknown}
        onClearFilter={() => {
          onFilterChange("all");
          onQueryChange("");
        }}
      />
    </>
  );
}
