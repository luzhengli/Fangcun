import { type ReactNode, useEffect, useRef } from "react";
import { MenuIcon, PanelLeftOpenIcon } from "@/components/Icons";
import { Button } from "@/components/ui/Button";
import { cn } from "@/components/ui/cn";
import { insideTauri } from "@/ipc/client";
import { useUi } from "@/state/ui";
import { ReadOnlyBanner } from "./ReadOnlyBanner";
import { useUnderShellNotice } from "./ShellNotices";

export interface PageHeaderProps {
  /** 左侧主标题与附加控件（如页签）。 */
  children: ReactNode;
  /** 页面专属操作按钮（清单/历史/刷新/项目筛选/主行动按钮）。 */
  right?: ReactNode;
  /** 固定槽位的 Agent 切换器（全站同坐标锚定，切换页面或折叠侧栏零跳动）。 */
  agentSlot?: ReactNode;
  /** 固定最右槽位的紧凑搜索框（全站所有列表页同坐标锚定，零跳动）。 */
  searchSlot?: ReactNode;
  className?: string;
}

/**
 * 全站统一 52px 锁定高度吸顶页面顶栏（DESIGN.md §4.1–§4.4）：
 * - 与侧边栏顶栏严格保持 52px (`h-[52px] box-border flex-nowrap`)，确保横向底线零像素对齐；
 * - 吸顶 (`sticky top-0 z-20`) 允许页面内容从顶栏下方滚过，为半透明动态模糊提供真实折射背景；
 * - 右侧固定槽位顺序：`[right 页面操作] | [agentSlot Agent 切换] [searchSlot 紧凑搜索]`，
 *   保证 `AgentDropdown` 与 `SearchInput` 跨页面与侧栏折叠均保持零像素偏移；
 * - 空白区与标题默认支持 macOS 窗口拖拽 (`data-tauri-drag-region`)，交互控件自动豁免；
 * - Tauri Overlay 下桌面侧栏收起或窄屏时自动左留 82px macOS 红绿灯安全区（上面有外壳说明条时不留）；
 * - `⌘F` 聚焦 `searchSlot` 里的搜索框（弹窗打开时不抢焦点）。
 */
export function PageHeader({ children, right, agentSlot, searchSlot, className }: PageHeaderProps) {
  const sidebarCollapsed = useUi((s) => s.sidebarCollapsed);
  const toggleSidebar = useUi((s) => s.toggleSidebarCollapsed);
  const setMobileOpen = useUi((s) => s.setSidebarMobileOpen);
  const tauriOverlay =
    insideTauri() ||
    (typeof document !== "undefined" && document.documentElement.dataset.tauriOverlay === "true");
  // 上面有外壳说明条时，红绿灯落在说明条上，顶栏不用让位。
  const atTop = !useUnderShellNotice();
  const hasFixedSlots = Boolean(agentSlot || searchSlot);
  const headerRef = useRef<HTMLElement>(null);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const command = event.metaKey !== event.ctrlKey;
      if (!command || event.altKey || event.shiftKey || event.key.toLowerCase() !== "f") return;
      if (document.querySelector('[role="dialog"]')) return;
      const input = headerRef.current?.querySelector<HTMLInputElement>(
        "[data-header-search-slot] input",
      );
      if (!input) return;
      event.preventDefault();
      input.focus();
      input.select();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <div className="sticky top-0 z-20 shrink-0">
      <header
        ref={headerRef}
        data-tauri-drag-region=""
        data-page-header=""
        className={cn(
          "fc-drag-region fc-glass-bar box-border flex h-[52px] shrink-0 flex-nowrap items-center gap-2.5 border-b border-line bg-glass-header px-5 transition-[padding-left,background-color] duration-base ease-out-quart max-[960px]:px-3.5",
          atTop && "fc-main-header-mobile-safe",
          atTop && tauriOverlay && "max-[960px]:pl-[82px]",
          atTop && sidebarCollapsed && "fc-main-header-safe",
          atTop && sidebarCollapsed && tauriOverlay && "min-[961px]:pl-[82px]",
          className,
        )}
      >
        <Button
          variant="quiet"
          size="icon"
          aria-label="打开导航"
          onClick={() => setMobileOpen(true)}
          className="fc-no-drag hidden shrink-0 max-[960px]:inline-flex"
        >
          <MenuIcon />
        </Button>

        {sidebarCollapsed ? (
          <Button
            variant="quiet"
            size="icon"
            data-testid="sidebar-expand-btn"
            aria-label="展开侧栏"
            title="展开侧栏（⌘\）"
            onClick={toggleSidebar}
            className="fc-no-drag shrink-0 max-[960px]:hidden"
          >
            <PanelLeftOpenIcon />
          </Button>
        ) : null}

        {children}

        <span data-tauri-drag-region="" className="h-full min-w-2 flex-1" />

        {right || hasFixedSlots ? (
          <div className="fc-no-drag flex shrink-0 items-center gap-2">
            {right ? (
              <div data-header-actions="" className="flex shrink-0 items-center gap-1.5">
                {right}
              </div>
            ) : null}

            {right && hasFixedSlots ? (
              <span aria-hidden="true" className="h-4 w-px shrink-0 bg-line" />
            ) : null}

            {agentSlot ? (
              <div data-header-agent-slot="" className="flex shrink-0 items-center">
                {agentSlot}
              </div>
            ) : null}

            {searchSlot ? (
              <div
                data-header-search-slot=""
                className="flex w-[184px] shrink-0 items-center max-[1024px]:w-[156px]"
              >
                {searchSlot}
              </div>
            ) : null}
          </div>
        ) : null}
      </header>
      <ReadOnlyBanner />
    </div>
  );
}
