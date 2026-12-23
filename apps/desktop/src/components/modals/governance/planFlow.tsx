import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useCallback, useEffect, useState } from "react";
import { NoticeRow } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { ChangeSummary } from "@/components/ui/ChangeSummary";
import { ModalDialog } from "@/components/ui/Dialog";
import { IpcError } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import { useSettings } from "@/ipc/queries";
import type { Applied, ChangePlan, PlanNote } from "@/ipc/types";
import { describeWriteFailure, errorText } from "@/lib/format";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";

/** 现在为什么不能写；能写时为空。 */
export function useWriteBlock(): string | null {
  const settings = useSettings();
  if (settings.data) return settings.data.readOnly ? "只读模式，不写入任何文件" : null;
  return settings.isError ? `读取设置失败：${errorText(settings.error)}` : "正在读取设置";
}

function snapshotLabel(ids: readonly number[]): string | null {
  if (ids.length === 0) return null;
  if (ids.length > 3) return `#${ids[0]} 等 ${ids.length} 个`;
  return ids.map((id) => `#${id}`).join(" · ");
}

/** 写入成功的提示：做了什么、快照号、预览撤销。不能用快照撤销的计划不给撤销。 */
export function useAnnounceWrite() {
  const show = useToast((s) => s.show);
  const openModal = useModals((s) => s.openModal);
  return useCallback(
    (message: string, applied: Applied, plan: ChangePlan) => {
      const label = snapshotLabel(applied.snapshots);
      show(
        label ? `✓ ${message} · 快照 ${label}` : `✓ ${message}`,
        plan.irrevocable
          ? undefined
          : {
              actionLabel: "预览撤销",
              onAction: () =>
                openModal({
                  kind: "rollback-preview",
                  recordId: applied.record,
                  title: plan.title,
                  hasKeychain: plan.writesKeychain,
                }),
            },
      );
    },
    [openModal, show],
  );
}

/** 计划上方的提示，同样的话只写一次。 */
function PlanNotes({
  notes,
  extraWarnings,
}: {
  notes: readonly PlanNote[];
  extraWarnings: readonly string[];
}) {
  const all: PlanNote[] = [
    ...notes,
    ...extraWarnings.map((text) => ({ tone: "warning" as const, text })),
  ];
  const unique = [...new Map(all.map((n) => [n.text, n])).values()];
  return unique.map((n) =>
    n.tone === "info" ? (
      <p key={n.text} className="m-0 text-[12px] text-tx-2">
        {n.text}
      </p>
    ) : (
      <NoticeRow key={n.text} tone={n.tone === "danger" ? "danger" : "warn"}>
        {n.text}
      </NoticeRow>
    ),
  );
}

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
  footerLeft?: ReactNode;
  footerExtra?: ReactNode;
  extraWarnings?: FromPlan<readonly string[]>;
  onStale?: () => void;
  onReplanned?: () => void;
  onApplied: (applied: Applied, plan: ChangePlan) => void;
  onClose: () => void;
}

/** 写入类弹窗的统一流程：内核出计划 → 列全部路径和提示 → 主按钮应用同一份计划。 */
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
  footerLeft,
  footerExtra,
  extraWarnings = [],
  onStale,
  onReplanned,
  onApplied,
  onClose,
}: PlanDialogProps) {
  const client = useQueryClient();
  const writeBlock = useWriteBlock();
  const enabled = !writeBlock && !notReady;
  const queryKey = ["modal-plan", ...planKey];
  const query = useQuery({
    queryKey,
    queryFn: getPlan,
    initialData: initialPlan,
    enabled,
    retry: false,
    gcTime: 0,
    staleTime: Number.POSITIVE_INFINITY,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
  });
  const [busy, setBusy] = useState(false);
  const [stale, setStale] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);

  const optionsKey = JSON.stringify(planKey);
  // biome-ignore lint/correctness/useExhaustiveDependencies: 选项变了，上一次的失败说明就不作数了。
  useEffect(() => {
    setStale(false);
    setFailure(null);
  }, [optionsKey]);

  const plan = enabled && !query.isFetching ? query.data : undefined;
  const applicable = plan && !query.isError && !plan.blocked && plan.changes.length > 0;

  const disabledReason =
    writeBlock ??
    notReady ??
    (query.isFetching
      ? undefined
      : query.isError
        ? "没算出会改哪些文件，原因见上面"
        : plan?.blocked
          ? "这份计划不能应用，原因见上面的提示"
          : plan && plan.changes.length === 0
            ? "没有要写入的内容"
            : undefined);

  const submit = async () => {
    if (!applicable || busy) return;
    setBusy(true);
    setFailure(null);
    let applied: Applied;
    try {
      applied = await kernel.applyPlan(plan);
    } catch (error) {
      const outdated =
        error instanceof IpcError &&
        (error.code === "stale-plan" || error.code === "plan-not-found");
      setStale(outdated);
      if (outdated) onStale?.();
      else setFailure(describeWriteFailure(failureSubject, error));
      setBusy(false);
      // 应用失败后这份计划已经作废，换一份新的给人看。
      const next = await query.refetch();
      if (outdated && next.isSuccess) onReplanned?.();
      return;
    }
    client.removeQueries({ queryKey });
    onApplied(applied, plan);
  };

  const revocableNote = plan?.writesKeychain
    ? "写入前留快照；存进钥匙串的条目不随回滚删除"
    : "写入前留快照";

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open && !busy) onClose();
      }}
      compact={compact}
      title={resolve(title, plan)}
      footerLeft={
        plan?.irrevocable ? (
          <span className="text-danger">含不能用快照撤销的改动</span>
        ) : (
          (footerLeft ?? revocableNote)
        )
      }
      footerRight={
        <>
          <Button disabled={busy} onClick={onClose}>
            取消
          </Button>
          {footerExtra}
        </>
      }
      primaryAction={{
        label: primaryLabel,
        busyLabel: "写入中…",
        busy,
        disabled: !applicable,
        disabledReason,
        tone,
        onAction: () => void submit(),
      }}
      error={
        failure
          ? {
              message: failure,
              onRetry: () => {
                setFailure(null);
                void query.refetch();
              },
            }
          : null
      }
    >
      {resolve(children, plan)}
      {stale ? (
        <NoticeRow tone="warn" role="alert">
          文件在预览之后变了，下面是重新算出的清单。核对后再写入。
        </NoticeRow>
      ) : null}
      <PlanNotes notes={plan?.notes ?? []} extraWarnings={resolve(extraWarnings, plan)} />
      {enabled ? (
        <ChangeSummary
          changes={plan?.changes}
          loading={query.isFetching}
          error={query.isError ? query.error : undefined}
          onRetry={() => void query.refetch()}
        />
      ) : null}
    </ModalDialog>
  );
}
