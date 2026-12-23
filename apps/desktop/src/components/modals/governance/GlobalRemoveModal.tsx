import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { kernel } from "@/ipc/commands";
import { invalidateAfterWrite } from "@/ipc/queries";
import type { ToolId } from "@/ipc/types";
import type { GlobalRemoveSelection } from "@/state/modals";
import { PlanDialog, useAnnounceWrite } from "./planFlow";

export function GlobalRemoveModal({
  tool,
  items,
  onClose,
}: {
  tool: ToolId;
  items: GlobalRemoveSelection[];
  onClose: () => void;
}) {
  const client = useQueryClient();
  const announce = useAnnounceWrite();
  const [scopeMode, setScopeMode] = useState<"single" | "all">("single");

  const refs = items.flatMap((it) =>
    (it.members.length > 0 ? it.members : [it.name]).map((name) => ({ kind: it.kind, name })),
  );
  const shared = items.find(
    (it) => Boolean(it.sharedDir) || it.location.includes("~/.agents/skills"),
  );

  return (
    <PlanDialog
      title={`移出全局 · ${items.length} 项`}
      planKey={["global-remove", scopeMode, tool, refs]}
      getPlan={() =>
        kernel.planAdoptAndRemoveGlobal(
          scopeMode === "all" ? { type: "all-full-tools" } : { type: "single-tool", tool },
          refs,
        )
      }
      primaryLabel={`确认移出 ${items.length} 项`}
      failureSubject="移出全局失败"
      extraWarnings={(plan) =>
        plan && shared && !plan.notes.some((n) => n.text.includes("共享"))
          ? [
              `所选项里有放在共享目录 ${shared.sharedDir ?? "~/.agents/skills/"} 的；多个工具读同一份，移出后它们都不再全局加载。`,
            ]
          : []
      }
      onApplied={(applied, plan) => {
        onClose();
        void invalidateAfterWrite(client, { kind: "global" });
        announce(`已移出全局 ${items.length} 项`, applied, plan);
      }}
      onClose={onClose}
    >
      <p className="m-0 text-[12.5px] text-tx-1">没收录的先存进资产库；只改全局层，不动项目。</p>
      <div className="flex flex-wrap items-center gap-4 text-[12px] text-tx-2">
        <label className="inline-flex items-center gap-1.5">
          <input
            type="radio"
            name="rm-scope"
            checked={scopeMode === "single"}
            onChange={() => setScopeMode("single")}
          />
          <span>仅移出当前查看工具</span>
        </label>
        <label className="inline-flex items-center gap-1.5">
          <input
            type="radio"
            name="rm-scope"
            checked={scopeMode === "all"}
            onChange={() => setScopeMode("all")}
          />
          <span>从全部受支持工具全局层一并移出</span>
        </label>
      </div>
    </PlanDialog>
  );
}
