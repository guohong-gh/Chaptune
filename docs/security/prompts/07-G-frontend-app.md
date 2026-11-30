# 模块 G：前端壳层与状态

> 先完整阅读并遵守 `docs/security/prompts/00-protocol.md`。

## 审查范围

- `src/App.tsx`（主体）
- `src/App.test.tsx`（只看是否覆盖了异常路径，不做逐行健壮性审查）
- `src/lib/api.ts`、`src/lib/format.ts`、`src/lib/tracks.ts`、`src/lib/playback.ts`
- `src/types.ts`、`src/main.tsx`

## 必须回答的问题

1. **渲染逃逸**：全仓库检索 `dangerouslySetInnerHTML`、`innerHTML`、`insertAdjacentHTML`、`outerHTML`、`document.write`、`eval(`、`new Function`。有任何一处，追到它的数据来源（是 B 站返回的标题/简介吗？）。
2. **播放地址来源**：`<audio src>` 的值是否只能来自 `prepare_playback` 返回的 token URL？有没有任何分支用前端拼接的 URL、或直接用 `hdslb.com` 域名？
3. **监听器与定时器**：所有 `addEventListener`、`setInterval`、`setTimeout`、`requestAnimationFrame`、`window.` 挂载的事件，是否在 `useEffect` 的 cleanup 中移除/清理？逐个核对，列出未清理的。
4. **进度与倍速**：`audio.currentTime` 与 React state 的同步是否存在闭包旧值竞态（`setInterval` 里读到的是首次渲染的 state）？拖动进度条与自动推进同时发生会怎样？倍速切换时进度是否漂移？
5. **敏感值落盘**：检索 `localStorage`、`sessionStorage`、`document.cookie`、`indexedDB`。是否有 cookie、token、账号信息、播放历史被持久化？
6. **IPC 调用面**：`invoke(` 的每一处，参数是否直接来自用户输入或 URL 参数？参数在 Rust 侧是否有校验（给出对应 `commands.rs` 行号，没有就记 S3）？
7. **错误展示**：捕获到的错误是否被原样渲染（含后端返回的完整错误串、路径、URL）？
8. **状态膨胀**：是否有把整页列表、整段歌词无上限存进 state 的写法？轮询/订阅是否在组件树变化时重复建立？

## 报告

写入 `docs/security/review-G-frontend-app.md`。第 3、4 项要求**穷举**而非举例：列出每一处监听器/定时器及其清理情况（清理了也要列，标"已清理"），这样才能证明扫完了。
