/**
 * 前端 IPC 类型统一出口：直接透传 `pnpm bindings` 由 Rust 内核生成的权威类型。
 */
import type { Applied } from "./bindings/Applied";
import type { AssetHit } from "./bindings/AssetHit";
import type { AssetKind } from "./bindings/AssetKind";
import type { AssetState } from "./bindings/AssetState";
import type { Budget } from "./bindings/Budget";
import type { Change } from "./bindings/Change";
import type { ChangeOp } from "./bindings/ChangeOp";
import type { ChangePlan } from "./bindings/ChangePlan";
import type { CheckupReport } from "./bindings/CheckupReport";
import type { CustomMcpInput } from "./bindings/CustomMcpInput";
import type { Declaration } from "./bindings/Declaration";
import type { DisableOption } from "./bindings/DisableOption";
import type { DriftChoice } from "./bindings/DriftChoice";
import type { DriftInfo } from "./bindings/DriftInfo";
import type { EffectiveContext } from "./bindings/EffectiveContext";
import type { EffectiveItem } from "./bindings/EffectiveItem";
import type { Explanation } from "./bindings/Explanation";
import type { FileDiff } from "./bindings/FileDiff";
import type { Finding } from "./bindings/Finding";
import type { FindingCategory } from "./bindings/FindingCategory";
import type { GlobalItemRef } from "./bindings/GlobalItemRef";
import type { GlobalOverview } from "./bindings/GlobalOverview";
import type { GlobalRemoveScope } from "./bindings/GlobalRemoveScope";
import type { GlobalRow } from "./bindings/GlobalRow";
import type { HistoryEntry } from "./bindings/HistoryEntry";
import type { KernelEvent } from "./bindings/KernelEvent";
import type { LibraryOverview } from "./bindings/LibraryOverview";
import type { LibraryRow } from "./bindings/LibraryRow";
import type { LocalSourceInfo } from "./bindings/LocalSourceInfo";
import type { ManifestEdit } from "./bindings/ManifestEdit";
import type { ManifestView } from "./bindings/ManifestView";
import type { ModeSuggestion } from "./bindings/ModeSuggestion";
import type { ObservedContent } from "./bindings/ObservedContent";
import type { ObservedItem } from "./bindings/ObservedItem";
import type { Overview } from "./bindings/Overview";
import type { PlanNote } from "./bindings/PlanNote";
import type { ProjectSummary } from "./bindings/ProjectSummary";
import type { Record as ActivityRecord } from "./bindings/Record";
import type { RecordFilter } from "./bindings/RecordFilter";
import type { RuleTrigger } from "./bindings/RuleTrigger";
import type { Scope } from "./bindings/Scope";
import type { SecretFindingItem } from "./bindings/SecretFindingItem";
import type { SecretInfo } from "./bindings/SecretInfo";
import type { SecretRefOverride } from "./bindings/SecretRefOverride";
import type { SettingsForm } from "./bindings/SettingsForm";
import type { SnapshotId } from "./bindings/SnapshotId";
import type { SyncMode } from "./bindings/SyncMode";
import type { Timestamp } from "./bindings/Timestamp";
import type { ToolId } from "./bindings/ToolId";
import type { ToolInfo } from "./bindings/ToolInfo";
import type { ToolUsage } from "./bindings/ToolUsage";
import type { UpdateInfo } from "./bindings/UpdateInfo";
import type { UpstreamReport } from "./bindings/UpstreamReport";

export type {
  ActivityRecord,
  Applied,
  AssetHit,
  AssetKind,
  AssetState,
  Budget,
  Change,
  ChangeOp,
  ChangePlan,
  CheckupReport,
  CustomMcpInput,
  Declaration,
  DisableOption,
  DriftChoice,
  DriftInfo,
  EffectiveContext,
  EffectiveItem,
  Explanation,
  FileDiff,
  Finding,
  FindingCategory,
  GlobalItemRef,
  GlobalOverview,
  GlobalRemoveScope,
  GlobalRow,
  HistoryEntry,
  KernelEvent,
  LibraryOverview,
  LibraryRow,
  LocalSourceInfo,
  ManifestEdit,
  ManifestView,
  ModeSuggestion,
  ObservedContent,
  ObservedItem,
  Overview,
  PlanNote,
  ProjectSummary,
  RecordFilter,
  RuleTrigger,
  Scope,
  SecretFindingItem,
  SecretInfo,
  SecretRefOverride,
  SettingsForm,
  SnapshotId,
  SyncMode,
  Timestamp,
  ToolId,
  ToolInfo,
  ToolUsage,
  UpdateInfo,
  UpstreamReport,
};

/** 兼容别称（便于组件按需消费额外 UI 衍生元数据）。 */
export type FindingExt = Finding & { projectRoot?: string | null };
export type EffectiveItemExt = EffectiveItem & {
  conflictGlobalVersion?: string | null;
  sharedDir?: string | null;
};
export type EffectiveContextExt = Omit<EffectiveContext, "items"> & {
  items: EffectiveItemExt[];
  codexTrusted?: boolean;
  instructionTruncatedBytes?: number | null;
};
export type ChangeExt = Change;
export type ChangePlanExt = ChangePlan;
export type ActivityRecordExt = ActivityRecord & { writesKeychain?: boolean };
export type ProjectSummaryExt = ProjectSummary;
export type GlobalRowExt = GlobalRow & {
  sharedDir?: string | null;
  sharedTools?: string[];
  externalWarning?: string | null;
  cannotRemoveReason?: string | null;
  builtin?: boolean;
};
export type GlobalOverviewExt = Omit<GlobalOverview, "rows"> & { rows: GlobalRowExt[] };
export type LibraryRowExt = LibraryRow;
export type LibraryOverviewExt = LibraryOverview;
export type ManifestEditExt = ManifestEdit;
export type KernelEventExt = KernelEvent;
export type ObservedInspection = ObservedContent;
export type SecretMigrateOverride = SecretRefOverride;
