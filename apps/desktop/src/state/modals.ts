import { create } from "zustand";
import type { AssetKind, ChangePlanExt, ManifestEditExt, SyncMode, ToolId } from "@/ipc/types";
import type { AppliedDraftSnapshot } from "./drafts";

export type DetailDrawerState =
  | { kind: "item"; projectRoot: string; itemId: string; tool: ToolId }
  | {
      kind: "observed";
      projectRoot: string;
      name: string;
      obsKind: string;
      scope: string;
      location: string;
      note: string | null;
    }
  | null;

export interface GlobalRemoveSelection {
  kind: AssetKind;
  name: string;
  members: string[];
  inLibrary: boolean;
  location: string;
  sharedDir?: string | null;
}

export type ActiveModalState =
  | {
      kind: "add-asset";
      defaultProjectRoot: string | null;
      defaultTab?: "local" | "market" | "custom-mcp";
      /** 从某一项点进来时预选它。 */
      asset?: string;
    }
  | { kind: "onboard"; projectRoot: string; projectName?: string; projectPath?: string }
  | { kind: "drift"; projectRoot: string; asset: string; itemName: string }
  | { kind: "upgrade"; projectRoot: string; asset: string; itemName: string }
  | {
      kind: "conflict";
      projectRoot: string;
      asset: string;
      itemName: string;
      globalVer?: string | null;
      projectVer?: string | null;
      usedByProjects?: string[];
    }
  | { kind: "secret-migrate"; findingId: string; title: string; projectRoot?: string }
  | {
      kind: "demote";
      assets: string[];
      title: string;
      usedByProjects: string[];
      sharedDir?: string | null;
      externalWarning?: string | null;
    }
  | { kind: "global-remove"; tool: ToolId; items: GlobalRemoveSelection[] }
  | {
      kind: "backup-keep";
      asset: string;
      location: string;
      sharedDir?: string | null;
      findingId?: string | null;
      /** 缺省按 skill 说明；MCP 改的是配置条目，不换软链。 */
      assetKind?: AssetKind;
      /** 只收这个项目里的那一份。 */
      projectRoot?: string | null;
    }
  | { kind: "bind-source"; asset: string; assetKind: AssetKind; currentSource?: string | null }
  /** 登记一个本地技能目录作为来源。 */
  | { kind: "local-source" }
  | { kind: "mode-switch"; projectRoot: string; projectName: string; currentMode: SyncMode }
  | {
      kind: "remove-item";
      projectRoot: string;
      projectName: string;
      assetKind: AssetKind;
      assetName: string;
      files: string[];
    }
  | { kind: "unregister"; projectRoot: string; projectName: string; projectPath: string }
  | { kind: "rollback-preview"; recordId: string; title: string; hasKeychain?: boolean }
  | { kind: "budget"; projectRoot: string; projectName: string; currentBudget: number }
  | {
      kind: "confirm-draft";
      projectRoot: string;
      projectName: string;
      plan: ChangePlanExt;
      warnings: string[];
      edits: ManifestEditExt[];
      appliedSnapshot?: AppliedDraftSnapshot;
    }
  | null;

interface ModalsState {
  drawer: DetailDrawerState;
  modal: ActiveModalState;
  openDrawer: (drawer: Exclude<DetailDrawerState, null>) => void;
  closeDrawer: () => void;
  openModal: (modal: Exclude<ActiveModalState, null>) => void;
  closeModal: () => void;
}

export const useModals = create<ModalsState>((set) => ({
  drawer: null,
  modal: null,
  openDrawer: (drawer) => set({ drawer }),
  closeDrawer: () => set({ drawer: null }),
  openModal: (modal) => set({ modal }),
  closeModal: () => set({ modal: null }),
}));
