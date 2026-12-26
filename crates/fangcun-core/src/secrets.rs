//! 密钥（F6、7.5、M1-17）：MCP 密钥存进 macOS 钥匙串。
//!
//! - 清单里写引用 `secret:<名称>`。同步时提交进仓库的配置只写环境变量引用（各工具的写法见适配器
//!   `[mcp-fields]` 的 `env-reference`、`env-forward`），明文只落在工具的个人层（9.3）。
//! - 钥匙串条目的服务名是 `fangcun`，账户名是密钥名称。
//! - 存入、替换、删除各记一条活动，只记名称和位置，从不记值，不提供回滚（9.3）。
//! - 密钥的值只在本模块和物化器写个人层配置的那一步出现，不进日志、不过 IPC、不进快照：
//!   快照里方寸写的明文换成 [`marker`]，回滚时再从钥匙串取回（见 `materializer::snapshot`）。

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Mutex;

use crate::{Error, Result};

/// 清单里引用密钥的前缀，例如 `secret:github-token`。
pub const SECRET_PREFIX: &str = "secret:";

/// 钥匙串条目的服务名。
pub const KEYCHAIN_SERVICE: &str = "fangcun";

/// 密钥的值。`Debug` 不输出内容，防止被打进日志或错误信息。
#[derive(Clone, PartialEq, Eq)]
pub struct SecretValue(String);

impl SecretValue {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// 取出明文。只应在写入本地配置的那一步调用。
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretValue(***)")
    }
}

/// `secret:<名称>` 里的名称。不是引用时为空。
pub fn reference(value: &str) -> Option<&str> {
    value.strip_prefix(SECRET_PREFIX)
}

/// 名称只许字母、数字、`.`、`_`、`-`，1 到 64 个字符，且不得看起来像明文凭据（B08）。
///
/// 报错信息绝不回显原始输入，防止用户误把明文密钥贴进输入框后经错误消息泄露。
pub fn check_name(name: &str) -> Result<()> {
    let syntax_ok = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if !syntax_ok {
        return Err(Error::Secret(
            "密钥名称不合规：只能用字母、数字、.、_、-，长度为 1 到 64 个字符".to_owned(),
        ));
    }
    if SECRET_PREFIXES.iter().any(|p| name.starts_with(p)) && name.len() >= 12 {
        return Err(Error::Secret(
            "密钥名称看起来像真实密钥值，请改用简短标识名（如 github-token），不要把密钥本身填作名称"
                .to_owned(),
        ));
    }
    Ok(())
}

/// 常见密钥的前缀。
const SECRET_PREFIXES: &[&str] = &[
    "ghp_",
    "gho_",
    "ghs_",
    "github_pat_",
    "sk-",
    "sk_live_",
    "sk_test_",
    "xoxb-",
    "xoxp-",
    "AKIA",
    "glpat-",
    "AIza",
    "eyJ",
];

fn is_empty_or_ref(value: &str) -> bool {
    let v = value.trim();
    v.is_empty()
        || v == REDACTED_PLACEHOLDER
        || v.starts_with('$')
        || v.starts_with(SECRET_PREFIX)
        || (v.starts_with("«fangcun-secret") && v.ends_with('»'))
}

/// 去掉 HTTP 鉴权头里常见的前缀（`Bearer `、`Basic `、`Token `、`ApiKey `），取出后面的凭据主体。
fn strip_auth_scheme(value: &str) -> (&str, bool) {
    for scheme in ["bearer ", "basic ", "token ", "apikey "] {
        if let Some(prefix) = value.get(..scheme.len())
            && prefix.eq_ignore_ascii_case(scheme)
        {
            return (value[scheme.len()..].trim(), true);
        }
    }
    (value, false)
}

/// 键名是否属于敏感凭据字段（统一覆盖 env、HTTP header 与 oauth 字段）。
pub fn is_secret_key_name(name: &str) -> bool {
    let normalized = name.trim().to_ascii_uppercase().replace('-', "_");
    if normalized.is_empty() {
        return false;
    }
    if matches!(
        normalized.as_str(),
        "AUTH" | "X_AUTH" | "AUTHORIZATION" | "PROXY_AUTHORIZATION" | "COOKIE" | "SET_COOKIE"
    ) || normalized.starts_with("AUTH_")
        || normalized.ends_with("_AUTH")
        || normalized.contains("_AUTH_")
    {
        return true;
    }
    [
        "TOKEN",
        "SECRET",
        "PASSWORD",
        "PASSWD",
        "API_KEY",
        "APIKEY",
        "ACCESS_KEY",
        "PRIVATE_KEY",
        "CLIENT_SECRET",
        "AUTHORIZATION",
        "COOKIE",
        "CREDENTIAL",
        "BEARER",
        "SIGNING_KEY",
        "ENCRYPTION_KEY",
        "SESSION_KEY",
    ]
    .iter()
    .any(|k| normalized.contains(k))
}

fn contains_url_basic_auth(value: &str) -> bool {
    let Some(pos) = value.find("://") else {
        return false;
    };
    let rest = &value[pos + 3..];
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let Some((userinfo, host)) = authority.rsplit_once('@') else {
        return false;
    };
    if host.is_empty() || userinfo.is_empty() {
        return false;
    }
    if let Some((_, pass)) = userinfo.split_once(':') {
        !is_empty_or_ref(pass)
    } else {
        !is_empty_or_ref(userinfo)
    }
}

/// 看起来像明文密钥：已知前缀、URL 内嵌凭据、鉴权方案前缀，或敏感键名携带非引用明文值（B08/B09）。
pub fn looks_like_secret(name: &str, value: &str) -> bool {
    let value = value.trim();
    if is_empty_or_ref(value) {
        return false;
    }
    let (payload, has_scheme) = strip_auth_scheme(value);
    if is_empty_or_ref(payload) {
        return false;
    }
    if SECRET_PREFIXES.iter().any(|p| payload.starts_with(p)) && payload.len() >= 12 {
        return true;
    }
    if contains_url_basic_auth(payload) {
        return true;
    }
    if has_scheme {
        return true;
    }
    is_secret_key_name(name)
}

/// 统一的 HTTP 请求头明文密钥判定（B09：扫描、迁移、全局移除、脱敏共用唯一实现）。
pub fn looks_like_header_secret(name: &str, value: &str) -> bool {
    looks_like_secret(name, value)
}

/// 按容器类型统一的明文密钥判定（B09）：
/// - `"oauth"` / `"oauth.clientSecret"`：键名像密钥（[`is_secret_key_name`]）或值像密钥才算；
///   `clientId`、各种网址这类公开配置不算；
/// - `"headers"`：调用 [`looks_like_header_secret`]；
/// - `"env"` 或其他：调用 [`looks_like_secret`]。
pub fn looks_like_secret_in_container(container: &str, name: &str, value: &str) -> bool {
    if is_empty_or_ref(value) {
        return false;
    }
    let c = container.to_ascii_lowercase();
    if c == "oauth" || c == "oauth.clientsecret" {
        return looks_like_oauth_secret(name, value);
    }
    if c == "headers" {
        return looks_like_header_secret(name, value);
    }
    looks_like_secret(name, value)
}

/// `oauth` 里的字段。`tokenEndpoint` 这类键名带着 `token`、值是不带凭据的网址，不算。
fn looks_like_oauth_secret(name: &str, value: &str) -> bool {
    let key = name.to_ascii_lowercase();
    let names_a_url = ["url", "uri", "endpoint"]
        .iter()
        .any(|suffix| key.ends_with(suffix));
    let value = value.trim();
    if names_a_url && (value.starts_with("https://") || value.starts_with("http://")) {
        return contains_url_basic_auth(value) || url_query_has_secret(value);
    }
    looks_like_secret(name, value)
}

/// 一个服务的 `oauth` 表里像明文密钥的字符串（含嵌套表和数组里的）：（`oauth.` 开头的字段路径，值）。
/// 体检、迁移、移出全局和快照落盘前的核对同一口径。
pub(crate) fn oauth_secrets(oauth: &serde_json::Value) -> Vec<(String, &str)> {
    fn walk<'v>(value: &'v serde_json::Value, path: &str, out: &mut Vec<(String, &'v str)>) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, child) in map {
                    let next = format!("{path}.{key}");
                    match child.as_str() {
                        Some(text) if looks_like_secret_in_container("oauth", key, text) => {
                            out.push((next, text));
                        }
                        Some(_) => {}
                        None => walk(child, &next, out),
                    }
                }
            }
            serde_json::Value::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    walk(item, &format!("{path}[{i}]"), out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(oauth, "oauth", &mut out);
    out
}

/// `oauth` 里一个字段在钥匙串引用名里的写法。
pub(crate) fn oauth_slug(path: &str) -> String {
    if path == "oauth.clientSecret" {
        "oauth-client-secret".to_owned()
    } else {
        path.replace('.', "-")
    }
}

/// TOML 配置按 JSON 的样子读，两种格式的字段用同一套代码认。读不懂时为空。
pub(crate) fn toml_as_json(text: &str) -> Option<serde_json::Value> {
    toml::from_str::<toml::Value>(text)
        .ok()
        .and_then(|v| serde_json::to_value(v).ok())
}

/// 网址的查询串里有没有带着凭据的参数。
fn url_query_has_secret(url: &str) -> bool {
    let Some((_, query)) = url.split_once('?') else {
        return false;
    };
    query
        .split(['&', '#'])
        .filter_map(|pair| pair.split_once('='))
        .any(|(key, value)| !value.is_empty() && looks_like_secret(key, value))
}

/// 检查单条命令行参数是否内嵌明文密钥（B08：`--token=...`、`-H=Authorization: Bearer ...`、URL 凭据等）。
pub fn looks_like_arg_secret(arg: &str) -> bool {
    let trimmed = arg.trim();
    if trimmed.is_empty() {
        return false;
    }
    if looks_like_secret("", trimmed) {
        return true;
    }
    if let Some((lhs, rhs)) = trimmed.split_once('=') {
        let key = lhs.trim_start_matches('-');
        let val = rhs.trim();
        if looks_like_secret(key, val) {
            return true;
        }
        if let Some((hk, hv)) = val.split_once(':')
            && looks_like_header_secret(hk.trim(), hv.trim())
        {
            return true;
        }
    }
    if let Some((hk, hv)) = trimmed.split_once(':')
        && !trimmed.contains("://")
        && looks_like_header_secret(hk.trim(), hv.trim())
    {
        return true;
    }
    false
}

fn is_secret_cli_flag(arg: &str) -> bool {
    let trimmed = arg.trim();
    if !trimmed.starts_with('-') || trimmed.contains('=') {
        return false;
    }
    let flag = trimmed.trim_start_matches('-');
    is_secret_key_name(flag)
}

/// 检查完整命令行参数数组是否包含明文密钥（覆盖 `--token=abc` 及成对参数 `--token abc`、`-H "Authorization: ..."`）。
pub fn args_contain_secret(args: &[String]) -> bool {
    for (idx, arg) in args.iter().enumerate() {
        if looks_like_arg_secret(arg) {
            return true;
        }
        let flag = arg.trim().trim_start_matches('-');
        if arg.starts_with('-')
            && !arg.contains('=')
            && let Some(next) = args.get(idx + 1)
        {
            if is_secret_cli_flag(arg) && !is_empty_or_ref(next) {
                return true;
            }
            if matches!(flag, "H" | "header")
                && let Some((hk, hv)) = next.split_once(':')
                && looks_like_header_secret(hk.trim(), hv.trim())
            {
                return true;
            }
        }
    }
    false
}

/// 脱敏输出用的占位文本（绝不泄露任何密钥明文，规则 9）。
pub const REDACTED_PLACEHOLDER: &str = "[REDACTED]";

/// 对文本按结构化格式（JSON/JSONC/TOML）做完整脱敏（B05）；
/// - 扩展名为 `.json`/`.jsonc`/`.toml` 但无法可靠解析时返回 `None`（由调用方拒绝暴露或省略 diff）；
/// - 普通文本（`.md`/`.sh`/`.txt` 等）走全行多匹配 [`redact_text`]。
pub fn redact_structured_text(
    text: &str,
    path_hint: Option<&std::path::Path>,
    known: &[(String, SecretValue)],
) -> Option<(String, u32)> {
    let ext = path_hint
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    let trimmed = text.trim_start();
    let looks_json = matches!(ext.as_deref(), Some("json" | "jsonc"))
        || (ext.is_none() && (trimmed.starts_with('{') || trimmed.starts_with('[')));
    let looks_toml = matches!(ext.as_deref(), Some("toml"));

    if looks_json {
        let mut val = crate::materializer::jsonc::parse_value(text).ok()?;
        let mut count = redact_json_value(&mut val, None, known);
        let rendered = serde_json::to_string_pretty(&val).ok()?;
        let (safe, extra) = redact_text(&rendered, known);
        count = count.saturating_add(extra);
        return Some((safe, count));
    }
    if looks_toml {
        let mut doc: toml_edit::DocumentMut = text.parse().ok()?;
        let mut count = redact_toml_table(doc.as_table_mut(), None, known);
        let rendered = doc.to_string();
        let (safe, extra) = redact_text(&rendered, known);
        count = count.saturating_add(extra);
        return Some((safe, count));
    }
    Some(redact_text(text, known))
}

fn known_matches_exact(value: &str, known: &[(String, SecretValue)]) -> bool {
    !value.is_empty()
        && known.iter().any(|(_, sec)| {
            let p = sec.expose();
            !p.is_empty() && (value == p || (p.len() >= 4 && value.contains(p)))
        })
}

fn redact_json_value(
    val: &mut serde_json::Value,
    container: Option<&str>,
    known: &[(String, SecretValue)],
) -> u32 {
    let mut count = 0u32;
    match val {
        serde_json::Value::Object(map) => {
            for (k, v) in map.iter_mut() {
                let next_container = match k.as_str() {
                    "env" => Some("env"),
                    "headers" | "http_headers" => Some("headers"),
                    "oauth" => Some("oauth"),
                    _ => container,
                };
                match v {
                    serde_json::Value::String(s) => {
                        let c = next_container.unwrap_or("env");
                        let should = known_matches_exact(s, known)
                            || looks_like_secret_in_container(c, k, s)
                            || looks_like_arg_secret(s);
                        if should && s != REDACTED_PLACEHOLDER {
                            *s = REDACTED_PLACEHOLDER.to_owned();
                            count = count.saturating_add(1);
                        }
                    }
                    _ => {
                        count = count.saturating_add(redact_json_value(v, next_container, known));
                    }
                }
            }
        }
        serde_json::Value::Array(arr) => {
            let mut next_is_secret = false;
            let mut next_is_header = false;
            for item in arr.iter_mut() {
                if let serde_json::Value::String(s) = item {
                    let should = known_matches_exact(s, known)
                        || looks_like_arg_secret(s)
                        || (next_is_secret && !is_empty_or_ref(s))
                        || (next_is_header
                            && s.split_once(':').is_some_and(|(hk, hv)| {
                                looks_like_header_secret(hk.trim(), hv.trim())
                            }));
                    next_is_secret = is_secret_cli_flag(s);
                    next_is_header = matches!(s.trim(), "-H" | "--header");
                    if should && s != REDACTED_PLACEHOLDER {
                        *s = REDACTED_PLACEHOLDER.to_owned();
                        count = count.saturating_add(1);
                    }
                } else {
                    next_is_secret = false;
                    next_is_header = false;
                    count = count.saturating_add(redact_json_value(item, container, known));
                }
            }
        }
        serde_json::Value::String(s)
            if (known_matches_exact(s, known) || looks_like_arg_secret(s))
                && s != REDACTED_PLACEHOLDER =>
        {
            *s = REDACTED_PLACEHOLDER.to_owned();
            count = count.saturating_add(1);
        }
        _ => {}
    }
    count
}

fn redact_toml_table(
    table: &mut toml_edit::Table,
    container: Option<&str>,
    known: &[(String, SecretValue)],
) -> u32 {
    let mut count = 0u32;
    let keys: Vec<String> = table.iter().map(|(k, _)| k.to_owned()).collect();
    for k in keys {
        let next_container = match k.as_str() {
            "env" => Some("env"),
            "headers" | "http_headers" => Some("headers"),
            "oauth" => Some("oauth"),
            _ => container,
        };
        if let Some(item) = table.get_mut(&k) {
            count = count.saturating_add(redact_toml_item(&k, item, next_container, known));
        }
    }
    count
}

fn redact_toml_item(
    key: &str,
    item: &mut toml_edit::Item,
    container: Option<&str>,
    known: &[(String, SecretValue)],
) -> u32 {
    let mut count = 0u32;
    match item {
        toml_edit::Item::Value(v) => {
            count = count.saturating_add(redact_toml_value(key, v, container, known));
        }
        toml_edit::Item::Table(t) => {
            count = count.saturating_add(redact_toml_table(t, container, known));
        }
        toml_edit::Item::ArrayOfTables(arr) => {
            for t in arr.iter_mut() {
                count = count.saturating_add(redact_toml_table(t, container, known));
            }
        }
        toml_edit::Item::None => {}
    }
    count
}

fn redact_toml_value(
    key: &str,
    val: &mut toml_edit::Value,
    container: Option<&str>,
    known: &[(String, SecretValue)],
) -> u32 {
    let mut count = 0u32;
    match val {
        toml_edit::Value::String(fs) => {
            let s = fs.value();
            let c = container.unwrap_or("env");
            let should = known_matches_exact(s, known)
                || looks_like_secret_in_container(c, key, s)
                || looks_like_arg_secret(s);
            if should && s != REDACTED_PLACEHOLDER {
                *val = toml_edit::Value::from(REDACTED_PLACEHOLDER);
                count = count.saturating_add(1);
            }
        }
        toml_edit::Value::InlineTable(t) => {
            let keys: Vec<String> = t.iter().map(|(k, _)| k.to_owned()).collect();
            for k in keys {
                let next_container = match k.as_str() {
                    "env" => Some("env"),
                    "headers" | "http_headers" => Some("headers"),
                    "oauth" => Some("oauth"),
                    _ => container,
                };
                if let Some(v) = t.get_mut(&k) {
                    count = count.saturating_add(redact_toml_value(&k, v, next_container, known));
                }
            }
        }
        toml_edit::Value::Array(arr) => {
            let mut next_is_secret = false;
            let mut next_is_header = false;
            for v in arr.iter_mut() {
                if let toml_edit::Value::String(fs) = v {
                    let s = fs.value().to_owned();
                    let should = known_matches_exact(&s, known)
                        || looks_like_arg_secret(&s)
                        || (next_is_secret && !is_empty_or_ref(&s))
                        || (next_is_header
                            && s.split_once(':').is_some_and(|(hk, hv)| {
                                looks_like_header_secret(hk.trim(), hv.trim())
                            }));
                    next_is_secret = is_secret_cli_flag(&s);
                    next_is_header = matches!(s.trim(), "-H" | "--header");
                    if should && s != REDACTED_PLACEHOLDER {
                        *v = toml_edit::Value::from(REDACTED_PLACEHOLDER);
                        count = count.saturating_add(1);
                    }
                } else {
                    next_is_secret = false;
                    next_is_header = false;
                    count = count.saturating_add(redact_toml_value("", v, container, known));
                }
            }
        }
        _ => {}
    }
    count
}

/// 扫描配置文件（JSON/JSONC/TOML）中未被 `known` 覆盖的明文密钥字段路径（B07 快照防泄密）。
/// 若文件扩展名是配置格式但无法解析，返回 `Err` 阻止静默落盘明文。
pub fn find_unredacted_config_secrets(
    text: &str,
    path: &std::path::Path,
    known: &[(String, SecretValue)],
) -> Result<Vec<String>> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    // 仅检查可能含 MCP 凭据的配置文件（排除 fangcun 自身的锁/清单/台账/登记表）。
    let is_fangcun_meta = matches!(
        file_name,
        "fangcun.toml"
            | "fangcun.lock"
            | "projects.toml"
            | "settings.toml"
            | "sources.toml"
            | "adopted.toml"
            | "skills-lock.json"
            | ".skill-lock.json"
    );
    if is_fangcun_meta {
        return Ok(Vec::new());
    }
    let mut uncovered = Vec::new();
    match ext.as_deref() {
        Some("json" | "jsonc") => {
            let val = crate::materializer::jsonc::parse_value(text).map_err(|msg| {
                Error::Blocked(format!(
                    "无法可靠解析配置文件 {} 以核验明文密钥（{msg}），已阻止写入快照",
                    path.display()
                ))
            })?;
            collect_uncovered_json_secrets(&val, "", None, known, &mut uncovered);
        }
        Some("toml") => {
            let doc: toml_edit::DocumentMut = text.parse().map_err(|e| {
                Error::Blocked(format!(
                    "无法可靠解析配置文件 {} 以核验明文密钥（{e}），已阻止写入快照",
                    path.display()
                ))
            })?;
            collect_uncovered_toml_table(doc.as_table(), "", None, known, &mut uncovered);
        }
        _ => {}
    }
    Ok(uncovered)
}

fn is_covered_by_known(value: &str, known: &[(String, SecretValue)]) -> bool {
    known.iter().any(|(_, sec)| sec.expose() == value)
}

fn collect_uncovered_json_secrets(
    val: &serde_json::Value,
    prefix: &str,
    container: Option<&str>,
    known: &[(String, SecretValue)],
    out: &mut Vec<String>,
) {
    match val {
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                let next_prefix = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                let next_container = match k.as_str() {
                    "env" => Some("env"),
                    "headers" | "http_headers" => Some("headers"),
                    "oauth" => Some("oauth"),
                    _ => container,
                };
                if let serde_json::Value::String(s) = v {
                    if let Some(c) = next_container
                        && looks_like_secret_in_container(c, k, s)
                        && !is_covered_by_known(s, known)
                    {
                        out.push(next_prefix);
                    }
                } else {
                    collect_uncovered_json_secrets(v, &next_prefix, next_container, known, out);
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for (i, item) in arr.iter().enumerate() {
                let next_prefix = format!("{prefix}[{i}]");
                collect_uncovered_json_secrets(item, &next_prefix, container, known, out);
            }
        }
        _ => {}
    }
}

fn collect_uncovered_toml_table(
    table: &toml_edit::Table,
    prefix: &str,
    container: Option<&str>,
    known: &[(String, SecretValue)],
    out: &mut Vec<String>,
) {
    for (k, item) in table {
        let next_prefix = if prefix.is_empty() {
            k.to_owned()
        } else {
            format!("{prefix}.{k}")
        };
        let next_container = match k {
            "env" => Some("env"),
            "headers" | "http_headers" => Some("headers"),
            "oauth" => Some("oauth"),
            _ => container,
        };
        match item {
            toml_edit::Item::Table(t) => {
                collect_uncovered_toml_table(t, &next_prefix, next_container, known, out);
            }
            toml_edit::Item::Value(v) => {
                collect_uncovered_toml_value(k, v, &next_prefix, next_container, known, out);
            }
            toml_edit::Item::ArrayOfTables(arr) => {
                for (i, t) in arr.iter().enumerate() {
                    collect_uncovered_toml_table(
                        t,
                        &format!("{next_prefix}[{i}]"),
                        next_container,
                        known,
                        out,
                    );
                }
            }
            toml_edit::Item::None => {}
        }
    }
}

fn collect_uncovered_toml_value(
    key: &str,
    val: &toml_edit::Value,
    prefix: &str,
    container: Option<&str>,
    known: &[(String, SecretValue)],
    out: &mut Vec<String>,
) {
    match val {
        toml_edit::Value::String(fs) => {
            let s = fs.value();
            if let Some(c) = container
                && looks_like_secret_in_container(c, key, s)
                && !is_covered_by_known(s, known)
            {
                out.push(prefix.to_owned());
            }
        }
        toml_edit::Value::InlineTable(t) => {
            for (k, v) in t {
                let next_prefix = format!("{prefix}.{k}");
                let next_container = match k {
                    "env" => Some("env"),
                    "headers" | "http_headers" => Some("headers"),
                    "oauth" => Some("oauth"),
                    _ => container,
                };
                collect_uncovered_toml_value(k, v, &next_prefix, next_container, known, out);
            }
        }
        _ => {}
    }
}

/// 对即将跨 IPC 展示的文本（如 `Change.diff`、`inspect_observed`、`library::diff`）做全量脱敏（B05）：
/// 1. 先按已知密钥表（来自台账、钥匙串与计划）精确替换任意长度的带引号字面量及 >=4 字节裸值；
/// 2. 再全行多匹配扫描所有 JSON/TOML/env/header 键值、鉴权方案（`Bearer ...`）、URL 凭据与已知密钥前缀。
pub fn redact_text(text: &str, known: &[(String, SecretValue)]) -> (String, u32) {
    let mut out = text.to_owned();
    let mut count = 0u32;

    // 1. 已知明文精确脱敏（先长后短，避免子串残留；短密钥也按带引号字面量精确脱敏）。
    let mut sorted: Vec<(&str, &SecretValue)> = known
        .iter()
        .map(|(name, val)| (name.as_str(), val))
        .collect();
    sorted.sort_by_key(|b| std::cmp::Reverse(b.1.expose().len()));
    for (_name, value) in sorted {
        let plain = value.expose();
        if plain.is_empty() {
            continue;
        }
        let json_quoted = serde_json::to_string(plain).unwrap_or_default();
        let json_escaped = json_quoted.trim_matches('"');
        if plain.len() >= 4 {
            for form in [plain, json_escaped] {
                if !form.is_empty() && out.contains(form) {
                    let hits = u32::try_from(out.matches(form).count()).unwrap_or(u32::MAX);
                    out = out.replace(form, REDACTED_PLACEHOLDER);
                    count = count.saturating_add(hits);
                }
            }
        } else {
            // 短密钥（1-3 字节）仅替换精确的带引号字面量，既防泄露又不误伤普通英文单词。
            let quoted_forms = [
                json_quoted.clone(),
                format!("\"{plain}\""),
                format!("'{plain}'"),
            ];
            for q in quoted_forms {
                if !q.is_empty() && out.contains(&q) {
                    let quote_ch = q.chars().next().unwrap_or('"');
                    let replacement = format!("{quote_ch}{REDACTED_PLACEHOLDER}{quote_ch}");
                    let hits = u32::try_from(out.matches(&q).count()).unwrap_or(u32::MAX);
                    out = out.replace(&q, &replacement);
                    count = count.saturating_add(hits);
                }
            }
        }
    }

    // 2. 按行全量多匹配扫描所有键值、鉴权头、URL 凭据与裸密钥前缀（不再停在第一个分隔符，也不因已有 `[REDACTED]` 跳过）。
    let had_trailing_nl = out.ends_with('\n');
    let mut lines: Vec<String> = Vec::new();
    for line in out.lines() {
        let (clean, n) = redact_line(line);
        count = count.saturating_add(n);
        lines.push(clean);
    }
    let mut joined = lines.join("\n");
    if had_trailing_nl {
        joined.push('\n');
    }
    (joined, count)
}

fn redact_line(line: &str) -> (String, u32) {
    let mut out = line.to_owned();
    let mut count = 0u32;

    // 1) 全行多匹配扫描 JSON/TOML/YAML/env 键值（包括压缩 JSON 单行多个键值、嵌套对象 `{"headers":{"Authorization":"Bearer ..."}}`）。
    let (clean, n) = redact_all_kv_in_line(&out);
    out = clean;
    count = count.saturating_add(n);

    // 2) 全行扫描裸鉴权方案值（`Bearer <tok>`、`Basic <tok>`、`Token <tok>`、`ApiKey <tok>`）。
    let (clean, n) = redact_auth_schemes_in_line(&out);
    out = clean;
    count = count.saturating_add(n);

    // 3) 全行扫描 URL basic-auth（`scheme://user:pass@host`）。
    let (clean, n) = redact_url_auth_in_line(&out);
    out = clean;
    count = count.saturating_add(n);

    // 4) 兜底：扫描行内全部残留的已知密钥前缀（例如出现在参数、注释、URL 或脚本里的 `sk-...`、`ghp_...`）。
    for prefix in SECRET_PREFIXES {
        let mut search_from = 0;
        while let Some(rel) = out[search_from..].find(prefix) {
            let start = search_from + rel;
            let boundary_ok = start == 0
                || !out[..start]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
            if !boundary_ok {
                search_from = start + prefix.len();
                continue;
            }
            let rest = &out[start..];
            let end_rel = rest
                .find(|c: char| {
                    c.is_whitespace()
                        || matches!(c, '"' | '\'' | ',' | ';' | ')' | ']' | '}' | '<' | '>')
                })
                .unwrap_or(rest.len());
            let token = &rest[..end_rel];
            if token.len() >= 12 {
                out.replace_range(start..start + end_rel, REDACTED_PLACEHOLDER);
                count = count.saturating_add(1);
                search_from = start + REDACTED_PLACEHOLDER.len();
            } else {
                search_from = start + end_rel.max(1);
            }
        }
    }

    (out, count)
}

/// 扫描行内所有 `key: "val"`、`key = "val"`、`key=val` 匹配（不因前面遇到对象值或 `[REDACTED]` 而停止）。
fn redact_all_kv_in_line(line: &str) -> (String, u32) {
    let mut out = line.to_owned();
    let mut count = 0u32;
    let mut pos = 0usize;

    while pos < out.len() {
        let Some(rel) = out[pos..].find([':', '=']) else {
            break;
        };
        let sep_idx = pos + rel;
        let sep = out.as_bytes()[sep_idx] as char;
        // 跳过 URL 里的 `://`。
        if sep == ':' && out[sep_idx..].starts_with("://") {
            pos = sep_idx + 3;
            continue;
        }
        // 提取紧邻分隔符左侧的键名（支持压缩 JSON `{"headers":{"Authorization":"..."}}`）。
        let left = out[..sep_idx].trim_end();
        let raw_key = extract_key_before_sep(left);
        if raw_key.is_empty() || raw_key.starts_with("@@") {
            pos = sep_idx + 1;
            continue;
        }

        let after = &out[sep_idx + 1..];
        let ws = after.len() - after.trim_start().len();
        let val_pos = sep_idx + 1 + ws;
        let rest = &out[val_pos..];
        if let Some(quote) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') {
            let inner_start = val_pos + 1;
            if let Some(inner_end) = find_closing_quote(&out, inner_start, quote) {
                let val = &out[inner_start..inner_end];
                if val != REDACTED_PLACEHOLDER && looks_like_secret(raw_key, val) {
                    out.replace_range(inner_start..inner_end, REDACTED_PLACEHOLDER);
                    count = count.saturating_add(1);
                    pos = inner_start + REDACTED_PLACEHOLDER.len() + 1;
                } else {
                    pos = inner_end + 1;
                }
                continue;
            }
            pos = sep_idx + 1;
            continue;
        }

        // 无引号值（`.env` / shell `KEY=value` / YAML `Authorization: Bearer ...`）
        if !rest.starts_with('{') && !rest.starts_with('[') {
            let val_end_rel = if sep == '=' {
                rest.find(|c: char| c.is_whitespace() || matches!(c, '#' | ',' | ';' | ')' | '}'))
                    .unwrap_or(rest.len())
            } else {
                rest.find([',', ';', '}', ']']).unwrap_or(rest.len())
            };
            let val = rest[..val_end_rel].trim_end();
            if !val.is_empty() && val != REDACTED_PLACEHOLDER && looks_like_secret(raw_key, val) {
                let replace_end = val_pos + val.len();
                out.replace_range(val_pos..replace_end, REDACTED_PLACEHOLDER);
                count = count.saturating_add(1);
                pos = val_pos + REDACTED_PLACEHOLDER.len();
                continue;
            }
        }
        pos = sep_idx + 1;
    }

    (out, count)
}

fn extract_key_before_sep(left: &str) -> &str {
    if let Some(quote) = left.chars().next_back().filter(|c| *c == '"' || *c == '\'') {
        let without_end = &left[..left.len() - 1];
        if let Some(start) = without_end.rfind(quote) {
            return &without_end[start + 1..];
        }
    }
    let start = left
        .rfind(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')))
        .map_or(0, |idx| idx + 1);
    left[start..].trim_start_matches('-')
}

fn find_closing_quote(s: &str, start: usize, quote: char) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = start;
    let mut escaped = false;
    while i < bytes.len() {
        let b = bytes[i];
        if escaped {
            escaped = false;
        } else if b == b'\\' {
            escaped = true;
        } else if b == quote as u8 {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn redact_auth_schemes_in_line(line: &str) -> (String, u32) {
    let mut out = line.to_owned();
    let mut count = 0u32;
    for scheme in [
        "Bearer ", "bearer ", "Basic ", "basic ", "Token ", "token ", "ApiKey ", "apikey ",
    ] {
        let mut pos = 0usize;
        while let Some(rel) = out[pos..].find(scheme) {
            let start = pos + rel;
            let boundary_ok = start == 0
                || !out[..start]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
            if !boundary_ok {
                pos = start + scheme.len();
                continue;
            }
            let payload_start = start + scheme.len();
            let rest = &out[payload_start..];
            let end_rel = rest
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';' | ')' | ']' | '}')
                })
                .unwrap_or(rest.len());
            let payload = &rest[..end_rel];
            if !is_empty_or_ref(payload) {
                out.replace_range(payload_start..payload_start + end_rel, REDACTED_PLACEHOLDER);
                count = count.saturating_add(1);
                pos = payload_start + REDACTED_PLACEHOLDER.len();
            } else {
                pos = payload_start + end_rel.max(1);
            }
        }
    }
    (out, count)
}

fn redact_url_auth_in_line(line: &str) -> (String, u32) {
    let mut out = line.to_owned();
    let mut count = 0u32;
    let mut pos = 0usize;
    while let Some(rel) = out[pos..].find("://") {
        let auth_start = pos + rel + 3;
        let rest = &out[auth_start..];
        let end_rel = rest
            .find(|c: char| {
                c.is_whitespace() || matches!(c, '/' | '?' | '#' | '"' | '\'' | ',' | ')' | '}')
            })
            .unwrap_or(rest.len());
        let authority = &rest[..end_rel];
        if let Some(at_rel) = authority.rfind('@') {
            let userinfo = &authority[..at_rel];
            if !userinfo.is_empty() && !userinfo.contains(REDACTED_PLACEHOLDER) {
                out.replace_range(auth_start..auth_start + at_rel, REDACTED_PLACEHOLDER);
                count = count.saturating_add(1);
                pos = auth_start + REDACTED_PLACEHOLDER.len() + 1;
                continue;
            }
        }
        pos = auth_start + end_rel.max(1);
    }
    (out, count)
}

/// 明文换成引用时取的名字：服务名加变量名，小写、用 `-` 连接；变量名已经以服务名开头时不重复，
/// 例如 github 的 `GITHUB_TOKEN` 是 `github-token`（7.4 的写法）。
pub fn reference_name(server: &str, var: &str) -> String {
    let slug = |s: &str| -> String {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect::<String>()
            .split('-')
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("-")
    };
    let (server, var) = (slug(server), slug(var));
    if var == server || var.starts_with(&format!("{server}-")) {
        var
    } else {
        format!("{server}-{var}")
    }
}

/// 把一个 MCP 服务 `env` 里看起来像明文密钥的值换成 `secret:<名称>` 引用（7.4、9.3）。
/// 返回换过的 `env` 和换下来的明文（名称、值），明文由调用方在应用时存进钥匙串。
pub fn split_env<'a>(
    server: &str,
    env: impl IntoIterator<Item = (&'a String, &'a String)>,
) -> (BTreeMap<String, String>, Vec<(String, SecretValue)>) {
    let mut out = BTreeMap::new();
    let mut plain: Vec<(String, SecretValue)> = Vec::new();
    for (var, value) in env {
        if looks_like_secret(var, value) {
            let name = reference_name(server, var);
            out.insert(var.clone(), format!("{SECRET_PREFIX}{name}"));
            // 两个变量归到同一个引用名、值又不同时两个都交出去，由调用方按冲突处理。
            let value = SecretValue::new(value.clone());
            if !plain.iter().any(|(n, v)| *n == name && *v == value) {
                plain.push((name, value));
            }
        } else {
            out.insert(var.clone(), value.clone());
        }
    }
    (out, plain)
}

/// 快照里代替明文的占位，回滚时换回钥匙串里的值。
pub fn marker(name: &str) -> String {
    format!("«fangcun-secret:{name}»")
}

/// 密钥的存放处。正式实现是 macOS 钥匙串，测试用 [`MemoryStore`]。
pub trait SecretStore: Send + Sync + fmt::Debug {
    fn get(&self, name: &str) -> Result<Option<SecretValue>>;
    fn set(&self, name: &str, value: &SecretValue) -> Result<()>;
    /// 删除。本来就没有时返回 `false`。
    fn delete(&self, name: &str) -> Result<bool>;
    /// 存着的全部名称，不读值。
    fn names(&self) -> Result<Vec<String>>;
}

/// 本机默认的存放处：macOS 是钥匙串，别的平台还不支持。
pub fn default_store() -> std::sync::Arc<dyn SecretStore> {
    #[cfg(target_os = "macos")]
    {
        std::sync::Arc::new(Keychain)
    }
    #[cfg(not(target_os = "macos"))]
    {
        std::sync::Arc::new(Unsupported)
    }
}

/// macOS 钥匙串里服务名为 `fangcun` 的通用密码。
#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy, Default)]
pub struct Keychain;

#[cfg(target_os = "macos")]
mod keychain {
    use security_framework::base::Error as SfError;
    use security_framework::item::{ItemClass, ItemSearchOptions, Limit};
    use security_framework::passwords;

    use super::{KEYCHAIN_SERVICE, Keychain, SecretStore, SecretValue};
    use crate::{Error, Result};

    /// errSecItemNotFound
    const NOT_FOUND: i32 = -25300;

    fn fail(action: &str, name: &str, e: &SfError) -> Error {
        Error::Secret(format!(
            "钥匙串{action} {name} 失败（{}）",
            e.message()
                .unwrap_or_else(|| format!("OSStatus {}", e.code()))
        ))
    }

    impl SecretStore for Keychain {
        fn get(&self, name: &str) -> Result<Option<SecretValue>> {
            match passwords::get_generic_password(KEYCHAIN_SERVICE, name) {
                Ok(bytes) => String::from_utf8(bytes)
                    .map(|s| Some(SecretValue::new(s)))
                    .map_err(|_| Error::Secret(format!("钥匙串里的 {name} 不是文本"))),
                Err(e) if e.code() == NOT_FOUND => Ok(None),
                Err(e) => Err(fail("读取", name, &e)),
            }
        }

        fn set(&self, name: &str, value: &SecretValue) -> Result<()> {
            passwords::set_generic_password(KEYCHAIN_SERVICE, name, value.expose().as_bytes())
                .map_err(|e| fail("写入", name, &e))
        }

        fn delete(&self, name: &str) -> Result<bool> {
            match passwords::delete_generic_password(KEYCHAIN_SERVICE, name) {
                Ok(()) => Ok(true),
                Err(e) if e.code() == NOT_FOUND => Ok(false),
                Err(e) => Err(fail("删除", name, &e)),
            }
        }

        fn names(&self) -> Result<Vec<String>> {
            let found = ItemSearchOptions::new()
                .class(ItemClass::generic_password())
                .service(KEYCHAIN_SERVICE)
                .load_attributes(true)
                .limit(Limit::All)
                .search();
            let results = match found {
                Ok(results) => results,
                Err(e) if e.code() == NOT_FOUND => return Ok(Vec::new()),
                Err(e) => return Err(fail("列出", KEYCHAIN_SERVICE, &e)),
            };
            let mut names: Vec<String> = results
                .iter()
                .filter_map(|r| r.simplify_dict())
                .filter_map(|d| d.get("acct").cloned())
                .collect();
            names.sort();
            names.dedup();
            Ok(names)
        }
    }
}

/// 还没有钥匙串支持的平台：一律报错，不静默失败（7.3）。
#[cfg(not(target_os = "macos"))]
#[derive(Debug, Clone, Copy, Default)]
pub struct Unsupported;

#[cfg(not(target_os = "macos"))]
impl SecretStore for Unsupported {
    fn get(&self, _name: &str) -> Result<Option<SecretValue>> {
        Err(Error::Secret("这个平台还没有钥匙串支持".to_owned()))
    }
    fn set(&self, _name: &str, _value: &SecretValue) -> Result<()> {
        Err(Error::Secret("这个平台还没有钥匙串支持".to_owned()))
    }
    fn delete(&self, _name: &str) -> Result<bool> {
        Err(Error::Secret("这个平台还没有钥匙串支持".to_owned()))
    }
    fn names(&self) -> Result<Vec<String>> {
        Ok(Vec::new())
    }
}

/// 内存里的存放处。测试用，进程结束就没了。
#[derive(Default)]
pub struct MemoryStore(Mutex<BTreeMap<String, SecretValue>>);

impl fmt::Debug for MemoryStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("MemoryStore")
    }
}

impl MemoryStore {
    pub fn with(entries: &[(&str, &str)]) -> Self {
        Self(Mutex::new(
            entries
                .iter()
                .map(|(k, v)| ((*k).to_owned(), SecretValue::new(*v)))
                .collect(),
        ))
    }

    fn map(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, SecretValue>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl SecretStore for MemoryStore {
    fn get(&self, name: &str) -> Result<Option<SecretValue>> {
        Ok(self.map().get(name).cloned())
    }
    fn set(&self, name: &str, value: &SecretValue) -> Result<()> {
        self.map().insert(name.to_owned(), value.clone());
        Ok(())
    }
    fn delete(&self, name: &str) -> Result<bool> {
        Ok(self.map().remove(name).is_some())
    }
    fn names(&self) -> Result<Vec<String>> {
        Ok(self.map().keys().cloned().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oauth_fields_count_only_when_the_key_or_value_looks_secret() {
        let secret = |k: &str, v: &str| looks_like_secret_in_container("oauth", k, v);
        for (key, value) in [
            ("clientSecret", "abc"),
            ("accessToken", "abc"),
            ("refreshToken", "abc"),
            ("note", "ghp_0123456789abcdef"),
            ("tokenUrl", "https://user:pw@auth.example.invalid/token"),
            (
                "tokenEndpoint",
                "https://auth.example.invalid/token?client_secret=abc",
            ),
        ] {
            assert!(secret(key, value), "{key}");
        }
        for (key, value) in [
            ("clientId", "my-app"),
            ("authServerMetadataUrl", "https://auth.example.invalid/x"),
            ("tokenEndpoint", "https://auth.example.invalid/token"),
            ("redirectUri", "http://localhost:8080/callback"),
            ("clientSecret", "${CLIENT_SECRET}"),
        ] {
            assert!(!secret(key, value), "{key}");
        }
    }

    #[test]
    fn debug_never_prints_the_value() {
        let secret = SecretValue::new("ghp_example");
        assert!(!format!("{secret:?}").contains("ghp_example"));
    }

    #[test]
    fn names_are_checked() {
        assert!(check_name("github-token").is_ok());
        assert!(check_name("a.b_c-1").is_ok());
        assert!(check_name("").is_err());
        assert!(check_name("有空格 的").is_err());
        assert!(check_name("../x").is_err());
    }

    #[test]
    fn references_are_parsed() {
        assert_eq!(reference("secret:github-token"), Some("github-token"));
        assert_eq!(reference("${GITHUB_TOKEN}"), None);
    }

    #[test]
    fn memory_store_round_trips() {
        let store = MemoryStore::default();
        store.set("a", &SecretValue::new("1")).unwrap();
        assert_eq!(store.get("a").unwrap().unwrap().expose(), "1");
        assert_eq!(store.names().unwrap(), vec!["a".to_owned()]);
        assert!(store.delete("a").unwrap());
        assert!(!store.delete("a").unwrap());
    }
}
