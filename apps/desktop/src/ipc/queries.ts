/**
 * 内核数据的查询 hook 与精准缓存失效。页面统一从这里取数。
 * 只读模式下自动关闭后台 `plan_sync` 干跑查询，确保零多余调用。
 */
import {
  keepPreviousData,
  type Query,
  type QueryClient,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { errorText } from "@/lib/format";
import { IpcError } from "./client";
import { kernel } from "./commands";
import type {
  DriftChoice,
  KernelEventExt,
  ManifestEditExt,
  RecordFilter,
  SettingsForm,
  SnapshotId,
  SyncMode,
  ToolId,
} from "./types";

export const TRANSIENT_GC_MS = 60_000;

export const keys = {
  tools: ["tools"] as const,
  overview: ["overview"] as const,
  projects: ["projects"] as const,
  checkup: ["checkup"] as const,
  effectiveContext: (projectRoot: string, tool: ToolId) =>
    ["effective-context", projectRoot, tool] as const,
  why: (projectRoot: string | null, asset: string) => ["why", projectRoot, asset] as const,
  globalOverview: (tool: ToolId) => ["global-overview", tool] as const,
  libraryOverview: ["library-overview"] as const,
  activity: (filter: RecordFilter) => ["activity", filter] as const,
  syncPlan: (projectRoot: string, edits?: ManifestEditExt[]) =>
    edits === undefined
      ? (["sync-plan", projectRoot] as const)
      : (["sync-plan", projectRoot, edits] as const),
  settings: ["settings"] as const,
  secrets: ["secrets"] as const,
  localSources: ["local-sources"] as const,
  localDirScan: (dir: string) => ["local-dir-scan", dir] as const,
  secretFindingStatus: (findingId: string) => ["secret-finding-status", findingId] as const,
  inspectObserved: (path: string) => ["inspect-observed", path] as const,
  history: (projectRoot: string) => ["history", projectRoot] as const,
  manifestView: (projectRoot: string) => ["manifest-view", projectRoot] as const,
  suggestMode: (projectRoot: string) => ["suggest-mode", projectRoot] as const,
  initPlan: (projectRoot: string, mode: SyncMode) => ["init-plan", projectRoot, mode] as const,
  findingPlan: (findingId: string) => ["finding-plan", findingId] as const,
  adoptPlan: (asset: string) => ["adopt-plan", asset] as const,
  driftPlan: (projectRoot: string, asset: string, choice?: DriftChoice) =>
    choice === undefined
      ? (["drift-plan", projectRoot, asset] as const)
      : (["drift-plan", projectRoot, asset, choice] as const),
  rollbackPlan: (projectRoot: string, snapshot: SnapshotId | null) =>
    ["rollback-plan", projectRoot, snapshot] as const,
  rollbackRecordPlan: (recordId: string) => ["rollback-record-plan", recordId] as const,
  searchAssets: (query: string, market: boolean) => ["search-assets", query, market] as const,
};

export interface WriteInvalidationScope {
  project?: string;
  projects?: string[];
  kind?:
    | "sync"
    | "adopt"
    | "finding"
    | "drift"
    | "rollback"
    | "global"
    | "demote"
    | "register"
    | "add";
}

const NEVER_WRITE_INVALIDATED = new Set<unknown>(["tools", "settings", "suggest-mode"]);

function matchProjectScoped(q: Query, scope?: WriteInvalidationScope): boolean {
  const targets = new Set<string>();
  if (scope?.project) targets.add(scope.project);
  if (scope?.projects) {
    for (const p of scope.projects) {
      if (p) targets.add(p);
    }
  }
  if (targets.size === 0) return true;
  return typeof q.queryKey[1] === "string" && targets.has(q.queryKey[1]);
}

export function invalidateAfterWrite(
  client: QueryClient,
  scope?: WriteInvalidationScope,
): Promise<void> {
  const kind = scope?.kind;
  return client.invalidateQueries({
    predicate: (q) => {
      const root = q.queryKey[0];
      if (NEVER_WRITE_INVALIDATED.has(root)) return false;

      if (!kind || kind === "rollback") {
        return true;
      }

      if (
        root === "overview" ||
        root === "activity" ||
        root === "rollback-record-plan" ||
        root === "secrets" ||
        root === "secret-finding-status"
      ) {
        return true;
      }

      // 接入会记下本机来源，添加和同步会改全局页的冲突与覆盖状态。
      if (
        (kind === "register" || kind === "add" || kind === "sync") &&
        (root === "local-sources" || root === "global-overview")
      ) {
        return true;
      }

      switch (kind) {
        case "sync":
        case "add":
          if (
            root === "projects" ||
            root === "library-overview" ||
            root === "search-assets" ||
            root === "checkup"
          ) {
            return true;
          }
          if (
            root === "effective-context" ||
            root === "sync-plan" ||
            root === "history" ||
            root === "manifest-view" ||
            root === "drift-plan" ||
            root === "rollback-plan"
          ) {
            return matchProjectScoped(q, scope);
          }
          return false;

        case "drift":
          return (
            root === "projects" ||
            root === "library-overview" ||
            root === "checkup" ||
            root === "effective-context" ||
            root === "sync-plan" ||
            root === "history" ||
            root === "manifest-view" ||
            root === "drift-plan" ||
            root === "rollback-plan"
          );

        case "adopt":
          return (
            root === "library-overview" ||
            root === "global-overview" ||
            root === "checkup" ||
            root === "projects" ||
            root === "effective-context" ||
            root === "adopt-plan" ||
            root === "finding-plan" ||
            root === "search-assets"
          );

        case "finding":
          return (
            root === "checkup" ||
            root === "library-overview" ||
            root === "global-overview" ||
            root === "projects" ||
            root === "effective-context" ||
            root === "finding-plan" ||
            root === "adopt-plan" ||
            root === "search-assets" ||
            root === "manifest-view" ||
            root === "history" ||
            root === "sync-plan" ||
            root === "rollback-plan"
          );

        case "global":
          return (
            root === "global-overview" ||
            root === "library-overview" ||
            root === "checkup" ||
            root === "projects" ||
            root === "effective-context" ||
            root === "sync-plan"
          );

        case "demote":
          return (
            root === "projects" ||
            root === "global-overview" ||
            root === "effective-context" ||
            root === "sync-plan" ||
            root === "library-overview" ||
            root === "checkup" ||
            root === "history" ||
            root === "manifest-view" ||
            root === "search-assets"
          );

        case "register":
          return (
            root === "projects" ||
            root === "library-overview" ||
            root === "checkup" ||
            root === "init-plan" ||
            root === "search-assets" ||
            ((root === "effective-context" ||
              root === "sync-plan" ||
              root === "manifest-view" ||
              root === "history" ||
              root === "rollback-plan") &&
              matchProjectScoped(q, scope))
          );
      }
    },
  });
}

export function invalidateForKernelEvents(
  client: QueryClient,
  events: readonly KernelEventExt[],
): Promise<void> {
  if (events.length === 0) return Promise.resolve();
  const driftProjects = new Set<string>();
  const manifestProjects = new Set<string>();
  let journalChanged = false;
  for (const ev of events) {
    if (ev.type === "drift-detected") {
      driftProjects.add(ev.project);
    } else if (ev.type === "manifest-changed") {
      manifestProjects.add(ev.project);
    } else if (ev.type === "journal-changed") {
      journalChanged = true;
    }
  }

  return client.invalidateQueries({
    predicate: (q) => {
      const root = q.queryKey[0];
      if (NEVER_WRITE_INVALIDATED.has(root)) return false;

      if (
        root === "overview" ||
        root === "projects" ||
        root === "activity" ||
        root === "library-overview" ||
        root === "rollback-record-plan" ||
        root === "checkup"
      ) {
        return true;
      }

      if (journalChanged && (root === "history" || root === "effective-context")) {
        return true;
      }

      const projKey = typeof q.queryKey[1] === "string" ? q.queryKey[1] : null;
      if (projKey && (driftProjects.has(projKey) || manifestProjects.has(projKey))) {
        if (root === "effective-context" || root === "sync-plan" || root === "drift-plan") {
          return true;
        }
        if (root === "manifest-view" && manifestProjects.has(projKey)) {
          return true;
        }
      }

      return false;
    },
  });
}

export function invalidateForKernelEvent(
  client: QueryClient,
  event: KernelEventExt,
): Promise<void> {
  return invalidateForKernelEvents(client, [event]);
}

export function useTools() {
  return useQuery({
    queryKey: keys.tools,
    queryFn: kernel.tools,
    staleTime: Number.POSITIVE_INFINITY,
  });
}

export function useOverview() {
  return useQuery({ queryKey: keys.overview, queryFn: kernel.overview });
}

export function useProjects() {
  return useQuery({ queryKey: keys.projects, queryFn: kernel.projects });
}

export function useCheckup() {
  return useQuery({ queryKey: keys.checkup, queryFn: kernel.checkup });
}

export function useEffectiveContext(projectRoot: string | undefined, tool: ToolId) {
  const targetRoot = projectRoot ?? "";
  return useQuery({
    queryKey: keys.effectiveContext(targetRoot, tool),
    queryFn: () => kernel.effectiveContext(targetRoot, tool),
    enabled: projectRoot !== undefined,
    placeholderData: (prev, prevQuery) =>
      prevQuery?.queryKey[1] === targetRoot && prevQuery?.queryKey[2] === tool ? prev : undefined,
  });
}

export function useGlobalOverview(tool: ToolId) {
  return useQuery({
    queryKey: keys.globalOverview(tool),
    queryFn: () => kernel.globalOverview(tool),
    placeholderData: keepPreviousData,
  });
}

export function useLibraryOverview() {
  return useQuery({ queryKey: keys.libraryOverview, queryFn: kernel.libraryOverview });
}

export function useActivity(filter: RecordFilter) {
  return useQuery({
    queryKey: keys.activity(filter),
    queryFn: () => kernel.activity(filter),
    placeholderData: keepPreviousData,
  });
}

export function useSecrets(enabled = true) {
  return useQuery({
    queryKey: keys.secrets,
    queryFn: kernel.secrets,
    enabled,
  });
}

export function useLocalSources(enabled = true) {
  return useQuery({
    queryKey: keys.localSources,
    queryFn: kernel.localSources,
    enabled,
  });
}

/** 列本机目录里的技能。只读；目录里的内容随时会变，不缓存。`null` 是还没选目录。 */
export function useLocalDirScan(dir: string | null) {
  return useQuery({
    queryKey: keys.localDirScan(dir ?? ""),
    queryFn: () => kernel.scanLocalDir(dir ?? ""),
    enabled: dir !== null,
    staleTime: 0,
    gcTime: 0,
    retry: false,
  });
}

export function useObservedInspection(path: string | undefined, projectRoot?: string | null) {
  return useQuery({
    queryKey: [...keys.inspectObserved(path ?? ""), projectRoot ?? null] as const,
    queryFn: () => kernel.inspectObserved(path ?? "", projectRoot ?? null),
    enabled: Boolean(path),
    gcTime: TRANSIENT_GC_MS,
  });
}

const UPSTREAM_STATUS_KEY = ["upstream-status"] as const;

/** 上次检查更新的时间（没查过为空）和没查到的来源。检查更新后要让它失效。 */
export function useUpstreamStatus() {
  return useQuery({
    queryKey: UPSTREAM_STATUS_KEY,
    queryFn: async () => {
      const [checkedAt, errors] = await Promise.all([
        kernel.lastUpstreamCheck(),
        kernel.upstreamErrors(),
      ]);
      return { checkedAt, errors };
    },
  });
}

export function useRescan() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: kernel.rescan,
    onSuccess: (report) => {
      client.setQueryData(keys.checkup, report);
      void client.invalidateQueries({
        predicate: (q) =>
          q.queryKey[0] !== "checkup" && q.queryKey[0] !== "tools" && q.queryKey[0] !== "settings",
      });
    },
  });
}

/** 仅在非只读模式且存在待写入改动时干跑 `plan_sync`，只读模式下彻底禁发。 */
export function useSyncPlan(
  projectRoot: string | undefined,
  registered: boolean,
  edits: ManifestEditExt[] = [],
  enabledOverride = true,
) {
  const readOnly = useReadOnly();
  const targetRoot = projectRoot ?? "";
  return useQuery({
    queryKey: keys.syncPlan(targetRoot, edits),
    queryFn: () => kernel.planSync(targetRoot, edits),
    enabled: !readOnly && enabledOverride && projectRoot !== undefined && registered,
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: TRANSIENT_GC_MS,
    retry: false,
    placeholderData: (prev, prevQuery) =>
      prevQuery?.queryKey[1] === targetRoot ? prev : undefined,
  });
}

export function useSettings() {
  return useQuery({ queryKey: keys.settings, queryFn: kernel.settings });
}

const SETTINGS_ISSUE_KEY = ["settings", "issue"] as const;

/** 设置文件启动时读不出来的说明；正常时为空。这期间内核一直只读，改好文件也要重开才放开。 */
export function useSettingsIssue() {
  return useQuery({
    queryKey: SETTINGS_ISSUE_KEY,
    queryFn: () =>
      kernel.settingsIssue().catch((error) => {
        // 不在桌面外壳里就没有内核，也就没有这回事；能不能写由 `useSettings` 把关。
        if (error instanceof IpcError && error.code === "no-shell") return null;
        throw error;
      }),
  });
}

/** 启动时没读出设置文件时写给人看的原因和放开办法（见外壳的 `save_settings`）。 */
export const SETTINGS_ISSUE_REASON =
  "启动时没读出设置文件，现在仍是只读模式：改好文件后退出方寸（⌘Q）再打开，或在设置里改任一项重新保存设置";

/**
 * 不能写入的原因，能写时为 `null`。按钮和写入弹窗都从这里拿，判定顺序只有这一份。
 * 设置里开了只读时写 `readOnlyText`。
 */
export function useBlockReason(readOnlyText: string): string | null {
  const settings = useSettings();
  const issue = useSettingsIssue();
  if (settings.data?.readOnly) return readOnlyText;
  if (settings.isError) return `读取设置失败：${errorText(settings.error)}`;
  if (!settings.data) return "正在读取设置";
  if (issue.data) return SETTINGS_ISSUE_REASON;
  if (issue.data === null) return null;
  // 启动时读没读出来还不知道，也按不能写。
  return issue.isError ? `读取设置状态失败：${errorText(issue.error)}` : "正在读取设置";
}

export function useReadOnly(): boolean {
  return useBlockReason("") !== null;
}

/** 按钮上写的不能写原因：设置里开了只读时写调用处自己的那句，其余写实际原因。 */
export function useReadOnlyReason(fallback: string): string {
  return useBlockReason(fallback) ?? fallback;
}

export function useSaveSettings() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: kernel.saveSettings,
    onSuccess: (saved) => {
      const prev = client.getQueryData<SettingsForm>(keys.settings);
      client.setQueryData(keys.settings, saved);
      // 启动时的设置问题没了结的话，这次保存让内核重开了，读到的东西都要重取。
      const reopened = Boolean(client.getQueryData(SETTINGS_ISSUE_KEY));
      void client.invalidateQueries({ queryKey: SETTINGS_ISSUE_KEY });
      if (reopened || prev === undefined || saved.readOnly !== prev.readOnly) {
        void client.invalidateQueries({
          predicate: (q) =>
            q.queryKey[0] !== "settings" &&
            q.queryKey[0] !== "tools" &&
            q.queryKey[0] !== "suggest-mode",
        });
      }
    },
  });
}

export function useHistory(projectRoot: string | undefined, enabled: boolean) {
  return useQuery({
    queryKey: keys.history(projectRoot ?? ""),
    queryFn: () => kernel.history(projectRoot ?? ""),
    enabled: projectRoot !== undefined && enabled,
  });
}

export function useManifestView(projectRoot: string | undefined, enabled: boolean) {
  return useQuery({
    queryKey: keys.manifestView(projectRoot ?? ""),
    queryFn: () => kernel.manifestView(projectRoot ?? ""),
    enabled: projectRoot !== undefined && enabled,
  });
}
