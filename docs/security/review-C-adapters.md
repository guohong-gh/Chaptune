# 模块 C：B 站适配层（adapters/bilibili）防御性代码审查报告

- 审查范围：`crates/adapters/src/bilibili/{api,feed,resolve,url,report,mod}.rs` 及对应 `api/tests.rs`、`feed/tests.rs`、`resolve/tests.rs`。
- 判定标准：`docs/security/prompts/00-protocol.md`；契约依据：`docs/06-interfaces.md`、`docs/09-nonfunctional-design.md`。
- 审查方式：静态只读；未执行 build/test/lint/format，未做任何 git 写操作。

### 0. 结论摘要

| S1 | S2 | S3 | S4 | 高置信 | 待确认 |
|---|---|---|---|---|---|
| 0 | 0 | 1 | 3 | 3 | 2 |

**必须回答的问题逐条结论**

| Q 编号 | 一句话结论 | 落在 §1/§2 编号 |
|---|---|---|
| Q1 HTTP 客户端配置 | 客户端设 `connect_timeout(10s)` / `timeout(20s)`；`Policy::none()` 关闭重定向，另设 `https_only(true)`、`no_proxy()`；不存在默认 10 跳把 Cookie 带去第三方域的路径。 | §4 符合；T-01 |
| Q2 响应体上限 | 未直接调用 `resp.text()` / `resp.json::<T>()`；走 `response.bytes().await` 全量缓冲后再判 2 MiB，无流式截断。 | C-01 |
| Q3 字段校验 | title/uname/author/章节 content 无单字段长度上限；缺字段分层处理：view 核心字段缺失 → `ApiChanged` 整体失败，列表条目缺失 → 丢弃或兜底文案。 | C-02 |
| Q4 标识符校验 | 用户直输 BV 由 `url.rs` 严格 12 位白名单；列表条目与 `video_aid` 放宽到 9..=16；cid/aid 为 `i64` 且 `>0` 校验。 | C-04 |
| Q5 URL 构造 | API URL 为常量 base + 内部字面量 path 拼接；KV 参数走 `.query()` 编码；WBI 串由签名函数预编码；媒体 URL 经 `Url::parse` 校验；未发现 `join("//host")` 劫持面。 | §4 符合 |
| Q6 分页与循环 | 适配器单次只拉一页、无内部循环；page 上限由服务层 `clamp(1, 50)`，历史游标 ≤512 字符，同步历史循环 `clamp(1, 10)` 且游标缺失即 break；适配器侧不存在 `has_more` 恒真导致的无限拉取。 | §4 符合 |
| Q7 report.rs | 是观看进度回写 B 站历史的模块，非第三方遥测；表单含 aid/cid/progress/csrf（`bili_jct`），不含 bvid；Cookie 只附加到 `api.bilibili.com`。 | §4 符合 |
| Q8 错误外泄 | 适配层错误全部由 `AppError::new(code)` 构造，message 为静态中文，Display 仅追加 `trace_id`；未把完整 URL/query/上游响应正文带进错误消息或日志。 | §4 符合 |
| Q9 重试 | 仅 `NetworkError` 重试 1 次、退避 1s；429 不自动重试；5xx 映射为 `NetworkError` 可重试 1 次；`-352`/`-412` 的 `retryable` 标志交上层决定，适配器循环内不重试。 | §4 符合 |

### 1. 发现清单

| 编号 | 级别 | 类别 | 位置 | 问题 | 触发条件 | 影响 | 建议修复 | 置信度 |
|---|---|---|---|---|---|---|---|---|
| C-01 | S3 | 健壮性 / 无界读取 | `crates/adapters/src/bilibili/api.rs:429-435` | 响应体先 `bytes().await` 全量读入内存，再判长度；2 MiB 上限是**读后校验**，读取过程中没有流式截断或累计字节中止。 | 上游返回持续流出的超大响应体（异常或被篡改的 API 域响应）；在 20s 整体超时到达前，`bytes()` 会把已收到的全部字节缓冲进内存。 | 单请求内存峰值不受 2 MiB 约束；适配器并发信号量为 2（`api.rs:71`），两个并发大响应可叠加放大内存压力。本层无本地落盘，不涉及凭据外泄。 | 改为流式累计（如 `bytes_stream()` 逐块累加），超过 `MAX_BODY_BYTES` 即中止读取并返回 `ApiChanged`；或发送前预检 `Content-Length`。 | 高 |
| C-02 | S4 | 健壮性 / 字段长度 | `crates/adapters/src/bilibili/resolve.rs:23-29,54-60,144-149`；`feed.rs:203-209,226-232` | title/part/uname/author/章节 `content` 只做 trim 与空值过滤，无单字段长度上限；core `track_builder.rs:57,112,174` 同样只 trim，未截断。 | 恶意/异常响应在 2 MiB 信封内塞入超长单个字符串字段。 | 解析路径的标题随 Track/Video 进入本地库与 UI；列表路径标题仅存进程内存（`feed.rs:7` 注释）。内存总量受信封 2 MiB 约束，不构成独立无界读取；DB 列宽影响未验证（见 T-02）。 | 在适配层对入库/展示文本设单字段上限（如 256/512 字符），超长截断。 | 高 |
| C-03 | S4 | 设计偏离 / URL 校验 | `crates/adapters/src/bilibili/resolve.rs:263-274` | 音频轨 `baseUrl`/`backupUrl` 仅校验 https、host 存在、无 userinfo、无 fragment；未像封面那样做图床 host 后缀白名单（对比 `feed.rs:450-453`）。 | B 站 API 响应被篡改/结构异常，返回指向任意 https 第三方 host 的媒体地址。 | 本地代理会向该第三方 host 拉取音频流；描述符头仅 Referer/UA（`resolve.rs:179-184`），不携带 Cookie/Authorization，凭据不随附。`06 §3.2.4` 契约只要求 https/无 userinfo/fragment，未要求 host 白名单，故记 S4 一致性观察。 | 评估是否对媒体 URL 增加 `bilivideo.com`/`bilivideo.cn` 等官方域名后缀白名单。 | 中 |
| C-04 | S4 | 设计偏离 / 标识符校验 | `crates/adapters/src/bilibili/feed.rs:419-423`；`report.rs:40-45` | 列表条目与 `video_aid` 的 bvid 校验为前缀 BV + 长度 9..=16 + ASCII 字母数字；宽于 `06 §3.3` 契约 `^BV[0-9A-Za-z]{10}$`（总长 12）。 | 上游列表返回长度异常的 bvid 条目。 | 非法值经 reqwest `.query()` 百分号编码后拼进 view 请求（非 format 直拼 URL），上游拒绝并映射为未找到/结构变化；无 URL 注入面。用户直输路径由 `url.rs:33-39` 严格 12 位白名单校验，不受此放宽影响。 | 统一两处 bvid 校验与 `url.rs`/契约一致（总长 12 位）。 | 高 |

**C-01 证据摘录**（`api.rs:429-435`）：

```rust
let body = response
    .bytes()
    .await
    .map_err(|_| AppError::new(ErrorCode::NetworkError).retryable())?;
if body.len() > MAX_BODY_BYTES {
```

**C-02 证据摘录**（`resolve.rs:23-27`）：

```rust
let title = data
    .get("title")
    .and_then(|value| value.as_str())
    .map(str::trim)
```

**C-03 证据摘录**（`resolve.rs:265-269`）：

```rust
if url.scheme() != "https"
    || url.host_str().is_none()
    || !url.username().is_empty()
```

**C-04 证据摘录**（`feed.rs:419-423`）：

```rust
fn valid_bvid(value: &str) -> bool {
    value.starts_with("BV")
        && (9..=16).contains(&value.len())
```

### 2. 待确认

| 编号 | 位置 | 疑问 | 验证方法 |
|---|---|---|---|
| T-01 | `crates/adapters/src/bilibili/api.rs:57-65` | 客户端构造 `build()` 失败时回退 `reqwest::Client::new()`，回退实例会丢失 `Policy::none()`、`https_only`、`no_proxy`、connect/整体超时配置；当前配置下 builder 实践上不报错，触发条件未证实。 | 补构造失败注入单测（或静态审查确认 builder 在本配置下不可能返回 Err）；确认回退路径不会进入生产。低置信。 |
| T-02 | `crates/storage`（本模块未读） | C-02 的超长标题落库时是否被列长度约束拒绝或截断，影响范围未验证。 | 读 storage 迁移 SQL 中 title 列定义与写入前校验逻辑。 |

### 3. 冗余与死代码

| 位置 | 类型（未使用导出 / 死分支 / 重复实现 / 冗余依赖） | 依据 |
|---|---|---|
| `md5.rs:33` `pub fn digest` | 未使用导出（可见性冗余） | 全仓库检索 `md5::` / `digest(`：仅 `md5.rs:25` 同模块 `hex` 内部调用；`wbi.rs:75` 只调用 `md5::hex`；外部无调用点，可降为私有。 |
| `mod.rs:1` `pub mod api`；`api.rs:33` `pub struct AccountSession` | 过宽可见性（非死代码） | `lib.rs:1` 为 `mod bilibili;`（私有模块），`bilibili` 对外不可达，其下 `pub` 不构成跨 crate 导出；`AccountSession` 仅在 `api.rs:112,149` 内部使用，`api` 模块被 feed/resolve/report/auth 内部引用，均有调用点，不存在死分支。 |
| `lib.rs:3` 重导出四符号 `AudioStreamDescriptor`、`BilibiliAdapter`、`QrLoginPollResult`、`SourceAdapter` | 已使用（排除冗余） | 全仓库检索：`SourceAdapter`/`AudioStreamDescriptor` 用于 `app/service.rs:135` 等；`QrLoginPollResult` 用于 `service/tests.rs:373,378`；`BilibiliAdapter` 由 app 层构造。无未使用重导出。 |

### 4. 与威胁模型的偏差

| 威胁模型条目（引 docs/09 §1.1 原句） | 实现现状 | 判定 |
|---|---|---|
| `09 §1.1`：「恶意 API 响应/超大字段 → 内存/UI DoS：响应大小上限、字段类型校验、标题长度限制、错误脱敏」（`09:22`） | 信封级 2 MiB 上限存在但为读后校验（C-01）；单字段标题长度限制未落地（C-02）；错误消息静态脱敏符合。 | 部分偏离 |
| `09 §1.3`：「Cookie 发往非 B 站域 → 跨域泄漏：只对 `api.bilibili.com` 注入；关闭重定向；媒体头禁止 Cookie」（`09:38-40`） | `Policy::none()` + `https_only(true)`（`api.rs:58-59`）；Cookie 头仅附加到内部常量 base（`api.rs:372-374,266-268`）；媒体描述符头仅 Referer/UA（`resolve.rs:179-184`）。 | 符合 |
| `09 §1.1`：「Cookie 泄漏到日志/DB/前端 → 账号被盗」（`09:18`） | 诊断日志仅 host/path/http_status/`cookie_present` 布尔/`is_login`（`api.rs:347-353,398-405,447-455`）；`AudioStreamDescriptor`/`QrLoginPollResult` 的 Debug 已脱敏（`mod.rs:28-38,46-53`）。 | 符合 |
| `09 §6`：「重试：网络/5xx 最多 1 次、退避 ≥1s；认证/权限/字段变化不自动重试」（`09:212`） | `request_json` 仅对 `NetworkError` 重试 1 次、`sleep(1s)`（`api.rs:318-321`）；429/403/-101/-404 等不进入重试循环。 | 符合 |

### 5. 本次未覆盖

- **未读文件**：`crates/storage` 全部（表结构/迁移/标题列宽）；`crates/app/src/service.rs` 除 460-512、516-556 段外的其余部分；`stream-proxy` 的注册校验逻辑；`auth.rs`/`wbi.rs`/`md5.rs` 不在模块 C 清单内，仅为闭合数据流只读。
- **未验证假设**：IPC 边界与前端是否对 FeedVideo/Video 标题做二次截断；`bytes()` 在无 `Content-Length` 响应下的实际内存峰值未压测。
- **未跑命令**：按只读约束未执行 `cargo build/test/clippy/fmt`、未跑 npm 脚本；未读 `Cargo.lock`，未评估 reqwest/serde 等上游版本的已知漏洞（不凭记忆断言 CVE 编号）。
- **范围外只读文件清单**：`crates/adapters/src/bilibili/{auth,wbi,md5}.rs`；`crates/core/src/error.rs`、`track_builder.rs`；`crates/app/src/service.rs`（指定段）；`src-tauri/src/commands.rs`（28、181、197 行抽查 2048/128/16 KiB 边界）。

### 收尾自检

- [x] 每条 S1/S2 都有 `路径:行号` 和原样摘录（本报告无 S1/S2；S3/S4 条目同样带行号与 ≤3 行摘录）
- [x] 没有一条是纯风格问题
- [x] 没有把设计意图白名单里的行为当漏洞（不绕过权限/地区、只透传响应、无下载落盘等均未报为缺陷）
- [x] 第 5 节不为空
- [x] 所有行号都来自实际 Read 到的内容，没有估算
