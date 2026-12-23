/**
 * 生效上下文一行的判断：状态、待处理、能做什么。列表行、冲突卡片和详情抽屉共用这一套。
 */
import type { SemanticTone } from "@/components/ui/Badge";
import type { CheckupReport, EffectiveItemExt, Finding, SecretBlock, ToolId } from "@/ipc/types";
import { projectIdsOf } from "@/pages/inbox/model";
import type { ActiveModalState } from "@/state/modals";

/** 列表里的一项。同名的全局与项目两份合成一行时，带上另一份的信息。 */
export type ProjectItem = EffectiveItemExt & {
  /** 合成一行时，全局那一份的版本。有值表示这一行是同名两份。 */
  conflictGlobalVersion?: string | null;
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
  return item.inLibrary === true;
}

const SECRET_BLOCK_NOTE: Record<SecretBlock, string> = {
  "global-layer":
    "全局层配置里有明文密钥。方寸只迁移项目层配置里的明文，这一处要手动处理：打开这个文件手动改掉明文值，改完重新体检。",
  "personal-layer":
    "个人层配置里有明文密钥。方寸只迁移项目层配置里的明文，这一处要手动处理：打开这个文件手动改掉明文值，改完重新体检。",
  "git-ignored":
    "这个文件被 .gitignore 忽略，不会提交，方寸不迁移它里面的明文密钥。要去掉明文，打开这个文件手动改掉明文值，改完重新体检。",
};

/** 内核迁不了这一处明文时的原因和手动做法。 */
export function secretBlockNote(block: SecretBlock): string {
  return SECRET_BLOCK_NOTE[block];
}

/** 内核对查不到来源的项标「来源未知」；还没收录的按 6.3 写「未收录」。 */
function itemLabel(item: EffectiveItemExt): string {
  if (item.state === "unknown-source" && item.label === "来源未知" && !isAdopted(item)) {
    return "未收录";
  }
  return item.label;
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

/** 这个项目、这个工具下，内核列为待处理的发现。 */
export function pendingFindingsFor(
  report: CheckupReport,
  projectRoot: string,
  tool: ToolId,
): Finding[] {
  return report.findings.filter(
    (f) =>
      f.status === "pending" &&
      projectIdsOf(f).includes(projectRoot) &&
      (!f.tool || f.tool === tool),
  );
}

/** 这条发现说的是不是这一行。 */
function concerns(f: Finding, item: ProjectItem): boolean {
  if (f.category === "secret") {
    // 内核只列项目层的：能迁的一条，只能手动改的一条。
    if (item.kind !== "mcp" || item.scope !== "project") return false;
    if (f.target === "secret-migrate") return item.hasPlaintextSecret && !item.secretBlocked;
    // 位置是「配置键.字段」，和这一行的「文件 · 配置键」对得上才算。
    return (item.manualSecretFields ?? []).some((field) =>
      f.locations.some(
        (l) =>
          l.detail.endsWith(`.${field}`) &&
          item.location.endsWith(` · ${l.detail.slice(0, -field.length - 1)}`),
      ),
    );
  }
  if (f.category === "invalid-rule") {
    return item.ruleTrigger === "invalid" && item.scope === "project";
  }
  if (f.asset !== item.name || (f.kind && f.kind !== item.kind)) return false;
  switch (f.category) {
    case "conflict":
      // 项目层那一份没盖过全局、或两份都加载才算。项目优先的工具（Antigravity）下不是冲突。
      if (item.scope === "global") return false;
      return item.peerId ? !item.peerOverridden : item.state === "overridden";
    case "truncated":
      // 带项目的发现说的是项目里那一份，同名没截断的和全局的不算。
      return item.truncated && item.scope !== "global";
    case "drift":
      return Boolean(item.drift);
    case "update":
      return Boolean(item.update);
    default:
      return true;
  }
}

/** 「待处理」的口径和收件箱、侧栏角标一致：内核没列出来的不算。 */
export function isItemPendingIssue(item: ProjectItem, findings: readonly Finding[]): boolean {
  return findings.some((f) => concerns(f, item));
}

export function mergeConflictItems(rawItems: EffectiveItemExt[], tool: ToolId): ProjectItem[] {
  const projectByKey = new Map<string, EffectiveItemExt>();
  const globalByKey = new Map<string, EffectiveItemExt>();
  for (const it of rawItems) {
    if (it.kind !== "skill" && it.kind !== "mcp") continue;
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

  // 内核迁不了的给了原因（`secretBlocked`），不给迁移入口。
  if (item.hasPlaintextSecret && item.kind === "mcp" && !item.secretBlocked) {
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
  // 只是查看另一份的话，这一项自己的收录、移除还要给。
  if (out.some((a) => a.key !== "peer")) return out;

  const managedKind = item.kind === "skill" || item.kind === "mcp";
  if (item.state === "unknown-source" && managedKind && !isAdopted(item) && !item.aboveRoot) {
    return [
      ...out,
      {
        key: "adopt",
        label: "收录",
        title: "收录进本机资产库，原工具照常使用",
        modal: {
          kind: "backup-keep",
          asset: item.name,
          location: item.location,
          assetKind: item.kind,
          ...(item.scope === "global" ? {} : { projectRoot }),
        },
      },
    ];
  }
  if (item.scope === "project" && managedKind) {
    return [
      ...out,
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
  return out;
}

/** 要处理的问题（不含收录、移除这类日常动作）。 */
export function hasProblemAction(actions: ItemAction[]): boolean {
  return actions.some((a) => a.key !== "adopt" && a.key !== "remove");
}
