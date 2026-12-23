import { useCallback, useState } from "react";
import type { WriteResult } from "@/state/modals";

/** 本页处理过的发现和各自的结果。结果由弹窗写成功后回传，取消、失败不记。 */
export function useResults() {
  const [results, setResults] = useState<ReadonlyMap<string, WriteResult>>(new Map());

  const record = useCallback((id: string, result: WriteResult) => {
    setResults((old) => new Map(old).set(id, result));
  }, []);

  const forget = useCallback((ids: readonly string[]) => {
    setResults((old) => {
      if (!ids.some((id) => old.has(id))) return old;
      const next = new Map(old);
      for (const id of ids) next.delete(id);
      return next;
    });
  }, []);

  return { results, record, forget };
}
