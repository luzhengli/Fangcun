import { useLocation, useNavigate } from "react-router";
import {
  ChevronDownIcon,
  ClockIcon,
  FolderPlusIcon,
  InboxIcon,
  LayersIcon,
  PanelLeftCloseIcon,
  PlusIcon,
  RefreshIcon,
  SettingsIcon,
  ShieldIcon,
} from "@/components/Icons";
import { StatusDot } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { cn } from "@/components/ui/cn";
import { insideTauri } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import {
  useCheckup,
  useGlobalOverview,
  useProjects,
  useReadOnly,
  useReadOnlyReason,
  useRescan,
} from "@/ipc/queries";
import { errorText } from "@/lib/format";
import { getDraftChangeCount, useDrafts } from "@/state/drafts";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";
import { INBOX_PATH, projectPath, SHARED_PATH, TIMEMACHINE_PATH } from "./nav";

/**
 * 侧栏计数：读到了给数字；读取失败给「—」和原因，上次读到过非零的数就留着并记 `stale`；
 * 还不知道时返回 `null`（不显示）。
 */
function countOf<T>(
  query: { data: T | undefined; isError: boolean; error: unknown; isPlaceholderData?: boolean },
  count: (data: T) => number,
): { value: number | null; title?: string; stale?: boolean } | null {
  if (query.data !== undefined && !query.isPlaceholderData) {
    const value = count(query.data);
    if (!query.isError) return { value };
    // 旧的「0」不能当结论。
    if (value > 0) return { value, title: errorText(query.error), stale: true };
  }
  if (query.isError) return { value: null, title: errorText(query.error) };
  return null;
}

function StaleDot({ count }: { count: { stale?: boolean } }) {
  return count.stale ? <StatusDot tone="warn" label="这次没读到" /> : null;
}

function projectDot(state: string | null, pending: number) {
  if (pending > 0 && state === "script-changed") {
    return { tone: "danger", label: "脚本变更" } as const;
  }
  if (pending > 0) return { tone: "warn", label: "有待处理" } as const;
  if (state === "drifted") return { tone: "warn", label: "本地已改" } as const;
  return { tone: "ok", label: "无待处理" } as const;
}

/**
 * 极简 3 空间左侧栏（224px，桌面支持平滑收起，窄于 960px 自动切滑出抽屉）：
 * - 顶栏锁定 `h-[52px] box-border` 与右侧主顶栏零像素对齐，左侧留出 82px macOS 红绿灯安全区
 * - 固定 3 空间：收件箱（唯一口径待办数）、全局与技能库（随当前选中 Agent 联动）、时光机（不带数字）
 * - 去重「我的项目」：已接入项目 + 可折叠「最近发现」（极简图标触发接入）+「+ 接入本地项目」
 * - 底部：「重新体检」「设置 ⌘,」两个带文字的按钮 + 一行「本地优先」
 */
export function Sidebar() {
  const location = useLocation();
  const navigate = useNavigate();
  const readOnly = useReadOnly();
  const readOnlyReason = useReadOnlyReason("只读模式");
  const projectsQuery = useProjects();
  const checkupQuery = useCheckup();
  const globalTool = useUi((s) => s.globalTool);
  const globalQuery = useGlobalOverview(globalTool);
  const draftsByProject = useDrafts((s) => s.byProject);
  const desktopCollapsed = useUi((s) => s.sidebarCollapsed);
  const toggleDesktopCollapsed = useUi((s) => s.toggleSidebarCollapsed);
  const mobileOpen = useUi((s) => s.sidebarMobileOpen);
  const setMobileOpen = useUi((s) => s.setSidebarMobileOpen);
  const recentCollapsed = useUi((s) => s.recentCollapsed);
  const toggleRecent = useUi((s) => s.toggleRecentCollapsed);
  const openSettings = useUi((s) => s.setSettingsOpen);
  const openModal = useModals((s) => s.openModal);
  const showToast = useToast((s) => s.show);
  const showError = useToast((s) => s.showError);
  const rescan = useRescan();
  const noteRescan = useUi((s) => s.noteRescan);

  const projects = projectsQuery.data ?? [];
  const registered = projects.filter((p) => p.registered);
  const discovered = projects.filter((p) => !p.registered);

  const inboxCount = countOf(
    checkupQuery,
    (report) => report.findings.filter((f) => f.status === "pending").length,
  );
  const globalCount = countOf(globalQuery, (overview) => overview.rows.length);
  const projectCount = countOf(projectsQuery, () => registered.length);

  const isInbox = location.pathname === INBOX_PATH || location.pathname === "/checkup";
  const isShared =
    location.pathname === SHARED_PATH ||
    location.pathname === "/global" ||
    location.pathname === "/library";
  const isTimeMachine = location.pathname === TIMEMACHINE_PATH || location.pathname === "/activity";

  const activeProjectId = location.pathname.startsWith("/projects/")
    ? decodeURIComponent(location.pathname.slice("/projects/".length))
    : null;

  const go = (to: string) => {
    setMobileOpen(false);
    navigate(to);
  };

  const handleAddLocalProject = async () => {
    if (readOnly) return;
    setMobileOpen(false);
    try {
      const picked = await kernel.pickDirectory("选择要接入的项目目录");
      if (!picked) return;
      const found = projects.find((p) => p.id === picked);
      openModal({
        kind: "onboard",
        projectRoot: picked,
        projectName: found?.name ?? picked.split("/").pop() ?? "新项目",
        projectPath: found?.path ?? picked,
      });
    } catch (err) {
      showError(`选择目录失败：${errorText(err)}`, {
        onRetry: () => void handleAddLocalProject(),
      });
    }
  };

  const handleRescan = () => {
    rescan.mutate(undefined, {
      onSuccess: () => {
        noteRescan();
        showToast("✓ 已重新体检（未改动任何文件）");
      },
      onError: (err) => showError(`重新体检失败：${errorText(err)}`, { onRetry: handleRescan }),
    });
  };

  const tauriOverlay =
    insideTauri() ||
    (typeof document !== "undefined" && document.documentElement.dataset.tauriOverlay === "true");

  return (
    <>
      {mobileOpen ? (
        <div
          aria-hidden="true"
          onClick={() => setMobileOpen(false)}
          className="fixed inset-0 z-19 hidden bg-veil-soft backdrop-blur-[4px] max-[960px]:block"
        />
      ) : null}

      <aside
        aria-label="主导航"
        data-sidebar-collapsed={desktopCollapsed ? "true" : "false"}
        className={cn(
          "z-20 flex min-h-0 shrink-0 flex-col overflow-hidden border-r border-line bg-side transition-[width,border-color,transform] duration-base ease-out-quart",
          desktopCollapsed ? "min-[960px]:w-0 min-[960px]:border-r-0" : "w-[224px]",
          "max-[960px]:fc-glass-modal max-[960px]:fixed max-[960px]:top-0 max-[960px]:bottom-0 max-[960px]:left-0 max-[960px]:w-[224px] max-[960px]:bg-glass-side max-[960px]:duration-slow max-[960px]:ease-out-expo",
          // 收起时不带阴影，否则会漏到窗口左缘
          mobileOpen
            ? "max-[960px]:translate-x-0 max-[960px]:shadow-pop"
            : "max-[960px]:-translate-x-full",
        )}
      >
        <div
          className={cn(
            "flex min-h-0 w-[224px] shrink-0 flex-1 flex-col overflow-y-auto overflow-x-hidden transition-[opacity,transform] duration-base ease-out-quart",
            desktopCollapsed &&
              "min-[960px]:pointer-events-none min-[960px]:-translate-x-3 min-[960px]:opacity-0",
          )}
        >
          {/* 52px 锁定高度顶栏：Tauri Overlay 下左留 80px 红绿灯安全区，全栏可拖拽，滚入半透明磨砂，与主区底线零像素对齐 */}
          <div
            data-tauri-drag-region=""
            data-sidebar-header=""
            className={cn(
              "fc-drag-region fc-glass-bar fc-side-header-safe sticky top-0 z-10 box-border flex h-[52px] shrink-0 flex-nowrap items-center gap-2 border-b border-line bg-glass-side pr-2.5 pl-3.5",
              tauriOverlay && "pl-[80px]",
            )}
          >
            <div data-tauri-drag-region="" className="flex min-w-0 flex-1 items-center select-none">
              <span
                data-tauri-drag-region=""
                data-brand-mark=""
                className="inline-flex items-center gap-[3px]"
              >
                <span
                  data-tauri-drag-region=""
                  className="grid h-5 w-5 shrink-0 place-items-center rounded-[5px] bg-cta text-[12px] leading-none font-bold text-on-cta"
                >
                  方
                </span>
                <span
                  data-tauri-drag-region=""
                  className="text-[13.5px] leading-none font-semibold text-tx-1 whitespace-nowrap"
                >
                  寸
                </span>
              </span>
            </div>

            <Button
              variant="quiet"
              size="iconSm"
              data-testid="sidebar-collapse-btn"
              aria-label="收起侧栏"
              title="收起侧栏（⌘\）"
              onClick={toggleDesktopCollapsed}
              className="fc-no-drag shrink-0 max-[960px]:hidden"
            >
              <PanelLeftCloseIcon />
            </Button>
          </div>

          <div className="flex-1 px-2 py-2.5">
            <nav aria-label="主空间" className="mb-3.5">
              <button
                type="button"
                onClick={() => go(INBOX_PATH)}
                aria-current={isInbox ? "page" : undefined}
                className={cn(
                  "mb-px flex w-full items-center gap-2 rounded-sm border-0 px-[9px] py-[7px] text-left font-medium transition-colors duration-fast ease-out-quart",
                  isInbox
                    ? "bg-accent-weak font-semibold text-accent"
                    : "bg-transparent text-tx-2 hover:bg-fill-1 hover:text-tx-1",
                )}
              >
                <InboxIcon />
                <span className="min-w-0 flex-1 truncate">收件箱</span>
                {inboxCount ? <StaleDot count={inboxCount} /> : null}
                {inboxCount ? (
                  <span
                    data-testid="sidebar-inbox-badge"
                    title={inboxCount.title}
                    className={cn(
                      "rounded-full px-1.5 text-[11px] leading-[18px] font-semibold tabular-nums",
                      inboxCount.value ? "bg-warn-weak text-warn" : "bg-fill-1 text-tx-3",
                    )}
                  >
                    {inboxCount.value ?? "—"}
                  </span>
                ) : null}
              </button>

              <button
                type="button"
                onClick={() => go(SHARED_PATH)}
                aria-current={isShared ? "page" : undefined}
                className={cn(
                  "mb-px flex w-full items-center gap-2 rounded-sm border-0 px-[9px] py-[7px] text-left font-medium transition-colors duration-fast ease-out-quart",
                  isShared
                    ? "bg-accent-weak font-semibold text-accent"
                    : "bg-transparent text-tx-2 hover:bg-fill-1 hover:text-tx-1",
                )}
              >
                <LayersIcon />
                <span className="min-w-0 flex-1 truncate">全局与技能库</span>
                {globalCount ? <StaleDot count={globalCount} /> : null}
                {globalCount ? (
                  <span
                    data-testid="sidebar-shared-badge"
                    title={globalCount.title}
                    className="rounded-full bg-fill-2 px-1.5 text-[11px] leading-[18px] font-semibold text-tx-2 tabular-nums"
                  >
                    {globalCount.value ?? "—"}
                  </span>
                ) : null}
              </button>

              <button
                type="button"
                onClick={() => go(TIMEMACHINE_PATH)}
                aria-current={isTimeMachine ? "page" : undefined}
                className={cn(
                  "mb-px flex w-full items-center gap-2 rounded-sm border-0 px-[9px] py-[7px] text-left font-medium transition-colors duration-fast ease-out-quart",
                  isTimeMachine
                    ? "bg-accent-weak font-semibold text-accent"
                    : "bg-transparent text-tx-2 hover:bg-fill-1 hover:text-tx-1",
                )}
              >
                <ClockIcon />
                <span className="min-w-0 flex-1 truncate">时光机</span>
              </button>
            </nav>

            <div className="mb-3.5">
              <div className="flex items-center justify-between px-[9px] pt-1 pb-[5px] text-[11px] font-semibold text-tx-3">
                <span>我的项目</span>
                {projectCount ? (
                  <span
                    className="inline-flex items-center gap-1 tabular-nums"
                    title={projectCount.title}
                  >
                    <StaleDot count={projectCount} />
                    {projectCount.value ?? "—"}
                  </span>
                ) : null}
              </div>

              {projectsQuery.isError && registered.length > 0 ? (
                <div role="status" className="px-[9px] py-1.5 text-[12px] text-warn">
                  <div className="break-words">
                    这次没读到项目列表：{errorText(projectsQuery.error)}。下面是上次读到的。
                  </div>
                  <Button size="sm" className="mt-1" onClick={() => void projectsQuery.refetch()}>
                    重试
                  </Button>
                </div>
              ) : null}

              {projectsQuery.data === undefined ||
              (projectsQuery.isError && registered.length === 0) ? (
                projectsQuery.isError ? (
                  <div role="alert" className="px-[9px] py-1.5 text-[12px] text-danger">
                    <div className="break-words">
                      项目列表读取失败：{errorText(projectsQuery.error)}
                    </div>
                    <Button size="sm" className="mt-1" onClick={() => void projectsQuery.refetch()}>
                      重试
                    </Button>
                  </div>
                ) : (
                  <div aria-busy="true" className="h-[29px]" />
                )
              ) : registered.length === 0 ? (
                <div className="px-[9px] py-1.5 text-[12px] text-tx-3">还没有接入的项目</div>
              ) : (
                registered.map((p) => {
                  const active = activeProjectId === p.id;
                  const pending = p.pending ?? 0;
                  const draftN = getDraftChangeCount(draftsByProject[p.id]);
                  const dot = projectDot(p.state, pending);

                  return (
                    <button
                      key={p.id}
                      type="button"
                      title={p.path}
                      onClick={() => go(projectPath(p.id))}
                      aria-current={active ? "page" : undefined}
                      data-project-nav={p.name}
                      className={cn(
                        "mb-px flex w-full items-center gap-2 rounded-sm border-0 px-[9px] py-[7px] text-left font-medium transition-colors duration-fast ease-out-quart",
                        active
                          ? "bg-accent-weak font-semibold text-accent"
                          : "bg-transparent text-tx-2 hover:bg-fill-1 hover:text-tx-1",
                      )}
                    >
                      <StatusDot tone={dot.tone} label={dot.label} />
                      <span className="min-w-0 flex-1 truncate">{p.name}</span>
                      {draftN > 0 ? (
                        <span
                          title={`有 ${draftN} 项待写入`}
                          className="rounded-full bg-accent-weak px-1.5 text-[10.5px] leading-[18px] font-semibold text-accent tabular-nums"
                        >
                          待写 {draftN}
                        </span>
                      ) : null}
                      {pending > 0 ? (
                        <span
                          title={`${pending} 项待处理`}
                          data-project-pending={p.name}
                          className="rounded-full bg-warn-weak px-1.5 text-[11px] leading-[18px] font-semibold text-warn tabular-nums"
                        >
                          {pending}
                        </span>
                      ) : null}
                    </button>
                  );
                })
              )}

              {discovered.length > 0 ? (
                <div className="mt-2.5">
                  <button
                    type="button"
                    aria-expanded={!recentCollapsed}
                    onClick={toggleRecent}
                    className="flex w-full items-center justify-between border-0 bg-transparent px-[9px] pt-1 pb-[5px] text-[11px] font-semibold text-tx-3 transition-colors duration-micro ease-fc hover:text-tx-1"
                  >
                    <span className="inline-flex items-center gap-1">
                      <ChevronDownIcon
                        size="sm"
                        className={cn(
                          "transition-transform duration-base ease-out-quart",
                          recentCollapsed && "-rotate-90",
                        )}
                      />
                      <span>最近发现</span>
                    </span>
                    <span className="tabular-nums">{discovered.length}</span>
                  </button>
                  <div
                    className={cn(
                      "grid transition-[grid-template-rows,opacity] duration-base ease-out-quart",
                      recentCollapsed ? "grid-rows-[0fr] opacity-0" : "grid-rows-[1fr] opacity-100",
                    )}
                  >
                    <div className="overflow-hidden">
                      {discovered.map((p) => (
                        <div
                          key={p.id}
                          title={p.path}
                          data-discovered-row={p.name}
                          className="group flex items-center gap-1.5 rounded-sm py-[5px] pr-1.5 pl-[9px] text-[12.5px] text-tx-3 transition-colors duration-fast ease-out-quart hover:bg-fill-1 hover:text-tx-1"
                        >
                          <StatusDot tone="hollow" label="未接入" />
                          <span className="min-w-0 flex-1 truncate">{p.name}</span>
                          <button
                            type="button"
                            disabled={readOnly}
                            aria-label={`接入 ${p.name}`}
                            title={readOnly ? readOnlyReason : `接入项目 ${p.name}`}
                            onClick={() => {
                              setMobileOpen(false);
                              openModal({
                                kind: "onboard",
                                projectRoot: p.id,
                                projectName: p.name,
                                projectPath: p.path,
                              });
                            }}
                            className="inline-flex h-[22px] w-[22px] shrink-0 items-center justify-center rounded-sm border-0 bg-transparent p-0 text-tx-4 opacity-70 transition-[color,background-color,opacity,transform] duration-fast ease-out-quart hover:bg-accent-weak hover:text-accent active:scale-[0.95] group-hover:text-tx-2 group-hover:opacity-100 focus-visible:opacity-100 disabled:pointer-events-none disabled:opacity-30"
                          >
                            <FolderPlusIcon size="sm" />
                          </button>
                        </div>
                      ))}
                    </div>
                  </div>
                </div>
              ) : null}

              <button
                type="button"
                disabled={readOnly}
                title={readOnly ? readOnlyReason : "选择本地代码目录接入方寸"}
                onClick={() => void handleAddLocalProject()}
                className="mt-1.5 flex w-full items-center gap-[7px] rounded-sm border border-dashed border-line-2 bg-transparent px-[9px] py-1.5 text-[12.5px] font-medium text-tx-2 transition-colors duration-micro ease-fc hover:border-accent hover:bg-accent-weak hover:text-accent disabled:opacity-45"
              >
                <PlusIcon />
                <span>接入本地项目</span>
              </button>
            </div>
          </div>

          <div className="fc-glass-bar sticky bottom-0 z-10 flex shrink-0 flex-col gap-1 border-t border-line bg-glass-side px-2 py-2">
            <div className="flex items-center gap-1">
              <Button
                variant="quiet"
                size="sm"
                className="flex-1"
                title="重新体检本机配置（只读不改文件）"
                onClick={handleRescan}
                busy={rescan.isPending}
                busyLabel={
                  <>
                    <RefreshIcon className="animate-fc-spin" />
                    <span>体检中…</span>
                  </>
                }
              >
                <RefreshIcon />
                <span>重新体检</span>
              </Button>
              <Button
                variant="quiet"
                size="sm"
                className="flex-1"
                title="设置（⌘,）"
                onClick={() => openSettings(true)}
              >
                <SettingsIcon />
                <span>设置</span>
                <span aria-hidden="true" className="text-[11px] text-tx-3">
                  ⌘,
                </span>
              </Button>
            </div>
            <span className="inline-flex items-center justify-center gap-1 text-[11px] text-tx-3">
              <ShieldIcon />
              <span>本地优先</span>
            </span>
          </div>
        </div>
      </aside>
    </>
  );
}
