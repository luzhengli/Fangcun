import { kernel } from "@/ipc/commands";
import type { ChangePlan } from "@/ipc/types";
import { showWritten } from "../workflow/success";
import { PlanDialog } from "./planFlow";

/** 计划里有提醒时，内核列的是没换回的位置。 */
const doneMessage = (plan: ChangePlan) =>
  plan.notes.some((n) => n.tone === "warning")
    ? "已换回实体文件，清单提示里列出的几处没有换回"
    : "已全部换回实体文件，现在可以卸载应用";

/** 卸载前把指向资产库的软链换回实体文件（6.1、V1-43），和 `fangcun eject` 同一份计划。 */
export function ReleaseAllModal({ onClose }: { onClose: () => void }) {
  return (
    <PlanDialog
      title="把软链换回实体文件"
      planKey={["release-all"]}
      getPlan={() => kernel.planReleaseAll()}
      primaryLabel="换回实体文件"
      failureSubject="换回实体文件失败"
      // 动到全局层和各个项目，全部重读。
      scope={{ kind: "rollback" }}
      onApplied={(applied, plan) => showWritten(doneMessage(plan), applied, plan)}
      onClose={onClose}
    >
      {(plan) =>
        plan?.changes.length === 0 ? (
          <p className="m-0 text-[12.5px] text-tx-1">
            全局层和各项目里没有指向资产库的软链，可以直接卸载应用。
          </p>
        ) : (
          <>
            <p className="m-0 text-[12.5px] text-tx-1">
              把全局层和各项目里指向资产库 ~/.fangcun
              的软链全部换成实体文件，内容不变。请在卸载前最后一步做；这里不卸载应用，也不删
              ~/.fangcun 和钥匙串条目。
            </p>
            <p className="m-0 text-[12.5px] text-tx-2">
              换完后再在方寸里同步，使用本机软链的项目会重新变成软链。
            </p>
          </>
        )
      }
    </PlanDialog>
  );
}
