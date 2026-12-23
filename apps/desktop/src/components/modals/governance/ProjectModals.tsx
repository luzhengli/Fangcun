import { useState } from "react";
import { useNavigate } from "react-router";
import { Button } from "@/components/ui/Button";
import { CardBox } from "@/components/ui/Card";
import { keepToastOnNavigate } from "@/components/ui/Toast";
import { kernel } from "@/ipc/commands";
import { useProjects } from "@/ipc/queries";
import type { AssetKind, SyncMode } from "@/ipc/types";
import { projectPath, WELCOME_PATH } from "@/shell/nav";
import { useDrafts } from "@/state/drafts";
import { useWriteBlock } from "../workflow/planWrite";
import { showWritten } from "../workflow/success";
import { PlanDialog } from "./planFlow";

const MODE_LABEL: Record<SyncMode, string> = {
  link: "本机软链（技能不进 Git，队友用方寸同步）",
  vendor: "拷入仓库（技能进 Git，免装方寸可用）",
};

export function ModeSwitchModal({
  projectRoot,
  projectName,
  currentMode,
  onClose,
}: {
  projectRoot: string;
  projectName: string;
  currentMode: SyncMode;
  onClose: () => void;
}) {
  const nextMode: SyncMode = currentMode === "link" ? "vendor" : "link";

  return (
    <PlanDialog
      compact
      title={`切换同步方式 · ${projectName}`}
      planKey={["mode", projectRoot, nextMode]}
      getPlan={() => kernel.planSync(projectRoot, [{ op: "setMode", mode: nextMode }])}
      primaryLabel="切换"
      failureSubject={`切换 ${projectName} 的同步方式失败`}
      scope={{ project: projectRoot, kind: "sync" }}
      onApplied={(applied, plan) => showWritten(`已切换 ${projectName} 的同步方式`, applied, plan)}
      onClose={onClose}
    >
      <p className="m-0 text-[12.5px] text-tx-1">切换为{MODE_LABEL[nextMode]}。</p>
    </PlanDialog>
  );
}

export function RemoveItemModal({
  projectRoot,
  projectName,
  assetKind,
  assetName,
  onClose,
}: {
  projectRoot: string;
  projectName: string;
  assetKind: AssetKind;
  assetName: string;
  onClose: () => void;
}) {
  return (
    <PlanDialog
      compact
      title={`从 ${projectName} 移除 ${assetName}`}
      planKey={["remove", projectRoot, assetKind, assetName]}
      getPlan={() =>
        kernel.planSync(projectRoot, [{ op: "remove", kind: assetKind, name: assetName }])
      }
      primaryLabel="移除"
      tone="danger"
      failureSubject={`移除 ${assetName} 失败`}
      scope={{ project: projectRoot, kind: "sync" }}
      onApplied={(applied, plan) =>
        showWritten(`已从 ${projectName} 移除 ${assetName}`, applied, plan)
      }
      onClose={onClose}
    >
      <p className="m-0 text-[12.5px] text-tx-1">
        从项目清单里去掉它，清理方寸写入的文件；本机资产库里的正本保留。
      </p>
    </PlanDialog>
  );
}

export function UnregisterModal({
  projectRoot,
  projectName,
  projectPathDisplay,
  onClose,
}: {
  projectRoot: string;
  projectName: string;
  projectPathDisplay: string;
  onClose: () => void;
}) {
  const navigate = useNavigate();
  const projects = useProjects().data;
  const clearDraft = useDrafts((s) => s.clearProject);

  return (
    <PlanDialog
      compact
      title={`将 ${projectName} 移出管理列表`}
      planKey={["unregister", projectRoot]}
      getPlan={() => kernel.planUnregisterProject(projectRoot)}
      primaryLabel="移出管理列表"
      tone="danger"
      failureSubject={`移出 ${projectName} 失败`}
      scope={{ project: projectRoot, kind: "register" }}
      onApplied={(applied, plan, open) => {
        const next = projects?.find((p) => p.registered && !p.missing && p.id !== projectRoot);
        const to = next ? projectPath(next.id) : WELCOME_PATH;
        const message = `已将 ${projectName} 移出管理列表`;
        clearDraft(projectRoot);
        // 写的过程中弹窗被别的弹窗换掉了：不跳转，只报结果。
        if (!open) {
          showWritten(message, applied, plan);
          return;
        }
        navigate(to);
        showWritten(message, applied, plan);
        keepToastOnNavigate(to);
      }}
      onClose={onClose}
    >
      <p className="m-0 text-[12.5px] text-tx-1">
        只取消接入，不删除项目目录里的任何文件，包括 fangcun.toml、fangcun.lock 和工具配置。
      </p>
      <CardBox className="text-[12.5px] text-tx-2">
        <div>
          项目目录：<code className="break-all font-mono text-tx-1">{projectPathDisplay}</code>
        </div>
      </CardBox>
    </PlanDialog>
  );
}

const MIN_BUDGET = 2000;
const PRESETS = [12000, 20000, 30000];

export function BudgetModal({
  projectRoot,
  projectName,
  currentBudget,
  onClose,
}: {
  projectRoot: string;
  projectName: string;
  currentBudget: number;
  onClose: () => void;
}) {
  const writeBlock = useWriteBlock();
  const setBudget = useDrafts((s) => s.setBudget);
  const draftBudget = useDrafts((s) => s.byProject[projectRoot]?.budget);
  const [value, setValue] = useState(String(currentBudget));

  const parsed = /^\d+$/.test(value.trim()) ? Number(value) : Number.NaN;
  const notReady = !(parsed >= MIN_BUDGET)
    ? `填一个不小于 ${MIN_BUDGET} 的整数`
    : parsed === currentBudget
      ? "和现在的上限相同"
      : null;

  return (
    <PlanDialog
      compact
      title={`调整 ${projectName} 常驻预算`}
      planKey={["budget", projectRoot, parsed]}
      getPlan={() => kernel.planSync(projectRoot, [{ op: "setBudget", budget: parsed }])}
      notReady={notReady}
      primaryLabel="写入"
      failureSubject={`调整 ${projectName} 的预算失败`}
      footerExtra={
        <Button
          disabled={Boolean(writeBlock || notReady)}
          title="先不写入，和别的改动一起在待写入条里提交"
          onClick={() => {
            setBudget(projectRoot, parsed, currentBudget);
            onClose();
          }}
        >
          加入待写入
        </Button>
      }
      scope={{ project: projectRoot, kind: "sync" }}
      onApplied={(applied, plan) => {
        // 这里的 `draftBudget` 是点「写入」时的草稿；写的过程中又加进来的那份不动。
        const current = useDrafts.getState().byProject[projectRoot]?.budget;
        if (current === draftBudget || current === parsed) setBudget(projectRoot, parsed, parsed);
        showWritten(`已调整 ${projectName} 的常驻预算`, applied, plan);
      }}
      onClose={onClose}
    >
      <p className="m-0 text-[12.5px] text-tx-1">只改常驻 token 的参考上限（估算），不增删技能。</p>
      <CardBox>
        <label className="flex items-center gap-2.5">
          <span>预算上限：</span>
          <input
            type="number"
            min={MIN_BUDGET}
            step={1000}
            value={value}
            onChange={(e) => setValue(e.target.value)}
            className="w-[110px] rounded-sm border border-line-2 bg-raised px-2 py-1 font-mono text-[12px] text-tx-1 shadow-1"
          />
          <span className="text-tx-3">tokens</span>
        </label>
        <div className="flex gap-1.5">
          {PRESETS.map((n) => (
            <Button key={n} size="sm" onClick={() => setValue(String(n))}>
              {n / 1000}k
            </Button>
          ))}
        </div>
      </CardBox>
    </PlanDialog>
  );
}
