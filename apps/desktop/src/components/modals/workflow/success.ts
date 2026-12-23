import type { Applied, ChangePlanExt } from "@/ipc/types";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { snapshotText } from "./planWrite";

/** 写入成功的提示：做了什么、快照号；能撤销的带「预览撤销」。 */
export function showWritten(message: string, applied: Applied, plan: ChangePlanExt) {
  const { show } = useToast.getState();
  const text = `${message}${snapshotText(applied)}`;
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
