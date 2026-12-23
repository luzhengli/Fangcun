import type { Change, ChangeOp } from "@/ipc/types";
import { errorText, mapChangeOp } from "@/lib/format";
import { NoticeRow } from "./Badge";
import { Button } from "./Button";
import { FileChangeLine } from "./Card";
import { cn } from "./cn";

export interface MergedChange {
  path: string;
  op: ChangeOp;
  detail: string;
}

/**
 * 按路径去重。操作按第一条和最后一条判断：原来不在、最后在是新增；
 * 原来在、最后不在是删除；其余是修改。
 */
export function mergeChanges(changes: readonly Change[]): MergedChange[] {
  const byPath = new Map<string, Change[]>();
  for (const change of changes) {
    const list = byPath.get(change.path);
    if (list) list.push(change);
    else byPath.set(change.path, [change]);
  }
  return [...byPath].map(([path, list]) => {
    const created = list[0]?.op === "add";
    const removed = list[list.length - 1]?.op === "remove";
    const op: ChangeOp =
      created && !removed ? "add" : !created && removed ? "remove" : ("modify" as const);
    const detail = [...new Set(list.map((c) => c.detail).filter(Boolean))].join("；");
    return { path, op, detail };
  });
}

export interface ChangeSummaryProps {
  /** 内核计划的 `changes`；还没有时传 `undefined`。 */
  changes: readonly Change[] | undefined;
  /** 计划正在算（含重算）。此时不显示旧清单。 */
  loading?: boolean;
  /** 出计划失败的错误。 */
  error?: unknown;
  onRetry?: () => void;
  /** 是否列出逐条清单，缺省列出。 */
  showList?: boolean;
  className?: string;
}

/**
 * 写入前的清单（7.8）：一行「新增 x · 修改 y · 删除 z」加逐条路径。清单只来自内核计划。
 *
 * ```tsx
 * <ChangeSummary changes={plan.data?.changes} loading={plan.isFetching}
 *   error={plan.error} onRetry={() => void plan.refetch()} />
 * ```
 */
export function ChangeSummary({
  changes,
  loading = false,
  error,
  onRetry,
  showList = true,
  className,
}: ChangeSummaryProps) {
  if (!loading && error) {
    return (
      <div className={className}>
        <NoticeRow
          tone="danger"
          density="compact"
          role="alert"
          action={
            onRetry ? (
              <Button size="sm" onClick={onRetry}>
                重试
              </Button>
            ) : undefined
          }
        >
          计算会改哪些文件失败：{errorText(error)}
        </NoticeRow>
      </div>
    );
  }

  if (loading || !changes) {
    return (
      <div aria-busy="true" className={cn("text-[12px] text-tx-2", className)}>
        正在计算会改哪些文件
      </div>
    );
  }

  const merged = mergeChanges(changes);
  const count = (op: ChangeOp) => merged.filter((c) => c.op === op).length;

  return (
    <div className={cn("flex flex-col gap-1", className)}>
      <div className="text-[12px] text-tx-2 tabular-nums">
        新增 {count("add")} · 修改 {count("modify")} · 删除 {count("remove")}
      </div>
      {showList && merged.length > 0 ? (
        <ul className="m-0 flex list-none flex-col gap-1 p-0">
          {merged.map((c) => (
            <li key={c.path}>
              <FileChangeLine
                op={mapChangeOp(c.op).badge}
                opLabel={c.op === "remove" ? "删除" : mapChangeOp(c.op).label}
                path={c.path}
                detail={c.detail}
              />
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}
