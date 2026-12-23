import type { ReactNode } from "react";
import { Button } from "@/components/ui/Button";
import { ModalDialog } from "@/components/ui/Dialog";
import type { WriteInvalidationScope } from "@/ipc/queries";
import type { Applied, ChangePlan } from "@/ipc/types";
import { PlanSection, usePlanWrite } from "../workflow/planWrite";

type FromPlan<T> = T | ((plan: ChangePlan | undefined) => T);

function resolve<T>(value: FromPlan<T>, plan: ChangePlan | undefined): T {
  return typeof value === "function" ? (value as (plan: ChangePlan | undefined) => T)(plan) : value;
}

export interface PlanDialogProps {
  title: FromPlan<ReactNode>;
  compact?: boolean;
  /** 清单上面的说明和选项。 */
  children?: FromPlan<ReactNode>;
  /** 决定计划内容的全部选项。变了就重新出计划，旧计划随之作废。 */
  planKey: readonly unknown[];
  getPlan: () => Promise<ChangePlan>;
  /** 调用方已经出好的计划；重算时才走 `getPlan`。 */
  initialPlan?: ChangePlan;
  /** 还缺什么才能出计划；有值时不出计划。 */
  notReady?: string | null;
  primaryLabel: string;
  tone?: "primary" | "danger";
  /** 写入失败时的主语，例如「收录 tdd 失败」。 */
  failureSubject: string;
  /** 写完要刷新哪些数据。 */
  scope: WriteInvalidationScope;
  footerLeft?: ReactNode;
  footerExtra?: ReactNode;
  extraWarnings?: FromPlan<readonly string[]>;
  onStale?: () => void;
  onReplanned?: () => void;
  /** 写完弹窗自己关掉，这里只发提示、清状态。`open` 为假表示写的过程中弹窗已经被换掉了。 */
  onApplied: (applied: Applied, plan: ChangePlan, open: boolean) => void;
  onClose: () => void;
}

/** 只有一份清单和几句说明的写入类弹窗：壳在这里，流程是 `usePlanWrite`。 */
export function PlanDialog({
  title,
  compact,
  children,
  planKey,
  getPlan,
  initialPlan,
  notReady = null,
  primaryLabel,
  tone,
  failureSubject,
  scope,
  footerLeft,
  footerExtra,
  extraWarnings = [],
  onStale,
  onReplanned,
  onApplied,
  onClose,
}: PlanDialogProps) {
  const flow = usePlanWrite({
    inputs: notReady ? null : planKey,
    load: getPlan,
    initialPlan,
    choiceKey: JSON.stringify(planKey),
    subject: failureSubject,
    scope,
    onStale,
    onReplanned,
    onClose,
    onApplied,
  });
  const body = resolve(children, flow.plan);

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open && !flow.submitting) onClose();
      }}
      compact={compact}
      title={resolve(title, flow.plan)}
      footerLeft={flow.consequence() ?? footerLeft ?? "写入前留快照"}
      footerRight={
        <>
          <Button disabled={flow.submitting} onClick={onClose}>
            取消
          </Button>
          {footerExtra ? (
            <fieldset disabled={flow.submitting} className="m-0 flex min-w-0 border-0 p-0">
              {footerExtra}
            </fieldset>
          ) : null}
        </>
      }
      primaryAction={{ ...flow.primaryAction(primaryLabel, notReady), tone }}
      error={flow.error}
    >
      {body ? (
        // 写入进行中不能改选项。
        <fieldset
          disabled={flow.submitting}
          className="m-0 flex min-w-0 flex-col gap-3 border-0 p-0"
        >
          {body}
        </fieldset>
      ) : null}
      <PlanSection
        flow={flow}
        extraNotes={resolve(extraWarnings, flow.plan).map((text) => ({ tone: "warning", text }))}
      />
    </ModalDialog>
  );
}
