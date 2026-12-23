import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/Button";
import { CardBox } from "@/components/ui/Card";
import { ModalDialog } from "@/components/ui/Dialog";
import { EmptyState } from "@/components/ui/EmptyState";
import { QueryState } from "@/components/ui/QueryState";
import { kernel } from "@/ipc/commands";
import { invalidateAfterWrite, keys, useLocalSources } from "@/ipc/queries";
import type { AssetKind, LocalSourceInfo } from "@/ipc/types";
import { errorText } from "@/lib/format";
import { useToast } from "@/state/toast";
import { useWriteBlock } from "../workflow/planWrite";

const INPUT_CLASS =
  "min-w-0 flex-1 rounded-sm border border-line-2 bg-raised px-2.5 py-1 text-left font-mono text-[12px] text-tx-1 shadow-1";

/** 和内核 `is_plain` 一致：来源名只能是这些字符。 */
const SOURCE_NAME = /^[A-Za-z0-9_][A-Za-z0-9_.-]*$/;

/** 弹窗被换掉之后，异步回来的结果不能再关弹窗。 */
function useMounted() {
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  return mounted;
}

/** 登记一个本地来源的表单：只记进方寸的来源表，不写用户文件。 */
function useLocalSourceForm() {
  const client = useQueryClient();
  const sources = useLocalSources(true);
  const writeBlock = useWriteBlock();
  const [name, setName] = useState("");
  const [dir, setDir] = useState("");
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const running = useRef(false);
  const mounted = useMounted();

  const path = dir.trim();
  const label = name.trim();
  // 同名会把原来的目录盖掉，所以读不到列表时也不让登记。
  const invalid =
    writeBlock ??
    (sources.data === undefined
      ? "来源列表还没读到，不能确认是否重名"
      : !path
        ? "先选目录"
        : !path.startsWith("/")
          ? "填完整路径（以 / 开头），或点「选择目录…」"
          : !label
            ? "填来源名称"
            : !SOURCE_NAME.test(label)
              ? "名称只能用字母、数字和 - _ .，不能以 . 或 - 开头"
              : sources.data.some((s) => s.name === label)
                ? "已有同名来源，换一个名称"
                : null);

  const pick = async () => {
    try {
      const picked = await kernel.pickDirectory("选择本地来源目录");
      if (!picked) return;
      setDir(picked);
      setFailure(null);
      const base = picked.replace(/\/+$/, "").split("/").pop() ?? "";
      if (!name.trim() && SOURCE_NAME.test(base)) setName(base);
    } catch (error) {
      setFailure(`选择目录失败：${errorText(error)}`);
    }
  };

  const submit = async (): Promise<LocalSourceInfo | null> => {
    if (invalid || running.current) return null;
    running.current = true;
    setBusy(true);
    setFailure(null);
    try {
      const created = await kernel.addLocalSource(label, path);
      await client.invalidateQueries({ queryKey: keys.localSources });
      setName("");
      setDir("");
      return created;
    } catch (error) {
      const message = `添加本地来源失败：${errorText(error)}`;
      if (mounted.current) setFailure(message);
      else useToast.getState().showError(message);
      return null;
    } finally {
      running.current = false;
      setBusy(false);
    }
  };

  return { sources, name, setName, dir, setDir, pick, submit, busy, invalid, failure, mounted };
}

function LocalSourceFields({ form }: { form: ReturnType<typeof useLocalSourceForm> }) {
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center gap-2 text-[12.5px]">
        <span className="w-10 shrink-0 text-tx-2">目录</span>
        <input
          type="text"
          aria-label="目录"
          value={form.dir}
          onChange={(e) => form.setDir(e.target.value)}
          className={INPUT_CLASS}
        />
        <Button size="sm" onClick={() => void form.pick()}>
          选择目录…
        </Button>
      </div>
      <div className="flex items-center gap-2 text-[12.5px]">
        <span className="w-10 shrink-0 text-tx-2">名称</span>
        <input
          type="text"
          aria-label="名称"
          value={form.name}
          onChange={(e) => form.setName(e.target.value)}
          className={INPUT_CLASS}
        />
      </div>
    </div>
  );
}

export function LocalSourceModal({ onClose }: { onClose: () => void }) {
  const showToast = useToast((s) => s.show);
  const form = useLocalSourceForm();

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open && !form.busy) onClose();
      }}
      compact
      title="添加本地来源"
      subtitle="把本机的一个目录登记为技能来源。只记进方寸的来源表，不改这个目录，也不写项目文件。"
      footerRight={
        <Button disabled={form.busy} onClick={onClose}>
          取消
        </Button>
      }
      primaryAction={{
        label: "添加来源",
        busyLabel: "添加中…",
        busy: form.busy,
        disabled: Boolean(form.invalid),
        disabledReason: form.invalid ?? undefined,
        onAction: () =>
          void form.submit().then((created) => {
            if (!created) return;
            if (form.mounted.current) onClose();
            showToast(`✓ 已添加本地来源 local:${created.name}`);
          }),
      }}
      error={form.failure ? { message: form.failure } : null}
    >
      <fieldset disabled={form.busy} className="m-0 flex min-w-0 flex-col border-0 p-0">
        <CardBox>
          <LocalSourceFields form={form} />
        </CardBox>
      </fieldset>
      <CardBox>
        <strong className="text-[12.5px] text-tx-1">已有来源</strong>
        <QueryState
          query={form.sources}
          loadingText="正在读取本地来源…"
          errorTitle="读取本地来源失败"
          isEmpty={(list) => list.length === 0}
          empty={<EmptyState title="还没有本地来源" className="py-2" />}
          className="py-2"
        >
          {(list) => (
            <ul className="m-0 flex list-none flex-col gap-1 p-0">
              {list.map((s) => (
                <li key={s.name} className="flex flex-wrap items-baseline gap-2 text-[12px]">
                  <span className="font-medium text-tx-1">local:{s.name}</span>
                  <code className="break-all font-mono text-tx-2">{s.path}</code>
                  {s.exists ? null : <span className="text-warn">目录不存在</span>}
                </li>
              ))}
            </ul>
          )}
        </QueryState>
      </CardBox>
    </ModalDialog>
  );
}

export function BindSourceModal({
  asset,
  assetKind,
  onClose,
}: {
  asset: string;
  assetKind: AssetKind;
  onClose: () => void;
}) {
  const client = useQueryClient();
  const showToast = useToast((s) => s.show);
  const form = useLocalSourceForm();
  const writeBlock = useWriteBlock();
  const [source, setSource] = useState("");
  const [adding, setAdding] = useState(false);
  const [saving, setSaving] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const running = useRef(false);
  const mounted = useMounted();

  const value = source.trim();
  const busy = saving || form.busy;

  const save = async () => {
    if (writeBlock || !value || running.current) return;
    running.current = true;
    setSaving(true);
    setFailure(null);
    try {
      await kernel.bindAssetSource(asset, assetKind, value);
    } catch (error) {
      const message = `绑定来源失败：${errorText(error)}`;
      if (mounted.current) setFailure(message);
      else useToast.getState().showError(message);
      running.current = false;
      setSaving(false);
      return;
    }
    if (mounted.current) onClose();
    void invalidateAfterWrite(client, { kind: "adopt" });
    showToast(`✓ 已把 ${asset} 绑定到 ${value}`);
  };

  const addLocal = async () => {
    const created = await form.submit();
    if (!created) return;
    setSource(`local:${created.name}`);
    setAdding(false);
  };

  const error = failure ?? form.failure;

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open && !busy) onClose();
      }}
      compact
      title={`为 ${asset} 绑定来源`}
      subtitle="来源是本地目录或 GitHub 仓库。绑定后可以把它加进项目清单。"
      footerLeft="只改本机资产库的记录"
      footerRight={
        <Button disabled={busy} onClick={onClose}>
          取消
        </Button>
      }
      primaryAction={{
        label: "保存",
        busyLabel: "保存中…",
        busy: saving,
        disabled: Boolean(writeBlock) || !value || form.busy,
        disabledReason: writeBlock ?? (form.busy ? "正在添加来源" : "先填来源"),
        onAction: () => void save(),
      }}
      error={error ? { message: error } : null}
    >
      <fieldset disabled={busy} className="m-0 flex min-w-0 flex-col border-0 p-0">
        <CardBox>
          <label className="flex flex-col gap-[5px]">
            <span className="text-[12.5px] font-medium text-tx-1">来源地址</span>
            <input
              type="text"
              value={source}
              onChange={(e) => setSource(e.target.value)}
              placeholder="local:<名称> 或 github:<账号>/<仓库>"
              className={INPUT_CLASS}
            />
          </label>

          <QueryState
            query={form.sources}
            loadingText="正在读取本地来源…"
            errorTitle="读取本地来源失败"
            className="py-2"
          >
            {(list) =>
              list.length > 0 ? (
                <div className="flex flex-wrap gap-1.5">
                  {list.map((s) => (
                    <Button
                      key={s.name}
                      size="sm"
                      title={s.path}
                      variant={value === `local:${s.name}` ? "activeIcon" : "default"}
                      onClick={() => setSource(`local:${s.name}`)}
                    >
                      local:{s.name}
                    </Button>
                  ))}
                </div>
              ) : null
            }
          </QueryState>

          <div className="border-t border-line pt-2">
            {adding ? (
              <div className="flex flex-col gap-2">
                <LocalSourceFields form={form} />
                <div className="flex flex-wrap items-center gap-1.5">
                  <Button
                    size="sm"
                    busy={form.busy}
                    busyLabel="添加中…"
                    disabled={Boolean(form.invalid)}
                    onClick={() => void addLocal()}
                  >
                    添加来源
                  </Button>
                  <Button size="sm" variant="quiet" onClick={() => setAdding(false)}>
                    收起
                  </Button>
                  <span className="text-[12px] text-tx-3">{form.invalid}</span>
                </div>
              </div>
            ) : (
              <Button size="sm" variant="quiet" onClick={() => setAdding(true)}>
                添加本地来源
              </Button>
            )}
          </div>
        </CardBox>
      </fieldset>
    </ModalDialog>
  );
}
