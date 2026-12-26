import { useQuery } from "@tanstack/react-query";
import { type KeyboardEvent, useEffect, useId, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router";
import { Kbd } from "@/components/ui/Badge";
import { cn } from "@/components/ui/cn";
import { ModalDialog } from "@/components/ui/Dialog";
import { EmptyState } from "@/components/ui/EmptyState";
import { QueryState } from "@/components/ui/QueryState";
import { SearchInput } from "@/components/ui/SearchInput";
import { kernel } from "@/ipc/commands";
import { keys, useCheckup, useProjects, useReadOnly, useReadOnlyReason } from "@/ipc/queries";
import type { AssetHit } from "@/ipc/types";
import { INBOX_PATH, projectPath, SHARED_PATH, TIMEMACHINE_PATH } from "@/shell/nav";
import { useModals } from "@/state/modals";
import { useUi } from "@/state/ui";

const PLACEHOLDER = "搜索资产、项目、动作…";

interface PaletteEntry {
  id: string;
  title: string;
  desc: string;
  /** 右侧灰字：快捷键，或 `↩` 会做什么。 */
  hint?: string;
  /** 有值时点不了，键盘跳过。 */
  disabledReason?: string;
  run: () => void;
}

/** ⌘K 命令面板（6.1）：搜资产、项目、动作，`↑↓` 选、`↩` 执行。 */
export function CommandPalette() {
  const open = useUi((s) => s.paletteOpen);
  const setOpen = useUi((s) => s.setPaletteOpen);

  // 输入法组字时的 Esc 只取消组字，不让弹窗跟着关掉。
  useEffect(() => {
    if (!open) return;
    const keepComposing = (event: globalThis.KeyboardEvent) => {
      if (event.key === "Escape" && isComposing(event)) event.stopPropagation();
    };
    window.addEventListener("keydown", keepComposing, true);
    return () => window.removeEventListener("keydown", keepComposing, true);
  }, [open]);

  return (
    <ModalDialog
      open={open}
      onOpenChange={setOpen}
      compact
      footerLeft="↑↓ 选择 · ↩ 打开 · Esc 关闭"
      title={
        <>
          <span>命令面板</span>
          <Kbd>⌘K</Kbd>
        </>
      }
    >
      {/* 弹窗关掉时卸载，输入和选中项随之清空。 */}
      <PaletteBody />
    </ModalDialog>
  );
}

/** Safari 在组字结束的那次回车上只给 `keyCode === 229`，不给 `isComposing`。 */
function isComposing(event: globalThis.KeyboardEvent): boolean {
  return event.isComposing || event.keyCode === 229;
}

function PaletteBody() {
  const setOpen = useUi((s) => s.setPaletteOpen);
  const setTool = useUi((s) => s.setTool);
  const setSettingsOpen = useUi((s) => s.setSettingsOpen);
  const setSharedTab = useUi((s) => s.setSharedTab);
  const openModal = useModals((s) => s.openModal);
  const readOnly = useReadOnly();
  const readOnlyReason = useReadOnlyReason("只读模式下不能添加");
  const projectsQuery = useProjects();
  const checkupQuery = useCheckup();
  // 一次取全部本机资产，在界面里筛；`market` 为假，输入内容不联网。
  const assetsQuery = useQuery({
    queryKey: keys.searchAssets("", false),
    queryFn: () => kernel.searchAssets("", false),
    staleTime: 0,
  });
  const navigate = useNavigate();
  const location = useLocation();
  const [query, setQuery] = useState("");
  const [activeId, setActiveId] = useState<string | null>(null);
  const listId = useId();
  const searchRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const projects = (projectsQuery.data ?? []).filter((p) => p.registered);
  const pathProjectId = location.pathname.startsWith("/projects/")
    ? decodeURIComponent(location.pathname.slice("/projects/".length))
    : null;
  const current = projects.find((p) => p.id === pathProjectId && !p.missing);
  const target = current ?? projects.find((p) => !p.missing);
  const pending = checkupQuery.data?.findings.filter((f) => f.status === "pending").length;
  const q = query.trim().toLowerCase();
  const matches = (...texts: string[]) => texts.some((t) => t.toLowerCase().includes(q));

  const closeAnd = (fn: () => void) => () => {
    setOpen(false);
    fn();
  };

  const showTool = (tool: "claude-code" | "codex" | "antigravity") =>
    closeAnd(() => {
      setTool(tool);
      if (target) navigate(projectPath(target.id));
    });

  const actions: PaletteEntry[] = [
    {
      id: "add-asset",
      title: "添加技能或 MCP",
      desc: "从技能库、skills.sh、GitHub 或自定义 MCP 安装",
      disabledReason: readOnly ? readOnlyReason : undefined,
      run: closeAnd(() => openModal({ kind: "add-asset", defaultProjectRoot: target?.id ?? null })),
    },
    {
      id: "switch-agy",
      title: "切换查看 Antigravity 配置",
      desc: "查看规则触发方式与共享技能目录",
      run: showTool("antigravity"),
    },
    {
      id: "switch-claude",
      title: "切换查看 Claude Code 配置",
      desc: "查看当前项目的 Claude Code 上下文",
      run: showTool("claude-code"),
    },
    {
      id: "switch-codex",
      title: "切换查看 Codex 配置",
      desc: "查看当前项目的 Codex 上下文",
      run: showTool("codex"),
    },
    {
      id: "open-inbox",
      title: pending === undefined ? "打开收件箱" : `打开收件箱（${pending} 项待处理）`,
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
      desc: "查看历史快照与回滚",
      run: closeAnd(() => navigate(TIMEMACHINE_PATH)),
    },
    {
      id: "open-settings",
      title: "打开设置",
      desc: "调整外观、只读模式与快照保留",
      hint: "⌘,",
      run: closeAnd(() => setSettingsOpen(true)),
    },
  ];

  const projectEntries: PaletteEntry[] = projects.map((p) => ({
    id: `project:${p.id}`,
    title: p.name,
    desc: p.path,
    run: closeAnd(() => navigate(projectPath(p.id))),
  }));

  // 能加进项目的打开添加弹窗；加不进的（来源未知、只读、还没有项目）到技能库里看。
  const assetEntry = (asset: AssetHit): PaletteEntry => {
    const add = !readOnly && target ? asset.add : null;
    const kind = asset.kind === "mcp" ? "MCP" : "技能";
    return {
      id: `asset:${asset.kind}:${asset.name}`,
      title: asset.name,
      desc: `${kind} · ${asset.source ?? (asset.add ? "本机技能库" : "来源未知")}`,
      hint: add ? (current ? `添加到 ${current.name}` : "添加到项目") : "在技能库查看",
      run: closeAnd(() => {
        if (add && target) {
          openModal({
            kind: "add-asset",
            defaultProjectRoot: target.id,
            defaultTab: "local",
            asset: add,
            assetKind: asset.kind,
          });
        } else {
          setSharedTab("library");
          navigate(`${SHARED_PATH}?asset=${encodeURIComponent(asset.name)}`);
        }
      }),
    };
  };

  const actionGroup = {
    label: "动作",
    entries: q ? actions.filter((a) => matches(a.title, a.desc)) : actions,
  };
  const projectGroup = {
    label: "项目",
    entries: q ? projectEntries.filter((p) => matches(p.title, p.desc)) : projectEntries,
  };
  // 没输入时不铺开整个资产库。
  const assetGroup = {
    label: "资产",
    entries: q ? (assetsQuery.data ?? []).filter((a) => matches(a.name)).map(assetEntry) : [],
  };
  const groups = (q ? [assetGroup, projectGroup, actionGroup] : [actionGroup, projectGroup]).filter(
    (g) => g.entries.length > 0,
  );

  const enabled = groups.flatMap((g) => g.entries).filter((e) => !e.disabledReason);
  const active = enabled.find((e) => e.id === activeId) ?? enabled[0];
  const domId = (id: string) => `${listId}-${id}`;
  const activeDomId = active ? domId(active.id) : undefined;

  // 结论只在读全了才下：资产或项目还没读到时不说「没有匹配」。
  const settled = projectsQuery.data !== undefined && (!q || assetsQuery.data !== undefined);

  useEffect(() => {
    const input = searchRef.current?.querySelector("input");
    if (!input) return;
    if (activeDomId) {
      input.setAttribute("aria-activedescendant", activeDomId);
      listRef.current
        ?.querySelector('[aria-selected="true"]')
        ?.scrollIntoView?.({ block: "nearest" });
    } else {
      input.removeAttribute("aria-activedescendant");
    }
  }, [activeDomId]);

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (!(event.target instanceof HTMLInputElement) || isComposing(event.nativeEvent)) return;
    if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const at = active ? enabled.indexOf(active) : 0;
      const next = enabled[at + (event.key === "ArrowDown" ? 1 : -1)];
      if (next) setActiveId(next.id);
    } else if (event.key === "Enter") {
      event.preventDefault();
      if (!event.repeat) active?.run();
    }
  };

  return (
    <>
      <div ref={searchRef} onKeyDownCapture={onKeyDown}>
        <SearchInput
          value={query}
          onChange={(value) => {
            setQuery(value);
            setActiveId(null);
          }}
          autoFocus
          placeholder={PLACEHOLDER}
          className="w-full"
        />
      </div>

      <QueryState
        query={projectsQuery}
        loadingText="正在读取项目列表…"
        errorTitle="读取项目列表失败"
        className="shrink-0 py-2"
      >
        {() => null}
      </QueryState>
      {q ? (
        <QueryState
          query={assetsQuery}
          loadingText="正在读取资产库…"
          errorTitle="读取资产库失败"
          className="shrink-0 py-2"
        >
          {() => null}
        </QueryState>
      ) : null}

      <div
        ref={listRef}
        role="listbox"
        aria-label="搜索结果"
        className="max-h-[min(400px,calc(100vh-260px))] min-h-0 overflow-y-auto"
      >
        {groups.map((group) => (
          // biome-ignore lint/a11y/useSemanticElements: 列表框里的分组只能用 role="group"。
          <div key={group.label} role="group" aria-label={group.label}>
            <div aria-hidden="true" className="px-2 pt-1.5 pb-0.5 text-[11px] text-tx-3">
              {group.label}
            </div>
            {group.entries.map((entry) => {
              const selected = entry === active;
              return (
                <button
                  key={entry.id}
                  id={domId(entry.id)}
                  type="button"
                  role="option"
                  tabIndex={-1}
                  aria-selected={selected}
                  disabled={Boolean(entry.disabledReason)}
                  onMouseMove={() => setActiveId(entry.id)}
                  onClick={entry.run}
                  className={cn(
                    "flex h-[30px] w-full items-center gap-2 rounded-sm border-0 bg-transparent px-2 text-left",
                    selected && "bg-fill-2",
                  )}
                >
                  <span
                    className={cn(
                      "max-w-[60%] shrink-0 truncate text-[13px]",
                      entry.disabledReason ? "text-tx-3" : "text-tx-1",
                    )}
                  >
                    {entry.title}
                  </span>
                  <span
                    title={entry.desc}
                    className="min-w-0 flex-1 truncate text-[12px] text-tx-3"
                  >
                    {entry.disabledReason ?? entry.desc}
                  </span>
                  {entry.hint ? (
                    <span className="max-w-[35%] shrink-0 truncate text-[11.5px] text-tx-3">
                      {entry.hint}
                    </span>
                  ) : null}
                </button>
              );
            })}
          </div>
        ))}
      </div>

      {groups.length === 0 && settled ? (
        <EmptyState title="没有匹配的资产或动作" className="py-4" />
      ) : null}
    </>
  );
}
