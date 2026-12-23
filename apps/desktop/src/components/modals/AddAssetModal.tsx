import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router";
import { CopyIcon } from "@/components/Icons";
import { NoticeRow, Pill, StatusDot } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { CardBox, ChoiceCard, FileChangeLine } from "@/components/ui/Card";
import { ModalDialog } from "@/components/ui/Dialog";
import { InfoPopover, PopCode } from "@/components/ui/InfoPopover";
import { SearchInput } from "@/components/ui/SearchInput";
import { Tabs, UnderlineTabsList, UnderlineTabTrigger } from "@/components/ui/Tabs";
import { kernel } from "@/ipc/commands";
import { invalidateAfterWrite, useLibraryOverview, useProjects, useSecrets } from "@/ipc/queries";
import type { AssetHit, ChangePlan } from "@/ipc/types";
import {
  copyText,
  fmtK,
  isValidMcpServiceName,
  isValidSecretRefName,
  looksLikePlaintextSecret,
  looksLikeSensitiveEnvKey,
  mapChangeOp,
  normalizeSecretRefName,
} from "@/lib/format";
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

/**
 * 720px 三合一 `+ 添加` 向导（粘底操作栏）：
 * - Tab 1: 本机已有快选（自动实时生成变更预览）
 * - Tab 2: 在线搜索 / 粘贴来源（先预览真实文件变更再写入）
 * - Tab 3: 新增自定义 MCP（实时拦截明文与内嵌凭据参数、统一引用名规范、实时预览变更）
 * 仅安装到已接入项目，不提供塞入全局或未支持的空路径入口。
 */
export function AddAssetModal({
  defaultProjectRoot,
  defaultTab = "local",
  onClose,
}: AddAssetModalProps) {
  const navigate = useNavigate();
  const client = useQueryClient();
  const showToast = useToast((s) => s.show);
  const openModal = useModals((s) => s.openModal);

  const projects = (useProjects().data ?? []).filter((p) => p.registered);
  const libraryRows = useLibraryOverview().data?.rows ?? [];
  const secretsQuery = useSecrets(true);

  const [tab, setTab] = useState<"local" | "market" | "custom-mcp">(defaultTab);
  const [target, setTarget] = useState<string>(
    defaultProjectRoot && projects.some((p) => p.id === defaultProjectRoot)
      ? defaultProjectRoot
      : (projects[0]?.id ?? ""),
  );

  useEffect(() => {
    if ((!target || !projects.some((p) => p.id === target)) && projects[0]) {
      setTarget(
        defaultProjectRoot && projects.some((p) => p.id === defaultProjectRoot)
          ? defaultProjectRoot
          : projects[0].id,
      );
    }
  }, [defaultProjectRoot, projects, target]);

  // Tab 1: 本机已有
  const [localQuery, setLocalQuery] = useState("");
  const selectableLocal = useMemo(
    () => libraryRows.filter((r) => !r.canBindSource && r.group !== "unknown"),
    [libraryRows],
  );
  const filteredLocalRows = useMemo(() => {
    const q = localQuery.trim().toLowerCase();
    if (!q) return libraryRows;
    return libraryRows.filter((r) => `${r.name} ${r.source} ${r.kind}`.toLowerCase().includes(q));
  }, [libraryRows, localQuery]);
  const [pickedLocal, setPickedLocal] = useState<string>(selectableLocal[0]?.name ?? "");
  useEffect(() => {
    if (!pickedLocal && selectableLocal[0]) setPickedLocal(selectableLocal[0].name);
  }, [pickedLocal, selectableLocal]);

  // Tab 2: 在线搜索 / 粘贴来源
  const [marketQuery, setMarketQuery] = useState("");
  const [marketHits, setMarketHits] = useState<AssetHit[]>([]);
  const [marketSearching, setMarketSearching] = useState(false);
  const [pickedMarket, setPickedMarket] = useState<string>("");
  const [marketPreview, setMarketPreview] = useState<{
    key: string;
    plan: ChangePlan;
  } | null>(null);
  const [marketPlanning, setMarketPlanning] = useState(false);

  // Tab 3: 自定义 MCP（严格零明文 + 参数内嵌凭据拦截 + 引用名规范统一）
  const [mcpName, setMcpName] = useState("linear");
  const [mcpCmd, setMcpCmd] = useState("npx -y @linear/mcp-server");
  const [mcpEnvKey, setMcpEnvKey] = useState("LINEAR_API_KEY");
  const [mcpSecretRef, setMcpSecretRef] = useState("secret:linear-api-key");
  const [submitting, setSubmitting] = useState(false);

  const mcpCmdParts = mcpCmd.trim().split(/\s+/).filter(Boolean);
  const mcpNameTrim = mcpName.trim();
  const mcpEnvKeyTrim = mcpEnvKey.trim();
  const mcpEnvValTrim = mcpSecretRef.trim();
  const secretRefClean = normalizeSecretRefName(mcpEnvValTrim);

  const hasPlaintextDanger =
    looksLikePlaintextSecret(mcpName) ||
    looksLikePlaintextSecret(mcpCmd) ||
    mcpCmdParts.some((arg) => looksLikePlaintextSecret(arg)) ||
    looksLikePlaintextSecret(mcpEnvKey) ||
    looksLikePlaintextSecret(mcpSecretRef);

  const envNeedsSecretRef = Boolean(mcpEnvKeyTrim) && looksLikeSensitiveEnvKey(mcpEnvKeyTrim);
  const envRefInvalid =
    Boolean(mcpEnvKeyTrim) &&
    Boolean(mcpEnvValTrim) &&
    (envNeedsSecretRef || mcpEnvValTrim.startsWith("secret:")) &&
    !isValidSecretRefName(mcpEnvValTrim);
  const mcpNameInvalid = Boolean(mcpNameTrim) && !isValidMcpServiceName(mcpNameTrim);

  const customMcpInput = useMemo(() => {
    const command = mcpCmdParts[0] ?? "";
    const args = mcpCmdParts.slice(1);
    const env: Record<string, string> = {};
    if (mcpEnvKeyTrim && mcpEnvValTrim) {
      env[mcpEnvKeyTrim] =
        envNeedsSecretRef || mcpEnvValTrim.startsWith("secret:")
          ? `secret:${secretRefClean}`
          : mcpEnvValTrim;
    }
    return { name: mcpNameTrim, command, args, env };
  }, [envNeedsSecretRef, mcpCmdParts, mcpEnvKeyTrim, mcpEnvValTrim, mcpNameTrim, secretRefClean]);

  const customMcpValid =
    Boolean(target) &&
    Boolean(mcpNameTrim) &&
    mcpCmdParts.length > 0 &&
    !hasPlaintextDanger &&
    !mcpNameInvalid &&
    !envRefInvalid;

  const secretPresent = (secretsQuery.data ?? []).some(
    (s) => s.name === secretRefClean && s.stored,
  );

  // 本地页签与自定义 MCP 页签自动生成真实只读预览，零网络消耗
  const localPlanQuery = useQuery({
    queryKey: ["add-local-plan", target, pickedLocal],
    queryFn: () => kernel.planAdd(target, pickedLocal),
    enabled: tab === "local" && Boolean(target) && Boolean(pickedLocal),
    retry: false,
  });

  const customMcpPlanQuery = useQuery({
    queryKey: ["add-custom-mcp-plan", target, customMcpInput],
    queryFn: () => kernel.planAddCustomMcp(target, customMcpInput),
    enabled: tab === "custom-mcp" && customMcpValid,
    retry: false,
  });

  const marketRef = (pickedMarket || marketQuery).trim();
  const marketKey = `${target}::${marketRef}`;
  const activeMarketPlan = marketPreview?.key === marketKey ? marketPreview.plan : null;

  const activePlan =
    tab === "local"
      ? localPlanQuery.data
      : tab === "custom-mcp"
        ? customMcpPlanQuery.data
        : activeMarketPlan;
  const activePlanLoading =
    tab === "local"
      ? localPlanQuery.isLoading || localPlanQuery.isFetching
      : tab === "custom-mcp"
        ? customMcpPlanQuery.isLoading || customMcpPlanQuery.isFetching
        : marketPlanning;
  const activePlanError =
    tab === "local" ? localPlanQuery.error : tab === "custom-mcp" ? customMcpPlanQuery.error : null;

  const canSubmit = (() => {
    if (submitting || !target) return false;
    if (tab === "market") {
      if (!marketRef || marketPlanning) return false;
      if (activeMarketPlan) {
        return !activeMarketPlan.blocked && activeMarketPlan.changes.length > 0;
      }
      return true;
    }
    if (tab === "custom-mcp" && !customMcpValid) return false;
    if (tab === "local" && !pickedLocal) return false;
    return (
      Boolean(activePlan) &&
      !activePlanLoading &&
      !activePlanError &&
      !activePlan?.blocked &&
      (activePlan?.changes.length ?? 0) > 0
    );
  })();

  const handleMarketSearch = async () => {
    const q = marketQuery.trim() || "playwright";
    setMarketSearching(true);
    try {
      const hits = await kernel.searchAssets(q, true);
      setMarketHits(hits);
      setPickedMarket(hits[0]?.add ?? q);
      setMarketPreview(null);
    } catch (err) {
      showToast(`搜索失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setMarketSearching(false);
    }
  };

  const handleInstall = async () => {
    if (!canSubmit || !target) return;

    // 在线来源两步确认：先生成真实文件变更预览，确认后再落盘
    if (tab === "market" && !activeMarketPlan) {
      setMarketPlanning(true);
      try {
        const plan = await kernel.planAdd(target, marketRef);
        setMarketPreview({ key: marketKey, plan });
      } catch (err) {
        showToast(`生成变更预览失败：${err instanceof Error ? err.message : String(err)}`);
      } finally {
        setMarketPlanning(false);
      }
      return;
    }

    if (!activePlan || activePlan.blocked || activePlan.changes.length === 0) return;

    setSubmitting(true);
    try {
      const displayName =
        tab === "custom-mcp"
          ? mcpNameTrim
          : tab === "local"
            ? pickedLocal
            : marketRef.includes("/")
              ? (marketRef.split("/").pop() ?? marketRef)
              : marketRef;

      const applied = await kernel.applyPlan(activePlan);
      await invalidateAfterWrite(client, { project: target, kind: "add" });
      onClose();

      const projName = projects.find((p) => p.id === target)?.name ?? "项目";
      navigate(projectPath(target));
      showToast(`✓ 已安装 ${displayName} 到 ${projName}`, {
        actionLabel: "预览撤销",
        onAction: () =>
          openModal({
            kind: "rollback-preview",
            recordId: applied.record,
            title: activePlan.title,
          }),
      });
    } catch (err) {
      showToast(`安装失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSubmitting(false);
    }
  };

  const handleOnboardFirst = async () => {
    try {
      const picked = await kernel.pickDirectory();
      if (!picked) return;
      openModal({
        kind: "onboard",
        projectRoot: picked,
        projectName: picked.split("/").pop() ?? "新项目",
        projectPath: picked,
      });
    } catch (err) {
      showToast(`选择目录失败：${err instanceof Error ? err.message : String(err)}`);
    }
  };

  const secretCliCommand = `fangcun secret set ${secretRefClean || "linear-api-key"}`;

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title="添加技能或 MCP"
      subtitle="写入所选项目清单并锁定版本，不会自动塞入全局层。"
      footerLeft="操作前自动备份，撤销前会先让你确认"
      footerRight={
        <>
          <Button onClick={onClose}>取消</Button>
          <Button
            variant="primary"
            data-testid="add-asset-submit"
            disabled={!canSubmit}
            onClick={() => void handleInstall()}
          >
            {tab === "market" && !activeMarketPlan
              ? marketPlanning
                ? "正在生成预览…"
                : "预览变更"
              : "确认安装"}
          </Button>
        </>
      }
    >
      {projects.length === 0 ? (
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
        <Tabs value={tab} onValueChange={(v) => setTab(v as typeof tab)}>
          <UnderlineTabsList aria-label="添加方式">
            <UnderlineTabTrigger value="local">本机已有</UnderlineTabTrigger>
            <UnderlineTabTrigger value="market">搜索 / 粘贴来源</UnderlineTabTrigger>
            <UnderlineTabTrigger value="custom-mcp">自定义 MCP</UnderlineTabTrigger>
          </UnderlineTabsList>
        </Tabs>

        {projects.length > 0 ? (
          <select
            aria-label="选择安装目标"
            value={target}
            onChange={(e) => {
              setTarget(e.target.value);
              setMarketPreview(null);
            }}
            className="h-[28px] rounded-sm border border-line-2 bg-raised px-[9px] py-0 text-[12px] font-medium text-tx-1 shadow-1 transition-colors duration-fast ease-out-quart hover:bg-fill-1"
          >
            {projects.map((p) => (
              <option key={p.id} value={p.id}>
                安装到：{p.name}
              </option>
            ))}
          </select>
        ) : null}
      </div>

      {tab === "local" ? (
        <div className="flex flex-col gap-[7px]">
          {libraryRows.length > 0 ? (
            <SearchInput
              value={localQuery}
              onChange={setLocalQuery}
              placeholder="搜索技能或 MCP 名称…"
              className="w-full"
            />
          ) : null}
          {libraryRows.length === 0 ? (
            <CardBox className="text-[12.5px] text-tx-3">
              本机技能库暂无可复用项，请切换到「搜索 / 粘贴来源」或「自定义 MCP」。
            </CardBox>
          ) : filteredLocalRows.length === 0 ? (
            <div className="py-6 text-center text-[12px] text-tx-3">
              没有匹配「{localQuery}」的本机资产
            </div>
          ) : (
            filteredLocalRows.map((row) => {
              const unbind = row.canBindSource || row.group === "unknown";
              const selected = !unbind && pickedLocal === row.name;
              return (
                <ChoiceCard
                  key={row.id}
                  radioName="local-lib-pick"
                  disabled={unbind}
                  selected={selected}
                  onClick={() => !unbind && setPickedLocal(row.name)}
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-1.5 text-[13px] font-semibold text-tx-1">
                      <span>{row.name}</span>
                      {unbind ? (
                        <Pill variant="unk">未绑定来源</Pill>
                      ) : (
                        <Pill>
                          {row.resident === null ? "大小未知" : `约 +${fmtK(row.resident)}`}
                        </Pill>
                      )}
                    </div>
                    <div className="mt-0.5 font-mono text-[12px] text-tx-2">
                      {unbind
                        ? "请先在「全局与技能库 → 技能库」绑定来源后再加入项目。"
                        : row.source}
                    </div>
                  </div>
                </ChoiceCard>
              );
            })
          )}
        </div>
      ) : null}

      {tab === "market" ? (
        <CardBox>
          <div className="flex items-center gap-2">
            <SearchInput
              value={marketQuery}
              onChange={(val) => {
                setMarketQuery(val);
                setMarketPreview(null);
              }}
              onEnter={() => void handleMarketSearch()}
              placeholder="搜索 skills.sh 或粘贴 github:owner/repo"
              className="flex-1"
            />
            <Button size="sm" disabled={marketSearching} onClick={() => void handleMarketSearch()}>
              {marketSearching ? "搜索中…" : "搜索"}
            </Button>
          </div>

          {marketHits.length > 0 ? (
            <div className="flex flex-col gap-[7px]">
              {marketHits.map((hit) => {
                const addRef = hit.add ?? hit.name;
                return (
                  <ChoiceCard
                    key={addRef}
                    radioName="market-hit-pick"
                    selected={pickedMarket === addRef}
                    onClick={() => {
                      setPickedMarket(addRef);
                      setMarketPreview(null);
                    }}
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-1.5 text-[13px] font-semibold text-tx-1">
                        <span>{hit.name}</span>
                        {hit.installs ? (
                          <Pill variant="ok">{(hit.installs / 1000).toFixed(1)}k 次安装</Pill>
                        ) : null}
                      </div>
                      <div className="mt-0.5 font-mono text-[12px] text-tx-2">
                        {hit.source ?? addRef}
                      </div>
                    </div>
                  </ChoiceCard>
                );
              })}
            </div>
          ) : (
            <div className="text-[12px] text-tx-3">
              只发送搜索关键词，不上传任何本机项目或配置信息。
            </div>
          )}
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
              onChange={(e) => setMcpName(e.target.value)}
              className="rounded-sm border border-line-2 bg-raised px-2.5 py-1 text-left text-[12px] text-tx-1 shadow-1"
            />

            <label htmlFor="mcp-cmd-in" className="text-tx-3">
              启动命令
            </label>
            <input
              id="mcp-cmd-in"
              type="text"
              value={mcpCmd}
              onChange={(e) => setMcpCmd(e.target.value)}
              className="rounded-sm border border-line-2 bg-raised px-2.5 py-1 text-left font-mono text-[12px] text-tx-1 shadow-1"
            />

            <label htmlFor="mcp-env-in" className="text-tx-3">
              环境变量名
            </label>
            <input
              id="mcp-env-in"
              type="text"
              value={mcpEnvKey}
              onChange={(e) => setMcpEnvKey(e.target.value)}
              className="rounded-sm border border-line-2 bg-raised px-2.5 py-1 text-left font-mono text-[12px] text-tx-1 shadow-1"
            />

            <label htmlFor="mcp-sec-in" className="text-tx-3">
              密钥引用名
            </label>
            <input
              id="mcp-sec-in"
              type="text"
              value={mcpSecretRef}
              onChange={(e) => setMcpSecretRef(e.target.value)}
              className="rounded-sm border border-line-2 bg-raised px-2.5 py-1 text-left font-mono text-[12px] text-tx-1 shadow-1"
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

          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-line pt-2">
            <span className="inline-flex items-center gap-1.5 text-[12px]">
              <StatusDot tone={secretPresent ? "ok" : "warn"} />
              <span className={secretPresent ? "font-medium text-ok" : "font-medium text-warn"}>
                {secretPresent ? "已在本机钥匙串中就绪" : "尚未存入本机钥匙串"}
              </span>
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
                  await copyText(secretCliCommand);
                  showToast("✓ 已复制安全录入命令，粘贴到终端运行即可加密存入钥匙串");
                }}
              >
                <CopyIcon />
                <span>复制安全录入命令</span>
              </Button>
              <Button
                size="sm"
                variant="quiet"
                onClick={async () => {
                  const res = await secretsQuery.refetch();
                  const hit = (res.data ?? []).some((s) => s.name === secretRefClean && s.stored);
                  showToast(
                    hit
                      ? `✓ 已检测到钥匙串条目 ${secretRefClean}`
                      : `暂未检测到 ${secretRefClean}，请先在终端运行复制的命令`,
                  );
                }}
              >
                重新检测
              </Button>
            </div>
          </div>
        </CardBox>
      ) : null}

      {activePlanError ? (
        <NoticeRow tone="danger">
          无法生成安装预览：
          {activePlanError instanceof Error ? activePlanError.message : String(activePlanError)}
        </NoticeRow>
      ) : null}

      {(activePlan?.notes ?? []).map((n) => (
        <NoticeRow
          key={`${n.tone}:${n.text}`}
          tone={n.tone === "danger" ? "danger" : n.tone === "warning" ? "warn" : "info"}
        >
          {n.text}
        </NoticeRow>
      ))}

      {target && (activePlanLoading || activePlan) ? (
        <CardBox>
          <strong className="text-[12.5px] text-tx-1">
            {activePlanLoading
              ? "正在计算真实文件变更…"
              : `变更预览（${activePlan?.changes.length ?? 0} 处文件变更）`}
          </strong>
          {activePlan && activePlan.changes.length === 0 ? (
            <div className="text-[12px] text-tx-3">
              {activePlan.title || "当前项目已包含该项。"}
            </div>
          ) : (
            (activePlan?.changes ?? []).map((c) => {
              const { badge, label } = mapChangeOp(c.op);
              return (
                <FileChangeLine
                  key={`${c.op}:${c.path}:${c.detail}`}
                  op={badge}
                  opLabel={label}
                  path={c.path}
                  detail={c.detail}
                />
              );
            })
          )}
        </CardBox>
      ) : null}
    </ModalDialog>
  );
}
