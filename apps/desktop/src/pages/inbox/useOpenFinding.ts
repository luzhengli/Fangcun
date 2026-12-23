import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router";
import { kernel } from "@/ipc/commands";
import { keys, useTools } from "@/ipc/queries";
import type { Finding, ToolId } from "@/ipc/types";
import { projectPath, SHARED_PATH } from "@/shell/nav";
import { useModals } from "@/state/modals";
import { useUi } from "@/state/ui";
import type { Entry, ProjectModal } from "./model";

/** 打开一条发现的入口：弹窗或页面。 */
export function useOpenFinding() {
  const client = useQueryClient();
  const navigate = useNavigate();
  const tools = useTools().data;
  const openModal = useModals((s) => s.openModal);
  const [busyId, setBusyId] = useState<string | null>(null);
  const probing = useRef(false);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const toLibrary = () => {
    useUi.getState().setSharedTab("library");
    navigate(SHARED_PATH);
  };

  const toGlobal = (tool?: ToolId) => {
    const ui = useUi.getState();
    ui.setSharedTab("global");
    if (tool) {
      ui.setGlobalTool(tool);
      ui.setTool(tool);
    }
    navigate(SHARED_PATH);
  };

  const toProject = (project: string, tool?: ToolId) => {
    if (tool) useUi.getState().setTool(tool);
    navigate(projectPath(project));
  };

  /** 弹窗按当前选中的工具读数据；当前工具读不到这一项时换到读得到的那个。 */
  const switchTool = async (has: (tool: ToolId) => Promise<boolean>) => {
    const current = useUi.getState().tool;
    const others = (tools ?? []).filter((t) => t.detected && t.id !== current).map((t) => t.id);
    for (const tool of [current, ...others]) {
      try {
        if (await has(tool)) {
          if (tool !== current) useUi.getState().setTool(tool);
          return;
        }
      } catch {
        // 读取失败由弹窗自己写原因。
        return;
      }
    }
  };

  const openProjectModal = async (
    f: Finding,
    modal: ProjectModal,
    asset: string,
    project: string,
    onOpen: () => void,
  ) => {
    if (probing.current) return;
    probing.current = true;
    setBusyId(f.id);
    try {
      if (modal === "conflict") {
        if (f.tool) useUi.getState().setTool(f.tool);
        else {
          await switchTool(async (tool) => {
            const overview = await client.fetchQuery({
              queryKey: keys.globalOverview(tool),
              queryFn: () => kernel.globalOverview(tool),
            });
            return overview.rows.some(
              (r) => r.kind === "skill" && (r.name === asset || r.members.includes(asset)),
            );
          });
        }
      } else {
        await switchTool(async (tool) => {
          const context = await client.fetchQuery({
            queryKey: keys.effectiveContext(project, tool),
            queryFn: () => kernel.effectiveContext(project, tool),
          });
          return context.items.some(
            (i) => i.name === asset && Boolean(modal === "drift" ? i.drift : i.update),
          );
        });
      }
      // 读取期间已经离开收件箱，就不再弹窗。
      if (!mounted.current) return;
      onOpen();
      openModal({ kind: modal, projectRoot: project, asset, itemName: asset });
    } finally {
      probing.current = false;
      setBusyId(null);
    }
  };

  /** 不用再选就能打开的写入弹窗。 */
  const openWrite = (f: Finding, entry: Entry) => {
    if (entry.type === "secret") {
      openModal({ kind: "secret-migrate", findingId: f.id, title: f.title });
    } else if (entry.type === "adopt") {
      openModal({
        kind: "backup-keep",
        asset: entry.asset,
        location: f.locations[0]?.path ?? "",
        findingId: f.id,
        assetKind: f.kind,
      });
    }
  };

  return { busyId, openWrite, openProjectModal, toLibrary, toGlobal, toProject };
}
