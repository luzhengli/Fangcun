import { useMemo, useState } from "react";
import { useLocation, useNavigate } from "react-router";
import { Kbd } from "@/components/ui/Badge";
import { ChoiceCard } from "@/components/ui/Card";
import { ModalDialog } from "@/components/ui/Dialog";
import { SearchInput } from "@/components/ui/SearchInput";
import { useCheckup, useProjects, useReadOnly } from "@/ipc/queries";
import { INBOX_PATH, projectPath, SHARED_PATH, TIMEMACHINE_PATH } from "@/shell/nav";
import { useModals } from "@/state/modals";
import { useUi } from "@/state/ui";

interface PaletteCommand {
  id: string;
  title: string;
  desc: string;
  shortcut?: string;
  disabled?: boolean;
  run: () => void;
}

/** ⌘K 快捷命令与全局搜索面板（不含已移除的多工具并排对比入口）。 */
export function CommandPalette() {
  const open = useUi((s) => s.paletteOpen);
  const setOpen = useUi((s) => s.setPaletteOpen);
  const setTool = useUi((s) => s.setTool);
  const setSettingsOpen = useUi((s) => s.setSettingsOpen);
  const openModal = useModals((s) => s.openModal);
  const readOnly = useReadOnly();
  const projects = (useProjects().data ?? []).filter((p) => p.registered);
  const pendingCount = (useCheckup().data?.findings ?? []).filter(
    (f) => f.status === "pending",
  ).length;
  const navigate = useNavigate();
  const location = useLocation();
  const [query, setQuery] = useState("");

  const currentProjectId = location.pathname.startsWith("/projects/")
    ? decodeURIComponent(location.pathname.slice("/projects/".length))
    : (projects[0]?.id ?? null);

  const commands = useMemo<PaletteCommand[]>(() => {
    const closeAnd = (fn: () => void) => () => {
      setOpen(false);
      setQuery("");
      fn();
    };
    const base: PaletteCommand[] = [
      {
        id: "add-asset",
        title: "添加技能或 MCP",
        desc: "从技能库、skills.sh、GitHub 或自定义 MCP 安装",
        disabled: readOnly,
        run: closeAnd(() => openModal({ kind: "add-asset", defaultProjectRoot: currentProjectId })),
      },
      {
        id: "switch-agy",
        title: "切换查看 Antigravity 配置",
        desc: "查看规则四态触发与共享技能目录",
        run: closeAnd(() => {
          setTool("antigravity");
          if (currentProjectId) navigate(projectPath(currentProjectId));
        }),
      },
      {
        id: "switch-claude",
        title: "切换查看 Claude Code 配置",
        desc: "查看当前项目的 Claude Code 上下文",
        run: closeAnd(() => {
          setTool("claude-code");
          if (currentProjectId) navigate(projectPath(currentProjectId));
        }),
      },
      {
        id: "switch-codex",
        title: "切换查看 Codex 配置",
        desc: "查看当前项目的 Codex 上下文",
        run: closeAnd(() => {
          setTool("codex");
          if (currentProjectId) navigate(projectPath(currentProjectId));
        }),
      },
      {
        id: "open-inbox",
        title: `打开收件箱（${pendingCount} 项待决定）`,
        desc: "处理本地修改、更新、冲突与密钥",
        run: closeAnd(() => navigate(INBOX_PATH)),
      },
      {
        id: "open-shared",
        title: "打开全局与技能库",
        desc: "给全局默认层瘦身或查看多版本",
        run: closeAnd(() => navigate(SHARED_PATH)),
      },
      {
        id: "open-tm",
        title: "打开时光机",
        desc: "查看历史快照与安全回滚",
        run: closeAnd(() => navigate(TIMEMACHINE_PATH)),
      },
      {
        id: "open-settings",
        title: "打开设置",
        desc: "调整外观、只读保护与快照保留",
        shortcut: "⌘,",
        run: closeAnd(() => setSettingsOpen(true)),
      },
    ];

    for (const p of projects) {
      base.push({
        id: `proj:${p.id}`,
        title: `切换到项目 · ${p.name}`,
        desc: p.path,
        run: closeAnd(() => navigate(projectPath(p.id))),
      });
    }

    const q = query.trim().toLowerCase();
    if (!q) return base;
    return base.filter(
      (c) => c.title.toLowerCase().includes(q) || c.desc.toLowerCase().includes(q),
    );
  }, [
    currentProjectId,
    navigate,
    openModal,
    pendingCount,
    projects,
    query,
    readOnly,
    setOpen,
    setSettingsOpen,
    setTool,
  ]);

  return (
    <ModalDialog
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (!next) setQuery("");
      }}
      compact
      hideFooter
      title={
        <>
          <span>快捷命令</span>
          <Kbd>⌘K</Kbd>
        </>
      }
    >
      <SearchInput
        value={query}
        onChange={setQuery}
        autoFocus={open}
        placeholder="搜索项目、技能或快捷操作…"
        className="w-full"
      />
      <div className="flex flex-col gap-[7px]">
        {commands.map((cmd) => (
          <ChoiceCard as="button" key={cmd.id} disabled={cmd.disabled} onClick={cmd.run}>
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-1.5 text-[13px] font-semibold text-tx-1">
                <span>{cmd.title}</span>
                {cmd.shortcut ? <Kbd>{cmd.shortcut}</Kbd> : null}
              </div>
              <div className="mt-0.5 text-[12px] text-tx-2">{cmd.desc}</div>
            </div>
          </ChoiceCard>
        ))}
        {commands.length === 0 ? (
          <div className="py-4 text-center text-[12px] text-tx-3">没有匹配的快捷命令</div>
        ) : null}
      </div>
    </ModalDialog>
  );
}
