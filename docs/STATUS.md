# 当前状态

## 下一步

1. 人在 GitHub 补建 `H-16`（`TAP_TOKEN`），按 `H-17` 完成 `R-06` 真机走查（含 macOS 13.3+ WKWebView 动态磨砂渲染与实机 Antigravity App 软链行为验证），随后推进 `v0.1.0` 正式发版。
2. 视优先级推进剩余非阻断事项：`M1-45`（独立入库内核用例，恢复 `AddAssetModal` 仅存技能库路径）、`M1-54`（`Finding` 结构化 ID 与 `ts-rs` 绑定格式抛光）、`M1-44`、`M1-47`、`M1-37`/`M1-38`、`W-35` 测试标引及展卷 `W-38`/`W-41`。

## 卡在哪 / 接手须知

- **Wave 1 + Wave 2 + Wave 3 全栈改动已合并 `main` 并同步 GitHub**：含方案 B 终版三空间重构、Antigravity 原生支持、P0/P1 安全加固、墨格 2.0 零紫设计系统与 Google `DESIGN.md` 双层正本、顶栏固定槽位、`[方]寸` 印章、紧凑搜索框、无左彩条提示卡、三档动态磨砂与即时零卡顿响应；全仓 `pnpm check` 与 `pnpm harness audit` 全绿。
- **待人项**：`H-16` 需人在 GitHub 手动创建 `TAP_TOKEN` Secret（Agent 无法触碰 token），阻塞发版。
- **「重复」体检项的 `ready` 不再只看编号**：内核出报告后由 `Kernel::settle_duplicates` 用收录同一套分拣（`adopt::triage`）复核，改收录的跳过规则时两边一起变（M1-55）。
- **核心设计、安全与架构不变量已由自动化守卫锁死**：
  - 视觉与桌面外壳：仓库根目录 `DESIGN.md` 按 Google `DESIGN.md` 双层规范（YAML Front Matter + 9 节正文）固化为「墨格 2.0」唯一正本（`tokens.test.ts` 4 象限对称 + Zero-Purple HSL Guard + `designGuard.test.ts` 正向白名单 + 零 `.module.css`）；全站 `52px` 吸顶半透明磨砂顶栏零像素对齐、`28px` 工具栏基准、`AgentDropdown`（`140×28px`）与紧凑 `SearchInput`（`184×28px`）跨页零偏移锚定、全周 `1px` 细边单色图标 `NoticeRow`/`Callout`（零左彩条）、三档 `fc-glass-*` 动态磨砂（含减弱透明度降级）、即时零卡顿响应优先（6 个基础 `fc-*` 白名单），最低系统要求 macOS 13.3+ / Safari 16.4+。
  - 规则 9 零明文与写入安全：结构化 AST 脱敏、`inspect_observed` 先解析脱敏再 64KB 截断与反 TOCTOU、快照阻断未纳管明文、干跑零磁盘副作用、`apply_lock` 与代次计划号、钥匙串乐观并发/补偿、零 `remove_tree` 安全回滚、`Promote` 不可撤销指引。
  - Antigravity 护栏 A–D 与 G8：`follows-symlinks = false` 默认 `vendor`、JSONC 保注释拒写重复键、绝不写明文至 `.agents/mcp_config.json`、跨工具 `~/.agents/skills/` 强告警。
- **展卷双仓边界不变**：展卷在独立仓库开发，方寸零硬编码本机路径；未安装展卷时方寸 `pnpm check` 与 CI 独立全绿。
