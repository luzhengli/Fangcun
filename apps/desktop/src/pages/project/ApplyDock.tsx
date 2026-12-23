import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { showWritten } from "@/components/modals/workflow/success";
import { NoticeRow, Pill } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { ChangeSummary } from "@/components/ui/ChangeSummary";
import { cn } from "@/components/ui/cn";
import { InfoPopover, PopMuted, PopRow } from "@/components/ui/InfoPopover";
import { IpcError } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import {
  invalidateAfterWrite,
  keys,
  useReadOnly,
  useReadOnlyReason,
  useSyncPlan,
} from "@/ipc/queries";
import type { ChangeExt, EffectiveContextExt, ToolId } from "@/ipc/types";
import { agentDisplayName, describeWriteFailure, fmtK } from "@/lib/format";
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

/** 条的实际高度写到根元素的 `--fc-dock-height`，页面底部留白和提示条按它让位。 */
function useDockHeight() {
  const [node, setNode] = useState<HTMLElement | null>(null);
  useEffect(() => {
    if (!node || typeof ResizeObserver === "undefined") return;
    const root = document.documentElement;
    const observer = new ResizeObserver(() =>
      root.style.setProperty("--fc-dock-height", `${node.offsetHeight}px`),
    );
    observer.observe(node, { box: "border-box" });
    return () => {
      observer.disconnect();
      root.style.removeProperty("--fc-dock-height");
    };
  }, [node]);
  return setNode;
}

/**
 * 项目级独立底部待写入确认条：
 * - 严格按 `projectRoot` 隔离，切换项目互不干扰
 * - 只读干跑 `plan_sync` 获取真实将写入路径
 * - 遇任何警告/危险提示、项目外路径（如 `~/.claude.json`）或意外额外文件增删时，
 *   自动禁止折叠直写并升格为「核对并写入」弹层确认
 * - 外部编辑器改动配置文件触发冲突时，暂停写入并提供「按最新配置重算」保留全部开关意图
 * - 写入成功后的提示带「预览撤销」，看过回滚清单才写盘
 * - 文件清单只来自内核计划，默认展开，写入前就能看到全部路径；收起后路径一变即重新展开
 * - 最高 `calc(100vh - 68px)`，警告和清单在内部滚动，按钮始终可见
 */
export function ApplyDock({ projectRoot, context, tool }: ApplyDockProps) {
  const readOnly = useReadOnly();
  const readOnlyReason = useReadOnlyReason("只读模式，不计算会改哪些文件");
  const sidebarCollapsed = useUi((s) => s.sidebarCollapsed);
  const draft = useProjectDraft(projectRoot);
  const markStale = useDrafts((s) => s.markStale);
  const markFailed = useDrafts((s) => s.markFailed);
  const clearAppliedEdits = useDrafts((s) => s.clearAppliedEdits);
  const clearProject = useDrafts((s) => s.clearProject);
  const openModal = useModals((s) => s.openModal);
  const showToast = useToast((s) => s.show);
  const showError = useToast((s) => s.showError);
  const client = useQueryClient();
  const [applying, setApplying] = useState(false);
  const [collapsedFor, setCollapsedFor] = useState<string | null>(null);
  const dockRef = useDockHeight();
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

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

  const handleApply = useCallback(async () => {
    if (!draft || count === 0 || draft.stale || readOnly || applying || !planReady || !plan) return;
    const appliedSnapshot = snapshotDraftEdits(draft);
    markFailed(projectRoot, undefined);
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

      let applied: Awaited<ReturnType<typeof kernel.applyPlan>>;
      try {
        applied = await kernel.applyPlan(freshPlan);
      } catch (err) {
        // 计划只能应用一次：这个项目缓存着的计划一律作废，放弃改动后再改也不会拿到它。
        const replanned = client.invalidateQueries({ queryKey: keys.syncPlan(projectRoot) });
        if (
          err instanceof IpcError &&
          (err.code === "stale-plan" || err.code === "plan-not-found")
        ) {
          markStale(projectRoot, true);
          if (!mounted.current) {
            const why = err.code === "stale-plan" ? "文件在预览之后变了" : "这份预览已经过期";
            showError(
              `写入 ${context.projectName} 的改动失败：${why}，没有写入。回到 ${context.projectName} 的项目页，按最新配置重算后写入`,
            );
          }
          return;
        }
        // 换一份新的并展开清单，核对后由人再点「写入」。
        const message = describeWriteFailure(`写入 ${context.projectName} 的改动失败`, err);
        markFailed(projectRoot, message);
        setCollapsedFor(null);
        // 条已经不在屏幕上时另出一条常驻提示。
        if (!mounted.current) {
          showError(`${message}。回到 ${context.projectName} 的项目页，核对变更计划后写入`);
        }
        await replanned;
        return;
      }
      clearAppliedEdits(projectRoot, appliedSnapshot);
      await invalidateAfterWrite(client, { project: projectRoot, kind: "sync" });
      showWritten(`已写入 ${count} 项改动`, applied, freshPlan);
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
    markFailed,
    markStale,
    needsConfirmModal,
    openModal,
    plan,
    planReady,
    projectRoot,
    readOnly,
    showError,
    warnings,
  ]);

  // ⌘↩ 仅提交当前激活项目的待写入草稿（弹层打开时交给弹层处理）
  useEffect(() => {
    if (count === 0) return;
    const onKey = (e: KeyboardEvent) => {
      if (!(e.metaKey || e.ctrlKey) || e.key !== "Enter" || e.repeat) return;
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

  const computing = syncPlanQuery.isFetching || syncPlanQuery.isPlaceholderData;
  const previewOff = readOnly
    ? readOnlyReason
    : !context.hasManifest
      ? "这个项目还没有 fangcun.toml，算不出会改哪些文件"
      : null;
  // 收起只对当前这组路径有效：路径一变就重新展开，写入前总能看到全部路径。
  const pathsKey = [projectRoot, ...(plan?.changes ?? []).map((c) => c.path).sort()].join("\n");
  const listOpen = needsConfirmModal || collapsedFor !== pathsKey;

  const recompute = async () => {
    const res = await syncPlanQuery.refetch();
    // 失败原因由清单区写出，附「重试」
    if (res.isError || !res.data) return;
    if (!draft.stale) return;
    markStale(projectRoot, false);
    showToast("✓ 已按最新配置文件重算，你的开关改动已保留");
  };

  return (
    <section
      ref={dockRef}
      aria-label="待写入改动确认条"
      data-testid="apply-dock"
      className={cn(
        "fc-glass-float fixed right-6 bottom-4 z-25 flex max-h-[calc(100vh-68px)] flex-col gap-2 rounded-md border bg-glass-raised px-3.5 py-[11px] shadow-glass-float transition-[left,border-color] duration-base ease-out-quart max-[960px]:right-3.5 max-[960px]:left-3.5",
        sidebarCollapsed ? "left-6" : "left-[248px]",
        warnings.length > 0 || draft.stale ? "border-warn-border" : "border-accent-line",
      )}
    >
      {draft.stale ? (
        <NoticeRow
          tone="danger"
          density="compact"
          role="alert"
          className="shrink-0"
          action={
            <Button size="sm" variant="primary" onClick={() => void recompute()}>
              按最新配置重算
            </Button>
          }
        >
          <strong>配置文件已在外部被修改</strong>
          ：已暂停写入以防覆盖手动修改，点击「按最新配置重算」会保留当前待写入改动。
        </NoticeRow>
      ) : null}

      {draft.failure ? (
        <div data-testid="dock-failure" className="shrink-0">
          <NoticeRow
            tone="danger"
            density="compact"
            role="alert"
            action={
              syncPlanQuery.isError && !computing ? (
                <Button size="sm" onClick={() => void recompute()}>
                  重新计算
                </Button>
              ) : undefined
            }
          >
            {draft.failure}。
            {computing
              ? "正在按现在的文件重新计算变更计划。"
              : syncPlanQuery.isError
                ? "新的变更计划没算出来。"
                : `变更计划已按现在的文件重新计算，核对后点「${needsConfirmModal ? "核对并写入" : "写入"}」。`}
          </NoticeRow>
        </div>
      ) : null}

      {warnings.length > 0 ? (
        <div data-dock-warnings="" className="min-h-[36px] overflow-y-auto">
          <NoticeRow tone="warn" density="compact">
            <div className="flex flex-col gap-[3px]">
              {warnings.map((w) => (
                <div key={w}>{w}</div>
              ))}
            </div>
          </NoticeRow>
        </div>
      ) : null}

      <div className="flex shrink-0 flex-wrap items-center gap-2.5">
        <div className="flex min-w-[220px] flex-1 flex-wrap items-center gap-[7px] text-[13px] font-semibold text-tx-1">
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

        <div className="flex flex-wrap items-center gap-1.5">
          {needsConfirmModal ? null : (
            <Button
              size="sm"
              variant="quiet"
              onClick={() => setCollapsedFor(listOpen ? pathsKey : null)}
            >
              {listOpen ? "收起明细" : "查看明细"}
            </Button>
          )}
          <Button size="sm" disabled={applying} onClick={() => clearProject(projectRoot)}>
            放弃改动
          </Button>
          {draft.stale ? null : (
            <Button
              variant="primary"
              data-testid="dock-apply-btn"
              busy={applying}
              busyLabel="写入中…"
              disabled={readOnly || !planReady}
              onClick={() => void handleApply()}
            >
              {needsConfirmModal ? "核对并写入" : "写入"}
            </Button>
          )}
        </div>
      </div>

      <div data-dock-changes="" className="min-h-[40px] overflow-y-auto border-t border-line pt-2">
        {previewOff ? (
          <div className="text-[12px] text-tx-2">{previewOff}</div>
        ) : (
          <ChangeSummary
            changes={plan?.changes}
            loading={computing || (!plan && !syncPlanQuery.isError)}
            error={syncPlanQuery.isError ? syncPlanQuery.error : undefined}
            // 写入失败后的重算入口在上面那条说明里，叫「重新计算」，免得和重试写入混淆。
            onRetry={draft.failure ? undefined : () => void recompute()}
            showList={listOpen}
          />
        )}
      </div>
    </section>
  );
}
