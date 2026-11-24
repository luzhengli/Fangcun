# 当前状态

## 下一步

1. 新开会话按 `docs/plans/zhanjuan-and-tailwind-v4.md` 顺序实施三大批次：
   - **批 A（`W-38`）**：建 `zhanjuan` 画布插件 + 活体设计系统、真断言 Playwright 冒烟与 6 页金基线、退役 `prototype/`。
   - **批 B（`W-39`）**：验通 Tailwind v4 底座 5 道前置门禁、升级 macOS 13.3+ 下限、改写类名测试与正向白名单 `designGuard`。
   - **批 C（`W-40`）**：4 个可回退提交集中迁完 17 个 `.module.css` 并清零收尾。
2. 推进 M1 剩余内核缺口（`M1-44` 上游检查时间、`M1-45` 添加来源、`M1-47` 分叉标记、`M1-36`～`M1-38`）。
3. 完成方寸迁移后，在第二个项目 Habitat 验证展卷插件（`W-41`）。

## 卡在哪 / 接手须知

- **方案已定稿、尚未动代码**：展卷（`zhanjuan`）与 Tailwind v4 迁移方案经 Codex（`gpt-6.2-astra`）红队审查复核后已落盘（`docs/plans/zhanjuan-and-tailwind-v4.md` 与 `docs/DECISIONS.md`），本轮未改代码且 `prototype/` 尚未删除。
- **批 A 硬约束（先换判官、再删旧板）**：先留档套装批准图 `docs/references/bundles-approved.png`、建真断言 Playwright 冒烟、拍下 6 个已实现页金基线并重写 `tokens.test.ts` 与 CI，最后才删除 `prototype/` 并关闭 `P-14`～`P-21`。
- **批 A 服务隔离**：展卷默认 Chrome 直开同源反代与可选 `preferCurrentTab` 真截帧，开发服务须在随机回环端口按 `fixtures` 模式专起，校验工作树与模式探针后方可复用，禁止误复用 1420。
- **批 B/C 硬约束**：进批 C 前必须过 5 道门禁（改写 `ProjectPage.test.tsx` 等类名断言、正向白名单 `designGuard` 拦截 `bg-[red]`/`duration-700`/`animate-spin`、`base.css` 入 `@layer base` 与 4 象限主题实测）；macOS 下限锁 `13.3`（cask `:ventura` + caveats 写明 13.3+）。
- **既定红线与守卫不变**：面向用户文案由 `designGuard.test.ts`（第 2 档）守卫，严禁出现「物化 / 收编 / 纳管 / 已漂移 / 处漂移 / 回流到 / 瘦身托盘 / 加入托盘」；CLI 英文子命令与配置键值向后兼容。
- **动效与 Token 现阶段约束**：在批 B/C 动工前，`tokens.css` 与旧原型保持逐项锁定；`usePresence` 在 jsdom 与减少动态效果下 0ms 同步卸载，不得破坏焦点归还测试假设。
