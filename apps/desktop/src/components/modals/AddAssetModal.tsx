import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router";
import { CopyIcon } from "@/components/Icons";
import { NoticeRow, Pill, StatusDot } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { CardBox, ChoiceCard } from "@/components/ui/Card";
import { ChangeSummary } from "@/components/ui/ChangeSummary";
import { ModalDialog } from "@/components/ui/Dialog";
import { EmptyState } from "@/components/ui/EmptyState";
import { InfoPopover, PopCode } from "@/components/ui/InfoPopover";
import { QueryState } from "@/components/ui/QueryState";
import { SearchInput } from "@/components/ui/SearchInput";
import { Tabs, UnderlineTabsList, UnderlineTabTrigger } from "@/components/ui/Tabs";
import { IpcError } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import {
  invalidateAfterWrite,
  useLibraryOverview,
  useProjects,
  useSecrets,
  useSettings,
} from "@/ipc/queries";
import type {
  Applied,
  AssetHit,
  AssetKind,
  ChangePlan,
  CustomMcpInput,
  LibraryRow,
} from "@/ipc/types";
import {
  copyText,
  describeWriteFailure,
  errorText,
  fmtK,
  isValidMcpServiceName,
  isValidSecretRefName,
  looksLikePlaintextSecret,
  looksLikeSensitiveEnvKey,
  normalizeSecretRefName,
} from "@/lib/format";
import {
  addBlockReason,
  classifySource,
  isShadowedMcp,
  librarySkillNames,
  SHADOWED_BY_SKILL,
} from "@/pages/shared/addable";
import { projectPath } from "@/shell/nav";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";

export interface AddAssetModalProps {
  defaultProjectRoot: string | null;
  defaultTab?: "local" | "market" | "custom-mcp";
  onClose: () => void;
  /** 从某一项点进来时预选它。 */
  asset?: string;
}

type AddTab = "local" | "market" | "custom-mcp";

/** 写完后要发的成功提示。 */
interface Done {
  fromKey: string;
  message: string;
  action?: { actionLabel: string; onAction: () => void };
}

/** 现在选中的那一项。按钮上的名字、出计划的参数、应用的计划都从它来。 */
interface Selection {
  queryKey: readonly unknown[];
  name: string;
  plan: () => Promise<ChangePlan>;
}

const KIND_LABEL: Record<AssetKind, string> = { skill: "Skill", mcp: "MCP", instruction: "指令" };

const INPUT_CLASS =
  "rounded-sm border border-line-2 bg-raised px-2.5 py-1 text-left text-[12px] text-tx-1 shadow-1 placeholder:text-tx-4";

/** 选项自己滚动，下面的变更清单和主按钮同时看得到。 */
const CHOICE_LIST_CLASS = "flex max-h-[34vh] shrink-0 flex-col gap-[7px] overflow-y-auto";

function filterLocal(rows: LibraryRow[], query: string): LibraryRow[] {
  const q = query.trim().toLowerCase();
  if (!q) return rows;
  return rows.filter((r) => `${r.name} ${r.source} ${r.kind}`.toLowerCase().includes(q));
}

function hitKey(hit: AssetHit): string {
  return `${hit.origin}:${hit.kind}:${hit.add ?? hit.source ?? hit.name}`;
}

function hitBlockReason(hit: AssetHit, skillNames: ReadonlySet<string>): string | null {
  if (hit.add === null) return "来源未知，加不进项目清单。";
  return hit.origin === "library" && isShadowedMcp(hit, skillNames) ? SHADOWED_BY_SKILL : null;
}

/** `ModalDialog` 的主按钮不收属性，从标签里给它挂上测试锚点。 */
function tagPrimaryButton(label: HTMLSpanElement | null) {
  label?.closest("button")?.setAttribute("data-testid", "add-asset-submit");
}

/**
 * 720px 三合一 `+ 添加` 向导：本机已有、搜索 / 粘贴来源、自定义 MCP。
 * 先用内核出计划、列出全部路径，主按钮应用同一份计划。只写已接入项目。
 */
export function AddAssetModal({
  defaultProjectRoot,
  defaultTab = "local",
  asset,
  onClose,
}: AddAssetModalProps) {
  const navigate = useNavigate();
  const locationKey = useLocation().key;
  const client = useQueryClient();
  const showToast = useToast((s) => s.show);
  const showError = useToast((s) => s.showError);
  const openModal = useModals((s) => s.openModal);

  const settingsQuery = useSettings();
  const readOnly = settingsQuery.data?.readOnly === true;
  const canWrite = settingsQuery.data !== undefined && !readOnly;

  const projectsQuery = useProjects();
  const targets = (projectsQuery.data ?? []).filter((p) => p.registered && !p.missing);
  const [chosenTarget, setChosenTarget] = useState(defaultProjectRoot);
  const target = targets.find((p) => p.id === chosenTarget) ?? targets[0];

  const [tab, setTab] = useState<AddTab>(asset ? "local" : defaultTab);

  // ── 本机已有 ──
  const libraryQuery = useLibraryOverview();
  const libraryRows = libraryQuery.data?.rows ?? [];
  const skillNames = librarySkillNames(libraryRows);
  const [localQuery, setLocalQuery] = useState("");
  // `undefined`：还没动过选择，跟着 `asset` 预选。
  const [picked, setPicked] = useState<string | null | undefined>(undefined);
  const preselected = asset
    ? libraryRows.find((r) => r.name === asset && addBlockReason(r, skillNames) === null)
    : undefined;
  const pickedId = picked === undefined ? (preselected?.id ?? null) : picked;
  const visibleRows = filterLocal(libraryRows, localQuery);
  const localRow = visibleRows.find(
    (r) => r.id === pickedId && addBlockReason(r, skillNames) === null,
  );
  // 预选不上时说原因，不换成别的项。
  const assetRow = asset ? libraryRows.find((r) => r.name === asset) : undefined;
  const preselectFailure =
    asset && picked === undefined && libraryQuery.data && !preselected
      ? assetRow
        ? `「${asset}」现在不能加入项目：${addBlockReason(assetRow, skillNames)}`
        : `本机技能库里没有「${asset}」。`
      : null;

  const pickedRef = useRef<HTMLDivElement>(null);
  const preselectedId = preselected?.id;
  useEffect(() => {
    if (preselectedId) pickedRef.current?.scrollIntoView?.({ block: "nearest" });
  }, [preselectedId]);

  const changeLocalQuery = (value: string) => {
    setLocalQuery(value);
    if (pickedId && !filterLocal(libraryRows, value).some((r) => r.id === pickedId)) {
      setPicked(null);
    }
  };

  // ── 搜索 / 粘贴来源 ──
  const [input, setInput] = useState("");
  const [submitted, setSubmitted] = useState<string | null>(null);
  const [pickedHit, setPickedHit] = useState<string | null>(null);
  const [previewKey, setPreviewKey] = useState<string | null>(null);
  const source = classifySource(input);
  const searchQuery = useQuery({
    queryKey: ["add-search", submitted],
    queryFn: () => kernel.searchAssets(submitted ?? "", true),
    enabled: submitted !== null && canWrite,
    retry: false,
    gcTime: 0,
  });
  const hits = searchQuery.data ?? [];
  const hitSkillNames = new Set(
    hits.filter((h) => h.origin === "library" && h.kind === "skill").map((h) => h.name),
  );
  const hit = hits.find(
    (h) => hitKey(h) === pickedHit && hitBlockReason(h, hitSkillNames) === null,
  );

  const changeInput = (value: string) => {
    setInput(value);
    setPickedHit(null);
    setPreviewKey(null);
  };

  const search = () => {
    if (source.type !== "keyword" || !canWrite) return;
    setPickedHit(null);
    setPreviewKey(null);
    if (submitted === source.query) void searchQuery.refetch();
    else setSubmitted(source.query);
  };

  // ── 自定义 MCP ──
  const [mcpName, setMcpName] = useState("");
  const [mcpCmd, setMcpCmd] = useState("");
  const [mcpEnvKey, setMcpEnvKey] = useState("");
  const [mcpSecretRef, setMcpSecretRef] = useState("");
  const secretsQuery = useSecrets(tab === "custom-mcp");

  const mcpCmdParts = mcpCmd.trim().split(/\s+/).filter(Boolean);
  const mcpNameTrim = mcpName.trim();
  const envKey = mcpEnvKey.trim();
  const envValue = mcpSecretRef.trim();
  const secretRefClean = normalizeSecretRefName(envValue);
  const envIsRef = looksLikeSensitiveEnvKey(envKey) || envValue.startsWith("secret:");

  const hasPlaintextDanger =
    looksLikePlaintextSecret(mcpName) ||
    looksLikePlaintextSecret(mcpCmd) ||
    mcpCmdParts.some((arg) => looksLikePlaintextSecret(arg)) ||
    looksLikePlaintextSecret(mcpEnvKey) ||
    looksLikePlaintextSecret(mcpSecretRef);
  const envRefInvalid =
    Boolean(envKey) && Boolean(envValue) && envIsRef && !isValidSecretRefName(envValue);
  const mcpNameInvalid = Boolean(mcpNameTrim) && !isValidMcpServiceName(mcpNameTrim);
  const mcpReason =
    !mcpNameTrim || mcpCmdParts.length === 0
      ? "填写服务名称和启动命令"
      : hasPlaintextDanger || mcpNameInvalid || envRefInvalid
        ? "先改掉上面标红的内容"
        : Boolean(envKey) !== Boolean(envValue)
          ? "环境变量名和引用名要么都填，要么都不填"
          : null;
  const usesSecret = Boolean(secretRefClean) && envIsRef && !hasPlaintextDanger && !envRefInvalid;
  const secretStored = secretsQuery.data?.some((s) => s.name === secretRefClean && s.stored);
  const secretCliCommand = `fangcun secret set ${secretRefClean}`;

  // ── 选中项与计划 ──
  let selection: Selection | null = null;
  if (target) {
    const root = target.id;
    if (tab === "local" && localRow) {
      const { id, name } = localRow;
      selection = {
        queryKey: ["add-plan", root, "local", id],
        name,
        plan: () => kernel.planAdd(root, name),
      };
    } else if (tab === "market") {
      const chosen = hit?.add
        ? { ref: hit.add, name: hit.name }
        : source.type === "ref"
          ? source
          : null;
      if (chosen) {
        const { ref, name } = chosen;
        selection = {
          queryKey: ["add-plan", root, "market", ref],
          name,
          plan: () => kernel.planAdd(root, ref),
        };
      }
    } else if (tab === "custom-mcp" && mcpReason === null) {
      const env: Record<string, string> = {};
      if (envKey) env[envKey] = envIsRef ? `secret:${secretRefClean}` : envValue;
      const [command = "", ...args] = mcpCmdParts;
      const mcp: CustomMcpInput = { name: mcpNameTrim, command, args, env };
      selection = {
        queryKey: ["add-plan", root, "custom-mcp", mcp],
        name: mcpNameTrim,
        plan: () => kernel.planAddCustomMcp(root, mcp),
      };
    }
  }

  const selectionKey = selection ? JSON.stringify(selection.queryKey) : null;
  // 在线来源出计划要拉仓库，点了「预览」才做。
  const needsPreview = tab === "market" && selection !== null && previewKey !== selectionKey;
  const planEnabled = selection !== null && canWrite && !needsPreview;
  const planQuery = useQuery({
    queryKey: selection?.queryKey ?? ["add-plan"],
    queryFn: () => (selection as Selection).plan(),
    enabled: planEnabled,
    retry: false,
    // 计划编号只用一次：不缓存，重新打开就重新算。
    staleTime: 0,
    gcTime: 0,
  });
  const planning = planEnabled && planQuery.isFetching;
  const plan = planEnabled && !planning && !planQuery.isError ? planQuery.data : undefined;

  const [submitting, setSubmitting] = useState(false);
  const [failure, setFailure] = useState<{ key: string | null; message: string } | null>(null);
  // 装完先跳到项目页，页换好了再发提示：提示条换页时会清掉成功提示。
  const [done, setDone] = useState<Done | null>(null);
  useEffect(() => {
    if (!done || done.fromKey === locationKey) return;
    // 排到这一轮副作用之后，提示条的换页清理先跑完。
    window.setTimeout(() => showToast(done.message, done.action), 0);
    onClose();
  }, [done, locationKey, onClose, showToast]);

  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const disabledReason = (() => {
    if (!projectsQuery.data) {
      return projectsQuery.isError ? "没有读到项目列表" : "正在读取项目列表";
    }
    if (!target) return "先接入一个本地项目";
    if (!settingsQuery.data) return settingsQuery.isError ? "没有读到设置" : "正在读取设置";
    if (readOnly) return "只读模式：不能写入项目清单";
    if (!selection) {
      if (tab === "custom-mcp") return mcpReason ?? undefined;
      return tab === "local" ? "先选一项" : "先选一条搜索结果，或输入 owner/repo@名称";
    }
    if (needsPreview) return undefined;
    if (planQuery.isError && !planning) return "没有算出清单，原因见上面";
    if (!plan) return "正在计算会改哪些文件";
    if (plan.blocked) return "这份计划被拦下，原因见上面的提示";
    if (plan.changes.length === 0) return plan.title;
    return undefined;
  })();

  const apply = async (chosen: Selection, applying: ChangePlan) => {
    if (!target) return;
    const { id: projectId, name: projectName } = target;
    const key = JSON.stringify(chosen.queryKey);
    setSubmitting(true);
    setFailure(null);
    let applied: Applied;
    try {
      applied = await kernel.applyPlan(applying);
    } catch (error) {
      const message =
        error instanceof IpcError && error.code === "stale-plan"
          ? "文件在预览之后变了，清单已重新计算。看过之后再安装。"
          : describeWriteFailure(`安装 ${chosen.name} 失败`, error);
      if (!mounted.current) {
        showError(message);
        return;
      }
      setFailure({ key, message });
      setSubmitting(false);
      void planQuery.refetch();
      return;
    }
    await invalidateAfterWrite(client, { project: projectId, kind: "add" });
    const snapshot = applied.snapshots[0];
    const message = `已安装 ${chosen.name} 到 ${projectName}${snapshot === undefined ? "" : ` · 快照 #${snapshot}`}`;
    const action = applying.irrevocable
      ? undefined
      : {
          actionLabel: "预览撤销",
          onAction: () =>
            openModal({
              kind: "rollback-preview",
              recordId: applied.record,
              title: applying.title,
            }),
        };
    // 写的过程中弹窗被别的弹窗换掉了：不跳转，只报结果。
    if (!mounted.current) {
      showToast(message, action);
      return;
    }
    setDone({ fromKey: locationKey, message, action });
    navigate(projectPath(projectId));
  };

  const submit = () => {
    if (!selection || disabledReason !== undefined || submitting) return;
    if (needsPreview) {
      setPreviewKey(selectionKey);
      return;
    }
    if (plan) void apply(selection, plan);
  };

  const primaryLabel = selection
    ? `${needsPreview ? "预览安装" : "安装"} ${selection.name}`
    : "安装";

  const handleOnboardFirst = async () => {
    try {
      const directory = await kernel.pickDirectory();
      if (!directory) return;
      openModal({
        kind: "onboard",
        projectRoot: directory,
        projectName: directory.split("/").pop() ?? "新项目",
        projectPath: directory,
      });
    } catch (err) {
      showError(`选择目录失败：${errorText(err)}`);
    }
  };

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open && !submitting) onClose();
      }}
      title="添加技能或 MCP"
      subtitle="写入所选项目清单并锁定版本，不会自动塞入全局层。"
      footerLeft={
        plan?.irrevocable ? "这次写入不能用快照撤销" : "操作前自动备份，撤销前会先让你确认"
      }
      footerRight={
        <Button onClick={onClose} disabled={submitting}>
          取消
        </Button>
      }
      primaryAction={{
        label: <span ref={tagPrimaryButton}>{primaryLabel}</span>,
        busy: submitting || (tab === "market" && planning),
        busyLabel: submitting ? "写入中…" : "正在生成预览…",
        disabled: disabledReason !== undefined,
        disabledReason,
        onAction: submit,
      }}
      error={failure && failure.key === selectionKey ? { message: failure.message } : null}
    >
      {projectsQuery.isError && !projectsQuery.data ? (
        <NoticeRow
          tone="danger"
          role="alert"
          action={
            <Button size="sm" onClick={() => void projectsQuery.refetch()}>
              重试
            </Button>
          }
        >
          <strong>读取项目列表失败</strong>：{errorText(projectsQuery.error)}
        </NoticeRow>
      ) : null}
      {projectsQuery.data && targets.length === 0 ? (
        <NoticeRow
          tone="warn"
          action={
            <Button size="sm" onClick={() => void handleOnboardFirst()}>
              先接入本地项目
            </Button>
          }
        >
          安装技能或自定义 MCP 需要写入项目清单；请先接入至少一个本地项目。
        </NoticeRow>
      ) : null}

      <div className="flex flex-wrap items-center justify-between gap-2.5">
        <Tabs value={tab} onValueChange={(v) => setTab(v as AddTab)}>
          <UnderlineTabsList aria-label="添加方式">
            <UnderlineTabTrigger value="local">本机已有</UnderlineTabTrigger>
            <UnderlineTabTrigger value="market">搜索 / 粘贴来源</UnderlineTabTrigger>
            <UnderlineTabTrigger value="custom-mcp">自定义 MCP</UnderlineTabTrigger>
          </UnderlineTabsList>
        </Tabs>

        {target ? (
          <select
            aria-label="选择安装目标"
            value={target.id}
            disabled={submitting}
            onChange={(e) => setChosenTarget(e.target.value)}
            className="h-[28px] rounded-sm border border-line-2 bg-raised px-[9px] py-0 text-[12px] font-medium text-tx-1 shadow-1 transition-colors duration-fast ease-out-quart hover:bg-fill-1"
          >
            {targets.map((p) => (
              <option key={p.id} value={p.id}>
                安装到：{p.name}
              </option>
            ))}
          </select>
        ) : null}
      </div>

      {tab === "local" ? (
        <QueryState
          query={libraryQuery}
          loadingText="正在读取技能库…"
          errorTitle="读取技能库失败"
          isEmpty={(data) => data.rows.length === 0}
          empty={
            <EmptyState
              title="本机技能库里没有资产"
              action={{ label: "搜索 / 粘贴来源", onClick: () => setTab("market") }}
            />
          }
        >
          {() => (
            <div className="flex flex-col gap-[7px]">
              <SearchInput
                value={localQuery}
                onChange={changeLocalQuery}
                placeholder="搜索技能或 MCP 名称…"
                className="w-full"
              />
              {preselectFailure ? (
                <NoticeRow tone="warn" role="status">
                  {preselectFailure}
                </NoticeRow>
              ) : null}
              {visibleRows.length === 0 ? (
                <EmptyState
                  title={`没有匹配「${localQuery}」的本机资产`}
                  action={{ label: "清除筛选", onClick: () => setLocalQuery("") }}
                />
              ) : (
                <div className={CHOICE_LIST_CLASS}>
                  {visibleRows.map((row) => {
                    const reason = addBlockReason(row, skillNames);
                    const selected = row.id === localRow?.id;
                    return (
                      <div key={row.id} ref={selected ? pickedRef : undefined}>
                        <ChoiceCard
                          radioName="local-lib-pick"
                          disabled={reason !== null || submitting}
                          selected={selected}
                          onClick={() => setPicked(row.id)}
                        >
                          <div className="min-w-0 flex-1">
                            <div className="flex flex-wrap items-center gap-1.5 text-[13px] font-semibold text-tx-1">
                              <span>{row.name}</span>
                              <Pill>{KIND_LABEL[row.kind]}</Pill>
                              {row.canBindSource ? (
                                <Pill variant="unk">未绑定来源</Pill>
                              ) : row.group === "unknown" ? (
                                <Pill variant="unk">未收录</Pill>
                              ) : (
                                <Pill>
                                  {row.resident === null
                                    ? "大小未知"
                                    : `估算 +${fmtK(row.resident)}`}
                                </Pill>
                              )}
                            </div>
                            <div className="mt-0.5 font-mono text-[12px] break-all text-tx-2">
                              {reason ?? row.source}
                            </div>
                          </div>
                        </ChoiceCard>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          )}
        </QueryState>
      ) : null}

      {tab === "market" ? (
        <CardBox>
          <div className="flex items-center gap-2">
            <SearchInput
              value={input}
              onChange={changeInput}
              onEnter={() => {
                if (source.type === "ref") submit();
                else search();
              }}
              placeholder="搜索 skills.sh，或输入 owner/repo@名称"
              className="flex-1"
            />
            <Button
              size="sm"
              busy={searchQuery.isFetching}
              busyLabel="搜索中…"
              disabled={source.type !== "keyword" || !canWrite}
              onClick={search}
            >
              搜索
            </Button>
          </div>

          {readOnly ? (
            <div className="text-[12px] text-tx-2">只读模式下不联网搜索。</div>
          ) : source.type === "path" ? (
            <div className="text-[12px] text-tx-2">
              本机路径不会发给 skills.sh。本机目录要先添加为本地来源。
            </div>
          ) : source.type === "secret" ? (
            <div role="alert" className="text-[12px] font-medium text-danger">
              这串字像密钥，不会发出去。
            </div>
          ) : source.type === "incomplete" ? (
            <div className="text-[12px] text-tx-2">
              来源写法要带名称：owner/repo@名称，或 local:来源名@名称。
            </div>
          ) : source.type === "ref" ? (
            <div className="text-[12px] text-tx-2">这是来源写法，按预览会从这个来源读取。</div>
          ) : (
            <div className="text-[12px] text-tx-3">
              只发送搜索关键词，不上传任何本机项目或配置信息。
            </div>
          )}

          {submitted !== null && canWrite ? (
            <QueryState
              query={searchQuery}
              loadingText="正在搜索 skills.sh…"
              errorTitle="搜索失败"
              isEmpty={(data) => data.length === 0}
              empty={<EmptyState title={`没有找到「${submitted}」`} />}
              className="py-4"
            >
              {(data) => (
                <div className="flex flex-col gap-[7px]">
                  <div className="text-[12px] text-tx-3">
                    「{submitted}」的结果 · {data.length} 条
                  </div>
                  <div className={CHOICE_LIST_CLASS}>
                    {data.map((h) => {
                      const reason = hitBlockReason(h, hitSkillNames);
                      return (
                        <ChoiceCard
                          key={hitKey(h)}
                          radioName="market-hit-pick"
                          disabled={reason !== null || submitting}
                          selected={hit !== undefined && hitKey(h) === pickedHit}
                          onClick={() => setPickedHit(hitKey(h))}
                        >
                          <div className="min-w-0 flex-1">
                            <div className="flex flex-wrap items-center gap-1.5 text-[13px] font-semibold text-tx-1">
                              <span>{h.name}</span>
                              <Pill>{KIND_LABEL[h.kind]}</Pill>
                              {h.origin === "library" ? <Pill>资产库</Pill> : null}
                              {h.installs ? (
                                <Pill variant="ok">{(h.installs / 1000).toFixed(1)}k 次安装</Pill>
                              ) : null}
                            </div>
                            <div className="mt-0.5 font-mono text-[12px] break-all text-tx-2">
                              {reason ?? h.source ?? h.add}
                            </div>
                          </div>
                        </ChoiceCard>
                      );
                    })}
                  </div>
                </div>
              )}
            </QueryState>
          ) : null}
        </CardBox>
      ) : null}

      {tab === "custom-mcp" ? (
        <CardBox>
          <div className="grid grid-cols-[96px_1fr] items-center gap-x-3 gap-y-2 text-[12.5px]">
            <label htmlFor="mcp-name-in" className="text-tx-3">
              服务名称
            </label>
            <input
              id="mcp-name-in"
              type="text"
              value={mcpName}
              placeholder="例如 linear"
              onChange={(e) => setMcpName(e.target.value)}
              className={INPUT_CLASS}
            />

            <label htmlFor="mcp-cmd-in" className="text-tx-3">
              启动命令
            </label>
            <input
              id="mcp-cmd-in"
              type="text"
              value={mcpCmd}
              placeholder="例如 npx -y @linear/mcp-server"
              onChange={(e) => setMcpCmd(e.target.value)}
              className={`${INPUT_CLASS} font-mono`}
            />

            <label htmlFor="mcp-env-in" className="text-tx-3">
              环境变量名
            </label>
            <input
              id="mcp-env-in"
              type="text"
              value={mcpEnvKey}
              placeholder="例如 LINEAR_API_KEY（可不填）"
              onChange={(e) => setMcpEnvKey(e.target.value)}
              className={`${INPUT_CLASS} font-mono`}
            />

            <label htmlFor="mcp-sec-in" className="text-tx-3">
              密钥引用名
            </label>
            <input
              id="mcp-sec-in"
              type="text"
              value={mcpSecretRef}
              placeholder="例如 secret:linear-api-key（可不填）"
              onChange={(e) => setMcpSecretRef(e.target.value)}
              className={`${INPUT_CLASS} font-mono`}
            />
          </div>

          {hasPlaintextDanger ? (
            <div
              role="alert"
              data-testid="mcp-plaintext-error"
              className="text-[12px] font-medium text-danger"
            >
              检测到疑似明文密钥或内嵌凭据参数，请填写可读引用名称，再通过本机终端安全存入钥匙串。
            </div>
          ) : mcpNameInvalid ? (
            <div role="alert" className="text-[12px] font-medium text-danger">
              服务名称仅允许字母、数字、下划线、点或横线，且不能以点或横线开头。
            </div>
          ) : envRefInvalid ? (
            <div role="alert" className="text-[12px] font-medium text-danger">
              敏感环境变量必须填写合法的钥匙串引用名（例如 <code>secret:linear-api-key</code>
              ，仅含字母、数字、点、横线或下划线）。
            </div>
          ) : null}

          {usesSecret ? (
            <div className="flex flex-wrap items-center justify-between gap-2 border-t border-line pt-2">
              <span className="inline-flex items-center gap-1.5 text-[12px]">
                {secretsQuery.data ? (
                  <>
                    <StatusDot tone={secretStored ? "ok" : "warn"} />
                    <span
                      className={secretStored ? "font-medium text-ok" : "font-medium text-warn"}
                    >
                      {secretStored
                        ? `钥匙串里有 ${secretRefClean}`
                        : `钥匙串里没有 ${secretRefClean}`}
                    </span>
                  </>
                ) : (
                  <span className="text-tx-2">
                    {secretsQuery.isError
                      ? `读取钥匙串条目失败：${errorText(secretsQuery.error)}`
                      : "正在查钥匙串条目"}
                  </span>
                )}
                <InfoPopover label="为什么在终端录入密钥更安全">
                  <div>
                    为保护隐私，方寸不在界面中输入或传递明文密钥。复制命令并在终端运行后，密钥会直接加密存入
                    macOS 钥匙串。
                  </div>
                  <PopCode>{secretCliCommand}</PopCode>
                </InfoPopover>
              </span>

              <div className="flex items-center gap-1.5">
                <Button
                  size="sm"
                  onClick={async () => {
                    if (await copyText(secretCliCommand)) showToast("已复制录入命令");
                    else showError(`复制失败，请手动输入：${secretCliCommand}`);
                  }}
                >
                  <CopyIcon />
                  <span>复制安全录入命令</span>
                </Button>
                <Button size="sm" variant="quiet" onClick={() => void secretsQuery.refetch()}>
                  重新检测
                </Button>
              </div>
            </div>
          ) : null}
        </CardBox>
      ) : null}

      {planEnabled ? (
        <>
          {(plan?.notes ?? []).map((n) => (
            <NoticeRow
              key={`${n.tone}:${n.text}`}
              tone={n.tone === "danger" ? "danger" : n.tone === "warning" ? "warn" : "info"}
            >
              {n.text}
            </NoticeRow>
          ))}
          <CardBox>
            <strong className="text-[12.5px] text-tx-1">变更预览</strong>
            {plan && plan.changes.length === 0 ? (
              <div className="text-[12px] text-tx-3">{plan.title}</div>
            ) : (
              <ChangeSummary
                changes={plan?.changes}
                loading={planning}
                error={planQuery.error}
                onRetry={() => void planQuery.refetch()}
              />
            )}
          </CardBox>
        </>
      ) : null}
    </ModalDialog>
  );
}
