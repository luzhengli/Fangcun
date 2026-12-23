import type { ReactNode } from "react";
import { Button } from "./Button";
import { cn } from "./cn";

export interface EmptyStateProps {
  /** 一句结论，不写安抚性的话。 */
  title: ReactNode;
  /** 最多一个动作。 */
  action?: { label: ReactNode; onClick: () => void; disabled?: boolean; title?: string };
  className?: string;
}

/**
 * 空态（7.7）：一句结论加最多一个动作。只在数据读到了、确实为空时用。
 * 用法：`<EmptyState title="本机还没有技能" action={{ label: "添加", onClick }} />`。
 * 筛选后为空时写明筛的是什么，动作是「清除筛选」，不给「新建」。
 */
export function EmptyState({ title, action, className }: EmptyStateProps) {
  return (
    <div data-empty-state="" className={cn("flex flex-col items-center gap-2.5 py-10", className)}>
      <p className="m-0 text-center text-[13px] text-tx-2">{title}</p>
      {action ? (
        <Button size="sm" disabled={action.disabled} title={action.title} onClick={action.onClick}>
          {action.label}
        </Button>
      ) : null}
    </div>
  );
}
