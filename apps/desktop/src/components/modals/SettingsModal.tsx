import { type ReactNode, useEffect } from "react";
import { MoonIcon, SunIcon } from "@/components/Icons";
import { Kbd } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { CardBox, SettingRow } from "@/components/ui/Card";
import { ModalDialog } from "@/components/ui/Dialog";
import { InfoPopover, PopMuted, PopRow } from "@/components/ui/InfoPopover";
import { QueryState } from "@/components/ui/QueryState";
import { Switch } from "@/components/ui/Switch";
import { kernel } from "@/ipc/commands";
import { useSaveSettings, useSettings, useSettingsIssue } from "@/ipc/queries";
import type { SettingsForm } from "@/ipc/types";
import { errorText } from "@/lib/format";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { type ThemePreference, useUi } from "@/state/ui";

/**
 * 居中悬浮设置浮层（460px）：
 * - 在当前页面之上居中浮现，不跳转路由；
 * - 再次按 `⌘,`、`Esc`、点遮罩或 `×` 立即关闭回到原页；
 * - 外观之外分写入、快照、通知、隐私、卸载准备五组（6.1）。
 */
export function SettingsModal() {
  const open = useUi((s) => s.settingsOpen);
  const setOpen = useUi((s) => s.setSettingsOpen);
  const theme = useUi((s) => s.theme);
  const setTheme = useUi((s) => s.setTheme);
  const settingsQuery = useSettings();
  const save = useSaveSettings();
  const issue = useSettingsIssue();
  const showToast = useToast((s) => s.show);
  const showError = useToast((s) => s.showError);

  // 浮层常驻挂载：关掉时清掉上次的失败，下次打开不带着旧错误。
  const { reset } = save;
  useEffect(() => {
    if (!open) reset();
  }, [open, reset]);

  const submit = (form: SettingsForm) => {
    save.mutate(form, {
      // 保存时内核可能按改好的文件重开，外壳那条「现在只读」要跟着重读。
      onSuccess: () => void issue.refetch(),
      // 失败时重读一次，界面跟磁盘现在的内容一致。
      onError: () => void settingsQuery.refetch(),
    });
  };

  const revealSettings = async () => {
    try {
      await kernel.revealSettings();
      showToast("✓ 已在访达中定位 ~/.fangcun/settings.toml");
    } catch (error) {
      showError(`在访达显示设置文件失败：${errorText(error)}`);
    }
  };

  // 确认弹窗和设置浮层不叠着开。
  const releaseAll = () => {
    setOpen(false);
    useModals.getState().openModal({ kind: "release-all" });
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
      error={
        save.isError
          ? {
              message: `保存设置失败：${errorText(save.error)}`,
              onRetry: () => save.variables && submit(save.variables),
            }
          : null
      }
      title={
        <>
          <span>设置</span>
          <Kbd>⌘,</Kbd>
        </>
      }
    >
      <CardBox>
        <SettingRow
          last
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
      </CardBox>

      <QueryState query={settingsQuery} loadingText="正在读取设置…" errorTitle="读取设置失败">
        {(form) => <KernelSettings form={form} busy={save.isPending} onChange={submit} />}
      </QueryState>

      <Group label="隐私">
        <SettingRow
          last
          title={
            <>
              <span>本地优先 · 零遥测</span>
              <InfoPopover label="了解什么时候联网" side="top">
                <div data-testid="privacy-network" className="flex flex-col gap-[5px]">
                  <div>只在下面三种情况联网：</div>
                  <div>
                    <strong>检查更新</strong>
                    ：启动约 3 秒后查一次（只读模式下不查），以及点「检查更新」时。经本机 git
                    拉取已接入项目锁定的来源，GitHub 来源访问 github.com。
                  </div>
                  <div>
                    <strong>在线搜索</strong>
                    ：在添加弹窗里主动搜索时，经本机 curl 请求 skills.sh，发送搜索词。
                  </div>
                  <div>
                    <strong>拉取来源</strong>
                    ：添加、接入、同步、升级要从 GitHub 来源取内容，或本机缺少锁定版本时，经本机 git
                    访问 github.com，发送仓库名；私有仓库用本机已有的 git 凭据。
                  </div>
                  <PopMuted>使用统计只读本机会话日志。</PopMuted>
                </div>
              </InfoPopover>
            </>
          }
          desc="不需要账号，不上报使用数据"
          control={null}
        />
      </Group>

      <Group label="卸载准备">
        <SettingRow
          last
          title="把软链换回实体文件"
          desc="卸载前做，删掉资产库后工具照常读取"
          control={
            <Button size="sm" aria-label="把软链换回实体文件…" onClick={releaseAll}>
              换回…
            </Button>
          }
        />
      </Group>

      <div className="flex items-center justify-between gap-3 px-1 py-0.5 text-[12px] text-tx-3">
        <span className="inline-flex min-w-0 flex-wrap items-center gap-x-2.5">
          <span className="min-w-0">
            <code className="font-mono text-[11.5px] select-text">~/.fangcun/settings.toml</code> ·
            可手改
          </span>
          <span className="inline-flex items-center gap-1">
            <span>快捷键</span>
            <InfoPopover label="查看键盘快捷键" side="top">
              <PopRow shortcut="⌘K" desc="打开或关闭命令面板" />
              <PopRow shortcut="⌘," desc="打开或关闭设置" />
              <PopRow shortcut="⌘↩" desc="执行弹窗主按钮；没有弹窗时应用待写入改动" />
              <PopRow shortcut="⌘F" desc="聚焦当前页的搜索框" />
              <PopRow shortcut="⌘1–3" desc="收件箱、全局与技能库、时光机" />
              <PopRow shortcut="⌘\" desc="收起或展开侧栏（⌃⌘S 同样）" />
              <PopRow shortcut="↑↓" desc="在列表和命令面板里选择，↩ 打开" />
              <PopRow shortcut="Esc" desc="关闭弹窗、抽屉或气泡" />
            </InfoPopover>
          </span>
        </span>
        <Button size="sm" variant="quiet" onClick={() => void revealSettings()}>
          在访达显示
        </Button>
      </div>
    </ModalDialog>
  );
}

/** 一组设置：小灰字标题加卡片。 */
function Group({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex shrink-0 flex-col gap-1">
      <h3 className="m-0 px-1 text-[11px] font-medium text-tx-3">{label}</h3>
      <CardBox>{children}</CardBox>
    </div>
  );
}

function Stepper({
  value,
  unit,
  label,
  step,
  min,
  max,
  busy,
  onChange,
}: {
  value: number;
  unit: string;
  /** 按钮读屏名里的量，例如「快照保留天数」。 */
  label: string;
  step: number;
  min: number;
  max: number;
  busy: boolean;
  onChange: (value: number) => void;
}) {
  return (
    <div className="flex items-center gap-1.5">
      <Button
        size="sm"
        disabled={busy}
        aria-label={`减少${label}`}
        onClick={() => onChange(Math.max(min, value - step))}
      >
        −
      </Button>
      <strong className="min-w-[46px] text-center font-mono text-[12.5px] text-tx-1">
        {value} {unit}
      </strong>
      <Button
        size="sm"
        disabled={busy}
        aria-label={`增加${label}`}
        onClick={() => onChange(Math.min(max, value + step))}
      >
        +
      </Button>
    </div>
  );
}

/** 写入、快照、通知三组：值都来自 `settings.toml`。 */
function KernelSettings({
  form,
  busy,
  onChange,
}: {
  form: SettingsForm;
  busy: boolean;
  onChange: (form: SettingsForm) => void;
}) {
  return (
    <>
      <Group label="写入">
        <SettingRow
          last
          title={
            <>
              <span>只读模式</span>
              <InfoPopover label="了解只读模式">
                <div>开启后顶部常驻提醒条；文件写入、检查更新和在线搜索都会被拒绝。</div>
              </InfoPopover>
            </>
          }
          desc="拒绝一切写入，只体检和查看"
          control={
            <Switch
              checked={form.readOnly}
              disabled={busy}
              aria-label="只读模式"
              onCheckedChange={(readOnly) => onChange({ ...form, readOnly })}
            />
          }
        />
      </Group>

      <Group label="快照">
        <SettingRow
          title={
            <>
              <span>快照保留天数</span>
              <InfoPopover label="了解快照保留规则">
                <div>
                  每次写入前自动保留一份文件快照，超过天数后清理旧快照，但每个项目至少保留设定数量。
                </div>
              </InfoPopover>
            </>
          }
          desc="过期快照自动清理"
          control={
            <Stepper
              value={form.snapshotDays}
              unit="天"
              label="快照保留天数"
              step={5}
              min={7}
              max={365}
              busy={busy}
              onChange={(snapshotDays) => onChange({ ...form, snapshotDays })}
            />
          }
        />
        <SettingRow
          last
          title="每项目至少保留"
          desc="超过天数也会留存最近快照"
          control={
            <Stepper
              value={form.snapshotKeep}
              unit="个"
              label="最少保留快照数"
              step={5}
              min={5}
              max={100}
              busy={busy}
              onChange={(snapshotKeep) => onChange({ ...form, snapshotKeep })}
            />
          }
        />
      </Group>

      <Group label="通知">
        <SettingRow
          last
          title="本地改动系统通知"
          desc="发现新的本地改动时发一条系统通知"
          control={
            <Switch
              checked={form.notifyDrift}
              disabled={busy}
              aria-label="本地改动系统通知"
              onCheckedChange={(notifyDrift) => onChange({ ...form, notifyDrift })}
            />
          }
        />
      </Group>
    </>
  );
}
