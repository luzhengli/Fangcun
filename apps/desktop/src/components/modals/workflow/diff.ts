import type { DiffEntry } from "@/components/ui/Card";
import type { FileDiff } from "@/ipc/types";

/** 内核的差异转成着色行。二进制和超出行数上限的部分照实写出来，不能当成没有改动。 */
export function diffEntries(files: readonly FileDiff[]): DiffEntry[] {
  return files.flatMap((f) => [
    { kind: "hunk" as const, text: `@@ ${f.path} (+${f.added} −${f.removed}) @@` },
    ...f.lines.map((line) => ({
      kind:
        line.kind === "add"
          ? ("add" as const)
          : line.kind === "remove"
            ? ("del" as const)
            : line.kind === "hunk"
              ? ("hunk" as const)
              : ("ctx" as const),
      text: line.text,
    })),
    ...(f.binary ? [{ kind: "hunk" as const, text: "二进制文件，不列内容" }] : []),
    ...(f.truncated > 0 ? [{ kind: "hunk" as const, text: `还有 ${f.truncated} 行没有列出` }] : []),
  ]);
}
