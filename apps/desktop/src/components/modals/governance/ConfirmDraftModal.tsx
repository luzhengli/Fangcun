import { useId } from "react";
import { kernel } from "@/ipc/commands";
import type { ChangePlan, ManifestEdit } from "@/ipc/types";
import { type AppliedDraftSnapshot, useDrafts } from "@/state/drafts";
import { showWritten } from "../workflow/success";
import { PlanDialog } from "./planFlow";

export function ConfirmDraftModal({
  projectRoot,
  projectName,
  plan,
  warnings,
  edits,
  appliedSnapshot,
  onClose,
}: {
  projectRoot: string;
  projectName: string;
  plan: ChangePlan;
  warnings: string[];
  edits: ManifestEdit[];
  appliedSnapshot?: AppliedDraftSnapshot;
  onClose: () => void;
}) {
  const clearAppliedEdits = useDrafts((s) => s.clearAppliedEdits);
  const markStale = useDrafts((s) => s.markStale);
  const instance = useId();
  // 调用方传来的提示里，属于那份计划自己的部分随计划一起换掉。
  const extra = warnings.filter((w) => !plan.notes.some((n) => n.text === w));

  return (
    <PlanDialog
      title={`核对变更并写入 · ${projectName}`}
      planKey={["draft", instance]}
      initialPlan={plan}
      getPlan={() => kernel.planSync(projectRoot, edits)}
      primaryLabel="确认写入"
      failureSubject={`写入 ${projectName} 的改动失败`}
      extraWarnings={extra}
      onStale={() => {
        if (appliedSnapshot) markStale(projectRoot, true);
      }}
      onReplanned={() => {
        if (appliedSnapshot) markStale(projectRoot, false);
      }}
      scope={{ project: projectRoot, kind: "sync" }}
      onApplied={(applied, written) => {
        if (appliedSnapshot) clearAppliedEdits(projectRoot, appliedSnapshot);
        showWritten(`已写入 ${written.changes.length} 处文件变更`, applied, written);
      }}
      onClose={onClose}
    />
  );
}
