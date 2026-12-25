/** 「添加技能或 MCP」的「本机目录」页签：选目录 → 列出里面的技能 → 勾选。列出时只读。 */
import { useEffect, useId, useRef, useState } from "react";
import { StatusDot } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { CardBox, ChoiceCard } from "@/components/ui/Card";
import { cn } from "@/components/ui/cn";
import { EmptyState } from "@/components/ui/EmptyState";
import { QueryState } from "@/components/ui/QueryState";
import { kernel } from "@/ipc/commands";
import { useLocalDirScan, useLocalSources } from "@/ipc/queries";
import type { LocalDirScan, LocalDirSkill } from "@/ipc/types";
import { errorText } from "@/lib/format";
import { CHOICE_LIST_CLASS } from "./choiceList";
import { SOURCE_NAME } from "./sourceName";

/** 来源名停手这么久之后才拿去出计划。 */
const NAME_DEBOUNCE_MS = 300;

const INPUT_CLASS =
  "min-w-0 flex-1 rounded-sm border border-line-2 bg-raised px-2.5 py-1 text-left font-mono text-[12px] text-tx-1 shadow-1 placeholder:text-tx-4";

/** 能勾的项里，同名的只留第一份：一个项目里同名技能只能有一个。 */
function firstPerName(skills: readonly LocalDirSkill[]): LocalDirSkill[] {
  const seen = new Set<string>();
  return skills.filter((s) => {
    if (s.blocked || seen.has(s.name)) return false;
    seen.add(s.name);
    return true;
  });
}

/** 像一个写完整的路径：粘贴这样的内容时直接列出，不等回车。 */
function isFullPath(value: string): boolean {
  return /^['"]?(\/|~\/)/.test(value.trim());
}

/** 页签的状态。放在弹窗里，切走页签再回来不丢。 */
export function useLocalDirTab() {
  const [path, setPath] = useState("");
  const [dir, setDir] = useState<string | null>(null);
  const [picked, setPicked] = useState<readonly string[]>([]);
  // `null`：没改过来源名，跟着内核给的默认值。
  const [typedName, setTypedName] = useState<string | null>(null);
  const [settledName, setSettledName] = useState<string | null>(null);
  const [pickError, setPickError] = useState<string | null>(null);
  const picking = useRef(false);
  const scan = useLocalDirScan(dir);

  useEffect(() => {
    if (typedName === null) return;
    const timer = window.setTimeout(() => setSettledName(typedName), NAME_DEBOUNCE_MS);
    return () => window.clearTimeout(timer);
  }, [typedName]);

  /** 列出一个目录。同一个目录再列一次只重读，换目录时清空选择和来源名。 */
  const open = (value: string) => {
    // 从访达、终端复制来的路径可能带引号。
    const next = value.trim().replace(/^(['"])(.*)\1$/, "$2");
    if (!next) return;
    setPath(next);
    setPickError(null);
    if (next === dir) {
      void scan.refetch();
      return;
    }
    setDir(next);
    setPicked([]);
    setTypedName(null);
    setSettledName(null);
  };

  const pick = async () => {
    if (picking.current) return;
    picking.current = true;
    setPickError(null);
    try {
      const chosen = await kernel.pickDirectory("选择放技能的目录");
      if (chosen) open(chosen);
    } catch (error) {
      setPickError(`选择目录失败：${errorText(error)}`);
    } finally {
      picking.current = false;
    }
  };

  // 读失败时手上的旧结果不能拿来出计划。
  const data = scan.isError ? undefined : scan.data;
  const skills = data?.skills ?? [];
  const selected = firstPerName(skills.filter((s) => picked.includes(s.path)));
  const sourceName = data?.registered ? data.source : (typedName ?? data?.source ?? "").trim();
  const nameProblem =
    !data || data.registered
      ? null
      : !sourceName
        ? "填来源名称"
        : !SOURCE_NAME.test(sourceName)
          ? "只能用字母、数字和 - _ .，不能以 . 或 - 开头。"
          : null;
  const nameSettling = !data?.registered && typedName !== null && typedName !== settledName;

  /** 出计划之前缺什么。 */
  const waiting =
    dir === null
      ? path.trim()
        ? "还没列出技能，先点「列出」"
        : "先选择目录"
      : path.trim() !== dir
        ? // 框里是新路径，下面还是旧目录的技能：不让装错。
          "路径已更改，先点「列出」"
        : scan.isError
          ? "无法读取此目录"
          : !data || scan.isFetching
            ? "正在列出技能…"
            : skills.length === 0
              ? "目录里没有技能"
              : selected.length === 0
                ? "至少勾选 1 个技能"
                : (nameProblem ?? (nameSettling ? "变更清单生成后才能写入" : null));

  const request =
    data && waiting === null
      ? {
          dir: data.dir,
          source: sourceName,
          paths: selected.map((s) => s.path).sort(),
          names: selected.map((s) => s.name),
        }
      : null;

  const toggle = (skill: LocalDirSkill, checked: boolean) => {
    const sameName = new Set(skills.filter((s) => s.name === skill.name).map((s) => s.path));
    setPicked((prev) => {
      if (!checked) return prev.filter((p) => p !== skill.path);
      return [...prev.filter((p) => !sameName.has(p)), skill.path];
    });
  };

  return {
    path,
    setPath,
    dir,
    /** 框里的路径还没列出来。 */
    canList: path.trim() !== "" && path.trim() !== dir,
    open,
    pick,
    pickError,
    scan,
    selected,
    toggle,
    selectAll: () => setPicked(firstPerName(skills).map((s) => s.path)),
    clear: () => setPicked([]),
    nameInput: typedName ?? data?.source ?? "",
    setName: setTypedName,
    sourceName,
    nameProblem,
    waiting,
    request,
  };
}

type LocalDirState = ReturnType<typeof useLocalDirTab>;

export function LocalDirTab({ state, busy }: { state: LocalDirState; busy: boolean }) {
  return (
    <CardBox>
      <div className="flex items-center gap-2">
        <input
          type="text"
          aria-label="粘贴或输入目录路径"
          placeholder="粘贴或输入目录路径"
          value={state.path}
          onChange={(e) => {
            const { value } = e.target;
            const pasted = (e.nativeEvent as InputEvent).inputType === "insertFromPaste";
            if (pasted && isFullPath(value)) state.open(value);
            else state.setPath(value);
          }}
          onKeyDown={(e) => {
            // 输入法选字的回车不算。
            if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
            e.preventDefault();
            state.open(state.path);
          }}
          className={INPUT_CLASS}
        />
        <Button size="sm" disabled={!state.canList} onClick={() => state.open(state.path)}>
          列出
        </Button>
        <Button size="sm" onClick={() => void state.pick()}>
          选择目录…
        </Button>
      </div>

      {state.pickError ? (
        <div role="alert" className="text-[12px] font-medium text-danger">
          {state.pickError}
        </div>
      ) : null}

      {state.dir === null ? (
        <NoDirectory state={state} busy={busy} />
      ) : (
        <QueryState
          query={state.scan}
          loadingText="正在列出技能…"
          errorTitle="无法读取此目录"
          isEmpty={(data) => data.skills.length === 0}
          empty={
            <div className="flex flex-col items-center gap-1 py-4">
              <EmptyState title="目录里没有技能" className="py-0" />
              <p className="m-0 text-center text-[12px] text-tx-3">
                技能是包含 SKILL.md 文件的文件夹。
              </p>
            </div>
          }
          className="py-4"
        >
          {(data) => <SkillChoices data={data} state={state} busy={busy} />}
        </QueryState>
      )}
    </CardBox>
  );
}

function NoDirectory({ state, busy }: { state: LocalDirState; busy: boolean }) {
  const sources = useLocalSources();
  return (
    <>
      <div className="flex flex-col items-center gap-1 py-4">
        <EmptyState title="未选择目录" className="py-0" />
        <p className="m-0 text-center text-[12px] text-tx-3">
          选一个存放技能的目录，列出后勾选；目录里的文件不会被改动。
        </p>
      </div>
      <QueryState
        query={sources}
        loadingText="正在读取本地来源…"
        errorTitle="读取本地来源失败"
        className="py-2"
      >
        {(list) =>
          list.length > 0 ? (
            <div className="flex flex-col gap-[7px]">
              <strong className="text-[12.5px] text-tx-1">用过的目录</strong>
              <div className={CHOICE_LIST_CLASS}>
                {list.map((s) => (
                  <ChoiceCard
                    key={s.name}
                    as="button"
                    disabled={!s.exists || busy}
                    onClick={() => state.open(s.path)}
                  >
                    <span className="min-w-0 flex-1">
                      <span className="block break-all text-[13px] font-semibold text-tx-1">
                        {s.name}
                      </span>
                      <span className="mt-0.5 block break-all font-mono text-[12px] text-tx-2">
                        {s.path}
                      </span>
                    </span>
                    {s.exists ? null : (
                      <span className="inline-flex shrink-0 items-center gap-1.5 text-[12px] text-warn">
                        <StatusDot tone="warn" />
                        已不在原处
                      </span>
                    )}
                  </ChoiceCard>
                ))}
              </div>
            </div>
          ) : null
        }
      </QueryState>
    </>
  );
}

function SkillChoices({
  data,
  state,
  busy,
}: {
  data: LocalDirScan;
  state: LocalDirState;
  busy: boolean;
}) {
  const nameId = useId();
  const noteId = useId();
  const checked = new Set(state.selected.map((s) => s.path));
  const allChecked = firstPerName(data.skills).every((s) => checked.has(s.path));

  return (
    <div className="flex flex-col gap-[7px]">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span role="status" className="text-[12px] text-tx-2">
          共 {data.skills.length} 个技能，已选 {checked.size} 个
        </span>
        <span className="flex items-center gap-1">
          <Button size="sm" variant="quiet" disabled={allChecked} onClick={state.selectAll}>
            全选
          </Button>
          <Button size="sm" variant="quiet" disabled={checked.size === 0} onClick={state.clear}>
            清空选择
          </Button>
        </span>
      </div>

      <div className={CHOICE_LIST_CLASS}>
        {data.skills.map((skill) => {
          const on = checked.has(skill.path);
          // 技能就在所选目录里时相对路径是空的。没写名称的用位置当标题，位置不写两遍。
          const where = skill.path || data.dir;
          const title = skill.name || where;
          return (
            <label
              key={skill.path}
              className={cn(
                "flex w-full items-start gap-2.5 rounded-sm border px-3 py-2 text-left transition-colors duration-fast ease-out-quart",
                skill.blocked
                  ? "border-line bg-sunken"
                  : on
                    ? "border-accent bg-accent-weak"
                    : "border-line-2 bg-raised hover:bg-fill-1 active:bg-fill-2",
              )}
            >
              <input
                type="checkbox"
                checked={on}
                disabled={Boolean(skill.blocked) || busy}
                onChange={(e) => state.toggle(skill, e.target.checked)}
                className="mt-[3px] shrink-0"
              />
              <span className="min-w-0 flex-1">
                <span
                  className={cn(
                    "block break-all text-[13px] font-semibold",
                    skill.blocked ? "text-tx-3" : "text-tx-1",
                  )}
                >
                  {title}
                </span>
                {skill.description ? (
                  <span className="mt-0.5 line-clamp-2 break-words text-[12px] text-tx-2">
                    {skill.description}
                  </span>
                ) : null}
                {title === where ? null : (
                  <span className="mt-0.5 block break-all font-mono text-[11.5px] text-tx-3">
                    {where}
                  </span>
                )}
                {skill.blocked ? (
                  <span className="mt-0.5 block text-[12px] text-warn">{skill.blocked}</span>
                ) : null}
              </span>
            </label>
          );
        })}
      </div>

      {data.registered ? null : (
        <div className="flex flex-col gap-1 border-t border-line pt-2">
          <div className="flex items-center gap-2 text-[12.5px]">
            <label htmlFor={nameId} className="shrink-0 text-tx-2">
              来源名称
            </label>
            <input
              id={nameId}
              type="text"
              value={state.nameInput}
              aria-invalid={state.nameProblem !== null}
              aria-describedby={noteId}
              onChange={(e) => state.setName(e.target.value)}
              className={INPUT_CLASS}
            />
          </div>
          <p id={noteId} className="m-0 break-all text-[12px] text-tx-3">
            清单里写作 local:{state.sourceName || "<名称>"}，队友电脑上用同一名称才能对上。
          </p>
        </div>
      )}
    </div>
  );
}
