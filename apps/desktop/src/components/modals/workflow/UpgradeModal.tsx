import { useState } from "react";
import { NoticeRow, Pill } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { CardBox, DiffBox } from "@/components/ui/Card";
import { cn } from "@/components/ui/cn";
import { ModalDialog } from "@/components/ui/Dialog";
import { EmptyState } from "@/components/ui/EmptyState";
import { QueryState } from "@/components/ui/QueryState";
import { kernel } from "@/ipc/commands";
import { useEffectiveContext } from "@/ipc/queries";
import type { UpdateInfo } from "@/ipc/types";
import { agentDisplayName } from "@/lib/format";
import type { WriteResult } from "@/state/modals";
import { useUi } from "@/state/ui";
import { diffEntries } from "./diff";
import { PlanSection, usePlanWrite } from "./planWrite";
import { showWritten } from "./success";

/** 内核的 `UpdateBlock`：这个项目这一项为什么升不了。 */
const BLOCK_REASON: Record<NonNullable<UpdateInfo["others"][number]["blocked"]>, string> = {
  "local-changes": "本地已改，先处理本地改动",
  "dev-mode": "开发模式，直连本地目录",
  "no-update": "没有可升级的新版本",
  bundle: "版本由套装固定",
  unavailable: "取不到新版本内容，重新检查更新后再试",
};

export interface UpgradeModalProps {
  projectRoot: string;
  asset: string;
  itemName: string;
  onClose: () => void;
  onApplied?: (result: WriteResult) => void;
}

/** 升级：先列清单再写入；有脚本变更时要展开复核这一组 `from→to`；默认只选当前项目。 */
export function UpgradeModal({
  projectRoot,
  asset,
  itemName,
  onClose,
  onApplied,
}: UpgradeModalProps) {
  const tool = useUi((s) => s.tool);
  const ctxQuery = useEffectiveContext(projectRoot, tool);
  const matches = ctxQuery.data?.items.filter((i) => i.name === asset || i.name === itemName) ?? [];
  const item = matches.find((i) => i.update);
  const update = item?.update;
  const version = update ? `${update.from}->${update.to}` : null;

  // 展开状态跟着版本走：版本一变就收起，重新展开才算复核过。
  const [expandedFor, setExpandedFor] = useState<string | null>(null);
  const [reviewed, setReviewed] = useState<string | null>(null);
  const [extra, setExtra] = useState<Set<string>>(() => new Set());

  const expanded = expandedFor !== null && expandedFor === version;

  const fresh =
    !ctxQuery.isPlaceholderData && !ctxQuery.isError && !ctxQuery.isFetching && version !== null;
  const needsReview = Boolean(update?.scripts) && reviewed !== version;
  const chosen = (update?.others ?? []).filter((o) => !o.blocked && extra.has(o.project));
  const targets = [projectRoot, ...chosen.map((o) => o.project)];
  const drifted = Boolean(item?.drift);
  const count = chosen.length + (drifted ? 0 : 1);
  const scripts = update?.files.filter((f) => f.script) ?? [];

  const flow = usePlanWrite({
    inputs: update ? [projectRoot, asset, version, targets] : null,
    load: () => kernel.planSync(projectRoot, [{ op: "upgrade", asset, projects: targets }]),
    choiceKey: [...extra].join("\n"),
    subject: `升级 ${itemName} 失败`,
    scope: { projects: targets, kind: "sync" },
    onClose,
    onApplied: (applied, plan) => {
      const result = showWritten(`已升级 ${itemName}`, applied, plan);
      onApplied?.(result);
    },
  });

  const waiting = !ctxQuery.data
    ? "更新内容还没有读到"
    : !update
      ? "没有可升级的版本"
      : !fresh
        ? "更新内容还没读到最新的"
        : update.files.length === 0
          ? "取不到新版本内容，看不到改了什么"
          : needsReview
            ? "先展开查看脚本变更"
            : null;

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open && !flow.submitting) onClose();
      }}
      title={`审阅上游更新 · ${itemName}${update ? `（${update.from} → ${update.to}）` : ""}`}
      subtitle={item?.source ? `来源：${item.source}` : undefined}
      footerLeft={flow.consequence()}
      footerRight={
        <Button disabled={flow.submitting} onClick={onClose}>
          取消
        </Button>
      }
      primaryAction={{
        ...flow.primaryAction(`升级已选 ${count} 个项目`, waiting),
        testId: "upgrade-submit-btn",
      }}
      error={flow.error}
    >
      <QueryState
        query={ctxQuery}
        loadingText="正在读取更新内容…"
        errorTitle="读取更新内容失败"
        isEmpty={() => !update}
        empty={
          <EmptyState title={`${agentDisplayName(tool)} 下没有找到 ${itemName} 可升级的版本`} />
        }
      >
        {() =>
          update ? (
            <>
              {update.files.length > 0 ? (
                <CardBox className="shrink-0">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <strong className="text-[13px] text-tx-1">
                      {update.scripts ? "脚本变更（会执行命令）" : "文件变更"}
                    </strong>
                    {update.scripts ? (
                      <Pill variant={needsReview ? "warn" : "ok"}>
                        {needsReview ? "待审阅" : "已审阅"}
                      </Pill>
                    ) : null}
                  </div>
                  <Button
                    size="sm"
                    data-testid="toggle-script-diff-btn"
                    aria-expanded={expanded}
                    className="max-w-full self-start"
                    onClick={() => {
                      setExpandedFor(expanded ? null : version);
                      if (!expanded) setReviewed(version);
                    }}
                  >
                    <span className="truncate">
                      {expanded ? "▾ 收起" : "▸ 展开"}
                      {update.scripts
                        ? `脚本变更：${scripts.map((f) => f.path).join("、")}`
                        : `${update.files.length} 个文件的差异`}
                    </span>
                  </Button>
                  {expanded ? <DiffBox lines={diffEntries(update.files)} /> : null}
                </CardBox>
              ) : (
                // 内核取不到新版本时差异列表是空的，不能当成没有改动。
                <div data-testid="update-content-missing">
                  <NoticeRow tone="warn">
                    取不到新版本内容，看不到改了什么。重新检查更新后再试。
                  </NoticeRow>
                </div>
              )}

              <CardBox className="shrink-0">
                <strong className="text-[13px] text-tx-1">要升级的项目</strong>
                <ProjectRow
                  name={ctxQuery.data?.projectName ?? ""}
                  checked
                  disabled
                  note={drifted ? "本地已改，这次会跳过" : "当前项目，固定勾选"}
                />
                {update.others.map((other) => (
                  <ProjectRow
                    key={other.project}
                    name={other.name}
                    checked={!other.blocked && extra.has(other.project)}
                    disabled={Boolean(other.blocked) || flow.submitting}
                    blocked={Boolean(other.blocked)}
                    note={
                      other.blocked ? `${other.note} · ${BLOCK_REASON[other.blocked]}` : other.note
                    }
                    onChange={(on) =>
                      setExtra((prev) => {
                        const next = new Set(prev);
                        if (on) next.add(other.project);
                        else next.delete(other.project);
                        return next;
                      })
                    }
                  />
                ))}
              </CardBox>

              <PlanSection flow={flow} />
            </>
          ) : null
        }
      </QueryState>
    </ModalDialog>
  );
}

function ProjectRow({
  name,
  note,
  checked,
  disabled,
  blocked = false,
  onChange,
}: {
  name: string;
  note: string;
  checked: boolean;
  disabled: boolean;
  blocked?: boolean;
  onChange?: (on: boolean) => void;
}) {
  return (
    <label
      className={cn(
        "flex flex-wrap items-center gap-[9px] rounded-sm border border-line px-2.5 py-[7px] text-[12.5px]",
        blocked ? "bg-sunken" : "bg-raised",
      )}
    >
      <input
        type="checkbox"
        checked={checked}
        disabled={disabled}
        onChange={(e) => onChange?.(e.target.checked)}
      />
      <strong className={cn("min-w-[105px] break-all", blocked ? "text-tx-3" : "text-tx-1")}>
        {name}
      </strong>
      <span className="text-[12px] text-tx-2">{note}</span>
    </label>
  );
}
