import { useState } from "react";
import { NoticeRow, Pill } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { ChoiceCard, DiffBox } from "@/components/ui/Card";
import { ModalDialog } from "@/components/ui/Dialog";
import { EmptyState } from "@/components/ui/EmptyState";
import { QueryState } from "@/components/ui/QueryState";
import { kernel } from "@/ipc/commands";
import { useEffectiveContext } from "@/ipc/queries";
import type { DriftChoice } from "@/ipc/types";
import { agentDisplayName } from "@/lib/format";
import type { WriteResult } from "@/state/modals";
import { useUi } from "@/state/ui";
import { diffEntries } from "./diff";
import { PlanSection, usePlanWrite } from "./planWrite";
import { showWritten } from "./success";

const ACTION_LABEL: Record<DriftChoice, string> = {
  promote: "写回源仓库",
  discard: "还原锁定版",
  fork: "转为项目独立文件",
};

export interface DriftModalProps {
  projectRoot: string;
  asset: string;
  itemName: string;
  onClose: () => void;
  onApplied?: (result: WriteResult) => void;
}

/** 本地已改三选一（6.1、F4）：三项都不预选，顺序固定；选了才出计划，确认后才写。 */
export function DriftModal({ projectRoot, asset, itemName, onClose, onApplied }: DriftModalProps) {
  const tool = useUi((s) => s.tool);
  const ctxQuery = useEffectiveContext(projectRoot, tool);
  const [choice, setChoice] = useState<DriftChoice | null>(null);

  const item = ctxQuery.data?.items.find(
    (i) => i.drift && (i.name === asset || i.name === itemName),
  );
  const drift = item?.drift;

  const flow = usePlanWrite({
    inputs: choice && drift ? [projectRoot, asset, choice] : null,
    load: () => kernel.planDrift(projectRoot, asset, choice ?? "discard"),
    choiceKey: choice ?? "",
    subject: `处理 ${itemName} 的本地改动失败`,
    scope: { project: projectRoot, kind: "drift" },
    onClose,
    onApplied: (applied, plan) => {
      const done =
        choice === "promote"
          ? `已把 ${itemName} 写回源仓库（时光机里可复制回退命令）`
          : choice === "discard"
            ? `已把 ${itemName} 还原为锁定版`
            : `已把 ${itemName} 转为项目独立文件`;
      const result = showWritten(done, applied, plan);
      onApplied?.(result);
    },
  });

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open && !flow.submitting) onClose();
      }}
      title={`处理本地改动 · ${itemName}`}
      subtitle={
        ctxQuery.data && drift ? `${ctxQuery.data.projectName} · ${drift.summary}` : undefined
      }
      footerLeft={flow.consequence(
        choice === "promote" ? "写回源仓库会产生提交，不能用快照撤销" : null,
      )}
      footerRight={
        <Button disabled={flow.submitting} onClick={onClose}>
          取消
        </Button>
      }
      primaryAction={flow.primaryAction(
        choice ? ACTION_LABEL[choice] : "写入",
        !ctxQuery.data
          ? "本地改动还没有读到"
          : !drift
            ? "没有可处理的本地改动"
            : choice
              ? null
              : "先选一种处理方式",
      )}
      error={flow.error}
    >
      <QueryState
        query={ctxQuery}
        loadingText="正在读取本地改动…"
        errorTitle="读取本地改动失败"
        isEmpty={() => !drift}
        empty={<EmptyState title={`${agentDisplayName(tool)} 下没有找到 ${itemName} 的本地改动`} />}
      >
        {() =>
          drift ? (
            <>
              {drift.shared && drift.others.length > 0 ? (
                <NoticeRow tone="warn">
                  本机软链模式：改到的是资产库里的正本。同样用这一项的项目还有 {drift.others.length}{" "}
                  个：{drift.others.join("、")}。链到正本的会一起变。
                </NoticeRow>
              ) : null}
              {!drift.original ? (
                <p className="m-0 text-[12px] text-tx-2">
                  取不回锁定版原文，差异里每个文件都按新增列出。
                </p>
              ) : null}
              {drift.files.length > 0 ? (
                <DiffBox lines={diffEntries(drift.files)} className="shrink-0" />
              ) : null}

              <fieldset
                disabled={flow.submitting}
                className="m-0 flex flex-col gap-[7px] border-0 p-0"
              >
                <legend className="sr-only">处理方式</legend>
                <Option
                  value="promote"
                  choice={choice}
                  onPick={setChoice}
                  disabledReason={drift.promoteBlocked}
                  title={`写回源仓库${item?.source ? `（${item.source}）` : ""}`}
                  tag={<Pill variant="warn">不能撤销</Pill>}
                  desc="改动写进来源目录，并在它当前分支上生成一次提交，不能用快照撤销。"
                />
                <Option
                  value="discard"
                  choice={choice}
                  onPick={setChoice}
                  disabledReason={drift.original ? null : "取不回锁定版原文，不能还原"}
                  title={`还原锁定版（${drift.locked}）`}
                  tag={<Pill variant="ok">可撤销</Pill>}
                  desc="文件还原为锁定版，现在的改动存进快照。"
                />
                <Option
                  value="fork"
                  choice={choice}
                  onPick={setChoice}
                  title="转为项目独立文件"
                  tag={<Pill variant="ok">可撤销</Pill>}
                  desc="保留现在的内容，从清单和锁里去掉这一项，作为项目普通文件随 Git 提交，不再跟随来源。"
                />
              </fieldset>

              <PlanSection flow={flow} idle="选一种处理方式后列出会写入的内容。" />
            </>
          ) : null
        }
      </QueryState>
    </ModalDialog>
  );
}

function Option({
  value,
  choice,
  onPick,
  disabledReason,
  title,
  tag,
  desc,
}: {
  value: DriftChoice;
  choice: DriftChoice | null;
  onPick: (value: DriftChoice) => void;
  disabledReason?: string | null;
  title: string;
  tag: React.ReactNode;
  desc: string;
}) {
  return (
    <ChoiceCard
      radioName="drift-choice"
      selected={choice === value}
      disabled={Boolean(disabledReason)}
      onClick={() => onPick(value)}
    >
      <div className="min-w-0">
        <div className="flex flex-wrap items-center gap-1.5 text-[13px] font-semibold text-tx-1">
          <span>{title}</span>
          {tag}
        </div>
        <div className="mt-0.5 text-[12px] text-tx-2">{disabledReason || desc}</div>
      </div>
    </ChoiceCard>
  );
}
