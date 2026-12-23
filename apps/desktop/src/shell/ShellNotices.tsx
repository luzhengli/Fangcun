import { listen } from "@tauri-apps/api/event";
import { type ReactNode, useEffect, useLayoutEffect, useState } from "react";
import { create } from "zustand";
import { NoticeRow, type NoticeTone } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { cn } from "@/components/ui/cn";
import { insideTauri } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import { useSettings, useSettingsIssue } from "@/ipc/queries";
import { errorText } from "@/lib/format";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";

/** 现在挂着几条说明。最上面那条占着红绿灯所在的 52px，下面的页面顶栏就不用再让位。 */
const useNoticeCount = create(() => 0);

export function useUnderShellNotice(): boolean {
  return useNoticeCount((count) => count > 0);
}

/** 外壳级的常驻说明，排在各页顶栏之上。 */
export function ShellNotices() {
  return (
    <>
      <SettingsIssueNotice />
      <CloseHintNotice />
    </>
  );
}

/**
 * 设置文件读不出来时内核按只读打开，直到下次启动。
 * 文件改好、又读到开着只读时，页面上已经有只读条，这里不再叠一条。
 */
function SettingsIssueNotice() {
  const issue = useSettingsIssue().data;
  const readOnlyBannerShown = useSettings().data?.readOnly === true;
  const showError = useToast((s) => s.showError);

  if (!issue || readOnlyBannerShown) return null;

  const reveal = () => {
    void kernel
      .revealSettings()
      .catch((error) => showError(`在访达显示设置文件失败：${errorText(error)}`));
  };

  return (
    <NoticeBar
      testId="settings-issue"
      tone="warn"
      action={
        <Button size="sm" onClick={reveal}>
          在访达显示
        </Button>
      }
    >
      <strong>现在是只读模式</strong> · <span className="break-all select-text">{issue}</span>
      。改好这个文件后，退出方寸（⌘Q）再打开。也可以在设置里改任一项，重新保存设置。
    </NoticeBar>
  );
}

/** 第一次关窗的说明（6.1）。事件发出时窗口已经隐藏，所以留到手动关掉为止。 */
function CloseHintNotice() {
  const [shown, setShown] = useState(false);

  useEffect(() => {
    if (!insideTauri()) return;
    let gone = false;
    let stop: (() => void) | undefined;
    void listen("close-hint", () => setShown(true)).then((unlisten) => {
      if (gone) unlisten();
      else stop = unlisten;
    });
    return () => {
      gone = true;
      stop?.();
    };
  }, []);

  if (!shown) return null;

  return (
    <NoticeBar
      testId="close-hint"
      tone="info"
      action={
        <Button size="sm" onClick={() => setShown(false)}>
          关闭说明
        </Button>
      }
    >
      <strong>关闭窗口只是隐藏，方寸仍在运行。</strong>
      点菜单栏图标里的「打开方寸」或 Dock 图标再打开；按 ⌘Q 退出。
    </NoticeBar>
  );
}

/** 与页面顶栏同高（52px），侧栏收起或窄窗时给 macOS 红绿灯让位，空白处可拖动窗口。 */
function NoticeBar({
  testId,
  tone,
  action,
  children,
}: {
  testId: string;
  tone: NoticeTone;
  action: ReactNode;
  children: ReactNode;
}) {
  const sidebarCollapsed = useUi((s) => s.sidebarCollapsed);
  const tauriOverlay = insideTauri() || document.documentElement.dataset.tauriOverlay === "true";

  useLayoutEffect(() => {
    useNoticeCount.setState((count) => count + 1, true);
    return () => useNoticeCount.setState((count) => count - 1, true);
  }, []);

  return (
    <div
      data-testid={testId}
      data-tauri-drag-region=""
      className={cn(
        "fc-drag-region box-border flex min-h-[52px] shrink-0 flex-col justify-center border-b border-line px-5 py-1.5 max-[960px]:px-3.5",
        tauriOverlay && "max-[960px]:pl-[82px]",
        sidebarCollapsed && tauriOverlay && "min-[960px]:pl-[82px]",
      )}
    >
      <NoticeRow tone={tone} density="compact" role="status" action={action} className="fc-no-drag">
        {children}
      </NoticeRow>
    </div>
  );
}
