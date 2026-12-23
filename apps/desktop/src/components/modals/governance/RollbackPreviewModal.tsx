import { useQueryClient } from "@tanstack/react-query";
import { NoticeRow } from "@/components/ui/Badge";
import { kernel } from "@/ipc/commands";
import { invalidateAfterWrite } from "@/ipc/queries";
import { PlanDialog, useAnnounceWrite } from "./planFlow";

export function RollbackPreviewModal({
  recordId,
  title,
  hasKeychain,
  onClose,
}: {
  recordId: string;
  title: string;
  hasKeychain?: boolean;
  onClose: () => void;
}) {
  const client = useQueryClient();
  const announce = useAnnounceWrite();

  return (
    <PlanDialog
      compact
      title={(plan) => plan?.title ?? `预览回滚 · ${title}`}
      planKey={["rollback", recordId]}
      getPlan={() => kernel.planRollbackRecord(recordId)}
      primaryLabel="确认回滚"
      failureSubject={`回滚「${title}」失败`}
      footerLeft="回滚本身也留一份快照，可以再撤销"
      onApplied={(applied, plan) => {
        onClose();
        void invalidateAfterWrite(client, { kind: "rollback" });
        announce("已回滚", applied, plan);
      }}
      onClose={onClose}
    >
      {(plan) => (
        <>
          <p className="m-0 text-[12.5px] text-tx-1">撤销「{title}」，只动那次变更写过的路径。</p>
          {(hasKeychain || plan?.writesKeychain) &&
          !plan?.notes.some((n) => n.text.includes("钥匙串")) ? (
            <NoticeRow tone="warn">回滚只还原磁盘文件，不删除已存进钥匙串的密钥条目。</NoticeRow>
          ) : null}
        </>
      )}
    </PlanDialog>
  );
}
