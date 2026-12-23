import type { SemanticTone } from "@/components/ui/Badge";
import { FileChangeLine } from "@/components/ui/Card";
import type { ActivityRecord } from "@/ipc/types";

/** 6.7「状态」表。 */
export function statusOf(record: ActivityRecord): { tone: SemanticTone; label: string } {
  switch (record.status) {
    case "applied":
      return { tone: record.kind === "rollback" ? "muted" : "ok", label: "已应用" };
    case "pending":
      return { tone: record.kind === "updatable" ? "info" : "warn", label: "待处理" };
    case "failed":
      return { tone: "danger", label: "失败" };
    case "rolled-back":
      return { tone: "muted", label: "已回滚" };
    case "recorded":
      return { tone: "muted", label: "已记录" };
    case "read-only":
      return { tone: "muted", label: "只读" };
  }
}

/** 快照号：跨范围的写全，超过三个写第一个加数量，没写文件的写「—」。 */
export function snapshotText(record: ActivityRecord): string {
  const ids = record.snapshots.map((s) => s.id);
  if (ids.length === 0) return record.snapshot === null ? "—" : `#${record.snapshot}`;
  if (ids.length > 3) return `#${ids[0]} 等 ${ids.length} 个`;
  return ids.map((id) => `#${id}`).join(" · ");
}

const FILE_OP = {
  add: { badge: "add", label: "新增" },
  modify: { badge: "mod", label: "修改" },
  remove: { badge: "del", label: "删除" },
} as const;

/** 一条记录的明细：说明、写入了哪些文件、命令行。 */
export function RecordDetail({ record }: { record: ActivityRecord }) {
  const wrote = record.snapshots.length > 0 || record.snapshot !== null;
  return (
    <div className="flex flex-col gap-2 border-t border-line px-3.5 py-2.5 text-[12px]">
      {record.summary ? <p className="m-0 text-tx-2">{record.summary}</p> : null}
      <div className="font-semibold text-tx-1">{wrote ? "写入了哪些文件" : "涉及的文件"}</div>
      {record.files.length === 0 ? (
        <div className="text-tx-3">这条记录没有列出文件。</div>
      ) : (
        <ul className="m-0 flex list-none flex-col gap-1 p-0">
          {record.files.map((f) => (
            <li key={`${f.op}:${f.path}:${f.note}`}>
              {f.op === "read" ? (
                <div className="flex items-baseline gap-2">
                  <span className="shrink-0 rounded-[4px] bg-fill-2 px-[5px] text-[11px] font-semibold text-tx-2">
                    只读
                  </span>
                  <code className="break-all font-mono text-tx-1">{f.path}</code>
                  {f.note ? <span className="text-tx-2">{f.note}</span> : null}
                </div>
              ) : (
                <FileChangeLine
                  op={FILE_OP[f.op].badge}
                  opLabel={FILE_OP[f.op].label}
                  path={f.path}
                  detail={f.note ?? undefined}
                />
              )}
            </li>
          ))}
        </ul>
      )}
      {record.command ? (
        <div className="flex flex-col gap-0.5 rounded-sm border border-line bg-code px-2.5 py-1.5 font-mono">
          <code className="break-all text-tx-1">$ {record.command}</code>
          {record.output ? (
            <code className="break-all whitespace-pre-wrap text-tx-3">{record.output}</code>
          ) : null}
        </div>
      ) : null}
      {record.revertHint ? (
        <div className="text-tx-2">
          回退命令：<code className="break-all font-mono text-tx-1">{record.revertHint}</code>
        </div>
      ) : null}
    </div>
  );
}
