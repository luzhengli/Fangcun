import { useState } from "react";
import { NoticeRow } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { ChoiceCard } from "@/components/ui/Card";
import { ModalDialog } from "@/components/ui/Dialog";
import { combineQueries, QueryState } from "@/components/ui/QueryState";
import { kernel } from "@/ipc/commands";
import { useGlobalOverview, useProjects } from "@/ipc/queries";
import { agentDisplayName } from "@/lib/format";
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
  const globalQuery = useGlobalOverview(tool);
  const projectsQuery = useProjects();
  const [pick, setPick] = useState<"move" | "drop-project">("move");

  const overview = globalQuery.isPlaceholderData ? undefined : globalQuery.data;
  const projects = projectsQuery.data;
  const named = overview?.rows.filter((r) => r.name === asset || r.members.includes(asset)) ?? [];
  const row = named.find((r) => r.kind === "skill");
  const isMcp = !row && named.some((r) => r.kind === "mcp");
  // 在用项目名单决定移出时写进谁的清单：读的过程中、读失败时都不出计划。
  const known =
    Boolean(overview && projects) &&
    !globalQuery.isError &&
    !projectsQuery.isError &&
    !globalQuery.isFetching &&
    !projectsQuery.isFetching;

  // 在用全局这一份的项目：接入了的写进它们的清单，没接入的写不进去。
  const others = (row?.usage ?? [])
    .filter((u) => u.mark === "used")
    .map((u) => ({ usage: u, project: projects?.find((p) => p.path === u.path) }))
    .filter((u) => u.project?.id !== projectRoot);
  const moveTo = others.flatMap((u) => (u.project?.registered ? [u.project.id] : []));
  const unmanaged = others.filter((u) => !u.project?.registered).map((u) => u.usage.name);

  const flow = usePlanWrite({
    inputs: known && !isMcp ? [projectRoot, asset, pick, pick === "move" ? moveTo : []] : null,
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
      primaryAction={flow.primaryAction("确认解决", isMcp ? "这里不处理 MCP 服务" : null)}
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
                      {moveTo.length > 0
                        ? `近 30 天用到${usedWhat}的 ${moveTo.length} 个已接入项目，会把 ${itemName} 写进各自的清单。`
                        : ""}
                      {unmanaged.length > 0
                        ? `用到但没接入的项目不会写入，移出后读不到：${unmanaged.join("、")}。`
                        : ""}
                    </div>
                    <div className="mt-0.5 text-[11.5px] text-tx-3">
                      用到它的项目按 {agentDisplayName(tool)} 的记录判断。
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
