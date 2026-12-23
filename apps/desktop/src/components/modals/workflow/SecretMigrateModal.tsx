import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { NoticeRow, Pill } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { CardBox } from "@/components/ui/Card";
import { ModalDialog } from "@/components/ui/Dialog";
import { EmptyState } from "@/components/ui/EmptyState";
import { QueryState } from "@/components/ui/QueryState";
import { kernel } from "@/ipc/commands";
import { keys } from "@/ipc/queries";
import type { PlanNote, SecretFindingItem } from "@/ipc/types";
import {
  isValidSecretRefName,
  looksLikePlaintextSecret,
  normalizeSecretRefName,
} from "@/lib/format";
import type { WriteResult } from "@/state/modals";
import { PlanSection, usePlanWrite } from "./planWrite";
import { showWritten } from "./success";

/** 内核标了 `manual` 的字段不能自动迁。 */
const isManual = (item: SecretFindingItem) => item.manual === true;

/** 同名冲突时预填的引用名：带项目前缀，避免覆盖别的项目在用的条目。 */
function prefixedRef(item: SecretFindingItem): string {
  const prefix = item.projectName.replace(/[^A-Za-z0-9._-]+/g, "-").replace(/^[^A-Za-z0-9]+/, "");
  return prefix ? `${prefix}-${item.suggestedRef}` : `${item.suggestedRef}-2`;
}

interface Edit {
  refName: string;
  overwrite: boolean;
}

export interface SecretMigrateModalProps {
  findingId: string;
  title: string;
  onClose: () => void;
  onApplied?: (result: WriteResult) => void;
}

/** 明文密钥迁入钥匙串。这里只有名称和位置，密钥的值不经过界面。 */
export function SecretMigrateModal({
  findingId,
  title,
  onClose,
  onApplied,
}: SecretMigrateModalProps) {
  const statusQuery = useQuery({
    queryKey: keys.secretFindingStatus(findingId),
    queryFn: () => kernel.secretFindingStatus(findingId),
    retry: false,
  });
  const items = statusQuery.data ?? [];
  const manual = items.filter(isManual);
  const [edits, setEdits] = useState<Record<string, Edit>>({});

  const entries = items
    .filter((item) => !isManual(item))
    .map((item) => {
      const edit = edits[item.id] ?? {
        refName: item.collision ? prefixedRef(item) : item.suggestedRef,
        overwrite: false,
      };
      const name = normalizeSecretRefName(edit.refName);
      const invalid = looksLikePlaintextSecret(edit.refName) || !isValidSecretRefName(name);
      return { item, ...edit, name, invalid };
    });
  const invalid = entries.some((e) => e.invalid);
  const overrides = entries.map((e) => ({
    id: e.item.id,
    refName: e.name,
    overwrite: e.overwrite,
  }));
  const unregistered = entries.some((e) => !e.item.registered);
  const allManual = items.length > 0 && entries.length === 0;
  const projectRoots = [...new Set(entries.map((e) => e.item.projectRoot))];

  const flow = usePlanWrite({
    // 不合法的名称不进查询键，也不送内核：用户可能误贴了密钥。
    inputs:
      entries.length > 0 && !invalid && !statusQuery.isError && !statusQuery.isFetching
        ? [findingId, overrides]
        : null,
    load: () => kernel.planSecretMigrate(findingId, overrides),
    // 只认用户自己改的：失败后内核数据变了，失败提示也要留着。
    choiceKey: invalid ? "invalid" : JSON.stringify(edits),
    subject: "迁入钥匙串失败",
    scope: { projects: projectRoots, kind: "finding" },
    onClose,
    onApplied: (applied, plan) => {
      const result = showWritten(
        `已迁入钥匙串（${entries.length} 处）${
          manual.length > 0 ? `，另有 ${manual.length} 处需要手动处理` : ""
        }`,
        applied,
        plan,
      );
      onApplied?.(result);
    },
  });

  const update = (id: string, edit: Edit) => setEdits((prev) => ({ ...prev, [id]: edit }));

  /** 手动处理的项已经在上面单列，内核的同一条提示不再重复。 */
  const listedAbove = (note: PlanNote) =>
    manual.some(
      (m) => note.text.startsWith(`${m.toolNote}（`) && note.text.endsWith(`· ${m.server}）`),
    );

  const first = entries[0]?.item;
  const heading = allManual
    ? `${manual.length} 处明文密钥需要手动处理`
    : entries.length > 1
      ? `将 ${entries.length} 处明文密钥迁入钥匙串`
      : `将明文密钥迁入钥匙串${first ? ` · ${first.field}` : ""}`;

  return (
    <ModalDialog
      open
      onOpenChange={(open) => {
        if (!open && !flow.submitting) onClose();
      }}
      title={heading}
      subtitle={`${title} · 密钥的值不显示${allManual ? "" : "，由方寸从文件读出后写入钥匙串"}`}
      footerLeft={flow.consequence()}
      footerRight={
        <Button disabled={flow.submitting} onClick={onClose}>
          {allManual ? "关闭" : "取消"}
        </Button>
      }
      primaryAction={
        allManual
          ? undefined
          : flow.primaryAction(
              unregistered ? "接入项目并迁入钥匙串" : "迁入钥匙串",
              invalid
                ? "引用名称不合法"
                : statusQuery.data?.length === 0
                  ? "没有可迁入的明文密钥"
                  : null,
            )
      }
      error={flow.error}
    >
      <QueryState
        query={statusQuery}
        loadingText="正在读取明文密钥位置…"
        errorTitle="读取明文密钥位置失败"
        isEmpty={(data) => data.length === 0}
        empty={<EmptyState title="当前未发现需要迁移的明文密钥条目。" />}
      >
        {() => (
          <>
            {entries.some((e) => e.item.collision) ? (
              <NoticeRow tone="warn">
                钥匙串里已有同名、值不同的条目，引用名已预填项目前缀。
              </NoticeRow>
            ) : null}

            {entries.map(({ item, refName, overwrite, invalid: bad }) => (
              <CardBox key={item.id} className="shrink-0">
                <Location item={item}>
                  {!item.registered ? <Pill variant="warn">未接入，会一并接入</Pill> : null}
                  {item.collision ? <Pill variant="danger">钥匙串同名冲突</Pill> : null}
                  {item.alreadyStoredSame ? <Pill variant="ok">钥匙串已有同值</Pill> : null}
                </Location>
                <p className="m-0 text-[12px] text-tx-2">{item.toolNote}</p>
                <label className="flex flex-col gap-[5px]">
                  <strong className="text-[12.5px] text-tx-1">钥匙串引用名</strong>
                  <input
                    type="text"
                    value={refName}
                    disabled={flow.submitting}
                    spellCheck={false}
                    // 改了名字就取消覆盖，覆盖只针对勾选时显示的那个条目。
                    onChange={(e) => update(item.id, { refName: e.target.value, overwrite: false })}
                    className="rounded-sm border border-line-2 bg-raised px-2.5 py-1 text-left font-mono text-[12px] text-tx-1 shadow-1"
                  />
                </label>
                {bad ? (
                  <div role="alert" className="text-[12px] font-medium text-danger">
                    引用名称只能用字母、数字、点、横线和下划线。不要在这里填密钥。
                  </div>
                ) : null}
                {item.collision ? (
                  <label className="inline-flex items-center gap-2 text-[12px] text-tx-2">
                    <input
                      type="checkbox"
                      checked={overwrite}
                      disabled={flow.submitting}
                      onChange={(e) =>
                        update(item.id, {
                          refName: e.target.checked ? item.suggestedRef : prefixedRef(item),
                          overwrite: e.target.checked,
                        })
                      }
                    />
                    <span>
                      改用原名 <code>{item.suggestedRef}</code> 并覆盖钥匙串里的现有值（不能撤销）
                    </span>
                  </label>
                ) : null}
              </CardBox>
            ))}

            {manual.length > 0 ? (
              <CardBox data-testid="manual-secrets" className="shrink-0">
                <strong className="text-[12.5px] text-tx-1">
                  需要手动处理 {manual.length} 处，方寸不改这些字段
                </strong>
                {manual.map((item) => (
                  <div key={item.id} className="flex flex-col gap-0.5">
                    <Location item={item} />
                    <p className="m-0 text-[12px] text-tx-2">{item.toolNote}</p>
                  </div>
                ))}
                {allManual ? (
                  <p className="m-0 text-[12px] text-tx-1">
                    要改的是上面列出的文件和字段：把明文值手动改掉，改完重新体检。
                  </p>
                ) : null}
              </CardBox>
            ) : null}

            {allManual ? null : <PlanSection flow={flow} hideNote={listedAbove} />}
          </>
        )}
      </QueryState>
    </ModalDialog>
  );
}

function Location({ item, children }: { item: SecretFindingItem; children?: React.ReactNode }) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-2">
      <div className="flex min-w-0 flex-wrap items-center gap-1.5 text-[12.5px]">
        <strong className="text-tx-1">{item.projectName}</strong>
        <code className="break-all font-mono text-[11.5px] text-tx-3">
          {item.file} · {item.server}.{item.field}
        </code>
      </div>
      {children ? <div className="flex items-center gap-1.5">{children}</div> : null}
    </div>
  );
}
