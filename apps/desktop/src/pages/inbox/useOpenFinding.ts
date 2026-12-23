import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router";
import { kernel } from "@/ipc/commands";
import { keys, useTools } from "@/ipc/queries";
import type { Finding, ToolId } from "@/ipc/types";
import { projectPath, SHARED_PATH } from "@/shell/nav";
import { useModals, type WriteResult } from "@/state/modals";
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

  /** 当前工具读不到这一项时换一个读得到的：按当前、其余检测到的顺序找。 */
  const findTool = async (current: ToolId, has: (tool: ToolId) => Promise<boolean>) => {
    const others = (tools ?? []).filter((t) => t.detected && t.id !== current).map((t) => t.id);
    for (const tool of [current, ...others]) {
      try {
        if (await has(tool)) return tool;
      } catch {
        // 读取失败由要打开的页面或弹窗写原因。
        break;
      }
    }
    return current;
  };

  /** 弹窗按当前选中的工具读数据，打开之前先换到读得到的那个。 */
  const switchTool = async (has: (tool: ToolId) => Promise<boolean>) => {
    const current = useUi.getState().tool;
    const tool = await findTool(current, has);
    if (tool !== current) useUi.getState().setTool(tool);
  };

  const readContext = (project: string, tool: ToolId) =>
    client.fetchQuery({
      queryKey: keys.effectiveContext(project, tool),
      queryFn: () => kernel.effectiveContext(project, tool),
    });

  const readGlobal = (tool: ToolId) =>
    client.fetchQuery({
      queryKey: keys.globalOverview(tool),
      queryFn: () => kernel.globalOverview(tool),
    });

  /** 一次只做一件要先读数据的事；读取期间离开了收件箱就不再往下走。 */
  const probe = async (id: string, run: () => Promise<() => void>) => {
    if (probing.current) return;
    probing.current = true;
    setBusyId(id);
    try {
      const then = await run();
      if (mounted.current) then();
    } finally {
      probing.current = false;
      setBusyId(null);
    }
  };

  const openProjectModal = (
    f: Finding,
    modal: ProjectModal,
    asset: string,
    project: string,
    onApplied: (result: WriteResult) => void,
  ) =>
    probe(f.id, async () => {
      if (modal === "conflict") {
        if (f.tool) useUi.getState().setTool(f.tool);
        else {
          // 要停在真的冲突的工具上：全局那一份没被项目层盖过（生效或两份都加载）。
          await switchTool(async (tool) => {
            const copies = (await readContext(project, tool)).items.filter(
              (i) => i.kind === "skill" && i.name === asset,
            );
            return (
              copies.some((i) => i.scope === "global" && i.state !== "overridden") &&
              copies.some((i) => i.scope !== "global")
            );
          });
        }
      } else {
        await switchTool(async (tool) =>
          (await readContext(project, tool)).items.some(
            (i) => i.name === asset && Boolean(modal === "drift" ? i.drift : i.update),
          ),
        );
      }
      return () =>
        openModal({ kind: modal, projectRoot: project, asset, itemName: asset, onApplied });
    });

  /**
   * 超长指令文件没有给工具时（几个工具都截断），当前工具未必读得到这个文件，
   * 换到读得到那一行的工具再过去。`project` 不传表示全局层。
   */
  const toTruncated = (f: Finding, project?: string) =>
    probe(f.id, async () => {
      if (project !== undefined) {
        await switchTool(async (tool) =>
          (await readContext(project, tool)).items.some((i) => i.truncated && i.name === f.asset),
        );
        return () => toProject(project);
      }
      const tool = await findTool(useUi.getState().globalTool, async (t) =>
        (await readGlobal(t)).rows.some(
          (r) => r.kind === "instruction" && f.locations.some((l) => l.path === r.location),
        ),
      );
      return () => toGlobal(tool);
    });

  /** 不用再选就能打开的写入弹窗。 */
  const openWrite = (f: Finding, entry: Entry, onApplied: (result: WriteResult) => void) => {
    if (entry.type === "secret") {
      openModal({ kind: "secret-migrate", findingId: f.id, title: f.title, onApplied });
    } else if (entry.type === "adopt") {
      openModal({
        kind: "backup-keep",
        asset: entry.asset,
        location: f.locations[0]?.path ?? "",
        findingId: f.id,
        assetKind: f.kind,
        onApplied,
      });
    }
  };

  return { busyId, openWrite, openProjectModal, toTruncated, toLibrary, toGlobal, toProject };
}
