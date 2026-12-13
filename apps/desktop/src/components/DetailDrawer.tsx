import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { CopyIcon } from "@/components/Icons";
import { Pill } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { CardBox, ChoiceCard } from "@/components/ui/Card";
import { cn } from "@/components/ui/cn";
import { ModalDialog } from "@/components/ui/Dialog";
import { Sheet } from "@/components/ui/Sheet";
import { kernel } from "@/ipc/commands";
import {
  invalidateAfterWrite,
  useEffectiveContext,
  useObservedInspection,
  useReadOnly,
} from "@/ipc/queries";
import { copyText, fmtK } from "@/lib/format";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";

function scopeLabel(scope: string): string {
  if (scope === "global") return "全局";
  if (scope === "personal") return "个人";
  return "本项目";
}

function kindLabel(kind: string): string {
  if (kind === "mcp") return "MCP";
  if (kind === "instruction") return "规则/指令";
  return "Skill";
}

/** 440px 按需滑出详情抽屉（覆盖层级链、相对路径、只读脱敏观察项、等效 CLI 命令）。 */
export function DetailDrawer() {
  const drawer = useModals((s) => s.drawer);
  const closeDrawer = useModals((s) => s.closeDrawer);
  const openModal = useModals((s) => s.openModal);
  const readOnly = useReadOnly();
  const showToast = useToast((s) => s.show);
  const client = useQueryClient();

  const [policyDialogOpen, setPolicyDialogOpen] = useState(false);
  const [policyPick, setPolicyPick] = useState<"pin" | "track">("pin");
  const [savingPolicy, setSavingPolicy] = useState(false);

  const itemContextQuery = useEffectiveContext(
    drawer?.kind === "item" ? drawer.projectRoot : undefined,
    drawer?.kind === "item" ? drawer.tool : "claude-code",
  );
  const inspectedQuery = useObservedInspection(
    drawer?.kind === "observed" ? drawer.location : undefined,
    drawer?.kind === "observed" ? drawer.projectRoot : undefined,
  );

  if (!drawer) return null;

  if (drawer.kind === "observed") {
    const inspected = inspectedQuery.data;
    return (
      <Sheet
        open
        onOpenChange={(open) => {
          if (!open) closeDrawer();
        }}
        eyebrow={<Pill>{drawer.obsKind} · 只读查看</Pill>}
        title={drawer.name}
      >
        <CardBox>
          <strong className="text-[12.5px] text-tx-1">所在路径</strong>
          <code className="break-all font-mono text-[11.5px] text-tx-2">{drawer.location}</code>
        </CardBox>

        <CardBox>
          <div className="flex items-center justify-between gap-2">
            <strong className="text-[12.5px] text-tx-1">内容预览（只读）</strong>
            {inspected && inspected.redactedCount > 0 ? (
              <Pill variant="ok">已自动脱敏 {inspected.redactedCount} 处</Pill>
            ) : null}
          </div>
          {inspectedQuery.isLoading ? (
            <div className="text-[12px] text-tx-3">正在安全读取脱敏预览…</div>
          ) : inspectedQuery.isError ? (
            <div className="text-[12px] text-danger">
              读取失败：
              {inspectedQuery.error instanceof Error
                ? inspectedQuery.error.message
                : "不可读取该路径"}
            </div>
          ) : (
            <>
              <pre className="m-0 overflow-x-auto rounded-md border border-line bg-code px-3 py-2.5 font-mono text-[11.5px] leading-[1.6] text-tx-1">
                {inspected?.content ?? drawer.note ?? "（空文件）"}
              </pre>
              {inspected?.truncated ? (
                <div className="text-[11.5px] text-tx-3">
                  内容超过 64 KB 预览上限，尾部已截断显示。
                </div>
              ) : null}
            </>
          )}
        </CardBox>
      </Sheet>
    );
  }

  const item = itemContextQuery.data?.items.find((i) => i.id === drawer.itemId);
  if (!item) return null;

  const cliCmd = `fangcun why ${item.name.split(" ")[0] ?? item.name}`;
  const canEditPolicy = item.scope === "project" && item.kind === "skill" && !readOnly;

  const handleSavePolicy = async () => {
    setSavingPolicy(true);
    try {
      const policy =
        policyPick === "pin"
          ? ({ policy: "pin", value: item.version ?? "latest" } as const)
          : ({ policy: "track", value: "main" } as const);
      const plan = await kernel.planSync(drawer.projectRoot, [
        { op: "setVersion", kind: item.kind, name: item.name, policy },
      ]);
      const applied = await kernel.applyPlan(plan);
      await invalidateAfterWrite(client, { project: drawer.projectRoot, kind: "sync" });
      setPolicyDialogOpen(false);
      showToast(`✓ 已保存 ${item.name} 版本策略`, {
        actionLabel: "预览撤销",
        onAction: () =>
          openModal({
            kind: "rollback-preview",
            recordId: applied.record,
            title: plan.title,
          }),
      });
    } catch (err) {
      showToast(`保存版本策略失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSavingPolicy(false);
    }
  };

  return (
    <>
      <Sheet
        open
        onOpenChange={(open) => {
          if (!open) closeDrawer();
        }}
        eyebrow={
          <>
            <Pill
              variant={
                item.scope === "global"
                  ? "global"
                  : item.scope === "personal"
                    ? "personal"
                    : "project"
              }
            >
              {scopeLabel(item.scope)}
            </Pill>
            <Pill>{kindLabel(item.kind)}</Pill>
          </>
        }
        title={item.name}
      >
        <CardBox>
          <strong className="text-[12.5px] text-tx-1">生效层级</strong>
          <div className="flex flex-col gap-[5px]">
            {item.declared.map((layer) => (
              <div
                key={`${layer.scope}-${layer.location ?? "none"}-${layer.effective ? "1" : "0"}`}
                className={cn(
                  "flex items-center gap-2.5 rounded-sm border px-2.5 py-1.5 text-[12px]",
                  layer.effective
                    ? "border-accent bg-accent-weak font-semibold text-tx-1"
                    : "border-line bg-raised text-tx-2 line-through opacity-60",
                )}
              >
                <span className="min-w-[54px] shrink-0 text-tx-3">{scopeLabel(layer.scope)}</span>
                <span className="min-w-0 break-words">
                  {layer.location ?? (layer.effective ? "当前生效" : "未声明")}
                </span>
              </div>
            ))}
          </div>
        </CardBox>

        <CardBox>
          <strong className="text-[12.5px] text-tx-1">基本信息</strong>
          <div className="grid grid-cols-[88px_1fr] gap-x-3 gap-y-[7px] text-[12.5px]">
            <span className="text-tx-3">来源</span>
            <span className="break-words font-mono text-[12px] text-tx-1">
              {item.source ?? "外部手动安装"}
            </span>

            <span className="text-tx-3">常驻估算</span>
            <span className="text-tx-1">
              {item.kind === "mcp"
                ? "大小未知"
                : item.manualOnly
                  ? "0.0k tokens（仅手动触发）"
                  : `${fmtK(item.resident ?? 0)} tokens`}
            </span>

            {item.command ? (
              <>
                <span className="text-tx-3">启动命令</span>
                <span className="break-all font-mono text-[11.5px] text-tx-1">{item.command}</span>
              </>
            ) : null}

            {item.secrets.length > 0 ? (
              <>
                <span className="text-tx-3">密钥引用</span>
                <span className="flex flex-col gap-0.5 font-mono text-[11.5px] text-tx-1">
                  {item.secrets.map((sec) => (
                    <span key={sec}>{sec}</span>
                  ))}
                </span>
              </>
            ) : null}

            {item.toolUsage && item.toolUsage.length > 0 ? (
              <>
                <span className="text-tx-3">近 30 天使用</span>
                <span className="text-tx-1">
                  {item.toolUsage.map((u) => `${u.toolName} ${u.triggers} 次`).join(" · ")}
                </span>
              </>
            ) : null}
          </div>

          {canEditPolicy ? (
            <div className="pt-1">
              <Button
                size="sm"
                onClick={() => {
                  setPolicyPick("pin");
                  setPolicyDialogOpen(true);
                }}
              >
                切换固定 / 跟随策略
              </Button>
            </div>
          ) : null}
        </CardBox>

        <CardBox>
          <strong className="text-[12.5px] text-tx-1">涉及文件</strong>
          {(item.files.length > 0 ? item.files : [item.location]).map((file) => (
            <code key={file} className="break-all font-mono text-[11.5px] text-tx-2">
              {file}
            </code>
          ))}
        </CardBox>

        <div className="flex items-center justify-between px-0.5 py-1">
          <span className="text-[12px] text-tx-3">命令行查看</span>
          <Button
            size="sm"
            onClick={async () => {
              await copyText(cliCmd);
              showToast(`✓ 已复制：${cliCmd}`);
            }}
          >
            <CopyIcon />
            <span>复制命令</span>
          </Button>
        </div>
      </Sheet>

      <ModalDialog
        open={policyDialogOpen}
        onOpenChange={setPolicyDialogOpen}
        compact
        title={`版本策略 · ${item.name}`}
        subtitle="切为跟随分支会检查上游新提交，若包含可执行脚本将先让你审阅代码。"
        footerLeft="操作前自动备份，撤销前会先让你确认"
        footerRight={
          <>
            <Button onClick={() => setPolicyDialogOpen(false)}>取消</Button>
            <Button
              variant="primary"
              disabled={savingPolicy}
              onClick={() => void handleSavePolicy()}
            >
              保存策略
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-[7px]">
          <ChoiceCard
            radioName="policy-pick"
            selected={policyPick === "pin"}
            onClick={() => setPolicyPick("pin")}
          >
            <div>
              <div className="text-[13px] font-semibold text-tx-1">
                固定当前版本（{item.version ?? "当前"}）
              </div>
              <div className="mt-0.5 text-[12px] text-tx-2">锁定版本，适合稳定项目。</div>
            </div>
          </ChoiceCard>

          <ChoiceCard
            radioName="policy-pick"
            selected={policyPick === "track"}
            onClick={() => setPolicyPick("track")}
          >
            <div>
              <div className="text-[13px] font-semibold text-tx-1">跟随 main 分支</div>
              <div className="mt-0.5 text-[12px] text-tx-2">
                上游更新时在收件箱提醒，确认后升级。
              </div>
            </div>
          </ChoiceCard>
        </div>
      </ModalDialog>
    </>
  );
}
