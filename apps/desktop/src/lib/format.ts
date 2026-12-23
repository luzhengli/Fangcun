import type { AgentOption } from "@/components/ui/DropdownMenu";
import type { ChangeOp } from "@/ipc/bindings/ChangeOp";
import type { ToolInfo } from "@/ipc/bindings/ToolInfo";
import { IpcError } from "@/ipc/client";

/** 将 token 估算数格式化为 `4.3k`（始终保留 1 位小数，避免与预算上限对齐抖动）。 */
export function fmtK(tokens: number): string {
  return `${(tokens / 1000).toFixed(1)}k`;
}

/** 格式化相对或绝对字节大小。 */
export function fmtBytes(bytes: number): string {
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
  return `${bytes} B`;
}

/** 将相对时间或 ISO 时间戳格式化为简洁中文展示。 */
export function fmtTime(iso: string): string {
  if (!iso) return "";
  // 若本身已是人类可读中文短时间（如示例数据），原样返回
  if (!/^\d{4}-\d{2}-\d{2}/.test(iso)) return iso;
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  const diffMs = Date.now() - date.getTime();
  if (diffMs < 60_000) return "刚刚";
  if (diffMs < 3_600_000) return `${Math.floor(diffMs / 60_000)} 分钟前`;
  const now = new Date();
  const hh = String(date.getHours()).padStart(2, "0");
  const mm = String(date.getMinutes()).padStart(2, "0");
  if (
    date.getFullYear() === now.getFullYear() &&
    date.getMonth() === now.getMonth() &&
    date.getDate() === now.getDate()
  ) {
    return `今天 ${hh}:${mm}`;
  }
  const m = String(date.getMonth() + 1).padStart(2, "0");
  const d = String(date.getDate()).padStart(2, "0");
  return `${m}-${d} ${hh}:${mm}`;
}

/**
 * 零明文前端拦截器：阻止用户误将真实 API Key / Token 输入到名称、命令参数或环境变量字段中。
 * 与 Rust 内核 `looks_like_secret` 双重把关，严防明文密钥越界传输。
 */
const PLAINTEXT_SECRET_RE =
  /(?:^|[\s=:'"])(?:sk-[a-zA-Z0-9_-]{8,}|sk-ant-[a-zA-Z0-9_-]{8,}|ghp_[a-zA-Z0-9]{10,}|github_pat_[a-zA-Z0-9_]{10,}|gho_[a-zA-Z0-9]{10,}|xox[baprs]-[a-zA-Z0-9-]{10,}|AIza[a-zA-Z0-9_-]{16,}|AKIA[0-9A-Z]{12,}|lin_api_[a-zA-Z0-9]{8,}|Bearer\s+\S{6,}|Basic\s+\S{6,})/i;

const EMBEDDED_CRED_FLAG_RE =
  /(?:^|\s)--?(?:token|api[-_]?key|secret|password|passwd|auth|bearer|pat|client[-_]?secret)(?:=|\s+)\S+/i;

const SENSITIVE_ENV_KEY_RE =
  /(?:^|_)(?:KEY|TOKEN|SECRET|PASSWORD|PASSWD|AUTH|CREDENTIAL|PAT|BEARER|COOKIE)(?:$|_)/i;

/** 去掉可选 `secret:` 前缀并修剪空白，与后端 `check_name` 对齐。 */
export function normalizeSecretRefName(name: string): string {
  const trimmed = name.trim();
  return trimmed.startsWith("secret:") ? trimmed.slice("secret:".length).trim() : trimmed;
}

export function looksLikeSensitiveEnvKey(key: string): boolean {
  return SENSITIVE_ENV_KEY_RE.test(key.trim());
}

export function looksLikePlaintextSecret(value: string): boolean {
  const v = value.trim();
  if (!v) return false;
  if (v.startsWith("secret:")) {
    const rest = v.slice("secret:".length).trim();
    return PLAINTEXT_SECRET_RE.test(rest) || EMBEDDED_CRED_FLAG_RE.test(rest);
  }
  return PLAINTEXT_SECRET_RE.test(v) || EMBEDDED_CRED_FLAG_RE.test(v);
}

/** 合法的钥匙串引用名称：仅允许字母、数字、点、横线与下划线，不得含空格、路径符或疑似密钥。 */
export function isValidSecretRefName(name: string): boolean {
  const clean = normalizeSecretRefName(name);
  return /^[a-zA-Z0-9][a-zA-Z0-9._-]{0,63}$/.test(clean) && !looksLikePlaintextSecret(clean);
}

/** 合法的 MCP 服务名：与后端 `plan_add_custom_mcp` 规范一致。 */
export function isValidMcpServiceName(name: string): boolean {
  const clean = name.trim();
  return /^[a-zA-Z0-9_][a-zA-Z0-9._-]{0,63}$/.test(clean) && !looksLikePlaintextSecret(clean);
}

export const AGENT_DESCRIPTIONS: Record<string, string> = {
  "claude-code": "已检测 · 同名技能全局优先",
  codex: "已检测 · 同名技能双份加载",
  antigravity: "已检测 · 同名技能项目优先 · 规则按触发方式加载",
};

export const AGENT_NAMES: Record<string, string> = {
  "claude-code": "Claude Code",
  codex: "Codex",
  antigravity: "Antigravity",
};

export function agentDisplayName(toolId: string): string {
  return AGENT_NAMES[toolId] ?? toolId;
}

export function buildAgentOptions(tools: ToolInfo[] | undefined): AgentOption[] {
  const full = (tools ?? []).filter((t) => t.support === "full");
  if (full.length === 0) {
    return [
      { id: "claude-code", name: "Claude Code", desc: AGENT_DESCRIPTIONS["claude-code"] ?? "" },
      { id: "codex", name: "Codex", desc: AGENT_DESCRIPTIONS.codex ?? "" },
      { id: "antigravity", name: "Antigravity", desc: AGENT_DESCRIPTIONS.antigravity ?? "" },
    ];
  }
  return full.map((t) => ({
    id: t.id,
    name: t.name,
    desc: AGENT_DESCRIPTIONS[t.id] ?? "已检测",
  }));
}

export function mapChangeOp(op: ChangeOp): { badge: "add" | "mod" | "del"; label: string } {
  switch (op) {
    case "add":
      return { badge: "add", label: "新增" };
    case "remove":
      return { badge: "del", label: "移除" };
    default:
      return { badge: "mod", label: "修改" };
  }
}

/** 把内核的 `Change.diff` 文本拆成着色 Diff 行。 */
export function parseUnifiedDiff(diffText: string): Array<{
  kind: "hunk" | "add" | "del" | "ctx";
  text: string;
}> {
  return diffText.split("\n").map((line) => {
    if (line.startsWith("@@") || line.startsWith("+++") || line.startsWith("---")) {
      return { kind: "hunk", text: line };
    }
    if (line.startsWith("+")) return { kind: "add", text: line };
    if (line.startsWith("-")) return { kind: "del", text: line };
    return { kind: "ctx", text: line };
  });
}

/** 写入系统剪贴板（浏览器降级静默吞错，保证交互不报错）。 */
export async function copyText(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // 某些非安全上下文或无头浏览器不允许 clipboard API
  }
  return false;
}

/** 取内核给的原因。只转述 `message`，不拼接请求参数（参数里可能有密钥引用）。 */
export function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** 内核文案里已经写明磁盘现状的说法。 */
const DISK_STATE_RE = /磁盘没有变化|没有改动|请检查当前状态|补偿恢复|未执行任何写入|没有写入/;

/** 内核在动磁盘之前就拒绝的错误。只有这些能由界面说「磁盘没有变化」。 */
const REFUSED_BEFORE_WRITE = new Set([
  "read-only",
  "out-of-scope",
  "stale-plan",
  "plan-not-found",
  "blocked",
  "frozen",
  "busy",
]);

/**
 * 写入（`applyPlan`）失败时的一句话：失败的对象、原因、磁盘现在的样子（7.8）。
 * 以内核写的为准；内核没写时，只有写入前就拒绝的错误能说「没有变化」，其余写「未知」。
 *
 * 用法：`showError(describeWriteFailure("写入 demo 的改动失败", err))`。
 */
export function describeWriteFailure(subject: string, error: unknown): string {
  const reason = errorText(error).replace(/。$/, "");
  if (DISK_STATE_RE.test(reason)) return `${subject}：${reason}`;
  const refused = error instanceof IpcError && REFUSED_BEFORE_WRITE.has(error.code);
  const disk = refused ? "磁盘没有变化" : "磁盘是否已改动未知，请到时光机核对";
  return `${subject}：${reason}。${disk}`;
}
