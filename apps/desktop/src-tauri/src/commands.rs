//! Tauri 命令。每个命令对应内核的一个用例，只做参数转换，不写业务逻辑。
//!
//! 新增命令要改三处：这里、`main.rs` 的 `generate_handler!`、
//! 前端的 `src/ipc/commands.ts`。参数和返回值的类型从内核导出，不在前端手写。
//!
//! 写入命令成对出现：`plan_*` 返回变更计划（6.8），`apply_plan` 落盘。界面先把计划给人看，
//! 人点「应用」才调 `apply_plan`；内核只认自己出过的计划，按编号找回动作。

use std::path::PathBuf;

use fangcun_core::adapter::ToolInfo;
use fangcun_core::error::ErrorPayload;
use fangcun_core::global::{GlobalItemRef, GlobalOverview};
use fangcun_core::journal::{HistoryEntry, Record, RecordFilter};
use fangcun_core::kernel::{
    AssetHit, CustomMcpInput, GlobalRemoveScope, LibraryOverview, LocalDirScan, LocalSourceInfo,
    ManifestView, ObservedContent, Overview, ProjectSummary, SecretFindingItem, SecretInfo,
    SecretRefOverride, UpstreamReport,
};
use fangcun_core::materializer::drift::DriftChoice;
use fangcun_core::materializer::{Applied, ChangePlan};
use fangcun_core::model::{AssetKind, SnapshotId, SyncMode, Timestamp, ToolId};
use fangcun_core::resolver::{EffectiveContext, Explanation, ModeSuggestion};
use fangcun_core::scanner::CheckupReport;
use fangcun_core::settings::SettingsForm;
use fangcun_core::watcher::KernelEvent;
use tauri::{Emitter, State};

use crate::state::AppState;
use crate::tray;

type CommandResult<T> = Result<T, ErrorPayload>;

/// 已知的工具，供目标工具分段控件使用。
#[tauri::command]
pub async fn tools(state: State<'_, AppState>) -> CommandResult<Vec<ToolInfo>> {
    state.run(|kernel| Ok(kernel.tools())).await
}

/// 侧栏导航项旁的数字。
#[tauri::command]
pub async fn overview(state: State<'_, AppState>) -> CommandResult<Overview> {
    state.run(|kernel| kernel.overview()).await
}

/// 已登记项目。
#[tauri::command]
pub async fn projects(state: State<'_, AppState>) -> CommandResult<Vec<ProjectSummary>> {
    state.run(|kernel| kernel.projects()).await
}

/// 体检报告（6.2）。
#[tauri::command]
pub async fn checkup(state: State<'_, AppState>) -> CommandResult<CheckupReport> {
    state.run(|kernel| kernel.doctor()).await
}

/// 「重新体检」：重新扫描全盘，返回新的体检报告。
#[tauri::command]
pub async fn rescan(app: tauri::AppHandle) -> CommandResult<CheckupReport> {
    AppState::rescan(&app).await
}

/// 项目页的生效上下文（6.3）。
#[tauri::command]
pub async fn effective_context(
    state: State<'_, AppState>,
    project_root: PathBuf,
    tool: ToolId,
) -> CommandResult<EffectiveContext> {
    state
        .run(move |kernel| kernel.effective_context(&project_root, &tool))
        .await
}

/// 检查器里「为什么是这个状态」。`project_root` 为空时看全局层。
#[tauri::command]
pub async fn why(
    state: State<'_, AppState>,
    project_root: Option<PathBuf>,
    asset: String,
) -> CommandResult<Vec<Explanation>> {
    state
        .run(move |kernel| kernel.why(project_root.as_deref(), &asset))
        .await
}

/// 全局页（6.6）。
#[tauri::command]
pub async fn global_overview(
    state: State<'_, AppState>,
    tool: ToolId,
) -> CommandResult<GlobalOverview> {
    state.run(move |kernel| kernel.global_overview(&tool)).await
}

/// 资产库页（6.4）。
#[tauri::command]
pub async fn library_overview(state: State<'_, AppState>) -> CommandResult<LibraryOverview> {
    state.run(|kernel| kernel.library_overview()).await
}

/// 活动页（6.7）。
#[tauri::command]
pub async fn activity(
    state: State<'_, AppState>,
    filter: RecordFilter,
) -> CommandResult<Vec<Record>> {
    state.run(move |kernel| kernel.log(&filter)).await
}

/// 「同步 · N」：按清单与锁物化这个项目（6.8、M1-13）。`edits` 是界面暂存的清单改动，例如在本项目停用。
#[tauri::command]
pub async fn plan_sync(
    state: State<'_, AppState>,
    project_root: PathBuf,
    edits: Option<Vec<fangcun_core::manifest::ManifestEdit>>,
) -> CommandResult<ChangePlan> {
    let edits = edits.unwrap_or_default();
    state
        .run(move |kernel| kernel.plan_sync_with(&project_root, &edits))
        .await
}

/// 登记时建议的物化方式（9.2、M1-25）。
#[tauri::command]
pub async fn suggest_mode(
    state: State<'_, AppState>,
    project_root: PathBuf,
) -> CommandResult<ModeSuggestion> {
    state
        .run(move |kernel| Ok(kernel.suggest_mode(&project_root)))
        .await
}

/// 登记项目：从目录现状反推清单与锁（F3、M1-25）。`mode` 是人在登记弹窗里选的。
#[tauri::command]
pub async fn plan_init(
    state: State<'_, AppState>,
    project_root: PathBuf,
    mode: SyncMode,
) -> CommandResult<ChangePlan> {
    state
        .run(move |kernel| kernel.plan_init(&project_root, true, Some(mode)))
        .await
}

/// 收编一项资产进资产库（F1、M1-26 体检的「重复」）。`global_only` 为真时只备份并替换全局层单份；
/// `project` 给定时只收那个项目里的那一份。两个不能同时给。
#[tauri::command]
pub async fn plan_adopt(
    state: State<'_, AppState>,
    asset: String,
    global_only: Option<bool>,
    project: Option<PathBuf>,
) -> CommandResult<ChangePlan> {
    let global_only = global_only.unwrap_or(false);
    state
        .run(move |kernel| kernel.plan_adopt_in(&asset, project.as_deref(), global_only))
        .await
}

/// 历史页签「回滚到此」：把项目回滚到某个快照（6.3、M1-14）。
#[tauri::command]
pub async fn plan_rollback(
    state: State<'_, AppState>,
    project_root: PathBuf,
    snapshot: SnapshotId,
) -> CommandResult<ChangePlan> {
    state
        .run(move |kernel| kernel.plan_rollback(&project_root, snapshot))
        .await
}

/// 活动页「回滚到此之前…」、提示条的「撤销」：撤销一条活动记录（6.7、M1-14）。
#[tauri::command]
pub async fn plan_rollback_record(
    state: State<'_, AppState>,
    record_id: String,
) -> CommandResult<ChangePlan> {
    state
        .run(move |kernel| kernel.plan_rollback_record(&record_id))
        .await
}

/// 应用一份计划。写入只发生在这里。
#[tauri::command]
pub async fn apply_plan(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    plan: ChangePlan,
) -> CommandResult<Applied> {
    let applied = state.run(move |kernel| kernel.apply(&plan)).await?;
    // 可能登记了新项目、换了正本：按现在的目录重设监听，并刷新菜单栏托盘。
    AppState::watch(&app);
    tray::refresh(&app);
    Ok(applied)
}

/// 侧栏「添加项目…」、添加本地来源等：弹系统的选择文件夹面板，返回选中的目录（F3、M1-25）。
/// `title` 是窗口标题，按用途传；不传时是登记项目的标题。
///
/// 对话框只从外壳这一侧调，界面拿到的只是路径，不给界面文件权限。
#[tauri::command]
pub async fn pick_directory(
    app: tauri::AppHandle,
    title: Option<String>,
) -> CommandResult<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let title = title.unwrap_or_else(|| "选择要接入的项目目录".to_owned());
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog().file().set_title(title).blocking_pick_folder()
    })
    .await
    .map_err(|join_error| ErrorPayload::internal(join_error.to_string()))?;
    Ok(picked
        .and_then(|path| path.into_path().ok())
        .map(|path| path.to_string_lossy().into_owned()))
}

/// 设置页「在访达显示」：在访达里选中 `~/.fangcun/settings.toml`，还没有这个文件时打开所在目录。
/// 和选目录对话框一样是外壳这一侧的系统动作，界面只发命令，拿不到路径以外的东西。
#[tauri::command]
pub async fn reveal_settings(state: State<'_, AppState>) -> CommandResult<()> {
    let file = state
        .run(|kernel| Ok(kernel.home().settings_file()))
        .await?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut open = std::process::Command::new("open");
        if file.exists() {
            open.arg("-R").arg(&file);
        } else {
            open.arg(file.parent().unwrap_or(&file));
        }
        open.status()
    })
    .await
    .map_err(|join_error| ErrorPayload::internal(join_error.to_string()))?
    .map_err(|error| ErrorPayload::internal(format!("打不开访达：{error}")))?;
    Ok(())
}

/// 设置页（6.1、M1-24）。
#[tauri::command]
pub async fn settings(state: State<'_, AppState>) -> CommandResult<SettingsForm> {
    state.run(|kernel| kernel.settings()).await
}

/// 设置页保存。只读开关变了就按新设置重开内核，之后的命令按新的读写权限走。
#[tauri::command]
pub async fn save_settings(
    state: State<'_, AppState>,
    form: SettingsForm,
) -> CommandResult<SettingsForm> {
    let before = state.run(|kernel| kernel.settings()).await?;
    let saved = state.run(move |kernel| kernel.save_settings(&form)).await?;
    // 设置文件启动时是坏的、后来手改好了：内核还停在只读，保存时一起重开。
    if saved.read_only != before.read_only || state.current().settings_issue().is_some() {
        state.reopen()?;
    }
    Ok(saved)
}

/// 项目页「历史」页签（6.3、M1-14）。
#[tauri::command]
pub async fn history(
    state: State<'_, AppState>,
    project_root: PathBuf,
) -> CommandResult<Vec<HistoryEntry>> {
    state.run(move |kernel| kernel.history(&project_root)).await
}

/// 项目页「清单」页签（6.3、M1-31）。没有清单时为空。
#[tauri::command]
pub async fn manifest_view(
    state: State<'_, AppState>,
    project_root: PathBuf,
) -> CommandResult<Option<ManifestView>> {
    state
        .run(move |kernel| kernel.manifest_view(&project_root))
        .await
}

/// 体检报告的一键动作（6.2、M1-26）。
#[tauri::command]
pub async fn plan_finding(
    state: State<'_, AppState>,
    finding_id: String,
) -> CommandResult<ChangePlan> {
    state
        .run(move |kernel| kernel.plan_finding(&finding_id))
        .await
}

/// 项目页检查器的漂移块：回流、丢弃、分叉（6.3、M1-15）。
#[tauri::command]
pub async fn plan_drift(
    state: State<'_, AppState>,
    project_root: PathBuf,
    asset: String,
    choice: DriftChoice,
) -> CommandResult<ChangePlan> {
    state
        .run(move |kernel| kernel.plan_drift(&project_root, &asset, choice))
        .await
}

/// 手动的上游检查（M1-16，9.3）。会联网拉 GitHub 来源。
#[tauri::command]
pub async fn check_upstream(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> CommandResult<UpstreamReport> {
    let report = state.run(|kernel| kernel.check_upstream()).await?;
    tray::refresh(&app);
    Ok(report)
}

/// 全局页、检查器被覆盖块与同名冲突的「从全局移除…」（6.6、6.3、M1-34、M1-02）。
/// `tool` 是当前选中的目标工具。没收编的项返回 `not-adopted`，界面改给「去资产库收编」。
#[tauri::command]
pub async fn plan_remove_global(
    state: State<'_, AppState>,
    tool: ToolId,
    items: Vec<GlobalItemRef>,
) -> CommandResult<ChangePlan> {
    state
        .run(move |kernel| kernel.plan_remove_global(Some(&tool), &items))
        .await
}

/// 全局页「下沉到在用项目…」（D-43、QA-16）：一份原子变更计划里把已收录的一组全局资产 1:1 加入目标项目并移出全局。
#[tauri::command]
pub async fn plan_demote_global(
    state: State<'_, AppState>,
    assets: Vec<String>,
    projects: Vec<String>,
) -> CommandResult<ChangePlan> {
    let targets: Vec<PathBuf> = projects.into_iter().map(PathBuf::from).collect();
    state
        .run(move |kernel| kernel.plan_demote_global(&assets, &targets))
        .await
}

/// 全局页原子组合操作：备份全局副本到本机技能库并按指定范围移出全局（§6.1 #9）。
#[tauri::command]
pub async fn plan_adopt_and_remove_global(
    state: State<'_, AppState>,
    scope: GlobalRemoveScope,
    items: Vec<GlobalItemRef>,
) -> CommandResult<ChangePlan> {
    state
        .run(move |kernel| kernel.plan_adopt_and_remove_global(scope, &items))
        .await
}

/// 取消接入项目（§6.1 #12）：从登记表移除并写入 `[[ignored]]`，不删除项目文件。
#[tauri::command]
pub async fn plan_unregister_project(
    state: State<'_, AppState>,
    project_root: PathBuf,
) -> CommandResult<ChangePlan> {
    state
        .run(move |kernel| kernel.plan_unregister_project(&project_root))
        .await
}

/// 设置里的「换回实体文件」（6.1、V1-43）：和 `fangcun eject` 同一份计划。没有要换的时计划为空。
#[tauri::command]
pub async fn plan_release_all(state: State<'_, AppState>) -> CommandResult<ChangePlan> {
    state.run(|kernel| kernel.plan_release_all()).await
}

/// 新增自定义 MCP（§6.1 #15，严守规则 9 零明文）。
#[tauri::command]
pub async fn plan_add_custom_mcp(
    state: State<'_, AppState>,
    project_root: PathBuf,
    mcp: CustomMcpInput,
) -> CommandResult<ChangePlan> {
    state
        .run(move |kernel| kernel.plan_add_custom_mcp(&project_root, &mcp))
        .await
}

/// 只读查询明文密钥体检项的元数据与钥匙串碰撞状态（§6.1 #13，绝不返回明文值）。
#[tauri::command]
pub async fn secret_finding_status(
    state: State<'_, AppState>,
    finding_id: String,
) -> CommandResult<Vec<SecretFindingItem>> {
    state
        .run(move |kernel| kernel.secret_finding_status(&finding_id))
        .await
}

/// 明文密钥一键迁移（支持自定义引用名与未接入项目原子接入，§6.1 #13）。
#[tauri::command]
pub async fn plan_secret_migrate(
    state: State<'_, AppState>,
    finding_id: String,
    overrides: Vec<SecretRefOverride>,
) -> CommandResult<ChangePlan> {
    state
        .run(move |kernel| kernel.plan_secret_migrate(&finding_id, &overrides))
        .await
}

/// 本机钥匙串条目与项目引用列表（仅名称和状态，绝不含值，供「重新检测」使用）。
#[tauri::command]
pub async fn secrets(state: State<'_, AppState>) -> CommandResult<Vec<SecretInfo>> {
    state.run(|kernel| kernel.secrets()).await
}

/// 列出已登记的本地来源目录（§6.1 #11）。
#[tauri::command]
pub async fn local_sources(state: State<'_, AppState>) -> CommandResult<Vec<LocalSourceInfo>> {
    state.run(|kernel| kernel.local_sources()).await
}

/// 列出一个本机目录里的技能（6.1「添加 → 本机目录」）。只读。
#[tauri::command]
pub async fn scan_local_dir(
    state: State<'_, AppState>,
    dir: PathBuf,
) -> CommandResult<LocalDirScan> {
    state.run(move |kernel| kernel.scan_local_dir(&dir)).await
}

/// 把本机目录里选中的技能加进项目，没登记过的目录一并登记，一份计划。
#[tauri::command]
pub async fn plan_add_from_dir(
    state: State<'_, AppState>,
    project_root: PathBuf,
    dir: PathBuf,
    source: String,
    paths: Vec<String>,
) -> CommandResult<ChangePlan> {
    state
        .run(move |kernel| kernel.plan_add_from_dir(&project_root, &dir, &source, &paths))
        .await
}

/// 登记本地技能目录作为来源（§6.1 #11，拒绝根目录与敏感系统目录）。
#[tauri::command]
pub async fn add_local_source(
    state: State<'_, AppState>,
    name: String,
    dir: PathBuf,
) -> CommandResult<LocalSourceInfo> {
    state
        .run(move |kernel| kernel.add_local_source(&name, &dir))
        .await
}

/// 为来源未知的本机技能库资产绑定来源（§6.1 #11）。
#[tauri::command]
pub async fn bind_asset_source(
    state: State<'_, AppState>,
    asset: String,
    kind: AssetKind,
    source: String,
) -> CommandResult<()> {
    state
        .run(move |kernel| kernel.bind_asset_source(&asset, kind, &source))
        .await
}

/// 受限只读查看 Hook / 插件 / 命令 / 子代理 / 规则 / 指令文件内容（§6.1 #14，<=64KB、脱敏）。
#[tauri::command]
pub async fn inspect_observed(
    state: State<'_, AppState>,
    path: PathBuf,
    project_root: Option<PathBuf>,
) -> CommandResult<ObservedContent> {
    state
        .run(move |kernel| kernel.inspect_observed(project_root.as_deref(), &path))
        .await
}

/// 手动或聚焦校准项目清单/锁与本地修改（§6.1 #7）。
#[tauri::command]
pub async fn recheck_project(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    project_root: Option<PathBuf>,
) -> CommandResult<Vec<KernelEvent>> {
    let events = state
        .run(move |kernel| kernel.recheck_project(project_root.as_deref()))
        .await?;
    if !events.is_empty() {
        for event in &events {
            let _ = app.emit(crate::state::KERNEL_EVENT, event.clone());
        }
        tray::refresh(&app);
    }
    Ok(events)
}

/// 命令面板 `⌘K` 的搜索（6.9、M1-22）。`market` 为真时联网搜 skills.sh，只发搜索词。
#[tauri::command]
pub async fn search_assets(
    state: State<'_, AppState>,
    query: String,
    market: bool,
) -> CommandResult<Vec<AssetHit>> {
    state
        .run(move |kernel| kernel.search_assets(&query, market))
        .await
}

/// 命令面板回车：加进项目清单，更新锁并同步，一份计划（6.9、M1-22）。
#[tauri::command]
pub async fn plan_add(
    state: State<'_, AppState>,
    project_root: PathBuf,
    asset: String,
    kind: Option<AssetKind>,
) -> CommandResult<ChangePlan> {
    state
        .run(move |kernel| kernel.plan_add_kind(&project_root, &asset, kind))
        .await
}

/// 这些下沉目标里还没接入方寸的（按传入顺序，重复的只列一次）。
#[tauri::command]
pub async fn unregistered_targets(
    state: State<'_, AppState>,
    targets: Vec<PathBuf>,
) -> CommandResult<Vec<PathBuf>> {
    state
        .run(move |kernel| kernel.unregistered_targets(&targets))
        .await
}

/// 上次检查更新的时间。从没查过时为空。
#[tauri::command]
pub async fn last_upstream_check(state: State<'_, AppState>) -> CommandResult<Option<Timestamp>> {
    state.run(|kernel| kernel.last_upstream_check()).await
}

/// 上次检查更新时没查到的来源和原因。
#[tauri::command]
pub async fn upstream_errors(state: State<'_, AppState>) -> CommandResult<Vec<String>> {
    state.run(|kernel| kernel.upstream_errors()).await
}

/// 设置文件读不出来时的说明（路径和行号，不含内容）；正常时为空。有值时应用是只读的。
#[tauri::command]
pub async fn settings_issue(state: State<'_, AppState>) -> CommandResult<Option<String>> {
    state
        .run(|kernel| Ok(kernel.settings_issue().map(ToString::to_string)))
        .await
}
