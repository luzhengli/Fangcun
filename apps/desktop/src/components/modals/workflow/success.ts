import type { Applied, ChangePlanExt } from "@/ipc/types";
import { useModals, type WriteResult } from "@/state/modals";
import { useToast } from "@/state/toast";

/** 成功提示里的快照号：超过三个写第一个加数量。 */
function snapshotText(applied: Applied): string {
  const ids = [...new Set(applied.snapshots)];
  if (ids.length === 0) return "";
  if (ids.length > 3) return ` · 快照 #${ids[0]} 等 ${ids.length} 个`;
  return ` · 快照 ${ids.map((id) => `#${id}`).join(" · ")}`;
}

/**
 * 写入成功的提示：做了什么、快照号；能用快照撤销的带「预览撤销」。
 * 返回同一份结果，弹窗用它回传给打开它的页面。
 */
export function showWritten(message: string, applied: Applied, plan: ChangePlanExt): WriteResult {
  const { show } = useToast.getState();
  const done = `${message}${snapshotText(applied)}`;
  if (plan.irrevocable) {
    show(`✓ ${done}`);
    return { message: done };
  }
  const undo = () =>
    useModals.getState().openModal({
      kind: "rollback-preview",
      recordId: applied.record,
      title: plan.title,
      hasKeychain: plan.writesKeychain,
    });
  show(`✓ ${done}`, { actionLabel: "预览撤销", onAction: undo });
  return { message: done, undo };
}
