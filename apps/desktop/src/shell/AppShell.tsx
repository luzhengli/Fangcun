import { useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";
import { Outlet, useNavigate } from "react-router";
import { DetailDrawer } from "@/components/DetailDrawer";
import { CommandPalette } from "@/components/modals/CommandPalette";
import { ModalHost } from "@/components/modals/ModalHost";
import { SettingsModal } from "@/components/modals/SettingsModal";
import { ToastHost } from "@/components/ui/Toast";
import { insideTauri } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import { prefetchIdleWarmup } from "@/ipc/prefetch";
import { invalidateForKernelEvents } from "@/ipc/queries";
import type { KernelEventExt } from "@/ipc/types";
import { useDrafts } from "@/state/drafts";
import { useUi } from "@/state/ui";
import { INBOX_PATH, SHARED_PATH, TIMEMACHINE_PATH } from "./nav";
import { ShellNotices } from "./ShellNotices";
import { Sidebar } from "./Sidebar";

const KERNEL_EVENT_COALESCE_MS = 80;

function isKernelEvent(value: unknown): value is KernelEventExt {
  if (typeof value !== "object" || value === null) return false;
  const type = (value as { type?: unknown }).type;
  if (type === "journal-changed") return true;
  if (type === "drift-detected") {
    const ev = value as { project?: unknown; asset?: unknown };
    return typeof ev.project === "string" && typeof ev.asset === "string";
  }
  if (type === "manifest-changed") {
    const ev = value as { project?: unknown };
    return typeof ev.project === "string";
  }
  return false;
}

/**
 * 方案 B 窗口骨架：
 * - 主区顶部常驻说明（`ShellNotices`：设置文件读不出来、第一次关窗）；只读条在各页顶栏下
 * - 220px 3 空间左侧栏（窄于 960px 变滑出抽屉）
 * - 唯一 `<main>` 地标承载全宽主工作区
 * - 440px 详情抽屉、720px/460px 安全弹层宿主、居中悬浮设置、⌘K 面板、8s Toast
 */
export function AppShell() {
  useTauriOverlayAttr();
  useNativeMenuEvents();
  useGlobalShortcuts();
  useKernelEvents();
  useWindowFocusRecheck();
  useIdleWarmup();

  return (
    <div className="flex h-screen flex-col overflow-hidden bg-win text-tx-1">
      <div className="relative flex min-h-0 flex-1 overflow-hidden">
        <Sidebar />
        <main tabIndex={-1} className="flex min-h-0 min-w-0 flex-1 flex-col bg-win outline-none">
          <ShellNotices />
          <Outlet />
        </main>
      </div>
      <DetailDrawer />
      <ModalHost />
      <SettingsModal />
      <CommandPalette />
      <ToastHost />
    </div>
  );
}

function useTauriOverlayAttr() {
  useEffect(() => {
    if (!insideTauri()) return;
    document.documentElement.dataset.tauriOverlay = "true";
  }, []);
}

function useIdleWarmup() {
  const client = useQueryClient();
  useEffect(() => prefetchIdleWarmup(client, useUi.getState().tool), [client]);
}

function useKernelEvents() {
  const client = useQueryClient();
  useEffect(() => {
    if (!insideTauri()) return;
    let stop: (() => void) | undefined;
    let gone = false;
    let timer: number | undefined;
    const queue: KernelEventExt[] = [];

    const flush = () => {
      timer = undefined;
      if (queue.length === 0) return;
      const batch = queue.splice(0, queue.length);
      for (const ev of batch) {
        if (ev.type === "manifest-changed") {
          useDrafts.getState().markStale(ev.project, true);
        }
      }
      void invalidateForKernelEvents(client, batch);
    };

    void listen<KernelEventExt>("kernel-event", (event) => {
      const payload = isKernelEvent(event.payload)
        ? event.payload
        : ({ type: "journal-changed" } satisfies KernelEventExt);
      queue.push(payload);
      if (timer !== undefined) window.clearTimeout(timer);
      timer = window.setTimeout(flush, KERNEL_EVENT_COALESCE_MS);
    }).then((unlisten) => {
      if (gone) unlisten();
      else stop = unlisten;
    });

    return () => {
      gone = true;
      if (timer !== undefined) window.clearTimeout(timer);
      stop?.();
    };
  }, [client]);
}

/**
 * 窗口重新获得焦点时校准外部编辑：
 * - 在 Tauri 原生桌面内已由后端 `WindowEvent::Focused(true)` 统一触发并推送 `kernel-event`，
 *   避免浏览器焦点事件重复触发双扫描；
 * - 在纯 Web / 桥接模式下由前端兜底触发，并带进行中防重入守卫。
 */
function useWindowFocusRecheck() {
  const client = useQueryClient();
  useEffect(() => {
    if (insideTauri()) return;
    let inFlight = false;
    const onFocus = () => {
      if (inFlight) return;
      inFlight = true;
      void kernel
        .recheckProject(null)
        .then((events) => {
          if (!events || events.length === 0) return;
          for (const ev of events) {
            if (ev.type === "manifest-changed") {
              useDrafts.getState().markStale(ev.project, true);
            }
          }
          void invalidateForKernelEvents(client, events);
        })
        .catch(() => {})
        .finally(() => {
          inFlight = false;
        });
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [client]);
}

function useNativeMenuEvents() {
  const navigate = useNavigate();

  useEffect(() => {
    if (!insideTauri()) return;
    let gone = false;
    const stops: (() => void)[] = [];

    const bind = (name: string, handler: () => void) => {
      void listen(name, handler).then((unlisten) => {
        if (gone) unlisten();
        else stops.push(unlisten);
      });
    };

    bind("open-settings", () => useUi.getState().toggleSettings());
    bind("open-palette", () => useUi.getState().togglePalette());
    bind("toggle-sidebar", () => useUi.getState().toggleSidebarCollapsed());
    void listen<string>("navigate", (event) => {
      if (typeof event.payload === "string" && event.payload.startsWith("/")) {
        useUi.getState().setPaletteOpen(false);
        // 别名只换路径，查询参数原样带上。
        const at = event.payload.search(/[?#]/);
        const path = at < 0 ? event.payload : event.payload.slice(0, at);
        const rest = event.payload.slice(path.length);
        if (path === "/settings") {
          useUi.getState().setSettingsOpen(true);
        } else if (path === "/checkup") {
          navigate(INBOX_PATH + rest);
        } else if (path === "/global" || path === "/library") {
          useUi.getState().setSharedTab(path === "/library" ? "library" : "global");
          navigate(SHARED_PATH + rest);
        } else if (path === "/activity") {
          navigate(TIMEMACHINE_PATH + rest);
        } else {
          navigate(event.payload);
        }
      }
    }).then((unlisten) => {
      if (gone) unlisten();
      else stops.push(unlisten);
    });

    return () => {
      gone = true;
      for (const stop of stops) stop();
    };
  }, [navigate]);
}

/**
 * 全局快捷键：
 * - `⌘K`：打开或关闭快捷命令面板
 * - `⌘,`：打开或关闭居中悬浮设置浮层（双态切换，不跳转路由）
 * - `⌘1`–`⌘3`：直达收件箱 / 全局与技能库 / 时光机
 * - `Esc`：收起窄屏侧栏抽屉（弹窗与气泡由 Radix 自身处理 Esc）
 */
function useGlobalShortcuts() {
  const navigate = useNavigate();

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        useUi.getState().setSidebarMobileOpen(false);
        return;
      }

      // ⌃⌘S（macOS 标准切换侧栏快捷键）
      if (e.metaKey && e.ctrlKey && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "s") {
        e.preventDefault();
        useUi.getState().toggleSidebarCollapsed();
        return;
      }

      if (!(e.metaKey || e.ctrlKey) || e.altKey || e.shiftKey) return;

      if (e.key === "\\") {
        e.preventDefault();
        useUi.getState().toggleSidebarCollapsed();
        return;
      }

      if (e.key.toLowerCase() === "k") {
        e.preventDefault();
        useUi.getState().togglePalette();
        return;
      }

      if (e.key === ",") {
        e.preventDefault();
        useUi.getState().toggleSettings();
        return;
      }

      if (document.querySelector('[role="dialog"]')) return;

      if (e.key === "1") {
        e.preventDefault();
        navigate(INBOX_PATH);
      } else if (e.key === "2") {
        e.preventDefault();
        navigate(SHARED_PATH);
      } else if (e.key === "3") {
        e.preventDefault();
        navigate(TIMEMACHINE_PATH);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [navigate]);
}
