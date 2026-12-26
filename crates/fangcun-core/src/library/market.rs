//! 公开市场（F2、M1-pre-08）：skills.sh，只用来搜索和发现。
//!
//! 用的是 `skills` 命令行也在用的接口 `GET https://skills.sh/api/search?q=<词>`。
//! 只在人主动搜索时请求，只发搜索词。搜到的项落成 `github:<owner>/<repo>` 来源，
//! 之后照 git 来源解析（[`super::source`]）。
//!
//! 请求用本机的 `curl`，不为一个请求引入 HTTP 库。

use std::process::{Command, Stdio};

use serde::Deserialize;

use crate::model::SourceRef;
use crate::{Error, Result};

const SEARCH_URL: &str = "https://skills.sh/api/search";

/// 一条搜索结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketHit {
    /// skill 的名字，也是清单里的键。
    pub name: String,
    pub source: SourceRef,
    /// skills.sh 统计的安装次数，用来排序。
    pub installs: u64,
}

/// 像本机路径的输入：绝对路径、`~`、`.` 开头、反斜杠开头或 `file:`。
pub(crate) fn looks_like_path(input: &str) -> bool {
    let input = input.trim();
    input.starts_with(['/', '~', '.', '\\'])
        || input
            .get(..5)
            .is_some_and(|p| p.eq_ignore_ascii_case("file:"))
}

/// skill 名字的写法：字母、数字、`-`、`_`、`.`，不以 `.`、`-` 开头。
pub(crate) fn looks_like_name(input: &str) -> bool {
    !input.is_empty()
        && !input.starts_with(['.', '-'])
        && input
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// 像明文密钥的输入：整段或其中某个词。这样的输入不发出去，报错里也不回显。
pub(crate) fn looks_like_secret_input(input: &str) -> bool {
    let secret = |text: &str| {
        crate::secrets::looks_like_secret("name", text)
            || crate::secrets::looks_like_arg_secret(text)
    };
    if input.split_whitespace().any(secret) {
        return true;
    }
    match input.trim().split_once(char::is_whitespace) {
        // 「token counter」这样的搜索词开头像鉴权方案：后面是一长串带数字的才当密钥。
        Some((head, rest))
            if ["bearer", "basic", "token", "apikey"]
                .iter()
                .any(|s| head.eq_ignore_ascii_case(s)) =>
        {
            let rest = rest.trim();
            !rest.contains(char::is_whitespace)
                && (rest.len() >= 20 || rest.len() >= 8 && rest.bytes().any(|b| b.is_ascii_digit()))
        }
        _ => secret(input),
    }
}

/// 搜索请求的 `curl` 参数。搜索词是请求里唯一来自本机的内容，像路径、像密钥的在这里拒绝。
fn request_args(query: &str) -> Result<Vec<String>> {
    if looks_like_path(query) {
        return Err(Error::Source("本机路径不会发给 skills.sh".to_owned()));
    }
    if looks_like_secret_input(query) {
        return Err(Error::Source(
            "这个输入像密钥，不会发给 skills.sh".to_owned(),
        ));
    }
    Ok([
        "-fsS",
        "--max-time",
        "15",
        "-G",
        "--data-urlencode",
        &format!("q={query}"),
        "--",
        SEARCH_URL,
    ]
    .map(str::to_owned)
    .to_vec())
}

pub fn search(query: &str) -> Result<Vec<MarketHit>> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let output = Command::new("curl")
        .args(request_args(query)?)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Error::Source(format!("运行 curl 失败：{e}")))?;
    if !output.status.success() {
        return Err(Error::Source(format!(
            "搜索 skills.sh 失败：{}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    parse(&output.stdout)
}

#[derive(Deserialize)]
struct Response {
    #[serde(default)]
    skills: Vec<RawHit>,
}

#[derive(Deserialize)]
struct RawHit {
    name: String,
    source: Option<String>,
    #[serde(default)]
    installs: u64,
}

/// 解析接口的返回。来源不是 `owner/repo` 的结果（例如其他站点的 well-known 来源）丢掉，
/// 方寸只认 `github:`。
pub(crate) fn parse(body: &[u8]) -> Result<Vec<MarketHit>> {
    let response: Response = serde_json::from_slice(body).map_err(|e| Error::Parse {
        origin: "skills.sh 的搜索结果".to_owned(),
        message: e.to_string(),
    })?;
    Ok(response
        .skills
        .into_iter()
        .filter_map(|hit| {
            let source = hit.source?;
            let (owner, repo) = source.split_once('/')?;
            let plain = |s: &str| {
                !s.is_empty()
                    && !s.starts_with(['.', '-'])
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
            };
            (plain(owner) && plain(repo)).then(|| MarketHit {
                name: hit.name,
                source: SourceRef(format!("github:{owner}/{repo}")),
                installs: hit.installs,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_never_reach_the_request() {
        for input in [
            "/Users/a/tdd",
            "~/tdd",
            "./tdd",
            "../tdd",
            "file:///a",
            "FILE:a",
        ] {
            assert!(request_args(input).is_err(), "{input}");
        }
        let args = request_args("test driven").unwrap();
        assert!(args.contains(&"q=test driven".to_owned()), "{args:?}");
    }

    #[test]
    fn keys_never_reach_the_request() {
        let fake = "sk-test-fake-value-for-unit-test";
        for input in [
            fake.to_owned(),
            format!("  {fake}  "),
            format!("API_KEY={fake}"),
            format!("Bearer {fake}"),
            format!("find {fake}"),
            format!("https://me:{fake}@example.com/x"),
            "Bearer abc123def456".to_owned(),
            "Authorization: Bearer abc123def456".to_owned(),
        ] {
            let error = request_args(&input).unwrap_err().to_string();
            assert!(error.contains("像密钥"), "{error}");
            assert!(!error.contains(fake), "回显了输入");
        }
        for input in [
            "auth",
            "token counter",
            "basic setup guide",
            "owner/auth-kit@tdd",
        ] {
            assert!(request_args(input).is_ok(), "{input}");
        }
    }

    #[test]
    fn keeps_github_hits_and_maps_them_to_sources() {
        // 2026-11-19 实际返回的样子，删掉了计时字段。
        let body = br#"{"query":"tdd","searchType":"fuzzy","skills":[
            {"id":"mattpocock/skills/tdd","source":"mattpocock/skills","skillId":"tdd","name":"tdd","installs":1255353},
            {"id":"x","source":"example.com","skillId":"y","name":"y","installs":3},
            {"id":"z","source":"../evil/repo","skillId":"z","name":"z","installs":1}
        ],"count":3}"#;
        let hits = parse(body).unwrap();
        assert_eq!(
            hits,
            [MarketHit {
                name: "tdd".to_owned(),
                source: SourceRef("github:mattpocock/skills".to_owned()),
                installs: 1_255_353,
            }]
        );
    }
}
