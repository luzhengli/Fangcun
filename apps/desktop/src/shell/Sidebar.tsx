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
  useActivity,
  useCheckup,
  useGlobalOverview,
  useProjects,
  useReadOnly,
  useRescan,
} from "@/ipc/queries";
import { getDraftChangeCount, useDrafts } from "@/state/drafts";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";
import { INBOX_PATH, projectPath, SHARED_PATH, TIMEMACHINE_PATH } from "./nav";

const ALL_ACTIVITY_FILTER = { kind: null, project: null } as const;

/**
 * 极简 3 空间左侧栏（224px，桌面支持平滑收起，窄于 960px 自动切滑出抽屉）：
 * - 顶栏锁定 `h-[52px] box-border` 与右侧主顶栏零像素对齐，左侧留出 82px macOS 红绿灯安全区
 * - 固定 3 空间：收件箱（唯一口径待办数）、全局与技能库（随当前选中 Agent 联动）、时光机
 * - 去重「我的项目」：已接入项目 + 可折叠「最近发现」（极简图标触发接入）+「+ 接入本地项目」
 * - 底部：本地优先图标 + 重新扫描 / 齿轮设置 ⌘, 极简图标按钮
 */
export function Sidebar() {
  const location = useLocation();
  const navigate = useNavigate();
  const readOnly = useReadOnly();
  const projectsQuery = useProjects();
  const checkupQuery = useCheckup();
  const globalTool = useUi((s) => s.globalTool);
  const globalQuery = useGlobalOverview(globalTool);
  const activityQuery = useActivity(ALL_ACTIVITY_FILTER);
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
  const rescan = useRescan();

  const projects = projectsQuery.data ?? [];
  const registered = projects.filter((p) => p.registered);
  const discovered = projects.filter((p) => !p.registered);

  const pendingFindings = (checkupQuery.data?.findings ?? []).filter((f) => f.status === "pending");
  const inboxCount = pendingFindings.length;
  const globalCount = globalQuery.data?.rows.length ?? 0;
  const snapshotCount = activityQuery.data?.length ?? 0;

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
      const picked = await kernel.pickDirectory();
      if (!picked) return;
      const found = projects.find((p) => p.id === picked);
      openModal({
        kind: "onboard",
        projectRoot: picked,
        projectName: found?.name ?? picked.split("/").pop() ?? "新项目",
        projectPath: found?.path ?? picked,
      });
    } catch (err) {
      showToast(`选择目录失败：${err instanceof Error ? err.message : String(err)}`);
    }
  };

  const handleRescan = () => {
    rescan.mutate(undefined, {
      onSuccess: () => showToast("✓ 已重新扫描本机配置（未改动任何文件）"),
      onError: (err) =>
        showToast(`重新扫描失败：${err instanceof Error ? err.message : String(err)}`),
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
          desktopCollapsed ? "min-[961px]:w-0 min-[961px]:border-r-0" : "w-[224px]",
          "max-[960px]:fc-glass-modal max-[960px]:fixed max-[960px]:top-0 max-[960px]:bottom-0 max-[960px]:left-0 max-[960px]:w-[224px] max-[960px]:bg-glass-side max-[960px]:shadow-pop max-[960px]:duration-slow max-[960px]:ease-out-expo",
          mobileOpen ? "max-[960px]:translate-x-0" : "max-[960px]:-translate-x-full",
        )}
      >
        <div
          className={cn(
            "flex min-h-0 w-[224px] shrink-0 flex-1 flex-col overflow-y-auto overflow-x-hidden transition-[opacity,transform] duration-base ease-out-quart",
            desktopCollapsed &&
              "min-[961px]:pointer-events-none min-[961px]:-translate-x-3 min-[961px]:opacity-0",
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
                <span
                  data-testid="sidebar-inbox-badge"
                  className={cn(
                    "rounded-full px-1.5 text-[11px] leading-[18px] font-semibold tabular-nums",
                    inboxCount > 0 ? "bg-warn-weak text-warn" : "bg-fill-1 text-tx-3",
                  )}
                >
                  {inboxCount}
                </span>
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
                <span
                  data-testid="sidebar-shared-badge"
                  className="rounded-full bg-fill-2 px-1.5 text-[11px] leading-[18px] font-semibold text-tx-2 tabular-nums"
                >
                  {globalCount}
                </span>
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
                <span className="rounded-full bg-fill-2 px-1.5 text-[11px] leading-[18px] font-semibold text-tx-2 tabular-nums">
                  {snapshotCount}
                </span>
              </button>
            </nav>

            <div className="mb-3.5">
              <div className="flex items-center justify-between px-[9px] pt-1 pb-[5px] text-[11px] font-semibold text-tx-3">
                <span>我的项目</span>
                <span className="tabular-nums">{registered.length}</span>
              </div>

              {registered.length === 0 ? (
                <div className="px-[9px] py-1.5 text-[12px] text-tx-3">还没有接入的项目</div>
              ) : (
                registered.map((p) => {
                  const active = activeProjectId === p.id;
                  const pending = p.pending ?? 0;
                  const draftN = getDraftChangeCount(draftsByProject[p.id]);
                  const dotTone =
                    pending > 0
                      ? p.state === "script-changed"
                        ? "danger"
                        : "warn"
                      : p.state === "drifted"
                        ? "warn"
                        : "ok";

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
                      <StatusDot tone={dotTone} />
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
                          title={`${pending} 项待决定`}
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
                          <StatusDot tone="hollow" />
                          <span className="min-w-0 flex-1 truncate">{p.name}</span>
                          <button
                            type="button"
                            disabled={readOnly}
                            aria-label={`接入 ${p.name}`}
                            title={readOnly ? "只读保护中" : `接入项目 ${p.name}`}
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
                title={readOnly ? "只读保护中" : "选择本地代码目录接入方寸"}
                onClick={() => void handleAddLocalProject()}
                className="mt-1.5 flex w-full items-center gap-[7px] rounded-sm border border-dashed border-line-2 bg-transparent px-[9px] py-1.5 text-[12.5px] font-medium text-tx-2 transition-colors duration-micro ease-fc hover:border-accent hover:bg-accent-weak hover:text-accent disabled:opacity-45"
              >
                <PlusIcon />
                <span>接入本地项目</span>
              </button>
            </div>
          </div>

          <div className="fc-glass-bar sticky bottom-0 z-10 flex shrink-0 items-center justify-between gap-1.5 border-t border-line bg-glass-side px-2.5 py-2">
            <span className="inline-flex items-center gap-1 text-[11px] text-tx-3">
              <ShieldIcon />
              <span>本地优先</span>
            </span>
            <div className="flex items-center gap-1">
              <Button
                variant="quiet"
                size="iconSm"
                aria-label="重新扫描"
                title="重新扫描本机配置（只读不改文件）"
                onClick={handleRescan}
                disabled={rescan.isPending}
              >
                <RefreshIcon className={cn(rescan.isPending && "animate-fc-spin")} />
              </Button>
              <Button
                variant="quiet"
                size="iconSm"
                aria-label="设置"
                title="设置（⌘,）"
                onClick={() => openSettings(true)}
              >
                <SettingsIcon />
              </Button>
            </div>
          </div>
        </div>
      </aside>
    </>
  );
}
