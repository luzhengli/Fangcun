/**
 * 生效上下文一行的判断：状态、待处理、能做什么。列表行、冲突卡片和详情抽屉共用这一套。
 */
import type { SemanticTone } from "@/components/ui/Badge";
import type { EffectiveItemExt, ToolId } from "@/ipc/types";
import type { ActiveModalState } from "@/state/modals";

/** 列表里的一项。同名的全局与项目两份合成一行时，带上另一份的信息。 */
export type ProjectItem = EffectiveItemExt & {
  /** 合进来的全局那一份的 `id`。 */
  peerId?: string;
  peerOverridden?: boolean;
  /** 全局那一份配置里有明文密钥。`hasPlaintextSecret` 只说这一行自己的那一层。 */
  globalPlaintextSecret?: boolean;
  /** 全局那一份只能手动改的明文凭据字段。`manualSecretFields` 只说这一行自己的那一层。 */
  globalManualSecretFields?: string[];
};

/** 参数或地址里写死了凭据：密钥迁移动不了，只能手动改。 */
function hasManualSecret(item: ProjectItem): boolean {
  return Boolean(item.manualSecretFields?.length || item.globalManualSecretFields?.length);
}

export const READ_ONLY_REASON = "只读模式下不能写入";

export function scopeLabel(scope: string): string {
  if (scope === "global") return "全局";
  if (scope === "personal") return "个人";
  return "本项目";
}

export function observedKindLabel(kind: string): string {
  switch (kind) {
    case "hook":
      return "Hook";
    case "plugin":
      return "插件";
    case "subagent":
      return "子代理";
    case "slash-command":
      return "工作流/命令";
    default:
      return kind;
  }
}

export function statusToneTextClass(tone: SemanticTone): string {
  switch (tone) {
    case "warn":
      return "text-warn font-medium";
    case "info":
      return "text-info font-medium";
    case "danger":
      return "text-danger font-medium";
    case "unk":
      return "text-unk font-medium";
    default:
      return "text-tx-2";
  }
}

/** 已经在资产库里，只是查不到来源：没有可收录的，也不能说它没备份。 */
function isAdopted(item: EffectiveItemExt): boolean {
  return item.reason.includes("已收录进资产库");
}

function itemLabel(item: EffectiveItemExt): string {
  const raw = item.label;
  if (isAdopted(item)) return raw;
  if (item.state === "unknown-source" && (raw === "来源未知" || raw.includes("未收录"))) {
    return "外部手动安装（未备份）";
  }
  return raw.replace(/未收录/g, "外部手动安装（未备份）");
}

function toneForItem(item: ProjectItem, tool: ToolId): SemanticTone {
  if (item.hasPlaintextSecret || item.globalPlaintextSecret || item.truncated) return "danger";
  if (hasManualSecret(item)) return "danger";
  if (item.ruleTrigger === "invalid") return "warn";
  if (item.drift) return "warn";
  if (item.update) return "info";
  if (item.conflictGlobalVersion || item.state === "overridden") {
    return tool === "antigravity" ? "ok" : "warn";
  }
  if (item.state === "unknown-source") return "unk";
  if (item.state === "synced") return "ok";
  if (item.state === "drifted") return "warn";
  if (item.state === "updatable") return "info";
  if (item.state === "script-changed") return "danger";
  return "muted";
}

export function isItemPendingIssue(item: ProjectItem, tool: ToolId): boolean {
  if (item.drift) return true;
  if (item.update) return true;
  if (item.hasPlaintextSecret || item.globalPlaintextSecret || hasManualSecret(item)) return true;
  if (item.ruleTrigger === "invalid") return true;
  if (item.truncated) return true;
  if ((item.conflictGlobalVersion || item.state === "overridden") && tool !== "antigravity") {
    return true;
  }
  return false;
}

export function mergeConflictItems(rawItems: EffectiveItemExt[], tool: ToolId): ProjectItem[] {
  const projectByKey = new Map<string, EffectiveItemExt>();
  const globalByKey = new Map<string, EffectiveItemExt>();
  for (const it of rawItems) {
    if ((it.kind !== "skill" && it.kind !== "mcp") || it.conflictGlobalVersion) continue;
    const key = `${it.kind}:${it.name}`;
    if (it.scope === "project" && !projectByKey.has(key)) projectByKey.set(key, it);
    if (it.scope === "global" && !globalByKey.has(key)) globalByKey.set(key, it);
  }

  const mergedKeys = new Set<string>();
  for (const key of projectByKey.keys()) {
    if (globalByKey.has(key)) mergedKeys.add(key);
  }
  if (mergedKeys.size === 0) return rawItems;

  const consumed = new Set<string>();
  const out: ProjectItem[] = [];
  for (const it of rawItems) {
    const key = `${it.kind}:${it.name}`;
    if (!mergedKeys.has(key)) {
      out.push(it);
      continue;
    }
    if (consumed.has(key)) continue;
    consumed.add(key);

    const proj = projectByKey.get(key) as EffectiveItemExt;
    const glob = globalByKey.get(key) as EffectiveItemExt;
    const isAgy = tool === "antigravity";
    const isCodex = tool === "codex";
    const label = isAgy
      ? "项目优先自动覆盖全局"
      : isCodex
        ? "同名双份 · 都会加载"
        : proj.state === "overridden"
          ? "同名冲突 · 全局优先"
          : "同名冲突 · 项目覆盖全局";
    const resident =
      proj.kind === "mcp"
        ? null
        : proj.counted && glob.counted
          ? (proj.resident ?? 0) + (glob.resident ?? 0)
          : ((proj.counted ? proj.resident : glob.resident) ?? proj.resident ?? glob.resident);

    out.push({
      ...proj,
      version: proj.version ?? "项目版",
      conflictGlobalVersion: glob.version ?? "全局版",
      label,
      resident,
      counted: proj.counted || glob.counted,
      globalPlaintextSecret: glob.hasPlaintextSecret,
      globalManualSecretFields: glob.manualSecretFields,
      drift: proj.drift ?? glob.drift,
      update: proj.update ?? glob.update,
      source: proj.source ?? glob.source,
      peerId: glob.id,
      peerOverridden: glob.state === "overridden",
    });
  }
  return out;
}

export interface ItemState {
  /** 在本项目是否启用（含待写入的开关）。 */
  on: boolean;
  draftChanged: boolean;
  /** Antigravity 关不掉的全局项。 */
  agyImmune: boolean;
  tone: SemanticTone;
  text: string;
}

export function describeItemState(
  item: ProjectItem,
  tool: ToolId,
  draftToggle?: { nextEnabled: boolean },
): ItemState {
  if (item.conflictGlobalVersion) {
    const extra = [
      item.drift ? "本地已改" : null,
      item.update ? `可更新 ↑ ${item.update.to}` : null,
      item.hasPlaintextSecret || item.globalPlaintextSecret ? "配置里有明文密钥" : null,
      hasManualSecret(item) ? "参数或地址里有明文凭据" : null,
    ].filter(Boolean);
    return {
      on: true,
      draftChanged: false,
      agyImmune: false,
      tone: tool === "antigravity" ? "ok" : "warn",
      text: [item.label, ...extra].join(" · "),
    };
  }

  const agyImmune = tool === "antigravity" && Boolean(item.disable?.unsupported);
  const persistedOn = !item.disable?.active || agyImmune;
  const on = agyImmune ? true : (draftToggle?.nextEnabled ?? persistedOn);
  const draftChanged = !agyImmune && draftToggle !== undefined;

  const others =
    item.scope === "global" && on
      ? (item.toolUsage ?? [])
          .filter((u) => u.tool !== tool && u.triggers > 0)
          .map((u) => `${u.toolName} ${u.triggers} 次`)
          .join(" / ")
      : "";
  // Antigravity 的全局 MCP：别的工具停用了，它仍然加载。
  const baseLabel = itemLabel(item);
  const text = !on
    ? "将在本项目停用"
    : agyImmune && (draftToggle?.nextEnabled === false || item.disable?.active)
      ? "默认按需加载 · 仅可在全局停用（其他工具已停用）"
      : others && !baseLabel.includes(others)
        ? `${baseLabel} · ${others}`
        : baseLabel;

  return { on, draftChanged, agyImmune, tone: on ? toneForItem(item, tool) : "muted", text };
}

export type ItemActionKey = "secret" | "drift" | "upgrade" | "conflict" | "adopt" | "remove";

export type ItemAction =
  | {
      key: ItemActionKey;
      label: string;
      title?: string;
      quiet?: boolean;
      modal: Exclude<ActiveModalState, null>;
    }
  | { key: "peer"; label: string; title?: string; quiet?: boolean; openItemId: string };

export interface ActionContext {
  tool: ToolId;
  projectRoot: string;
  projectName: string;
}

/**
 * 这一行能做的事：要处理的问题排在前面；没有问题时是收录或移除。
 * 每个动作只处理这一项、这一层。
 */
export function itemActions(item: ProjectItem, ctx: ActionContext): ItemAction[] {
  const { tool, projectRoot, projectName } = ctx;
  const out: ItemAction[] = [];

  // 内核只迁项目层配置里的明文（secret_migrate.rs）。
  if (item.hasPlaintextSecret && item.kind === "mcp" && item.scope === "project") {
    out.push({
      key: "secret",
      label: "迁入钥匙串",
      modal: {
        kind: "secret-migrate",
        findingId: `secret:mcp:${projectRoot}:${item.name}`,
        title: `${item.location} 发现明文密钥`,
        projectRoot,
      },
    });
  }
  if (item.drift) {
    out.push({
      key: "drift",
      label: "处理改动",
      modal: { kind: "drift", projectRoot, asset: item.name, itemName: item.name },
    });
  }
  if (item.update) {
    out.push({
      key: "upgrade",
      label: "审阅更新",
      modal: { kind: "upgrade", projectRoot, asset: item.name, itemName: item.name },
    });
  }

  // 冲突弹层只处理 skill 的全局与项目两份；其他覆盖关系只能查看。
  if (item.conflictGlobalVersion) {
    if (item.kind === "skill") {
      out.push({
        key: "conflict",
        label: "解决冲突",
        modal: {
          kind: "conflict",
          projectRoot,
          asset: item.name,
          itemName: item.name,
          globalVer: item.conflictGlobalVersion,
          projectVer: item.version,
        },
      });
    } else if (item.peerId) {
      out.push({
        key: "peer",
        label: item.state === "overridden" ? "查看覆盖项" : "查看全局项",
        openItemId: item.peerId,
      });
    }
  } else if (item.state === "overridden" && tool !== "antigravity" && item.overriddenBy) {
    out.push({ key: "peer", label: "查看覆盖项", openItemId: item.overriddenBy });
  }
  if (out.length > 0) return out;

  const managedKind = item.kind === "skill" || item.kind === "mcp";
  if (item.state === "unknown-source" && managedKind && !isAdopted(item) && !item.aboveRoot) {
    return [
      {
        key: "adopt",
        label: "收录",
        title: "收录进本机资产库，原工具照常使用",
        modal: {
          kind: "backup-keep",
          asset: item.name,
          location: item.location,
          ...(item.sharedDir ? { sharedDir: item.sharedDir } : {}),
          assetKind: item.kind,
          ...(item.scope === "global" ? {} : { projectRoot }),
        },
      },
    ];
  }
  if (item.scope === "project" && managedKind) {
    return [
      {
        key: "remove",
        label: "移除",
        quiet: true,
        modal: {
          kind: "remove-item",
          projectRoot,
          projectName,
          assetKind: item.kind,
          assetName: item.name,
          files: item.files,
        },
      },
    ];
  }
  return [];
}

/** 要处理的问题（不含收录、移除这类日常动作）。 */
export function hasProblemAction(actions: ItemAction[]): boolean {
  return actions.some((a) => a.key !== "adopt" && a.key !== "remove");
}
