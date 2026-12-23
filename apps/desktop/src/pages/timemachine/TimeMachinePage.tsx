import { useEffect, useRef, useState } from "react";
import { useNavigate, useSearchParams } from "react-router";
import { ChevronDownIcon, CopyIcon } from "@/components/Icons";
import { Pill, StatusDot } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { cn } from "@/components/ui/cn";
import { EmptyState } from "@/components/ui/EmptyState";
import { InfoPopover } from "@/components/ui/InfoPopover";
import { QueryState } from "@/components/ui/QueryState";
import { SearchInput } from "@/components/ui/SearchInput";
import { SegmentedFilter } from "@/components/ui/Tabs";
import { useActivity, useProjects, useReadOnly, useSettings } from "@/ipc/queries";
import type { ActivityRecordExt, RecordFilter } from "@/ipc/types";
import { copyText, errorText, fmtTime } from "@/lib/format";
import { useListKeys } from "@/lib/useListKeys";
import { INBOX_PATH, projectPath } from "@/shell/nav";
import { PageHeader } from "@/shell/PageHeader";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { RecordDetail, snapshotText, statusOf } from "./RecordDetail";

type KindFilter = "all" | "sync" | "upgrade" | "rollback";

const KIND_FILTER_OPTIONS = [
  { value: "all" as const, label: "全部" },
  { value: "sync" as const, label: "配置变更" },
  { value: "upgrade" as const, label: "升级与写回" },
  { value: "rollback" as const, label: "回滚记录" },
] as const;

/**
 * 时光机：写入记录的时间线。这一页自己不写任何文件：回滚一律先打开预览弹窗，
 * 不能用快照撤销的记录只给内核记下的回退命令。
 */
export function TimeMachinePage() {
  const [searchParams, setSearchParams] = useSearchParams();
  const navigate = useNavigate();
  const settings = useSettings().data;
  const projectsQuery = useProjects();
  const projects = (projectsQuery.data ?? []).filter((p) => p.registered);

  const [kindFilter, setKindFilter] = useState<KindFilter>("all");
  const [query, setQuery] = useState("");
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(new Set());
  const projectFilter = searchParams.get("project") ?? "all";
  const recordParam = searchParams.get("record");

  const recordFilter: RecordFilter = {
    kind: kindFilter === "all" ? null : kindFilter,
    project: projectFilter === "all" ? null : projectFilter,
  };
  const activityQuery = useActivity(recordFilter);
  const q = query.trim().toLowerCase();
  const matches = (rec: ActivityRecordExt) =>
    !q ||
    [rec.title, rec.summary, rec.projectLabel, rec.project ?? "", ...rec.files.map((f) => f.path)]
      .join(" ")
      .toLowerCase()
      .includes(q);

  const matchedProject = projects.find((p) => p.id === projectFilter);
  const filtered = kindFilter !== "all" || projectFilter !== "all" || q !== "";
  const clearFilters = () => {
    setKindFilter("all");
    setQuery("");
    setSearchParams({});
  };

  const settled = activityQuery.data !== undefined && !activityQuery.isPlaceholderData;
  const linked = settled && activityQuery.data?.some((r) => r.id === recordParam);

  // 带着 ?record 进来：先放开页内筛选，记录读到后展开并滚到它。
  const lastRecordParam = useRef<string | null>(null);
  const locatedRecord = useRef<string | null>(null);
  useEffect(() => {
    if (recordParam !== lastRecordParam.current) {
      lastRecordParam.current = recordParam;
      locatedRecord.current = null;
      if (recordParam) {
        setKindFilter("all");
        setQuery("");
      }
    }
    if (!recordParam || !linked || locatedRecord.current === recordParam) return;
    const card = [...document.querySelectorAll<HTMLElement>("[data-record-card]")].find(
      (el) => el.dataset.recordCard === recordParam,
    );
    if (!card) return;
    locatedRecord.current = recordParam;
    setExpanded((prev) => new Set(prev).add(recordParam));
    card.scrollIntoView?.({ block: "center" });
  }, [recordParam, linked]);

  const toggle = (id: string) =>
    setExpanded((prev) => {
      const next = new Set(prev);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  return (
    <div className="fc-scroll-pane relative min-h-0 flex-1 overflow-y-auto overflow-x-hidden">
      <PageHeader
        right={
          <select
            aria-label="按项目筛选记录"
            value={projectFilter}
            title={
              projectsQuery.isError
                ? `读取项目列表失败：${errorText(projectsQuery.error)}`
                : undefined
            }
            onChange={(e) => {
              const val = e.target.value;
              if (val === "all") setSearchParams({});
              else setSearchParams({ project: val });
            }}
            className="h-[28px] max-w-[180px] rounded-sm border border-line-2 bg-raised px-[9px] py-0 text-[12px] font-medium text-tx-1 shadow-1 transition-colors duration-fast ease-out-quart hover:bg-fill-1"
          >
            <option value="all">全部项目</option>
            {projects.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
            {projectFilter !== "all" && !matchedProject ? (
              <option value={projectFilter}>{projectFilter}</option>
            ) : null}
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

          {settings ? (
            <span className="inline-flex items-center gap-1 text-[12px] text-tx-3">
              <span>
                快照保留 {settings.snapshotDays} 天 · 每项目至少 {settings.snapshotKeep} 个
              </span>
              <InfoPopover label="了解快照保留规则">
                <div>
                  每次写入前自动保留一份文件快照，超过天数后清理旧备份，但每个项目至少保留设定数量。
                </div>
              </InfoPopover>
            </span>
          ) : null}
        </div>

        {recordParam && settled && !linked ? (
          <p role="status" className="m-0 mb-2.5 text-[12px] text-warn">
            没有找到链接指的那条记录（{recordParam}）。它可能不在当前的项目筛选里。
          </p>
        ) : null}

        <QueryState
          query={activityQuery}
          loadingText="正在读取时光机记录…"
          errorTitle="读取时光机记录失败"
          isEmpty={(list) => list.length === 0}
          empty={
            filtered ? (
              <EmptyState
                title="这个筛选下没有记录"
                action={{ label: "清除筛选", onClick: clearFilters }}
              />
            ) : (
              <EmptyState title="还没有记录" />
            )
          }
        >
          {(list) => (
            <RecordList
              records={list.filter(matches)}
              searched={q ? query.trim() : null}
              expanded={expanded}
              onToggle={toggle}
              onClearFilters={clearFilters}
            />
          )}
        </QueryState>
      </div>
    </div>
  );
}

function RecordList({
  records,
  searched,
  expanded,
  onToggle,
  onClearFilters,
}: {
  records: ActivityRecordExt[];
  searched: string | null;
  expanded: ReadonlySet<string>;
  onToggle: (id: string) => void;
  onClearFilters: () => void;
}) {
  const list = useListKeys();
  if (records.length === 0) {
    return (
      <EmptyState
        title={`没有匹配「${searched}」的记录`}
        action={{ label: "清除筛选", onClick: onClearFilters }}
      />
    );
  }
  return (
    <div {...list.listProps} className="flex flex-col gap-[7px]">
      {searched ? <div className="text-[12px] text-tx-3">匹配 {records.length} 条</div> : null}
      {records.map((rec) => {
        const open = expanded.has(rec.id);
        const status = statusOf(rec);
        return (
          <div
            key={rec.id}
            data-record-card={rec.id}
            className="rounded-sm border border-line bg-raised transition-colors duration-fast ease-out-quart hover:border-line-2"
          >
            <div
              {...list.rowProps(() => onToggle(rec.id))}
              className={cn(
                "flex flex-wrap items-center gap-3 rounded-sm px-3.5 py-[11px]",
                open && "bg-fill-1",
              )}
            >
              <span className="min-w-[42px] font-mono text-[12.5px] font-semibold text-tx-3">
                {snapshotText(rec)}
              </span>

              <div className="flex min-w-[220px] flex-1 flex-col gap-[3px]">
                <div className="flex flex-wrap items-center gap-[7px] text-[13px] font-semibold text-tx-1">
                  <span className={cn(rec.status === "rolled-back" && "line-through opacity-55")}>
                    {rec.title}
                  </span>
                  <Pill variant="project">{rec.projectLabel}</Pill>
                </div>
                <div className="text-[12px] text-tx-3">
                  {fmtTime(rec.at)} · 涉及 {rec.files.length} 项
                  {rec.irrevocableReason ? ` · ${rec.irrevocableReason}` : ""}
                </div>
              </div>

              <span className="inline-flex items-center gap-1.5 text-[12px] text-tx-2">
                <StatusDot tone={status.tone} />
                {status.label}
              </span>
              <RecordAction record={rec} />
              <Button
                size="iconSm"
                variant="quiet"
                aria-expanded={open}
                aria-label={`${open ? "收起" : "展开"}「${rec.title}」的明细`}
                onClick={() => onToggle(rec.id)}
              >
                <ChevronDownIcon className={cn(open && "rotate-180")} />
              </Button>
            </div>
            {open ? <RecordDetail record={rec} /> : null}
          </div>
        );
      })}
      <p className="m-0 pt-1 text-[12px] text-tx-3">
        更早的记录保留在 <code className="font-mono">~/.fangcun/journal</code>，命令行可用{" "}
        <code className="font-mono">fangcun log</code> 查看。
      </p>
    </div>
  );
}

/** 这条记录现在能做的那一件事。 */
function RecordAction({ record }: { record: ActivityRecordExt }) {
  const navigate = useNavigate();
  const readOnly = useReadOnly();
  const openModal = useModals((s) => s.openModal);
  const showToast = useToast((s) => s.show);
  const showError = useToast((s) => s.showError);

  if (record.irrevocableReason || record.revertHint) {
    const command = record.revertHint;
    if (!command) return null;
    return (
      <Button
        size="sm"
        title={command}
        onClick={() =>
          void copyText(command).then(
            () => showToast(`✓ 已复制回退命令：${command}`),
            (error) => showError(`复制回退命令失败：${errorText(error)}`),
          )
        }
      >
        <CopyIcon />
        <span>复制回退命令</span>
      </Button>
    );
  }
  if (record.status === "pending") {
    return (
      <Button size="sm" onClick={() => navigate(INBOX_PATH)}>
        去收件箱
      </Button>
    );
  }
  // 旧记录只有 `snapshot` 字段；密钥记录不能回滚（6.7 回滚规则 7）。
  const hasSnapshot = record.snapshots.length > 0 || record.snapshot !== null;
  if (record.status !== "applied" || record.kind === "secret" || !hasSnapshot) return null;
  return (
    <Button
      size="sm"
      disabled={readOnly}
      title={readOnly ? "只读模式，不写入任何文件" : undefined}
      onClick={() =>
        openModal({
          kind: "rollback-preview",
          recordId: record.id,
          title: record.title,
          hasKeychain: Boolean(record.writesKeychain),
        })
      }
    >
      预览回滚
    </Button>
  );
}
