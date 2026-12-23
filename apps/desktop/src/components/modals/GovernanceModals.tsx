import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useNavigate } from "react-router";
import { NoticeRow } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { CardBox, FileChangeLine } from "@/components/ui/Card";
import { ModalDialog } from "@/components/ui/Dialog";
import { IpcError } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import { invalidateAfterWrite, keys, useLocalSources, useProjects } from "@/ipc/queries";
import type { AssetKind, ChangePlanExt, ManifestEditExt, SyncMode, ToolId } from "@/ipc/types";
import { mapChangeOp } from "@/lib/format";
import { projectPath, WELCOME_PATH } from "@/shell/nav";
import { type AppliedDraftSnapshot, useDrafts } from "@/state/drafts";
import { type GlobalRemoveSelection, useModals } from "@/state/modals";
import { useToast } from "@/state/toast";

/* ==================== 1. 全局项备份纳入管理（保留在全局，必须先预览再写入） ==================== */
export function BackupKeepModal({
  asset,
  location,
  sharedDir,
  findingId,
  onClose,
}: {
  asset: string;
  location: string;
  sharedDir?: string | null;
  findingId?: string | null;
  assetKind?: AssetKind;
  projectRoot?: string | null;
  onClose: () => void;
}) {
  const client = useQueryClient();
  const showToast = useToast((s) => s.show);
  const openModal = useModals((s) => s.openModal);
  const [submitting, setSubmitting] = useState(false);

  const planQuery = useQuery({
    queryKey: findingId ? ["finding-plan", findingId] : keys.adoptPlan(asset),
    queryFn: () => (findingId ? kernel.planFinding(findingId) : kernel.planAdopt(asset, true)),
    retry: false,
  });

  const plan = planQuery.data;
  const planReady =
    Boolean(plan) &&
    !planQuery.isLoading &&
    !planQuery.isFetching &&
    !planQuery.isError &&
    !plan?.blocked &&
    (plan?.changes.length ?? 0) > 0;

  // 从收件箱「重复副本」进来时收录的是各处副本，不是只备份全局那一份（H-18 人选 A）。
  const fromDuplicate = Boolean(findingId);
  // 计划标题是「收录 X：N 份副本归并为 M 份正本」，说明里只取冒号后的那句。
  const merged = plan?.title.split("：")[1];
  const copy = fromDuplicate
    ? {
        title: `收录「${asset}」到资产库`,
        subtitle: `${merged ? `${merged}，` : ""}原位置换为受管软链，事前自动备份。`,
        confirm: "确认收录",
        done: `✓ 已收录 ${asset} 到资产库，Agent 读取内容不变`,
      }
    : {
        title: `备份「${asset}」纳入管理（保留在全局）`,
        subtitle: "原目录内容会先完整备份进本机技能库，再替换为受管软链，不会从全局移出。",
        confirm: "确认备份并纳入管理",
        done: `✓ 已备份 ${asset} 纳入管理，原工具照常使用`,
      };

  const handleConfirm = async () => {
    if (!planReady || !plan) return;
    setSubmitting(true);
    try {
      const applied = await kernel.applyPlan(plan);
      await invalidateAfterWrite(client, { kind: "adopt" });
      onClose();
      showToast(copy.done, {
        actionLabel: "预览撤销",
        onAction: () =>
          openModal({
            kind: "rollback-preview",
            recordId: applied.record,
            title: plan.title,
          }),
      });
    } catch (err) {
      showToast(`纳入管理失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={copy.title}
      subtitle={copy.subtitle}
      footerLeft="写前自动保留快照，撤销前会先让你预览还原明细"
      footerRight={
        <>
          <Button onClick={onClose}>取消</Button>
          <Button
            variant="primary"
            disabled={submitting || !planReady}
            onClick={() => void handleConfirm()}
          >
            {copy.confirm}
          </Button>
        </>
      }
    >
      {!fromDuplicate && (sharedDir || location.includes("~/.agents/skills")) ? (
        <NoticeRow tone="warn">
          <strong>共享目录提示</strong>：该项位于{" "}
          <code>{sharedDir ? `${sharedDir}${asset}` : location}</code>（由 Codex 与 Antigravity
          共同读取）。纳入管理后仍保留在原路径，各工具照常加载。
        </NoticeRow>
      ) : null}

      {planQuery.isError ? (
        <NoticeRow tone="danger">
          无法生成变更预览：
          {planQuery.error instanceof Error ? planQuery.error.message : String(planQuery.error)}
        </NoticeRow>
      ) : null}

      {(plan?.notes ?? []).map((n) => (
        <NoticeRow key={`${n.tone}:${n.text}`} tone={n.tone === "danger" ? "danger" : "warn"}>
          {n.text}
        </NoticeRow>
      ))}

      <CardBox>
        <strong className="text-[12.5px] text-tx-1">
          {planQuery.isLoading || planQuery.isFetching
            ? "正在计算真实文件变更…"
            : `将执行 ${plan?.changes.length ?? 0} 步文件变更`}
        </strong>
        {plan && plan.changes.length === 0 ? (
          <div className="text-[12px] text-tx-3">无需写入任何文件。</div>
        ) : (
          (plan?.changes ?? []).map((c) => {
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
    </ModalDialog>
  );
}

/* ==================== 2. 全局 1:1 批量下沉到在用项目 ==================== */
export function DemoteModal({
  assets,
  title,
  usedByProjects,
  sharedDir,
  externalWarning,
  onClose,
}: {
  assets: string[];
  title: string;
  usedByProjects: string[];
  sharedDir?: string | null;
  externalWarning?: string | null;
  onClose: () => void;
}) {
  const client = useQueryClient();
  const projects = (useProjects().data ?? []).filter((p) => p.registered);
  const showToast = useToast((s) => s.show);
  const openModal = useModals((s) => s.openModal);
  const [submitting, setSubmitting] = useState(false);

  const targetRoots = usedByProjects
    .map((name) => projects.find((p) => p.name === name || p.id === name)?.id ?? name)
    .filter(Boolean);

  const planQuery = useQuery({
    queryKey: ["demote-plan", assets, targetRoots],
    queryFn: () => kernel.planDemoteGlobal(assets, targetRoots),
    enabled: targetRoots.length > 0,
    retry: false,
  });

  const plan = planQuery.data;
  const planReady =
    targetRoots.length > 0 &&
    Boolean(plan) &&
    !planQuery.isLoading &&
    !planQuery.isFetching &&
    !planQuery.isError &&
    !plan?.blocked &&
    (plan?.changes.length ?? 0) > 0;

  const handleConfirm = async () => {
    if (!planReady || !plan) return;
    setSubmitting(true);
    try {
      const applied = await kernel.applyPlan(plan);
      await invalidateAfterWrite(client, { kind: "demote" });
      onClose();
      showToast(`✓ 已将 ${title} 移出全局并完整保留在 ${usedByProjects.join("、")}`, {
        actionLabel: "预览撤销",
        onAction: () =>
          openModal({
            kind: "rollback-preview",
            recordId: applied.record,
            title: plan.title,
          }),
      });
    } catch (err) {
      showToast(`迁移失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={`移出全局，仅留给在用项目 · ${title}`}
      subtitle={`将全部 ${assets.length} 项写入在用项目清单并移出全局层，其余项目不再加载。`}
      footerLeft="操作前分别备份，撤销前会先让你确认"
      footerRight={
        <>
          <Button onClick={onClose}>取消</Button>
          <Button
            variant="primary"
            disabled={submitting || !planReady}
            onClick={() => void handleConfirm()}
          >
            迁移全部 {assets.length} 项
          </Button>
        </>
      }
    >
      {sharedDir || externalWarning ? (
        <NoticeRow tone="warn">
          该组位于 <strong>Antigravity 与 Codex 共享目录</strong>（
          <code>{sharedDir ?? "~/.agents/skills/"}</code>）
          {externalWarning ? (
            <>
              ，同时被 <code>{externalWarning}</code> 引用
            </>
          ) : null}
          ；移出全局后这些工具将不再全局加载，{usedByProjects.join("、")} 照常使用全部{" "}
          {assets.length} 项。
        </NoticeRow>
      ) : null}

      {planQuery.isError ? (
        <NoticeRow tone="danger">
          无法生成迁移预览：
          {planQuery.error instanceof Error ? planQuery.error.message : String(planQuery.error)}
        </NoticeRow>
      ) : null}

      {(plan?.notes ?? []).map((n) => (
        <NoticeRow key={`${n.tone}:${n.text}`} tone={n.tone === "danger" ? "danger" : "warn"}>
          {n.text}
        </NoticeRow>
      ))}

      <CardBox>
        <strong className="text-[12.5px] text-tx-1">
          {planQuery.isLoading || planQuery.isFetching
            ? "正在计算真实迁移明细…"
            : `变更明细（${plan?.changes.length ?? 0} 处文件变更）`}
        </strong>
        {(plan?.changes ?? []).map((c) => {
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
        })}
      </CardBox>
    </ModalDialog>
  );
}

/* ==================== 3. 全局批量移出（未备份自动先备份 + 共享目录警示） ==================== */
export function GlobalRemoveModal({
  tool,
  items,
  onClose,
}: {
  tool: ToolId;
  items: GlobalRemoveSelection[];
  onClose: () => void;
}) {
  const client = useQueryClient();
  const showToast = useToast((s) => s.show);
  const openModal = useModals((s) => s.openModal);
  const [scopeMode, setScopeMode] = useState<"single" | "all">("single");
  const [submitting, setSubmitting] = useState(false);

  const refs = items.flatMap((it) =>
    (it.members.length > 0 ? it.members : [it.name]).map((name) => ({
      kind: it.kind,
      name,
    })),
  );
  const scope =
    scopeMode === "all"
      ? ({ type: "all-full-tools" } as const)
      : ({ type: "single-tool", tool } as const);

  const planQuery = useQuery({
    queryKey: ["global-remove-plan", scopeMode, tool, refs],
    queryFn: () => kernel.planAdoptAndRemoveGlobal(scope, refs),
    retry: false,
  });

  const plan = planQuery.data;
  const planReady =
    Boolean(plan) &&
    !planQuery.isLoading &&
    !planQuery.isFetching &&
    !planQuery.isError &&
    !plan?.blocked &&
    (plan?.changes.length ?? 0) > 0;

  const hasShared = items.some(
    (it) => Boolean(it.sharedDir) || it.location.includes("~/.agents/skills"),
  );

  const handleConfirm = async () => {
    if (!planReady || !plan) return;
    setSubmitting(true);
    try {
      const applied = await kernel.applyPlan(plan);
      await invalidateAfterWrite(client, { kind: "global" });
      onClose();
      showToast(`✓ 已移出全局 ${items.length} 项`, {
        actionLabel: "预览撤销",
        onAction: () =>
          openModal({
            kind: "rollback-preview",
            recordId: applied.record,
            title: plan.title,
          }),
      });
    } catch (err) {
      showToast(`移出全局失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={`预览移出全局 · ${items.length} 项`}
      subtitle="未备份项会先自动备份进本机技能库，仅清理全局层，不动其他项目。"
      footerLeft="操作前自动备份，撤销前会先让你确认"
      footerRight={
        <>
          <Button onClick={onClose}>取消</Button>
          <Button
            variant="primary"
            disabled={submitting || !planReady}
            onClick={() => void handleConfirm()}
          >
            确认移出 {items.length} 项
          </Button>
        </>
      }
    >
      {hasShared ? (
        <NoticeRow tone="warn">
          包含位于 <code>~/.agents/skills/</code> 的技能，此目录由{" "}
          <strong>Codex 与 Antigravity 共享</strong>，移出后两个工具都将不再全局加载。
        </NoticeRow>
      ) : null}

      {planQuery.isError ? (
        <NoticeRow tone="danger">
          无法生成移出预览：
          {planQuery.error instanceof Error ? planQuery.error.message : String(planQuery.error)}
        </NoticeRow>
      ) : null}

      {(plan?.notes ?? []).map((n) => (
        <NoticeRow
          key={`${n.tone}:${n.text}`}
          tone={n.tone === "danger" ? "danger" : n.tone === "warning" ? "warn" : "info"}
        >
          {n.text}
        </NoticeRow>
      ))}

      <div className="flex items-center gap-4 text-[12px] text-tx-2">
        <label className="inline-flex cursor-pointer items-center gap-1.5">
          <input
            type="radio"
            name="rm-scope"
            checked={scopeMode === "single"}
            onChange={() => setScopeMode("single")}
          />
          <span>仅移出当前查看工具</span>
        </label>
        <label className="inline-flex cursor-pointer items-center gap-1.5">
          <input
            type="radio"
            name="rm-scope"
            checked={scopeMode === "all"}
            onChange={() => setScopeMode("all")}
          />
          <span>从全部受支持工具全局层一并移出</span>
        </label>
      </div>

      <CardBox>
        <strong className="text-[12.5px] text-tx-1">
          {planQuery.isLoading || planQuery.isFetching
            ? "正在计算真实文件变更…"
            : `变更明细（${plan?.changes.length ?? 0} 处文件变更）`}
        </strong>
        {plan && plan.changes.length === 0 ? (
          <div className="text-[12px] text-tx-3">没有可执行的全局移除变更。</div>
        ) : (
          (plan?.changes ?? []).map((c) => {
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
    </ModalDialog>
  );
}

/* ==================== 4. 绑定来源与新增本地来源 ==================== */
export function BindSourceModal({
  asset,
  assetKind,
  onClose,
}: {
  asset: string;
  assetKind: AssetKind;
  onClose: () => void;
}) {
  const client = useQueryClient();
  const showToast = useToast((s) => s.show);
  const sourcesQuery = useLocalSources(true);

  const [source, setSource] = useState("local:luyao-skills");
  const [addingLocal, setAddingLocal] = useState(false);
  const [newName, setNewName] = useState("");
  const [newDir, setNewDir] = useState("");
  const [saving, setSaving] = useState(false);

  const handleSave = async () => {
    if (!source.trim()) return;
    setSaving(true);
    try {
      await kernel.bindAssetSource(asset, assetKind, source.trim());
      await invalidateAfterWrite(client, { kind: "adopt" });
      onClose();
      showToast(`✓ 已绑定来源 ${source.trim()}`);
    } catch (err) {
      showToast(`绑定来源失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSaving(false);
    }
  };

  const handleAddLocal = async () => {
    if (!newName.trim() || !newDir.trim()) return;
    try {
      const created = await kernel.addLocalSource(newName.trim(), newDir.trim());
      await sourcesQuery.refetch();
      setSource(`local:${created.name}`);
      setAddingLocal(false);
      setNewName("");
      setNewDir("");
      showToast(`✓ 已添加本地来源 local:${created.name}`);
    } catch (err) {
      showToast(`添加本地来源失败：${err instanceof Error ? err.message : String(err)}`);
    }
  };

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      compact
      title={`为 ${asset} 绑定来源`}
      subtitle="绑定本地目录或 GitHub 仓库后，即可将它加入任意项目清单。"
      footerLeft="仅更新本机技能库记录"
      footerRight={
        <>
          <Button onClick={onClose}>取消</Button>
          <Button
            variant="primary"
            disabled={saving || !source.trim()}
            onClick={() => void handleSave()}
          >
            保存
          </Button>
        </>
      }
    >
      <CardBox>
        <label className="flex flex-col gap-[5px]">
          <span className="text-[12.5px] font-medium text-tx-1">来源地址</span>
          <input
            type="text"
            value={source}
            onChange={(e) => setSource(e.target.value)}
            placeholder="例如 local:luyao-skills 或 github:owner/repo"
            className="rounded-sm border border-line-2 bg-raised px-2.5 py-1 text-left font-mono text-[12px] text-tx-1 shadow-1"
          />
        </label>

        {(sourcesQuery.data?.length ?? 0) > 0 ? (
          <div className="flex flex-wrap gap-1.5">
            {sourcesQuery.data?.map((s) => (
              <Button
                key={s.name}
                size="sm"
                variant={source === `local:${s.name}` ? "activeIcon" : "default"}
                onClick={() => setSource(`local:${s.name}`)}
              >
                local:{s.name}
              </Button>
            ))}
          </div>
        ) : null}

        <div className="border-t border-line pt-2">
          {!addingLocal ? (
            <Button size="sm" variant="quiet" onClick={() => setAddingLocal(true)}>
              + 新增本地目录来源
            </Button>
          ) : (
            <div className="flex flex-col gap-2">
              <div className="flex gap-2">
                <input
                  type="text"
                  value={newName}
                  onChange={(e) => setNewName(e.target.value)}
                  placeholder="名称（如 my-skills）"
                  className="w-32 rounded-sm border border-line-2 bg-raised px-2 py-1 text-[12px] text-tx-1"
                />
                <input
                  type="text"
                  value={newDir}
                  onChange={(e) => setNewDir(e.target.value)}
                  placeholder="本地绝对路径（如 ~/code/my-skills）"
                  className="flex-1 rounded-sm border border-line-2 bg-raised px-2 py-1 font-mono text-[12px] text-tx-1"
                />
              </div>
              <div className="flex gap-1.5">
                <Button size="sm" onClick={() => void handleAddLocal()}>
                  添加来源
                </Button>
                <Button size="sm" variant="quiet" onClick={() => setAddingLocal(false)}>
                  取消
                </Button>
              </div>
            </div>
          )}
        </div>
      </CardBox>
    </ModalDialog>
  );
}

/* ==================== 5. 切换协作方式 ==================== */
export function ModeSwitchModal({
  projectRoot,
  projectName,
  currentMode,
  onClose,
}: {
  projectRoot: string;
  projectName: string;
  currentMode: SyncMode;
  onClose: () => void;
}) {
  const client = useQueryClient();
  const showToast = useToast((s) => s.show);
  const openModal = useModals((s) => s.openModal);
  const [submitting, setSubmitting] = useState(false);

  const nextMode: SyncMode = currentMode === "link" ? "vendor" : "link";

  const handleConfirm = async () => {
    setSubmitting(true);
    try {
      const plan = await kernel.planSync(projectRoot, [{ op: "setMode", mode: nextMode }]);
      const applied = await kernel.applyPlan(plan);
      await invalidateAfterWrite(client, { project: projectRoot, kind: "sync" });
      onClose();
      showToast("✓ 已切换协作方式", {
        actionLabel: "预览撤销",
        onAction: () =>
          openModal({
            kind: "rollback-preview",
            recordId: applied.record,
            title: plan.title,
          }),
      });
    } catch (err) {
      showToast(`切换失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      compact
      title={`切换协作方式 · ${projectName}`}
      subtitle="切换会同步调整项目技能目录与 .gitignore。"
      footerLeft="操作前自动备份，撤销前会先让你确认"
      footerRight={
        <>
          <Button onClick={onClose}>取消</Button>
          <Button variant="primary" disabled={submitting} onClick={() => void handleConfirm()}>
            确认切换
          </Button>
        </>
      }
    >
      <CardBox>
        <div className="text-[12.5px] text-tx-1">
          将切换为：
          <strong>
            {nextMode === "link"
              ? "链接本机库（技能不进 Git，队友用方寸同步）"
              : "拷入项目仓库（技能进 Git，免装方寸可用）"}
          </strong>
        </div>
        <FileChangeLine op="mod" path="fangcun.toml" detail="更新同步方式" />
        <FileChangeLine op="mod" path=".gitignore" detail="同步调整忽略项" />
      </CardBox>
    </ModalDialog>
  );
}

/* ==================== 6. 移除项目内资产 ==================== */
export function RemoveItemModal({
  projectRoot,
  projectName,
  assetKind,
  assetName,
  files,
  onClose,
}: {
  projectRoot: string;
  projectName: string;
  assetKind: AssetKind;
  assetName: string;
  files: string[];
  onClose: () => void;
}) {
  const client = useQueryClient();
  const showToast = useToast((s) => s.show);
  const openModal = useModals((s) => s.openModal);
  const [submitting, setSubmitting] = useState(false);

  const handleConfirm = async () => {
    setSubmitting(true);
    try {
      const plan = await kernel.planSync(projectRoot, [
        { op: "remove", kind: assetKind, name: assetName },
      ]);
      const applied = await kernel.applyPlan(plan);
      await invalidateAfterWrite(client, { project: projectRoot, kind: "sync" });
      onClose();
      showToast(`✓ 已移除 ${assetName}`, {
        actionLabel: "预览撤销",
        onAction: () =>
          openModal({
            kind: "rollback-preview",
            recordId: applied.record,
            title: plan.title,
          }),
      });
    } catch (err) {
      showToast(`移除失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      compact
      title={`从 ${projectName} 移除 ${assetName}`}
      subtitle="会清理本项目中的对应声明与受管配置，本机技能库正本保留。"
      footerLeft="操作前自动备份，撤销前会先让你确认"
      footerRight={
        <>
          <Button onClick={onClose}>取消</Button>
          <Button variant="danger" disabled={submitting} onClick={() => void handleConfirm()}>
            确认移除
          </Button>
        </>
      }
    >
      <CardBox>
        {files.map((f) => (
          <FileChangeLine key={f} op="del" opLabel="清理" path={f} />
        ))}
      </CardBox>
    </ModalDialog>
  );
}

/* ==================== 7. 移出项目管理列表 ==================== */
export function UnregisterModal({
  projectRoot,
  projectName,
  projectPathDisplay,
  onClose,
}: {
  projectRoot: string;
  projectName: string;
  projectPathDisplay: string;
  onClose: () => void;
}) {
  const navigate = useNavigate();
  const client = useQueryClient();
  const projects = (useProjects().data ?? []).filter((p) => p.registered && p.id !== projectRoot);
  const clearDraft = useDrafts((s) => s.clearProject);
  const showToast = useToast((s) => s.show);
  const [submitting, setSubmitting] = useState(false);

  const handleConfirm = async () => {
    setSubmitting(true);
    try {
      const plan = await kernel.planUnregisterProject(projectRoot);
      await kernel.applyPlan(plan);
      clearDraft(projectRoot);
      await invalidateAfterWrite(client, { project: projectRoot, kind: "register" });
      onClose();
      navigate(projects[0] ? projectPath(projects[0].id) : WELCOME_PATH);
      showToast(`✓ 已将 ${projectName} 移出管理列表`);
    } catch (err) {
      showToast(`移出失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      compact
      title={`将 ${projectName} 移出管理列表`}
      subtitle="移出后方寸将不再自动扫描或管理此项目，也不会删除你的代码或已有配置；随时可重新接入。"
      footerLeft="不会删除任何代码文件"
      footerRight={
        <>
          <Button onClick={onClose}>取消</Button>
          <Button variant="danger" disabled={submitting} onClick={() => void handleConfirm()}>
            确认移出
          </Button>
        </>
      }
    >
      <CardBox className="text-[12.5px] text-tx-2">
        <div>
          项目目录：<code className="font-mono text-tx-1">{projectPathDisplay}</code>
        </div>
        <div>现有工具配置保持原样，所有 Agent 照常运行。</div>
      </CardBox>
    </ModalDialog>
  );
}

/* ==================== 8. 回滚预览弹层（全量文件清单 + 钥匙串不对称声明） ==================== */
export function RollbackPreviewModal({
  recordId,
  title,
  hasKeychain,
  onClose,
}: {
  recordId: string;
  title: string;
  hasKeychain?: boolean;
  onClose: () => void;
}) {
  const client = useQueryClient();
  const showToast = useToast((s) => s.show);
  const [submitting, setSubmitting] = useState(false);

  const planQuery = useQuery({
    queryKey: keys.rollbackRecordPlan(recordId),
    queryFn: () => kernel.planRollbackRecord(recordId),
  });
  const plan = planQuery.data;
  const showKeychainNotice = Boolean(hasKeychain || plan?.writesKeychain);

  const handleConfirm = async () => {
    if (!plan || plan.blocked) return;
    setSubmitting(true);
    try {
      await kernel.applyPlan(plan);
      await invalidateAfterWrite(client, { kind: "rollback" });
      onClose();
      showToast("✓ 已回滚，磁盘文件已恢复原状");
    } catch (err) {
      showToast(`回滚失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      compact
      title={plan?.title ?? `预览回滚 · ${title}`}
      subtitle={`将恢复「${title}」修改过的全部文件。`}
      footerLeft="回滚本身也会留一份快照，可再次撤销"
      footerRight={
        <>
          <Button onClick={onClose}>取消</Button>
          <Button
            variant="primary"
            disabled={!plan || plan.blocked || submitting}
            onClick={() => void handleConfirm()}
          >
            确认回滚
          </Button>
        </>
      }
    >
      {showKeychainNotice ? (
        <NoticeRow tone="warn">
          回滚仅恢复磁盘文件，<strong>不会自动删除</strong>已存入 macOS 钥匙串的密钥条目。
        </NoticeRow>
      ) : null}

      {(plan?.notes ?? []).map((n) => (
        <NoticeRow key={`${n.tone}:${n.text}`} tone={n.tone === "danger" ? "danger" : "warn"}>
          {n.text}
        </NoticeRow>
      ))}

      <CardBox>
        <strong className="text-[12.5px] text-tx-1">
          {planQuery.isLoading ? "正在计算还原明细…" : `将还原 ${plan?.changes.length ?? 0} 个文件`}
        </strong>
        {(plan?.changes ?? []).map((c) => (
          <FileChangeLine
            key={`${c.op}:${c.path}:${c.detail}`}
            op="mod"
            opLabel="还原"
            path={c.path}
            detail={c.detail}
          />
        ))}
      </CardBox>
    </ModalDialog>
  );
}

/* ==================== 9. 调整项目常驻预算（进入项目级待写入草稿） ==================== */
export function BudgetModal({
  projectRoot,
  projectName,
  currentBudget,
  onClose,
}: {
  projectRoot: string;
  projectName: string;
  currentBudget: number;
  onClose: () => void;
}) {
  const setBudget = useDrafts((s) => s.setBudget);
  const [val, setVal] = useState<string>(String(currentBudget));

  const handleConfirm = () => {
    const parsed = Math.max(2000, Number.parseInt(val, 10) || 20000);
    setBudget(projectRoot, parsed, currentBudget);
    onClose();
  };

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      compact
      title={`调整 ${projectName} 常驻预算`}
      subtitle="只更新项目的常驻 token 参考上限，不增删任何技能。"
      footerLeft="加入待写入列表，可与其他改动一次提交"
      footerRight={
        <>
          <Button onClick={onClose}>取消</Button>
          <Button variant="primary" onClick={handleConfirm}>
            确定
          </Button>
        </>
      }
    >
      <CardBox>
        <label className="flex items-center gap-2.5">
          <span>预算上限：</span>
          <input
            type="number"
            min={2000}
            step={1000}
            value={val}
            onChange={(e) => setVal(e.target.value)}
            className="w-[110px] rounded-sm border border-line-2 bg-raised px-2 py-1 font-mono text-[12px] text-tx-1 shadow-1"
          />
          <span className="text-tx-3">tokens</span>
        </label>
        <div className="flex gap-1.5">
          <Button size="sm" onClick={() => setVal("12000")}>
            12k
          </Button>
          <Button size="sm" onClick={() => setVal("20000")}>
            20k（默认）
          </Button>
          <Button size="sm" onClick={() => setVal("30000")}>
            30k
          </Button>
        </div>
      </CardBox>
    </ModalDialog>
  );
}

/* ==================== 10. 升格核对确认弹层（含项目外路径/警告/意外额外变更） ==================== */
export function ConfirmDraftModal({
  projectRoot,
  projectName,
  plan,
  warnings,
  edits,
  appliedSnapshot,
  onClose,
}: {
  projectRoot: string;
  projectName: string;
  plan: ChangePlanExt;
  warnings: string[];
  edits: ManifestEditExt[];
  appliedSnapshot?: AppliedDraftSnapshot;
  onClose: () => void;
}) {
  const client = useQueryClient();
  const clearAppliedEdits = useDrafts((s) => s.clearAppliedEdits);
  const markStale = useDrafts((s) => s.markStale);
  const showToast = useToast((s) => s.show);
  const openModal = useModals((s) => s.openModal);
  const [activePlan, setActivePlan] = useState<ChangePlanExt>(plan);
  const [staleError, setStaleError] = useState(false);
  const [recomputing, setRecomputing] = useState(false);
  const [submitting, setSubmitting] = useState(false);

  const handleRecompute = async () => {
    setRecomputing(true);
    try {
      const next = await kernel.planSync(projectRoot, edits);
      setActivePlan(next);
      setStaleError(false);
      if (appliedSnapshot) markStale(projectRoot, false);
      showToast("✓ 已按最新配置文件重算，请核对后写入");
    } catch (err) {
      showToast(`重新计算失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setRecomputing(false);
    }
  };

  const handleConfirm = async () => {
    if (staleError || activePlan.blocked || activePlan.changes.length === 0) return;
    setSubmitting(true);
    try {
      const applied = await kernel.applyPlan(activePlan);
      if (appliedSnapshot) {
        clearAppliedEdits(projectRoot, appliedSnapshot);
      }
      await invalidateAfterWrite(client, { project: projectRoot, kind: "sync" });
      onClose();
      showToast(
        `✓ 已写入 ${activePlan.changes.length} 处文件变更 · 快照 #${applied.snapshots[0] ?? applied.record}`,
        {
          actionLabel: "预览撤销",
          onAction: () =>
            openModal({
              kind: "rollback-preview",
              recordId: applied.record,
              title: activePlan.title,
              hasKeychain: Boolean(activePlan.writesKeychain),
            }),
        },
      );
    } catch (err) {
      if (err instanceof IpcError && (err.code === "stale-plan" || err.code === "plan-not-found")) {
        setStaleError(true);
        if (appliedSnapshot) markStale(projectRoot, true);
      } else {
        showToast(`写入失败：${err instanceof Error ? err.message : String(err)}`);
      }
    } finally {
      setSubmitting(false);
    }
  };

  const mergedWarnings = [
    ...warnings,
    ...activePlan.notes
      .filter((n) => (n.tone === "warning" || n.tone === "danger") && !warnings.includes(n.text))
      .map((n) => n.text),
  ];

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={`核对变更并写入 · ${projectName}`}
      subtitle="本次修改涉及项目目录外的配置或需留意的变更，请确认以下明细后再写入。"
      footerLeft="操作前自动备份，撤销前会先让你确认"
      footerRight={
        <>
          <Button onClick={onClose}>取消</Button>
          <Button
            variant="primary"
            disabled={
              submitting ||
              recomputing ||
              staleError ||
              activePlan.blocked ||
              activePlan.changes.length === 0
            }
            onClick={() => void handleConfirm()}
          >
            确认写入
          </Button>
        </>
      }
    >
      {staleError ? (
        <NoticeRow
          tone="danger"
          action={
            <Button size="sm" disabled={recomputing} onClick={() => void handleRecompute()}>
              {recomputing ? "重算中…" : "按最新配置重算"}
            </Button>
          }
        >
          配置文件在预览后发生变动或当前计划已失效，请重新计算后再写入。
        </NoticeRow>
      ) : null}

      {mergedWarnings.length > 0 ? (
        <NoticeRow tone="warn">
          {mergedWarnings.map((w) => (
            <div key={w}>{w}</div>
          ))}
        </NoticeRow>
      ) : null}

      <CardBox>
        <strong className="text-[12.5px] text-tx-1">
          会写入 {activePlan.changes.length} 处文件
        </strong>
        {activePlan.changes.map((c) => {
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
        })}
      </CardBox>
    </ModalDialog>
  );
}
