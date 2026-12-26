import { create } from "zustand";
import type { AssetKind } from "@/ipc/bindings/AssetKind";
import type { ManifestEdit } from "@/ipc/bindings/ManifestEdit";

export interface DraftToggle {
  itemName: string;
  kind: AssetKind;
  names: string[];
  nextEnabled: boolean;
  originalEnabled: boolean;
  residentTokens: number;
  touchesOutsideProject?: boolean;
  agyNoProjectDisable?: boolean;
  otherToolsNote?: string | null;
}

export interface AppliedDraftSnapshot {
  disables: Record<string, boolean>;
  budget?: number | null;
}

export interface ProjectDraft {
  disables: Record<string, DraftToggle>;
  budget?: number | null;
  expanded: boolean;
  stale: boolean;
  version: number;
  /** 上一次直接写入失败的说明。改了草稿或写成功就清掉。 */
  failure?: string;
}

interface DraftsState {
  byProject: Record<string, ProjectDraft>;
  toggleDisable: (projectRoot: string, toggle: DraftToggle) => void;
  setBudget: (projectRoot: string, nextBudget: number | null, currentBudget: number | null) => void;
  setExpanded: (projectRoot: string, expanded: boolean) => void;
  markStale: (projectRoot: string, stale: boolean) => void;
  markFailed: (projectRoot: string, failure: string | undefined) => void;
  clearAppliedEdits: (projectRoot: string, snapshot: AppliedDraftSnapshot) => void;
  clearProject: (projectRoot: string) => void;
}

function emptyDraft(): ProjectDraft {
  return { disables: {}, expanded: false, stale: false, version: 0 };
}

/**
 * 待写入开关的键：写进清单的是种类加名字。行的 `id` 里带着工具目录，
 * 换个工具就变了，不能拿它当键。
 */
export function draftKey(kind: AssetKind, names: readonly string[]): string {
  return `${kind}:${[...names].sort().join("\n")}`;
}

/** 这一行对应的待写入开关；没有开关的行没有。 */
export function draftToggleFor(
  draft: ProjectDraft | undefined,
  item: { kind: AssetKind; disable?: { names: string[] } | null },
): DraftToggle | undefined {
  return item.disable ? draft?.disables[draftKey(item.kind, item.disable.names)] : undefined;
}

export function getDraftChangeCount(draft: ProjectDraft | undefined): number {
  if (!draft) return 0;
  return Object.keys(draft.disables).length + (draft.budget !== undefined ? 1 : 0);
}

export function snapshotDraftEdits(draft: ProjectDraft | undefined): AppliedDraftSnapshot {
  const disables: Record<string, boolean> = {};
  if (draft) {
    for (const [id, toggle] of Object.entries(draft.disables)) {
      disables[id] = toggle.nextEnabled;
    }
  }
  return {
    disables,
    budget: draft?.budget,
  };
}

export function draftToManifestEdits(draft: ProjectDraft | undefined): ManifestEdit[] {
  if (!draft) return [];
  const edits: ManifestEdit[] = [];
  for (const toggle of Object.values(draft.disables)) {
    edits.push({
      op: toggle.nextEnabled ? "enable" : "disable",
      kind: toggle.kind,
      names: toggle.names,
    });
  }
  if (draft.budget !== undefined) {
    edits.push({ op: "setBudget", budget: draft.budget });
  }
  return edits;
}

export const useDrafts = create<DraftsState>((set) => ({
  byProject: {},
  toggleDisable: (projectRoot, toggle) =>
    set((state) => {
      const current = state.byProject[projectRoot] ?? emptyDraft();
      const nextDisables = { ...current.disables };
      const key = draftKey(toggle.kind, toggle.names);
      if (toggle.nextEnabled === toggle.originalEnabled) {
        delete nextDisables[key];
      } else {
        nextDisables[key] = toggle;
      }
      const autoExpand =
        !toggle.nextEnabled &&
        (Boolean(toggle.touchesOutsideProject) || Boolean(toggle.otherToolsNote));
      const updated: ProjectDraft = {
        ...current,
        disables: nextDisables,
        expanded: current.expanded || autoExpand,
        version: current.version + 1,
        failure: undefined,
      };
      if (getDraftChangeCount(updated) === 0) {
        const { [projectRoot]: _, ...rest } = state.byProject;
        return { byProject: rest };
      }
      return { byProject: { ...state.byProject, [projectRoot]: updated } };
    }),
  setBudget: (projectRoot, nextBudget, currentBudget) =>
    set((state) => {
      const current = state.byProject[projectRoot] ?? emptyDraft();
      const updated: ProjectDraft = {
        ...current,
        version: current.version + 1,
        failure: undefined,
      };
      if (nextBudget === currentBudget) {
        delete updated.budget;
      } else {
        updated.budget = nextBudget;
      }
      if (getDraftChangeCount(updated) === 0) {
        const { [projectRoot]: _, ...rest } = state.byProject;
        return { byProject: rest };
      }
      return { byProject: { ...state.byProject, [projectRoot]: updated } };
    }),
  setExpanded: (projectRoot, expanded) =>
    set((state) => {
      const current = state.byProject[projectRoot];
      if (!current) return state;
      return {
        byProject: { ...state.byProject, [projectRoot]: { ...current, expanded } },
      };
    }),
  markStale: (projectRoot, stale) =>
    set((state) => {
      const current = state.byProject[projectRoot];
      if (!current) return state;
      return {
        byProject: { ...state.byProject, [projectRoot]: { ...current, stale } },
      };
    }),
  markFailed: (projectRoot, failure) =>
    set((state) => {
      const current = state.byProject[projectRoot];
      if (!current) return state;
      return {
        byProject: { ...state.byProject, [projectRoot]: { ...current, failure } },
      };
    }),
  clearAppliedEdits: (projectRoot, snapshot) =>
    set((state) => {
      const current = state.byProject[projectRoot];
      if (!current) return state;
      const nextDisables = { ...current.disables };
      for (const [id, appliedEnabled] of Object.entries(snapshot.disables)) {
        if (nextDisables[id]?.nextEnabled === appliedEnabled) {
          delete nextDisables[id];
        }
      }
      const updated: ProjectDraft = {
        ...current,
        disables: nextDisables,
        stale: false,
        version: current.version + 1,
        failure: undefined,
      };
      if (snapshot.budget !== undefined && updated.budget === snapshot.budget) {
        delete updated.budget;
      }
      if (getDraftChangeCount(updated) === 0) {
        const { [projectRoot]: _, ...rest } = state.byProject;
        return { byProject: rest };
      }
      return { byProject: { ...state.byProject, [projectRoot]: updated } };
    }),
  clearProject: (projectRoot) =>
    set((state) => {
      if (!(projectRoot in state.byProject)) return state;
      const { [projectRoot]: _, ...rest } = state.byProject;
      return { byProject: rest };
    }),
}));

export function useProjectDraft(projectRoot: string | undefined): ProjectDraft | undefined {
  return useDrafts((s) => (projectRoot ? s.byProject[projectRoot] : undefined));
}
