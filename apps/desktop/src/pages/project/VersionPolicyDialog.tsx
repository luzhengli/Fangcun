import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { NoticeRow } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { ChoiceCard } from "@/components/ui/Card";
import { ChangeSummary } from "@/components/ui/ChangeSummary";
import { ModalDialog } from "@/components/ui/Dialog";
import { IpcError } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import { invalidateAfterWrite, useManifestView } from "@/ipc/queries";
import type { EffectiveItemExt, ManifestView } from "@/ipc/types";
import { describeWriteFailure, errorText } from "@/lib/format";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";

/**
 * 清单视图里这一项现在的版本策略。固定要用锁里记的提交号：行上显示的版本是内容哈希，
 * 写进 `pin` 内核认不出来。
 */
export function readVersionInfo(
  view: ManifestView | null,
  name: string,
  fallback: string | null,
): { policy: string | null; branch: string | null; commit: string | null } {
  const rowsOf = (file: string, title?: string) =>
    (view?.files.find((f) => f.name === file)?.sections ?? [])
      .filter((s) => !title || s.title === title)
      .flatMap((s) => s.rows)
      .filter((r) => r.cells[0] === name);

  const policy = rowsOf("fangcun.toml", "Skills")[0]?.cells[2] ?? null;
  const branch = /^跟随 (.+) 分支$/.exec(policy ?? "")?.[1] ?? null;
  const locked = rowsOf("fangcun.lock")
    .map((r) => r.cells[1]?.split("→").pop()?.trim() ?? "")
    .find((v) => /^[0-9a-f]{7,}$/.test(v));
  // 清单视图里没有锁这张卡时（示例数据）才用行上的版本；没读到时什么都不用。
  const hasLockCard = view?.files.some((f) => f.name === "fangcun.lock") ?? false;
  const commit = view === null ? null : hasLockCard ? (locked ?? null) : fallback;
  return { policy, branch, commit };
}

/** 改一项资产的版本策略：选好、看内核算出的清单、确认后应用同一份计划。 */
export function VersionPolicyDialog({
  projectRoot,
  item,
  readOnly,
  onClose,
}: {
  projectRoot: string;
  item: EffectiveItemExt;
  readOnly: boolean;
  onClose: () => void;
}) {
  const client = useQueryClient();
  const openModal = useModals((s) => s.openModal);
  const showToast = useToast((s) => s.show);
  const [picked, setPicked] = useState<"pin" | "track" | null>(null);
  const [saving, setSaving] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);

  const manifest = useManifestView(projectRoot, true);
  const loaded = manifest.data !== undefined;
  const info = readVersionInfo(manifest.data ?? null, item.name, item.version);
  const branch = info.branch ?? "main";
  const pick = picked ?? (info.branch || !info.commit ? "track" : "pin");
  const policy =
    pick === "track"
      ? ({ policy: "track", value: branch } as const)
      : info.commit
        ? ({ policy: "pin", value: info.commit } as const)
        : null;

  const planQuery = useQuery({
    queryKey: ["version-policy-plan", projectRoot, item.name, policy],
    queryFn: () =>
      kernel.planSync(
        projectRoot,
        policy ? [{ op: "setVersion", kind: item.kind, name: item.name, policy }] : [],
      ),
    enabled: loaded && policy !== null && !readOnly,
    retry: false,
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
  });
  const plan = planQuery.isFetching || planQuery.isError ? undefined : planQuery.data;

  const disabledReason = readOnly
    ? "只读模式下不能写入"
    : !plan
      ? planQuery.isError || manifest.isError
        ? "没有可应用的计划"
        : "正在计算会改哪些文件"
      : plan.blocked
        ? "这份计划不能应用，原因见上"
        : plan.changes.length === 0
          ? "清单已经是这个策略，没有要写的"
          : undefined;

  const choose = (next: "pin" | "track") => {
    setFailure(null);
    setPicked(next);
  };

  const save = async () => {
    if (!plan || disabledReason) return;
    setSaving(true);
    setFailure(null);
    try {
      const applied = await kernel.applyPlan(plan);
      await invalidateAfterWrite(client, { project: projectRoot, kind: "sync" });
      onClose();
      const snapshot = applied.snapshots[0];
      showToast(
        `✓ 已保存 ${item.name} 版本策略${snapshot === undefined ? "" : ` · 快照 #${snapshot}`}`,
        plan.irrevocable
          ? undefined
          : {
              actionLabel: "预览撤销",
              onAction: () =>
                openModal({
                  kind: "rollback-preview",
                  recordId: applied.record,
                  title: plan.title,
                }),
            },
      );
    } catch (err) {
      if (err instanceof IpcError && err.code === "stale-plan") {
        setFailure("文件在预览之后变了。下面是重新算出的清单，再看一遍后保存。");
        void planQuery.refetch();
      } else {
        setFailure(describeWriteFailure(`保存 ${item.name} 版本策略失败`, err));
      }
    } finally {
      setSaving(false);
    }
  };

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      compact
      title={`版本策略 · ${item.name}`}
      subtitle={info.policy ? `现在：${info.policy}` : undefined}
      footerLeft={plan?.irrevocable ? "这次写入不能撤销" : "写前自动保留快照"}
      footerRight={<Button onClick={onClose}>取消</Button>}
      primaryAction={{
        label: "保存策略",
        busyLabel: "写入中…",
        busy: saving,
        disabled: Boolean(disabledReason),
        disabledReason,
        onAction: () => void save(),
      }}
      error={failure ? { message: failure } : null}
    >
      {manifest.isError ? (
        <NoticeRow
          tone="danger"
          density="compact"
          role="alert"
          action={
            <Button size="sm" onClick={() => void manifest.refetch()}>
              重试
            </Button>
          }
        >
          读取项目清单失败：{errorText(manifest.error)}
        </NoticeRow>
      ) : null}

      <div className="flex flex-col gap-[7px]">
        <ChoiceCard
          radioName="policy-pick"
          selected={loaded && pick === "pin"}
          disabled={!info.commit}
          onClick={() => choose("pin")}
        >
          <div>
            <div className="text-[13px] font-semibold text-tx-1">
              固定当前版本{info.commit ? `（${info.commit}）` : ""}
            </div>
            <div className="mt-0.5 text-[12px] text-tx-2">
              {!loaded
                ? manifest.isError
                  ? "版本锁没读到"
                  : "正在读取版本锁"
                : info.commit
                  ? "停在这个提交，手动改才会变。"
                  : "版本锁里没有这一项的提交号，不能固定。"}
            </div>
          </div>
        </ChoiceCard>

        <ChoiceCard
          radioName="policy-pick"
          selected={loaded && pick === "track"}
          onClick={() => choose("track")}
        >
          <div>
            <div className="text-[13px] font-semibold text-tx-1">跟随 {branch} 分支</div>
            <div className="mt-0.5 text-[12px] text-tx-2">分支有新提交时提醒，确认后才升级。</div>
          </div>
        </ChoiceCard>
      </div>

      {!manifest.isError && !readOnly && policy ? (
        <ChangeSummary
          changes={plan?.changes}
          loading={!loaded || planQuery.isFetching}
          error={planQuery.error}
          onRetry={() => void planQuery.refetch()}
        />
      ) : null}

      {(plan?.notes ?? []).map((note) =>
        note.tone === "info" ? (
          <div key={note.text} className="text-[12px] text-tx-2">
            {note.text}
          </div>
        ) : (
          <NoticeRow
            key={note.text}
            tone={note.tone === "danger" ? "danger" : "warn"}
            density="compact"
          >
            {note.text}
          </NoticeRow>
        ),
      )}
    </ModalDialog>
  );
}
