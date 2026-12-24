# 方寸 Fangcun

面向使用 Claude Code、Codex、Antigravity 的 macOS 开发者，用于看清并管理 Agent 读取的资产（Skills、MCP、指令文件）。每个项目用 `fangcun.toml` 声明所需资产，用 `fangcun.lock` 锁定版本，两份纯文本文件随 Git 提交。Agent 读取的目录由清单和锁生成，以项目为中心，全局层尽量薄。

## 能做什么

- **双端共用内核**：提供 Mac 桌面应用与命令行 `fangcun`，共用同一内核。
- **看清生效配置**：查看每个项目里 Agent 加载了哪些资产、来自哪一层、谁覆盖了谁，以及常驻上下文占用的估算值。
- **工具支持**：完整支持 3 个工具（Claude Code、Codex、Antigravity）；只读展示 6 个工具（Cursor、Windsurf、Gemini CLI、GitHub Copilot、opencode、Trae）。
- **受控写入与撤销**：接入项目前只扫描，不修改任何文件。写入前先给出变更计划，列出每个会改动的文件，确认后才写入；写入前保留快照，支持撤销；只写入各工具自己的原生位置。
- **收件箱与本地改动治理**：收件箱汇总明文密钥、同名冲突、本地已改、重复副本、可更新等事项，每条提供处理入口。受管的 skill 被 Agent 改写后标为本地已改，可执行：写回源仓库 / 还原锁定版 / 转为项目独立文件。

## 安装

系统要求：macOS 13.3 及以上，支持 Apple 芯片与 Intel。

### Homebrew

安装桌面应用：

```bash
brew install --cask luzhengli/fangcun/fangcun
```

安装命令行（从源码编译，会安装 Rust，耗时几分钟）：

```bash
brew install luzhengli/fangcun/fangcun
```

### 手动下载

也可前往 [Releases](https://github.com/luzhengli/Fangcun/releases) 下载 dmg 与命令行压缩包，并使用 `SHA256SUMS` 核对。压缩包解压后，将 `fangcun` 放入 `PATH` 中的目录，例如 `/usr/local/bin`。

## 第一次打开

应用未做 Apple 签名公证，首次打开需按以下 4 步放行：

1. 双击打开一次。
2. 弹窗提示 Apple 无法检查它是否包含恶意软件时，点「完成」，不要点「移到废纸篓」。
3. 打开「系统设置 → 隐私与安全性」，滚到「安全性」，点「仍要打开」；该按钮在尝试打开后约 1 小时内显示。
4. 再点「打开」，输入登录密码。

## 上手

### 桌面应用

1. **接入项目**：首次打开进入欢迎页，点「接入第一个项目」，选择一个代码目录。接入之前只扫描，不修改任何文件。
2. **选择同步方式**：
   - **本机软链**：在项目里放置软链，指向本机资产库，不进 Git，适合个人项目。
   - **拷入仓库**：将实体文件放进项目随 Git 提交，同事与云端 Agent 不装方寸也能用，适合团队项目。
3. **查看收件箱**：明文密钥、同名冲突、本地已改、重复副本、可更新等都在收件箱中列出，每条提供处理入口。
4. **添加资产**：按 `⌘K` 搜索，或在项目页点「添加」。支持 3 种来源：skills.sh、GitHub 仓库、本地目录。
5. **撤销变更**：在时光机里选一条记录回滚，先预览再执行。

如果 Agent 修改了受管的 skill，该资产会标为本地已改，可选择：写回源仓库 / 还原锁定版 / 转为项目独立文件。

### 命令行等价流程

```bash
cd <项目目录>
fangcun init --from-existing
fangcun doctor
fangcun add anthropics/skills@frontend-design
fangcun sync
```

其中 `fangcun doctor` 为只读体检。

### 在新机器上恢复

执行 `git clone` 获取包含 `fangcun.toml` 的仓库后，在项目目录运行：

```bash
fangcun sync
```

## 命令速查

- `fangcun doctor` — 只读体检。
- `fangcun init --from-existing` — 接入项目，从目录现状生成清单与锁。
- `fangcun status` — 查看当前项目的同步状态与本地改动。
- `fangcun add <资产>` — 加入清单并同步；写 skill 名称或 `<owner>/<repo>@<名称>`。
- `fangcun adopt <资产>` — 收录进本机资产库。
- `fangcun sync` — 按清单与锁同步。
- `fangcun sync --frozen` — CI 用，锁与清单不一致就失败。
- `fangcun update [资产] --dry-run` — 查可升级的项，只看差异。
- `fangcun drift [资产] [promote|discard|fork]` — 看本地改动；写回源仓库 / 还原锁定版 / 转为项目独立文件。
- `fangcun disable <资产>` / `fangcun enable <资产>` — 在当前项目停用或恢复一项全局资产。
- `fangcun remove <资产>… --global` — 从全局层移除已收录的资产；加 `--move-to <项目>` 移到某个项目。
- `fangcun why <资产>` — 查看它为何生效、来自哪一层。
- `fangcun log` — 查看活动记录。
- `fangcun rollback <编号>` — 撤销某次变更，编号见写入后的提示；全局层的加 `--global`。
- `fangcun eject [资产]` — 把指向资产库的软链换回实体文件。
- `fangcun secret set|rm|ls` — 管理钥匙串里的密钥，值不回显、不记录。
- `fangcun lock` — 重新解析清单，更新锁。
- `fangcun export skills-lock` — 导出 `skills-lock.json`。

写入与非交互行为：

- 所有会写入的命令先打印变更计划，再询问「应用？[y/N]」。
- `--yes`：不询问，直接应用。
- `--read-only`：拒绝一切写入。
- `--json`：输出 JSON。
- 被脚本或 Agent 调用且未加 `--yes` 时，只打印变更计划，不写入。

## 升级

Homebrew 升级：

```bash
brew update && brew upgrade --cask fangcun
brew upgrade fangcun
```

通过 dmg 安装的用户前往 [Releases](https://github.com/luzhengli/Fangcun/releases) 下载新版覆盖。应用不会自行检查新版本。

升级后可能需要重新做一次「第一次打开」的 4 步放行，macOS 也可能再次询问是否允许访问钥匙串。`~/.fangcun` 中的数据会保留。

## 卸载

使用本机软链的项目指向 `~/.fangcun` 中的正本。卸载前先将全局层和各项目中的软链换回实体文件：在桌面应用的「设置 → 卸载准备」点「换回…」，或运行 `fangcun eject`。换回后不要再同步，否则会重新变成软链。

```bash
fangcun eject
brew uninstall --cask fangcun
brew uninstall fangcun
```

卸载不会删除 `~/.fangcun`。该目录保存资产库正本、快照和活动记录，确认不再需要后可手动删除。存进钥匙串的密钥也不会自动删除，可在「钥匙串访问」中搜索 `fangcun` 手动清理。

## 隐私

零遥测，不需要账号。会联网的只有 2 件事：

1. 搜索 skills.sh 时，将你输入的搜索词发送给 skills.sh。
2. 从 GitHub 获取资产或检查资产是否有新版本时，用本机的 `git` 访问对应仓库；应用启动后会自动检查一次。

用到次数的统计只读取本机会话记录，不上传。

## 开发

- 设计文档：[`docs/product-design.md`](docs/product-design.md)
- 工程架构：[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)
- 参与开发前先读：[`AGENTS.md`](AGENTS.md)

常用命令：

- `pnpm install`：安装依赖
- `pnpm dev`：运行桌面应用
- `pnpm check`：提交前运行全部检查

## 许可证

采用 MIT 或 Apache-2.0 双许可，见 [`LICENSE-MIT`](LICENSE-MIT)、[`LICENSE-APACHE`](LICENSE-APACHE)。
