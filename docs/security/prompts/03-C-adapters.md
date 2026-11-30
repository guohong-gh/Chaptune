# 模块 C：B 站适配层

> 先完整阅读并遵守 `docs/security/prompts/00-protocol.md`。

## 先读

1. `docs/09-nonfunctional-design.md` §1.1（"恶意 API 响应/超大字段"）、§1.3（Cookie 注入边界）。
2. `docs/06-interfaces.md` 中 B 站接口契约（如果与实现不一致，本身就是一条发现）。

## 审查范围

- `crates/adapters/src/bilibili/api.rs`、`api/tests.rs`
- `crates/adapters/src/bilibili/feed.rs`、`feed/tests.rs`
- `crates/adapters/src/bilibili/resolve.rs`、`resolve/tests.rs`
- `crates/adapters/src/bilibili/url.rs`、`report.rs`、`mod.rs`

## 必须回答的问题

1. **HTTP 客户端配置**：`reqwest::Client` 有没有设 `timeout` / `connect_timeout`？重定向策略是什么（`Policy::none()` 还是默认 10 跳）？默认 10 跳会让 Cookie 头被带去第三方域吗？
2. **响应体上限（必须按三态判定，不要二分）**：① 直接调 `resp.text()` / `resp.json::<T>()`；② 先 `resp.bytes().await` 全量缓冲、**之后**才判断长度；③ `bytes_stream()` 边读边累加、超限立即中止。**①②都记无界读取**——②是"读后校验"，缓冲期间完全不受上限约束；只有③算真正受限。另外看有无 `Content-Length` 预检，以及缺少该头的响应能否绕过预检。
3. **字段校验**：反序列化后 `title`、`uname`、`cover` 等字段是否有长度上限？超长字段会流向哪里（DB、UI、日志）？缺字段是 `Option` 还是必填导致整体解析失败？
4. **标识符校验**：`bvid` / `avid` / `cid` / `epid` 的校验是正则白名单还是"非空即通过"？非法值会拼进下游 URL 吗？
5. **URL 构造**：用 `format!("...{}", id)` 拼接，还是 `Url::parse` + `join`？注意 `join` 遇到 `//host` 会被劫持到其他 origin——两种写法都要检查。
6. **分页与循环**：`feed` 的分页是否受 `offset` 参数控制且无上限？异常响应的 `has_more` 恒真是否会导致无限拉取？
7. **report.rs**：这个模块做什么？是否向外部端点上报任何数据（隐私/合规风险）？上报内容是否含 bvid、cookie、UA？
8. **错误外泄**：适配层错误转成 `AppError` 时，是否把完整 URL（含查询串、wbi 签名参数）或上游响应正文带进错误消息，最终显示在前端？
9. **重试**：是否有重试？重试是否有次数上限与退避？429 是否被当成可重试？

## 报告

写入 `docs/security/review-C-adapters.md`。§3 冗余部分重点看：`mod.rs` 是否有 re-export 了但无人使用的符号。
