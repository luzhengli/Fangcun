import { useQuery } from "@tanstack/react-query";
import { NoticeRow } from "@/components/ui/Badge";
import { ChangeSummary, mergeChanges } from "@/components/ui/ChangeSummary";
import { kernel } from "@/ipc/commands";
import { keys } from "@/ipc/queries";

/** 可一键收录的重复：就地列出内核计划里会写入的全部位置。出计划不写任何文件。 */
export function DuplicatePlan({
  findingId,
  writeBlock,
}: {
  findingId: string;
  writeBlock: string | null;
}) {
  const query = useQuery({
    queryKey: keys.findingPlan(findingId),
    queryFn: () => kernel.planFinding(findingId),
    enabled: writeBlock === null,
    retry: false,
    gcTime: 0,
  });

  if (writeBlock) {
    return <p className="m-0 text-[12px] text-tx-2">{writeBlock}，没有计算会写入哪些位置。</p>;
  }

  const plan = query.isFetching || query.isError ? undefined : query.data;
  const notes = [...new Map((plan?.notes ?? []).map((n) => [n.text, n])).values()];
  return (
    <section aria-label="会写入的内容" className="flex flex-col gap-1.5">
      <strong className="text-[12.5px] text-tx-1">
        会写入{plan ? ` · ${mergeChanges(plan.changes).length} 处` : ""}
      </strong>
      {notes.map((n) =>
        n.tone === "info" ? (
          <p key={n.text} className="m-0 text-[12px] text-tx-2">
            {n.text}
          </p>
        ) : (
          <NoticeRow key={n.text} tone={n.tone === "danger" ? "danger" : "warn"} density="compact">
            {n.text}
          </NoticeRow>
        ),
      )}
      <ChangeSummary
        changes={plan?.changes}
        loading={query.isFetching}
        error={query.isError ? query.error : undefined}
        onRetry={() => void query.refetch()}
      />
      {plan?.blocked ? (
        <p className="m-0 text-[12px] text-danger">这份计划不能应用，原因见上面的提示。</p>
      ) : null}
    </section>
  );
}
