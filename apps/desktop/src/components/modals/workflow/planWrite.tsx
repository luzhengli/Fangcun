/**
 * 写入类弹窗的统一流程（7.8）：按当前选项让内核出计划 → 列出全部路径和提示 → 应用同一份计划。
 * 所有写入类弹窗都走这里（弹窗壳在 `governance/planFlow` 的 `PlanDialog`）。
 *
 * 屏幕上的清单和要应用的计划永远是同一个对象：选项一变、应用失败一次，就换一个新的查询键
 * 重新出计划，旧结果不会再被拿出来用。
 */
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { NoticeRow } from "@/components/ui/Badge";
import { ChangeSummary } from "@/components/ui/ChangeSummary";
import type { DialogError, DialogPrimaryAction } from "@/components/ui/Dialog";
import { IpcError } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import {
  invalidateAfterWrite,
  SETTINGS_ISSUE_REASON,
  useSettings,
  useSettingsIssue,
  type WriteInvalidationScope,
} from "@/ipc/queries";
import type { Applied, ChangePlanExt, PlanNote } from "@/ipc/types";
import { describeWriteFailure, errorText } from "@/lib/format";
import { useToast } from "@/state/toast";

const KEYCHAIN_NOTE = "钥匙串条目不随";

let nextInstance = 1;

/** 只读、设置还没读到、读失败、启动时没读出设置文件时不能写入。能写时为 `null`。 */
export function useWriteBlock(): string | null {
  const settings = useSettings();
  const issue = useSettingsIssue();
  if (settings.data?.readOnly) return "只读模式，不写入任何文件";
  if (settings.isError) return `读取设置失败：${errorText(settings.error)}`;
  if (!settings.data) return "正在读取设置";
  if (issue.data) return SETTINGS_ISSUE_REASON;
  if (issue.data === null) return null;
  return issue.isError ? `读取设置状态失败：${errorText(issue.error)}` : "正在读取设置";
}

export interface PlanWriteOptions {
  /** 出计划要用的全部输入；还选不齐时传 `null`。 */
  inputs: readonly unknown[] | null;
  load: () => Promise<ChangePlanExt>;
  /** 调用方已经出好的第一份计划；换选项或重算时才走 `load`。 */
  initialPlan?: ChangePlanExt;
  /** 计划里没有要写的东西时，主按钮旁写的原因。 */
  emptyReason?: (plan: ChangePlanExt) => string;
  /** 应用时发现文件变了或预览过期。 */
  onStale?: () => void;
  /** 过期之后新清单算出来了。 */
  onReplanned?: () => void;
  /** 用户自己选的东西。它变了，上一次的失败提示就收起。 */
  choiceKey: string;
  /** 失败提示的主语，例如「处理 tdd 的本地改动失败」。 */
  subject: string;
  scope: WriteInvalidationScope;
  onClose: () => void;
  /** `open` 为假表示写的过程中弹窗已经被换掉了。 */
  onApplied: (applied: Applied, plan: ChangePlanExt, open: boolean) => void;
}

export function usePlanWrite({
  inputs,
  load,
  initialPlan,
  emptyReason,
  onStale,
  onReplanned,
  choiceKey,
  subject,
  scope,
  onClose,
  onApplied,
}: PlanWriteOptions) {
  const client = useQueryClient();
  const writeBlock = useWriteBlock();
  const [instance] = useState(() => nextInstance++);
  const [round, setRound] = useState(0);
  const [submitting, setSubmitting] = useState(false);
  const live = writeBlock === null && inputs !== null ? JSON.stringify(inputs) : null;

  // 输入每变一次换一个代号：A → B → A 也重新出计划，不拿缓存里的旧计划。
  // 写的过程中停在正在写的那一份上，不重新出计划。
  const generation = useRef({ signature: live, value: 0 });
  if (!submitting && generation.current.signature !== live) {
    generation.current = { signature: live, value: generation.current.value + 1 };
  }
  const { signature } = generation.current;

  // `initialPlan` 只顶替第一次出计划，之后的每一次都重新问内核。
  const first = useRef<number | null>(null);
  if (signature !== null && first.current === null) first.current = generation.current.value;
  const initial = round === 0 && generation.current.value === first.current;

  const query = useQuery({
    queryKey: ["workflow-plan", instance, generation.current.value, round],
    queryFn: load,
    enabled: signature !== null && !submitting,
    initialData: initial ? initialPlan : undefined,
    retry: false,
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
  });

  const computing = signature !== null && (query.isFetching || (!query.data && !query.isError));
  const plan = signature !== null && !computing && !query.isError ? query.data : undefined;
  const empty = plan !== undefined && plan.changes.length === 0 && !plan.writesKeychain;

  const [failure, setFailure] = useState<{ choiceKey: string; message: ReactNode } | null>(null);
  // 失败记在出错那一刻的选项上：写的过程中选项变了也照样显示。
  const latestChoice = useRef(choiceKey);
  latestChoice.current = choiceKey;
  const running = useRef(false);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const replanned = useRef(onReplanned);
  replanned.current = onReplanned;
  const afterStale = useRef(false);
  useEffect(() => {
    if (!afterStale.current || !plan) return;
    afterStale.current = false;
    replanned.current?.();
  }, [plan]);

  const apply = async () => {
    if (running.current || !plan || plan.blocked || empty) return;
    running.current = true;
    setSubmitting(true);
    setFailure(null);
    try {
      const applied = await kernel.applyPlan(plan);
      // 弹窗已经被关掉时不再调 `onClose`，免得关掉后来打开的弹窗。
      const open = mounted.current;
      if (open) onClose();
      onApplied(applied, plan, open);
      void invalidateAfterWrite(client, scope);
    } catch (error) {
      const stale =
        error instanceof IpcError &&
        (error.code === "stale-plan" || error.code === "plan-not-found");
      const message = stale
        ? `${error.code === "stale-plan" ? "文件在预览之后变了" : "这份预览已经过期"}，没有写入。`
        : `${describeWriteFailure(subject, error)}。`;
      if (mounted.current) {
        setFailure({
          choiceKey: latestChoice.current,
          message: (
            <>
              {message}正在按现在的文件重新生成变更清单，核对后再确认。
              {stale ? (
                <span className="mt-0.5 block break-all text-tx-2">{errorText(error)}</span>
              ) : null}
            </>
          ),
        });
        if (stale) {
          afterStale.current = true;
          onStale?.();
        }
        // 内核的计划只能应用一次，失败后一律换新的。
        setRound((r) => r + 1);
      } else {
        useToast.getState().showError(describeWriteFailure(subject, error));
      }
      void invalidateAfterWrite(client, scope);
    } finally {
      running.current = false;
      if (mounted.current) setSubmitting(false);
    }
  };

  const error: DialogError | null =
    failure && failure.choiceKey === choiceKey ? { message: failure.message } : null;

  /** 主按钮。`waiting` 是弹窗自己的前置条件，例如「先选一种处理方式」。 */
  const primaryAction = (label: ReactNode, waiting?: string | null): DialogPrimaryAction => {
    const reason =
      writeBlock ??
      waiting ??
      (signature === null
        ? "需要的信息还没读到"
        : computing
          ? "变更清单生成后才能写入"
          : !plan
            ? "变更清单未生成"
            : plan.blocked
              ? "当前变更不能写入，原因见上方提示"
              : empty
                ? (emptyReason?.(plan) ?? "没有要写入的内容")
                : null);
    return {
      label,
      busyLabel: "写入中…",
      busy: submitting,
      disabled: reason !== null,
      disabledReason: reason ?? undefined,
      onAction: () => void apply(),
    };
  };

  /** 主按钮旁要写明的后果：不能撤销、钥匙串条目不随回滚删除。 */
  const consequence = (irreversible?: string | null): ReactNode => {
    const undo = irreversible ?? (plan?.irrevocable ? "这次写入不能用快照撤销" : null);
    const keychain =
      plan?.writesKeychain && !plan.notes.some((n) => n.text.includes(KEYCHAIN_NOTE))
        ? "钥匙串条目不随文件回滚删除"
        : null;
    if (!undo && !keychain) return null;
    return (
      <div data-testid="irreversible-note" className="text-warn">
        {[undo, keychain].filter(Boolean).join("；")}
      </div>
    );
  };

  return {
    plan,
    computing,
    empty,
    submitting,
    writeBlock,
    idle: signature === null,
    planError: signature !== null && !computing && query.isError ? query.error : undefined,
    replan: () => setRound((r) => r + 1),
    error,
    primaryAction,
    consequence,
  };
}

export type PlanWrite = ReturnType<typeof usePlanWrite>;

const NOTE_TONE = { danger: "danger", warning: "warn" } as const;

function Notes({ notes }: { notes: readonly PlanNote[] }) {
  const unique = [...new Map(notes.map((n) => [`${n.tone}:${n.text}`, n])).values()];
  return unique.map((n) =>
    n.tone === "info" ? (
      <p key={`${n.tone}:${n.text}`} className="m-0 break-words text-[12px] text-tx-2">
        {n.text}
      </p>
    ) : (
      <NoticeRow key={`${n.tone}:${n.text}`} tone={NOTE_TONE[n.tone]}>
        {n.text}
      </NoticeRow>
    ),
  );
}

/** 计划提示加清单。清单只来自内核；没算出来时只说在算，不放占位。 */
export function PlanSection({
  flow,
  idle,
  hideNote,
  extraNotes,
  emptyText,
}: {
  flow: PlanWrite;
  /** 还选不齐时写什么。 */
  idle?: string;
  /** 弹窗里已经单独列出的提示，不再重复。 */
  hideNote?: (note: PlanNote) => boolean;
  /** 弹窗自己补的提示，排在内核提示后面。 */
  extraNotes?: readonly PlanNote[];
  /** 计划里没有要写的东西时写什么。 */
  emptyText?: string;
}) {
  // 不能写入时内核也不出计划；原因写在主按钮旁。
  if (flow.writeBlock) return null;
  if (flow.idle) {
    return idle ? <p className="m-0 text-[12px] text-tx-2">{idle}</p> : null;
  }
  const notes = [...(flow.plan?.notes.filter((n) => !hideNote?.(n)) ?? []), ...(extraNotes ?? [])];
  return (
    <section aria-label="会写入的内容" className="flex flex-col gap-2">
      <Notes notes={notes} />
      <strong className="text-[12.5px] text-tx-1">会写入</strong>
      {flow.empty ? (
        <p className="m-0 text-[12px] text-tx-2">{emptyText ?? "没有列出要写入的内容"}</p>
      ) : (
        <ChangeSummary
          changes={flow.plan?.changes}
          loading={flow.computing}
          error={flow.planError}
          onRetry={flow.replan}
        />
      )}
    </section>
  );
}
