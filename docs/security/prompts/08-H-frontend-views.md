# 模块 H：浏览与列表视图

> 先完整阅读并遵守 `docs/security/prompts/00-protocol.md`。

## 审查范围

- `src/components/FeedView.tsx`（主体）
- `src/components/TrackList.tsx`、`PlaylistView.tsx`、`PlaylistIndex.tsx`、`FavoritesView.tsx`、`Library.tsx`、`Sidebar.tsx`
- 对应 `.test.tsx` 只看 fixture 是否含真实数据/凭据

## 必须回答的问题

1. **外部数据渲染**：视频标题、UP 主名、简介、封面 URL 全部来自 B 站响应。它们是否只作为文本渲染？封面 `<img src>` 是否对 URL 做协议校验（`javascript:` 或 `data:` 开头的封面会怎样）？CSP 的 `img-src` 是否覆盖了实际会用到的域？
2. **列表标识**：`key` 用的是 index 还是稳定 id？有无重复 key 导致 React 复用错误节点（会把 A 的播放状态套到 B 上）？
3. **超长列表**：是否有虚拟化？无虚拟化时一次渲染多少条？分页/无限滚动的上限在哪？
4. **错误态信息泄漏**：错误分支展示的是用户可读文案，还是后端 `AppError` 序列化后的原始串（含路径、URL、SQL 错误）？
5. **空态与加载态**：请求失败与"加载中"是否被混用（失败时显示空列表，用户会以为是没数据）？
6. **卸载后更新**：异步请求返回时组件已卸载，代码是否仍 `setState`（React 19 下不再警告，但会造成内存与逻辑泄漏）？有无 `AbortController` 或 mounted 标记？
7. **搜索/筛选输入**：用户输入是否直接作为 IPC 参数或 URL 拼接？是否有长度上限与防抖？

## 报告

写入 `docs/security/review-H-frontend-views.md`。第 1 项要求列出**每一个**渲染外部字符串的位置（文件:行），不能只举例。
