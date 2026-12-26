import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { useLocation, useNavigate, useSearchParams } from "react-router";
import { useWriteBlock } from "@/components/modals/workflow/planWrite";
import { NoticeRow, Pill, StatusDot } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { EmptyState } from "@/components/ui/EmptyState";
import { QueryState } from "@/components/ui/QueryState";
import { SearchInput } from "@/components/ui/SearchInput";
import { kernel } from "@/ipc/commands";
import { useCheckup, useProjects, useUpstreamStatus } from "@/ipc/queries";
import type { CheckupReport, Finding } from "@/ipc/types";
import { errorText, fmtTime } from "@/lib/format";
import { useListKeys } from "@/lib/useListKeys";
import { PROJECTS_PATH } from "@/shell/nav";
import { PageHeader } from "@/shell/PageHeader";
import { useModals, type WriteResult } from "@/state/modals";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";
import { FindingRow, type Handled } from "./FindingRow";
import { CATEGORIES, categoryRank, type Entry, entryFor, matches, projectIdsOf } from "./model";
import { useOpenFinding } from "./useOpenFinding";
import { useResults } from "./useResults";

interface Row {
  finding: Finding;
  handled: Handled | null;
}

/** 收件箱：全站唯一的待办来源（6.2）。处理过的行留在原处。 */
export function InboxPage() {
  const checkupQuery = useCheckup();
  const projectsQuery = useProjects();
  const writeBlock = useWriteBlock();
  const [query, setQuery] = useState("");
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(new Set());
  const { results, record, forget } = useResults();
  const report = checkupQuery.data;
  const rows = useRows(report, checkupQuery.dataUpdatedAt, results, forget);

  const projects = projectsQuery.data;
  const projectName = (id: string) => projects?.find((p) => p.id === id)?.name ?? id;
  // 项目页遇到不认识的项目会显示别的项目，这种不给跳转。列表没读到时无从判断，照常跳。
  const reachable = (id: string) => !projects || projects.some((p) => p.id === id);

  const pending = rows.filter((r) => !r.handled);
  const handledCount = rows.length - pending.length;
  const visible = rows.filter((r) =>
    matches(r.finding, query, projectIdsOf(r.finding).map(projectName)),
  );

  const list = useListKeys();
  const rowElements = useRef(new Map<string, HTMLDivElement>());
  const [focus, setFocus] = useState<{ id: string; part: "row" | "picker" } | null>(null);
  useEffect(() => {
    if (!focus) return;
    const row = rowElements.current.get(focus.id);
    if (!row) return;
    const target =
      focus.part === "picker"
        ? row.parentElement?.querySelector<HTMLElement>("[data-picker] button:not(:disabled)")
        : row;
    target?.focus({ preventScroll: true });
    target?.scrollIntoView?.({ block: focus.part === "row" ? "center" : "nearest" });
    setFocus(null);
  }, [focus]);

  // 处理完按钮没了，焦点会掉到页面上，接回这一行。
  const settled = useRef(new Set<string>());
  useEffect(() => {
    for (const { finding, handled } of rows) {
      if (!handled) settled.current.delete(finding.id);
      else if (!settled.current.has(finding.id)) {
        settled.current.add(finding.id);
        if (results.has(finding.id) && document.activeElement === document.body) {
          rowElements.current.get(finding.id)?.focus({ preventScroll: true });
        }
      }
    }
  }, [rows, results]);

  // 菜单栏等处带着 `?finding=<id>` 进来：展开并滚到那一条。
  const [params] = useSearchParams();
  const wanted = params.get("finding");
  const locationKey = useLocation().key;
  const shown = useRef<string | null>(null);
  const found = wanted !== null && rows.some((r) => r.finding.id === wanted);
  useEffect(() => {
    const visit = `${locationKey}\n${wanted}`;
    if (wanted === null || !found || shown.current === visit) return;
    shown.current = visit;
    setQuery("");
    setExpanded((old) => new Set(old).add(wanted));
    setFocus({ id: wanted, part: "row" });
  }, [wanted, found, locationKey]);
  const missing = wanted !== null && !found && report !== undefined && !checkupQuery.isFetching;

  const toggle = (id: string) =>
    setExpanded((old) => {
      const next = new Set(old);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  const open = useOpenFinding();
  const onApplied = (f: Finding) => (result: WriteResult) => record(f.id, result);
  const openProject = (f: Finding, entry: Entry, project: string) => {
    if (entry.type === "modal") {
      void open.openProjectModal(f, entry.modal, entry.asset, project, onApplied(f));
    } else if (entry.type === "project" || entry.type === "global") {
      if (f.category === "truncated" && !entry.tool) void open.toTruncated(f, project);
      else open.toProject(project, entry.tool);
    }
  };
  const pickOrGo = (f: Finding, entry: Entry, only: string | undefined) => {
    if (only !== undefined) openProject(f, entry, only);
    else {
      setExpanded((old) => new Set(old).add(f.id));
      setFocus({ id: f.id, part: "picker" });
    }
  };
  const act = (f: Finding, entry: Entry) => {
    switch (entry.type) {
      case "adopt":
      case "secret":
        open.openWrite(f, entry, onApplied(f));
        return;
      case "expand":
        setExpanded((old) => new Set(old).add(f.id));
        setFocus({ id: f.id, part: "row" });
        return;
      case "library":
        open.toLibrary();
        return;
      case "global":
        if (entry.projects.length > 0) pickOrGo(f, entry, undefined);
        else if (f.category === "truncated" && !entry.tool) void open.toTruncated(f);
        else open.toGlobal(entry.tool);
        return;
      case "modal":
        pickOrGo(f, entry, entry.projects.length === 1 ? entry.projects[0] : undefined);
        return;
      case "project": {
        const known = entry.projects.filter(reachable);
        pickOrGo(f, entry, !entry.alsoGlobal && known.length === 1 ? known[0] : undefined);
        return;
      }
    }
  };

  // 这次没读到时，旧的「0 件」不能当结论。
  const count = report && !(checkupQuery.isError && pending.length === 0) ? pending.length : null;
  const first = pending[0]?.finding;

  return (
    <div className="fc-scroll-pane relative min-h-0 flex-1 overflow-y-auto overflow-x-hidden">
      <PageHeader
        right={<CheckUpdates writeBlock={writeBlock} />}
        searchSlot={
          <SearchInput
            value={query}
            onChange={setQuery}
            placeholder="搜索待处理项或路径…"
            className="w-full"
          />
        }
      >
        <div data-tauri-drag-region="" className="flex min-w-0 items-center gap-2 select-none">
          <h1
            data-tauri-drag-region=""
            className="m-0 flex items-center gap-2 whitespace-nowrap text-[15px] font-semibold tracking-[-0.015em] text-tx-1"
          >
            <span>收件箱</span>
            {count !== null ? (
              <>
                <Pill variant={count > 0 ? "warn" : "ok"}>{count}</Pill>
                {checkupQuery.isError ? <StatusDot tone="warn" label="这次没读到" /> : null}
              </>
            ) : checkupQuery.isError ? (
              <Pill title={errorText(checkupQuery.error)}>—</Pill>
            ) : null}
          </h1>
        </div>
      </PageHeader>

      <div className="flex flex-col gap-2.5 px-6 pt-3.5 pb-28 max-[960px]:px-3.5">
        <UpstreamLine />
        {projectsQuery.isError ? (
          <NoticeRow
            tone="warn"
            action={
              <Button size="sm" onClick={() => void projectsQuery.refetch()}>
                重试
              </Button>
            }
          >
            <strong>读取项目列表失败</strong>：{errorText(projectsQuery.error)}
          </NoticeRow>
        ) : null}
        {missing ? (
          <NoticeRow tone="info" role="status">
            这件已经不在列表里。
          </NoticeRow>
        ) : null}

        <QueryState
          query={checkupQuery}
          loadingText="正在读取体检结果…"
          errorTitle="读取体检结果失败"
          isEmpty={() => rows.length === 0}
          empty={<Empty />}
        >
          {() => (
            <div className="flex flex-col gap-3.5">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <p data-testid="inbox-conclusion" className="m-0 text-[13px] text-tx-1">
                  {first
                    ? `${pending.length} 件要处理，先看 ${first.title}`
                    : `${handledCount} 件都处理完了。下一步：进入项目看看生效上下文。`}
                  {query.trim() ? ` · 匹配 ${visible.length} 件` : ""}
                </p>
                {first ? null : <EnterProject />}
              </div>
              {visible.length === 0 ? (
                <EmptyState
                  title={`没有匹配「${query.trim()}」的待处理项`}
                  action={{ label: "清除筛选", onClick: () => setQuery("") }}
                />
              ) : (
                <div {...list.listProps} className="flex flex-col gap-3.5">
                  {CATEGORIES.map((category) => {
                    const group = visible.filter((r) => r.finding.category === category.id);
                    if (group.length === 0) return null;
                    return (
                      <section
                        key={category.id}
                        aria-label={category.label}
                        className="flex flex-col gap-[7px]"
                      >
                        <h2 className="m-0 text-[12px] font-semibold text-tx-2 tabular-nums">
                          {category.label} · {group.length}
                        </h2>
                        {group.map(({ finding, handled }) => {
                          const entry = entryFor(finding);
                          return (
                            <FindingRow
                              key={finding.id}
                              finding={finding}
                              entry={entry}
                              handled={handled}
                              expanded={expanded.has(finding.id)}
                              busy={open.busyId === finding.id}
                              writeBlock={writeBlock}
                              projectName={projectName}
                              reachable={reachable}
                              rowRef={(element) => {
                                if (element) rowElements.current.set(finding.id, element);
                                else rowElements.current.delete(finding.id);
                              }}
                              rowProps={list.rowProps(() => toggle(finding.id))}
                              onToggle={() => toggle(finding.id)}
                              onAction={() => act(finding, entry)}
                              onProject={(p) => openProject(finding, entry, p)}
                              onGlobal={() =>
                                open.toGlobal(
                                  entry.type === "global" || entry.type === "project"
                                    ? entry.tool
                                    : undefined,
                                )
                              }
                            />
                          );
                        })}
                      </section>
                    );
                  })}
                </div>
              )}
            </div>
          )}
        </QueryState>
      </div>
    </div>
  );
}

/**
 * 要显示的行：内核现在报的，加上本页处理掉、已经不再报的。
 * 按类别排，类别内保持第一次看到的顺序，处理过的行不挪位置。
 */
function useRows(
  report: CheckupReport | undefined,
  /** 这份报告是什么时候读到的；内容没变也算新读了一次。 */
  readAt: number,
  results: ReturnType<typeof useResults>["results"],
  forget: (ids: readonly string[]) => void,
): Row[] {
  const seen = useRef(new Map<string, Finding>());
  const openRecord = useModals((s) => s.openModal);
  // 主动重新体检是重新开始：内核不再报的行不留着。写入后的刷新不走这里。
  const rescans = useUi((s) => s.rescanCount);
  const seenRescans = useRef(rescans);
  if (seenRescans.current !== rescans) {
    seenRescans.current = rescans;
    seen.current.clear();
  }
  const live = (report?.findings ?? []).filter((f) => f.status !== "not-scanned");
  // 删掉再放回不改变 Map 里的先后。
  for (const f of live) seen.current.set(f.id, f);

  // 新读到的报告里仍待处理（只处理了一部分，或撤销后又回来了）：旧结果作废。
  const latest = useRef(report);
  latest.current = report;
  useEffect(() => {
    if (!readAt) return;
    forget(latest.current?.findings.filter((f) => f.status === "pending").map((f) => f.id) ?? []);
  }, [readAt, forget]);

  const byId = new Map(live.map((f) => [f.id, f]));
  const rows: Row[] = [];
  for (const [id, last] of seen.current) {
    const current = byId.get(id);
    const result = results.get(id);
    if (current?.status === "pending") {
      rows.push({ finding: current, handled: null });
    } else if (current?.status === "resolved") {
      const record = current.record;
      rows.push({
        finding: current,
        handled: {
          message: result?.message ?? current.intro,
          undo: record
            ? () => openRecord({ kind: "rollback-preview", recordId: record, title: current.title })
            : result?.undo,
        },
      });
    } else if (result) {
      rows.push({ finding: last, handled: result });
    }
  }
  return rows.sort((a, b) => categoryRank(a.finding.category) - categoryRank(b.finding.category));
}

function EnterProject() {
  const navigate = useNavigate();
  return (
    <Button size="sm" onClick={() => navigate(PROJECTS_PATH)}>
      进入项目
    </Button>
  );
}

function Empty() {
  const navigate = useNavigate();
  return (
    <EmptyState
      title="没有待处理项"
      action={{ label: "进入项目", onClick: () => navigate(PROJECTS_PATH) }}
    />
  );
}

function CheckUpdates({ writeBlock }: { writeBlock: string | null }) {
  const client = useQueryClient();
  const showToast = useToast((s) => s.show);
  const showError = useToast((s) => s.showError);
  const check = useMutation({
    mutationFn: kernel.checkUpstream,
    onSuccess: (report) => {
      // 有来源没查到时不说成功，原因列在页面顶部。
      if (report.errors.length > 0) {
        showError(`检查更新：${report.errors.length} 个来源没查到，原因见收件箱顶部。`);
      } else if (report.items.length > 0) {
        // 停在不同旧版本的项目各出一条，按资产数。
        const assets = new Set(report.items.map((i) => i.asset)).size;
        showToast(`已检查更新，${assets} 项可更新`);
      } else {
        showToast("已检查更新，没有查到新版本");
      }
    },
    onError: (error) => {
      showError(`检查更新失败：${errorText(error)}`, { onRetry: () => check.mutate() });
    },
    onSettled: () => {
      for (const key of [
        "checkup",
        "projects",
        "effective-context",
        "library-overview",
        "upstream-status",
      ]) {
        void client.invalidateQueries({ queryKey: [key] });
      }
    },
  });

  return (
    <Button
      size="sm"
      busy={check.isPending}
      busyLabel="检查中…"
      disabled={writeBlock !== null}
      title={writeBlock ?? "检查上游新版本"}
      onClick={() => check.mutate()}
    >
      检查更新
    </Button>
  );
}

/** 上次检查更新的时间，和那一次没查到的来源。 */
function UpstreamLine() {
  const status = useUpstreamStatus();
  if (!status.data) {
    return status.isError ? (
      <NoticeRow
        tone="warn"
        action={
          <Button size="sm" onClick={() => void status.refetch()}>
            重试
          </Button>
        }
      >
        <strong>读取上次检查更新的结果失败</strong>：{errorText(status.error)}
      </NoticeRow>
    ) : null;
  }
  const { checkedAt, errors } = status.data;
  return (
    <>
      <p className="m-0 text-[11.5px] text-tx-3">
        {checkedAt ? `上次检查更新：${fmtTime(checkedAt)}` : "还没有检查过更新"}
      </p>
      {errors.length > 0 ? (
        <NoticeRow tone="warn">
          <strong>上次检查更新有 {errors.length} 个来源没查到</strong>
          <ul className="m-0 mt-1 list-none p-0 select-text">
            {errors.map((e) => (
              <li key={e} className="break-all">
                {e}
              </li>
            ))}
          </ul>
        </NoticeRow>
      ) : null}
    </>
  );
}
