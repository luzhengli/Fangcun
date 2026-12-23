<!-- 草稿 Release 的说明。点「Publish release」前核对「这一版」；发布后 tap 自动更新。 -->

适用于 macOS 13.3 及以上（Apple 芯片与 Intel）。

## 安装

Homebrew 安装桌面应用：

```bash
brew install --cask luzhengli/fangcun/fangcun
```

Homebrew 安装命令行（从源码编译，会安装 Rust，耗时几分钟）：

```bash
brew install luzhengli/fangcun/fangcun
```

也可在 [Releases](https://github.com/luzhengli/Fangcun/releases) 下载 dmg 与命令行压缩包，使用 `SHA256SUMS` 核对。压缩包解压后将 `fangcun` 放进 `PATH` 里的目录，例如 `/usr/local/bin`。

## 第一次打开

应用未做 Apple 签名公证，首次打开按以下 4 步放行：

1. 双击打开一次。
2. 弹窗提示 Apple 无法检查它是否包含恶意软件时，点「完成」，不要点「移到废纸篓」。
3. 打开「系统设置 → 隐私与安全性」，滚到「安全性」，点「仍要打开」；该按钮在尝试打开后约 1 小时内显示。
4. 再点「打开」，输入登录密码。

## 这一版

- **清单与锁管理资产**：每个项目用 `fangcun.toml` 声明 Skills、MCP、指令文件，用 `fangcun.lock` 锁定版本，随 Git 提交；提供 Mac 桌面应用与命令行 `fangcun`，共用同一内核。
- **查看加载与覆盖关系**：完整支持 Claude Code、Codex、Antigravity 3 个工具，只读展示 Cursor、Windsurf、Gemini CLI、GitHub Copilot、opencode、Trae 6 个工具；呈现各项目加载的资产、来源层级、覆盖关系及常驻上下文估算占用。
- **2 种同步方式**：支持本机软链（指向本机资产库，不进 Git，适合个人项目）与拷入仓库（实体文件随 Git 提交，同事与云端 Agent 不装方寸也能用，适合团队项目），并支持从 skills.sh、GitHub 仓库、本地目录添加资产。
- **变更计划与时光机撤销**：接入前只扫描不修改文件；写入前列出变更计划并等待确认，只写各工具原生位置；写前留快照，可在时光机预览回滚，或用 `fangcun rollback <编号>` 撤销。
- **收件箱与本地已改处理**：收件箱汇总明文密钥、同名冲突、本地已改、重复副本、可更新等事项；受管 skill 被 Agent 改写后标为本地已改，支持写回源仓库 / 还原锁定版 / 转为项目独立文件；零遥测，不需要账号。
