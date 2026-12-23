import { useQueries } from "@tanstack/react-query";
import { useState } from "react";
import { NoticeRow } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { ChoiceCard } from "@/components/ui/Card";
import { ModalDialog } from "@/components/ui/Dialog";
import { combineQueries, QueryState } from "@/components/ui/QueryState";
import type { ProjectUse } from "@/ipc/bindings/ProjectUse";
import { kernel } from "@/ipc/commands";
import { keys, useProjects, useTools } from "@/ipc/queries";
import { agentDisplayName, errorText } from "@/lib/format";
import type { WriteResult } from "@/state/modals";
import { useUi } from "@/state/ui";
import { PlanSection, usePlanWrite } from "./planWrite";
import { showWritten } from "./success";

export interface ConflictModalProps {
  projectRoot: string;
  asset: string;
  itemName: string;
  globalVer?: string | null;
  projectVer?: string | null;
  onClose: () => void;
  onApplied?: (result: WriteResult) => void;
}

/** 技能的同名冲突：移出全局层（在用的项目写进清单），或移除本项目那一份。 */
export function ConflictModal({
  projectRoot,
  asset,
  itemName,
  globalVer,
  projectVer,
  onClose,
  onApplied,
}: ConflictModalProps) {
  const tool = useUi((s) => s.tool);
  const toolsQuery = useTools();
  const projectsQuery = useProjects();
  const [pick, setPick] = useState<"move" | "drop-project">("move");

  // 移出全局影响所有工具，在用项目名单要合并每个检测到的工具的记录。第一个是当前工具。
  const toolIds = [
    ...new Set([tool, ...(toolsQuery.data ?? []).filter((t) => t.detected).map((t) => t.id)]),
  ];
  const overviews = useQueries({
    queries: toolIds.map((id) => ({
      queryKey: keys.globalOverview(id),
      queryFn: () => kernel.globalOverview(id),
    })),
  });
  const globalQuery = overviews[0] as (typeof overviews)[number];

  const overview = globalQuery.data;
  const projects = projectsQuery.data;
  const matching = (data: typeof overview) =>
    data?.rows.filter((r) => r.name === asset || r.members.includes(asset)) ?? [];
  const named = matching(overview);
  const row = named.find((r) => r.kind === "skill");
  const isMcp = !row && named.some((r) => r.kind === "mcp");
  // 读的过程中、读失败时都不出计划。
  const settled = (q: { data: unknown; isError: boolean; isFetching: boolean }) =>
    q.data !== undefined && !q.isError && !q.isFetching;
  const known = settled(globalQuery) && settled(projectsQuery);
  // 名单决定移出时写进谁的清单：少读一个工具就可能让它用过的项目丢掉这个 skill。
  const usageKnown = known && settled(toolsQuery) && overviews.every(settled);
  const unread = toolIds.filter((_, i) => overviews[i]?.isError);
  const unreadError = overviews.find((q) => q.isError)?.error ?? toolsQuery.error;
  const blocked = toolsQuery.isError || unread.length > 0;
  const noRecords = toolIds.filter((_, i) =>
    overviews[i]?.data?.rows.some((r) => r.status === "no-usage-data"),
  );

  // 在用全局这一份的项目（同一项目只算一次）：接入了的写进它们的清单，其余写不进去。
  const used = new Map<string, ProjectUse>();
  for (const q of overviews) {
    for (const r of matching(q.data).filter((r) => r.kind === "skill")) {
      for (const u of r.usage) if (u.mark === "used") used.set(u.path, u);
    }
  }
  const others = [...used.values()]
    .map((u) => ({ usage: u, project: projects?.find((p) => p.path === u.path) }))
    .filter((u) => u.project?.id !== projectRoot);
  const moveTo = others.flatMap((u) =>
    u.project?.registered && !u.project.missing ? [u.project.id] : [],
  );
  const gone = others
    .filter((u) => u.project?.registered && u.project.missing)
    .map((u) => `${u.usage.name}（${u.usage.path}）`);
  const unmanaged = others.filter((u) => !u.project?.registered).map((u) => u.usage.name);

  const flow = usePlanWrite({
    inputs:
      (pick === "move" ? usageKnown : known) && !isMcp
        ? [projectRoot, asset, pick, pick === "move" ? moveTo : []]
        : null,
    load: () => {
      if (pick === "drop-project") {
        return kernel.planSync(projectRoot, [{ op: "remove", kind: "skill", name: asset }]);
      }
      if (moveTo.length > 0) return kernel.planDemoteGlobal([asset], moveTo);
      return kernel.planAdoptAndRemoveGlobal({ type: "all-full-tools" }, [
        { kind: "skill", name: asset },
      ]);
    },
    choiceKey: pick,
    subject: `解决 ${itemName} 的同名冲突失败`,
    scope: { projects: [projectRoot, ...moveTo], kind: "finding" },
    onClose,
    onApplied: (applied, plan) => {
      const result = showWritten(
        pick === "move" ? `已把全局层的 ${itemName} 移出` : `已移除本项目的 ${itemName}`,
        applied,
        plan,
      );
      onApplied?.(result);
    },
  });

  const globalLabel = globalVer ?? row?.version;
  // 来源相同的项合成一行时，使用记录是整组的。
  const usedWhat = row && row.count > 1 ? `这一组（${row.name}）` : "它";
  const version = (v: string | null | undefined) => (v ? `（${v}）` : "");

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open && !flow.submitting) onClose();
      }}
      title={`解决同名冲突 · ${itemName}`}
      subtitle={`全局层${version(globalLabel)}和本项目${version(projectVer)}都有 ${itemName}`}
      footerLeft={flow.consequence()}
      footerRight={
        <Button disabled={flow.submitting} onClick={onClose}>
          取消
        </Button>
      }
      primaryAction={flow.primaryAction(
        "确认解决",
        isMcp
          ? "这里不处理 MCP 服务"
          : pick === "move" && blocked
            ? "有工具的使用记录读不到，不能移出全局"
            : null,
      )}
      error={flow.error}
    >
      <QueryState
        query={combineQueries(globalQuery, projectsQuery)}
        loadingText="正在读取全局层和项目列表…"
        errorTitle="读取全局层和项目列表失败"
      >
        {() =>
          isMcp ? (
            <NoticeRow tone="warn">
              全局层的 {itemName} 是 MCP 服务。这里只处理技能的同名冲突，没有改动任何文件。
            </NoticeRow>
          ) : (
            <>
              {blocked ? (
                <NoticeRow
                  tone="danger"
                  role="alert"
                  action={
                    <Button
                      size="sm"
                      onClick={() => {
                        if (toolsQuery.isError) void toolsQuery.refetch();
                        for (const q of overviews) if (q.isError) void q.refetch();
                      }}
                    >
                      重试
                    </Button>
                  }
                >
                  读不到
                  {toolsQuery.isError
                    ? "本机工具列表"
                    : ` ${unread.map(agentDisplayName).join("、")} 的使用记录`}
                  （{errorText(unreadError)}）。不知道还有哪些项目在用它，现在不能移出全局。
                </NoticeRow>
              ) : null}
              <fieldset
                disabled={flow.submitting}
                className="m-0 flex flex-col gap-[7px] border-0 p-0"
              >
                <legend className="sr-only">处理方式</legend>
                <ChoiceCard
                  radioName="conflict-pick"
                  selected={pick === "move"}
                  onClick={() => setPick("move")}
                >
                  <div className="min-w-0">
                    <div className="text-[13px] font-semibold text-tx-1">
                      把全局层那一份{version(globalLabel)}移出全局（推荐）
                    </div>
                    <div className="mt-0.5 text-[12px] text-tx-2">
                      本项目用自己的那一份。先收录进资产库再移出，其他项目不再从全局层读到它。
                      {usageKnown && moveTo.length > 0
                        ? `近 30 天用到${usedWhat}的 ${moveTo.length} 个已接入项目，会把 ${itemName} 写进各自的清单。`
                        : ""}
                      {usageKnown && unmanaged.length > 0
                        ? `用到但没接入的项目不会写入，移出后读不到：${unmanaged.join("、")}。`
                        : ""}
                    </div>
                    {usageKnown && gone.length > 0 ? (
                      <div className="mt-0.5 text-[12px] text-warn">
                        目录已不存在，不写入：{gone.join("、")}
                      </div>
                    ) : null}
                    <div className="mt-0.5 text-[11.5px] text-tx-3">
                      {toolIds.length > 1
                        ? `用到它的项目按 ${toolIds.map(agentDisplayName).join("、")} 的记录合起来判断。`
                        : `用到它的项目按 ${agentDisplayName(tool)} 的记录判断。`}
                      {noRecords.length > 0
                        ? `${noRecords.map(agentDisplayName).join("、")} 没有近 30 天的使用记录，查不到哪些项目用到它。`
                        : ""}
                    </div>
                  </div>
                </ChoiceCard>
                <ChoiceCard
                  radioName="conflict-pick"
                  selected={pick === "drop-project"}
                  onClick={() => setPick("drop-project")}
                >
                  <div className="min-w-0">
                    <div className="text-[13px] font-semibold text-tx-1">
                      保留全局层，移除本项目那一份
                    </div>
                    <div className="mt-0.5 text-[12px] text-tx-2">
                      从本项目的清单里去掉 {itemName} 并删除项目里的副本，本项目改读全局层
                      {version(globalLabel)}。
                    </div>
                  </div>
                </ChoiceCard>
              </fieldset>
              <PlanSection flow={flow} />
            </>
          )
        }
      </QueryState>
    </ModalDialog>
  );
}
