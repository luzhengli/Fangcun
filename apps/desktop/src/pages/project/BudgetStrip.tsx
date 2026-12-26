import { GridIcon, LayersIcon, SlidersIcon } from "@/components/Icons";
import { Button } from "@/components/ui/Button";
import { cn } from "@/components/ui/cn";
import { InfoPopover, PopMuted } from "@/components/ui/InfoPopover";
import { useReadOnlyReason } from "@/ipc/queries";
import type { EffectiveItemExt, ToolId } from "@/ipc/types";
import { agentDisplayName, fmtK } from "@/lib/format";
import { draftToggleFor, type ProjectDraft } from "@/state/drafts";
import { useUi } from "@/state/ui";

export interface BudgetStripProps {
  tool: ToolId;
  items: EffectiveItemExt[];
  baseLimit: number;
  draft: ProjectDraft | undefined;
  readOnly: boolean;
  onInspectItem: (itemId: string) => void;
  onOpenBudget: () => void;
}

/**
 * 46px 紧凑单行比例预算条（在 1440px 与 820px 下高度均保持 <= 56px）：
 * - 按真实预算上限比例绘制分段进度条，右侧保留真实剩余配额空白槽
 * - 草稿中拟停用的项以柔和绿显标注释放空间；落盘写入后立即从进度条移出
 * - MCP 绝不虚构 token 数，右侧仅挂紧凑虚线 `N MCP` 徽标
 */
export function BudgetStrip({
  tool,
  items,
  baseLimit,
  draft,
  readOnly,
  onInspectItem,
  onOpenBudget,
}: BudgetStripProps) {
  const budgetMode = useUi((s) => s.budgetMode);
  const toggleBudgetMode = useUi((s) => s.toggleBudgetMode);
  const readOnlyReason = useReadOnlyReason("只读模式");

  const limit = draft?.budget ?? baseLimit;
  const effectiveLimit = limit > 0 ? limit : 20000;

  let baseTotal = 0;
  let liveInst = 0;
  let liveSkill = 0;
  let liveGlobal = 0;
  let liveProject = 0;
  let mcpCount = 0;

  interface Segment {
    item: EffectiveItemExt;
    cost: number;
    active: boolean;
  }
  const segments: Segment[] = [];

  for (const item of items) {
    const agyImmune = tool === "antigravity" && Boolean(item.disable?.unsupported);
    const persistedDisabled = Boolean(item.disable?.active) && !agyImmune;
    const draftToggle = draftToggleFor(draft, item);
    const liveEnabled = agyImmune
      ? true
      : draftToggle !== undefined
        ? draftToggle.nextEnabled
        : !persistedDisabled;

    if (item.kind === "mcp") {
      if (liveEnabled) mcpCount++;
      continue;
    }

    const cost = item.manualOnly ? 0 : (item.resident ?? 0);
    if (cost <= 0 || item.ruleTrigger === "invalid") continue;

    // 已经写入磁盘的停用项以及按需/手动/被覆盖项（!item.counted）不计入基线与当前常驻
    const wasCounted = item.counted && !persistedDisabled;
    if (wasCounted) baseTotal += cost;

    const liveCounted = draftToggle !== undefined ? draftToggle.nextEnabled : wasCounted;

    if (liveCounted) {
      if (item.kind === "instruction") liveInst += cost;
      else if (item.kind === "skill") liveSkill += cost;
      if (item.scope === "global") liveGlobal += cost;
      else liveProject += cost;
      segments.push({ item, cost, active: true });
    } else if (wasCounted && draftToggle && !draftToggle.nextEnabled) {
      // 仅对草稿阶段刚关掉的项展示柔和绿显释放预览
      segments.push({ item, cost, active: false });
    }
  }

  segments.sort((a, b) => {
    if (a.active !== b.active) return a.active ? -1 : 1;
    return b.cost - a.cost;
  });

  const liveTotal = liveInst + liveSkill;
  const saved = Math.max(0, baseTotal - liveTotal);
  const pct = Math.round((liveTotal / effectiveLimit) * 100);
  const over = Math.max(0, liveTotal - effectiveLimit);
  const barSum = segments.reduce((sum, seg) => sum + seg.cost, 0);
  const remSpace = Math.max(0, effectiveLimit - barSum);

  return (
    <section
      id="budget-strip"
      data-testid="budget-strip"
      aria-label="上下文常驻估算"
      className="mb-3 flex min-h-[46px] flex-nowrap items-center gap-3 rounded-md border border-line bg-insp px-3 py-[7px]"
    >
      <div className="flex shrink-0 items-baseline gap-[5px] whitespace-nowrap">
        <span className="text-[11px] font-medium text-tx-3">常驻 · 估算</span>
        <span
          data-testid="live-budget-num"
          className={cn(
            "text-[15px] font-bold tracking-[-0.02em]",
            over > 0 ? "text-warn" : "text-tx-1",
          )}
        >
          {fmtK(liveTotal)}
        </span>
        <span className="text-[12px] text-tx-3">/ {fmtK(effectiveLimit)} tokens</span>
        <InfoPopover label="查看上下文估算说明">
          <div>
            <strong>当前估算（{agentDisplayName(tool)}）</strong>：{fmtK(liveTotal)} /{" "}
            {fmtK(effectiveLimit)} tokens（{pct}%）
          </div>
          <PopMuted>
            {budgetMode === "kind"
              ? `指令与规则 ${fmtK(liveInst)} · Skills ${fmtK(liveSkill)}`
              : `全局带入 ${fmtK(liveGlobal)} · 本项目 ${fmtK(liveProject)}`}
          </PopMuted>
          {mcpCount > 0 ? (
            <PopMuted>
              另有 {mcpCount} 个 MCP 大小未知：
              {tool === "antigravity"
                ? "Antigravity 默认按需懒加载 MCP 工具定义，常驻较轻。"
                : "不启动服务无法预估工具定义大小。"}
            </PopMuted>
          ) : null}
          {tool === "antigravity" ? (
            <PopMuted>
              Antigravity 规则（20k）与技能/MCP（20k）分开计算，超限会自动降级为按需指针。
            </PopMuted>
          ) : null}
        </InfoPopover>
        {over > 0 ? (
          <span data-testid="budget-over" className="text-[12px] font-semibold text-warn">
            超出 {fmtK(over)}
          </span>
        ) : null}
        {saved > 0 ? (
          <span className="rounded-full bg-ok-weak px-1.5 py-px text-[11px] font-semibold text-ok">
            省 {fmtK(saved)}
          </span>
        ) : null}
      </div>

      <div
        role="img"
        aria-label="常驻占比条"
        className="flex h-2.5 min-w-[100px] flex-1 items-center gap-0.5 overflow-hidden rounded-full bg-fill-2 p-[1.5px]"
      >
        {segments.length === 0 ? (
          <span className="w-full opacity-15" />
        ) : (
          <>
            {segments.map(({ item, cost, active }) => {
              const colorClass = !active
                ? "bg-ok/25"
                : budgetMode === "layer"
                  ? item.scope === "global"
                    ? "bg-k3"
                    : "bg-k1"
                  : item.kind === "instruction"
                    ? "bg-k1"
                    : "bg-k2";
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => onInspectItem(item.id)}
                  style={{ flexGrow: cost }}
                  title={`${item.name} · ${fmtK(cost)} tokens（${!active ? "将在本项目停用，释放此部分常驻" : item.scope === "global" ? "全局" : "本项目"}）`}
                  className={cn(
                    "h-full min-w-[3px] basis-0 rounded-full border-0 p-0 transition-[flex-grow,background-color,opacity] duration-base ease-out-quart",
                    colorClass,
                  )}
                />
              );
            })}
            {remSpace > 0 ? (
              <span
                aria-hidden="true"
                style={{ flex: `${remSpace} 0 0` }}
                className="pointer-events-none"
              />
            ) : null}
          </>
        )}
      </div>

      <div className="flex shrink-0 items-center gap-1">
        {mcpCount > 0 ? (
          <span
            title="MCP 大小未知，点击左侧信息图标查看详情"
            className="inline-flex items-center gap-1 whitespace-nowrap rounded-full border border-dashed border-line-2 px-[7px] py-0.5 text-[11px] text-tx-3"
          >
            {mcpCount} MCP
          </span>
        ) : null}
        <Button
          variant="quiet"
          size="iconSm"
          onClick={toggleBudgetMode}
          aria-label={budgetMode === "kind" ? "切换为按来源层查看" : "切换为按类型查看"}
          title={
            budgetMode === "kind"
              ? "当前按类型着色 · 点击切换为按来源层"
              : "当前按来源层着色 · 点击切换为按类型"
          }
        >
          {budgetMode === "kind" ? <GridIcon /> : <LayersIcon />}
        </Button>
        <Button
          variant="quiet"
          size="iconSm"
          disabled={readOnly}
          onClick={onOpenBudget}
          aria-label="调整项目预算"
          title={readOnly ? readOnlyReason : "调整项目预算上限"}
        >
          <SlidersIcon />
        </Button>
      </div>
    </section>
  );
}
