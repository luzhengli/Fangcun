# 当前状态

## 下一步

1. 在独立仓库 `/Users/luyao/Project/Zhanjuan` 新开会话落地展卷 v0.1 并通过 `demo/` 自测与 `pnpm link --global` 联调准备。
2. 回到方寸按 `docs/plans/zhanjuan-and-tailwind-v4.md` 顺序实施三批：
   - **批 A（`W-38`）**：方寸零硬路径接入展卷 + 活体设计系统、真断言 Playwright 冒烟与 6 页金基线、退役 `prototype/`。
   - **批 B（`W-39`）**：验通 Tailwind v4 底座 5 道前置门禁、升级 macOS 13.3+ 下限、改写类名测试与正向白名单 `designGuard`。
   - **批 C（`W-40`）**：4 个可回退提交集中迁完 17 个 `.module.css` 并清零收尾。
3. 推进 M1 剩余内核缺口（`M1-44` 上游检查时间、`M1-45` 添加来源、`M1-47` 分叉标记、`M1-36`～`M1-38`），并在 Habitat 验证独立展卷工具（`W-41`）。

## 卡在哪 / 接手须知

- **方案已定稿并拆分双仓、尚未动代码**：展卷在 `/Users/luyao/Project/Zhanjuan` 独立开发，方案落盘 `docs/plans/zhanjuan-and-tailwind-v4.md` 与 `docs/DECISIONS.md`；本轮仅改文档，`prototype/` 尚未删除。
- **双仓解耦边界**：方寸严禁把 `/Users/luyao/Project/Zhanjuan` 等本机路径写入 Git；`vite.config.ts` 按需动态加载 `zhanjuan/vite`，未装展卷时方寸 `pnpm check` 与 CI 必须保持全绿。
- **批 A 硬约束（先换判官、再删旧板）**：先留档 `docs/references/bundles-approved.png`、建真断言冒烟、拍下 6 个已实现页金基线并重写 `tokens.test.ts` 与 CI，最后删 `prototype/` 并关闭 `P-14`～`P-21`；开发服务须起随机端口 `fixtures`，禁复用 1420。
- **批 B/C 硬约束**：进批 C 前必须过 5 道门禁（改写 `ProjectPage.test.tsx` 等类名断言、正向白名单 `designGuard` 拦截 `bg-[red]`/`duration-700`/`animate-spin`、`base.css` 入 `@layer base` 与 4 象限主题）；macOS 下限锁 `13.3`（cask `:ventura` + caveats 写明 13.3+）。
- **既定守卫不变**：面向用户文案由 `designGuard.test.ts` 守卫禁词，CLI 英文子命令与配置键值向后兼容；批 B/C 动工前 `tokens.css` 仍锁定，`usePresence` 在 jsdom 与减少动态效果下 0ms 同步卸载。
