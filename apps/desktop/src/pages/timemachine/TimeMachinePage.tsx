import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useNavigate, useSearchParams } from "react-router";
import { CopyIcon } from "@/components/Icons";
import { Pill } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { CardBox } from "@/components/ui/Card";
import { cn } from "@/components/ui/cn";
import { InfoPopover } from "@/components/ui/InfoPopover";
import { SearchInput } from "@/components/ui/SearchInput";
import { SegmentedFilter } from "@/components/ui/Tabs";
import { kernel } from "@/ipc/commands";
import {
  invalidateAfterWrite,
  useActivity,
  useProjects,
  useReadOnly,
  useSettings,
} from "@/ipc/queries";
import type { ActivityRecordExt, RecordFilter } from "@/ipc/types";
import { copyText, fmtTime } from "@/lib/format";
import { projectPath } from "@/shell/nav";
import { PageHeader } from "@/shell/PageHeader";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";

type KindFilter = "all" | "sync" | "upgrade" | "rollback";

const KIND_FILTER_OPTIONS = [
  { value: "all" as const, label: "全部" },
  { value: "sync" as const, label: "配置变更" },
  { value: "upgrade" as const, label: "升级与写回" },
  { value: "rollback" as const, label: "回滚记录" },
] as const;

/**
 * 时光机：纯净快照时间线与安全回滚中心。
 * - 单项目纯文件轻改动支持一键回滚；跨项目或含钥匙串操作必先打开预览弹层
 * - 外部不可逆操作（如推送回源仓库）绝不提供假撤销按钮，改为复制 `git revert` 命令
 */
export function TimeMachinePage() {
  const navigate = useNavigate();
  const [searchParams, setSearchParams] = useSearchParams();
  const readOnly = useReadOnly();
  const settings = useSettings().data;
  const projects = (useProjects().data ?? []).filter((p) => p.registered);
  const openModal = useModals((s) => s.openModal);
  const showToast = useToast((s) => s.show);
  const client = useQueryClient();

  const [kindFilter, setKindFilter] = useState<KindFilter>("all");
  const [query, setQuery] = useState("");
  const projectFilter = searchParams.get("project") ?? "all";

  const recordFilter: RecordFilter = {
    kind: kindFilter === "all" ? null : kindFilter,
    project: projectFilter === "all" ? null : projectFilter,
  };
  const activityQuery = useActivity(recordFilter);
  const records = activityQuery.data ?? [];
  const q = query.trim().toLowerCase();
  const visibleRecords = q
    ? records.filter((rec) => {
        const files = rec.files.map((f) => f.path).join(" ");
        return `${rec.title} ${rec.summary} ${rec.project ?? ""} ${files}`
          .toLowerCase()
          .includes(q);
      })
    : records;

  const matchedProject =
    projectFilter !== "all" ? projects.find((p) => p.id === projectFilter) : undefined;

  const isQuickRollback = (rec: ActivityRecordExt): boolean => {
    if (rec.writesKeychain) return false;
    if (rec.snapshots.length !== 1) return false;
    if (!rec.project) return false;
    return rec.files.every((f) => !f.path.startsWith("~") && !f.path.startsWith("/"));
  };

  const handleRollback = async (rec: ActivityRecordExt) => {
    if (readOnly) return;
    if (!isQuickRollback(rec)) {
      openModal({
        kind: "rollback-preview",
        recordId: rec.id,
        title: rec.title,
        hasKeychain: Boolean(rec.writesKeychain),
      });
      return;
    }

    try {
      const plan = await kernel.planRollbackRecord(rec.id);
      if (plan.blocked || plan.writesKeychain || (plan.externalPaths?.length ?? 0) > 0) {
        openModal({
          kind: "rollback-preview",
          recordId: rec.id,
          title: rec.title,
          hasKeychain: Boolean(plan.writesKeychain || rec.writesKeychain),
        });
        return;
      }
      await kernel.applyPlan(plan);
      await invalidateAfterWrite(client, { project: rec.project ?? undefined, kind: "rollback" });
      showToast(`✓ 已回滚 #${rec.snapshot ?? rec.id}，磁盘文件已恢复原状`);
    } catch (err) {
      showToast(`回滚失败：${err instanceof Error ? err.message : String(err)}`);
    }
  };

  return (
    <div className="fc-scroll-pane relative min-h-0 flex-1 overflow-y-auto overflow-x-hidden">
      <PageHeader
        right={
          <select
            aria-label="按项目筛选快照"
            value={projectFilter}
            onChange={(e) => {
              const val = e.target.value;
              if (val === "all") setSearchParams({});
              else setSearchParams({ project: val });
            }}
            className="h-[28px] rounded-sm border border-line-2 bg-raised px-[9px] py-0 text-[12px] font-medium text-tx-1 shadow-1 transition-colors duration-fast ease-out-quart hover:bg-fill-1"
          >
            <option value="all">全部项目</option>
            {projects.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        }
        searchSlot={
          <SearchInput
            value={query}
            onChange={setQuery}
            placeholder="搜索操作记录或文件…"
            className="w-full"
          />
        }
      >
        <div data-tauri-drag-region="" className="flex min-w-0 items-baseline gap-2 select-none">
          <h1
            data-tauri-drag-region=""
            className="m-0 whitespace-nowrap text-[15px] font-semibold tracking-[-0.015em] text-tx-1"
          >
            时光机
          </h1>
          {matchedProject ? (
            <span className="fc-no-drag flex min-w-0 items-center gap-1.5 text-[12px] text-tx-3">
              <span>/</span>
              <button
                type="button"
                onClick={() => navigate(projectPath(matchedProject.id))}
                className="truncate border-0 bg-transparent p-0 text-[12px] font-medium text-accent hover:text-tx-1"
              >
                返回 {matchedProject.name}
              </button>
            </span>
          ) : null}
        </div>
      </PageHeader>

      <div className="px-6 pt-3.5 pb-28 max-[960px]:px-3.5">
        <div className="mb-3 flex flex-wrap items-center gap-2.5">
          <SegmentedFilter
            ariaLabel="记录筛选"
            value={kindFilter}
            options={KIND_FILTER_OPTIONS}
            onChange={setKindFilter}
          />

          <span className="flex-1" />

          <span className="inline-flex items-center gap-1 text-[12px] text-tx-3">
            {q ? <span>匹配 {visibleRecords.length} 条 ·</span> : null}
            <span>
              快照保留 {settings?.snapshotDays ?? 30} 天 · 每项目至少 {settings?.snapshotKeep ?? 20}{" "}
              个
            </span>
            <InfoPopover label="了解快照保留规则">
              <div>
                每次写入前自动保留一份文件快照，超过天数后清理旧备份，但每个项目至少保留设定数量。
              </div>
            </InfoPopover>
          </span>
        </div>

        {activityQuery.isLoading ? (
          <div className="py-10 text-center text-[13px] text-tx-3">正在读取快照历史…</div>
        ) : visibleRecords.length === 0 ? (
          <CardBox className="py-8 text-center text-[13px] text-tx-3">
            {q ? `没有匹配「${query}」的快照记录` : "当前筛选下暂无快照"}
          </CardBox>
        ) : (
          <div className="flex flex-col gap-[7px]">
            {visibleRecords.map((rec) => {
              const reverted = rec.status === "rolled-back";
              const irrevocable = Boolean(rec.irrevocableReason || rec.revertHint);
              const quick = isQuickRollback(rec);

              return (
                <div
                  key={rec.id}
                  data-record-card={rec.id}
                  className="flex flex-wrap items-center gap-3 rounded-sm border border-line bg-raised px-3.5 py-[11px] transition-colors duration-fast ease-out-quart hover:border-line-2"
                >
                  <span className="min-w-[42px] font-mono text-[12.5px] font-semibold text-tx-3">
                    #{rec.snapshot ?? rec.id.replace(/^rec-/, "")}
                  </span>

                  <div className="flex min-w-[220px] flex-1 flex-col gap-[3px]">
                    <div className="flex flex-wrap items-center gap-[7px] text-[13px] font-semibold text-tx-1">
                      <span className={cn(reverted && "line-through opacity-55")}>{rec.title}</span>
                      <Pill variant="project">{rec.projectLabel}</Pill>
                      {reverted ? <Pill>已回滚</Pill> : null}
                    </div>
                    <div className="text-[12px] text-tx-3">
                      {fmtTime(rec.at)} · 涉及 {rec.files.length} 个文件
                      {rec.writesKeychain ? " · 钥匙串条目不随回滚删除" : ""}
                      {rec.irrevocableReason ? ` · ${rec.irrevocableReason}` : ""}
                    </div>
                  </div>

                  {irrevocable ? (
                    <Button
                      size="sm"
                      title="外部源仓库提交需在仓库中回退"
                      onClick={async () => {
                        const cmd = rec.revertHint ?? "git revert HEAD";
                        await copyText(cmd);
                        showToast(`✓ 已复制回退命令：${cmd}`);
                      }}
                    >
                      <CopyIcon />
                      <span>复制回退命令</span>
                    </Button>
                  ) : reverted ? (
                    <Pill>已还原</Pill>
                  ) : rec.snapshots.length === 0 ? (
                    <Pill>仅记录</Pill>
                  ) : (
                    <Button
                      size="sm"
                      disabled={readOnly}
                      title={readOnly ? "只读保护中" : undefined}
                      onClick={() => void handleRollback(rec)}
                    >
                      {quick ? "一键回滚" : "预览回滚"}
                    </Button>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
