import { kernel } from "@/ipc/commands";
import type { AssetKind, ChangePlan } from "@/ipc/types";
import type { WriteResult } from "@/state/modals";
import { showWritten } from "../workflow/success";
import { PlanDialog } from "./planFlow";

/** 这份计划会对磁盘做什么。软链只在计划里真的写了软链时才提。 */
function describe(plan: ChangePlan | undefined, assetKind: AssetKind | undefined): string {
  const links = plan?.changes.some((c) => c.detail.includes("软链")) ?? false;
  if (!links && assetKind === "mcp") {
    // 内核写明配置不动时，明文还留在原处。
    const plaintextStays =
      plan?.writesKeychain && plan.notes.some((n) => n.text.includes("配置原样不动"));
    return plaintextStays
      ? "把这个 MCP 服务的配置存进本机资产库。明文密钥另存一份进钥匙串，配置文件里原来的明文还在。"
      : "把这个 MCP 服务的配置存进本机资产库。";
  }
  if (links) {
    return "内容存进本机资产库；清单里标明的位置换成指向资产库的软链，原有文件先留快照。";
  }
  return plan && plan.changes.length > 0
    ? "内容存进本机资产库，原有文件保留在原位置。"
    : "内容存进本机资产库。";
}

export function BackupKeepModal({
  asset,
  findingId,
  assetKind,
  projectRoot,
  onClose,
  onApplied,
}: {
  asset: string;
  findingId?: string | null;
  assetKind?: AssetKind;
  projectRoot?: string | null;
  onClose: () => void;
  onApplied?: (result: WriteResult) => void;
}) {
  return (
    <PlanDialog
      title={`收录 ${asset} 到资产库`}
      planKey={["adopt", asset, findingId ?? null, projectRoot ?? null]}
      getPlan={() => {
        if (findingId) return kernel.planFinding(findingId);
        if (projectRoot) return kernel.planAdoptInProject(asset, projectRoot);
        return kernel.planAdopt(asset, true);
      }}
      primaryLabel="收录"
      failureSubject={`收录 ${asset} 失败`}
      scope={{ kind: "adopt" }}
      onApplied={(applied, plan) => {
        const result = showWritten(`已收录 ${asset} 到资产库`, applied, plan);
        onApplied?.(result);
      }}
      onClose={onClose}
    >
      {(plan) => <p className="m-0 text-[12.5px] text-tx-1">{describe(plan, assetKind)}</p>}
    </PlanDialog>
  );
}
