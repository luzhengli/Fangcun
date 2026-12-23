import { type ReactNode, useEffect, useState } from "react";
import { errorText } from "@/lib/format";
import { NoticeRow } from "./Badge";
import { Button } from "./Button";
import { cn } from "./cn";

const LOADING_TEXT_DELAY_MS = 400;

/** react-query 查询结果里用到的那几项；`useXxx()` 的返回值可以直接传。 */
export interface QueryLike<T> {
  data: T | undefined;
  error: unknown;
  isError: boolean;
  isPlaceholderData?: boolean;
  refetch: () => unknown;
}

type QueryData<Q> = { -readonly [K in keyof Q]: Q[K] extends QueryLike<infer T> ? T : never };

/**
 * 把几个查询合成一个给 `QueryState`：全部有数据才算有数据，`data` 是按顺序排的元组；
 * 任一出错即出错，「重试」只重取出错的那几个。
 */
export function combineQueries<Q extends readonly QueryLike<unknown>[]>(
  ...queries: Q
): QueryLike<QueryData<Q>> {
  const failed = queries.filter((q) => q.isError);
  return {
    data: queries.every((q) => q.data !== undefined)
      ? (queries.map((q) => q.data) as QueryData<Q>)
      : undefined,
    error: failed[0]?.error ?? null,
    isError: failed.length > 0,
    isPlaceholderData: queries.some((q) => q.isPlaceholderData),
    refetch: () => Promise.all(failed.map((q) => q.refetch())),
  };
}

export interface QueryStateProps<T> {
  query: QueryLike<T>;
  /** 正在做什么，例如「正在扫描本机…」。 */
  loadingText: string;
  /** 哪一步失败，例如「读取项目上下文失败」。 */
  errorTitle: string;
  /** 数据到手后判断是不是空。 */
  isEmpty?: (data: T) => boolean;
  /** 空态内容，一般是 `<EmptyState />`。 */
  empty?: ReactNode;
  children: (data: T) => ReactNode;
  className?: string;
}

/**
 * 读内核数据的区域统一用它（7.7）。判定顺序：有数据 → 读取中 → 失败 → 空。
 *
 * ```tsx
 * <QueryState query={useCheckup()} loadingText="正在扫描本机…" errorTitle="读取体检结果失败"
 *   isEmpty={(r) => r.findings.length === 0} empty={<EmptyState title="没有待处理项" />}>
 *   {(report) => <List report={report} />}
 * </QueryState>
 * ```
 *
 * 多个查询：`query={combineQueries(a, b)}`，children 收到 `[aData, bData]`。
 * 没启用（`enabled: false`）的查询会一直算读取中，这种情况不要渲染它。
 */
export function QueryState<T>({
  query,
  loadingText,
  errorTitle,
  isEmpty,
  empty,
  children,
  className,
}: QueryStateProps<T>) {
  const { data, error, isError } = query;
  const retry = (
    <Button size="sm" onClick={() => void query.refetch()}>
      重试
    </Button>
  );
  const failure = (
    <NoticeRow tone="danger" role="alert" action={retry} className={className}>
      <strong>{errorTitle}</strong>：{errorText(error)}
    </NoticeRow>
  );

  if (data === undefined) {
    return isError ? failure : <Loading text={loadingText} className={className} />;
  }

  const blank = isEmpty?.(data) ?? false;
  // 旧的空结果不能当结论：刷新失败写失败，占位数据按读取中算。
  if (blank && isError) return failure;
  if (blank && query.isPlaceholderData) {
    return <Loading text={loadingText} className={className} />;
  }

  return (
    <>
      {isError ? (
        <NoticeRow tone="warn" role="status" action={retry} className="mb-2.5">
          <strong>{errorTitle}</strong>：{errorText(error)}。下面是上次读到的结果。
        </NoticeRow>
      ) : null}
      {blank ? empty : children(data)}
    </>
  );
}

function Loading({ text, className }: { text: string; className?: string }) {
  const [late, setLate] = useState(false);
  useEffect(() => {
    const timer = window.setTimeout(() => setLate(true), LOADING_TEXT_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, []);
  return (
    <div aria-busy="true" className={cn("py-10 text-center text-[13px] text-tx-3", className)}>
      {late ? text : null}
    </div>
  );
}
