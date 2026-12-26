import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { useNavigate } from "react-router";
import { NoticeRow } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { CardBox, ChoiceCard } from "@/components/ui/Card";
import { ModalDialog } from "@/components/ui/Dialog";
import { InfoPopover } from "@/components/ui/InfoPopover";
import { keepToastOnNavigate } from "@/components/ui/Toast";
import { kernel } from "@/ipc/commands";
import { keys } from "@/ipc/queries";
import type { SyncMode } from "@/ipc/types";
import { errorText } from "@/lib/format";
import { projectPath } from "@/shell/nav";
import { PlanSection, usePlanWrite } from "./planWrite";
import { showWritten } from "./success";

const MODE_NAME: Record<SyncMode, string> = {
  link: "本机软链（技能不进 Git）",
  vendor: "拷入仓库（技能进 Git）",
};

const MODE_DESC: Record<SyncMode, string> = {
  link: "项目里放指向资产库的软链，清单与锁仍随 Git 提交。",
  vendor: "实体文件随仓库提交，没装方寸的机器也能直接用。",
};

export interface OnboardModalProps {
  projectRoot: string;
  projectName: string;
  projectPathDisplay: string;
  onClose: () => void;
}

/** 接入项目：清单只来自内核的 `plan_init`，包括记下的本机来源和迁入钥匙串的项。 */
export function OnboardModal({
  projectRoot,
  projectName,
  projectPathDisplay,
  onClose,
}: OnboardModalProps) {
  const navigate = useNavigate();
  const suggestQuery = useQuery({
    queryKey: keys.suggestMode(projectRoot),
    queryFn: () => kernel.suggestMode(projectRoot),
    retry: false,
  });
  const suggestion = suggestQuery.data;
  const [picked, setPicked] = useState<SyncMode | null>(null);
  const [advanced, setAdvanced] = useState(false);
  const mode = picked ?? suggestion?.mode ?? null;
  const open = advanced || suggestQuery.isError;

  const flow = usePlanWrite({
    inputs: mode ? [projectRoot, mode] : null,
    load: () => kernel.planInit(projectRoot, mode ?? "vendor"),
    choiceKey: mode ?? "",
    subject: `接入 ${projectName} 失败`,
    scope: { project: projectRoot, kind: "register" },
    onClose,
    onApplied: (applied, plan, stillOpen) => {
      const message = `已接入 ${projectName}`;
      // 写的过程中弹窗被别的弹窗换掉了：不跳转，只报结果。
      if (!stillOpen) {
        showWritten(message, applied, plan);
        return;
      }
      const to = projectPath(projectRoot);
      navigate(to);
      showWritten(message, applied, plan);
      keepToastOnNavigate(to);
    },
  });

  return (
    <ModalDialog
      open
      onOpenChange={(next) => {
        if (!next && !flow.submitting) onClose();
      }}
      title={`接入项目 · ${projectName}`}
      subtitle={projectPathDisplay}
      footerLeft={flow.consequence()}
      footerRight={
        <Button disabled={flow.submitting} onClick={onClose}>
          取消
        </Button>
      }
      primaryAction={flow.primaryAction(`确认接入 ${projectName}`, mode ? null : "先定同步方式")}
      error={flow.error}
    >
      {suggestQuery.isError ? (
        <NoticeRow
          tone="warn"
          role="alert"
          action={
            <Button size="sm" onClick={() => void suggestQuery.refetch()}>
              重试
            </Button>
          }
        >
          读取建议的同步方式失败：{errorText(suggestQuery.error)}。可以直接选一种。
        </NoticeRow>
      ) : null}

      <CardBox className="shrink-0">
        <div className="flex flex-wrap items-center justify-between gap-2.5">
          <div>
            <div className="flex items-center gap-1.5 text-[13px] font-semibold text-tx-1">
              <span>
                同步方式：
                {mode ? MODE_NAME[mode] : suggestQuery.isError ? "未选" : "正在判断…"}
              </span>
              <InfoPopover label="两种同步方式的区别">
                <div>
                  <strong>本机软链</strong>：{MODE_DESC.link}
                </div>
                <div>
                  <strong>拷入仓库</strong>：{MODE_DESC.vendor}
                </div>
              </InfoPopover>
            </div>
            {suggestion ? (
              <div className="mt-0.5 text-[12px] text-tx-3">
                建议{suggestion.mode === "link" ? "本机软链" : "拷入仓库"}
                {suggestion.committers > 0 ? ` · git 历史里 ${suggestion.committers} 位提交者` : ""}
              </div>
            ) : null}
          </div>
          {suggestQuery.isError ? null : (
            <Button size="sm" variant="quiet" onClick={() => setAdvanced((v) => !v)}>
              {advanced ? "收起" : "修改"}
            </Button>
          )}
        </div>

        {open ? (
          <fieldset disabled={flow.submitting} className="m-0 flex flex-col gap-[7px] border-0 p-0">
            <legend className="sr-only">同步方式</legend>
            {(["link", "vendor"] as const).map((value) => (
              <ChoiceCard
                key={value}
                radioName="onboard-mode"
                selected={mode === value}
                onClick={() => setPicked(value)}
              >
                <div>
                  <div className="text-[13px] font-semibold text-tx-1">{MODE_NAME[value]}</div>
                  <div className="mt-0.5 text-[12px] text-tx-2">{MODE_DESC[value]}</div>
                </div>
              </ChoiceCard>
            ))}
          </fieldset>
        ) : null}
      </CardBox>

      <PlanSection flow={flow} />
    </ModalDialog>
  );
}
