import { Button } from "@/components/ui/Button";
import { useReadOnlyReason } from "@/ipc/queries";
import { useModals } from "@/state/modals";
import { type ItemAction, READ_ONLY_REASON } from "./itemModel";

/** 一项的处理按钮。查看类不受只读限制。 */
export function ItemActionButtons({
  actions,
  readOnly,
  onOpenItem,
}: {
  actions: ItemAction[];
  readOnly: boolean;
  onOpenItem: (itemId: string) => void;
}) {
  const openModal = useModals((s) => s.openModal);
  const readOnlyReason = useReadOnlyReason(READ_ONLY_REASON);
  return actions.map((action) => {
    const blocked = readOnly && action.key !== "peer";
    return (
      <Button
        key={action.key}
        size="sm"
        variant={action.quiet ? "quiet" : "default"}
        disabled={blocked}
        title={blocked ? readOnlyReason : action.title}
        onClick={() => {
          if (action.key === "peer") onOpenItem(action.openItemId);
          else openModal(action.modal);
        }}
      >
        {action.label}
      </Button>
    );
  });
}
