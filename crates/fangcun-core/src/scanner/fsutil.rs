//! 扫描用的只读文件工具：frontmatter、配置文件的键路径。内容哈希在 `library::content`，这里转出。

use std::fs;
use std::path::{Path, PathBuf};

pub use crate::library::content::{
    DirHashCache, SCRIPT_EXTENSIONS, frontmatter, frontmatter_value, hash_and_inspect_dir,
    hash_bytes, hash_dir, hash_file,
};

/// 不计入内容哈希的文件。
const IGNORED: &[&str] = &[".DS_Store", ".git"];

/// 递归列出目录下的文件，返回相对路径。深度到 8 层为止，防止软链成环。
pub fn list_files(dir: &Path, rel: &Path, out: &mut Vec<PathBuf>, depth: u32) {
    list_files_with_depth(dir, rel, out, depth, None);
}

/// 按最大层数列出目录下的文件，返回相对路径。
/// `max_depth = Some(1)` 表示只读 `dir` 直接包含的文件（严格平铺 1 层，忽略子目录）。
pub fn list_files_with_depth(
    dir: &Path,
    rel: &Path,
    out: &mut Vec<PathBuf>,
    depth: u32,
    max_depth: Option<u32>,
) {
    list_files_reporting(dir, rel, out, depth, max_depth, &mut |_, _| {});
}

/// 同 [`list_files_with_depth`]，打不开的目录和指不到东西的软链交给 `failed`。
pub(crate) fn list_files_reporting(
    dir: &Path,
    rel: &Path,
    out: &mut Vec<PathBuf>,
    depth: u32,
    max_depth: Option<u32>,
    failed: &mut dyn FnMut(&Path, &std::io::Error),
) {
    if depth > 8 {
        return;
    }
    if let Some(limit) = max_depth
        && depth >= limit
    {
        return;
    }
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            failed(dir, &e);
            return;
        }
    };
    let descend = max_depth.is_none_or(|limit| depth + 1 < limit);
    for entry in entries.flatten() {
        let name = entry.file_name();
        if IGNORED.iter().any(|ignored| name == *ignored) {
            continue;
        }
        let path = entry.path();
        let rel_path = rel.join(&name);
        if path.is_dir() {
            if descend {
                list_files_reporting(&path, &rel_path, out, depth + 1, max_depth, failed);
            }
        } else if path.is_file() {
            out.push(rel_path);
        } else if entry.file_type().is_ok_and(|t| t.is_symlink())
            && let Err(e) = fs::metadata(&path)
        {
            failed(&path, &e);
        }
    }
}

/// 目录里有没有脚本：`scripts/` 子目录，或常见脚本扩展名的文件。
pub fn has_scripts(dir: &Path) -> bool {
    let mut files = Vec::new();
    list_files(dir, Path::new(""), &mut files, 0);
    files.iter().any(|rel| {
        rel.components()
            .next()
            .is_some_and(|c| c.as_os_str() == "scripts")
            || rel
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| SCRIPT_EXTENSIONS.contains(&e))
    })
}

/// 读一份 JSON/JSONC 或 TOML 配置，统一成 JSON 值。文件不存在或解析失败时为 `None`。
///
/// JSON 文件兼容 JSONC（`//`、`/* */` 注释与尾逗号），例如 Antigravity 的 `mcp_config.json`。
pub fn read_config(path: &Path, toml_format: bool) -> Option<serde_json::Value> {
    let text = fs::read_to_string(path).ok()?;
    if toml_format {
        let value: toml::Value = toml::from_str(&text).ok()?;
        serde_json::to_value(value).ok()
    } else {
        parse_jsonc(&text).ok()
    }
}

/// 解析 JSON 或 JSONC（剥离字符串字面量外的 `//`、`/* */` 注释与尾逗号）。
/// 与 `materializer::jsonc` 共用唯一实现，避免解析分叉与截断输入越界（B13）。
pub fn parse_jsonc(text: &str) -> Result<serde_json::Value, String> {
    crate::materializer::jsonc::parse_value(text)
}

/// 统一的 `.gitignore` 忽略判定（B09）：同时匹配文件名与相对项目根的路径，忽略空行与 `#` 注释行。
/// 供体检 `scanner::checkup` 与迁移 `materializer::secret_migrate` 共用。
pub fn is_gitignored(project_root: &Path, file: &Path) -> bool {
    let Ok(ignore) = fs::read_to_string(project_root.join(".gitignore")) else {
        return false;
    };
    let file_name = file.file_name().map(|n| n.to_string_lossy().into_owned());
    let rel_path = file
        .strip_prefix(project_root)
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"));
    ignore.lines().any(|line| {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
            return false;
        }
        let rule = trimmed
            .trim_start_matches("./")
            .trim_start_matches('/')
            .trim_end_matches('/');
        if rule.is_empty() {
            return false;
        }
        file_name.as_deref() == Some(rule)
            || rel_path
                .as_deref()
                .is_some_and(|rel| rel == rule || rel.starts_with(&format!("{rule}/")))
    })
}

/// 检查 `dir` 在 `home` 严格向下的目录链中是否包含软链组件（防止父级软链伪装全局目录，B04）。
pub fn dir_has_symlink_ancestor(dir: &Path, home: &Path) -> bool {
    let canon_home = canonical(home);
    let Ok(rest) = dir
        .strip_prefix(&canon_home)
        .or_else(|_| dir.strip_prefix(home))
    else {
        return false;
    };
    let mut cur = canon_home;
    for comp in rest.components() {
        cur.push(comp);
        if let Ok(meta) = fs::symlink_metadata(&cur)
            && meta.file_type().is_symlink()
        {
            return true;
        }
    }
    false
}

/// 沿键路径取值。
pub fn lookup<'a>(value: &'a serde_json::Value, key: &[String]) -> Option<&'a serde_json::Value> {
    key.iter()
        .try_fold(value, |node, segment| node.get(segment))
}

/// 用 `~` 代替主目录，界面和命令行显示路径时用。
pub fn display_path(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

/// 软链的目标。不是软链时为 `None`。
pub fn link_target(path: &Path) -> Option<PathBuf> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_symlink() {
        return None;
    }
    fs::read_link(path).ok()
}

pub fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_single_line_frontmatter() {
        let text = "---\nname: tdd\ndescription: \"Test first.\"\nmetadata:\n  a: b\n---\n# body";
        assert_eq!(frontmatter_value(text, "name").as_deref(), Some("tdd"));
        assert_eq!(
            frontmatter_value(text, "description").as_deref(),
            Some("Test first.")
        );
        assert_eq!(frontmatter_value("# no frontmatter", "name"), None);
    }

    #[test]
    fn display_path_uses_tilde() {
        let home = Path::new("/Users/me");
        assert_eq!(
            display_path(Path::new("/Users/me/.claude/skills"), home),
            "~/.claude/skills"
        );
        assert_eq!(display_path(Path::new("/opt/x"), home), "/opt/x");
    }

    #[test]
    fn parses_jsonc_with_comments_urls_and_trailing_commas() {
        let raw = r#"{
  // 注释
  "mcpServers": {
    /* 块注释 */
    "remote": {
      "serverUrl": "https://example.com/mcp/", // 行尾注释
      "disabled": false,
    },
  },
}"#;
        let val = parse_jsonc(raw).expect("JSONC 应能解析");
        assert_eq!(
            val.pointer("/mcpServers/remote/serverUrl")
                .and_then(|v| v.as_str()),
            Some("https://example.com/mcp/")
        );
        assert!(parse_jsonc("{ /* unclosed }").is_err());
        assert!(parse_jsonc("{\"a\": \"hello\\").is_err());
        assert!(parse_jsonc("{\"a\": \"\\中\"").is_err());
    }

    #[test]
    fn is_gitignored_matches_filename_relpath_and_dirs() {
        let base = std::env::temp_dir().join(format!("fangcun-gitignore-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join(".agents")).unwrap();
        fs::write(
            base.join(".gitignore"),
            "# comment\n.mcp.json\n/.agents/mcp_config.json\nlocal-only/\n",
        )
        .unwrap();
        assert!(is_gitignored(&base, &base.join(".mcp.json")));
        assert!(is_gitignored(&base, &base.join(".agents/mcp_config.json")));
        assert!(is_gitignored(&base, &base.join("local-only/secret.json")));
        assert!(!is_gitignored(&base, &base.join(".agents/skills.json")));
        let _ = fs::remove_dir_all(&base);
    }
}
