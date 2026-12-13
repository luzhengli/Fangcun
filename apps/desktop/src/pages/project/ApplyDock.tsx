import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useMemo, useState } from "react";
import { NoticeRow, Pill } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { FileChangeLine } from "@/components/ui/Card";
import { cn } from "@/components/ui/cn";
import { InfoPopover, PopMuted, PopRow } from "@/components/ui/InfoPopover";
import { IpcError } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import { invalidateAfterWrite, useReadOnly, useSyncPlan } from "@/ipc/queries";
import type { ChangeExt, EffectiveContextExt, ToolId } from "@/ipc/types";
import { agentDisplayName, fmtK, mapChangeOp } from "@/lib/format";
import {
  draftToManifestEdits,
  getDraftChangeCount,
  snapshotDraftEdits,
  useDrafts,
  useProjectDraft,
} from "@/state/drafts";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";

export interface ApplyDockProps {
  projectRoot: string;
  context: EffectiveContextExt;
  tool: ToolId;
}

const EXPECTED_DRAFT_CONFIG_PATHS = new Set([
  "fangcun.toml",
  "fangcun.local.toml",
  "fangcun.lock",
  ".gitignore",
  ".claude/settings.json",
  ".claude/settings.local.json",
  ".codex/config.toml",
  ".agents/skills.json",
]);

function isInternalFangcunPath(path: string): boolean {
  return path.startsWith("~/.fangcun/") || path.includes("/.fangcun/");
}

function isExternalUserPath(path: string): boolean {
  if (isInternalFangcunPath(path)) return false;
  return path.startsWith("~") || path.startsWith("/");
}

function isUnexpectedDraftChange(ch: ChangeExt): boolean {
  if (isExternalUserPath(ch.path)) return true;
  if (isInternalFangcunPath(ch.path)) return false;
  if (ch.op === "remove") return true;
  if (ch.op === "add") {
    return !EXPECTED_DRAFT_CONFIG_PATHS.has(ch.path);
  }
  return false;
}

/**
 * 项目级独立底部待写入确认条：
 * - 严格按 `projectRoot` 隔离，切换项目互不干扰
 * - 只读干跑 `plan_sync` 获取真实将写入路径
 * - 遇任何警告/危险提示、项目外路径（如 `~/.claude.json`）或意外额外文件增删时，
 *   自动禁止折叠直写并升格为「核对并写入」弹层确认
 * - 外部编辑器改动配置文件触发冲突时，暂停写入并提供「按最新配置重算」保留全部开关意图
 * - 单项目纯文件轻写入成功后，提供 8 秒 Toast 真「一键撤销」
 */
export function ApplyDock({ projectRoot, context, tool }: ApplyDockProps) {
  const readOnly = useReadOnly();
  const sidebarCollapsed = useUi((s) => s.sidebarCollapsed);
  const draft = useProjectDraft(projectRoot);
  const setExpanded = useDrafts((s) => s.setExpanded);
  const markStale = useDrafts((s) => s.markStale);
  const clearAppliedEdits = useDrafts((s) => s.clearAppliedEdits);
  const clearProject = useDrafts((s) => s.clearProject);
  const openModal = useModals((s) => s.openModal);
  const showToast = useToast((s) => s.show);
  const client = useQueryClient();
  const [applying, setApplying] = useState(false);

  const count = getDraftChangeCount(draft);
  const edits = useMemo(() => draftToManifestEdits(draft), [draft]);

  const syncPlanQuery = useSyncPlan(
    projectRoot,
    context.hasManifest,
    edits,
    count > 0 && !readOnly,
  );
  const plan = syncPlanQuery.data;
  const planReady =
    Boolean(plan) &&
    !syncPlanQuery.isFetching &&
    !syncPlanQuery.isPlaceholderData &&
    !syncPlanQuery.isError &&
    !plan?.blocked;

  // 计算草稿预计释放的常驻 tokens
  const savedTokens = useMemo(() => {
    if (!draft) return 0;
    let delta = 0;
    for (const toggle of Object.values(draft.disables)) {
      if (!toggle.nextEnabled && toggle.originalEnabled) delta += toggle.residentTokens;
      else if (toggle.nextEnabled && !toggle.originalEnabled) delta -= toggle.residentTokens;
    }
    return Math.max(0, delta);
  }, [draft]);

  // 自动保护升级判定与全部告警汇总
  const { warnings, needsConfirmModal } = useMemo(() => {
    if (!draft) return { warnings: [] as string[], needsConfirmModal: false };
    const warnList: string[] = [];
    let escalate = false;

    for (const toggle of Object.values(draft.disables)) {
      if (toggle.kind === "skill" && !toggle.nextEnabled && context.targets.length > 1) {
        warnList.push(
          `停用「${toggle.itemName.split(" ")[0]}」将同时作用于本项目的 ${context.targets.map(agentDisplayName).join("、")}${toggle.otherToolsNote ? `（提示：${toggle.otherToolsNote}）` : ""}。`,
        );
      }
      if (toggle.kind === "mcp" || toggle.touchesOutsideProject) {
        escalate = true;
        warnList.push(
          `${toggle.nextEnabled ? "恢复" : "停用"}全局 MCP「${toggle.itemName}」会修改项目目录外的 ~/.claude.json，点击确认后会先弹出完整文件变更供核对。`,
        );
        if (!toggle.nextEnabled && context.targets.includes("antigravity")) {
          warnList.push(
            `Antigravity 不支持按项目停用全局 MCP，写入后「${toggle.itemName}」在 Antigravity 中仍会保持加载（如需彻底关闭请前往全局默认页）。`,
          );
        }
      }
    }

    if (plan) {
      for (const note of plan.notes) {
        if (note.tone === "warning" || note.tone === "danger") {
          escalate = true;
          if (!warnList.includes(note.text)) warnList.push(note.text);
        }
      }
      const realExternalPaths = (plan.externalPaths ?? []).filter((p) => !isInternalFangcunPath(p));
      if (realExternalPaths.length > 0) {
        escalate = true;
      }
      for (const ch of plan.changes) {
        // 仅在涉及项目外真实用户配置、删除文件或非停用类配置新增（如队友刚拉取的新资产）时升格核对
        if (isUnexpectedDraftChange(ch)) {
          escalate = true;
        }
      }
    }

    return { warnings: warnList, needsConfirmModal: escalate };
  }, [draft, plan, context.targets]);

  const changes: ChangeExt[] = useMemo(() => {
    if (plan?.changes && plan.changes.length > 0) return plan.changes;
    const fallback: ChangeExt[] = [{ op: "modify", path: "fangcun.toml", detail: "更新项目清单" }];
    if (!draft) return fallback;
    for (const t of Object.values(draft.disables)) {
      if (t.kind === "skill") {
        fallback.push({
          op: "modify",
          path: ".claude/settings.json",
          detail: `${t.nextEnabled ? "恢复" : "停用"} ${t.itemName.split(" ")[0]}`,
        });
        if (context.targets.includes("codex")) {
          fallback.push({
            op: "modify",
            path: ".codex/config.toml",
            detail: `${t.nextEnabled ? "恢复" : "停用"} ${t.itemName.split(" ")[0]}`,
          });
        }
        if (context.targets.includes("antigravity")) {
          fallback.push({
            op: "modify",
            path: ".agents/skills.json",
            detail: `${t.nextEnabled ? "移出" : "加入"} exclude 列表`,
          });
        }
      } else if (t.kind === "mcp") {
        fallback.push({
          op: "modify",
          path: "~/.claude.json",
          detail: `在 Claude Code 中仅本机${t.nextEnabled ? "恢复" : "停用"} ${t.itemName}`,
        });
      }
    }
    return fallback;
  }, [plan, draft, context.targets]);

  const executeOneStepUndo = useCallback(
    async (recordId: string) => {
      try {
        const rbPlan = await kernel.planRollbackRecord(recordId);
        if (rbPlan.blocked || rbPlan.writesKeychain) {
          openModal({
            kind: "rollback-preview",
            recordId,
            title: rbPlan.title,
            hasKeychain: Boolean(rbPlan.writesKeychain),
          });
          return;
        }
        await kernel.applyPlan(rbPlan);
        await invalidateAfterWrite(client, { project: projectRoot, kind: "rollback" });
        showToast("✓ 已撤销刚才的改动，磁盘文件已恢复原状");
      } catch (err) {
        showToast(`撤销失败：${err instanceof Error ? err.message : String(err)}`);
      }
    },
    [client, openModal, projectRoot, showToast],
  );

  const handleApply = useCallback(async () => {
    if (!draft || count === 0 || draft.stale || readOnly || applying || !planReady || !plan) return;
    const appliedSnapshot = snapshotDraftEdits(draft);
    setApplying(true);
    try {
      const freshPlan = plan;
      const realExternalPaths = (freshPlan.externalPaths ?? []).filter(
        (p) => !isInternalFangcunPath(p),
      );
      const escalated =
        needsConfirmModal ||
        freshPlan.notes.some((n) => n.tone === "warning" || n.tone === "danger") ||
        realExternalPaths.length > 0 ||
        freshPlan.changes.some(isUnexpectedDraftChange);

      if (escalated) {
        openModal({
          kind: "confirm-draft",
          projectRoot,
          projectName: context.projectName,
          plan: freshPlan,
          warnings,
          edits,
          appliedSnapshot,
        });
        return;
      }

      const applied = await kernel.applyPlan(freshPlan);
      clearAppliedEdits(projectRoot, appliedSnapshot);
      await invalidateAfterWrite(client, { project: projectRoot, kind: "sync" });
      showToast(`✓ 已写入 ${count} 项改动 · 快照 #${applied.snapshots[0] ?? applied.record}`, {
        actionLabel: "一键撤销",
        onAction: () => {
          void executeOneStepUndo(applied.record);
        },
      });
    } catch (err) {
      if (err instanceof IpcError && (err.code === "stale-plan" || err.code === "plan-not-found")) {
        markStale(projectRoot, true);
      } else {
        showToast(`写入失败：${err instanceof Error ? err.message : String(err)}`);
      }
    } finally {
      setApplying(false);
    }
  }, [
    applying,
    clearAppliedEdits,
    client,
    context.projectName,
    count,
    draft,
    edits,
    executeOneStepUndo,
    markStale,
    needsConfirmModal,
    openModal,
    plan,
    planReady,
    projectRoot,
    readOnly,
    showToast,
    warnings,
  ]);

  // ⌘↩ 仅提交当前激活项目的待写入草稿（弹层打开时交给弹层处理）
  useEffect(() => {
    if (count === 0) return;
    const onKey = (e: KeyboardEvent) => {
      if (!(e.metaKey || e.ctrlKey) || e.key !== "Enter") return;
      if (document.querySelector('[role="dialog"]')) return;
      e.preventDefault();
      void handleApply();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [count, handleApply]);

  // 抑制未使用 tool 提示
  void tool;

  if (!draft || count === 0) return null;

  const isExpanded = draft.expanded || needsConfirmModal;

  return (
    <section
      aria-label="待写入改动确认条"
      data-testid="apply-dock"
      className={cn(
        "fc-glass-float fixed right-6 bottom-4 z-25 flex flex-col gap-2 rounded-md border bg-glass-raised px-3.5 py-[11px] shadow-glass-float transition-[left,border-color] duration-base ease-out-quart max-[960px]:right-3.5 max-[960px]:left-3.5",
        sidebarCollapsed ? "left-6" : "left-[248px]",
        warnings.length > 0 || draft.stale ? "border-warn-border" : "border-accent-line",
      )}
    >
      {draft.stale ? (
        <NoticeRow
          tone="danger"
          density="compact"
          role="alert"
          action={
            <Button
              size="sm"
              variant="primary"
              onClick={async () => {
                const res = await syncPlanQuery.refetch();
                if (res.isError || !res.data) {
                  showToast(
                    `重算失败：${res.error instanceof Error ? res.error.message : "请稍后再试"}`,
                  );
                  return;
                }
                markStale(projectRoot, false);
                showToast("✓ 已按最新配置文件重算，你的开关改动已保留");
              }}
            >
              按最新配置重算
            </Button>
          }
        >
          <strong>配置文件已在外部被修改</strong>
          ：已暂停写入以防覆盖你的手改，点击重新计算即可保留当前改动意图。
        </NoticeRow>
      ) : null}

      {warnings.length > 0 ? (
        <NoticeRow tone="warn" density="compact">
          <div className="flex flex-col gap-[3px]">
            {warnings.map((w) => (
              <div key={w}>{w}</div>
            ))}
          </div>
        </NoticeRow>
      ) : null}

      <div className="flex flex-wrap items-center gap-2.5">
        <div className="flex min-w-[220px] flex-1 flex-col gap-0.5">
          <div className="flex flex-wrap items-center gap-[7px] text-[13px] font-semibold text-tx-1">
            <span>
              {context.projectName} 有 {count} 项待写入
            </span>
            {savedTokens > 0 ? <Pill variant="ok">预计省 {fmtK(savedTokens)} tokens</Pill> : null}
            <InfoPopover label="查看写入快捷键与快照说明" side="top">
              <PopRow shortcut="⌘↩" desc="一次写入全部待生效改动并留 1 个快照" />
              <PopRow shortcut="Esc" desc="收起浮层或弹窗" />
              <PopMuted>集中写入避免频繁弄脏 Git 状态与重复刷新 Agent 配置。</PopMuted>
            </InfoPopover>
          </div>
          <div className="text-[12px] text-tx-2">
            {syncPlanQuery.isFetching || syncPlanQuery.isPlaceholderData
              ? "正在按当前改动重新计算涉及的文件…"
              : syncPlanQuery.isError
                ? `计算变更预览失败：${syncPlanQuery.error instanceof Error ? syncPlanQuery.error.message : "请重试"}`
                : `涉及 ${changes.length} 个文件：${changes.map((c) => c.path).join("、")}`}
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <Button
            size="sm"
            variant="quiet"
            onClick={() => setExpanded(projectRoot, !draft.expanded)}
          >
            {isExpanded ? "收起明细" : "查看明细"}
          </Button>
          <Button size="sm" onClick={() => clearProject(projectRoot)}>
            放弃
          </Button>
          <Button
            variant="primary"
            data-testid="dock-apply-btn"
            aria-busy={syncPlanQuery.isFetching || syncPlanQuery.isPlaceholderData}
            disabled={draft.stale || readOnly || applying || !planReady}
            onClick={() => void handleApply()}
          >
            {needsConfirmModal ? "核对并写入" : "写入"}
          </Button>
        </div>
      </div>

      {isExpanded ? (
        <div className="flex flex-col gap-1 border-t border-line pt-2">
          {changes.map((c) => {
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
        </div>
      ) : null}
    </section>
  );
}
