import { FolderIcon, LayersIcon, PlusIcon } from "@/components/Icons";
import { Pill, StatusDot } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { kernel } from "@/ipc/commands";
import { useReadOnly, useTools } from "@/ipc/queries";
import { PageHeader } from "@/shell/PageHeader";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";

/**
 * 5 秒空态冷启动欢迎台：
 * 顶部绿点直出已探测到的本机 Agent（Claude Code · Codex · Antigravity）与零改动声明，
 * 两张大卡分别引导「接入第一个本地项目」与「安装第一个技能或 MCP」。
 */
export function WelcomePage() {
  const readOnly = useReadOnly();
  const tools = useTools().data ?? [];
  const openModal = useModals((s) => s.openModal);
  const showToast = useToast((s) => s.show);

  const detectedNames = tools.filter((t) => t.support === "full").map((t) => t.name);
  const toolSummary =
    detectedNames.length > 0 ? detectedNames.join(" · ") : "Claude Code · Codex · Antigravity";

  const handleOnboard = async () => {
    if (readOnly) return;
    try {
      const picked = await kernel.pickDirectory();
      if (!picked) return;
      openModal({
        kind: "onboard",
        projectRoot: picked,
        projectName: picked.split("/").pop() ?? "新项目",
        projectPath: picked,
      });
    } catch (err) {
      showToast(`选择目录失败：${err instanceof Error ? err.message : String(err)}`);
    }
  };

  return (
    <div className="fc-scroll-pane relative min-h-0 flex-1 overflow-y-auto overflow-x-hidden">
      <PageHeader
        right={
          <Button
            variant="default"
            disabled={readOnly}
            title={readOnly ? "只读保护中" : undefined}
            onClick={() => void handleOnboard()}
          >
            <PlusIcon />
            <span>接入项目</span>
          </Button>
        }
      >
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
        <div className="mx-auto my-7 flex max-w-[740px] flex-col gap-[18px]">
          <section className="rounded-lg border border-line bg-insp px-[26px] py-6">
            <div className="mb-3 inline-flex flex-wrap items-center gap-[7px] rounded-full bg-ok-weak px-2.5 py-[3px] text-[12px] font-semibold text-ok">
              <StatusDot tone="ok" />
              <span>已检测到本机工具：{toolSummary} · 当前未改动任何文件</span>
            </div>
            <h2 className="mt-0 mb-2 text-[21px] font-bold tracking-[-0.02em] text-tx-1">
              看清你的 Agent 加载了什么，安全隔离每个项目
            </h2>
            <p className="m-0 max-w-[580px] text-[13px] text-tx-2">
              方寸直接管理各 Agent 工具的原生配置（Skills、MCP
              与规则指令），不改变你的运行方式。每次写入前都会预览并自动备份，随时可撤销。
            </p>
          </section>

          <div className="grid grid-cols-2 gap-3 max-[960px]:grid-cols-1">
            <button
              type="button"
              disabled={readOnly}
              onClick={() => void handleOnboard()}
              className="flex flex-col gap-[9px] rounded-md border border-line-2 bg-raised p-[18px] text-left shadow-1 transition-colors duration-fast ease-out-quart hover:border-accent disabled:opacity-45"
            >
              <Pill variant="ok" className="self-start">
                推荐第一步
              </Pill>
              <h3 className="m-0 flex items-center gap-[7px] text-[14.5px] font-semibold text-tx-1">
                <FolderIcon />
                <span>接入第一个本地项目</span>
              </h3>
              <p className="m-0 flex-1 text-[12.5px] text-tx-2">
                选择一个代码目录，自动识别已有技能、MCP 与规则文件，按协作人数自动推荐管理方式。
              </p>
              <span className="inline-flex self-start rounded-sm border border-cta bg-cta px-[9px] py-1 text-[12px] font-medium text-on-cta shadow-1">
                选择项目目录
              </span>
            </button>

            <button
              type="button"
              disabled={readOnly}
              onClick={() =>
                openModal({ kind: "add-asset", defaultProjectRoot: null, defaultTab: "market" })
              }
              className="flex flex-col gap-[9px] rounded-md border border-line-2 bg-raised p-[18px] text-left shadow-1 transition-colors duration-fast ease-out-quart hover:border-accent disabled:opacity-45"
            >
              <Pill className="self-start">从零开始</Pill>
              <h3 className="m-0 flex items-center gap-[7px] text-[14.5px] font-semibold text-tx-1">
                <LayersIcon />
                <span>安装第一个技能或 MCP</span>
              </h3>
              <p className="m-0 flex-1 text-[12.5px] text-tx-2">
                搜索 skills.sh、粘贴 GitHub 仓库或添加自定义
                MCP。默认装入指定项目或技能库，不拖慢全局。
              </p>
              <span className="inline-flex self-start rounded-sm border border-line-2 bg-raised px-[9px] py-1 text-[12px] font-medium text-tx-1 shadow-1">
                打开安装向导
              </span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
