import { create } from "zustand";
import type { ToolId } from "@/ipc/bindings/ToolId";

export type ThemePreference = "system" | "light" | "dark";

function readTheme(): ThemePreference {
  try {
    const v = typeof localStorage !== "undefined" ? localStorage.getItem("fangcun.theme") : null;
    if (v === "light" || v === "dark" || v === "system") return v;
  } catch {
    // 忽略只读存储
  }
  return "system";
}

function readSidebarCollapsed(): boolean {
  try {
    return typeof localStorage !== "undefined"
      ? localStorage.getItem("fangcun.sidebarCollapsed") === "1"
      : false;
  } catch {
    return false;
  }
}

export function applyThemeToDocument(theme: ThemePreference): void {
  if (typeof document === "undefined") return;
  if (theme === "light" || theme === "dark") {
    document.documentElement.dataset.theme = theme;
  } else {
    delete document.documentElement.dataset.theme;
  }
}

function persistTheme(theme: ThemePreference): void {
  applyThemeToDocument(theme);
  try {
    if (typeof localStorage !== "undefined") {
      localStorage.setItem("fangcun.theme", theme);
    }
  } catch {
    // 忽略只读存储
  }
}

function persistSidebarCollapsed(collapsed: boolean): void {
  try {
    if (typeof localStorage !== "undefined") {
      localStorage.setItem("fangcun.sidebarCollapsed", collapsed ? "1" : "0");
    }
  } catch {
    // 忽略只读存储
  }
}

interface UiState {
  /** 外观偏好（支持 4 象限主题：跟随系统 / 显式浅色 / 显式深色）。 */
  theme: ThemePreference;
  setTheme: (theme: ThemePreference) => void;
  /** 项目页当前选择的 Agent。 */
  tool: ToolId;
  setTool: (tool: ToolId) => void;
  /** 全局与技能库页当前选择的 Agent（与侧栏徽标同步）。 */
  globalTool: ToolId;
  setGlobalTool: (tool: ToolId) => void;
  /** 全局与技能库页当前页签。 */
  sharedTab: "global" | "library";
  setSharedTab: (tab: "global" | "library") => void;
  /** 紧凑预算条着色维度：按类型 / 按来源层。 */
  budgetMode: "kind" | "layer";
  toggleBudgetMode: () => void;
  /** 桌面宽屏（>=960px）侧边栏是否收起。 */
  sidebarCollapsed: boolean;
  setSidebarCollapsed: (collapsed: boolean) => void;
  toggleSidebarCollapsed: () => void;
  /** 窄屏（<960px）抽屉侧栏是否展开。 */
  sidebarMobileOpen: boolean;
  setSidebarMobileOpen: (open: boolean) => void;
  /** 侧栏「最近发现」分组是否折叠。 */
  recentCollapsed: boolean;
  toggleRecentCollapsed: () => void;
  /** 居中悬浮设置弹层（⌘, 双态开关，不跳转路由）。 */
  settingsOpen: boolean;
  setSettingsOpen: (open: boolean) => void;
  toggleSettings: () => void;
  /** 本次运行里主动「重新体检」成功的次数。收件箱据此清掉处理过的行。 */
  rescanCount: number;
  noteRescan: () => void;
  /** ⌘K 快捷命令面板。 */
  paletteOpen: boolean;
  setPaletteOpen: (open: boolean) => void;
  togglePalette: () => void;
}

const initialTheme = readTheme();
applyThemeToDocument(initialTheme);

export const useUi = create<UiState>((set) => ({
  theme: initialTheme,
  setTheme: (theme) => {
    persistTheme(theme);
    set({ theme });
  },
  tool: "claude-code",
  setTool: (tool) => set({ tool }),
  globalTool: "claude-code",
  setGlobalTool: (globalTool) => set({ globalTool }),
  sharedTab: "global",
  setSharedTab: (sharedTab) => set({ sharedTab }),
  budgetMode: "kind",
  toggleBudgetMode: () => set((s) => ({ budgetMode: s.budgetMode === "kind" ? "layer" : "kind" })),
  sidebarCollapsed: readSidebarCollapsed(),
  setSidebarCollapsed: (sidebarCollapsed) => {
    persistSidebarCollapsed(sidebarCollapsed);
    set({ sidebarCollapsed });
  },
  toggleSidebarCollapsed: () =>
    set((s) => {
      const next = !s.sidebarCollapsed;
      persistSidebarCollapsed(next);
      return { sidebarCollapsed: next };
    }),
  sidebarMobileOpen: false,
  setSidebarMobileOpen: (sidebarMobileOpen) => set({ sidebarMobileOpen }),
  recentCollapsed: false,
  toggleRecentCollapsed: () => set((s) => ({ recentCollapsed: !s.recentCollapsed })),
  settingsOpen: false,
  setSettingsOpen: (settingsOpen) => set({ settingsOpen }),
  toggleSettings: () => set((s) => ({ settingsOpen: !s.settingsOpen })),
  paletteOpen: false,
  rescanCount: 0,
  noteRescan: () => set((s) => ({ rescanCount: s.rescanCount + 1 })),
  setPaletteOpen: (paletteOpen) => set({ paletteOpen }),
  togglePalette: () => set((s) => ({ paletteOpen: !s.paletteOpen })),
}));
