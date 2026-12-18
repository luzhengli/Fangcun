import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useNavigate } from "react-router";
import { RefreshIcon } from "@/components/Icons";
import { Pill, type SemanticTone, StatusDot } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { CardBox } from "@/components/ui/Card";
import { SearchInput } from "@/components/ui/SearchInput";
import { kernel } from "@/ipc/commands";
import { useCheckup, useProjects, useReadOnly } from "@/ipc/queries";
import type { FindingExt } from "@/ipc/types";
import { projectPath, SHARED_PATH } from "@/shell/nav";
import { PageHeader } from "@/shell/PageHeader";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";

function toneForFinding(f: FindingExt): SemanticTone {
  if (f.category === "secret") return "danger";
  if (f.id.startsWith("trunc:")) return "danger";
  if (f.id.startsWith("update:")) return "info";
  if (f.category === "duplicate" || f.category === "invalid-rule" || f.category === "detached") {
    return "warn";
  }
  if (f.category === "inconsistent") return "info";
  return "warn";
}

/** 收件箱：全站唯一口径待办队列（改动 / 更新 / 冲突 / 规则配置有误 / 截断 / 明文密钥）。 */
export function InboxPage() {
  const navigate = useNavigate();
  const client = useQueryClient();
  const checkupQuery = useCheckup();
  const projectsQuery = useProjects();
  const readOnly = useReadOnly();
  const setTool = useUi((s) => s.setTool);
  const setSharedTab = useUi((s) => s.setSharedTab);
  const openModal = useModals((s) => s.openModal);
  const showToast = useToast((s) => s.show);
  const [query, setQuery] = useState("");

  const checkUpstreamMutation = useMutation({
    mutationFn: kernel.checkUpstream,
    onSuccess: (report) => {
      void client.invalidateQueries({ queryKey: ["checkup"] });
      void client.invalidateQueries({ queryKey: ["projects"] });
      void client.invalidateQueries({ queryKey: ["effective-context"] });
      void client.invalidateQueries({ queryKey: ["library-overview"] });
      if (report.errors.length > 0) {
        showToast(`检查更新部分失败：${report.errors.join("；")}`);
      } else if (report.items.length > 0) {
        showToast(`✓ 发现 ${report.items.length} 项上游新版本`);
      } else {
        showToast("✓ 已检查全部上游来源，当前暂无新的未发现更新");
      }
    },
    onError: (err) => {
      showToast(`检查更新失败：${err instanceof Error ? err.message : String(err)}`);
    },
  });

  const findings = ((checkupQuery.data?.findings ?? []) as FindingExt[]).filter(
    (f) => f.status === "pending",
  );
  const q = query.trim().toLowerCase();
  const visibleFindings = q
    ? findings.filter((f) => {
        const locs = f.locations.map((l) => l.path).join(" ");
        return `${f.title} ${f.intro} ${f.brief} ${locs}`.toLowerCase().includes(q);
      })
    : findings;
  const projects = projectsQuery.data ?? [];

  const handleAction = (f: FindingExt) => {
    const locName = f.locations[0]?.path ?? "";
    const locPrefix = locName.split("/")[0] ?? "";
    const matchedProj =
      projects.find((p) => p.id === f.projectRoot) ??
      projects.find((p) => p.name === locName || p.name === locPrefix || locName.includes(p.name));

    if (f.category === "secret" || f.id.startsWith("secret:")) {
      openModal({
        kind: "secret-migrate",
        findingId: f.id,
        title: f.title,
        projectRoot: matchedProj?.id,
      });
      return;
    }

    if (f.category === "invalid-rule" || f.id.startsWith("invalid-rule:")) {
      setTool("antigravity");
      if (matchedProj) navigate(projectPath(matchedProj.id));
      return;
    }

    if (f.id.startsWith("trunc:")) {
      setTool("antigravity");
      if (matchedProj) navigate(projectPath(matchedProj.id));
      return;
    }

    if (f.id.startsWith("drift:")) {
      const assetName = f.id.split(":")[2] ?? f.title.split(" ")[0] ?? "";
      if (matchedProj && assetName) {
        openModal({
          kind: "drift",
          projectRoot: matchedProj.id,
          asset: assetName,
          itemName: assetName,
        });
        return;
      }
    }

    if (f.id.startsWith("update:")) {
      const assetName = f.id.split(":")[2] ?? f.title.split(" ")[0] ?? "";
      if (matchedProj && assetName) {
        openModal({
          kind: "upgrade",
          projectRoot: matchedProj.id,
          asset: assetName,
          itemName: assetName,
        });
        return;
      }
    }

    if (f.id.startsWith("conflict:")) {
      const assetName = f.id.split(":")[2] ?? f.title.split(" ")[0] ?? "";
      if (matchedProj && assetName) {
        openModal({
          kind: "conflict",
          projectRoot: matchedProj.id,
          asset: assetName,
          itemName: assetName,
        });
        return;
      }
    }

    if (f.id.startsWith("duplicate:") && f.id !== "duplicate:repos" && f.ready) {
      const assetName = f.id.slice("duplicate:".length);
      if (assetName) {
        openModal({
          kind: "backup-keep",
          asset: assetName,
          location: locName,
          findingId: f.id,
        });
        return;
      }
    }

    // 多仓库重复，以及内核判定没有可收录副本的重复（指向本地目录的软链、未登记项目）：只导到资产库看。
    if (f.id.startsWith("duplicate:")) {
      setSharedTab("library");
      navigate(SHARED_PATH);
      return;
    }

    if (f.category === "global-tax" || f.category === "inconsistent" || f.category === "detached") {
      setSharedTab("global");
      navigate(SHARED_PATH);
      return;
    }

    if (matchedProj) {
      navigate(projectPath(matchedProj.id));
    }
  };

  return (
    <div className="fc-scroll-pane relative min-h-0 flex-1 overflow-y-auto overflow-x-hidden">
      <PageHeader
        right={
          <Button
            variant="quiet"
            size="icon"
            aria-label="检查更新"
            title={readOnly ? "只读保护中，已暂停检查更新" : "检查上游新版本"}
            disabled={readOnly || checkUpstreamMutation.isPending}
            onClick={() => checkUpstreamMutation.mutate()}
          >
            <RefreshIcon
              className={checkUpstreamMutation.isPending ? "animate-fc-spin" : undefined}
            />
          </Button>
        }
        searchSlot={
          <SearchInput
            value={query}
            onChange={setQuery}
            placeholder="搜索待处理项或路径…"
            className="w-full"
          />
        }
      >
        <div data-tauri-drag-region="" className="flex min-w-0 items-center gap-2 select-none">
          <h1
            data-tauri-drag-region=""
            className="m-0 flex items-center gap-2 whitespace-nowrap text-[15px] font-semibold tracking-[-0.015em] text-tx-1"
          >
            <span>收件箱</span>
            <Pill variant={findings.length > 0 ? "warn" : "ok"}>{findings.length}</Pill>
          </h1>
        </div>
      </PageHeader>

      <div className="px-6 pt-3.5 pb-28 max-[960px]:px-3.5">
        <div className="mb-2.5 flex items-center justify-between gap-2">
          <span className="text-[12px] text-tx-3">
            共 {findings.length} 项待决定
            {q ? ` · 匹配 ${visibleFindings.length} 项` : ""}
          </span>
        </div>

        {checkupQuery.isLoading ? (
          <div className="py-10 text-center text-[13px] text-tx-3">正在汇总待办事项…</div>
        ) : findings.length === 0 ? (
          <CardBox className="mx-auto my-12 max-w-[480px] items-center p-7 text-center">
            <h2 className="mt-0 mb-1.5 text-[16px] font-semibold text-tx-1">全部处理完了</h2>
            <p className="m-0 text-[13px] text-tx-2">
              所有项目的改动、更新、冲突与密钥都已整理妥当。
            </p>
          </CardBox>
        ) : visibleFindings.length === 0 ? (
          <div className="py-10 text-center text-[12.5px] text-tx-3">
            没有匹配「{query}」的待办事项
          </div>
        ) : (
          <div className="flex flex-col gap-[7px]">
            {visibleFindings.map((f) => {
              const tone = toneForFinding(f);
              const readOnlyAction =
                f.category === "invalid-rule" ||
                f.category === "global-tax" ||
                f.category === "inconsistent" ||
                f.category === "detached" ||
                (f.id.startsWith("duplicate:") && !f.ready) ||
                f.id.startsWith("invalid-rule:") ||
                f.id.startsWith("trunc:");
              const projectTag = f.locations[0]?.path;
              return (
                <div
                  key={f.id}
                  data-inbox-card={f.id}
                  className="flex flex-wrap items-center gap-3 rounded-sm border border-line bg-raised px-3.5 py-[11px] transition-colors duration-fast ease-out-quart hover:border-line-2"
                >
                  <StatusDot tone={tone} />
                  <div className="flex min-w-[220px] flex-1 flex-col gap-[3px]">
                    <div className="flex flex-wrap items-center gap-[7px] text-[13px] font-semibold text-tx-1">
                      <span>{f.title}</span>
                      {projectTag ? <Pill variant="project">{projectTag}</Pill> : null}
                    </div>
                    <div className="text-[12px] text-tx-3">{f.intro || f.brief}</div>
                  </div>
                  <Button
                    size="sm"
                    disabled={readOnly && !readOnlyAction}
                    title={readOnly && !readOnlyAction ? "只读保护中" : undefined}
                    onClick={() => handleAction(f)}
                  >
                    {f.action || "查看"}
                  </Button>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
