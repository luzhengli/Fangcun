import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { NoticeRow } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { CardBox } from "@/components/ui/Card";
import { EmptyState } from "@/components/ui/EmptyState";
import { InfoPopover } from "@/components/ui/InfoPopover";
import { QueryState } from "@/components/ui/QueryState";
import { kernel } from "@/ipc/commands";
import { invalidateAfterWrite, useManifestView, useReadOnlyReason, useTools } from "@/ipc/queries";
import type { EffectiveContextExt, ToolId } from "@/ipc/types";
import { copyAndReport } from "@/lib/copy";
import { agentDisplayName, errorText, fmtK } from "@/lib/format";
import { getDraftChangeCount, type ProjectDraft } from "@/state/drafts";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { READ_ONLY_REASON } from "./itemModel";

export interface ManifestTabProps {
  projectRoot: string;
  context: EffectiveContextExt;
  draft: ProjectDraft | undefined;
  readOnly: boolean;
  onBackToContext: () => void;
}

/** 项目清单视图：带清晰返回路径、结构化编辑（协作方式/目标工具/预算/移出管理）与只读源码预览。 */
export function ManifestTab({
  projectRoot,
  context,
  draft,
  readOnly,
  onBackToContext,
}: ManifestTabProps) {
  const manifestQuery = useManifestView(projectRoot, true);
  const tools = useTools().data ?? [];
  const openModal = useModals((s) => s.openModal);
  const showError = useToast((s) => s.showError);
  const client = useQueryClient();
  const readOnlyReason = useReadOnlyReason(READ_ONLY_REASON);
  const [editingTargets, setEditingTargets] = useState(false);
  const [selectedTargets, setSelectedTargets] = useState<ToolId[]>(context.targets);
  const [savingTargets, setSavingTargets] = useState(false);

  const draftCount = getDraftChangeCount(draft);
  const mode = context.mode ?? "link";
  const modeLabel =
    mode === "link"
      ? "本机软链（技能不进 Git，队友用方寸同步）"
      : "拷入仓库（技能进 Git，免装方寸可用）";

  const fullTools = tools.filter((t) => t.support === "full");
  const primaryName = manifestQuery.data?.files[0]?.name ?? "fangcun.toml";

  const handleSaveTargets = async () => {
    if (readOnly || selectedTargets.length === 0) return;
    setSavingTargets(true);
    try {
      const plan = await kernel.planSync(projectRoot, [
        { op: "setTargets", targets: selectedTargets },
      ]);
      openModal({
        kind: "confirm-draft",
        projectRoot,
        projectName: context.projectName,
        plan,
        warnings: plan.notes.map((n) => n.text),
        edits: [{ op: "setTargets", targets: selectedTargets }],
      });
      setEditingTargets(false);
    } catch (err) {
      showError(`计算目标工具的改动失败：${errorText(err)}`);
    } finally {
      setSavingTargets(false);
    }
  };

  return (
    <div className="flex flex-col gap-3.5">
      <div className="flex items-center justify-between gap-2 text-[12px] text-tx-3">
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={onBackToContext}
            className="border-0 bg-transparent p-0 text-[12px] font-medium text-accent hover:text-tx-1"
          >
            {context.projectName}
          </button>
          <span>/</span>
          <span className="font-medium text-tx-1">清单文件</span>
        </div>
        <Button variant="quiet" size="sm" onClick={onBackToContext}>
          返回上下文视图
        </Button>
      </div>

      {draftCount > 0 ? (
        <NoticeRow tone="warn">
          当前有 <strong>{draftCount} 项待写入改动</strong>，返回上下文视图写入后再提交清单。
        </NoticeRow>
      ) : null}

      <CardBox>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <strong className="text-[13px] font-semibold text-tx-1">项目清单设置</strong>
          <Button
            size="sm"
            onClick={() => {
              const path = `${context.projectPath}/${primaryName}`;
              void copyAndReport(path, `✓ 已复制清单路径：${path}`);
            }}
          >
            复制清单路径
          </Button>
        </div>

        <div className="grid grid-cols-[96px_1fr] gap-x-3 gap-y-2.5 text-[12.5px]">
          <span className="flex items-center gap-1 text-tx-3">
            <span>同步方式</span>
            <InfoPopover label="了解同步方式区别">
              <div>
                <strong>本机软链</strong>
                ：技能文件不进 Git，节省仓库体积，队友装方寸即可还原（清单与锁仍随 Git 提交）。
              </div>
              <div>
                <strong>拷入仓库</strong>
                ：实体文件随 Git 提交，队友与云端环境无需装方寸也能直接用。
              </div>
            </InfoPopover>
          </span>
          <span className="flex flex-wrap items-center gap-2 text-tx-1">
            <span>{modeLabel}</span>
            <Button
              size="sm"
              disabled={readOnly}
              title={readOnly ? readOnlyReason : undefined}
              onClick={() =>
                openModal({
                  kind: "mode-switch",
                  projectRoot,
                  projectName: context.projectName,
                  currentMode: mode,
                })
              }
            >
              切换
            </Button>
          </span>

          <span className="text-tx-3">目标工具</span>
          <div className="flex flex-col gap-2 text-tx-1">
            {!editingTargets ? (
              <div className="flex flex-wrap items-center gap-2">
                <span>
                  {context.targets.length > 0
                    ? context.targets.map(agentDisplayName).join("、")
                    : "默认全部受支持工具"}
                </span>
                <Button
                  size="sm"
                  disabled={readOnly}
                  title={readOnly ? readOnlyReason : undefined}
                  onClick={() => {
                    setSelectedTargets(context.targets);
                    setEditingTargets(true);
                  }}
                >
                  调整
                </Button>
              </div>
            ) : (
              <div className="flex flex-col gap-2">
                <div className="flex flex-wrap gap-3">
                  {fullTools.map((t) => {
                    const checked = selectedTargets.includes(t.id);
                    return (
                      <label
                        key={t.id}
                        className="inline-flex cursor-pointer items-center gap-1.5 text-[12.5px]"
                      >
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={(e) => {
                            if (e.target.checked) {
                              setSelectedTargets((prev) => [...prev, t.id]);
                            } else {
                              setSelectedTargets((prev) => prev.filter((x) => x !== t.id));
                            }
                          }}
                        />
                        <span>{t.name}</span>
                      </label>
                    );
                  })}
                </div>
                <div className="flex items-center gap-2">
                  <Button
                    size="sm"
                    variant="primary"
                    disabled={selectedTargets.length === 0 || savingTargets}
                    onClick={() => void handleSaveTargets()}
                  >
                    预览变更
                  </Button>
                  <Button size="sm" variant="quiet" onClick={() => setEditingTargets(false)}>
                    取消
                  </Button>
                </div>
              </div>
            )}
          </div>

          <span className="text-tx-3">常驻预算</span>
          <span className="flex items-center gap-2 text-tx-1">
            <span>{fmtK(draft?.budget ?? context.budget.limit)} tokens</span>
            <Button
              size="sm"
              disabled={readOnly}
              title={readOnly ? readOnlyReason : undefined}
              onClick={() =>
                openModal({
                  kind: "budget",
                  projectRoot,
                  projectName: context.projectName,
                  currentBudget: draft?.budget ?? context.budget.limit,
                })
              }
            >
              调整
            </Button>
          </span>

          <span className="text-tx-3">项目管理</span>
          <span>
            <Button
              size="sm"
              variant="danger"
              disabled={readOnly}
              title={readOnly ? readOnlyReason : undefined}
              onClick={() =>
                openModal({
                  kind: "unregister",
                  projectRoot,
                  projectName: context.projectName,
                  projectPath: context.projectPath,
                })
              }
            >
              移出管理列表
            </Button>
          </span>
        </div>
      </CardBox>

      <div>
        <div className="flex items-center justify-between pt-2 pb-1.5 text-[11.5px] font-semibold text-tx-3">
          <span>fangcun.toml（只读预览）</span>
          <span className="text-[11px] font-medium">纯文本声明，提交进 Git</span>
        </div>
        <QueryState
          query={manifestQuery}
          loadingText="正在读取项目清单…"
          errorTitle="读取项目清单失败"
          isEmpty={(view) => !view?.files[0]?.exists || view.files[0].lines.length === 0}
          empty={
            <EmptyState
              title="当前项目尚未生成 fangcun.toml"
              action={{
                label: "立即接入生成清单",
                disabled: readOnly,
                title: readOnly ? readOnlyReason : undefined,
                onClick: () => {
                  void invalidateAfterWrite(client, { project: projectRoot, kind: "register" });
                  openModal({
                    kind: "onboard",
                    projectRoot,
                    projectName: context.projectName,
                    projectPath: context.projectPath,
                  });
                },
              }}
            />
          }
        >
          {(view) => (
            <pre className="m-0 overflow-x-auto rounded-md border border-line bg-code px-3.5 py-3 font-mono text-[12px] leading-[1.6] text-tx-1">
              {view?.files[0]?.lines.join("\n")}
            </pre>
          )}
        </QueryState>
      </div>
    </div>
  );
}
