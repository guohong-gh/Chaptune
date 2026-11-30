# 模块 B：本地流代理

> 先完整阅读并遵守 `docs/security/prompts/00-protocol.md`。

## 先读

1. `docs/09-nonfunctional-design.md` §1.1 威胁模型（"本地恶意进程访问代理"）、§1.4 本地代理安全（这是本模块的验收标尺，逐条对）。
2. `docs/05-architecture.md` 中 stream-proxy 的定位。

## 审查范围

- `crates/stream-proxy/src/lib.rs`（主体）
- `crates/stream-proxy/src/tests.rs`（只用于确认边界行为是否真的被测过）
- `src-tauri/src/cache.rs`

## 必须回答的问题

1. **token**：生成用的是什么 RNG？多少位？编码方式？有无可预测 fallback（时间戳、计数器、uuid v4 之外的降级）？token 是否出现在日志、错误串、返回给前端的其他字段里？
2. **注册表生命周期**：token 表是否有上限？`release_stream` 之后条目是否真的移除、是否幂等、是否可能被重复注册复用？未释放的 token 会一直占内存吗？
3. **路径解析**：`/stream/{token}` 的匹配是否严格前缀 + 精确分段？对 `..`、`%2e%2e`、`//`、末尾斜杠、超长路径分别会怎样？其他路径是否确定返回 404 而不是命中默认分支？
4. **方法白名单**：非 GET/HEAD 是否真的返回 405，还是在 handler 里被忽略？
5. **上游 URL 校验**：是否强制 `https`？是否拒绝 userinfo 与 fragment？host 是否被限制（前端不能传 URL 是设计，但 adapter 传入的 URL 来自 B 站响应，仍需校验）？
6. **响应头**：白名单是否真的"只放行列表内"，还是"过滤黑名单"？`Set-Cookie`、`Location`、`Content-Disposition` 是否被剥离？
7. **Range**：解析用的是什么整数类型？`end - start + 1` 是否可能下溢？超大 Range、反向 Range（end < start）、负数、非数字分别怎么处理？是否透传给上游导致上游报错而非本地拒绝？
8. **资源上限**：并发信号量（声称 4）、单流 8 MiB、总 32 MiB、空闲 30s——这四项是"检查 Content-Length"还是"边读边计数"？缺失 Content-Length 时是否直接放行？
9. **断开处理**：客户端中断连接后，上游请求是否被 abort？还是继续读到结束（放大成本）？
10. **CORS**：是否用了 `*`？是否启用 credentials？允许的 origin 是否包含生产不需要的源？

## 报告

写入 `docs/security/review-B-stream-proxy.md`。§4"与威胁模型的偏差"必须逐条对 §1.4 的**全部条目**（条目数以文档当前版本为准，不要在报告里写死数字）。
