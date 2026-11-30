# 模块 I：播放/账户/对话框组件

> 先完整阅读并遵守 `docs/security/prompts/00-protocol.md`。

## 审查范围

- `src/components/PlayerBar.tsx`、`AccountView.tsx`、`SavedTrackList.tsx`
- `src/components/RenameDialog.tsx`、`AddToPlaylistDialog.tsx`、`CloseDialog.tsx`
- `src/components/ErrorBanner.tsx`、`Header.tsx`、`ResourceDashboard.tsx`
- 对应 `.test.tsx` 只看 fixture

## 必须回答的问题

1. **输入校验**：`RenameDialog`（改曲目名/播放列表名）、`AddToPlaylistDialog`（新建列表）的输入，前端有没有长度上限、空白校验、控制字符过滤？下游 `commands.rs` 与 `storage` 有没有兜底？三层都没有的话，超长输入会贯穿到 DB 和 UI。
2. **对话框行为**：`RenameDialog` / `AddToPlaylistDialog` / `CloseDialog` 是否处理 Esc 关闭、焦点陷阱、打开时自动聚焦？关闭后焦点是否回到触发元素？(S4 为主，但焦点陷阱缺失在桌面应用可记为 S3)
3. **错误展示**：`ErrorBanner` 展示的内容来源是什么？是否把后端原始错误串直接显示？是否会把上游 URL、路径、SQL 错误暴露给用户？
4. **ResourceDashboard**：展示的内存/CPU/进程数据来自哪？是否只读本机 `sysinfo`？是否会展示其他进程名（隐私）？刷新频率与离开页面后是否停止采样？
5. **PlayerBar**：播放/暂停/切歌按钮的 handler 是否对快速连点做了防护（重复 `prepare_playback` 导致 token 泄漏）？音量/静音状态是否持久化（若持久化，存在哪）？
6. **AccountView**：是否展示账号头像/昵称（外部数据）？退出登录是否真的清理了前端残留的账号态？
7. **SavedTrackList**：收藏列表的操作是否乐观更新且失败无回滚（会造成 UI 与 DB 不一致）？

## 报告

写入 `docs/security/review-I-frontend-ui.md`。若判定"下游已有校验"，必须贴出下游那处代码的 `路径:行号`。
