# 模块 E：应用服务层

> 先完整阅读并遵守 `docs/security/prompts/00-protocol.md`。

## 先读

1. `docs/05-architecture.md`（分层与职责边界）
2. `docs/08-sequences.md`（关键时序：登录、解析、播放准备、收藏）

## 审查范围

- `crates/app/src/service.rs`（主体）
- `crates/app/src/events.rs`
- `crates/app/src/lib.rs`
- `crates/app/src/service/tests.rs`（只用于确认覆盖到哪些并发场景）

## 必须回答的问题

1. **锁与 await**：检索所有 `Mutex` / `RwLock` 的使用。是否存在 `let guard = mutex.lock(); ... .await` 这种跨 await 持有 `std::sync::Mutex` 的写法？在 tokio 多线程 runtime 下这意味着阻塞线程甚至死锁。
2. **资源配对**：`prepare_playback` 注册的 stream token 与 `release_stream` 是否严格成对？异常分支（解析失败、上游 4xx、前端中途放弃）会不会漏释放，导致代理侧条目只增不减？
3. **状态机**：`prepare_playback` 被并发调用两次（同一 track 或不同 track）会发生什么？是否有 check-then-act 的竞态窗口？
4. **错误映射**：`AppError` 的每个变体，序列化给前端时携带什么？是否有变体把上游 URL、响应正文、内部路径透出去？`thiserror` 的 `#[error("... {0}")]` 插值是否把敏感值拼进 message？
5. **事件**：`events.rs` 向前端 emit 的事件载荷是否可能包含 cookie、token 以外的敏感值？事件是否可能被重复注册导致监听器堆积？
6. **后台任务**：自动播放下一首、预取等后台任务是否有取消机制？应用退出时是否被正确终止？
7. **错误吞噬**：是否有 `let _ = ...` 或 `.ok()` 把失败静默吞掉，导致上层看到"成功但空数据"？

## 报告

写入 `docs/security/review-E-service.md`。§4 部分对 `docs/08-sequences.md` 的时序声明逐条核对，有偏差的写明偏差在哪一步。
