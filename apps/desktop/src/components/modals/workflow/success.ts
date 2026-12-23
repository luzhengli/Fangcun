import type { Applied, ChangePlanExt } from "@/ipc/types";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";

/** 成功提示里的快照号：超过三个写第一个加数量。 */
function snapshotText(applied: Applied): string {
  const ids = [...new Set(applied.snapshots)];
  if (ids.length === 0) return "";
  if (ids.length > 3) return ` · 快照 #${ids[0]} 等 ${ids.length} 个`;
  return ` · 快照 ${ids.map((id) => `#${id}`).join(" · ")}`;
}

/** 写入成功的提示：做了什么、快照号；能用快照撤销的带「预览撤销」。 */
export function showWritten(message: string, applied: Applied, plan: ChangePlanExt) {
  const { show } = useToast.getState();
  const text = `✓ ${message}${snapshotText(applied)}`;
  if (plan.irrevocable) {
    show(text);
    return;
  }
  show(text, {
    actionLabel: "预览撤销",
    onAction: () =>
      useModals.getState().openModal({
        kind: "rollback-preview",
        recordId: applied.record,
        title: plan.title,
        hasKeychain: plan.writesKeychain,
      }),
  });
}
