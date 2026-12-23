import { useCallback, useEffect, useRef, useState } from "react";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";

/** 一次写入的结果，取自弹窗写成功后发的提示。不能撤销的写入没有 `undo`。 */
export interface Result {
  message: string;
  undo?: () => void;
}

/**
 * 记下从哪一条打开的弹窗。弹窗写成功时会发提示（做了什么、快照号、预览撤销），
 * 把它挂回那一条；取消、失败不会发，什么也不记。
 */
export function useResults() {
  const acted = useRef<string | null>(null);
  const [results, setResults] = useState<ReadonlyMap<string, Result>>(new Map());

  useEffect(() => {
    let timer: number | undefined;
    const offToast = useToast.subscribe((state, prev) => {
      const id = acted.current;
      const toast = state.toast;
      if (!id || !toast || toast === prev.toast) return;
      acted.current = null;
      setResults((old) =>
        new Map(old).set(id, {
          message: toast.message.replace(/^✓\s*/, ""),
          undo: toast.actionLabel ? toast.onAction : undefined,
        }),
      );
    });
    const offModal = useModals.subscribe((state, prev) => {
      if (!prev.modal || state.modal) return;
      // 写成功时先关弹窗、紧接着发提示，晚一拍再清。
      timer = window.setTimeout(() => {
        acted.current = null;
      }, 0);
    });
    return () => {
      offToast();
      offModal();
      window.clearTimeout(timer);
    };
  }, []);

  const watch = useCallback((id: string) => {
    acted.current = id;
  }, []);

  const forget = useCallback((ids: readonly string[]) => {
    setResults((old) => {
      if (!ids.some((id) => old.has(id))) return old;
      const next = new Map(old);
      for (const id of ids) next.delete(id);
      return next;
    });
  }, []);

  return { results, watch, forget };
}
