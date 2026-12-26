import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { NoticeRow } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { CardBox } from "@/components/ui/Card";
import { EmptyState } from "@/components/ui/EmptyState";
import { combineQueries, QueryState } from "@/components/ui/QueryState";
import { kernel } from "@/ipc/commands";
import { useProjects } from "@/ipc/queries";
import type { ProjectSummary } from "@/ipc/types";
import { useModals } from "@/state/modals";
import { useUi } from "@/state/ui";
import {
  USAGE_UNREAD_REASON,
  UsageUnreadNotice,
  usageBasis,
  useCrossToolUsage,
} from "../workflow/crossToolUsage";
import { showWritten } from "../workflow/success";
import { PlanDialog } from "./planFlow";

export function DemoteModal({
  assets,
  title,
  onClose,
}: {
  assets: string[];
  title: string;
  onClose: () => void;
}) {
  const openModal = useModals((s) => s.openModal);
  const tool = useUi((s) => s.globalTool);
  // 人点过的勾选框单独记：没点过的跟着合并后的名单走。
  const [picked, setPicked] = useState<Record<string, boolean>>({});

  // 下沉按名字从各工具的全局层移除技能和 MCP 服务，两类的使用记录都算。
  const usage = useCrossToolUsage(
    tool,
    (r) =>
      r.kind !== "instruction" &&
      (assets.includes(r.name) || r.members.some((m) => assets.includes(m))),
  );
  // 按路径认，名称会重。
  const used = (p: ProjectSummary) => usage.used.some((u) => u.path === p.path);
  const projectsQuery = useProjects();
  const candidates = projectsQuery.data?.filter((p) => p.registered || used(p));
  const ids = candidates?.map((p) => p.id);
  const unregisteredQuery = useQuery({
    queryKey: ["unregistered-targets", ids],
    queryFn: () => kernel.unregisteredTargets(ids ?? []),
    enabled: ids !== undefined,
    retry: false,
    gcTime: 0,
  });

  const unregistered = new Set(unregisteredQuery.data);
  const loaded = candidates !== undefined && unregisteredQuery.data !== undefined;
  const connected = loaded ? candidates.filter((p) => !unregistered.has(p.id)) : [];
  const selectable = connected.filter((p) => !p.missing);
  const targets = selectable.filter((p) => picked[p.id] ?? used(p));
  const targetRoots = targets.map((p) => p.id);
  const needsConnect = loaded ? candidates.filter((p) => unregistered.has(p.id) && used(p)) : [];
  const gone = connected.filter((p) => p.missing && used(p));
  const unknown = loaded
    ? usage.used.filter((u) => !projectsQuery.data?.some((p) => p.path === u.path))
    : [];

  const notReady = usage.blocked
    ? USAGE_UNREAD_REASON
    : !loaded
      ? "项目列表还没读到"
      : !usage.complete
        ? "使用记录还没读到"
        : selectable.length === 0
          ? "没有可以写入的项目"
          : targetRoots.length === 0
            ? "至少勾选一个项目"
            : null;

  const toggle = (id: string) => setPicked({ ...picked, [id]: !targetRoots.includes(id) });

  return (
    <PlanDialog
      title={`下沉到在用项目 · ${title}`}
      planKey={["demote", assets, targetRoots]}
      getPlan={() => kernel.planDemoteGlobal(assets, targetRoots)}
      notReady={notReady}
      primaryLabel={targetRoots.length > 0 ? `下沉到 ${targetRoots.length} 个项目` : "下沉"}
      failureSubject={`下沉 ${title} 失败`}
      scope={{ kind: "demote" }}
      onApplied={(applied, plan) =>
        showWritten(
          `已把 ${title} 下沉到 ${targets.map((p) => p.name).join("、")} 并移出全局`,
          applied,
          plan,
        )
      }
      onClose={onClose}
    >
      <p className="m-0 text-[12.5px] text-tx-1">
        把 {assets.length} 项写进所选项目的清单，并从全局层移除；未收录的先收录。
      </p>
      <p className="m-0 text-[11.5px] text-tx-3">{usageBasis(usage)}</p>
      <UsageUnreadNotice usage={usage} />
      <QueryState
        query={combineQueries(projectsQuery, unregisteredQuery)}
        loadingText="正在读取项目…"
        errorTitle="读取项目列表失败"
      >
        {() => (
          <CardBox>
            {selectable.length === 0 ? (
              <EmptyState title="还没有已接入的项目" className="py-2" />
            ) : (
              selectable.map((p) => (
                <label key={p.id} className="flex items-baseline gap-2 text-[12.5px] text-tx-1">
                  <input
                    type="checkbox"
                    checked={targetRoots.includes(p.id)}
                    onChange={() => toggle(p.id)}
                  />
                  <span className="font-medium">{p.name}</span>
                  <code className="min-w-0 break-all font-mono text-[12px] text-tx-3">
                    {p.path}
                  </code>
                  {used(p) ? <span className="text-[11.5px] text-tx-3">近 30 天用过</span> : null}
                </label>
              ))
            )}
          </CardBox>
        )}
      </QueryState>
      {needsConnect.length > 0 ? (
        <NoticeRow tone="info">
          <div>下面的项目近 30 天用过它，但没接入方寸，写不进清单：</div>
          {needsConnect.map((p) => (
            <div key={p.id} className="mt-1 flex flex-wrap items-center gap-2">
              <span className="font-medium">{p.name}</span>
              <code className="break-all font-mono text-[12px] text-tx-2">{p.path}</code>
              <Button
                size="sm"
                aria-label={`先接入 ${p.name}`}
                onClick={() =>
                  openModal({
                    kind: "onboard",
                    projectRoot: p.id,
                    projectName: p.name,
                    projectPath: p.path,
                  })
                }
              >
                先接入
              </Button>
            </div>
          ))}
        </NoticeRow>
      ) : null}
      {gone.length > 0 ? (
        <NoticeRow tone="warn">
          目录已不存在，不写入：{gone.map((p) => `${p.name}（${p.path}）`).join("、")}
        </NoticeRow>
      ) : null}
      {unknown.length > 0 ? (
        <NoticeRow tone="warn">
          以下项目用过它，但不在项目列表里，不写入：
          {unknown.map((u) => `${u.name}（${u.path}）`).join("、")}
        </NoticeRow>
      ) : null}
    </PlanDialog>
  );
}
