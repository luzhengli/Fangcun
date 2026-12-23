import { useState } from "react";
import { CopyIcon } from "@/components/Icons";
import { Pill, StatusDot } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { CardBox } from "@/components/ui/Card";
import { cn } from "@/components/ui/cn";
import { QueryState } from "@/components/ui/QueryState";
import { Sheet } from "@/components/ui/Sheet";
import {
  useEffectiveContext,
  useObservedInspection,
  useReadOnly,
  useReadOnlyReason,
} from "@/ipc/queries";
import { copyAndReport } from "@/lib/copy";
import { errorText, fmtK } from "@/lib/format";
import { ItemActionButtons } from "@/pages/project/ItemActions";
import {
  describeItemState,
  itemActions,
  mergeConflictItems,
  READ_ONLY_REASON,
  scopeLabel,
  secretBlockNote,
  statusToneTextClass,
} from "@/pages/project/itemModel";
import { VersionPolicyDialog } from "@/pages/project/VersionPolicyDialog";
import { draftToggleFor, useProjectDraft } from "@/state/drafts";
import { useModals } from "@/state/modals";

function kindLabel(kind: string): string {
  if (kind === "mcp") return "MCP";
  if (kind === "instruction") return "规则/指令";
  return "Skill";
}

/** 440px 按需滑出详情抽屉（覆盖层级链、相对路径、只读脱敏观察项、等效 CLI 命令）。 */
export function DetailDrawer() {
  const drawer = useModals((s) => s.drawer);
  const closeDrawer = useModals((s) => s.closeDrawer);
  const openDrawer = useModals((s) => s.openDrawer);
  const readOnly = useReadOnly();
  const readOnlyReason = useReadOnlyReason(READ_ONLY_REASON);
  const draft = useProjectDraft(drawer?.projectRoot);

  /** 正在改哪一项的版本策略；换一项看时弹窗跟着关。 */
  const [policyItemId, setPolicyItemId] = useState<string | null>(null);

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
            <div className="text-[12px] text-tx-3">正在读取脱敏预览…</div>
          ) : inspectedQuery.isError ? (
            <div role="alert" className="text-[12px] text-danger">
              读取失败：{errorText(inspectedQuery.error)}
              <Button size="sm" className="ml-2" onClick={() => void inspectedQuery.refetch()}>
                重试
              </Button>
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

  const context = itemContextQuery.data;
  if (!context) {
    return (
      <Sheet
        open
        onOpenChange={(open) => {
          if (!open) closeDrawer();
        }}
        title="详情"
      >
        <QueryState query={itemContextQuery} loadingText="正在读取…" errorTitle="读取这一项失败">
          {() => null}
        </QueryState>
      </Sheet>
    );
  }

  const { projectRoot, tool } = drawer;
  const merged = mergeConflictItems(context.items, tool);
  const card = merged.find((i) => i.id === drawer.itemId);
  const item = context.items.find((i) => i.id === drawer.itemId);
  if (!item) return null;

  // 状态和动作与列表行同一套；被合进卡片的全局那一份看自己的，外加卡片上的冲突处理。
  const subject = card ?? item;
  const actionContext = { tool, projectRoot, projectName: context.projectName };
  const conflictCard = card ? undefined : merged.find((i) => i.peerId === item.id);
  const actions = [
    ...itemActions(subject, actionContext),
    ...(conflictCard ? itemActions(conflictCard, actionContext) : []).filter(
      (a) => a.key === "conflict",
    ),
  ];
  const state = describeItemState(subject, tool, draftToggleFor(draft, subject));
  // 迁不了的明文：自己这一层按内核给的原因，合进来的全局那一份看它自己的。
  const peer = card?.peerId ? context.items.find((i) => i.id === card.peerId) : undefined;
  const unmigratable = [item, ...(peer ? [peer] : [])].flatMap((i) =>
    i.secretBlocked ? [{ location: i.location, note: secretBlockNote(i.secretBlocked) }] : [],
  );

  // 参数和地址里写死的凭据：写明在哪个文件的哪些字段，只能手动改。
  const inlineSecrets = [
    ...(item.manualSecretFields?.length
      ? [{ layer: "", fields: item.manualSecretFields, location: item.location }]
      : []),
    ...(card?.globalManualSecretFields?.length
      ? [
          {
            layer: "全局层的配置里 ",
            fields: card.globalManualSecretFields,
            location: peer?.location ?? item.location,
          },
        ]
      : []),
  ];
  const cliCmd = `fangcun why ${item.name.split(" ")[0] ?? item.name}`;
  const canEditPolicy = item.scope === "project" && item.kind === "skill";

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
        <CardBox data-testid="drawer-status">
          <div
            className={cn(
              "flex items-start gap-1.5 text-[12.5px]",
              statusToneTextClass(state.tone),
            )}
          >
            <StatusDot tone={state.tone} className="mt-[6px]" />
            <span className="min-w-0 break-words">{state.text}</span>
            {item.version ? (
              <span className="ml-auto shrink-0 font-mono text-[11px] text-tx-3">
                {item.version}
              </span>
            ) : null}
          </div>
          {item.reason ? <div className="text-[12px] text-tx-2">{item.reason}</div> : null}
          {unmigratable.map((secret) => (
            <div key={secret.location} className="break-words text-[12px] text-tx-2">
              <span className="font-mono text-[11.5px]">{secret.location}</span>：{secret.note}
            </div>
          ))}
          {inlineSecrets.map((secret) => (
            <div key={secret.location} className="break-words text-[12px] text-tx-2">
              {secret.layer}
              {secret.fields.join("、")} 里直接写了凭据（{secret.location}
              ）。方寸不能迁移这些字段：打开这个文件，手动改成环境变量引用。
            </div>
          ))}
          {actions.length > 0 ? (
            <div className="flex flex-wrap items-center gap-1.5">
              <ItemActionButtons
                actions={actions}
                readOnly={readOnly}
                onOpenItem={(itemId) => openDrawer({ kind: "item", projectRoot, itemId, tool })}
              />
            </div>
          ) : null}
        </CardBox>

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
            {item.source ? (
              <>
                <span className="text-tx-3">来源</span>
                <span className="break-words font-mono text-[12px] text-tx-1">{item.source}</span>
              </>
            ) : null}

            <span className="text-tx-3">常驻估算</span>
            <span className="text-tx-1">
              {item.manualOnly
                ? "0.0k tokens（仅手动触发）"
                : item.kind === "mcp" || item.resident === null
                  ? "大小未知"
                  : `${fmtK(item.resident)} tokens`}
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
                disabled={readOnly}
                title={readOnly ? readOnlyReason : undefined}
                onClick={() => setPolicyItemId(item.id)}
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
          <Button size="sm" onClick={() => void copyAndReport(cliCmd, `✓ 已复制：${cliCmd}`)}>
            <CopyIcon />
            <span>复制命令</span>
          </Button>
        </div>
      </Sheet>

      {policyItemId === item.id ? (
        <VersionPolicyDialog
          projectRoot={projectRoot}
          item={item}
          onClose={() => setPolicyItemId(null)}
        />
      ) : null}
    </>
  );
}
