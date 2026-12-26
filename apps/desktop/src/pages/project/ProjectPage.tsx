import { type ReactNode, useMemo, useState } from "react";
import { useNavigate, useParams } from "react-router";
import { ClockIcon, FileCodeIcon, PlusIcon } from "@/components/Icons";
import { NoticeRow } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { AgentDropdown } from "@/components/ui/DropdownMenu";
import { QueryState } from "@/components/ui/QueryState";
import { SearchInput } from "@/components/ui/SearchInput";
import {
  useEffectiveContext,
  useProjects,
  useReadOnly,
  useReadOnlyReason,
  useTools,
} from "@/ipc/queries";
import type { ProjectSummary, ToolId } from "@/ipc/types";
import { buildAgentOptions } from "@/lib/format";
import { WelcomePage } from "@/pages/welcome/WelcomePage";
import { TIMEMACHINE_PATH } from "@/shell/nav";
import { PageHeader } from "@/shell/PageHeader";
import { useProjectDraft } from "@/state/drafts";
import { useModals } from "@/state/modals";
import { useUi } from "@/state/ui";
import { ApplyDock } from "./ApplyDock";
import type { FilterKind } from "./ContextList";
import { ContextTab } from "./ContextTab";
import { READ_ONLY_REASON } from "./itemModel";
import { ManifestTab } from "./ManifestTab";

function PageBody({ children }: { children: ReactNode }) {
  return (
    <div
      data-project-body=""
      className="px-6 pt-3.5 pb-[calc(var(--fc-dock-height,0px)+24px)] max-[960px]:px-3.5 max-[960px]:pt-3"
    >
      {children}
    </div>
  );
}

/**
 * 项目页（6.3）：
 * - 顶栏：项目名、路径、目标工具、清单与历史、唯一主按钮「添加」
 * - 正文是「生效上下文」或「清单」，读取中、失败、空各自写明
 * - 登记的目录不存在时只说明原因并给「移出管理列表」
 */
export function ProjectPage() {
  const { projectId } = useParams();
  const projectsQuery = useProjects();

  const projects = projectsQuery.data ?? [];
  const decodedParam = projectId ? decodeURIComponent(projectId) : undefined;
  const activeProject =
    (decodedParam
      ? projects.find((p) => p.id === decodedParam || p.name === decodedParam)
      : null) ?? projects.find((p) => p.registered);

  if (!activeProject) {
    // 只有读到了、确实没有接入的项目，才是欢迎页。
    if (projectsQuery.data !== undefined && !projectsQuery.isError) return <WelcomePage />;
    return (
      <div className="fc-scroll-pane relative min-h-0 flex-1 overflow-y-auto overflow-x-hidden">
        <PageHeader>
          <h1
            data-tauri-drag-region=""
            className="m-0 truncate text-[15px] font-semibold tracking-[-0.015em] text-tx-1 select-none"
          >
            项目
          </h1>
        </PageHeader>
        <PageBody>
          <QueryState
            query={projectsQuery}
            loadingText="正在读取项目列表…"
            errorTitle="读取项目列表失败"
            isEmpty={() => true}
          >
            {() => null}
          </QueryState>
        </PageBody>
      </div>
    );
  }

  // 页签、筛选、搜索和清单里没保存的编辑都只属于这一个项目，换项目整页重来。
  return (
    <ProjectView key={activeProject.id} activeProject={activeProject} projects={projectsQuery} />
  );
}

function ProjectView({
  activeProject,
  projects: projectsQuery,
}: {
  activeProject: ProjectSummary;
  projects: ReturnType<typeof useProjects>;
}) {
  const navigate = useNavigate();
  const toolsQuery = useTools();
  const readOnly = useReadOnly();
  const readOnlyReason = useReadOnlyReason(READ_ONLY_REASON);
  const tool = useUi((s) => s.tool);
  const setTool = useUi((s) => s.setTool);
  const openModal = useModals((s) => s.openModal);

  const [tab, setTab] = useState<"context" | "manifest">("context");
  const [filter, setFilter] = useState<FilterKind>("all");
  const [query, setQuery] = useState("");

  const missing = activeProject.missing;
  const contextQuery = useEffectiveContext(missing ? undefined : activeProject.id, tool);
  const draft = useProjectDraft(activeProject.id);
  const agentOptions = useMemo(() => buildAgentOptions(toolsQuery.data), [toolsQuery.data]);
  const ctx = missing ? undefined : contextQuery.data;

  const addBlocked = readOnly ? readOnlyReason : missing ? "项目目录不存在，不能添加" : undefined;

  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      <div className="fc-scroll-pane relative min-h-0 flex-1 overflow-y-auto overflow-x-hidden">
        <PageHeader
          right={
            <>
              <Button
                variant={tab === "manifest" ? "activeIcon" : "quiet"}
                size="icon"
                aria-pressed={tab === "manifest"}
                aria-label="清单文件"
                disabled={missing}
                title={tab === "manifest" ? "返回上下文视图" : "查看与编辑清单文件 fangcun.toml"}
                onClick={() => setTab((t) => (t === "manifest" ? "context" : "manifest"))}
              >
                <FileCodeIcon />
              </Button>
              <Button
                variant="quiet"
                size="icon"
                aria-label="本项目历史"
                title="查看本项目快照历史"
                onClick={() =>
                  navigate(`${TIMEMACHINE_PATH}?project=${encodeURIComponent(activeProject.id)}`)
                }
              >
                <ClockIcon />
              </Button>
              <Button
                variant="primary"
                disabled={Boolean(addBlocked)}
                title={addBlocked ?? "向当前项目添加技能或 MCP"}
                onClick={() =>
                  openModal({ kind: "add-asset", defaultProjectRoot: activeProject.id })
                }
              >
                <PlusIcon />
                <span>添加</span>
              </Button>
            </>
          }
          agentSlot={
            <AgentDropdown
              triggerId="project-agent-dropdown"
              align="end"
              value={tool}
              options={agentOptions}
              onChange={(next) => setTool(next as ToolId)}
            />
          }
          searchSlot={
            <SearchInput
              value={query}
              onChange={(val) => {
                setQuery(val);
                if (val && tab === "manifest") setTab("context");
              }}
              placeholder="筛选技能与 MCP…"
              className="w-full"
            />
          }
        >
          <div
            data-tauri-drag-region=""
            className="flex min-w-0 items-baseline gap-[9px] select-none"
          >
            <h1
              data-tauri-drag-region=""
              className="m-0 truncate text-[15px] font-semibold tracking-[-0.015em] text-tx-1"
            >
              {ctx?.projectName ?? activeProject.name}
            </h1>
            <span
              data-tauri-drag-region=""
              title={ctx?.projectPath ?? activeProject.path}
              className="max-w-[180px] truncate font-mono text-[11.5px] text-tx-3 max-[1160px]:hidden"
            >
              {ctx?.projectPath ?? activeProject.path}
            </span>
          </div>
        </PageHeader>

        <PageBody>
          <QueryState
            query={projectsQuery}
            loadingText="正在读取项目列表…"
            errorTitle="读取项目列表失败"
          >
            {() =>
              missing ? (
                <NoticeRow
                  tone="warn"
                  role="status"
                  action={
                    activeProject.registered ? (
                      <Button
                        size="sm"
                        variant="danger"
                        disabled={readOnly}
                        title={readOnly ? readOnlyReason : undefined}
                        onClick={() =>
                          openModal({
                            kind: "unregister",
                            projectRoot: activeProject.id,
                            projectName: activeProject.name,
                            projectPath: activeProject.path,
                          })
                        }
                      >
                        移出管理列表
                      </Button>
                    ) : undefined
                  }
                >
                  <strong>项目目录不存在</strong>
                  <div className="break-all">
                    <code className="font-mono text-[11.5px] select-text">
                      {activeProject.path}
                    </code>{" "}
                    可能已被移动或删除。
                  </div>
                </NoticeRow>
              ) : (
                <QueryState
                  query={contextQuery}
                  loadingText="正在读取项目上下文…"
                  errorTitle="读取项目上下文失败"
                >
                  {(context) =>
                    tab === "manifest" ? (
                      <ManifestTab
                        projectRoot={activeProject.id}
                        context={context}
                        draft={draft}
                        readOnly={readOnly}
                        onBackToContext={() => setTab("context")}
                      />
                    ) : (
                      <ContextTab
                        tool={tool}
                        projectRoot={activeProject.id}
                        context={context}
                        draft={draft}
                        readOnly={readOnly}
                        stale={contextQuery.isPlaceholderData}
                        projectPending={activeProject.pending ?? 0}
                        filter={filter}
                        onFilterChange={setFilter}
                        query={query}
                        onQueryChange={setQuery}
                      />
                    )
                  }
                </QueryState>
              )
            }
          </QueryState>
        </PageBody>
      </div>

      {ctx && tab !== "manifest" ? (
        <ApplyDock projectRoot={activeProject.id} context={ctx} tool={tool} />
      ) : null}
    </div>
  );
}
