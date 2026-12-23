import type { HTMLAttributes, Ref } from "react";
import { ChevronDownIcon, ChevronRightIcon, CopyIcon } from "@/components/Icons";
import { Pill, StatusDot } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { cn } from "@/components/ui/cn";
import type { Finding } from "@/ipc/types";
import { copyAndReport } from "@/lib/copy";
import { DuplicatePlan } from "./DuplicatePlan";
import { actionLabel, categoryMeta, type Entry, impactOf, writes } from "./model";

const TONE_TEXT = { warn: "text-warn", info: "text-info", muted: "text-tx-3", ok: "text-ok" };

export interface Handled {
  /** 做了什么。 */
  message: string;
  undo?: () => void;
}

export interface FindingRowProps {
  finding: Finding;
  entry: Entry;
  /** 有值表示这条已处理。 */
  handled: Handled | null;
  expanded: boolean;
  busy: boolean;
  writeBlock: string | null;
  projectName: (id: string) => string;
  /** 项目页打得开的项目（在项目列表里）。 */
  reachable: (id: string) => boolean;
  rowRef: Ref<HTMLDivElement>;
  rowProps: HTMLAttributes<HTMLDivElement>;
  onToggle: () => void;
  onAction: () => void;
  onProject: (project: string) => void;
  onGlobal: () => void;
}

export function FindingRow(props: FindingRowProps) {
  const { finding: f, entry, handled, expanded, writeBlock } = props;
  const meta = categoryMeta(f.category);
  const names = affectedNames(props);
  const impact = impactOf(f);
  const summary = [
    impact !== meta.label ? impact : null,
    f.brief !== names.all ? f.brief : null,
    names.short ? `项目：${names.short}` : null,
  ].filter(Boolean);
  const blocked = writes(entry) && writeBlock !== null;
  // 「就地展开」的按钮在展开之后没有可做的事。
  const hasButton =
    !handled && canAct(entry, props.reachable) && !(entry.type === "expand" && expanded);
  const detailId = `finding-detail-${f.id}`;

  return (
    <div
      data-finding={f.id}
      className={cn(
        "rounded-sm border border-line bg-raised transition-colors duration-fast ease-out-quart hover:border-line-2",
        handled && "bg-sunken",
      )}
    >
      <div
        {...props.rowProps}
        ref={props.rowRef}
        className={cn(
          "flex flex-wrap items-center gap-3 rounded-sm px-3.5 py-[11px] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent-line",
          expanded && "bg-fill-1",
        )}
      >
        <span className="inline-flex w-[104px] shrink-0 items-center gap-1.5 text-[11.5px] text-tx-2">
          <StatusDot tone={handled ? "ok" : meta.tone} />
          {meta.label}
        </span>
        <div className="flex min-w-[220px] flex-1 flex-col gap-[3px]">
          <span className="text-[13px] font-semibold break-words text-tx-1">{f.title}</span>
          {handled ? (
            <span role="status" className="text-[12px] break-words text-tx-2">
              {handled.message}
            </span>
          ) : summary.length > 0 ? (
            <span className="text-[12px] break-words text-tx-3 tabular-nums">
              {summary.join(" · ")}
            </span>
          ) : null}
        </div>
        <div className="ml-auto flex shrink-0 items-center gap-1.5">
          {handled ? <Pill variant="ok">已处理</Pill> : null}
          {handled?.undo ? (
            <Button
              size="sm"
              disabled={writeBlock !== null}
              title={writeBlock ?? undefined}
              onClick={handled.undo}
            >
              撤销
            </Button>
          ) : null}
          {hasButton ? (
            <Button
              size="sm"
              busy={props.busy}
              busyLabel="读取中…"
              disabled={blocked}
              title={blocked ? (writeBlock ?? undefined) : undefined}
              onClick={props.onAction}
            >
              {actionLabel(f, entry)}
            </Button>
          ) : null}
          <Button
            variant="quiet"
            size="iconSm"
            aria-label={`${expanded ? "收起" : "展开"}详情：${f.title}`}
            aria-expanded={expanded}
            aria-controls={expanded ? detailId : undefined}
            onClick={props.onToggle}
          >
            {expanded ? <ChevronDownIcon /> : <ChevronRightIcon />}
          </Button>
        </div>
      </div>
      {expanded ? <Detail {...props} id={detailId} /> : null}
    </div>
  );
}

function affectedNames({ finding, projectName }: FindingRowProps) {
  const ids = finding.projects ?? (finding.project ? [finding.project] : []);
  const names = ids.map(projectName);
  return {
    all: names.join("、"),
    short:
      names.length > 3 ? `${names.slice(0, 3).join("、")} 等 ${names.length} 个` : names.join("、"),
  };
}

/** 行上有没有能点的按钮。没有时展开看位置和说明。 */
function canAct(entry: Entry, reachable: (id: string) => boolean): boolean {
  if (entry.type === "none") return false;
  if (entry.type === "project") return entry.alsoGlobal || entry.projects.some(reachable);
  return true;
}

function Detail(props: FindingRowProps & { id: string }) {
  const { finding: f, entry, handled, writeBlock, projectName, reachable } = props;
  const picker = handled ? null : choices(entry, reachable);
  const unreachable =
    entry.type === "project" || entry.type === "global"
      ? entry.projects.filter((p) => !reachable(p))
      : [];

  return (
    <div id={props.id} className="flex flex-col gap-2.5 border-t border-line px-3.5 py-3">
      {f.intro ? (
        <p className="m-0 text-[12.5px] break-words text-tx-2 select-text">{f.intro}</p>
      ) : null}

      {f.locations.length > 0 ? (
        <section aria-label="涉及的位置" className="flex flex-col gap-1">
          <strong className="text-[12.5px] text-tx-1">涉及的位置 · {f.locations.length} 处</strong>
          <ul className="m-0 flex list-none flex-col gap-1 p-0 select-text">
            {f.locations.map((l) => (
              <li
                key={`${l.path}\n${l.detail}`}
                className="flex flex-wrap items-baseline gap-x-2.5 text-[12px]"
              >
                <code className="font-mono text-[11.5px] break-all text-tx-1">{l.path}</code>
                <span className="break-all text-tx-3">{l.detail}</span>
                <span className={l.tone ? TONE_TEXT[l.tone] : "text-tx-3"}>{l.note}</span>
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      {!handled && f.command ? (
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-[12px] text-tx-3">命令</span>
          <code className="min-w-0 break-all font-mono text-[11.5px] text-tx-1 select-text">
            {f.command}
          </code>
          <Button size="sm" onClick={() => void copyAndReport(f.command ?? "", "已复制命令")}>
            <CopyIcon />
            <span>复制命令</span>
          </Button>
        </div>
      ) : null}

      {!handled && entry.type === "adopt" ? (
        <DuplicatePlan findingId={f.id} writeBlock={writeBlock} />
      ) : null}

      {!handled && entry.type === "project" && entry.note ? (
        <p className="m-0 text-[12px] text-tx-2">{entry.note}</p>
      ) : null}
      {!handled && entry.type === "none" ? (
        <p className="m-0 text-[12px] text-tx-2">{entry.reason}</p>
      ) : null}
      {!handled && unreachable.length > 0 ? (
        <p className="m-0 text-[12px] break-all text-tx-2">
          不在项目列表里，没有可打开的项目页：{unreachable.join("、")}
        </p>
      ) : null}

      {picker ? (
        <fieldset
          data-picker={f.id}
          className="m-0 flex flex-wrap items-center gap-1.5 border-0 p-0"
        >
          <legend className="float-left mr-1 text-[12px] text-tx-2">{picker.legend}</legend>
          {picker.projects.map((p) => (
            <Button
              key={p}
              size="sm"
              title={writes(entry) && writeBlock ? writeBlock : p}
              disabled={props.busy || (writes(entry) && writeBlock !== null)}
              onClick={() => props.onProject(p)}
            >
              {projectName(p)}
            </Button>
          ))}
          {picker.global ? (
            <Button size="sm" onClick={props.onGlobal}>
              全局页
            </Button>
          ) : null}
        </fieldset>
      ) : null}

      {!handled && writes(entry) && writeBlock && entry.type !== "adopt" ? (
        <p className="m-0 text-[12px] text-tx-2">{writeBlock}</p>
      ) : null}
      {!handled && f.foot ? <p className="m-0 text-[11.5px] text-tx-3">{f.foot}</p> : null}
    </div>
  );
}

/** 去哪里要再选一次时的选项。 */
function choices(entry: Entry, reachable: (id: string) => boolean) {
  if (entry.type === "modal" && entry.projects.length > 1) {
    return { legend: "选一个项目处理", projects: entry.projects, global: false };
  }
  if (entry.type === "global" && entry.projects.length > 0) {
    return { legend: "选去哪里看", projects: entry.projects.filter(reachable), global: true };
  }
  if (entry.type === "project") {
    const projects = entry.projects.filter(reachable);
    if (entry.alsoGlobal || projects.length > 1) {
      return { legend: "选一个项目查看", projects, global: entry.alsoGlobal };
    }
  }
  return null;
}
