import { useMemo, useState } from "react";
import { useNavigate, useParams } from "react-router";
import { ChevronRightIcon, ClockIcon, CopyIcon, FileCodeIcon, PlusIcon } from "@/components/Icons";
import { NoticeRow, Pill, type SemanticTone, StatusDot } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { cn } from "@/components/ui/cn";
import { AgentDropdown } from "@/components/ui/DropdownMenu";
import { InfoPopover } from "@/components/ui/InfoPopover";
import { SearchInput } from "@/components/ui/SearchInput";
import { Switch } from "@/components/ui/Switch";
import { SegmentedFilter } from "@/components/ui/Tabs";
import { useCheckup, useEffectiveContext, useProjects, useReadOnly, useTools } from "@/ipc/queries";
import type { EffectiveItemExt, ToolId } from "@/ipc/types";
import { buildAgentOptions, copyText, fmtK } from "@/lib/format";
import { useListKeys } from "@/lib/useListKeys";
import { WelcomePage } from "@/pages/welcome/WelcomePage";
import { TIMEMACHINE_PATH } from "@/shell/nav";
import { PageHeader } from "@/shell/PageHeader";
import { useDrafts, useProjectDraft } from "@/state/drafts";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";
import { ApplyDock } from "./ApplyDock";
import { BudgetStrip } from "./BudgetStrip";
import { ManifestTab } from "./ManifestTab";

type FilterKind = "all" | "issues" | "global";

function toneForItem(item: EffectiveItemExt, tool: ToolId): SemanticTone {
  if (item.hasPlaintextSecret || item.truncated) return "danger";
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

function isItemPendingIssue(item: EffectiveItemExt, tool: ToolId): boolean {
  if (item.drift) return true;
  if (item.update) return true;
  if (item.hasPlaintextSecret) return true;
  if (item.ruleTrigger === "invalid") return true;
  if (item.truncated) return true;
  if ((item.conflictGlobalVersion || item.state === "overridden") && tool !== "antigravity") {
    return true;
  }
  return false;
}

function observedKindLabel(kind: string): string {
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

function normalizeItemLabel(item: EffectiveItemExt): string {
  const raw = item.label;
  if (item.state === "unknown-source" && (raw === "来源未知" || raw.includes("未收录"))) {
    return "外部手动安装（未备份）";
  }
  return raw.replace(/未收录/g, "外部手动安装（未备份）");
}

function mergeConflictItems(rawItems: EffectiveItemExt[], tool: ToolId): EffectiveItemExt[] {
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
  const out: EffectiveItemExt[] = [];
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
      hasPlaintextSecret: Boolean(proj.hasPlaintextSecret || glob.hasPlaintextSecret),
      drift: proj.drift ?? glob.drift,
      update: proj.update ?? glob.update,
      source: proj.source ?? glob.source,
    });
  }
  return out;
}

function statusToneTextClass(tone: SemanticTone): string {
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

/**
 * 全宽项目上下文工作台（方案 B 默认落地页）：
 * - 顶栏：项目名 + 路径 + 紧凑折叠 Agent 下拉 + 清单/历史图标 + 唯一蓝色主钮「+ 添加」
 * - 46px 紧凑比例预算条（零 MCP 虚构数字）
 * - 统一 5 列 CSS Grid 列表（1440px / 820px 零错位），行内 0 处实心蓝主按钮
 * - 仅对安全且当前工具支持的 `[全局]` 项提供行内启停开关；`[本项目]` 与冲突卡绝不画开关
 */
export function ProjectPage() {
  const { projectId } = useParams();
  const navigate = useNavigate();
  const projectsQuery = useProjects();
  const toolsQuery = useTools();
  const checkupQuery = useCheckup();
  const readOnly = useReadOnly();
  const tool = useUi((s) => s.tool);
  const setTool = useUi((s) => s.setTool);
  const openDrawer = useModals((s) => s.openDrawer);
  const drawer = useModals((s) => s.drawer);
  const list = useListKeys();
  const openModal = useModals((s) => s.openModal);
  const toggleDisable = useDrafts((s) => s.toggleDisable);
  const showToast = useToast((s) => s.show);

  const [tab, setTab] = useState<"context" | "manifest">("context");
  const [filter, setFilter] = useState<FilterKind>("all");
  const [query, setQuery] = useState("");

  const projects = projectsQuery.data ?? [];
  const registered = projects.filter((p) => p.registered);
  const decodedParam = projectId ? decodeURIComponent(projectId) : undefined;
  const activeProject =
    (decodedParam
      ? projects.find((p) => p.id === decodedParam || p.name === decodedParam)
      : null) ?? registered[0];

  const contextQuery = useEffectiveContext(activeProject?.id, tool);
  const draft = useProjectDraft(activeProject?.id);
  const agentOptions = useMemo(() => buildAgentOptions(toolsQuery.data), [toolsQuery.data]);

  const ctx = contextQuery.data;
  const rawItems = ctx?.items;
  const items = useMemo(() => mergeConflictItems(rawItems ?? [], tool), [rawItems, tool]);
  const observed = ctx?.observed ?? [];

  const issueCount = useMemo(
    () => items.filter((it) => isItemPendingIssue(it, tool)).length,
    [items, tool],
  );
  const globalCount = useMemo(() => items.filter((it) => it.scope === "global").length, [items]);
  const sidebarPending = activeProject?.pending ?? issueCount;

  const filterOptions = useMemo(
    () =>
      [
        { value: "all" as const, label: "全部", count: items.length },
        {
          value: "issues" as const,
          label: "待处理",
          testId: "project-filter-issues",
          count:
            sidebarPending > issueCount ? (
              <>
                {issueCount}
                <span className="ml-0.5 font-normal text-tx-3">
                  （含其他工具共 {sidebarPending}）
                </span>
              </>
            ) : (
              issueCount
            ),
        },
        { value: "global" as const, label: "全局带入", count: globalCount },
      ] as const,
    [globalCount, issueCount, items.length, sidebarPending],
  );

  // 0 个已接入项目时直出 5 秒空态冷启动欢迎台
  if (!projectsQuery.isLoading && !activeProject) {
    return <WelcomePage />;
  }

  const effectiveRawItems = rawItems ?? [];
  const selectedItemId =
    drawer?.kind === "item" && drawer.projectRoot === activeProject?.id ? drawer.itemId : null;
  const openItem = (itemId: string) => {
    if (activeProject) {
      openDrawer({ kind: "item", projectRoot: activeProject.id, itemId, tool });
    }
  };

  // 当前项目的明文密钥发现 ID（用于点击 MCP 行「迁入钥匙串」直达迁移弹层）
  const secretFinding = (checkupQuery.data?.findings ?? []).find(
    (f) => f.category === "secret" && f.status === "pending",
  );

  const q = query.trim().toLowerCase();

  const visibleItems = items.filter((it) => {
    if (filter === "issues" && !isItemPendingIssue(it, tool)) return false;
    if (filter === "global" && it.scope !== "global") return false;
    if (q) {
      const hay = `${it.name} ${it.source ?? ""} ${it.label} ${it.location}`.toLowerCase();
      if (!hay.includes(q)) return false;
    }
    return true;
  });

  const instItems = visibleItems.filter((i) => i.kind === "instruction");
  const skillItems = visibleItems.filter((i) => i.kind === "skill");
  const mcpItems = visibleItems.filter((i) => i.kind === "mcp");

  const hasTruncated = effectiveRawItems.some((i) => i.truncated);
  const codexUntrusted =
    tool === "codex" &&
    (ctx?.codexTrusted === false ||
      effectiveRawItems.some(
        (i) =>
          i.reason.includes("信任") ||
          Boolean(i.disable?.unsupported?.includes("信任")) ||
          Boolean(i.disable?.note?.includes("信任")),
      ));

  const handleToggleGlobal = (item: EffectiveItemExt) => {
    if (readOnly || contextQuery.isPlaceholderData || !activeProject || !item.disable) return;
    if (item.scope !== "global") return;
    if (tool === "antigravity" && item.disable.unsupported) return;

    const persistedEnabled = !item.disable.active;
    const currentDraft = draft?.disables[item.id];
    const currentOn = currentDraft !== undefined ? currentDraft.nextEnabled : persistedEnabled;
    const nextEnabled = !currentOn;

    const otherUsed = (item.toolUsage ?? [])
      .filter((u) => u.tool !== tool && u.triggers > 0)
      .map((u) => `${u.toolName} ${u.triggers} 次`)
      .join(" / ");

    toggleDisable(activeProject.id, {
      itemId: item.id,
      itemName: item.name,
      kind: item.kind,
      names: item.disable.names,
      nextEnabled,
      originalEnabled: persistedEnabled,
      residentTokens: item.manualOnly ? 0 : (item.resident ?? 0),
      touchesOutsideProject: item.kind === "mcp",
      agyNoProjectDisable: item.kind === "mcp",
      otherToolsNote: otherUsed ? `近 30 天 ${otherUsed}` : null,
    });
  };

  const renderRowGroup = (title: string, groupItems: EffectiveItemExt[]) => {
    if (groupItems.length === 0) return null;
    const hasMcp = groupItems.some((i) => i.kind === "mcp");
    const groupCost = groupItems.reduce((sum, it) => {
      if (it.kind === "mcp") return sum;
      const agyImmune = tool === "antigravity" && Boolean(it.disable?.unsupported);
      const persistedDisabled = Boolean(it.disable?.active) && !agyImmune;
      const wasCounted = it.counted && !persistedDisabled;
      const draftToggle = draft?.disables[it.id];
      const liveCounted = draftToggle !== undefined ? draftToggle.nextEnabled : wasCounted;
      if (!liveCounted || it.manualOnly || it.ruleTrigger === "invalid") return sum;
      return sum + (it.resident ?? 0);
    }, 0);

    return (
      <div key={title}>
        <div className="flex items-center justify-between px-0.5 pt-[13px] pb-[5px] text-[11.5px] font-semibold text-tx-3">
          <span>
            {title} ({groupItems.length})
          </span>
          <span className="text-[11px] font-medium">
            {hasMcp ? "大小未知" : `估算 ${fmtK(groupCost)}`}
          </span>
        </div>

        {groupItems.map((it) => {
          // 同名冲突聚合卡片：统一 1px 语义细描边 + 微染底面 + 描边按钮，绝无粗左竖条与行内开关
          if (it.conflictGlobalVersion) {
            const isAgy = tool === "antigravity";
            const isCodex = tool === "codex";
            const statusTone: SemanticTone = isAgy ? "ok" : "warn";
            return (
              <div
                key={it.id}
                data-conflict-card={it.id}
                {...list.rowProps(() => openItem(it.id))}
                className={cn(
                  "my-1.5 overflow-hidden rounded-md border transition-[border-color,box-shadow] duration-fast ease-out-quart",
                  "[&:active:not(:has(button:active))]:bg-fill-2",
                  isAgy
                    ? "border-ok-border/80 bg-ok-weak/30 dark:bg-ok-weak/25"
                    : "border-warn-border/80 bg-warn-weak/30 dark:bg-warn-weak/25",
                  selectedItemId === it.id && "bg-fill-1 dark:bg-fill-1",
                )}
              >
                <div className="fc-ctx-grid px-2.5 py-[9px]">
                  <button
                    type="button"
                    tabIndex={-1}
                    onClick={() => openItem(it.id)}
                    className="flex w-full min-w-0 flex-col gap-px border-0 bg-transparent p-0 text-left"
                  >
                    <span className="flex flex-wrap items-center gap-1.5">
                      <span className="font-semibold text-tx-1">{it.name}</span>
                      <span className="font-mono text-[11px] text-tx-3">
                        {it.version} / {it.conflictGlobalVersion}
                      </span>
                    </span>
                    <span className="truncate text-[11.5px] text-tx-3">
                      {it.source ?? it.location}
                    </span>
                  </button>

                  <span>
                    <Pill variant="project">同名双份</Pill>
                  </span>

                  <span
                    className={cn(
                      "inline-flex min-w-0 items-center gap-1.5 text-[12px]",
                      statusToneTextClass(statusTone),
                    )}
                  >
                    <StatusDot tone={statusTone} />
                    <span className="truncate">{it.label}</span>
                    {!isAgy ? (
                      <InfoPopover label="为什么这里不能直接开关">
                        <div>
                          在 Claude Code
                          中直接停用同名技能会把全局与项目两份一并关掉，因此这里不提供直接开关；请点「解决冲突」选择安全方案。
                        </div>
                      </InfoPopover>
                    ) : null}
                  </span>

                  <span className="text-right font-mono text-[12px] text-tx-2">
                    {fmtK(it.resident ?? 200)}
                  </span>

                  <span className="flex items-center justify-end gap-1.5">
                    <Button
                      size="sm"
                      disabled={readOnly}
                      onClick={() =>
                        activeProject &&
                        openModal({
                          kind: "conflict",
                          projectRoot: activeProject.id,
                          asset: it.name,
                          itemName: it.name,
                          globalVer: it.conflictGlobalVersion,
                          projectVer: it.version,
                        })
                      }
                    >
                      解决冲突
                    </Button>
                  </span>
                </div>

                <div className="flex flex-wrap items-center gap-3 border-t border-line bg-insp/65 px-3 py-1.5 text-[11.5px] text-tx-2">
                  <span className="inline-flex items-center gap-1">
                    <Pill variant="global">全局</Pill> {it.conflictGlobalVersion}
                  </span>
                  <span>·</span>
                  <span className="inline-flex items-center gap-1">
                    <Pill variant="project">本项目</Pill> {it.version}
                  </span>
                  <span className="text-tx-3">
                    {isAgy
                      ? "Antigravity 默认项目优先，如不再需要全局旧版可顺手清理"
                      : isCodex
                        ? "Codex 会同时加载两份同名技能，占用双倍上下文"
                        : it.label.includes("全局优先") ||
                            it.label.includes("被全局") ||
                            it.kind === "skill"
                          ? "Claude Code 全局优先，当前正运行旧版"
                          : "项目版覆盖全局同名项，如不再需要全局旧版可顺手清理"}
                  </span>
                </div>
              </div>
            );
          }

          const agyImmune = tool === "antigravity" && Boolean(it.disable?.unsupported);
          const persistedOn = !it.disable?.active || agyImmune;
          const draftToggle = draft?.disables[it.id];
          const on = agyImmune
            ? true
            : draftToggle !== undefined
              ? draftToggle.nextEnabled
              : persistedOn;
          const draftChanged = !agyImmune && draftToggle !== undefined;

          const tone: SemanticTone = on ? toneForItem(it, tool) : "muted";
          const crossToolNote =
            it.scope === "global" && it.toolUsage && it.toolUsage.length > 0 && on
              ? (() => {
                  const others = it.toolUsage.filter((u) => u.tool !== tool && u.triggers > 0);
                  if (others.length === 0) return null;
                  return others.map((u) => `${u.toolName} ${u.triggers} 次`).join(" / ");
                })()
              : null;

          // 诚实表达 Antigravity 全局 MCP 边界：其他工具草稿或已停用，Antigravity 仍保持生效
          const baseLabel = normalizeItemLabel(it);
          const statusDisplay = !on
            ? "将在本项目停用"
            : agyImmune && (draft?.disables[it.id]?.nextEnabled === false || it.disable?.active)
              ? "默认按需加载 · 仅可在全局停用（其他工具已停用）"
              : crossToolNote && !baseLabel.includes(crossToolNote)
                ? `${baseLabel} · ${crossToolNote}`
                : baseLabel;

          const canInlineSwitch =
            it.scope === "global" &&
            Boolean(it.disable) &&
            !it.disable?.unsupported &&
            !it.drift &&
            !it.update;

          const scopeBadge =
            it.scope === "global" ? (
              <Pill variant="global">全局</Pill>
            ) : it.scope === "personal" ? (
              <Pill variant="personal">个人</Pill>
            ) : (
              <Pill variant="project">本项目</Pill>
            );

          let actionNode = (
            <Button
              variant="quiet"
              size="iconSm"
              aria-label="查看详情"
              onClick={() =>
                activeProject &&
                openDrawer({
                  kind: "item",
                  projectRoot: activeProject.id,
                  itemId: it.id,
                  tool,
                })
              }
            >
              <ChevronRightIcon />
            </Button>
          );

          if (it.hasPlaintextSecret) {
            actionNode = (
              <Button
                size="sm"
                disabled={readOnly}
                onClick={() =>
                  openModal({
                    kind: "secret-migrate",
                    findingId:
                      secretFinding?.id ?? `secret:mcp:${activeProject?.id ?? ""}:${it.name}`,
                    title: `${it.location} 发现明文密钥`,
                    projectRoot: activeProject?.id,
                  })
                }
              >
                迁入钥匙串
              </Button>
            );
          } else if (it.drift) {
            actionNode = (
              <Button
                size="sm"
                disabled={readOnly}
                onClick={() =>
                  activeProject &&
                  openModal({
                    kind: "drift",
                    projectRoot: activeProject.id,
                    asset: it.name,
                    itemName: it.name,
                  })
                }
              >
                处理改动
              </Button>
            );
          } else if (it.update) {
            actionNode = (
              <Button
                size="sm"
                disabled={readOnly}
                onClick={() =>
                  activeProject &&
                  openModal({
                    kind: "upgrade",
                    projectRoot: activeProject.id,
                    asset: it.name,
                    itemName: it.name,
                  })
                }
              >
                审阅更新
              </Button>
            );
          } else if (it.state === "overridden" && tool !== "antigravity") {
            actionNode = (
              <Button
                size="sm"
                disabled={readOnly}
                onClick={() =>
                  activeProject &&
                  openModal({
                    kind: "conflict",
                    projectRoot: activeProject.id,
                    asset: it.name,
                    itemName: it.name,
                    globalVer: it.scope === "global" ? it.version : undefined,
                    projectVer: it.scope === "project" ? it.version : undefined,
                  })
                }
              >
                处理冲突
              </Button>
            );
          } else if (canInlineSwitch) {
            actionNode = (
              <>
                {it.state === "unknown-source" ? (
                  <Button
                    size="sm"
                    variant="quiet"
                    disabled={readOnly}
                    title="备份进本机技能库，原工具照常使用"
                    onClick={() =>
                      openModal({
                        kind: "backup-keep",
                        asset: it.name,
                        location: it.location,
                        sharedDir: it.sharedDir,
                      })
                    }
                  >
                    纳入管理
                  </Button>
                ) : null}
                <Switch
                  checked={on}
                  disabled={readOnly}
                  draftState={draftChanged ? (on ? "on" : "off") : undefined}
                  aria-label={`在本项目启用或停用 ${it.name}`}
                  onCheckedChange={() => handleToggleGlobal(it)}
                />
              </>
            );
          } else if (it.state === "unknown-source") {
            actionNode = (
              <Button
                size="sm"
                disabled={readOnly}
                title="备份进本机技能库，原工具照常使用"
                onClick={() =>
                  openModal({
                    kind: "backup-keep",
                    asset: it.name,
                    location: it.location,
                    sharedDir: it.sharedDir,
                  })
                }
              >
                纳入管理
              </Button>
            );
          } else if (it.scope === "project" && (it.kind === "mcp" || it.kind === "skill")) {
            actionNode = (
              <Button
                size="sm"
                variant="quiet"
                disabled={readOnly}
                onClick={() =>
                  activeProject &&
                  openModal({
                    kind: "remove-item",
                    projectRoot: activeProject.id,
                    projectName: activeProject.name,
                    assetKind: it.kind,
                    assetName: it.name,
                    files: it.files,
                  })
                }
              >
                移除
              </Button>
            );
          }

          return (
            <div
              key={it.id}
              data-item-row={it.name}
              {...list.rowProps(() => openItem(it.id))}
              className={cn(
                "fc-ctx-grid border-b border-line px-2.5 py-[9px] transition-colors duration-micro ease-fc hover:bg-fill-1 focus-visible:-outline-offset-2",
                "[&:active:not(:has(button:active))]:bg-fill-2",
                selectedItemId === it.id && "bg-fill-1",
                !on && "opacity-60",
              )}
            >
              <button
                type="button"
                tabIndex={-1}
                onClick={() => openItem(it.id)}
                className="flex w-full min-w-0 flex-col gap-px border-0 bg-transparent p-0 text-left"
              >
                <span className="flex flex-wrap items-center gap-1.5">
                  <span className={cn("font-semibold text-tx-1", !on && "line-through")}>
                    {it.name}
                  </span>
                  {it.version ? (
                    <span className="font-mono text-[11px] text-tx-3">{it.version}</span>
                  ) : null}
                  {draftChanged ? <Pill variant="warn">待写入</Pill> : null}
                </span>
                <span className="truncate text-[11.5px] text-tx-3">
                  {it.source ?? (it.aboveRoot ? "上层目录（只读）" : "外部本地目录")}
                </span>
              </button>

              <span>{scopeBadge}</span>

              <span
                className={cn(
                  "inline-flex min-w-0 items-center gap-1.5 text-[12px]",
                  statusToneTextClass(tone),
                )}
              >
                <StatusDot tone={tone} />
                <span className="truncate">{statusDisplay}</span>
                {it.ruleTrigger === "model-decision" ? (
                  <InfoPopover label="了解智能按需规则">
                    <div>
                      Antigravity
                      仅在每轮注入此规则的路径与简短描述，正文只在模型判断需要时读取，因此几乎不占常驻上下文。
                    </div>
                  </InfoPopover>
                ) : null}
                {it.ruleTrigger === "invalid" ? (
                  <InfoPopover label="了解规则配置错误">
                    <div>
                      Antigravity 要求 <code>rules/*.md</code> 顶部声明合法的 <code>trigger</code>
                      （如 <code>always_on</code>、<code>model_decision</code>、<code>glob</code> 或{" "}
                      <code>manual</code>），缺失或拼写错误会被静默跳过。
                    </div>
                  </InfoPopover>
                ) : null}
                {it.manualOnly ? (
                  <InfoPopover label="了解仅手动触发技能">
                    <div>
                      该技能声明了仅允许手动触发，不会进入每轮上下文列表，因此常驻占用为 0。
                    </div>
                  </InfoPopover>
                ) : null}
                {agyImmune ? (
                  <InfoPopover label="为什么全局 MCP 不能按项目关闭">
                    <div>
                      Antigravity 不支持按项目单独关闭全局
                      MCP；如需关闭，请前往左侧「全局与技能库」统一管理。
                    </div>
                  </InfoPopover>
                ) : null}
              </span>

              <span
                className={cn(
                  "text-right",
                  it.kind === "mcp" ? "text-[11.5px] text-tx-3" : "font-mono text-[12px] text-tx-2",
                )}
              >
                {it.kind === "mcp"
                  ? "大小未知"
                  : !on ||
                      it.manualOnly ||
                      it.ruleTrigger === "invalid" ||
                      (!it.counted && !draftToggle?.nextEnabled)
                    ? "0.0k"
                    : fmtK(it.resident ?? 0)}
              </span>

              <span className="flex items-center justify-end gap-1.5">{actionNode}</span>
            </div>
          );
        })}
      </div>
    );
  };

  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      <div className="fc-scroll-pane relative min-h-0 flex-1 overflow-y-auto overflow-x-hidden">
        <PageHeader
          right={
            <>
              <Button
                variant={tab === "manifest" ? "activeIcon" : "quiet"}
                size="icon"
                aria-pressed={tab === "manifest"}
                aria-label="清单文件"
                title={tab === "manifest" ? "返回上下文视图" : "查看与编辑清单文件 fangcun.toml"}
                onClick={() => setTab((t) => (t === "manifest" ? "context" : "manifest"))}
              >
                <FileCodeIcon />
              </Button>
              <Button
                variant="quiet"
                size="icon"
                aria-label="本项目历史"
                title="查看本项目快照历史"
                onClick={() =>
                  activeProject &&
                  navigate(`${TIMEMACHINE_PATH}?project=${encodeURIComponent(activeProject.id)}`)
                }
              >
                <ClockIcon />
              </Button>
              <Button
                variant="primary"
                disabled={readOnly}
                title={readOnly ? "只读保护中" : "向当前项目添加技能或 MCP"}
                onClick={() =>
                  openModal({
                    kind: "add-asset",
                    defaultProjectRoot: activeProject?.id ?? null,
                  })
                }
              >
                <PlusIcon />
                <span>添加</span>
              </Button>
            </>
          }
          agentSlot={
            <AgentDropdown
              triggerId="project-agent-dropdown"
              align="end"
              value={tool}
              options={agentOptions}
              onChange={(next) => setTool(next as ToolId)}
            />
          }
          searchSlot={
            <SearchInput
              value={query}
              onChange={(val) => {
                setQuery(val);
                if (val && tab === "manifest") setTab("context");
              }}
              placeholder="筛选技能与 MCP…"
              className="w-full"
            />
          }
        >
          <div
            data-tauri-drag-region=""
            className="flex min-w-0 items-baseline gap-[9px] select-none"
          >
            <h1
              data-tauri-drag-region=""
              className="m-0 truncate text-[15px] font-semibold tracking-[-0.015em] text-tx-1"
            >
              {ctx?.projectName ?? activeProject?.name ?? "项目"}
            </h1>
            <span
              data-tauri-drag-region=""
              className="max-w-[180px] truncate font-mono text-[11.5px] text-tx-3 max-[1160px]:hidden"
            >
              {ctx?.projectPath ?? activeProject?.path}
            </span>
          </div>
        </PageHeader>

        <div
          data-project-body=""
          className="px-6 pt-3.5 pb-[calc(var(--fc-dock-height,0px)+24px)] max-[960px]:px-3.5 max-[960px]:pt-3"
        >
          {contextQuery.isLoading && !ctx ? (
            <div className="py-10 text-center text-[13px] text-tx-3">正在读取项目上下文…</div>
          ) : ctx && activeProject ? (
            tab === "manifest" ? (
              <ManifestTab
                projectRoot={activeProject.id}
                context={ctx}
                draft={draft}
                readOnly={readOnly}
                onBackToContext={() => setTab("context")}
              />
            ) : (
              <>
                <BudgetStrip
                  tool={tool}
                  items={effectiveRawItems}
                  baseLimit={ctx.budget.limit}
                  draft={draft}
                  readOnly={readOnly}
                  onInspectItem={(itemId) =>
                    openDrawer({ kind: "item", projectRoot: activeProject.id, itemId, tool })
                  }
                  onOpenBudget={() =>
                    openModal({
                      kind: "budget",
                      projectRoot: activeProject.id,
                      projectName: ctx.projectName,
                      currentBudget: draft?.budget ?? ctx.budget.limit,
                    })
                  }
                />

                {codexUntrusted ? (
                  <NoticeRow
                    tone="warn"
                    role="alert"
                    className="mb-2.5"
                    action={
                      <Button
                        size="sm"
                        onClick={async () => {
                          await copyText(
                            `[projects."${activeProject.id}"]\ntrust_level = "trusted"`,
                          );
                          showToast("✓ 已复制受信任工作区配置片段");
                        }}
                      >
                        <CopyIcon />
                        <span>复制信任配置</span>
                      </Button>
                    }
                  >
                    <strong>Codex 尚未信任此项目</strong>
                    ：未设为受信任工作区前，项目内的 MCP 与停用设置不会生效。
                  </NoticeRow>
                ) : null}

                {tool === "codex" && hasTruncated ? (
                  <NoticeRow tone="danger" role="alert" className="mb-2.5">
                    <strong>指令超过 Codex 32 KiB 上限</strong>
                    ：尾部规则会被截断，建议拆分为按需技能。
                  </NoticeRow>
                ) : null}

                {tool === "antigravity" && hasTruncated ? (
                  <NoticeRow tone="danger" role="alert" className="mb-2.5">
                    <strong>AGENTS.md 超过 Antigravity 单文件 24 KB 上限</strong>
                    ：建议拆为多个 <code>.agents/rules/*.md</code> 并按需触发。
                  </NoticeRow>
                ) : null}

                <div className="mb-2 flex flex-wrap items-center gap-2.5">
                  <SegmentedFilter
                    ariaLabel="列表筛选"
                    value={filter}
                    options={filterOptions}
                    onChange={setFilter}
                  />

                  <span className="flex-1" />

                  {q ? (
                    <span className="text-[12px] text-tx-3">匹配 {visibleItems.length} 项</span>
                  ) : null}
                </div>

                <div {...list.listProps} className="fc-ctx-container">
                  <div className="fc-ctx-grid border-b border-line px-2.5 py-1.5 text-[11px] font-semibold text-tx-3">
                    <span>名称</span>
                    <span>来源</span>
                    <span>状态</span>
                    <span className="text-right">估算常驻</span>
                    <span className="text-right">操作</span>
                  </div>

                  {renderRowGroup(tool === "antigravity" ? "指令与规则" : "指令文件", instItems)}
                  {renderRowGroup("Skills", skillItems)}
                  {renderRowGroup("MCP 服务", mcpItems)}

                  {visibleItems.length === 0 ? (
                    <div className="py-10 text-center text-[12.5px] text-tx-3">
                      当前筛选条件下没有匹配项
                    </div>
                  ) : null}

                  {observed.length > 0 ? (
                    <div>
                      <div className="flex items-center justify-between px-0.5 pt-[13px] pb-[5px] text-[11.5px] font-semibold text-tx-3">
                        <span>其他已加载 · 只读</span>
                        <span className="text-[11px] font-medium">点击整行查看脱敏内容</span>
                      </div>
                      {observed.map((obs) => (
                        <button
                          key={`${obs.kind}:${obs.location}:${obs.name}`}
                          type="button"
                          data-observed-row={obs.name}
                          {...list.rowProps(() =>
                            openDrawer({
                              kind: "observed",
                              projectRoot: activeProject.id,
                              name: obs.name,
                              obsKind: observedKindLabel(obs.kind),
                              scope: obs.scope,
                              location: obs.location,
                              note: obs.note,
                            }),
                          )}
                          className={cn(
                            "fc-ctx-grid w-full border-0 border-b border-line bg-transparent px-2.5 py-[9px] text-left transition-colors duration-micro ease-fc hover:bg-fill-1 active:bg-fill-2 focus-visible:-outline-offset-2",
                            drawer?.kind === "observed" &&
                              drawer.location === obs.location &&
                              drawer.name === obs.name &&
                              "bg-fill-1",
                          )}
                        >
                          <div className="flex min-w-0 flex-col gap-px">
                            <span className="flex flex-wrap items-center gap-1.5">
                              <Pill>{observedKindLabel(obs.kind)}</Pill>
                              <span className="font-semibold text-tx-1">{obs.name}</span>
                            </span>
                            <span className="truncate font-mono text-[11.5px] text-tx-3">
                              {obs.location}
                            </span>
                          </div>
                          <span>
                            <Pill variant={obs.scope === "global" ? "global" : "project"}>
                              {obs.scope === "global" ? "全局" : "本项目"}
                            </Pill>
                          </span>
                          <span className="truncate text-[12px] text-tx-2">
                            {obs.note ?? "只读观察项 · 点开查看"}
                          </span>
                          <span className="text-right text-[11.5px] text-tx-3">不计入</span>
                          <span className="flex items-center justify-end text-tx-3">
                            <ChevronRightIcon />
                          </span>
                        </button>
                      ))}
                    </div>
                  ) : null}
                </div>
              </>
            )
          ) : null}
        </div>
      </div>

      {ctx && activeProject && tab !== "manifest" ? (
        <ApplyDock projectRoot={activeProject.id} context={ctx} tool={tool} />
      ) : null}
    </div>
  );
}
