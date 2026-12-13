import type { Commands } from "../commands";
import type {
  ActivityRecordExt,
  CheckupReport,
  EffectiveContextExt,
  GlobalOverviewExt,
  LibraryOverviewExt,
  Overview,
  ProjectSummaryExt,
  ToolInfo,
} from "../types";

interface Snapshot {
  tools: ToolInfo[];
  overview: Overview;
  projects: ProjectSummaryExt[];
  checkup: CheckupReport;
  effective: Record<string, EffectiveContextExt>;
  global: Record<string, GlobalOverviewExt>;
  activity: ActivityRecordExt[];
  library?: LibraryOverviewExt;
}

export function snapshotHandlers(): Partial<Commands> | null {
  const snapshot = (window as { __FANGCUN_SNAPSHOT__?: Snapshot }).__FANGCUN_SNAPSHOT__;
  if (!snapshot) return null;
  const pick = <T>(value: T | undefined, what: string): T => {
    if (value === undefined) throw { code: "not-found", message: `快照里没有 ${what}` };
    return value;
  };
  return {
    tools: () => snapshot.tools,
    overview: () => snapshot.overview,
    projects: () => snapshot.projects,
    checkup: () => snapshot.checkup,
    rescan: () => snapshot.checkup,
    effective_context: ({ projectRoot, tool }) =>
      pick(snapshot.effective[`${projectRoot}|${tool}`], `${projectRoot} 的 ${tool}`),
    global_overview: ({ tool }) => pick(snapshot.global[tool], `${tool} 的全局层`),
    library_overview: () => pick(snapshot.library, "技能库"),
    activity: ({ filter }) =>
      snapshot.activity.filter(
        (r) =>
          (filter.kind === null || r.kind === filter.kind) &&
          (filter.project === null || r.project === filter.project),
      ),
  };
}
