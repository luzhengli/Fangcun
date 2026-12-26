/**
 * 示例数据入口（仅在 `fixtures` 模式下加载，生产构建完全剔除）。
 */
import type { ErrorPayload } from "../bindings/ErrorPayload";
import type { Transport } from "../client";
import type { Commands } from "../commands";
import { snapshotHandlers } from "./snapshot";
import { fixtureStore, resetFixtures } from "./store";

export { resetFixtures };

const handlers: Partial<Commands> = {
  tools: () => fixtureStore.tools(),
  overview: () => fixtureStore.overview(),
  projects: () => fixtureStore.projects(),
  checkup: () => fixtureStore.checkup(),
  rescan: () => fixtureStore.checkup(),
  effective_context: ({ projectRoot, tool }) => fixtureStore.effectiveContext(projectRoot, tool),
  why: () => [],
  global_overview: ({ tool }) => fixtureStore.globalOverview(tool),
  library_overview: () => fixtureStore.libraryOverview(),
  activity: ({ filter }) => fixtureStore.activity(filter),
  plan_sync: ({ projectRoot, edits }) => fixtureStore.planSync(projectRoot, edits),
  suggest_mode: ({ projectRoot }) => fixtureStore.suggestMode(projectRoot),
  plan_init: ({ projectRoot, mode }) => fixtureStore.planInit(projectRoot, mode),
  plan_adopt: ({ asset, globalOnly }) => fixtureStore.planAdopt(asset, globalOnly),
  plan_rollback: ({ snapshot }) => fixtureStore.planRollbackRecord(`rec-${snapshot}`),
  plan_rollback_record: ({ recordId }) => fixtureStore.planRollbackRecord(recordId),
  apply_plan: ({ plan }) => fixtureStore.applyPlan(plan),
  pick_directory: () => fixtureStore.pickDirectory(),
  reveal_settings: () => null,
  settings: () => fixtureStore.settings(),
  save_settings: ({ form }) => fixtureStore.saveSettings(form),
  history: ({ projectRoot }) => fixtureStore.history(projectRoot),
  manifest_view: ({ projectRoot }) => fixtureStore.manifestView(projectRoot),
  plan_finding: ({ findingId }) => fixtureStore.planFinding(findingId),
  plan_drift: ({ projectRoot, asset, choice }) =>
    fixtureStore.planDrift(projectRoot, asset, choice),
  check_upstream: () => fixtureStore.checkUpstream(),
  last_upstream_check: () => null,
  upstream_errors: () => [],
  settings_issue: () => null,
  unregistered_targets: ({ targets }) => {
    const known = new Set(
      fixtureStore
        .projects()
        .filter((p) => p.registered)
        .map((p) => p.id),
    );
    return targets.filter((t) => !known.has(t));
  },
  plan_remove_global: ({ tool, items }) =>
    fixtureStore.planAdoptAndRemoveGlobal({ type: "single-tool", tool }, items),
  plan_demote_global: ({ assets, projects }) => fixtureStore.planDemoteGlobal(assets, projects),
  search_assets: ({ query, market }) => fixtureStore.searchAssets(query, market),
  plan_add: ({ projectRoot, asset, kind }) => fixtureStore.planAdd(projectRoot, asset, kind),
  plan_adopt_and_remove_global: ({ scope, items }) =>
    fixtureStore.planAdoptAndRemoveGlobal(scope, items),
  plan_unregister_project: ({ projectRoot }) => fixtureStore.planUnregisterProject(projectRoot),
  plan_release_all: () => fixtureStore.planReleaseAll(),
  plan_add_custom_mcp: ({ projectRoot, mcp }) => fixtureStore.planAddCustomMcp(projectRoot, mcp),
  secret_finding_status: ({ findingId }) => fixtureStore.secretFindingStatus(findingId),
  plan_secret_migrate: ({ findingId, overrides }) =>
    fixtureStore.planSecretMigrate(findingId, overrides),
  secrets: () => fixtureStore.secrets(),
  local_sources: () => fixtureStore.localSources(),
  scan_local_dir: ({ dir }) => fixtureStore.scanLocalDir(dir),
  plan_add_from_dir: ({ projectRoot, dir, source, paths }) =>
    fixtureStore.planAddFromDir(projectRoot, dir, source, paths),
  add_local_source: ({ name, dir }) => fixtureStore.addLocalSource(name, dir),
  bind_asset_source: ({ asset, kind, source }) => fixtureStore.bindAssetSource(asset, kind, source),
  inspect_observed: ({ path }) => fixtureStore.inspectObserved(path),
  recheck_project: () => [],
};

export const fixtureTransport: Transport = async (command, args) => {
  const real = snapshotHandlers();
  const table = (real ?? handlers) as Record<string, ((args: never) => unknown) | undefined>;
  const handler = table[command];
  if (!handler) {
    throw {
      code: "not-implemented",
      message: `示例数据里还没有 ${command}`,
    } satisfies ErrorPayload;
  }
  return handler(args as never);
};
