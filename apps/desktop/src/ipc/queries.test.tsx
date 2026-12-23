import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { kernel } from "./commands";
import {
  invalidateAfterWrite,
  invalidateForKernelEvent,
  invalidateForKernelEvents,
  keys,
  useReadOnly,
  useSaveSettings,
} from "./queries";

function seedClient(): QueryClient {
  const client = new QueryClient({
    defaultOptions: { queries: { staleTime: Number.POSITIVE_INFINITY, retry: false } },
  });
  const seed = (key: readonly unknown[]) => client.setQueryData(key, { seeded: true });
  seed(keys.tools);
  seed(keys.settings);
  seed(keys.overview);
  seed(keys.projects);
  seed(keys.checkup);
  seed(keys.libraryOverview);
  seed(keys.globalOverview("claude-code"));
  seed(keys.activity({ kind: null, project: null }));
  seed(keys.effectiveContext("/p/a", "claude-code"));
  seed(keys.effectiveContext("/p/b", "claude-code"));
  seed(keys.syncPlan("/p/a", []));
  seed(keys.syncPlan("/p/b", []));
  seed(keys.history("/p/a"));
  seed(keys.history("/p/b"));
  seed(keys.manifestView("/p/a"));
  seed(keys.manifestView("/p/b"));
  seed(keys.suggestMode("/p/a"));
  seed(keys.driftPlan("/p/a", "tdd", "promote"));
  seed(keys.driftPlan("/p/b", "tdd", "promote"));
  seed(keys.rollbackRecordPlan("rec-1"));
  seed(keys.localSources);
  return client;
}

function isInvalidated(client: QueryClient, key: readonly unknown[]): boolean {
  return client.getQueryState(key)?.isInvalidated === true;
}

describe("查询精准失效策略（P0-1）", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("drift-detected 仅失效受影响项目与共享索引，不波及设置、工具、提交者建议、体检、全局与其他项目", async () => {
    const client = seedClient();
    await invalidateForKernelEvent(client, {
      type: "drift-detected",
      project: "/p/a",
      asset: "tdd",
    });

    // 受影响查询
    expect(isInvalidated(client, keys.overview)).toBe(true);
    expect(isInvalidated(client, keys.projects)).toBe(true);
    expect(isInvalidated(client, keys.activity({ kind: null, project: null }))).toBe(true);
    expect(isInvalidated(client, keys.libraryOverview)).toBe(true);
    expect(isInvalidated(client, keys.effectiveContext("/p/a", "claude-code"))).toBe(true);
    expect(isInvalidated(client, keys.syncPlan("/p/a", []))).toBe(true);
    expect(isInvalidated(client, keys.driftPlan("/p/a", "tdd", "promote"))).toBe(true);

    // 绝不被波及的查询
    expect(isInvalidated(client, keys.tools)).toBe(false);
    expect(isInvalidated(client, keys.settings)).toBe(false);
    expect(isInvalidated(client, keys.suggestMode("/p/a"))).toBe(false);
    expect(isInvalidated(client, keys.checkup)).toBe(true);
    expect(isInvalidated(client, keys.globalOverview("claude-code"))).toBe(false);
    expect(isInvalidated(client, keys.effectiveContext("/p/b", "claude-code"))).toBe(false);
    expect(isInvalidated(client, keys.syncPlan("/p/b", []))).toBe(false);
    expect(isInvalidated(client, keys.driftPlan("/p/b", "tdd", "promote"))).toBe(false);
    expect(isInvalidated(client, keys.manifestView("/p/a"))).toBe(false);
  });

  it("批量合并事件只触发一次 invalidateQueries 且覆盖全部受影响项目", async () => {
    const client = seedClient();
    const spy = vi.spyOn(client, "invalidateQueries");
    await invalidateForKernelEvents(client, [
      { type: "drift-detected", project: "/p/a", asset: "tdd" },
      { type: "drift-detected", project: "/p/a", asset: "harness" },
      { type: "journal-changed" },
    ]);

    expect(spy).toHaveBeenCalledTimes(1);
    expect(isInvalidated(client, keys.effectiveContext("/p/a", "claude-code"))).toBe(true);
    expect(isInvalidated(client, keys.history("/p/a"))).toBe(true);
    expect(isInvalidated(client, keys.tools)).toBe(false);
    expect(isInvalidated(client, keys.settings)).toBe(false);
    expect(isInvalidated(client, keys.suggestMode("/p/a"))).toBe(false);
    expect(isInvalidated(client, keys.checkup)).toBe(true);
    expect(isInvalidated(client, keys.globalOverview("claude-code"))).toBe(false);
  });

  it("invalidateAfterWrite(sync, /p/a) 精准失效项目 A，保留项目 B 与设置", async () => {
    const client = seedClient();
    await invalidateAfterWrite(client, { kind: "sync", project: "/p/a" });

    expect(isInvalidated(client, keys.effectiveContext("/p/a", "claude-code"))).toBe(true);
    expect(isInvalidated(client, keys.syncPlan("/p/a", []))).toBe(true);
    expect(isInvalidated(client, keys.history("/p/a"))).toBe(true);
    expect(isInvalidated(client, keys.manifestView("/p/a"))).toBe(true);

    expect(isInvalidated(client, keys.effectiveContext("/p/b", "claude-code"))).toBe(false);
    expect(isInvalidated(client, keys.syncPlan("/p/b", []))).toBe(false);
    expect(isInvalidated(client, keys.history("/p/b"))).toBe(false);
    expect(isInvalidated(client, keys.settings)).toBe(false);
    expect(isInvalidated(client, keys.tools)).toBe(false);
    expect(isInvalidated(client, keys.suggestMode("/p/a"))).toBe(false);
    expect(isInvalidated(client, keys.checkup)).toBe(true);
    expect(isInvalidated(client, keys.globalOverview("claude-code"))).toBe(true);
  });

  it.each(["register", "add", "sync"] as const)(
    "invalidateAfterWrite(%s) 刷新本地来源和全局页",
    async (kind) => {
      const client = seedClient();
      await invalidateAfterWrite(client, { kind, project: "/p/a" });

      expect(isInvalidated(client, keys.localSources)).toBe(true);
      expect(isInvalidated(client, keys.globalOverview("claude-code"))).toBe(true);
      expect(isInvalidated(client, keys.settings)).toBe(false);
    },
  );

  it("useSaveSettings 仅改快照保留参数时不失效业务查询；切换只读模式才失效", async () => {
    const client = seedClient();
    client.setQueryData(keys.settings, {
      readOnly: false,
      snapshotDays: 30,
      snapshotKeep: 20,
      notifyDrift: false,
    });
    const saveSpy = vi.spyOn(kernel, "saveSettings").mockImplementation(async (form) => form);

    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    );
    const { result } = renderHook(() => useSaveSettings(), { wrapper });

    // 仅调整快照天数，readOnly 未变 -> 业务查询不失效
    await act(async () => {
      await result.current.mutateAsync({
        readOnly: false,
        snapshotDays: 45,
        snapshotKeep: 20,
        notifyDrift: false,
      });
    });
    expect(saveSpy).toHaveBeenCalledTimes(1);
    expect(isInvalidated(client, keys.projects)).toBe(false);
    expect(isInvalidated(client, keys.checkup)).toBe(false);
    expect(isInvalidated(client, keys.effectiveContext("/p/a", "claude-code"))).toBe(false);

    // 切换 readOnly -> 业务查询失效，但 tools / settings / suggest-mode 保留
    await act(async () => {
      await result.current.mutateAsync({
        readOnly: true,
        snapshotDays: 45,
        snapshotKeep: 20,
        notifyDrift: false,
      });
    });
    expect(isInvalidated(client, keys.projects)).toBe(true);
    expect(isInvalidated(client, keys.checkup)).toBe(true);
    expect(isInvalidated(client, keys.settings)).toBe(false);
    expect(isInvalidated(client, keys.tools)).toBe(false);
    expect(isInvalidated(client, keys.suggestMode("/p/a"))).toBe(false);
  });

  it("invalidateAfterWrite(demote) 刷新全局与跨项目视图且不波及工具与设置", async () => {
    const client = seedClient();
    await invalidateAfterWrite(client, { kind: "demote" });

    expect(isInvalidated(client, keys.overview)).toBe(true);
    expect(isInvalidated(client, keys.projects)).toBe(true);
    expect(isInvalidated(client, keys.globalOverview("claude-code"))).toBe(true);
    expect(isInvalidated(client, keys.effectiveContext("/p/a", "claude-code"))).toBe(true);
    expect(isInvalidated(client, keys.syncPlan("/p/a", []))).toBe(true);
    expect(isInvalidated(client, keys.libraryOverview)).toBe(true);
    expect(isInvalidated(client, keys.activity({ kind: null, project: null }))).toBe(true);
    expect(isInvalidated(client, keys.checkup)).toBe(true);

    expect(isInvalidated(client, keys.tools)).toBe(false);
    expect(isInvalidated(client, keys.settings)).toBe(false);
    expect(isInvalidated(client, keys.suggestMode("/p/a"))).toBe(false);
  });

  it("启动时没读出设置文件：一直按只读，保存一次让内核重开后放开", async () => {
    const client = seedClient();
    const saved = { readOnly: false, snapshotDays: 30, snapshotKeep: 20, notifyDrift: false };
    client.setQueryData(keys.settings, saved);
    let issue: string | null = "解析 settings.toml 失败";
    vi.spyOn(kernel, "settingsIssue").mockImplementation(async () => issue);
    vi.spyOn(kernel, "saveSettings").mockImplementation(async (form) => {
      issue = null;
      return form;
    });
    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    );
    const { result } = renderHook(() => ({ readOnly: useReadOnly(), save: useSaveSettings() }), {
      wrapper,
    });
    await act(async () => {});
    expect(result.current.readOnly).toBe(true);

    await act(async () => {
      await result.current.save.mutateAsync({ ...saved, snapshotDays: 45 });
    });
    await waitFor(() => expect(result.current.readOnly).toBe(false));
    expect(isInvalidated(client, keys.projects)).toBe(true);
  });
});
