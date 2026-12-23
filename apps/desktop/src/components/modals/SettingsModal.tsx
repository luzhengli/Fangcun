import { MoonIcon, SunIcon } from "@/components/Icons";
import { Kbd } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { CardBox, SettingRow } from "@/components/ui/Card";
import { ModalDialog } from "@/components/ui/Dialog";
import { InfoPopover, PopRow } from "@/components/ui/InfoPopover";
import { Switch } from "@/components/ui/Switch";
import { kernel } from "@/ipc/commands";
import { useSaveSettings, useSettings } from "@/ipc/queries";
import { useToast } from "@/state/toast";
import { type ThemePreference, useUi } from "@/state/ui";

/**
 * 居中悬浮设置浮层（460px）：
 * - 在当前页面之上居中浮现，不跳转路由；
 * - 再次按 `⌘,`、`Esc`、点遮罩或 `×` 立即关闭回到原页。
 */
export function SettingsModal() {
  const open = useUi((s) => s.settingsOpen);
  const setOpen = useUi((s) => s.setSettingsOpen);
  const theme = useUi((s) => s.theme);
  const setTheme = useUi((s) => s.setTheme);
  const settingsQuery = useSettings();
  const save = useSaveSettings();
  const showToast = useToast((s) => s.show);

  const settingsReady =
    !settingsQuery.isLoading && !settingsQuery.isError && Boolean(settingsQuery.data);
  const form = settingsQuery.data ?? {
    readOnly: true,
    snapshotDays: 30,
    snapshotKeep: 20,
    notifyDrift: false,
  };

  const patchSettings = (patch: Partial<typeof form>) => {
    if (!settingsQuery.data || save.isPending) return;
    save.mutate(
      { ...settingsQuery.data, ...patch },
      {
        onError: (err) =>
          showToast(`保存设置失败：${err instanceof Error ? err.message : String(err)}`),
      },
    );
  };

  const themeOptions: Array<{ id: ThemePreference; label: string; icon?: "sun" | "moon" }> = [
    { id: "light", label: "浅色", icon: "sun" },
    { id: "dark", label: "深色", icon: "moon" },
    { id: "system", label: "自动" },
  ];

  return (
    <ModalDialog
      open={open}
      onOpenChange={setOpen}
      compact
      hideFooter
      title={
        <>
          <span>设置</span>
          <Kbd>⌘,</Kbd>
        </>
      }
    >
      <CardBox>
        <SettingRow
          title="外观"
          desc="切换浅色、深色或跟随系统"
          control={
            <div className="flex items-center gap-1">
              {themeOptions.map((opt) => (
                <Button
                  key={opt.id}
                  size="sm"
                  variant={theme === opt.id ? "activeIcon" : "default"}
                  aria-pressed={theme === opt.id}
                  onClick={() => setTheme(opt.id)}
                >
                  {opt.icon === "sun" ? <SunIcon /> : opt.icon === "moon" ? <MoonIcon /> : null}
                  <span>{opt.label}</span>
                </Button>
              ))}
            </div>
          }
        />

        <SettingRow
          last
          title={
            <>
              <span>只读保护模式</span>
              <InfoPopover label="了解只读保护模式">
                <div>
                  开启后顶部会常驻提醒条，所有文件修改与检查更新都会被拦截，仅保留浏览与扫描。
                </div>
              </InfoPopover>
            </>
          }
          desc="暂停所有文件修改与检查更新"
          control={
            <Switch
              checked={form.readOnly}
              disabled={!settingsReady || save.isPending}
              aria-label="只读保护模式"
              onCheckedChange={(checked) => patchSettings({ readOnly: checked })}
            />
          }
        />
      </CardBox>

      <CardBox>
        <SettingRow
          title={
            <>
              <span>快照保留天数</span>
              <InfoPopover label="了解快照保留规则">
                <div>
                  每次写入前自动保留一份文件快照，超过天数后清理旧备份，但每个项目至少保留设定数量。
                </div>
              </InfoPopover>
            </>
          }
          desc="过期备份自动清理"
          control={
            <div className="flex items-center gap-1.5">
              <Button
                size="sm"
                disabled={!settingsReady || save.isPending}
                aria-label="减少快照保留天数"
                onClick={() => patchSettings({ snapshotDays: Math.max(7, form.snapshotDays - 5) })}
              >
                −
              </Button>
              <strong className="min-w-[46px] text-center font-mono text-[12.5px] text-tx-1">
                {form.snapshotDays} 天
              </strong>
              <Button
                size="sm"
                disabled={!settingsReady || save.isPending}
                aria-label="增加快照保留天数"
                onClick={() =>
                  patchSettings({ snapshotDays: Math.min(365, form.snapshotDays + 5) })
                }
              >
                +
              </Button>
            </div>
          }
        />

        <SettingRow
          last
          title="每项目至少保留"
          desc="超过天数也会留存最近备份"
          control={
            <div className="flex items-center gap-1.5">
              <Button
                size="sm"
                disabled={!settingsReady || save.isPending}
                aria-label="减少最少保留快照数"
                onClick={() => patchSettings({ snapshotKeep: Math.max(5, form.snapshotKeep - 5) })}
              >
                −
              </Button>
              <strong className="min-w-[46px] text-center font-mono text-[12.5px] text-tx-1">
                {form.snapshotKeep} 个
              </strong>
              <Button
                size="sm"
                disabled={!settingsReady || save.isPending}
                aria-label="增加最少保留快照数"
                onClick={() =>
                  patchSettings({ snapshotKeep: Math.min(100, form.snapshotKeep + 5) })
                }
              >
                +
              </Button>
            </div>
          }
        />
      </CardBox>

      <div className="flex items-center justify-between px-1 py-0.5 text-[12px] text-tx-3">
        <span className="inline-flex items-center gap-2.5">
          <span className="inline-flex items-center gap-1">
            <span>本地优先 · 零遥测</span>
            <InfoPopover label="了解隐私与配置文件" side="top">
              <div>
                设置保存在本机 <code>~/.fangcun/settings.toml</code>
                （可直接手改）。统计仅读取本机会话日志，不联网上传。
              </div>
            </InfoPopover>
          </span>
          <span className="inline-flex items-center gap-1">
            <span>快捷键</span>
            <InfoPopover label="查看键盘快捷键" side="top">
              <PopRow shortcut="⌘K" desc="打开快捷命令与全局搜索" />
              <PopRow shortcut="⌘," desc="打开或关闭设置浮层" />
              <PopRow shortcut="⌘↩" desc="提交当前弹层或待写入改动" />
              <PopRow shortcut="Esc" desc="关闭当前浮层、抽屉或下拉菜单" />
            </InfoPopover>
          </span>
        </span>
        <Button
          size="sm"
          variant="quiet"
          onClick={async () => {
            try {
              await kernel.revealSettings();
              showToast("✓ 已在访达中定位 ~/.fangcun/settings.toml");
            } catch {
              showToast("配置文件位于 ~/.fangcun/settings.toml");
            }
          }}
        >
          在访达显示配置文件
        </Button>
      </div>
    </ModalDialog>
  );
}
