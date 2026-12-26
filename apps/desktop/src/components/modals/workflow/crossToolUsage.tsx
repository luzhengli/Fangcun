/**
 * 移出全局层影响所有工具：在用项目的名单要合并每个检测到的工具的使用记录。
 * 同名冲突和下沉两个弹窗共用这一套规则。
 */
import { useQueries } from "@tanstack/react-query";
import { NoticeRow } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import type { ProjectUse } from "@/ipc/bindings/ProjectUse";
import { kernel } from "@/ipc/commands";
import { keys, useTools } from "@/ipc/queries";
import type { GlobalRowExt, ToolId } from "@/ipc/types";
import { agentDisplayName, errorText } from "@/lib/format";

export const USAGE_UNREAD_REASON = "有工具的使用记录读不到，不能移出全局";

/** 读到了，且没有正在重读。读的过程中、读失败时都不出计划。 */
export const settled = (q: { data: unknown; isError: boolean; isFetching: boolean }) =>
  q.data !== undefined && !q.isError && !q.isFetching;

export function useCrossToolUsage(tool: ToolId, matches: (row: GlobalRowExt) => boolean) {
  const toolsQuery = useTools();
  // 第一个是当前工具。
  const toolIds = [
    ...new Set([tool, ...(toolsQuery.data ?? []).filter((t) => t.detected).map((t) => t.id)]),
  ];
  const overviews = useQueries({
    queries: toolIds.map((id) => ({
      queryKey: keys.globalOverview(id),
      queryFn: () => kernel.globalOverview(id),
    })),
  });
  const unread = toolIds.filter((_, i) => overviews[i]?.isError);

  // 同一项目只算一次。
  const used = new Map<string, ProjectUse>();
  for (const q of overviews) {
    for (const r of q.data?.rows.filter(matches) ?? []) {
      for (const u of r.usage) if (u.mark === "used") used.set(u.path, u);
    }
  }

  return {
    tool,
    toolIds,
    current: overviews[0] as (typeof overviews)[number],
    /** 名单决定移出时写进谁的清单：少读一个工具就可能让它用过的项目丢掉这一项。 */
    complete: settled(toolsQuery) && overviews.every(settled),
    blocked: toolsQuery.isError || unread.length > 0,
    toolsUnread: toolsQuery.isError,
    unread,
    error: overviews.find((q) => q.isError)?.error ?? toolsQuery.error,
    noRecords: toolIds.filter((_, i) => overviews[i]?.data?.hasUsage === false),
    used: [...used.values()],
    retry: () => {
      if (toolsQuery.isError) void toolsQuery.refetch();
      for (const q of overviews) if (q.isError) void q.refetch();
    },
  };
}

export type CrossToolUsage = ReturnType<typeof useCrossToolUsage>;

/** 名单按哪些工具的记录合出来，哪些工具查不到。 */
export function usageBasis({ tool, toolIds, noRecords }: CrossToolUsage): string {
  const basis =
    toolIds.length > 1
      ? `用到它的项目按 ${toolIds.map(agentDisplayName).join("、")} 的记录合起来判断。`
      : `用到它的项目按 ${agentDisplayName(tool)} 的记录判断。`;
  if (noRecords.length === 0) return basis;
  return `${basis}${noRecords.map(agentDisplayName).join("、")} 没有近 30 天的使用记录，查不到哪些项目用到它。`;
}

export function UsageUnreadNotice({ usage }: { usage: CrossToolUsage }) {
  if (!usage.blocked) return null;
  return (
    <NoticeRow
      tone="danger"
      role="alert"
      action={
        <Button size="sm" onClick={usage.retry}>
          重试
        </Button>
      }
    >
      读不到
      {usage.toolsUnread
        ? "本机工具列表"
        : ` ${usage.unread.map(agentDisplayName).join("、")} 的使用记录`}
      （{errorText(usage.error)}）。不知道还有哪些项目在用它，现在不能移出全局。
    </NoticeRow>
  );
}
