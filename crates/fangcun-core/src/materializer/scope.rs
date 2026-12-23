//! 写入范围（7.5）：方寸自己的目录、已登记的项目、适配器声明的工具全局位置。
//!
//! 范围外的路径一律拒绝。判断前先把路径落到真实位置：父目录跟随软链，最后一段不跟随，
//! 因为替换软链本身是常见的写法（例如把 `~/.claude/skills/tdd` 换成指向资产库的链接）。

use std::path::{Component, Path, PathBuf};

use crate::adapter::{AdapterRegistry, SupportLevel, expand};
use crate::{Error, Result};

/// 一个路径落在哪个范围。快照按范围分组（6.7「快照」）。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    /// 方寸自己的 `~/.fangcun`。
    Own,
    /// 某个已登记项目，值是项目根目录。
    Project(PathBuf),
    /// 工具的全局层（含个人层里不在项目内的文件，例如 `~/.claude.json`）。
    Global,
}

/// 工具或系统敏感配置目录（位于主目录第一层下）：禁止作为项目登记，防止项目范围绕过全局白名单（B03）。
const TOOL_CONFIG_DIRS: &[&str] = &[
    ".gemini",
    ".codex",
    ".claude",
    ".agents",
    ".agent",
    ".cursor",
    ".copilot",
    ".windsurf",
    ".trae",
    ".fangcun",
    ".ssh",
    ".aws",
    ".gnupg",
];

/// 主目录下无论如何都禁止写入的敏感文件/目录（优先于 Own / Project / Global 分类，B03）。
const ALWAYS_DENIED_REL: &[&str] = &[
    ".gemini/config/config.json",
    ".gemini/antigravity/mcp_oauth_tokens.json",
    ".gemini/antigravity/builtin",
    ".gemini/antigravity-cli/settings.json",
    ".gemini/antigravity-cli/builtin",
    ".codex/skills/.system",
];

/// 路径是否落入工具配置目录或凭据目录（如 `~/.gemini`、`~/.codex`、`~/.claude`、`~/.agents`、`~/.fangcun`）。
/// 供项目登记与 `WriteScope::add_projects` 共用（B03）。
pub fn is_tool_config_dir(path: &Path, user_home: &Path) -> bool {
    let canon_home = std::fs::canonicalize(user_home).unwrap_or_else(|_| resolve(user_home));
    let real = resolve(path);
    for (candidate, base) in [(path, user_home), (real.as_path(), canon_home.as_path())] {
        if let Ok(rest) = candidate.strip_prefix(base)
            && let Some(Component::Normal(first)) = rest.components().next()
            && first
                .to_str()
                .is_some_and(|name| TOOL_CONFIG_DIRS.contains(&name))
        {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone)]
pub struct WriteScope {
    own: PathBuf,
    raw_home: PathBuf,
    home: PathBuf,
    projects: Vec<PathBuf>,
    global: Vec<PathBuf>,
    /// 优先于 Own / Project / Global 分类的敏感路径拒绝列表（B03 / 护栏 A）。
    denied: Vec<PathBuf>,
}

impl WriteScope {
    /// - `own`：`~/.fangcun`。
    /// - 项目：已登记的项目根目录。主目录本身、主目录的上层、`~/.fangcun` 及工具配置目录不算，
    ///   免得一条登记就把整个主目录或 `~/.gemini` 放进范围（B03）。
    /// - 全局：完整支持的工具（Claude Code、Codex、Antigravity）在适配器里声明的全局层与个人层位置，
    ///   只认主目录下的真实位置（不跟随主目录下的父级软链，防止软链劫持把其他目录拉进全局范围，B03/B04）。
    ///   企业托管（`/Library/Application Support/ClaudeCode`）和 `/etc/codex` 不归用户，不写。
    pub fn new(
        own: &Path,
        user_home: &Path,
        adapters: &AdapterRegistry,
        projects: impl IntoIterator<Item = PathBuf>,
    ) -> Self {
        let own = resolve(own);
        let raw_home = user_home.to_path_buf();
        let home = std::fs::canonicalize(user_home).unwrap_or_else(|_| resolve(user_home));

        let mut denied: Vec<PathBuf> = Vec::new();
        let mut push_denied = |candidate: PathBuf| {
            let resolved = resolve(&candidate);
            if !denied.contains(&candidate) {
                denied.push(candidate);
            }
            if !denied.contains(&resolved) {
                denied.push(resolved);
            }
        };
        for rel in ALWAYS_DENIED_REL {
            push_denied(home.join(rel));
        }
        for spec in adapters.iter().flat_map(denied_specs) {
            if let Some(p) = expand(&spec, &home, None) {
                push_denied(p);
            }
        }

        let mut global: Vec<PathBuf> = Vec::new();
        for spec in adapters
            .iter()
            .filter(|adapter| adapter.tool.support == SupportLevel::Full)
            .flat_map(global_specs)
        {
            let Some(lexical) = expand(&spec, &home, None) else {
                continue;
            };
            if !lexical.starts_with(&home) || lexical == home {
                continue;
            }
            // B03/B04：拒绝主目录下经由软链指向其他目录的全局路径，防止劫持全局白名单。
            if has_symlink_under_home(&lexical, &raw_home, &home) {
                continue;
            }
            let resolved = resolve(&lexical);
            if resolved != lexical || !resolved.starts_with(&home) || resolved == home {
                continue;
            }
            if denied.iter().any(|d| resolved.starts_with(d)) {
                continue;
            }
            if !global.contains(&resolved) {
                global.push(resolved);
            }
        }

        let mut scope = Self {
            own,
            raw_home,
            home,
            projects: Vec::new(),
            global,
            denied,
        };
        scope.add_projects(projects);
        scope
    }

    /// 加进项目。计划里登记的项目在应用时算进来。工具配置目录（如 `~/.gemini`、`~/.codex`）一律拒绝（B03）。
    pub fn add_projects(&mut self, roots: impl IntoIterator<Item = PathBuf>) {
        for root in roots {
            if is_tool_config_dir(&root, &self.raw_home) || is_tool_config_dir(&root, &self.home) {
                continue;
            }
            let root = resolve(&root);
            if !self.home.starts_with(&root)
                && !root.starts_with(&self.own)
                && !self.denied.iter().any(|d| root.starts_with(d))
            {
                self.projects.push(root);
            }
        }
    }

    fn is_denied(&self, path: &Path, real: &Path) -> bool {
        if self.denied.iter().any(|d| real.starts_with(d)) {
            return true;
        }
        // 同时按词法路径（把 raw_home 归到 canon home）检查，防止软链别名绕过。
        if let Ok(rest) = path
            .strip_prefix(&self.home)
            .or_else(|_| path.strip_prefix(&self.raw_home))
        {
            let lexical = self.home.join(rest);
            if self.denied.iter().any(|d| lexical.starts_with(d)) {
                return true;
            }
        }
        false
    }

    /// 路径在不在范围里，在哪个范围。
    ///
    /// 拒绝的情况：相对路径、带 `.` 或 `..` 的路径、敏感路径拒绝列表（优先于全部范围，B03）、
    /// 项目里 `.git` 下的路径、不在任何范围里的路径。
    pub fn check(&self, path: &Path) -> Result<Target> {
        let refuse = || Error::OutOfScope(path.to_path_buf());
        if !path.is_absolute()
            || path
                .components()
                .any(|c| matches!(c, Component::CurDir | Component::ParentDir))
        {
            return Err(refuse());
        }
        self.classify(path, &resolve(path))
    }

    /// 软链或文件 `replaced` 要在同一份计划里换成实体目录时，它下面的路径按软链自身所在的位置
    /// 判断，不跟进软链现在指向的目录（C-02）。
    ///
    /// `replaced` 自己照常过 [`check`](Self::check)，中间目录是指向范围外的软链一样拒绝；
    /// `path` 必须严格在它下面，不能带 `.`、`..`。`replaced` 现在是实体目录时等同于 `check(path)`。
    /// 只能用在「先换掉 `replaced`、再写里面」的顺序上。
    pub fn check_below(&self, replaced: &Path, path: &Path) -> Result<Target> {
        let refuse = || Error::OutOfScope(path.to_path_buf());
        self.check(replaced)?;
        if !std::fs::symlink_metadata(replaced).is_ok_and(|m| !m.is_dir()) {
            return self.check(path);
        }
        let rest = path.strip_prefix(replaced).map_err(|_| refuse())?;
        if rest.as_os_str().is_empty()
            || !rest.components().all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(refuse());
        }
        self.classify(path, &resolve(replaced).join(rest))
    }

    /// `path` 实际落在 `real` 时属于哪个范围。
    fn classify(&self, path: &Path, real: &Path) -> Result<Target> {
        let refuse = || Error::OutOfScope(path.to_path_buf());
        // B03：敏感路径拒绝规则优先于 Own / Project / Global。
        if self.is_denied(path, real) {
            return Err(refuse());
        }
        if real.starts_with(&self.own) {
            return Ok(Target::Own);
        }
        // 嵌套的项目取最深的那个。
        if let Some(root) = self
            .projects
            .iter()
            .filter(|root| real.starts_with(root))
            .max_by_key(|root| root.components().count())
        {
            let inside_git = real
                .strip_prefix(root)
                .is_ok_and(|rest| rest.components().any(|c| c.as_os_str() == ".git"));
            if inside_git {
                return Err(refuse());
            }
            return Ok(Target::Project(root.clone()));
        }
        if self.global.iter().any(|root| real.starts_with(root)) {
            return Ok(Target::Global);
        }
        Err(refuse())
    }

    /// 专供全局层写入/收录/移除操作调用（B04）：
    /// 严格要求目标归属 `Target::Global`（绝不允许落入 `Target::Project` 或 `Target::Own`），
    /// 并拒绝主目录下父级目录链包含软链逃逸（如 `~/.agents/skills -> ~/proj/.agents/skills`）的路径。
    pub fn check_global(&self, path: &Path) -> Result<()> {
        let target = self.check(path)?;
        if target != Target::Global {
            return Err(Error::OutOfScope(path.to_path_buf()));
        }
        let Some(parent) = path.parent() else {
            return Err(Error::OutOfScope(path.to_path_buf()));
        };
        if has_symlink_under_home(parent, &self.raw_home, &self.home) {
            return Err(Error::OutOfScope(path.to_path_buf()));
        }
        let real_parent = std::fs::canonicalize(parent).unwrap_or_else(|_| resolve(parent));
        if self
            .projects
            .iter()
            .any(|root| real_parent.starts_with(root))
        {
            return Err(Error::OutOfScope(path.to_path_buf()));
        }
        Ok(())
    }
}

impl WriteScope {
    /// 建一个还不存在的目录。除了 [`check`](Self::check) 认的路径，还允许建全局位置的上层目录，
    /// 例如没装过 Codex 时先建 `~/.codex`，再写 `~/.codex/config.toml`。不超出主目录，且严守拒绝列表。
    pub fn check_create_dir(&self, path: &Path) -> Result<Target> {
        let refused = match self.check(path) {
            Ok(target) => return Ok(target),
            Err(error) => error,
        };
        let real = resolve(path);
        if self.is_denied(path, &real) {
            return Err(refused);
        }
        let above_global = real.starts_with(&self.home)
            && real != self.home
            && self.global.iter().any(|root| root.starts_with(&real));
        if above_global
            && !path
                .components()
                .any(|c| matches!(c, Component::CurDir | Component::ParentDir))
        {
            Ok(Target::Global)
        } else {
            Err(refused)
        }
    }
}

/// 适配器声明的只读/内置位置与只读插件状态文件，一律加入敏感路径拒绝列表（B03）。
fn denied_specs(adapter: &crate::adapter::Adapter) -> Vec<String> {
    use crate::model::Scope;
    let mut specs = Vec::new();
    for location in adapter.skills.iter().filter(|l| {
        matches!(l.scope, Scope::Global | Scope::Personal)
            && (l.read_only
                || l.source
                    .as_deref()
                    .is_some_and(|s| s.starts_with("builtin:")))
    }) {
        specs.push(location.path.clone());
    }
    for observed in &adapter.observed {
        if let Some(state) = &observed.plugin_state {
            specs.push(state.file.clone());
        }
    }
    specs
}

/// 检查从 `home` 严格向下的路径链中，是否存在任意目录组件为软链。
fn has_symlink_under_home(path: &Path, raw_home: &Path, canon_home: &Path) -> bool {
    let Ok(rest) = path
        .strip_prefix(canon_home)
        .or_else(|_| path.strip_prefix(raw_home))
    else {
        return true;
    };
    let mut cur = canon_home.to_path_buf();
    for comp in rest.components() {
        cur.push(comp);
        if let Ok(meta) = std::fs::symlink_metadata(&cur)
            && meta.file_type().is_symlink()
        {
            return true;
        }
    }
    false
}

/// 适配器里全局层与个人层的位置写法。项目内的相对写法在 `expand` 时得到 `None`，自然排除。
fn global_specs(adapter: &crate::adapter::Adapter) -> Vec<String> {
    use crate::model::Scope;
    let wanted = |scope: Scope| matches!(scope, Scope::Global | Scope::Personal);
    let mut specs = Vec::new();
    specs.extend(
        adapter
            .skills
            .iter()
            .filter(|l| {
                wanted(l.scope)
                    && !l.read_only
                    && !l
                        .source
                        .as_deref()
                        .is_some_and(|s| s.starts_with("builtin:"))
            })
            .map(|l| l.path.clone()),
    );
    for location in adapter.instructions.iter().filter(|l| wanted(l.scope)) {
        specs.extend(location.names.iter().cloned());
        specs.extend(location.personal.iter().cloned());
    }
    specs.extend(
        adapter
            .rules
            .iter()
            .filter(|l| wanted(l.scope))
            .map(|l| l.dir.clone()),
    );
    specs.extend(
        adapter
            .mcp
            .iter()
            .filter(|l| wanted(l.scope))
            .map(|l| l.file.clone()),
    );
    specs.extend(
        adapter
            .skill_switches
            .iter()
            .filter(|l| wanted(l.scope))
            .map(|l| l.file.clone()),
    );
    specs.extend(
        adapter
            .mcp_switches
            .iter()
            .filter(|l| wanted(l.scope))
            .map(|l| l.file.clone()),
    );
    specs
}

/// 落到真实位置：最深的已存在的上层目录跟随软链，后面的部分原样接上；最后一段不跟随。
pub(super) fn resolve(path: &Path) -> PathBuf {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return path.to_path_buf();
    };
    let mut existing = parent;
    let mut rest = Vec::new();
    loop {
        if let Ok(real) = std::fs::canonicalize(existing) {
            let mut out = real;
            out.extend(rest.iter().rev());
            out.push(name);
            return out;
        }
        match (existing.parent(), existing.file_name()) {
            (Some(up), Some(last)) => {
                rest.push(last.to_os_string());
                existing = up;
            }
            _ => return path.to_path_buf(),
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    struct Fixture {
        base: PathBuf,
        scope: WriteScope,
    }

    fn fixture(name: &str) -> Fixture {
        let base =
            std::env::temp_dir().join(format!("fangcun-scope-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("home");
        for dir in [
            "home/.fangcun",
            "home/.claude/skills",
            "home/proj/.git",
            "home/other",
        ] {
            fs::create_dir_all(base.join(dir)).unwrap();
        }
        let adapters = AdapterRegistry::builtin().unwrap();
        let scope = WriteScope::new(
            &home.join(".fangcun"),
            &home,
            &adapters,
            [home.join("proj"), home.clone(), PathBuf::from("/")],
        );
        Fixture { base, scope }
    }

    #[test]
    fn check_below_judges_by_the_link_not_its_target() {
        let f = fixture("below");
        let home = f.base.join("home");
        let skills = home.join("proj/.agents/skills");
        fs::create_dir_all(&skills).unwrap();
        fs::create_dir_all(home.join("other/repo")).unwrap();
        let link = skills.join("tdd");
        symlink(home.join("other/repo"), &link).unwrap();

        assert!(f.scope.check(&link.join("SKILL.md")).is_err());
        assert!(matches!(
            f.scope.check_below(&link, &link.join("SKILL.md")).unwrap(),
            Target::Project(_)
        ));
        for bad in [
            link.clone(),
            link.join("../x"),
            link.join(".git/config"),
            skills.join("other/SKILL.md"),
        ] {
            assert!(f.scope.check_below(&link, &bad).is_err(), "{bad:?}");
        }

        // 中间目录是指向范围外的软链：连同下面的路径一起拒绝。
        let evil = home.join("proj/.claude");
        symlink(home.join("other"), &evil).unwrap();
        fs::create_dir_all(home.join("other/skills")).unwrap();
        symlink(home.join("other/repo"), home.join("other/skills/tdd")).unwrap();
        let through = evil.join("skills/tdd");
        assert!(
            f.scope
                .check_below(&through, &through.join("SKILL.md"))
                .is_err()
        );
        let _ = fs::remove_dir_all(&f.base);
    }

    #[test]
    fn classifies_own_project_and_global_paths() {
        let f = fixture("classify");
        let home = f.base.join("home");
        assert_eq!(
            f.scope.check(&home.join(".fangcun/projects.toml")).unwrap(),
            Target::Own
        );
        assert!(matches!(
            f.scope
                .check(&home.join("proj/.claude/skills/tdd"))
                .unwrap(),
            Target::Project(_)
        ));
        assert_eq!(
            f.scope
                .check(&home.join(".claude/skills/tdd/SKILL.md"))
                .unwrap(),
            Target::Global
        );
        // Codex 的全局配置还不存在，也在范围里。
        assert_eq!(
            f.scope.check(&home.join(".codex/config.toml")).unwrap(),
            Target::Global
        );
        let _ = fs::remove_dir_all(&f.base);
    }

    #[test]
    fn refuses_everything_else() {
        let f = fixture("refuse");
        let home = f.base.join("home");
        for path in [
            home.join("other/file"),
            home.join(".zshrc"),
            home.join("proj/.git/config"),
            home.join("proj/../other/file"),
            PathBuf::from("relative/path"),
            PathBuf::from("/Library/Application Support/ClaudeCode/CLAUDE.md"),
            PathBuf::from("/etc/codex/skills/x"),
        ] {
            assert!(
                matches!(f.scope.check(&path), Err(Error::OutOfScope(_))),
                "{} 不该在范围里",
                path.display()
            );
        }
        let _ = fs::remove_dir_all(&f.base);
    }

    #[test]
    fn may_create_the_missing_parents_of_a_global_location() {
        let f = fixture("parents");
        let home = f.base.join("home");
        assert_eq!(
            f.scope.check_create_dir(&home.join(".codex")).unwrap(),
            Target::Global
        );
        assert!(
            f.scope.check(&home.join(".codex")).is_err(),
            "只许建目录，不许写文件"
        );
        assert!(f.scope.check_create_dir(&home).is_err());
        assert!(f.scope.check_create_dir(&home.join("other/dir")).is_err());
        let _ = fs::remove_dir_all(&f.base);
    }

    #[test]
    fn symlinked_parents_cannot_escape_the_scope() {
        let f = fixture("escape");
        let home = f.base.join("home");
        symlink(home.join("other"), home.join("proj/sneaky")).unwrap();
        assert!(f.scope.check(&home.join("proj/sneaky/file")).is_err());
        // 最后一段是软链时不跟随：替换的是链接本身，仍在项目里。
        symlink(home.join("other"), home.join("proj/link")).unwrap();
        assert!(matches!(
            f.scope.check(&home.join("proj/link")).unwrap(),
            Target::Project(_)
        ));
        let _ = fs::remove_dir_all(&f.base);
    }

    #[test]
    fn guard_a_blocks_builtin_skills_and_sensitive_antigravity_configs() {
        let f = fixture("guard-a");
        let home = f.base.join("home");
        // 严禁进入写入白名单的内置目录与敏感配置。
        for forbidden in [
            home.join(".gemini/antigravity/builtin/skills/run-workflow/SKILL.md"),
            home.join(".gemini/antigravity-cli/builtin/skills/run-workflow/SKILL.md"),
            home.join(".codex/skills/.system/skill-creator/SKILL.md"),
            home.join(".gemini/config/config.json"),
            home.join(".gemini/antigravity/mcp_oauth_tokens.json"),
            home.join(".gemini/antigravity-cli/settings.json"),
        ] {
            assert!(
                matches!(f.scope.check(&forbidden), Err(Error::OutOfScope(_))),
                "安全护栏 A：{} 绝对不得在写入范围内",
                forbidden.display()
            );
        }
        // 允许写入的 Antigravity 全局配置位置。
        for allowed in [
            home.join(".gemini/config/skills/my-skill/SKILL.md"),
            home.join(".agents/skills/my-skill/SKILL.md"),
            home.join(".gemini/config/mcp_config.json"),
            home.join(".gemini/config/rules/style.md"),
            home.join(".gemini/AGENTS.md"),
            home.join(".gemini/GEMINI.md"),
            home.join(".gemini/config/AGENTS.md"),
            home.join(".gemini/config/GEMINI.md"),
        ] {
            assert_eq!(
                f.scope.check(&allowed).unwrap(),
                Target::Global,
                "{} 应属于全局可写范围",
                allowed.display()
            );
        }
        let _ = fs::remove_dir_all(&f.base);
    }

    #[test]
    fn b03_sensitive_deny_list_wins_even_if_tool_config_dir_passed_as_project() {
        let base = std::env::temp_dir().join(format!("fangcun-scope-b03-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("home");
        fs::create_dir_all(home.join(".fangcun")).unwrap();
        fs::create_dir_all(home.join(".gemini/config")).unwrap();
        fs::create_dir_all(home.join(".codex/skills/.system")).unwrap();
        fs::create_dir_all(home.join("other/sneaky")).unwrap();
        // 模拟父级软链：~/.gemini/config/skills -> ~/other/sneaky
        symlink(
            home.join("other/sneaky"),
            home.join(".gemini/config/skills"),
        )
        .unwrap();

        let adapters = AdapterRegistry::builtin().unwrap();
        let scope = WriteScope::new(
            &home.join(".fangcun"),
            &home,
            &adapters,
            [
                home.join(".gemini"),
                home.join(".gemini/config"),
                home.join(".codex"),
            ],
        );
        assert!(is_tool_config_dir(&home.join(".gemini"), &home));
        assert!(is_tool_config_dir(&home.join(".codex"), &home));
        assert!(!is_tool_config_dir(&home.join("proj"), &home));

        for forbidden in [
            home.join(".gemini/config/config.json"),
            home.join(".gemini/antigravity/mcp_oauth_tokens.json"),
            home.join(".gemini/antigravity/builtin/skills/x/SKILL.md"),
            home.join(".gemini/antigravity-cli/settings.json"),
            home.join(".codex/skills/.system/creator/SKILL.md"),
            // 软链劫持的全局目录不得扩大写入范围
            home.join(".gemini/config/skills/pwn/SKILL.md"),
            home.join("other/sneaky/pwn/SKILL.md"),
        ] {
            assert!(
                matches!(scope.check(&forbidden), Err(Error::OutOfScope(_))),
                "B03：{} 必须被拒绝",
                forbidden.display()
            );
        }
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn b04_check_global_refuses_project_paths_and_symlinked_global_parent() {
        let base = std::env::temp_dir().join(format!("fangcun-scope-b04-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("home");
        fs::create_dir_all(home.join(".fangcun")).unwrap();
        fs::create_dir_all(home.join(".claude/skills")).unwrap();
        fs::create_dir_all(home.join(".agents")).unwrap();
        fs::create_dir_all(home.join("proj/.agents/skills/tdd")).unwrap();
        // 模拟 ~/.agents/skills 本身是指向已登记项目目录的软链。
        symlink(
            home.join("proj/.agents/skills"),
            home.join(".agents/skills"),
        )
        .unwrap();

        let adapters = AdapterRegistry::builtin().unwrap();
        let scope = WriteScope::new(
            &home.join(".fangcun"),
            &home,
            &adapters,
            [home.join("proj")],
        );

        // 正常全局 skill（包括最后一级本身是软链指向资产库）应通过 check_global。
        assert!(
            scope
                .check_global(&home.join(".claude/skills/my-skill"))
                .is_ok()
        );
        // 项目路径不得通过 check_global。
        assert!(
            scope
                .check_global(&home.join("proj/.agents/skills/tdd"))
                .is_err()
        );
        // 方寸自身目录不得通过 check_global。
        assert!(
            scope
                .check_global(&home.join(".fangcun/projects.toml"))
                .is_err()
        );
        // 父级目录为软链指向项目目录的「伪全局」路径必须被 check_global 拒绝！
        assert!(
            scope
                .check_global(&home.join(".agents/skills/tdd"))
                .is_err()
        );

        let _ = fs::remove_dir_all(&base);
    }
}
