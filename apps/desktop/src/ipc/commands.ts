/**
 * 内核命令的类型化封装。与 `src-tauri/src/commands.rs` 一一对应。
 *
 * 参数名在 Rust 一侧是 snake_case，Tauri 会转成这里的 camelCase。
 * 界面所有数据读写都只能通过本文件出口，严禁直接接触真实磁盘或发起外部网络请求。
 */
import { call } from "./client";
import type {
  ActivityRecordExt,
  Applied,
  AssetHit,
  AssetKind,
  ChangePlanExt,
  CheckupReport,
  CustomMcpInput,
  DriftChoice,
  EffectiveContextExt,
  Explanation,
  GlobalItemRef,
  GlobalOverviewExt,
  GlobalRemoveScope,
  HistoryEntry,
  KernelEventExt,
  LibraryOverviewExt,
  LocalDirScan,
  LocalSourceInfo,
  ManifestEditExt,
  ManifestView,
  ModeSuggestion,
  ObservedInspection,
  Overview,
  ProjectSummaryExt,
  RecordFilter,
  SecretFindingItem,
  SecretInfo,
  SecretMigrateOverride,
  SettingsForm,
  SnapshotId,
  SyncMode,
  Timestamp,
  ToolId,
  ToolInfo,
  UpstreamReport,
} from "./types";

export interface Commands {
  tools: () => ToolInfo[];
  overview: () => Overview;
  projects: () => ProjectSummaryExt[];
  checkup: () => CheckupReport;
  rescan: () => CheckupReport;
  effective_context: (args: { projectRoot: string; tool: ToolId }) => EffectiveContextExt;
  why: (args: { projectRoot: string | null; asset: string }) => Explanation[];
  global_overview: (args: { tool: ToolId }) => GlobalOverviewExt;
  library_overview: () => LibraryOverviewExt;
  activity: (args: { filter: RecordFilter }) => ActivityRecordExt[];
  plan_sync: (args: { projectRoot: string; edits: ManifestEditExt[] }) => ChangePlanExt;
  suggest_mode: (args: { projectRoot: string }) => ModeSuggestion;
  plan_init: (args: { projectRoot: string; mode: SyncMode }) => ChangePlanExt;
  /** `project` 只收那个项目里的一份，`globalOnly` 只收全局层；两个不能同时给。 */
  plan_adopt: (args: { asset: string; globalOnly?: boolean; project?: string }) => ChangePlanExt;
  unregistered_targets: (args: { targets: string[] }) => string[];
  /** 从没检查过时为空。 */
  last_upstream_check: () => Timestamp | null;
  upstream_errors: () => string[];
  /** 设置文件坏了时的说明，有值时应用是只读的。 */
  settings_issue: () => string | null;
  plan_rollback: (args: { projectRoot: string; snapshot: SnapshotId }) => ChangePlanExt;
  plan_rollback_record: (args: { recordId: string }) => ChangePlanExt;
  apply_plan: (args: { plan: ChangePlanExt }) => Applied;
  /** `title` 是系统面板的标题，按用途传；不传时是登记项目的标题。 */
  pick_directory: (args?: { title: string }) => string | null;
  reveal_settings: () => null;
  settings: () => SettingsForm;
  save_settings: (args: { form: SettingsForm }) => SettingsForm;
  history: (args: { projectRoot: string }) => HistoryEntry[];
  manifest_view: (args: { projectRoot: string }) => ManifestView | null;
  plan_finding: (args: { findingId: string }) => ChangePlanExt;
  plan_drift: (args: { projectRoot: string; asset: string; choice: DriftChoice }) => ChangePlanExt;
  check_upstream: () => UpstreamReport;
  plan_remove_global: (args: { tool: ToolId; items: GlobalItemRef[] }) => ChangePlanExt;
  plan_demote_global: (args: { assets: string[]; projects: string[] }) => ChangePlanExt;
  search_assets: (args: { query: string; market: boolean }) => AssetHit[];
  /** `kind` 区分资产库里同名的 Skill 与 MCP；不传时取 Skill。 */
  plan_add: (args: { projectRoot: string; asset: string; kind?: AssetKind }) => ChangePlanExt;
  // Round 2 新增安全与工作台命令
  plan_adopt_and_remove_global: (args: {
    scope: GlobalRemoveScope;
    items: GlobalItemRef[];
  }) => ChangePlanExt;
  plan_unregister_project: (args: { projectRoot: string }) => ChangePlanExt;
  /** 全局层和各项目里指向资产库的软链换回实体文件。没有要换的时计划为空。 */
  plan_release_all: () => ChangePlanExt;
  plan_add_custom_mcp: (args: { projectRoot: string; mcp: CustomMcpInput }) => ChangePlanExt;
  secret_finding_status: (args: { findingId: string }) => SecretFindingItem[];
  plan_secret_migrate: (args: {
    findingId: string;
    overrides: SecretMigrateOverride[];
  }) => ChangePlanExt;
  secrets: () => SecretInfo[];
  local_sources: () => LocalSourceInfo[];
  scan_local_dir: (args: { dir: string }) => LocalDirScan;
  plan_add_from_dir: (args: {
    projectRoot: string;
    dir: string;
    source: string;
    paths: string[];
  }) => ChangePlanExt;
  add_local_source: (args: { name: string; dir: string }) => LocalSourceInfo;
  bind_asset_source: (args: { asset: string; kind: AssetKind; source: string }) => null;
  inspect_observed: (args: { path: string; projectRoot?: string | null }) => ObservedInspection;
  recheck_project: (args: { projectRoot?: string | null }) => KernelEventExt[];
}

export const kernel = {
  tools: () => call("tools"),
  overview: () => call("overview"),
  projects: () => call("projects"),
  checkup: () => call("checkup"),
  rescan: () => call("rescan"),
  effectiveContext: (projectRoot: string, tool: ToolId) =>
    call("effective_context", { projectRoot, tool }),
  why: (projectRoot: string | null, asset: string) => call("why", { projectRoot, asset }),
  globalOverview: (tool: ToolId) => call("global_overview", { tool }),
  libraryOverview: () => call("library_overview"),
  activity: (filter: RecordFilter) => call("activity", { filter }),
  planSync: (projectRoot: string, edits: ManifestEditExt[] = []) =>
    call("plan_sync", { projectRoot, edits }),
  suggestMode: (projectRoot: string) => call("suggest_mode", { projectRoot }),
  planInit: (projectRoot: string, mode: SyncMode) => call("plan_init", { projectRoot, mode }),
  planAdopt: (asset: string, globalOnly?: boolean) =>
    call("plan_adopt", globalOnly === undefined ? { asset } : { asset, globalOnly }),
  planRollback: (projectRoot: string, snapshot: SnapshotId) =>
    call("plan_rollback", { projectRoot, snapshot }),
  planRollbackRecord: (recordId: string) => call("plan_rollback_record", { recordId }),
  applyPlan: (plan: ChangePlanExt) => call("apply_plan", { plan }),
  pickDirectory: (title?: string) =>
    call("pick_directory", title === undefined ? undefined : { title }),
  revealSettings: () => call("reveal_settings"),
  settings: () => call("settings"),
  saveSettings: (form: SettingsForm) => call("save_settings", { form }),
  history: (projectRoot: string) => call("history", { projectRoot }),
  manifestView: (projectRoot: string) => call("manifest_view", { projectRoot }),
  planFinding: (findingId: string) => call("plan_finding", { findingId }),
  planDrift: (projectRoot: string, asset: string, choice: DriftChoice) =>
    call("plan_drift", { projectRoot, asset, choice }),
  checkUpstream: () => call("check_upstream"),
  lastUpstreamCheck: () => call("last_upstream_check"),
  upstreamErrors: () => call("upstream_errors"),
  settingsIssue: () => call("settings_issue"),
  unregisteredTargets: (targets: string[]) => call("unregistered_targets", { targets }),
  /** 只收某个项目里的那一份。 */
  planAdoptInProject: (asset: string, project: string) => call("plan_adopt", { asset, project }),
  planRemoveGlobal: (tool: ToolId, items: GlobalItemRef[]) =>
    call("plan_remove_global", { tool, items }),
  planDemoteGlobal: (assets: string[], projects: string[]) =>
    call("plan_demote_global", { assets, projects }),
  searchAssets: (query: string, market: boolean) => call("search_assets", { query, market }),
  planAdd: (projectRoot: string, asset: string, kind?: AssetKind) =>
    call("plan_add", kind === undefined ? { projectRoot, asset } : { projectRoot, asset, kind }),
  planAdoptAndRemoveGlobal: (scope: GlobalRemoveScope, items: GlobalItemRef[]) =>
    call("plan_adopt_and_remove_global", { scope, items }),
  planUnregisterProject: (projectRoot: string) => call("plan_unregister_project", { projectRoot }),
  planReleaseAll: () => call("plan_release_all"),
  planAddCustomMcp: (projectRoot: string, mcp: CustomMcpInput) =>
    call("plan_add_custom_mcp", { projectRoot, mcp }),
  secretFindingStatus: (findingId: string) => call("secret_finding_status", { findingId }),
  planSecretMigrate: (findingId: string, overrides: SecretMigrateOverride[]) =>
    call("plan_secret_migrate", { findingId, overrides }),
  secrets: () => call("secrets"),
  localSources: () => call("local_sources"),
  scanLocalDir: (dir: string) => call("scan_local_dir", { dir }),
  planAddFromDir: (projectRoot: string, dir: string, source: string, paths: string[]) =>
    call("plan_add_from_dir", { projectRoot, dir, source, paths }),
  addLocalSource: (name: string, dir: string) => call("add_local_source", { name, dir }),
  bindAssetSource: (asset: string, kind: AssetKind, source: string) =>
    call("bind_asset_source", { asset, kind, source }),
  inspectObserved: (path: string, projectRoot?: string | null) =>
    call("inspect_observed", { path, projectRoot: projectRoot ?? null }),
  recheckProject: (projectRoot?: string | null) =>
    call("recheck_project", { projectRoot: projectRoot ?? null }),
};
