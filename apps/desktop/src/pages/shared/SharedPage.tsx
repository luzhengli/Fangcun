import { useEffect, useMemo, useState } from "react";
import { useLocation, useSearchParams } from "react-router";
import { PlusIcon } from "@/components/Icons";
import { useWriteBlock } from "@/components/modals/workflow/planWrite";
import { Pill, type SemanticTone, StatusDot } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { CardBox } from "@/components/ui/Card";
import { cn } from "@/components/ui/cn";
import { AgentDropdown } from "@/components/ui/DropdownMenu";
import { EmptyState } from "@/components/ui/EmptyState";
import { InfoPopover, PopMuted } from "@/components/ui/InfoPopover";
import { QueryState } from "@/components/ui/QueryState";
import { SearchInput } from "@/components/ui/SearchInput";
import { Tabs, TabsContent, UnderlineTabsList, UnderlineTabTrigger } from "@/components/ui/Tabs";
import { useGlobalOverview, useLibraryOverview, useProjects, useTools } from "@/ipc/queries";
import type { GlobalRowExt, LibraryRowExt, ToolId } from "@/ipc/types";
import { agentDisplayName, buildAgentOptions, errorText, fmtK } from "@/lib/format";
import { PageHeader } from "@/shell/PageHeader";
import { type GlobalRemoveSelection, useModals } from "@/state/modals";
import { useUi } from "@/state/ui";
import { addBlockReason } from "./addable";

function isGlobalKeepStatus(status: GlobalRowExt["status"]): boolean {
  return (
    status === "every-project" ||
    status === "most-projects" ||
    status === "common" ||
    status === "always-loaded"
  );
}

/**
 * 可以从全局移出的状态。写成白名单：内核以后多出来的状态只显示，不给移出。
 */
const REMOVABLE_STATUS: ReadonlySet<string> = new Set([
  "never-used",
  "suggest-bundle",
  "overridden",
  "same-name-conflict",
  "unknown-source",
  "disabled",
]);

/**
 * 能不能写「近 30 天使用」。工具有使用记录时，没有项目触发过就写 0；没有记录时不写 0。
 * `usedBy` 为空的行（停用、指令文件）不统计使用项目数。
 */
function knowsUsage(row: GlobalRowExt, usedNames: string[], hasUsage: boolean): boolean {
  return usedNames.length > 0 || (hasUsage && row.usedBy !== null);
}

/** 页签上的数量：没读到不写数字；读失败写「—」，有上次的数就留着并标出这次没读到。 */
function TabCount({ count, error }: { count: number | undefined; error: unknown }) {
  if (count === undefined && !error) return null;
  // 旧的「0」不能当结论。
  const unread = Boolean(error) && !count;
  return (
    <span
      className="inline-flex items-center gap-1 text-[11px] font-medium text-tx-3 tabular-nums"
      title={error ? errorText(error) : undefined}
    >
      {unread ? "—" : count}
      {error && !unread ? <StatusDot tone="warn" label="这次没读到" /> : null}
    </span>
  );
}

/**
 * 和当前工具读同一处、本机检测到的工具（含当前工具）。不到两个就不算共享。
 * 只看 skill：分发里的路径是它放在哪个目录。
 */
function sharedReaders(
  row: GlobalRowExt,
  tool: ToolId,
  detected: ReadonlySet<ToolId>,
): { path: string; names: string[] } | null {
  if (row.kind !== "skill") return null;
  const path = row.distribution.find((d) => d.tool === tool && d.present)?.path;
  if (!path) return null;
  const names = row.distribution
    .filter((d) => d.present && d.path === path && (d.tool === tool || detected.has(d.tool)))
    .map((d) => d.toolName);
  return names.length > 1 ? { path, names } : null;
}

function toneForGlobalRow(row: GlobalRowExt): SemanticTone {
  if (!row.inLibrary && isGlobalKeepStatus(row.status)) return "unk";
  if (row.status === "never-used" || row.status === "unknown-source") return "warn";
  if (row.status === "suggest-bundle") return "info";
  if (row.status === "same-name-conflict" || row.status === "overridden") return "warn";
  return "muted";
}

/**
 * 全局与技能库统一页：
 * - 极轻下划线页签（全局默认 N | 技能库 M）
 * - 全局默认页签右上配紧凑 Agent 下拉，与侧栏徽标计数精确同步
 * - 支持 `?asset=` 深链定位到指定技能库条目
 * - 多个工具读同一处的全局项标「共享目录」；收录与移出都先看内核给的清单
 */
export function SharedPage() {
  const location = useLocation();
  const [searchParams] = useSearchParams();
  const writeBlock = useWriteBlock();
  const readOnly = writeBlock !== null;
  const readOnlyReason = writeBlock ?? undefined;
  const toolsQuery = useTools();
  const projectsQuery = useProjects();
  const globalTool = useUi((s) => s.globalTool);
  const setGlobalTool = useUi((s) => s.setGlobalTool);
  const sharedTab = useUi((s) => s.sharedTab);
  const setSharedTab = useUi((s) => s.setSharedTab);
  const openModal = useModals((s) => s.openModal);

  const [pickedIds, setPickedIds] = useState<Set<string>>(() => new Set());
  const [query, setQuery] = useState("");
  const [adoptPicks, setAdoptPicks] = useState<Record<string, string>>({});
  const highlightAsset = searchParams.get("asset");

  // 路由别名或 ?asset= 深链同步页签
  useEffect(() => {
    if (location.pathname === "/library" || highlightAsset) {
      setSharedTab("library");
    } else if (location.pathname === "/global") {
      setSharedTab("global");
    }
  }, [location.pathname, highlightAsset, setSharedTab]);

  const globalQuery = useGlobalOverview(globalTool);
  const libraryQuery = useLibraryOverview();
  const libraryLoaded = libraryQuery.data !== undefined;

  // 深链定位滚动到目标资产卡
  useEffect(() => {
    if (!highlightAsset || sharedTab !== "library" || !libraryLoaded) return;
    const el = document.querySelector(`[data-library-asset="${CSS.escape(highlightAsset)}"]`);
    if (el && typeof el.scrollIntoView === "function") {
      el.scrollIntoView({ behavior: "smooth", block: "center" });
    }
  }, [highlightAsset, sharedTab, libraryLoaded]);

  const agentOptions = useMemo(() => buildAgentOptions(toolsQuery.data), [toolsQuery.data]);

  // 切换工具时 `keepPreviousData` 给的是上一个工具的结果，不能当这一个的。
  const globalData = globalQuery.data?.tool === globalTool ? globalQuery.data : undefined;
  const globalRows = globalData?.rows ?? [];
  const libraryRows = libraryQuery.data?.rows ?? [];
  const libraryByKey = useMemo(
    () => new Map(libraryRows.map((l) => [`${l.kind}:${l.name}`, l])),
    [libraryRows],
  );
  const detectedTools = new Set((toolsQuery.data ?? []).filter((t) => t.detected).map((t) => t.id));
  const registeredProjects = (projectsQuery.data ?? []).filter((p) => p.registered && !p.missing);
  const defaultInstallTarget = registeredProjects[0]?.id ?? null;
  const noTargetReason = !projectsQuery.data
    ? projectsQuery.isError
      ? "没有读到项目列表"
      : "正在读取项目列表"
    : registeredProjects.length === 0
      ? "先接入一个本地项目"
      : undefined;

  const getRowGuards = (r: GlobalRowExt) => {
    const libMatch = libraryByKey.get(`${r.kind}:${r.name}`);
    const isBuiltin = Boolean(r.source?.startsWith("builtin:"));
    const isRemoteMcp = r.kind === "mcp" && /^https?:\/\//i.test(r.command ?? "");
    const isInstruction = r.kind === "instruction";
    const cannotRemoveReason =
      (isBuiltin ? "工具内置 · 只读" : null) ??
      (isInstruction ? "全局指令 · 常驻" : null) ??
      (isRemoteMcp ? "远程服务 · 不可移出" : null) ??
      libMatch?.adoptBlocked ??
      null;
    return { isBuiltin, cannotRemoveReason };
  };
  const canRemove = (r: GlobalRowExt) => {
    const { isBuiltin, cannotRemoveReason } = getRowGuards(r);
    return !isBuiltin && !cannotRemoveReason && REMOVABLE_STATUS.has(r.status);
  };

  // 勾过之后状态变成不能移出的，不进移出清单。
  const visiblePicked = globalRows.filter((r) => pickedIds.has(r.id) && canRemove(r));
  const totalGlobalTokens = globalRows.reduce((sum, r) => sum + (r.resident ?? 0), 0);
  const savableTokens = globalRows
    .filter((r) => r.status === "never-used" || r.status === "suggest-bundle")
    .reduce((sum, r) => sum + (r.resident ?? 0), 0);
  const globalMcpCount = globalRows.filter((r) => r.kind === "mcp").length;
  const unusedRows = globalRows.filter((r) => {
    const { isBuiltin, cannotRemoveReason } = getRowGuards(r);
    return r.status === "never-used" && !cannotRemoveReason && !isBuiltin;
  });

  const openAdopt = (r: GlobalRowExt) => {
    openModal({ kind: "backup-keep", asset: r.name, assetKind: r.kind, location: r.location });
  };

  /**
   * 只在项目里的未收录项，收录时要说明收哪个项目里的那一份（不指明时内核只找全局层）。
   * 返回 `null` 表示全局层有它，不用指明。
   */
  const adoptProjects = (lib: LibraryRowExt) => {
    const users = lib.versions.flatMap((v) => v.users);
    if (users.length === 0 || users.some((u) => u.path === null)) return null;
    const paths = new Set(users.map((u) => u.path));
    return (projectsQuery.data ?? []).filter((p) => paths.has(p.path));
  };

  const openRemoveForRows = (rows: GlobalRowExt[]) => {
    const items: GlobalRemoveSelection[] = rows.map((r) => ({
      kind: r.kind,
      name: r.name,
      members: r.members.length > 0 ? r.members : [r.name],
      inLibrary: r.inLibrary,
      location: r.location,
    }));
    openModal({ kind: "global-remove", tool: globalTool, items });
    setPickedIds(new Set());
  };

  const q = query.trim().toLowerCase();
  const visibleGlobalRows = q
    ? globalRows.filter((r) =>
        `${r.name} ${r.source ?? ""} ${r.location} ${r.summary}`.toLowerCase().includes(q),
      )
    : globalRows;
  const visibleLibraryRows = q
    ? libraryRows.filter((lib) =>
        `${lib.name} ${lib.source} ${lib.versions.map((v) => v.label).join(" ")}`
          .toLowerCase()
          .includes(q),
      )
    : libraryRows;

  return (
    <Tabs
      value={sharedTab}
      onValueChange={(v) => setSharedTab(v as "global" | "library")}
      className="flex min-h-0 flex-1 flex-col"
    >
      <div className="fc-scroll-pane relative min-h-0 flex-1 overflow-y-auto overflow-x-hidden">
        <PageHeader
          right={
            <Button
              variant="primary"
              disabled={readOnly}
              title={readOnlyReason}
              onClick={() =>
                openModal({
                  kind: "add-asset",
                  defaultProjectRoot: defaultInstallTarget,
                })
              }
            >
              <PlusIcon />
              <span>添加</span>
            </Button>
          }
          agentSlot={
            sharedTab === "global" ? (
              <AgentDropdown
                triggerId="global-agent-dropdown"
                align="end"
                value={globalTool}
                options={agentOptions}
                onChange={(next) => {
                  setGlobalTool(next as ToolId);
                  setPickedIds(new Set());
                }}
              />
            ) : null
          }
          searchSlot={
            <SearchInput
              value={query}
              onChange={setQuery}
              placeholder={sharedTab === "global" ? "搜索全局技能与 MCP…" : "搜索技能库或版本…"}
              className="w-full"
            />
          }
        >
          <h1
            data-tauri-drag-region=""
            className="m-0 shrink-0 whitespace-nowrap text-[15px] font-semibold tracking-[-0.015em] text-tx-1 select-none"
          >
            全局与技能库
          </h1>

          <UnderlineTabsList
            aria-label="共享视图"
            className="fc-no-drag ml-2.5 h-full items-stretch"
          >
            <UnderlineTabTrigger value="global" className="h-full">
              <span>全局默认</span>
              <TabCount count={globalData?.rows.length} error={globalQuery.error} />
            </UnderlineTabTrigger>
            <UnderlineTabTrigger value="library" className="h-full">
              <span>技能库</span>
              <TabCount count={libraryQuery.data?.rows.length} error={libraryQuery.error} />
            </UnderlineTabTrigger>
          </UnderlineTabsList>
        </PageHeader>

        <div className="px-6 pt-3.5 pb-28 max-[960px]:px-3.5">
          <TabsContent value="global">
            <QueryState
              query={{
                data: globalData,
                error: globalQuery.error,
                isError: globalQuery.isError,
                refetch: globalQuery.refetch,
              }}
              loadingText="正在扫描本机…"
              errorTitle="读取全局层失败"
              isEmpty={(data) => data.rows.length === 0}
              empty={
                <EmptyState
                  title={`${agentDisplayName(globalTool)} 的全局层没有资产`}
                  action={{
                    label: "添加技能或 MCP",
                    disabled: readOnly,
                    title: readOnlyReason,
                    onClick: () =>
                      openModal({ kind: "add-asset", defaultProjectRoot: defaultInstallTarget }),
                  }}
                />
              }
            >
              {() => (
                <>
                  <section
                    aria-label="全局常驻估算"
                    className="mb-3 flex min-h-[46px] flex-wrap items-center gap-3 rounded-md border border-line bg-insp px-3 py-[7px]"
                  >
                    <div className="flex items-baseline gap-[5px] whitespace-nowrap">
                      <span className="text-[15px] font-bold tracking-[-0.02em] text-tx-1">
                        {fmtK(totalGlobalTokens)}
                      </span>
                      <span className="text-[12px] text-tx-3">
                        tokens / 项目（{agentDisplayName(globalTool)}，估算）
                      </span>
                      <InfoPopover label="查看全局层说明">
                        <div>
                          全局层的技能与指令会在 <strong>{agentDisplayName(globalTool)}</strong>{" "}
                          打开的每一个项目中自动加载。
                        </div>
                        <PopMuted>
                          清理闲置项后，每个项目最多可减少约 {fmtK(savableTokens)} tokens
                          的常驻占用。
                          {globalMcpCount > 0 ? `另有 ${globalMcpCount} 个全局 MCP 大小未知。` : ""}
                        </PopMuted>
                      </InfoPopover>
                      {savableTokens > 0 ? (
                        <span className="rounded-full bg-ok-weak px-1.5 py-px text-[11px] font-semibold text-ok">
                          可省 {fmtK(savableTokens)}
                        </span>
                      ) : null}
                    </div>

                    <span className="flex-1" />

                    <div className="flex items-center gap-1.5">
                      {globalMcpCount > 0 ? (
                        <span className="rounded-full border border-dashed border-line-2 px-[7px] py-0.5 text-[11px] text-tx-3">
                          {globalMcpCount} MCP
                        </span>
                      ) : null}
                      <Button
                        size="sm"
                        disabled={readOnly || unusedRows.length === 0}
                        onClick={() => setPickedIds(new Set(unusedRows.map((r) => r.id)))}
                      >
                        选中未使用 ({unusedRows.length})
                      </Button>
                      {visiblePicked.length > 0 ? (
                        <Button size="sm" variant="quiet" onClick={() => setPickedIds(new Set())}>
                          清空
                        </Button>
                      ) : null}
                    </div>
                  </section>

                  <div className="mb-2.5 flex items-center justify-between gap-2">
                    <span className="text-[12px] text-tx-3">
                      共 {globalRows.length} 项全局资产
                      {q ? ` · 匹配 ${visibleGlobalRows.length} 项` : ""}
                    </span>
                  </div>

                  <div className="flex flex-col gap-[7px]">
                    {visibleGlobalRows.length === 0 ? (
                      <EmptyState
                        title={`没有匹配「${query}」的全局项`}
                        action={{ label: "清除筛选", onClick: () => setQuery("") }}
                      />
                    ) : null}
                    {visibleGlobalRows.map((r) => {
                      const { isBuiltin, cannotRemoveReason } = getRowGuards(r);
                      const removable = canRemove(r);
                      const checkReason =
                        cannotRemoveReason ??
                        (isBuiltin ? "不可移出" : undefined) ??
                        (isGlobalKeepStatus(r.status) ? "多数项目在用，保留在全局" : undefined) ??
                        (r.status === "no-usage-data"
                          ? "没有近 30 天的使用数据，不能判断该不该移出"
                          : undefined) ??
                        (REMOVABLE_STATUS.has(r.status) ? undefined : "这个状态下不提供移出") ??
                        readOnlyReason;
                      const cannotCheck = !removable || readOnly;
                      const checked = !cannotCheck && pickedIds.has(r.id);
                      const tone = cannotRemoveReason || isBuiltin ? "muted" : toneForGlobalRow(r);
                      const usedNames = r.usage.filter((u) => u.mark === "used").map((u) => u.name);
                      const shared = sharedReaders(r, globalTool, detectedTools);

                      const adoptButton = (
                        <Button
                          size="sm"
                          disabled={readOnly}
                          title={readOnlyReason}
                          onClick={() => openAdopt(r)}
                        >
                          收录
                        </Button>
                      );
                      const removeButton = (label: string) => (
                        <Button
                          size="sm"
                          disabled={readOnly}
                          title={readOnlyReason}
                          onClick={() => openRemoveForRows([r])}
                        >
                          {label}
                        </Button>
                      );

                      let rightAction = null;
                      if (cannotRemoveReason || isBuiltin) {
                        rightAction = <Pill>{cannotRemoveReason || "不可移出"}</Pill>;
                      } else if (r.status === "suggest-bundle" && usedNames.length > 0) {
                        rightAction = (
                          <Button
                            size="sm"
                            disabled={readOnly}
                            title={readOnlyReason}
                            onClick={() =>
                              openModal({
                                kind: "demote",
                                assets: r.members.length > 0 ? r.members : [r.name],
                                title: r.name,
                                usedByProjects: r.usage
                                  .filter((u) => u.mark === "used")
                                  .map(({ name, path }) => ({ name, path })),
                              })
                            }
                          >
                            仅留给 {usedNames.join("、")}
                          </Button>
                        );
                      } else if (isGlobalKeepStatus(r.status)) {
                        rightAction = r.inLibrary ? (
                          <Pill variant="ok">高频保留</Pill>
                        ) : (
                          adoptButton
                        );
                      } else if (r.status === "never-used") {
                        rightAction = removeButton(r.inLibrary ? "移出全局" : "收录并移出");
                      } else if (
                        !r.inLibrary &&
                        (r.status === "unknown-source" || r.status === "disabled")
                      ) {
                        // 来源未知、停用的项只建议收录，要移出自己勾选。
                        rightAction = adoptButton;
                      } else if (!r.inLibrary) {
                        rightAction =
                          usedNames.length === 0 && removable
                            ? removeButton("收录并移出")
                            : adoptButton;
                      } else if (removable) {
                        rightAction = removeButton("移出全局");
                      }

                      return (
                        <div
                          key={r.id}
                          data-global-row={r.name}
                          className="flex flex-wrap items-center gap-3 rounded-sm border border-line bg-raised px-3.5 py-[11px] transition-colors duration-fast ease-out-quart hover:border-line-2"
                        >
                          <input
                            type="checkbox"
                            checked={checked}
                            disabled={cannotCheck}
                            title={checkReason}
                            aria-label={`选择 ${r.name}`}
                            onChange={(e) => {
                              setPickedIds((prev) => {
                                const next = new Set(prev);
                                if (e.target.checked) next.add(r.id);
                                else next.delete(r.id);
                                return next;
                              });
                            }}
                          />

                          <div className="flex min-w-[220px] flex-1 flex-col gap-[3px]">
                            <div className="flex flex-wrap items-center gap-[7px] text-[13px] font-semibold text-tx-1">
                              <span>{r.name}</span>
                              <Pill>
                                {r.kind === "mcp"
                                  ? "MCP"
                                  : r.kind === "instruction"
                                    ? "指令"
                                    : "Skill"}
                              </Pill>
                              {shared ? (
                                <>
                                  <Pill>共享目录</Pill>
                                  <InfoPopover label="查看共享目录联动说明">
                                    <div>
                                      <code className="break-all">{shared.path}</code> 由{" "}
                                      {shared.names.join("、")} 共同读取。移出全局会一起影响它们。
                                    </div>
                                  </InfoPopover>
                                </>
                              ) : null}
                            </div>
                            <div className="flex flex-wrap items-center gap-1.5 text-[12px] text-tx-3">
                              <StatusDot tone={tone} />
                              <span>{r.summary}</span>
                              {knowsUsage(r, usedNames, globalData?.hasUsage === true) ? (
                                <>
                                  <span>·</span>
                                  <span>
                                    近 30 天使用：
                                    {usedNames.length === 0 ? "0 个项目" : usedNames.join("、")}
                                  </span>
                                </>
                              ) : null}
                            </div>
                          </div>

                          <span
                            className={cn(
                              "min-w-[64px] text-right",
                              r.resident === null
                                ? "text-[11.5px] text-tx-3"
                                : "font-mono text-[12px] text-tx-2",
                            )}
                          >
                            {r.resident === null ? "大小未知" : fmtK(r.resident)}
                          </span>

                          <div className="flex min-w-[128px] shrink-0 justify-end">
                            {rightAction}
                          </div>
                        </div>
                      );
                    })}
                  </div>

                  {visiblePicked.length > 0 ? (
                    <CardBox className="mt-3 flex-row flex-wrap items-center justify-between">
                      <div>
                        <strong className="text-[13px] text-tx-1">
                          已选 {visiblePicked.length} 项待移出全局
                        </strong>
                        <div className="text-[12px] text-tx-3">
                          未收录的项会先收录进资产库，再从全局移出。
                        </div>
                      </div>
                      <Button
                        size="sm"
                        variant="primary"
                        disabled={readOnly}
                        onClick={() => openRemoveForRows(visiblePicked)}
                      >
                        预览并移出 ({visiblePicked.length})
                      </Button>
                    </CardBox>
                  ) : null}
                </>
              )}
            </QueryState>
          </TabsContent>

          <TabsContent value="library">
            <div className="mb-2 flex justify-end">
              <Button
                size="sm"
                disabled={readOnly}
                title={readOnlyReason}
                onClick={() => openModal({ kind: "local-source" })}
              >
                <PlusIcon />
                <span>添加本地来源</span>
              </Button>
            </div>
            <QueryState
              query={libraryQuery}
              loadingText="正在读取技能库…"
              errorTitle="读取技能库失败"
              isEmpty={(data) => data.rows.length === 0}
              empty={
                <EmptyState
                  title="本机技能库里没有资产"
                  action={{
                    label: "添加技能或 MCP",
                    disabled: readOnly,
                    title: readOnlyReason,
                    onClick: () =>
                      openModal({ kind: "add-asset", defaultProjectRoot: defaultInstallTarget }),
                  }}
                />
              }
            >
              {() => (
                <div className="flex flex-col gap-[9px]">
                  <div className="mb-1 flex items-center justify-between gap-2">
                    <span className="text-[12px] text-tx-3">
                      共 {libraryRows.length} 项本机技能库资产
                      {q ? ` · 匹配 ${visibleLibraryRows.length} 项` : ""}
                    </span>
                  </div>
                  {visibleLibraryRows.length === 0 ? (
                    <EmptyState
                      title={`没有匹配「${query}」的技能库资产`}
                      action={{ label: "清除筛选", onClick: () => setQuery("") }}
                    />
                  ) : (
                    <div className="flex flex-col gap-[9px]">
                      {visibleLibraryRows.map((lib) => {
                        const highlighted = highlightAsset === lib.name;
                        const unknownRow = lib.group === "unknown";
                        const addBlocked = addBlockReason(lib);
                        const inProjects = lib.adoptable ? adoptProjects(lib) : null;
                        const adoptFrom =
                          inProjects?.length === 1
                            ? inProjects[0]?.id
                            : inProjects?.find((p) => p.id === adoptPicks[lib.id])?.id;
                        const adoptReason =
                          lib.adoptBlocked ??
                          readOnlyReason ??
                          (inProjects === null || adoptFrom
                            ? undefined
                            : !projectsQuery.data
                              ? projectsQuery.isError
                                ? "没有读到项目列表"
                                : "正在读取项目列表"
                              : inProjects.length === 0
                                ? "它所在的项目不在项目列表里"
                                : "先选要收录哪个项目里的那一份");
                        return (
                          <CardBox
                            key={lib.id}
                            data-library-asset={lib.name}
                            className={cn(
                              "transition-colors duration-fast ease-out-quart hover:border-line-2",
                              highlighted && "border-accent ring-1 ring-accent-line",
                            )}
                          >
                            <div className="flex flex-wrap items-center justify-between gap-2.5">
                              <div className="flex flex-wrap items-center gap-2">
                                <Pill
                                  variant={
                                    lib.kind === "mcp"
                                      ? "info"
                                      : lib.kind === "instruction"
                                        ? "default"
                                        : "project"
                                  }
                                >
                                  {lib.kind === "mcp"
                                    ? "MCP"
                                    : lib.kind === "instruction"
                                      ? "指令"
                                      : "Skill"}
                                </Pill>
                                <strong className="text-[13px] text-tx-1">{lib.name}</strong>
                                <span className="font-mono text-[12px] text-tx-3">
                                  {lib.canBindSource
                                    ? "未绑定来源"
                                    : unknownRow
                                      ? "未收录"
                                      : lib.source}
                                </span>
                                <Pill>
                                  {lib.resident === null
                                    ? "大小未知"
                                    : `常驻估算 ${fmtK(lib.resident)}`}
                                </Pill>
                              </div>
                              <div className="flex items-center gap-1.5">
                                {lib.canBindSource ? (
                                  <Button
                                    size="sm"
                                    disabled={readOnly}
                                    title={readOnlyReason}
                                    onClick={() =>
                                      openModal({
                                        kind: "bind-source",
                                        asset: lib.name,
                                        assetKind: lib.kind,
                                        currentSource: lib.source,
                                      })
                                    }
                                  >
                                    绑定来源
                                  </Button>
                                ) : lib.adoptable ? (
                                  <>
                                    {inProjects && inProjects.length > 1 && !lib.adoptBlocked ? (
                                      <select
                                        aria-label={`收录哪个项目里的 ${lib.name}`}
                                        value={adoptFrom ?? ""}
                                        disabled={readOnly}
                                        onChange={(e) =>
                                          setAdoptPicks((prev) => ({
                                            ...prev,
                                            [lib.id]: e.target.value,
                                          }))
                                        }
                                        className="h-[28px] rounded-sm border border-line-2 bg-raised px-[9px] py-0 text-[12px] font-medium text-tx-1 shadow-1 transition-colors duration-fast ease-out-quart hover:bg-fill-1"
                                      >
                                        <option value="" disabled>
                                          选项目…
                                        </option>
                                        {inProjects.map((p) => (
                                          <option key={p.id} value={p.id}>
                                            {p.name}
                                          </option>
                                        ))}
                                      </select>
                                    ) : null}
                                    <Button
                                      size="sm"
                                      disabled={adoptReason !== undefined}
                                      title={adoptReason}
                                      onClick={() =>
                                        openModal({
                                          kind: "backup-keep",
                                          asset: lib.name,
                                          assetKind: lib.kind,
                                          location: lib.source,
                                          ...(adoptFrom ? { projectRoot: adoptFrom } : {}),
                                        })
                                      }
                                    >
                                      收录
                                    </Button>
                                  </>
                                ) : addBlocked ? (
                                  <span className="max-w-[360px] text-[12px] text-tx-3">
                                    {addBlocked}
                                  </span>
                                ) : (
                                  <Button
                                    size="sm"
                                    disabled={readOnly || noTargetReason !== undefined}
                                    title={readOnlyReason ?? noTargetReason}
                                    onClick={() =>
                                      openModal({
                                        kind: "add-asset",
                                        defaultProjectRoot: defaultInstallTarget,
                                        defaultTab: "local",
                                        asset: lib.name,
                                        assetKind: lib.kind,
                                      })
                                    }
                                  >
                                    添加到项目
                                  </Button>
                                )}
                              </div>
                            </div>

                            <div className="fc-ver-track">
                              {lib.versions.map((v) => {
                                const tagVariant =
                                  v.tag === "latest"
                                    ? "info"
                                    : v.tag === "old" || v.tag === "fork"
                                      ? "warn"
                                      : v.tag === "unadopted" || lib.canBindSource || unknownRow
                                        ? "unk"
                                        : "ok";
                                return (
                                  <div
                                    key={`${lib.id}-${v.label}-${v.hash}`}
                                    className="fc-ver-node"
                                  >
                                    <div className="flex items-center gap-[7px] text-[12px]">
                                      <strong className="font-mono text-tx-1">{v.label}</strong>
                                      <Pill variant={tagVariant}>{v.note}</Pill>
                                    </div>
                                    <div className="flex flex-wrap gap-[5px]">
                                      {v.users.length === 0 ? (
                                        <span className="text-[11.5px] text-tx-3">
                                          暂无项目使用此版本
                                        </span>
                                      ) : (
                                        v.users.map((u) => (
                                          <Pill
                                            key={`${v.label}-${u.name}`}
                                            variant={u.drift ? "warn" : "default"}
                                          >
                                            {u.name} · {u.mode}
                                            {u.drift ? " · 本地已改" : ""}
                                          </Pill>
                                        ))
                                      )}
                                    </div>
                                  </div>
                                );
                              })}
                            </div>
                          </CardBox>
                        );
                      })}
                    </div>
                  )}
                </div>
              )}
            </QueryState>
          </TabsContent>
        </div>
      </div>
    </Tabs>
  );
}
