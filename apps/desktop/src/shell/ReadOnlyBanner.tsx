import { useQueryClient } from "@tanstack/react-query";
import { LockIcon } from "@/components/Icons";
import { Button } from "@/components/ui/Button";
import { InfoPopover, PopRow } from "@/components/ui/InfoPopover";
import { useSaveSettings, useSettings } from "@/ipc/queries";
import { errorText } from "@/lib/format";
import { useToast } from "@/state/toast";

/** 顶栏下的只读模式常驻条：开启只读时始终可见，一刀切禁用写入口与检查更新。 */
export function ReadOnlyBanner() {
  const settings = useSettings().data;
  const save = useSaveSettings();
  const showToast = useToast((s) => s.show);
  const showError = useToast((s) => s.showError);
  const client = useQueryClient();

  if (!settings?.readOnly) return null;

  const handleExit = () => {
    if (!settings) return;
    save.mutate(
      { ...settings, readOnly: false },
      {
        onSuccess: () => {
          void client.invalidateQueries();
          showToast("✓ 已关闭只读模式");
        },
        onError: (err) => {
          showError(`关闭只读模式失败：${errorText(err)}`, { onRetry: handleExit });
        },
      },
    );
  };

  return (
    <div
      role="status"
      data-testid="readonly-banner"
      className="fc-glass-bar flex shrink-0 items-center gap-2 border-b border-warn-border bg-warn-weak/85 px-5 py-1.5 text-[12px] font-medium text-warn max-[960px]:px-3.5"
    >
      <LockIcon className="shrink-0" />
      <span>
        <strong>只读模式</strong> · 不写入任何文件
      </span>
      <InfoPopover label="了解只读模式">
        <div>只读模式停用一切磁盘写入与联网检查更新，只能查看。</div>
        <PopRow shortcut="⌘," desc="在设置中随时开关" />
      </InfoPopover>
      <span className="flex-1" />
      <Button size="sm" onClick={handleExit} disabled={save.isPending}>
        关闭只读模式
      </Button>
    </div>
  );
}
