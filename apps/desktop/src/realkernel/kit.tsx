/**
 * 拿真实内核的返回当内核。`data/*.snapshot` 由
 * `crates/fangcun-core/tests/ui_snapshot.rs` 在隔离环境里生成，过期时那个测试会失败。
 *
 * 只有只读查询在里面。出计划、写入这些命令没有数据，调到会记进 `misses`。
 */
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { routes } from "@/app/router";
import type { ErrorPayload } from "@/ipc/bindings/ErrorPayload";
import type { Commands } from "@/ipc/commands";
import { useDrafts } from "@/state/drafts";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";
import brokenSettings from "./data/broken-settings.snapshot?raw";
import daily from "./data/daily.snapshot?raw";
import empty from "./data/empty.snapshot?raw";
import missingProject from "./data/missing-project.snapshot?raw";

const RAW = {
  empty,
  daily,
  "broken-settings": brokenSettings,
  "missing-project": missingProject,
};

export type Scenario = keyof typeof RAW;

interface Call {
  command: string;
  args: unknown;
  result?: unknown;
  error?: ErrorPayload;
}

/** 键排好序的写法，参数顺序不同也认得出是同一个查询。 */
function keyOf(command: string, args: unknown): string {
  return `${command} ${JSON.stringify(args ?? null, (_, value: unknown) =>
    value && typeof value === "object" && !Array.isArray(value)
      ? Object.fromEntries(Object.entries(value).sort(([a], [b]) => a.localeCompare(b)))
      : value,
  )}`;
}

export function kernelFrom(scenario: Scenario) {
  const { calls } = JSON.parse(RAW[scenario]) as { calls: Call[] };
  const byKey = new Map(calls.map((c) => [keyOf(c.command, c.args), c]));
  const misses: string[] = [];

  /** 这一组数据里某个查询的返回。没有就是测试写错了。 */
  function result<K extends keyof Commands>(
    command: K,
    args: unknown = null,
  ): ReturnType<Commands[K]> {
    const call = byKey.get(keyOf(command, args));
    if (!call || call.error) throw new Error(`数据里没有 ${keyOf(command, args)}`);
    return call.result as ReturnType<Commands[K]>;
  }

  async function invoke(command: string, args?: unknown): Promise<unknown> {
    const call = byKey.get(keyOf(command, args));
    if (!call) {
      const key = keyOf(command, args);
      misses.push(key);
      throw { code: "realkernel-miss", message: `数据里没有 ${key}` } satisfies ErrorPayload;
    }
    if (call.error) throw call.error;
    return structuredClone(call.result);
  }

  return { result, invoke, misses };
}

export function resetStores() {
  useUi.setState({
    theme: "light",
    tool: "claude-code",
    globalTool: "claude-code",
    sharedTab: "global",
    settingsOpen: false,
    paletteOpen: false,
    sidebarCollapsed: false,
    sidebarMobileOpen: false,
    recentCollapsed: false,
  });
  useDrafts.setState({ byProject: {} });
  useModals.setState({ drawer: null, modal: null });
  useToast.setState({ toast: null });
}

export function renderApp(path: string) {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  render(
    <QueryClientProvider client={client}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
  return { router, client };
}
