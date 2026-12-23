import { useWriteBlock } from "@/components/modals/workflow/planWrite";
import { Button } from "@/components/ui/Button";
import { QueryState } from "@/components/ui/QueryState";
import { kernel } from "@/ipc/commands";
import { useTools } from "@/ipc/queries";
import type { ToolInfo } from "@/ipc/types";
import { errorText } from "@/lib/format";
import { PageHeader } from "@/shell/PageHeader";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";

/** 还没有接入项目时的首屏（6.2）：检测到了什么、接入第一个项目。 */
export function WelcomePage() {
  const writeBlock = useWriteBlock();
  const toolsQuery = useTools();
  const openModal = useModals((s) => s.openModal);
  const showError = useToast((s) => s.showError);

  const onboard = async () => {
    try {
      const picked = await kernel.pickDirectory("选择要接入的项目目录");
      if (!picked) return;
      openModal({
        kind: "onboard",
        projectRoot: picked,
        projectName: picked.split("/").pop() ?? "新项目",
        projectPath: picked,
      });
    } catch (error) {
      showError(`选择目录失败：${errorText(error)}`);
    }
  };

  return (
    <div className="fc-scroll-pane relative min-h-0 flex-1 overflow-y-auto overflow-x-hidden">
      <PageHeader>
        <div
          data-tauri-drag-region=""
          className="flex min-w-0 items-baseline gap-[9px] select-none"
        >
          <h1
            data-tauri-drag-region=""
            className="m-0 text-[15px] font-semibold tracking-[-0.015em] text-tx-1"
          >
            欢迎使用方寸
          </h1>
          <span
            data-tauri-drag-region=""
            className="truncate text-[11.5px] text-tx-3 max-[960px]:hidden"
          >
            本地优先 · 零遥测
          </span>
        </div>
      </PageHeader>

      <div className="px-6 pt-3.5 pb-28 max-[960px]:px-3.5">
        <div className="mx-auto my-7 flex max-w-[640px] flex-col gap-[18px]">
          <QueryState
            query={toolsQuery}
            loadingText="正在检测本机工具…"
            errorTitle="检测本机工具失败"
            className="py-2"
          >
            {(tools) => <Detected tools={tools} />}
          </QueryState>

          <section className="flex flex-col gap-3 rounded-lg border border-line bg-insp px-[26px] py-6">
            <h2 className="m-0 text-[21px] font-bold tracking-[-0.02em] text-tx-1">
              看清每个项目加载了什么
            </h2>
            <p className="m-0 text-[13px] text-tx-2">
              方寸读写各 Agent 工具原生位置的 Skills、MCP 和指令文件。写入前列出全部文件并留快照。
            </p>
            <div className="mt-1 flex flex-wrap items-center gap-2">
              <Button
                variant="primary"
                disabled={writeBlock !== null}
                title={writeBlock ?? undefined}
                onClick={() => void onboard()}
              >
                接入第一个项目
              </Button>
              <Button
                disabled={writeBlock !== null}
                title={writeBlock ?? undefined}
                onClick={() =>
                  openModal({ kind: "add-asset", defaultProjectRoot: null, defaultTab: "market" })
                }
              >
                添加技能或 MCP
              </Button>
            </div>
            {writeBlock ? <p className="m-0 text-[12px] text-tx-2">{writeBlock}</p> : null}
            <p className="m-0 text-[12px] text-tx-3">
              接入：选一个代码目录，看过要写入的文件后确认，进入项目页。技能和 MCP
              装进项目清单，还没有接入项目时要先在添加窗口里选目录接入。
            </p>
          </section>
        </div>
      </div>
    </div>
  );
}

/** 只写内核真的检测到的工具。 */
function Detected({ tools }: { tools: ToolInfo[] }) {
  const detected = tools.filter((t) => t.detected);
  if (detected.length === 0) {
    return (
      <p className="m-0 text-[12.5px] text-tx-2">
        没有检测到支持的工具
        {tools.length > 0 ? `（支持 ${tools.map((t) => t.name).join("、")}）` : ""}。
      </p>
    );
  }
  const names = detected.map((t) => (t.support === "full" ? t.name : `${t.name}（只读扫描）`));
  return <p className="m-0 text-[12.5px] text-tx-2">本机检测到：{names.join(" · ")}</p>;
}
