import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { useNavigate } from "react-router";
import { NoticeRow, Pill } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { CardBox, ChoiceCard, DiffBox, type DiffEntry, FileChangeLine } from "@/components/ui/Card";
import { ModalDialog } from "@/components/ui/Dialog";
import { InfoPopover } from "@/components/ui/InfoPopover";
import { kernel } from "@/ipc/commands";
import {
  invalidateAfterWrite,
  keys,
  useEffectiveContext,
  useGlobalOverview,
  useProjects,
} from "@/ipc/queries";
import type { DriftChoice, FileDiff, SyncMode } from "@/ipc/types";
import {
  isValidSecretRefName,
  looksLikePlaintextSecret,
  mapChangeOp,
  normalizeSecretRefName,
} from "@/lib/format";
import { projectPath } from "@/shell/nav";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";

function fileDiffsToEntries(files: FileDiff[]): DiffEntry[] {
  const entries: DiffEntry[] = [];
  for (const f of files) {
    entries.push({ kind: "hunk", text: `@@ ${f.path} (+${f.added} −${f.removed}) @@` });
    for (const line of f.lines) {
      entries.push({
        kind:
          line.kind === "add"
            ? "add"
            : line.kind === "remove"
              ? "del"
              : line.kind === "hunk"
                ? "hunk"
                : "ctx",
        text: line.text,
      });
    }
  }
  return entries;
}

/* ==================== 1. 接入本地项目 ==================== */
export function OnboardModal({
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
  const client = useQueryClient();
  const showToast = useToast((s) => s.show);
  const openModal = useModals((s) => s.openModal);

  const suggestQuery = useQuery({
    queryKey: keys.suggestMode(projectRoot),
    queryFn: () => kernel.suggestMode(projectRoot),
  });

  const [mode, setMode] = useState<SyncMode>("vendor");
  const [advOpen, setAdvOpen] = useState(false);
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (suggestQuery.data?.mode) setMode(suggestQuery.data.mode);
  }, [suggestQuery.data?.mode]);

  const initPlanQuery = useQuery({
    queryKey: keys.initPlan(projectRoot, mode),
    queryFn: () => kernel.planInit(projectRoot, mode),
    retry: false,
  });

  const initPlan = initPlanQuery.data;
  const initPlanReady =
    Boolean(initPlan) &&
    !initPlanQuery.isLoading &&
    !initPlanQuery.isFetching &&
    !initPlanQuery.isError &&
    !initPlan?.blocked;

  const handleConfirm = async () => {
    if (!initPlanReady || !initPlan) return;
    setSubmitting(true);
    try {
      const applied = await kernel.applyPlan(initPlan);
      await invalidateAfterWrite(client, { project: projectRoot, kind: "register" });
      onClose();
      navigate(projectPath(projectRoot));
      showToast(`✓ 已接入 ${projectName}`, {
        actionLabel: "预览撤销",
        onAction: () =>
          openModal({
            kind: "rollback-preview",
            recordId: applied.record,
            title: initPlan.title,
          }),
      });
    } catch (err) {
      showToast(`接入失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={`接入项目 · ${projectName}`}
      subtitle={`${projectPathDisplay} · 自动识别已有技能、MCP 与规则文件，不改动业务代码`}
      footerLeft="接入后立即进入项目工作台，不改动业务代码"
      footerRight={
        <>
          <Button onClick={onClose}>取消</Button>
          <Button
            variant="primary"
            data-testid="onboard-confirm-btn"
            disabled={submitting || !initPlanReady}
            onClick={() => void handleConfirm()}
          >
            确认接入 {projectName}
          </Button>
        </>
      }
    >
      {initPlanQuery.isError ? (
        <NoticeRow tone="danger">
          无法生成接入预览：
          {initPlanQuery.error instanceof Error
            ? initPlanQuery.error.message
            : String(initPlanQuery.error)}
        </NoticeRow>
      ) : null}

      {(initPlan?.notes ?? []).map((n) => (
        <NoticeRow
          key={`${n.tone}:${n.text}`}
          tone={n.tone === "danger" ? "danger" : n.tone === "warning" ? "warn" : "info"}
        >
          {n.text}
        </NoticeRow>
      ))}
      <CardBox>
        <div className="flex flex-wrap items-center justify-between gap-2.5">
          <div>
            <div className="flex items-center gap-1.5 text-[13px] font-semibold text-tx-1">
              <span>
                协作方式：
                {mode === "link" ? "链接本机库（技能不进 Git）" : "拷入项目仓库（技能进 Git）"}
              </span>
              <InfoPopover label="了解协作方式区别">
                <div>
                  <strong>链接本机库</strong>
                  ：技能文件不进 Git，节省仓库体积，队友装方寸即可还原（清单与锁仍随 Git 提交）。
                </div>
                <div>
                  <strong>拷入项目仓库</strong>
                  ：实体文件随 Git 提交，队友与云端环境无需装方寸也能直接用。
                </div>
              </InfoPopover>
            </div>
            <div className="mt-0.5 text-[12px] text-tx-3">
              {mode === "vendor"
                ? "推荐用于多人协作或含 Antigravity 受限工作区的项目。"
                : "单人项目推荐；若项目同时在 Antigravity 受限工作区使用，可展开改为「拷入项目仓库」。"}
            </div>
          </div>
          <Button size="sm" variant="quiet" onClick={() => setAdvOpen((v) => !v)}>
            {advOpen ? "收起" : "修改"}
          </Button>
        </div>

        {advOpen ? (
          <div className="mt-1.5 flex flex-col gap-[7px]">
            <ChoiceCard
              radioName="onboard-mode"
              selected={mode === "link"}
              onClick={() => setMode("link")}
            >
              <div>
                <div className="text-[13px] font-semibold text-tx-1">
                  链接本机库（技能不进 Git）
                </div>
                <div className="mt-0.5 text-[12px] text-tx-2">
                  节省仓库体积，清单与锁仍随 Git 提交。
                </div>
              </div>
            </ChoiceCard>
            <ChoiceCard
              radioName="onboard-mode"
              selected={mode === "vendor"}
              onClick={() => setMode("vendor")}
            >
              <div>
                <div className="text-[13px] font-semibold text-tx-1">
                  拷入项目仓库（技能进 Git）
                </div>
                <div className="mt-0.5 text-[12px] text-tx-2">
                  实体文件随仓库提交，队友与云端免装方寸可用。
                </div>
              </div>
            </ChoiceCard>
          </div>
        ) : null}
      </CardBox>

      <CardBox>
        <strong className="text-[12.5px] text-tx-1">将生成以下清单文件</strong>
        {(
          initPlanQuery.data?.changes ?? [
            { op: "add" as const, path: "fangcun.toml", detail: "项目环境声明" },
            { op: "add" as const, path: "fangcun.lock", detail: "精确版本锁" },
          ]
        ).map((c) => {
          const { badge, label } = mapChangeOp(c.op);
          return (
            <FileChangeLine
              key={`${c.op}:${c.path}:${c.detail}`}
              op={badge}
              opLabel={label}
              path={c.path}
              detail={c.detail}
            />
          );
        })}
      </CardBox>
    </ModalDialog>
  );
}

/* ==================== 2. 本地修改三选一（顺序固定：推送回源仓库 / 恢复锁定版 / 转为项目专属） ==================== */
export function DriftModal({
  projectRoot,
  asset,
  itemName,
  onClose,
}: {
  projectRoot: string;
  asset: string;
  itemName: string;
  onClose: () => void;
}) {
  const tool = useUi((s) => s.tool);
  const ctxQuery = useEffectiveContext(projectRoot, tool);
  const client = useQueryClient();
  const showToast = useToast((s) => s.show);
  const openModal = useModals((s) => s.openModal);

  const item = ctxQuery.data?.items.find((i) => i.name === asset || i.name === itemName);
  const drift = item?.drift;

  const [choice, setChoice] = useState<DriftChoice>(drift?.promoteBlocked ? "discard" : "promote");
  const [submitting, setSubmitting] = useState(false);

  const diffEntries = drift ? fileDiffsToEntries(drift.files) : [];

  const footText =
    choice === "promote"
      ? "将在外部源仓库生成提交，撤销需在源仓库回退"
      : choice === "discard"
        ? "操作前自动备份，撤销前会先让你确认"
        : "操作前自动备份，共享副本同步还原";

  const primaryLabel =
    choice === "promote"
      ? "推送回源仓库"
      : choice === "discard"
        ? "恢复为锁定版本"
        : "转为项目专属文件";

  const handleConfirm = async () => {
    setSubmitting(true);
    try {
      const plan = await kernel.planDrift(projectRoot, asset, choice);
      const applied = await kernel.applyPlan(plan);
      await invalidateAfterWrite(client, { project: projectRoot, kind: "drift" });
      onClose();
      if (choice === "promote" || plan.irrevocable) {
        showToast("✓ 已推送回源仓库 · 如需反悔可在时光机复制回退命令");
      } else {
        showToast(
          choice === "discard" ? "✓ 已恢复为锁定版本 · 改动已留快照" : "✓ 已转为本项目专属文件",
          {
            actionLabel: "预览撤销",
            onAction: () =>
              openModal({
                kind: "rollback-preview",
                recordId: applied.record,
                title: plan.title,
              }),
          },
        );
      }
    } catch (err) {
      showToast(`处理失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={`处理本地修改 · ${itemName}`}
      subtitle={`${ctxQuery.data?.projectName ?? ""} · ${drift?.summary ?? "本地文件与锁定版本存在差异"}`}
      footerLeft={footText}
      footerRight={
        <>
          <Button onClick={onClose}>取消</Button>
          <Button
            variant="primary"
            disabled={submitting || (choice === "promote" && Boolean(drift?.promoteBlocked))}
            onClick={() => void handleConfirm()}
          >
            {primaryLabel}
          </Button>
        </>
      }
    >
      {drift?.shared && drift.others.length > 0 ? (
        <NoticeRow tone="warn">
          该修改发生在共享正本中，已同时影响 <strong>{drift.others.join("、")}</strong> 等{" "}
          {drift.others.length} 个项目。
        </NoticeRow>
      ) : null}

      {diffEntries.length > 0 ? <DiffBox lines={diffEntries} /> : null}

      <div className="flex flex-col gap-[7px]">
        <ChoiceCard
          radioName="drift-choice"
          selected={choice === "promote"}
          disabled={Boolean(drift?.promoteBlocked)}
          onClick={() => !drift?.promoteBlocked && setChoice("promote")}
        >
          <div>
            <div className="flex flex-wrap items-center gap-1.5 text-[13px] font-semibold text-tx-1">
              <span>1. 推送回我的源仓库{item?.source ? `（${item.source}）` : ""}</span>
              <Pill variant="warn">源仓库提交不可一键撤销</Pill>
              <InfoPopover label="了解为什么源仓库提交不可一键撤销">
                <div>
                  此选项会在你的本地源仓库产生一次真实的 Git
                  提交，提交记录无法通过方寸一键回滚，如需反悔可在源仓库运行 <code>git revert</code>
                  。
                </div>
              </InfoPopover>
            </div>
            <div className="mt-0.5 text-[12px] text-tx-2">
              {drift?.promoteBlocked
                ? drift.promoteBlocked
                : "在源仓库生成新提交，本项目随之更新，其余项目进入收件箱提醒升级。"}
            </div>
          </div>
        </ChoiceCard>

        <ChoiceCard
          radioName="drift-choice"
          selected={choice === "discard"}
          disabled={drift?.original === false}
          onClick={() => drift?.original !== false && setChoice("discard")}
        >
          <div>
            <div className="flex flex-wrap items-center gap-1.5 text-[13px] font-semibold text-tx-1">
              <span>2. 恢复为锁定版本{drift?.locked ? `（${drift.locked}）` : ""}</span>
              <Pill variant="ok">自动备份可撤销</Pill>
            </div>
            <div className="mt-0.5 text-[12px] text-tx-2">
              恢复原版，你刚才改过的内容会留进快照，随时可从时光机找回。
            </div>
          </div>
        </ChoiceCard>

        <ChoiceCard
          radioName="drift-choice"
          selected={choice === "fork"}
          onClick={() => setChoice("fork")}
        >
          <div>
            <div className="text-[13px] font-semibold text-tx-1">3. 转为本项目专属文件</div>
            <div className="mt-0.5 text-[12px] text-tx-2">
              保留修改进本项目仓库并脱离同步跟随，同时修复其他项目的共享副本。
            </div>
          </div>
        </ChoiceCard>
      </div>
    </ModalDialog>
  );
}

/* ==================== 3. 多项目升级矩阵 + 脚本安全审阅门禁 ==================== */
export function UpgradeModal({
  projectRoot,
  asset,
  itemName,
  onClose,
}: {
  projectRoot: string;
  asset: string;
  itemName: string;
  onClose: () => void;
}) {
  const tool = useUi((s) => s.tool);
  const ctxQuery = useEffectiveContext(projectRoot, tool);
  const client = useQueryClient();
  const showToast = useToast((s) => s.show);
  const openModal = useModals((s) => s.openModal);

  const item = ctxQuery.data?.items.find((i) => i.name === asset || i.name === itemName);
  const update = item?.update;
  const hasScripts = Boolean(update?.scripts);
  const updateVersionKey = update ? `${update.from}->${update.to}` : null;
  const updateReady =
    !ctxQuery.isLoading &&
    !ctxQuery.isPlaceholderData &&
    !ctxQuery.isError &&
    Boolean(updateVersionKey);

  const [scriptExpanded, setScriptExpanded] = useState(false);
  const [reviewedVersionKey, setReviewedVersionKey] = useState<string | null>(null);
  const [selectedProjects, setSelectedProjects] = useState<Set<string>>(
    () => new Set([projectRoot]),
  );
  const [submitting, setSubmitting] = useState(false);

  const scriptReviewed = updateReady && (!hasScripts || reviewedVersionKey === updateVersionKey);

  const diffEntries = update ? fileDiffsToEntries(update.files) : [];
  const scriptFile = update?.files.find((f) => f.script) ?? update?.files[0];

  const handleConfirm = async () => {
    if (!updateReady || !scriptReviewed || selectedProjects.size === 0) return;
    setSubmitting(true);
    try {
      const targets = Array.from(new Set([projectRoot, ...selectedProjects]));
      const plan = await kernel.planSync(projectRoot, [
        { op: "upgrade", asset, projects: targets },
      ]);
      const applied = await kernel.applyPlan(plan);
      await invalidateAfterWrite(client, { projects: targets, kind: "sync" });
      onClose();
      showToast(`✓ 已升级 ${targets.length} 个项目的 ${itemName}，其余本地修改完好保留`, {
        actionLabel: "预览撤销",
        onAction: () =>
          openModal({
            kind: "rollback-preview",
            recordId: applied.record,
            title: plan.title,
          }),
      });
    } catch (err) {
      showToast(`升级失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={`审阅上游更新 · ${itemName}${update ? `（${update.from} → ${update.to}）` : ""}`}
      subtitle={`${item?.source ? `来源：${item.source} · ` : ""}仅更新此技能，不触碰项目中其他未处理的本地改动`}
      footerLeft={
        !updateReady
          ? "正在读取最新更新内容…"
          : hasScripts && !scriptReviewed
            ? "请先展开查看新增脚本内容"
            : "各项目分别备份，撤销前会先让你确认"
      }
      footerRight={
        <>
          <Button onClick={onClose}>取消</Button>
          <Button
            variant="primary"
            data-testid="upgrade-submit-btn"
            disabled={!updateReady || !scriptReviewed || selectedProjects.size === 0 || submitting}
            onClick={() => void handleConfirm()}
          >
            升级已选 {selectedProjects.size} 个项目
          </Button>
        </>
      }
    >
      {hasScripts ? (
        <CardBox>
          <div className="flex flex-wrap items-center justify-between gap-2">
            <strong className="text-[13px] text-tx-1">
              1. 脚本安全审阅（请先展开核对新增脚本）
            </strong>
            <Pill variant={scriptReviewed ? "ok" : "warn"}>
              {scriptReviewed ? "已审阅" : "待审阅"}
            </Pill>
          </div>
          <Button
            size="sm"
            data-testid="toggle-script-diff-btn"
            className="self-start"
            onClick={() => {
              const next = !scriptExpanded;
              setScriptExpanded(next);
              if (next && updateVersionKey) setReviewedVersionKey(updateVersionKey);
            }}
          >
            {scriptExpanded ? "▾ 收起" : "▸ 展开"}脚本变更：
            {scriptFile?.path ?? "scripts"}
            {scriptFile ? `（+${scriptFile.added} 行）` : ""}
          </Button>
          {scriptExpanded && diffEntries.length > 0 ? <DiffBox lines={diffEntries} /> : null}
        </CardBox>
      ) : null}

      <CardBox>
        <strong className="text-[13px] text-tx-1">
          {hasScripts ? "2. " : ""}选择要同步升级的项目
        </strong>

        <label className="flex items-center gap-[9px] rounded-sm border border-line bg-raised px-2.5 py-[7px] text-[12.5px]">
          <input type="checkbox" checked disabled readOnly />
          <strong className="min-w-[105px] text-tx-1">
            {ctxQuery.data?.projectName ?? "当前项目"}
          </strong>
          <Pill variant="ok">当前基准</Pill>
          <span className="text-[12px] text-tx-2">本次必选 · 不动其他本地修改</span>
        </label>

        {(update?.others ?? []).map((other) => {
          const note = other.note;
          const isDrifted = note.includes("修改") || note.includes("改动");
          const isBundle = note.includes("套装");
          const isDev = note.includes("开发") || note.includes("dev");
          const isPinned = note.includes("固定");
          const blocked = isDrifted || isBundle || isDev;
          const checked = selectedProjects.has(other.project);

          const badge = isPinned ? (
            <Pill variant="warn">{note}</Pill>
          ) : isDrifted ? (
            <Pill variant="danger">本地有修改</Pill>
          ) : isBundle ? (
            <Pill>套装</Pill>
          ) : isDev ? (
            <Pill>开发模式</Pill>
          ) : (
            <Pill variant="ok">{note || "跟随分支"}</Pill>
          );

          const desc = isPinned
            ? "已手动固定版本（默认不勾）"
            : isDrifted
              ? "请先处理本地改动后再升级"
              : isBundle
                ? "随套装统一管理"
                : isDev
                  ? "直连本地目录，无需升级"
                  : "可随本次一并升级";

          return (
            <label
              key={other.project}
              className={
                blocked
                  ? "flex cursor-not-allowed items-center gap-[9px] rounded-sm border border-line bg-sunken px-2.5 py-[7px] text-[12.5px] opacity-70"
                  : "flex cursor-pointer items-center gap-[9px] rounded-sm border border-line bg-raised px-2.5 py-[7px] text-[12.5px]"
              }
            >
              <input
                type="checkbox"
                disabled={blocked}
                checked={checked}
                onChange={(e) => {
                  setSelectedProjects((prev) => {
                    const next = new Set(prev);
                    if (e.target.checked) next.add(other.project);
                    else next.delete(other.project);
                    return next;
                  });
                }}
              />
              <strong className="min-w-[105px] text-tx-1">{other.name}</strong>
              {badge}
              <span className="text-[12px] text-tx-2">{desc}</span>
            </label>
          );
        })}
      </CardBox>
    </ModalDialog>
  );
}

/* ==================== 4. 解决同名冲突 ==================== */
export function ConflictModal({
  projectRoot,
  asset,
  itemName,
  globalVer,
  projectVer,
  onClose,
}: {
  projectRoot: string;
  asset: string;
  itemName: string;
  globalVer?: string | null;
  projectVer?: string | null;
  onClose: () => void;
}) {
  const client = useQueryClient();
  const tool = useUi((s) => s.tool);
  const globalQuery = useGlobalOverview(tool);
  const projects = (useProjects().data ?? []).filter((p) => p.registered);
  const showToast = useToast((s) => s.show);
  const openModal = useModals((s) => s.openModal);
  const [pick, setPick] = useState<"move" | "drop-proj">("move");
  const [submitting, setSubmitting] = useState(false);

  const globalRow = globalQuery.data?.rows.find(
    (r) => r.kind === "skill" && (r.name === asset || r.members.includes(asset)),
  );
  const otherUserRoots = (globalRow?.usage ?? [])
    .filter((u) => u.mark === "used")
    .map((u) => projects.find((p) => p.name === u.name || p.path === u.path)?.id)
    .filter((id): id is string => Boolean(id) && id !== projectRoot);

  const planQuery = useQuery({
    queryKey: ["conflict-plan", projectRoot, asset, pick, otherUserRoots],
    queryFn: () => {
      if (pick === "drop-proj") {
        return kernel.planSync(projectRoot, [{ op: "remove", kind: "skill", name: asset }]);
      }
      if (otherUserRoots.length > 0) {
        return kernel.planDemoteGlobal([asset], otherUserRoots);
      }
      return kernel.planAdoptAndRemoveGlobal({ type: "all-full-tools" }, [
        { kind: "skill", name: asset },
      ]);
    },
    retry: false,
  });

  const plan = planQuery.data;
  const planReady =
    Boolean(plan) &&
    !planQuery.isLoading &&
    !planQuery.isFetching &&
    !planQuery.isError &&
    !plan?.blocked &&
    (plan?.changes.length ?? 0) > 0;

  const handleConfirm = async () => {
    if (!planReady || !plan) return;
    setSubmitting(true);
    try {
      const applied = await kernel.applyPlan(plan);
      await invalidateAfterWrite(client, {
        projects: [projectRoot, ...otherUserRoots],
        kind: "finding",
      });
      onClose();
      showToast(`✓ 已解决 ${itemName} 同名冲突`, {
        actionLabel: "预览撤销",
        onAction: () =>
          openModal({
            kind: "rollback-preview",
            recordId: applied.record,
            title: plan.title,
          }),
      });
    } catch (err) {
      showToast(`解决冲突失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={`解决同名冲突 · ${itemName}`}
      subtitle={`全局旧版 ${globalVer ?? ""} 与本项目新版 ${projectVer ?? ""} 重名，不同工具处理规则不一致。`}
      footerLeft="涉及多处配置，撤销前会先让你确认"
      footerRight={
        <>
          <Button onClick={onClose}>取消</Button>
          <Button
            variant="primary"
            disabled={submitting || !planReady}
            onClick={() => void handleConfirm()}
          >
            确认解决
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-[7px]">
        <ChoiceCard
          radioName="conflict-pick"
          selected={pick === "move"}
          onClick={() => setPick("move")}
        >
          <div>
            <div className="text-[13px] font-semibold text-tx-1">
              1. 将旧版 {globalVer ?? ""} 移出全局，仅保留到仍在用它的项目（推荐）
            </div>
            <div className="mt-0.5 text-[12px] text-tx-2">
              {otherUserRoots.length > 0
                ? `本项目立即生效新版；其他 ${otherUserRoots.length} 个在用项目会自动写入项目清单，不会断流。`
                : "先备份进本机技能库再移出全局层，本项目立即生效新版。"}
            </div>
          </div>
        </ChoiceCard>

        <ChoiceCard
          radioName="conflict-pick"
          selected={pick === "drop-proj"}
          onClick={() => setPick("drop-proj")}
        >
          <div>
            <div className="text-[13px] font-semibold text-tx-1">
              2. 保留全局旧版 {globalVer ?? ""}，移除本项目副本
            </div>
            <div className="mt-0.5 text-[12px] text-tx-2">
              消除冲突与重复加载，本项目改用全局版本。
            </div>
          </div>
        </ChoiceCard>
      </div>

      {planQuery.isError ? (
        <NoticeRow tone="danger">
          无法生成冲突解决预览：
          {planQuery.error instanceof Error ? planQuery.error.message : String(planQuery.error)}
        </NoticeRow>
      ) : null}

      {(plan?.notes ?? []).map((n) => (
        <NoticeRow
          key={`${n.tone}:${n.text}`}
          tone={n.tone === "danger" ? "danger" : n.tone === "warning" ? "warn" : "info"}
        >
          {n.text}
        </NoticeRow>
      ))}

      <CardBox>
        <strong className="text-[12.5px] text-tx-1">
          {planQuery.isLoading || planQuery.isFetching
            ? "正在计算真实文件变更…"
            : `变更明细（${plan?.changes.length ?? 0} 处文件变更）`}
        </strong>
        {(plan?.changes ?? []).map((c) => {
          const { badge, label } = mapChangeOp(c.op);
          return (
            <FileChangeLine
              key={`${c.op}:${c.path}:${c.detail}`}
              op={badge}
              opLabel={label}
              path={c.path}
              detail={c.detail}
            />
          );
        })}
      </CardBox>
    </ModalDialog>
  );
}

/* ==================== 5. 明文密钥迁入钥匙串（零明文、支持冲突自定义引用名与未接入项目原子接入） ==================== */
export function SecretMigrateModal({
  findingId,
  title,
  onClose,
}: {
  findingId: string;
  title: string;
  onClose: () => void;
}) {
  const client = useQueryClient();
  const showToast = useToast((s) => s.show);
  const openModal = useModals((s) => s.openModal);
  const projects = useProjects().data ?? [];

  const statusQuery = useQuery({
    queryKey: keys.secretFindingStatus(findingId),
    queryFn: () => kernel.secretFindingStatus(findingId),
  });

  const statusData = statusQuery.data;
  const secretItems = statusData ?? [];
  const [overridesById, setOverridesById] = useState<
    Record<string, { refName: string; overwrite: boolean }>
  >({});
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (!statusData || statusData.length === 0) return;
    setOverridesById((prev) => {
      const next = { ...prev };
      let changed = false;
      for (const item of statusData) {
        if (!next[item.id]) {
          next[item.id] = {
            refName: item.collision
              ? `${item.projectName}-${item.suggestedRef}`
              : item.suggestedRef,
            overwrite: false,
          };
          changed = true;
        }
      }
      return changed ? next : prev;
    });
  }, [statusData]);

  const effectiveEntries = secretItems.map((item) => {
    const entry = overridesById[item.id] ?? {
      refName: item.collision ? `${item.projectName}-${item.suggestedRef}` : item.suggestedRef,
      overwrite: false,
    };
    const normalizedRef = normalizeSecretRefName(entry.refName);
    const invalid = looksLikePlaintextSecret(entry.refName) || !isValidSecretRefName(normalizedRef);
    return { item, ...entry, normalizedRef, invalid };
  });

  const statusReady = !statusQuery.isLoading && !statusQuery.isError && effectiveEntries.length > 0;
  const anyInvalid = effectiveEntries.some((e) => e.invalid);
  const anyCollision = secretItems.some((item) => item.collision);
  const anyUnregistered = secretItems.some((item) => !item.registered);
  const firstItem = secretItems[0];
  void projects;

  const normalizedOverrides = effectiveEntries.map((e) => ({
    id: e.item.id,
    refName: e.normalizedRef,
    overwrite: e.overwrite,
  }));

  const planQuery = useQuery({
    queryKey: ["secret-migrate-plan", findingId, normalizedOverrides],
    queryFn: () => kernel.planSecretMigrate(findingId, normalizedOverrides),
    enabled: statusReady && !anyInvalid,
    retry: false,
  });

  const plan = planQuery.data;
  const planReady =
    statusReady &&
    !anyInvalid &&
    Boolean(plan) &&
    !planQuery.isLoading &&
    !planQuery.isFetching &&
    !planQuery.isError &&
    !plan?.blocked;

  const updateItemOverride = (
    id: string,
    patch: Partial<{ refName: string; overwrite: boolean }>,
  ) => {
    setOverridesById((prev) => {
      const current = prev[id] ?? { refName: "", overwrite: false };
      return { ...prev, [id]: { ...current, ...patch } };
    });
  };

  const handleMigrate = async () => {
    if (!planReady || !plan) return;
    setSubmitting(true);
    try {
      const applied = await kernel.applyPlan(plan);
      await invalidateAfterWrite(client, {
        projects: secretItems.map((i) => i.projectRoot),
        kind: "finding",
      });
      onClose();
      const summaryLabel =
        normalizedOverrides.length > 1
          ? `${normalizedOverrides.length} 处密钥`
          : (normalizedOverrides[0]?.refName ?? "密钥");
      showToast(`✓ 已迁入 macOS 钥匙串（${summaryLabel}）`, {
        actionLabel: "预览撤销",
        onAction: () =>
          openModal({
            kind: "rollback-preview",
            recordId: applied.record,
            title: plan.title,
            hasKeychain: true,
          }),
      });
    } catch (err) {
      showToast(`迁入钥匙串失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={
        secretItems.length > 1
          ? `将 ${secretItems.length} 处明文密钥迁入钥匙串`
          : `将明文密钥迁入钥匙串${firstItem ? ` · ${firstItem.field}` : ""}`
      }
      subtitle={
        secretItems.length > 1
          ? `涉及 ${new Set(secretItems.map((i) => i.projectName)).size} 个项目 · 由本机直接读取文件写入 macOS 钥匙串，界面不接触密钥明文`
          : `${firstItem ? `${firstItem.projectName}/${firstItem.file}` : title} · 由本机直接读取文件写入 macOS 钥匙串，界面不接触密钥明文`
      }
      footerLeft="钥匙串条目不随文件回滚自动删除"
      footerRight={
        <>
          <Button onClick={onClose}>取消</Button>
          <Button
            variant="primary"
            disabled={!planReady || submitting}
            onClick={() => void handleMigrate()}
          >
            {anyUnregistered ? "接入项目并迁入钥匙串" : "迁入钥匙串"}
          </Button>
        </>
      }
    >
      {statusQuery.isError ? (
        <NoticeRow tone="danger">
          无法读取明文密钥元数据：
          {statusQuery.error instanceof Error
            ? statusQuery.error.message
            : String(statusQuery.error)}
        </NoticeRow>
      ) : null}

      {anyCollision ? (
        <NoticeRow tone="danger">
          本机钥匙串已存在同名条目且内容不同，已为你预填带项目前缀的新引用名以避免覆盖其他项目。
        </NoticeRow>
      ) : null}

      {anyUnregistered ? (
        <NoticeRow tone="warn">
          包含尚未接入方寸的项目：本次操作将单笔原子完成「接入项目 + 迁入钥匙串 + 写入 Claude Code
          个人配置」，确保 MCP 不断连。
        </NoticeRow>
      ) : null}

      {statusQuery.isLoading ? (
        <CardBox className="text-[12.5px] text-tx-3">正在读取明文密钥位置与钥匙串状态…</CardBox>
      ) : effectiveEntries.length === 0 ? (
        <CardBox className="text-[12.5px] text-tx-3">当前未发现需要迁移的明文密钥条目。</CardBox>
      ) : (
        effectiveEntries.map(({ item, refName, overwrite, invalid }) => (
          <CardBox key={item.id}>
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-1.5 text-[12.5px]">
                <strong className="text-tx-1">{item.projectName}</strong>
                <code className="font-mono text-[11.5px] text-tx-3">
                  {item.file} · {item.server}.{item.field}
                </code>
              </div>
              <div className="flex items-center gap-1.5">
                {!item.registered ? <Pill variant="warn">自动接入项目</Pill> : null}
                {item.collision ? <Pill variant="danger">钥匙串同名冲突</Pill> : null}
                {item.alreadyStoredSame ? <Pill variant="ok">钥匙串已存同值</Pill> : null}
              </div>
            </div>

            <label className="flex flex-col gap-[5px]">
              <strong className="text-[12.5px] text-tx-1">钥匙串引用名</strong>
              <input
                type="text"
                value={refName}
                onChange={(e) => updateItemOverride(item.id, { refName: e.target.value })}
                className="rounded-sm border border-line-2 bg-raised px-2.5 py-1 text-left font-mono text-[12px] text-tx-1 shadow-1"
              />
            </label>

            {invalid ? (
              <div role="alert" className="text-[12px] font-medium text-danger">
                请填写合法的引用名称（仅含字母、数字、点、横线或下划线），切勿在此输入明文密钥。
              </div>
            ) : null}

            {item.collision ? (
              <label className="inline-flex cursor-pointer items-center gap-2 text-[12px] text-tx-2">
                <input
                  type="checkbox"
                  checked={overwrite}
                  onChange={(e) => updateItemOverride(item.id, { overwrite: e.target.checked })}
                />
                <span>
                  覆盖现有同名条目（<code>{item.suggestedRef}</code>
                  ，不可撤销；建议保留上方新名称）
                </span>
              </label>
            ) : null}
          </CardBox>
        ))
      )}

      {planQuery.isError ? (
        <NoticeRow tone="danger">
          无法生成迁移预览：
          {planQuery.error instanceof Error ? planQuery.error.message : String(planQuery.error)}
        </NoticeRow>
      ) : null}

      {(plan?.notes ?? []).map((n) => (
        <NoticeRow
          key={`${n.tone}:${n.text}`}
          tone={n.tone === "danger" ? "danger" : n.tone === "warning" ? "warn" : "info"}
        >
          {n.text}
        </NoticeRow>
      ))}

      {statusReady && !anyInvalid ? (
        <CardBox>
          <strong className="text-[12.5px] text-tx-1">
            {planQuery.isLoading || planQuery.isFetching
              ? "正在计算真实文件变更…"
              : `变更预览（${plan?.changes.length ?? 0} 处文件变更）`}
          </strong>
          {(plan?.changes ?? []).map((c) => {
            const { badge, label } = mapChangeOp(c.op);
            return (
              <FileChangeLine
                key={`${c.op}:${c.path}:${c.detail}`}
                op={badge}
                opLabel={label}
                path={c.path}
                detail={c.detail}
              />
            );
          })}
        </CardBox>
      ) : null}

      <CardBox>
        <div className="text-[12px] leading-[1.6] text-tx-2">
          <div>
            · <strong>Claude Code</strong>：配置文件改为环境变量引用，自动注入本机个人配置立即生效。
          </div>
          <div>
            · <strong>Codex</strong>：配置文件改为环境转发，需在启动终端导出该变量。
          </div>
          <div>
            · <strong>Antigravity</strong>
            ：普通配置文件不支持环境变量展开，敏感密钥建议改用远程 OAuth 或全局手动配置。
          </div>
        </div>
      </CardBox>
    </ModalDialog>
  );
}
