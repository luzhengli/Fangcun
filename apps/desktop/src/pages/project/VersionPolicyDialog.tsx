import { useState } from "react";
import { PlanSection, usePlanWrite } from "@/components/modals/workflow/planWrite";
import { showWritten } from "@/components/modals/workflow/success";
import { Button } from "@/components/ui/Button";
import { ChoiceCard } from "@/components/ui/Card";
import { ModalDialog } from "@/components/ui/Dialog";
import { kernel } from "@/ipc/commands";
import type { EffectiveItemExt } from "@/ipc/types";

/** 清单里现在写的策略。完整提交号只显示前 7 位。 */
function currentPolicy(item: EffectiveItemExt): string {
  if (item.pin) {
    return `固定 ${/^[0-9a-f]{40}$/.test(item.pin) ? item.pin.slice(0, 7) : item.pin}`;
  }
  return item.track ? `跟随 ${item.track} 分支` : "没有固定版本，也没有指定分支";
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

  // 固定要用锁里记的提交号：行上显示的版本是内容哈希，写进 `pin` 内核认不出来。
  const commit = item.lockedCommit ?? null;
  const branch = item.track ?? "main";
  const pick = picked ?? (item.track || !commit ? "track" : "pin");
  const policy =
    pick === "track"
      ? ({ policy: "track", value: branch } as const)
      : commit
        ? ({ policy: "pin", value: commit } as const)
        : null;

  const flow = usePlanWrite({
    inputs: policy ? [projectRoot, item.name, policy] : null,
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
      subtitle={`现在：${currentPolicy(item)}`}
      footerLeft={flow.consequence() ?? "写前自动保留快照"}
      footerRight={
        <Button disabled={flow.submitting} onClick={onClose}>
          取消
        </Button>
      }
      primaryAction={flow.primaryAction("保存策略")}
      error={flow.error}
    >
      <fieldset disabled={flow.submitting} className="m-0 flex flex-col gap-[7px] border-0 p-0">
        <legend className="sr-only">版本策略</legend>
        <ChoiceCard
          radioName="policy-pick"
          selected={pick === "pin"}
          disabled={!commit}
          onClick={() => setPicked("pin")}
        >
          <div>
            <div className="text-[13px] font-semibold text-tx-1">
              固定当前版本{commit ? `（${commit.slice(0, 7)}）` : ""}
            </div>
            <div className="mt-0.5 text-[12px] text-tx-2">
              {commit ? "停在这个提交，手动改才会变。" : "版本锁里没有这一项的提交号，不能固定。"}
            </div>
          </div>
        </ChoiceCard>

        <ChoiceCard
          radioName="policy-pick"
          selected={pick === "track"}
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
