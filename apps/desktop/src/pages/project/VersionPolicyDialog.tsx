import { useState } from "react";
import { PlanSection, usePlanWrite } from "@/components/modals/workflow/planWrite";
import { showWritten } from "@/components/modals/workflow/success";
import { NoticeRow } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { ChoiceCard } from "@/components/ui/Card";
import { ModalDialog } from "@/components/ui/Dialog";
import { kernel } from "@/ipc/commands";
import { useManifestView } from "@/ipc/queries";
import type { EffectiveItemExt, ManifestView } from "@/ipc/types";
import { errorText } from "@/lib/format";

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
  onClose,
}: {
  projectRoot: string;
  item: EffectiveItemExt;
  onClose: () => void;
}) {
  const [picked, setPicked] = useState<"pin" | "track" | null>(null);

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

  const flow = usePlanWrite({
    inputs: loaded && policy ? [projectRoot, item.name, policy] : null,
    load: () =>
      kernel.planSync(
        projectRoot,
        policy ? [{ op: "setVersion", kind: item.kind, name: item.name, policy }] : [],
      ),
    emptyReason: () => "清单已经是这个策略，没有要写的",
    choiceKey: pick,
    subject: `保存 ${item.name} 版本策略失败`,
    scope: { project: projectRoot, kind: "sync" },
    onClose,
    onApplied: (applied, plan) => showWritten(`已保存 ${item.name} 版本策略`, applied, plan),
  });

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open && !flow.submitting) onClose();
      }}
      compact
      title={`版本策略 · ${item.name}`}
      subtitle={info.policy ? `现在：${info.policy}` : undefined}
      footerLeft={flow.consequence() ?? "写前自动保留快照"}
      footerRight={
        <Button disabled={flow.submitting} onClick={onClose}>
          取消
        </Button>
      }
      primaryAction={flow.primaryAction(
        "保存策略",
        manifest.isError ? "没有读到项目清单" : loaded ? null : "正在读取版本锁",
      )}
      error={flow.error}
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

      <fieldset disabled={flow.submitting} className="m-0 flex flex-col gap-[7px] border-0 p-0">
        <legend className="sr-only">版本策略</legend>
        <ChoiceCard
          radioName="policy-pick"
          selected={loaded && pick === "pin"}
          disabled={!info.commit}
          onClick={() => setPicked("pin")}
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
          onClick={() => setPicked("track")}
        >
          <div>
            <div className="text-[13px] font-semibold text-tx-1">跟随 {branch} 分支</div>
            <div className="mt-0.5 text-[12px] text-tx-2">分支有新提交时提醒，确认后才升级。</div>
          </div>
        </ChoiceCard>
      </fieldset>

      <PlanSection flow={flow} emptyText="清单已经是这个策略，没有要写的" />
    </ModalDialog>
  );
}
