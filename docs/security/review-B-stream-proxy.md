# 模块 B：本地流代理（stream-proxy）防御性代码审查报告

- 审查范围：`crates/stream-proxy/src/lib.rs`、`crates/stream-proxy/src/tests.rs`、`src-tauri/src/cache.rs`
- 审查方式：静态只读；未运行 build / test / lint / format，未做任何 git 写操作
- 判定标准：`docs/security/prompts/00-protocol.md`；设计标尺：`docs/09-nonfunctional-design.md` §1.1 / §1.4

### 0. 结论摘要

| S1 | S2 | S3 | S4 | 高置信 | 待确认 |
|---|---|---|---|---|---|
| 0 | 1 | 2 | 3 | 4 | 3 |

**总体结论**：代理的核心访问控制面（loopback 绑定、token 查表、方法 405、未知 token 404、响应头白名单、不跟随重定向、敏感注册头拒绝）在代码中均有落地，未发现 S1 级可直接利用缺陷。主要问题集中在：纯客户端断开后仍触发后台预取（B-01）、注册表条目与缓存窗口无全局上限（B-03）、上游 host 无代理侧白名单（B-04），以及若干与 §1.4 设计声明不一致的参数/编码偏差（B-02、B-05、B-06）。

#### 必须回答的问题逐条结论

| Q 编号 | 一句话结论 | 落在 §1/§2 的编号 |
|---|---|---|
| Q1 token 生成/RNG/编码/泄漏 | uuid v4（OS CSPRNG 来源，122 随机位），simple 小写 hex 32 字符；无时间戳/计数器降级；本 crate 的 tracing 事件不含 token 字段，token 经 `UpstreamStatusEvent` 传给 app 层 sink（下游未在本模块追踪） | B-02；待确认 B-待-03 |
| Q2 注册表生命周期 | 条目数无上限；`release` 移除条目并 cancel，重复调用幂等；未释放条目在空闲 30s 且 `active==0` 时由清理任务回收；表仅在内存 | B-03 |
| Q3 路径解析 | 仅注册一条 `/stream/{token}` 精确分段路由，无 catch-all；路径不触达文件系统，`..`/`%2e%2e`/`//`/尾斜杠均查不到表 → 404；其他路径 axum 默认 404 | 无（实现合规；穿越变体未被测试覆盖，见 B-待-01） |
| Q4 方法白名单 | handler 内显式判断 GET/HEAD，其余返回 405（非忽略）；POST 有测试覆盖 | 无 |
| Q5 上游 URL 校验 | 生产注册强制 https，拒绝 userinfo/password/fragment；不限制 host 域名；重定向 Policy::none | B-04 |
| Q6 响应头 | 白名单制（逐名字复制），`Set-Cookie`/`Location`/`Content-Disposition` 均不在名单内，不会被复制 | 无（额外放行 `Retry-After`，见 §4 第 6 条） |
| Q7 Range 解析 | `u64` 解析；多区间/后缀/非数字/负数在本地解析失败后**原始 Range 头仍原样透传上游**；反向 Range（end<start）本地不拒绝，交上游 416；代理本地算术有非空/`end>=start` 保护，未见下溢 | 无（与 §4.2「按上游 416，不自行拼接」一致；超大 Range 本地未预检，见 B-待-02） |
| Q8 资源上限判定方式 | **边读边累计计数**（收到 chunk 后累加 `held` 并 `reserve` 总预算），不依据 `Content-Length` 前置放行；`Content-Length` 仅用于记录 `total_length`；并发为信号量 try_acquire，失败立即 429 | B-03、B-06 |
| Q9 断开处理 | `release`/`shutdown` 会 cancel 上游；但客户端**纯断开**（未走 release）时，`PrefetchGuard` Drop 仍 spawn 后台预取，最多再向上游拉 8 MiB | B-01 |
| Q10 CORS | 显式 origin 白名单回显，未用 `*`，未设置 `Access-Control-Allow-Credentials`；但名单编译期固定包含两个 dev 源（`:1420`） | B-05 |

### 1. 发现清单

| 编号 | 级别 | 类别 | 位置 | 问题 | 触发条件 | 影响 | 建议修复 | 置信度 |
|---|---|---|---|---|---|---|---|---|
| B-01 | S2 | 健壮性缺陷 / 拒绝服务（放大） | `crates/stream-proxy/src/lib.rs:988-1008`；预取实现 `crates/stream-proxy/src/lib.rs:1013-1073` | 响应体 Drop 时无条件安排后台预取，未区分「主动 release/shutdown」与「客户端断开」；预取任务不占并发信号量，也不进 `total_bytes` 预算<br>原文（`lib.rs:994,1005-1006`）：<br>`        if self.entry.cancelled.is_cancelled() || self.entry.cache_covers(from) {`<br>`        handle.spawn(async move {`<br>`            prefetch_into_cache(client, entry, urls, headers, from).await;` | 持有有效 token 的请求在传输中途被客户端丢弃（WebView 取消、seek、切歌前未调用 `release_stream`），且条目未被 cancel、本地缓存未覆盖当前偏移；`PrefetchGuard::drop` 中 `entry.cancelled.is_cancelled()` 为 false、`cache_covers(from)` 为 false 即命中 | 每次断开都可能额外向上游 CDN 发起一个 `bytes={from}-…` Range 拉取，单条预取上限 `PREFETCH_BYTES = 8 MiB`（`lib.rs:131`）；重复断开-重连可叠加多个后台预取任务，放大上游带宽占用与内存；这些任务不受并发 4 信号量与总字节预算约束 | Drop 路径判断客户端是否已断开（或在流被取消/超预算终止时置位取消标记），断开场景不触发预取；或将预取纳入信号量与全局字节预算；预取循环在中途也响应 `cancelled` | 高 |
| B-02 | S4 | 设计偏离 | `crates/stream-proxy/src/lib.rs:241`；`crates/stream-proxy/Cargo.toml:19` | token 用 `Uuid::new_v4().simple().to_string()` 生成：uuid v4 提供 122 个随机位，编码为 32 位小写 hex；与 §1.4 声明的「OsRng 128-bit，base64url」不一致<br>原文（`lib.rs:241`）：<br>`        let token = Uuid::new_v4().simple().to_string();` | 注册新流时 | 不可猜测性仍处于高水位（122 位随机），不构成可利用的旁路；属实现与设计文档声明不一致。未发现时间戳/计数器等可预测降级 | 如需与设计对齐，改用 16 字节 `OsRng` 随机数做 base64url 编码；否则更新设计文档措辞 | 高 |
| B-03 | S3 | 健壮性缺陷 / 无界内存 | 注册表 `crates/stream-proxy/src/lib.rs:226`；缓存窗口上限 `crates/stream-proxy/src/lib.rs:129`；缓存写入 `crates/stream-proxy/src/lib.rs:186-190`、`1062` | 注册表 `HashMap` 无条目数量上限；每个条目可持有一个上限 32 MiB 的 `CacheWindow`，而全局 `total_bytes` 预算只统计在途 chunk（`lib.rs:856`），不统计已落缓存窗口的字节；后台预取写入缓存也不经预算扣减<br>原文（`lib.rs:226`）：<br>`    entries: RwLock<HashMap<String, Arc<StreamEntry>>>,` | 短时间连续注册多首曲目、旧条目尚未到 30s 空闲回收；或条目被持续 `touch` 保持活跃；缓存窗口被预取/续传填满 | 代理内存随条目数 × 单条目缓存窗口（≤32 MiB）增长，全局 32 MiB 的设计预算不能覆盖这部分；本模块 HTTP 面不能直接注册条目，增长节奏由 app 层控制，故定级 S3 | 为注册表条目数设上限（超限淘汰最旧空闲条目）；把缓存窗口字节计入全局预算，或按条目数 × 窗口上限推导总内存上界并写入设计 | 中 |
| B-04 | S3 | 安全纵深 / SSRF 面 | `crates/stream-proxy/src/lib.rs:1100-1112` | 注册校验只检查 scheme、host 存在性、userinfo/password/fragment，未对 host 做域名/网段白名单；代理会对注册的任意 https host 发起 GET/HEAD<br>原文（`lib.rs:1101-1103`）：<br>`        if url.scheme() != scheme`<br>`            || url.host_str().is_none()`<br>`            || !url.username().is_empty()` | 适配器（或未来其他调用方）把本机/内网 https 地址传入注册；本模块前端不可传 URL，触发依赖上游调用方传入异常描述符 | 本地代理可被用作对本机或内网 https 服务的受限转发（仅 GET/HEAD、需持有有效 token、无 body）；属纵深防御缺失，当前数据流下不构成直接 SSRF | 代理侧增加 host 白名单（媒体 CDN 域后缀），或至少拒绝私网/环回/链路本地地址（生产注册路径） | 中 |
| B-05 | S4 | 设计偏离 / CORS | `crates/stream-proxy/src/lib.rs:1159-1165` | CORS 允许列表把 dev 源 `http://127.0.0.1:1420`、`http://localhost:1420` 与 Tauri 源放在同一份编译期固定名单中，未按 debug/release 区分；命中后回显请求 Origin（`lib.rs:1167`）<br>原文（`lib.rs:1163-1164`）：<br>`            | Some("http://127.0.0.1:1420")`<br>`            | Some("http://localhost:1420")` | release 运行期间，本机恰好有其他进程监听 1420 端口并向代理发起带 Origin 的跨域请求 | 该 dev origin 在生产二进制中仍然有效；当前代理无 credentials、无敏感端点，实际可利用性低；与 §1.5「开发模式单独允许 Vite dev server，生产 CSP 收紧」的分层意图不一致 | 按 `cfg(debug_assertions)` 或运行时配置注入 dev 源，release 名单仅保留 tauri.localhost 两个源 | 高 |
| B-06 | S4 | 设计偏离 / 资源上限数值 | `crates/stream-proxy/src/lib.rs:44-45` | 默认 `per_stream_bytes = 64 MiB`、`total_bytes = 128 MiB`，与 §1.4 声明的「单流 8 MiB、总 32 MiB」数值不一致；代码注释说明是为避免长音频每 8 MiB 被掐断而放宽<br>原文（`lib.rs:44-45`）：<br>`            per_stream_bytes: 64 * 1024 * 1024,`<br>`            total_bytes: 128 * 1024 * 1024,` | 生产默认 limits 启动代理 | 上限仍在，且计数为边读边累计（见 Q8），不构成无界读取；但设计文档中的内存上界声明与实际不符，§5 性能表「4 路/8 MiB/32 MiB」应同步修订 | 二选一：回调到设计数值并解决长流被掐断问题，或更新 §1.4/§5 的数值声明并重新评估内存预算 | 高 |

### 2. 待确认

| 编号 | 位置 | 疑问 | 验证方法 |
|---|---|---|---|
| B-待-01 | `crates/stream-proxy/src/lib.rs:478` | axum 路由对百分号编码分段（`%2e%2e`）、`//`、尾斜杠、超长路径的实际匹配行为未在本 crate 测试中覆盖；审查依据是 axum 路由按精确分段匹配、token 仅做 HashMap 查表（不触达文件系统），推断变体均落空到 404 | 补集成测试：分别请求 `/stream/..%2f..`、`/stream//x`、`/stream/{token}/`、超长 token 路径，断言 404 且未命中 `stream_handler` 的上游请求分支 |
| B-待-02 | `crates/stream-proxy/src/lib.rs:208-223`、`620-622` | §1.4 要求「请求头上限（建议 16 KiB）；URL 长度上限；拒绝超大 Range/非法头」，本 crate 代码未见显式头大小/URL 长度/Range 数值预检；是否由 hyper/axum 默认配置兜底，未读底层依赖源码确认；非法/超大 Range 目前解析失败后仍把原始头透传上游 | 核对 axum/hyper 当前版本的默认 max header size 与 URI 长度限制；构造超大 Range（极大 start/end、巨长头）实测代理是本地拒绝还是放行到上游；如默认值不满足设计，在代理层显式限长并本地 400/414 |
| B-待-03 | `crates/stream-proxy/src/lib.rs:93`、`527-531`、`700-728`；下游 `crates/app/src/events.rs:20-33` | `UpstreamStatusEvent.token` 随错误事件传到 app 层 `ProxyEventSink`，再经 `stream_error` 外送；本模块未追踪该 token 最终是否进入日志、前端持久化或 IPC 载荷，不能排除跨模块泄漏 | 沿 `PlaybackEventSink::stream_error` 实现追到 Tauri 命令/前端事件载荷与日志脱敏层，确认 token 不被记录、不回传前端；该项归属模块 A/C 复核 |

### 3. 冗余与死代码

| 位置 | 类型（未使用导出 / 死分支 / 重复实现 / 冗余依赖） | 依据 |
|---|---|---|
| `crates/stream-proxy/src/lib.rs:257` | 冗余赋值 | `Registry::insert` 构造 `StreamTicket` 时写死 `expires_at_ms: None`；`register_validated`（`lib.rs:394-403`）随后用 descriptor 的值整体覆盖该字段，`insert` 内的 None 赋值不参与最终结果；`register_for_test`（`lib.rs:426`）读到的也永远是 None。非安全问题 |
| `crates/stream-proxy/src/lib.rs:547` | 疑似冗余守卫 | `slice_from`（`lib.rs:164-171`）只在 `offset < end` 时返回 `Some`，非空窗口才会产生 `Some`；`!bytes.is_empty()` 判断在该路径上恒为真。未删除以避免误判，列出供后续维护确认 |

### 4. 与威胁模型的偏差

标尺为 `docs/09-nonfunctional-design.md` §1.4「本地代理安全」。该节实际列出 **9 条**（提示词称「八个要点」，条目数以文档实际为准，偏差记录于 §5）。

| 威胁模型条目（引 docs/09 §1.4 原句） | 实现现状 | 判定 |
|---|---|---|
| 1. `TcpListener::bind("127.0.0.1:0")`；不绑定 `0.0.0.0`/IPv6。 | `lib.rs:448`：`TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))`；base_url 由实际端口拼为 `http://127.0.0.1:{port}`（`lib.rs:452`），无地址可配置覆盖的入口 | 合规 |
| 2. token：`OsRng` 128-bit，base64url；注册表内存；不持久化；不写日志。 | 生成见 `lib.rs:241`（uuid v4 simple hex，122 随机位）；注册表为内存 `RwLock<HashMap>`（`lib.rs:226`），无持久化；本 crate 内 tracing 事件字段未见 token（token 仅进 `UpstreamStatusEvent`，下游见 B-待-03） | 部分偏离：RNG 为 OS 随机源，但位数（122）与编码（hex）不符声明；内存化、不写日志两点合规（见 B-02） |
| 3. 路径白名单：`/stream/{token}`；其他 404；方法白名单 GET/HEAD；其他 405。 | 仅一条路由 `lib.rs:478`；方法判断 `lib.rs:515-517` 返回 405；未知 token `lib.rs:518-520` 返回 404；无 catch-all 路由。测试：POST→405（`tests.rs:496-497`）、未知 token→404（`tests.rs:486-491`） | 合规（路径变体未测，见 B-待-01） |
| 4. 上游 URL 只来自适配器；`https`、无 userinfo/fragment；代理不跟随重定向。 | 生产校验 `lib.rs:1085` 强制 https；`lib.rs:1101-1105` 拒绝 scheme 不符、缺 host、非空 username、存在 password/fragment；客户端 `Policy::none()`（`lib.rs:456`）。host 未做域名/网段限制 | 部分合规：scheme/userinfo/fragment/重定向四点落地；host 白名单缺失（见 B-04） |
| 5. 请求头上限（建议 16 KiB）；URL 长度上限；拒绝超大 Range/非法头。 | 本 crate 未见显式头大小、URL 长度、Range 数值预检；`range_bounds`（`lib.rs:208-223`）解析失败后原始 Range 头仍透传上游（`lib.rs:620-622`）；底层默认限制未核实 | 偏离/未实现（见 B-待-02） |
| 6. 响应头白名单：`Content-Type`、`Content-Length`、`Content-Range`、`Accept-Ranges`、`Last-Modified`、`ETag`；剥离 `Set-Cookie`、`Location`、`Content-Disposition`。 | 白名单制复制，名单见 `lib.rs:741-752`（`CONTENT_RANGE/ACCEPT_RANGES/LAST_MODIFIED/ETAG/CONTENT_LENGTH/RETRY_AFTER`）；`Set-Cookie`/`Location`/`Content-Disposition` 均不在名单内，不会被复制；`Content-Type` 强制取 descriptor 声明值（`lib.rs:753-755`） | 基本合规：敏感剥离落地；额外放行上游 `Retry-After`（`lib.rs:747`），§1.4 白名单未列该项，属低风险放行 |
| 7. CORS：只允许 Tauri origin；不使用 `*`；不启用 credentials。 | `lib.rs:1159-1165` 显式匹配四个 origin 字符串后回显；无 `*`；全文件未设置 `Access-Control-Allow-Credentials`；测试断言恶意 origin 不返回 ACAO（`tests.rs:327-334`） | 基本合规：未用 `*`、无 credentials；名单内含两个 dev 源且未按构建 profile 区分（见 B-05） |
| 8. 并发 4、单流 8 MiB、总 32 MiB、空闲 30s；超限 429/拒绝，不无限排队。 | 并发信号量 `Semaphore::new(limits.max_concurrent)`（`lib.rs:472`），`try_acquire_owned` 失败立即 429 + `Retry-After: 1`（`lib.rs:578-587`）；空闲 30s（`lib.rs:46`），清理任务 5s 节拍（`lib.rs:492`）；默认单流 64 MiB、总 128 MiB（`lib.rs:44-45`）；计数方式为收到 chunk 后边读边累计（`lib.rs:844-865`），不前置核对 Content-Length | 部分偏离：并发、空闲、不排队合规；字节预算数值偏离声明（见 B-06）；缓存窗口不计入总预算（见 B-03） |
| 9. 客户端断开/释放 → abort 上游；退出 shutdown 全部。 | `release` 移除条目并 cancel（`lib.rs:407-411`）；`shutdown` cancel 全部并清空注册表（`lib.rs:430-438`）；release 中止活动流有测试（`tests.rs:616-643`）。纯客户端断开时，`PrefetchGuard::drop` 仍 spawn 后台预取（`lib.rs:988-1008`），预取循环仅在 URL 切换间检查 cancel（`lib.rs:1023`） | 部分偏离：release/shutdown 合规；纯断开未完全 abort，存在后台续拉（见 B-01） |

### 5. 本次未覆盖

**没读的文件（为闭合数据流只读打开的范围外文件）**

- `crates/app/src/events.rs`（全文）：确认 `UpstreamStatusEvent.token` 流入 `ProxyEventSink::on_status` 后转交 `PlaybackEventSink::stream_error`；其下游（Tauri 命令、前端事件、日志脱敏）未继续追踪。
- `crates/app/src/service.rs:120-183`、`888-896`：确认 `prepare_playback` 经 `to_upstream` 把适配器产出的 `AudioStreamDescriptor` 交给 `proxy.register`/`register_loopback`；适配器侧 URL/headers 的生成与校验不在本模块范围。
- `crates/stream-proxy/Cargo.toml`：确认依赖与 uuid feature（仅 v4）；未读 `Cargo.lock`，uuid 具体补丁版本未核实。
- 未读：`crates/adapters` 全部、`src-tauri` 除 `cache.rs` 外文件、`src/` 前端播放器对 `release_stream` 的调用时机、底层 axum/hyper/reqwest/uuid crate 源码。

**没验证的假设**

- 假设 uuid v4 在本平台经 getrandom 接入操作系统 CSPRNG，未读 uuid crate 源码确认其在 Windows 上的随机源实现。
- 假设 axum 对百分号编码分段、`//`、尾斜杠按精确分段匹配，编码变体不会命中 `/stream/{token}`（B-待-01）。
- 假设客户端断开连接时 axum 会 drop 响应体流，进而触发 `ActiveGuard`/`PrefetchGuard` 的 Drop；该 Drop 链路由静态阅读推断，未在运行时实测。
- 假设 app 层在切歌/退出时会调用 `release_stream`；本 crate 测试中 `release_stream` 仅出现在 `crates/app/src/service/tests.rs:509`，生产调用时机未核实。
- `src-tauri/src/cache.rs` 的 `local_data_dir` 入参来源未追踪；本函数只把固定字面量子目录名拼到该路径后，未见调用方传入用户可控片段。

**没跑的命令**

- 未执行 `cargo build` / `cargo test` / `cargo clippy` / `cargo fmt`；未运行代理或 mock 上游实测畸形请求。
- 未读 `Cargo.lock` 核对依赖版本；未做网络抓包验证实际上游请求/响应头。
- 未执行任何 git 写操作；未安装或更新任何工具。

**提示词表述偏差记录**

- 提示词称 `tests.rs` 为 779 行，实测文件末尾为 853 行；§1.4 提示词称「八个要点」，实测文档为 9 条 bullet（本报告 §4 按 9 条逐条对照）。
- `src-tauri/src/cache.rs` 审查结论：仅对固定白名单子目录（`Cache`/`Code Cache`/`GPUCache`/`Media Cache`）做 `remove_dir_all`，重试 5 次、失败仅收集 warning；未发现路径穿越、符号链接跟随或扩大删除范围的问题；该文件不涉及代理 HTTP 面。

### 收尾自检

- [x] 每条 S1/S2 都有 `路径:行号` 和原样摘录（B-01 为 S2，位置与摘录见 §1；本报告无 S1）
- [x] 没有一条是纯风格问题（§3 冗余条目单列，不进安全清单）
- [x] 没有把设计意图白名单里的行为当漏洞（loopback 绑定、仅 GET/HEAD、前端不传 URL、响应 no-store 等均按合规或 §4 对照处理）
- [x] 第 5 节不为空（未读文件 / 未验证假设 / 未跑命令三项均有内容）
- [x] 所有行号都来自实际 Read 到的内容，没有估算
