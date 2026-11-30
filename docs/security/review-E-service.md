# 模块 E：应用服务层 防御性审查报告

- 审查对象：`crates/app`（应用服务编排层）
- 审查方式：静态只读；未运行 build / test / lint / format；未做任何 git 写操作
- 基线声明：`crates/stream-proxy`、`crates/adapters`、`crates/storage` 三个 crate 正在被主智能体修改，本轮不评判其实现；引用其接口时只引签名/行为并标注「基线可能变动」。`src-tauri/src/main.rs` 的完整性检查（`integrity_check`）相关部分属待改区，本轮不判定。

## 审查文件清单与实测行数

| 文件 | 本次 Read 实测行数 | 读取状态 |
|---|---|---|
| `crates/app/src/lib.rs` | 5 行（1–5） | 整文件读完 |
| `crates/app/src/events.rs` | 33 行（1–33） | 整文件读完 |
| `crates/app/src/service.rs` | 899 行（1–899） | 整文件读完，末行为 `#[cfg(test)] mod tests;` |
| `crates/app/src/service/tests.rs` | 955 行（1–955） | 整文件读完，仅用于确认并发场景覆盖情况 |

参考文档（非审查范围，仅用于时序/错误模型核对）：

| 文件 | 本次 Read 实测行数 | 读取状态 |
|---|---|---|
| `docs/05-architecture.md` | 237 行（1–237） | 整文件读完 |
| `docs/08-sequences.md` | 384 行（1–384） | 整文件读完 |
| `crates/core/src/error.rs` | 173 行（1–173） | 整文件读完，仅核对 `AppError` 序列化形状 |

### 0. 结论摘要

| S1 | S2 | S3 | S4 | 高置信 | 待确认 |
|---|---|---|---|---|---|
| 0 | 0 | 0 | 6 | 2 | 8 |

本轮未发现 S1/S2 级问题。app 层未发现跨 `await` 持有 `std::sync::Mutex`、未发现凭据/上游 URL 进入错误消息或事件载荷；主要问题集中在错误被静默吞掉、锁中毒被忽略、token 释放无 app 层兜底，均为 S4 级防御性缺陷。

### 1. 发现清单

| 编号 | 级别 | 类别 | 位置 | 问题 | 原文摘录（≤3 行，用 `<br>` 分行） | 触发条件 | 影响 | 建议修复 | 置信度 |
|---|---|---|---|---|---|---|---|---|---|
| E-01 | S4 | 健壮性缺陷 / 错误吞噬 | `crates/app/src/service.rs:307-315` | `import_cookie` 中 `check_auth` 的失败被 `Err(_) => None` 静默丢弃，服务层既不向上返回错误，也不记日志；最终以 `Ok(AuthStatus { stored: true, is_login: None })` 返回前端。与 `docs/08-sequences.md` §7 规则「已存 Cookie 但 nav 网络失败：保留 Cookie，返回 `NETWORK_ERROR`」不一致。 | `let check = match self.adapter.check_auth().await {`<br>`    Ok(check) => {`<br>`        if let Ok(mut guard) = self.last_auth.lock() {` | Cookie 已写入凭据库后，随后的 nav 登录态探测因网络超时/DNS 失败/上游 5xx 返回 `Err`。 | 前端拿到 `stored=true`、`is_login=None`，无法区分「未登录/Cookie 无效」与「网络探测失败」；用户可能误判为 Cookie 无效而重复导入；该失败在服务层无任何留痕。 | 探测失败时区分「网络类错误」与「未登录」：网络类错误按 §7 规则向上返回 `NETWORK_ERROR`（保留已存 Cookie），并在 debug 日志记录错误码；不要与 `is_login=None` 混在同一成功返回里。 | 中（app 层数据流已读全；`check_auth` 返回的错误类型与码值来自 adapters，基线可能变动） |
| E-02 | S4 | 健壮性缺陷 / 错误吞噬 | `crates/app/src/service.rs:460-464` | `qr_login_poll` 在扫码确认、Cookie 已入库后，再次调用 `check_auth`；该调用失败被 `if let Ok(check) = ...` 静默忽略，无日志，`last_auth` 不更新。 | `if let Ok(check) = self.adapter.check_auth().await {`<br>`    if let Ok(mut guard) = self.last_auth.lock() {`<br>`        *guard = Some(check);` | 扫码确认成功、Cookie 已 `set_cookie` 后，紧接着的 `check_auth` 网络失败。 | 前端只收到 `QrLoginPoll { status: Confirmed }`；本地登录态缓存停留旧值或 `None`，个人中心/登录态展示滞后；探测失败无记录，后续排查无法区分是缓存陈旧还是网络问题。 | 与 E-01 同一处理口径：探测失败时记录 debug 日志（错误码，不含 Cookie），并决定是否向前端回传一个「登录态待确认」的状态；不要静默丢弃。 | 中（同 E-01，adapter 错误码基线可能变动） |
| E-03 | S4 | 健壮性缺陷 / 错误吞噬 | `crates/app/src/service.rs:682-692` | `prepare_remote_state` 读取本地观看记录作为回写进度种子，失败被 `.ok()` 丢弃，种子按 `0` 处理；打破了本模块注释声明的「只增不减、防止回看把网页端进度改小」防护前提。 | `    .watch_records(WATCH_LIMIT as u32)`<br>`    .await`<br>`    .ok()` | 本地 SQLite 在 `record_playback_progress` 路径上瞬时读取失败（锁忙/迁移中/短时 IO 错误）。 | 回写基线 `last_position_secs` 从 0 起算；首次自动上报可能以一个小于网页端已看到进度的位置发往 B 站。是否真的把网页进度改小，取决于远端上报接口是否自行取最大值（未验证，见待确认 T-05）。 | 种子读取失败时记录 warn 日志；在基线未知时跳过本次自动远端上报（而不是按 0 基线放行），待下次成功读到记录后再上报。 | 中（app 层吞错行为已读全；远端接口语义未读） |
| E-04 | S4 | 健壮性缺陷 / 锁中毒被忽略 | `crates/app/src/service.rs:292,309,329,341,364,386,423,431,434,461,519,547,646,657,677,693,718,736,744,765,806,813` | 全部 `std::sync::Mutex` 取锁都用 `.lock().ok()` / `if let Ok(...)` 丢弃 `PoisonError`；一旦某把锁因持锁期间 panic 中毒，后续访问按 `None`/缺省值静默继续，而不是显式失败。 | `let last = self.last_auth.lock().ok().and_then(\|guard\| guard.clone());`<br>（同类写法遍布 `last_auth`/`last_profile`/`last_watch_sync`/`remote_reports`/`aid_cache`/`pending_report` 六把锁） | 任一持锁区间内发生 panic 使锁中毒（当前持锁区间均为短操作，本轮未在本 crate 内观察到 panic 路径）。 | 中毒后缓存态按缺省值继续：例如 `last_auth` 视为未登录、`pending_report` 视为无待上报、`remote_reports` 节流状态丢失；问题被推迟到更晚的功能异常才暴露，现场不可读。 | 统一在取锁处保留中毒诊断（至少 warn 日志记录是哪把锁中毒）；或在确认持锁区间永不 panic 的前提下，注释明确 `.ok()` 的前提。 | 低（中毒触发前提未在本 crate 内观察到；列为待确认 T-08） |
| E-05 | S4 | 健壮性缺陷 / 资源配对 | `crates/app/src/service.rs:133-183`（注册路径 150-167；释放路径 179-183） | `AppService` 不持有「当前已注册 token」字段（字段表见 23-43 行）；`prepare_playback` 每次调用都向代理新注册一条，旧 token 是否释放完全依赖前端回调 `release_stream`。app 层没有「新 prepare 前兜底释放上一条」的配对逻辑。 | `pub fn release_stream(&self, token: &str) {`<br>`    if let Some(proxy) = &self.proxy {`<br>`        proxy.release(token);` | 前端未先释放旧 token 就再次 `prepare_playback`（前端竞态、异常中断、页面状态丢失），或用户中途放弃播放。 | 在 app 层视角，代理注册表条目可能只增不减；兜底回收依赖 stream-proxy 侧空闲超时（stream-proxy 正在修改，基线可能变动，本轮未读其回收实现）。若代理回收间隔较长，窗口内并发条目/内存占用高于设计上限。 | app 层记录当前有效 token，在新 `prepare_playback` 成功返回前对旧 token 做 best-effort 释放；或在服务层启动一个与 AppService 同生命周期的回收兜底。注意：当前设计把播放器状态机放在前端（`docs/05-architecture.md` §3.3），此条属边界内的纵深防御缺失，不是实现违规。 | 高（app 层字段与方法已读全；proxy 回收行为未读，见 T-06） |
| E-06 | S4 | 设计偏离 / 错误码映射 | `crates/app/src/service.rs:843-850` | `get_track` 查不到曲目时返回 `VideoNotFound`；`docs/08-sequences.md` §3 第 3 步标注曲目不存在应为 `STORAGE_ERROR/曲目已变化`。 | `    .map_err(\|_\| AppError::new(ErrorCode::InternalError))??`<br>`    .ok_or_else(\|\| AppError::new(ErrorCode::VideoNotFound))` | 前端传入一个本地库中已不存在的 `track_id`（曲目被清理、库切换、ID 过期）。 | 前端按 `STORAGE_ERROR` 分支展示的「本地数据读取失败」类恢复提示不会触发；实际展示「视频不存在或链接有误」，错误归类与时序设计不符，用户恢复路径误导。 | 与适配器/前端约定曲目缺失的稳定错误码（曲目已失效 vs 视频不存在分开），并在 service 层按该码返回；或修订时序文档对齐现状。 | 高（代码与时序文档均已读） |

### 1a. 七个必答问题逐条答复

**Q1 锁与 await：是否跨 `await` 持有 `std::sync::Mutex`？**
无问题。`service.rs:3` 引入的是 `std::sync::Mutex`。逐处核对六把锁（`last_auth`/`last_profile`/`last_watch_sync`/`remote_reports`/`aid_cache`/`pending_report`）：所有 guard 均在进入下一个 `.await` 之前离开作用域——克隆取走值后立即释放（292、364、519、657、718、806），或在 `if let Ok(mut guard) { ... }` 块内完成写入后释放（309、329、341、386、423、431、434、461、547、646、677、693、736、744、765、813），块内均无 `.await`。未发现 `let guard = mutex.lock(); ... .await` 形式。测试文件中的 `Mutex` 是同步 mock 状态，不在 async 跨 await 路径上。

**Q2 资源配对：prepare 注册与 release 是否严格成对？**
部分符合。注册之前的失败分支均不会留下已注册条目：曲目未找到（134 → `get_track` 报错）、`resolve_audio_stream` 失败或二次过期（135、141、147）、代理不可用（150-153）都在 `proxy.register` 之前返回；`register` 成功后到构造 `PlaybackSource`（168-176）之间无 fallible 操作。已注册 token 的释放完全依赖前端调用 `release_stream`（179-183），app 层不记录当前 token，异常放弃时无 app 侧兜底（见 E-05）；代理侧空闲回收行为属 stream-proxy crate，基线可能变动（T-06）。

**Q3 状态机：并发两次 `prepare_playback` 会发生什么？**
app 层无当前 track/token 状态，两次并发调用各自走 `get_track` → `resolve_audio_stream`（含一次过期重试）→ `proxy.register`，互不阻塞、不读写共享可变状态，app 层不存在 check-then-act 写竞态。两条独立 token 都会返回给调用方；是否释放旧 token 属于前端播放器状态机职责（`docs/05-architecture.md` §3.3），app 层不拦截。tests.rs 中无并发 `prepare_playback` 用例（见 §5 覆盖说明）。

**Q4 错误映射：`AppError` 序列化给前端携带什么？是否透出上游 URL/正文/内部路径？**
app 层构造错误一律 `AppError::new(ErrorCode::...)`，全文件未调用 `with_message`，未把上游 URL、响应正文、内部路径拼进消息。`AppError` 序列化字段为 `code` / `message` / `retryable` / `retry_after_ms` / `trace_id`（`crates/core/src/error.rs:65-71`），`message` 来自 `ErrorCode::message()` 的静态中文串（error.rs:33-60、77），无 `detail` 字段。经 `?` 透传的 adapter/store 错误保持其原始 `AppError`（如 102、135、141、301、302、340、450、455 等）；这些错误的 `message` 是否脱敏属 adapters/storage crate 范围，基线可能变动，本轮不判定（T-02）。

**Q5 事件：emit 载荷是否含 Cookie/其他敏感值？是否会重复注册监听器？**
`events.rs` 向前端透出的载荷为 `token: &str` + `code: ErrorCode` + `upstream_status: Option<u16>`（events.rs:7、31），不含 Cookie、响应正文或完整 URL；`token` 是前端已持有的不透明代理能力 token。事件映射：`ExpiredOrForbidden`/`NotFound` → `StreamExpired`，`RangeNotSatisfiable`、`RateLimited`、`UpstreamServerError` → 对应码（events.rs:22-29）。监听器注册点在 `src-tauri/src/main.rs:255`，本轮未逐行读其上下文，是否存在重复注册导致监听器堆积属待确认（T-03）。

**Q6 后台任务：自动播放下一首/预取等后台任务是否有取消机制？退出时是否被终止？**
app crate 内未发现 `tokio::spawn` 常驻任务；异步存储访问全部走 `spawn_blocking` 短任务（105、119、127、187、194、838、846），随命令调用结束回收。自动下一首的决策与定时器在前端播放器；app 层无预取/后台刷新任务，与 `docs/09-nonfunctional-design.md` §2「不预取；不轮询」一致。退出兜底上报 `flush_watch_report`（654-670）由主进程生命周期调用；调用点在 `src-tauri/src/main.rs:376`（仅 grep 到），其退出接线上下文本轮未读（T-07）；`main.rs` 完整性检查相关部分为待改区，本轮不判定。

**Q7 错误吞噬：是否有 `let _ = ...` 或 `.ok()` 静默吞掉失败，导致「成功但空数据」？**
发现四处，见 E-01、E-02、E-03、E-04。另有两处属设计内跳过，不计问题：`report_remote` 中 `SourceUnsupported` 分支空实现（781，平台不支持），`AuthRequired`/`AuthExpired` 分支记 debug 后跳过（782-790，未登录不上报）。全文件未出现字面 `let _ = ...` 丢弃返回值。

### 2. 待确认

| 编号 | 位置 | 疑问 | 验证方法 |
|---|---|---|---|
| T-01 | `crates/app/src/service.rs:888-896`（`to_upstream`） | app 层把 `descriptor.headers` 原样交给 `UpstreamDescriptor`，未在 app 层校验是否含 `Cookie`/`Authorization`；按 `docs/09-nonfunctional-design.md` §1.3「代理注册时拒绝」，拒绝点应在 stream-proxy 注册路径。该校验是否确实存在于代理侧？（stream-proxy 正在修改，基线可能变动） | 读 stream-proxy `register`/`register_loopback` 实现，确认注册时遍历 headers 拒绝 `Cookie`/`Authorization`（大小写/格式化变体）；并核对 adapter 构造 descriptor 时是否已剥离。 |
| T-02 | `crates/app/src/service.rs:102,135,141,301,302,340,450,455` 等 `?` 透传点 | adapter/store 返回的 `AppError.message` 是否可能携带上游 URL、签名 query、响应正文或内部路径；app 层透传前未做二次脱敏。（adapters/storage 正在修改，基线可能变动） | 通读 adapters 错误映射与 storage 错误构造，检查 `with_message`/`{0}` 插值是否拼接 URL、body、路径；对照 09 §2 日志/错误脱敏清单。 |
| T-03 | `src-tauri/src/main.rs:255`（`ProxyEventSink::new(event_sink)` 接线点） | 事件 sink 是否在每次窗口重建/重连时重复注册，导致前端监听器堆积；`PlaybackEventSink` 实现的 emit 是否过滤敏感字段。本轮未读 main.rs 该段。 | 读 main.rs 事件注册与 `TauriEventSink` 实现，确认 sink 只注册一次、emit 载荷仅含 token/code/status。 |
| T-04 | `crates/app/src/service.rs:602-605,617-634` | `title`/`author`/`cover_url` 来自前端 IPC，app 层仅 trim/空串过滤，未做长度上限与 URL scheme 校验即落库；是否由 storage 长度约束或前端渲染转义兜底。（storage/前端未读） | 核对 storage schema 列长与前端 `WatchRecord` 渲染方式（img src 绑定、文本节点渲染）；确认无 `javascript:`/超长字段入口。 |
| T-05 | `crates/app/src/service.rs:702-800`（`report_remote`） | E-03 中种子读失败按 0 起算，是否真会把网页端已看到的进度改小，取决于 B 站进度上报接口是否自行取最大值；该语义属 adapters/远端行为，未验证。 | 结合 adapters 上报实现与 S2/S6 故障注入记录确认远端取值规则；若远端不取 max，E-03 升级为 S3。 |
| T-06 | `crates/app/src/service.rs:179-183,111-115` | 代理侧空闲 30s 回收、客户端断开 abort 上游、退出 `shutdown` 清空注册表的实际行为；app 层只调用 `proxy.release(token)` / `proxy.shutdown()` 签名。（stream-proxy 基线可能变动） | 读 stream-proxy 注册表与回收任务实现，确认未释放 token 的回收上限与退出清空语义。 |
| T-07 | `src-tauri/src/main.rs:376` | `flush_watch_report` 在退出生命周期中的调用时机：是否在代理 shutdown/DB 关闭之前执行、是否 best-effort 吞错。本轮仅 grep 到调用行，未读上下文；同文件 `integrity_check` 调用/注册属待改区，不判定。 | 读 main.rs 退出处理段，确认 flush 先于 store close 与 proxy shutdown；错误是否被记录。 |
| T-08 | `crates/app/src/service.rs` 全部锁取零点 | 锁中毒在本 crate 内是否存在可达的 panic 持锁路径（guard 区间内解包/索引越界/整数 panic）；本轮静态阅读未发现，但未运行测试或 fuzz。 | 在不改动源码前提下，复核每处 guard 区间内是否有 `unwrap`/索引/除法等 panic 操作；确认后 E-04 可降级或关闭。 |

### 3. 冗余与死代码

| 位置 | 类型（未使用导出 / 死分支 / 重复实现 / 冗余依赖） | 依据 |
|---|---|---|
| `crates/app/src/service.rs:89-99`（`new_with_loopback_media`、`allow_loopback_media`） | 调试夹具，不计冗余 | `#[cfg(debug_assertions)]` 编译期隔离，release 构建不参与；仅供本地 mock E2E harness 使用，属设计内测试入口。 |
| 其余 | 无确证项 | 本 crate 四个文件内未发现恒真/恒假分支、未使用导出或重复实现；`AppService` 各 pub 方法与 `src-tauri` 命令的完整对应关系未逐命令核对（commands.rs 未全读），不据此判定未使用导出。 |

### 4. 与威胁模型 / 时序的偏差

| 威胁模型条目（引 docs/09 §1.1 / docs/08 原句） | 实现现状 | 判定 |
|---|---|---|
| 09 §1.1「Cookie 泄漏到日志/DB/前端」：「OS 凭据库；不写 DB/日志/前端持久化；统一脱敏；测试哨兵」 | app 层日志仅记录 `bvid`/`page_no`/`progress_secs`/`code`（service.rs:660-665、774-779、785-789、792-797、821-825），未在日志/DB/返回值中出现 Cookie 字符串；Cookie 只经 `SecretCookie` 进出 vault（302、455）。 | 符合（adapter 日志脱敏层不在本轮范围）。 |
| 09 §1.3「媒体代理的 `UpstreamDescriptor.headers` 禁止 `Cookie`/`Authorization`；代理注册时拒绝。」 | app 层 `to_upstream` 把 headers 原样透传（service.rs:888-896），未在 app 层做头校验；按设计拒绝点位于代理注册时。 | 边界一致，校验归属 stream-proxy（基线可能变动），见 T-01；app 层不重复实现不构成偏差。 |
| 09 §1.1「前端被注入/误用代理」：「前端不能传目标 URL；只能拿注册 token；代理不解析用户 URL」 | `prepare_playback` 入参仅 `track_id`（133）；上游 URL 来自 adapter descriptor，app 层未从前端口径接收 URL；返回给前端的是 `stream_token`/`stream_url`（168-176）。 | 符合。 |
| 09 §2「播放：每次解析流；不后台刷新；不预取；不轮询。」 | app crate 无 `tokio::spawn` 常驻任务、无预取逻辑；历史同步有 1 小时节流（516-530），播放进度上报有 60 秒节流（723）。 | 符合。 |
| 08 §3「A->>A: 校验 headers 无 Cookie/Authorization」（时序第 5 步，register 之前） | service.rs 在 descriptor → upstream（155、888-896）路径上未见 headers 校验动作；与 09 §1.3 对照，拒绝点被设计放在代理侧。 | 偏差待确认：时序图画在 app 服务侧，设计文档写在代理注册侧；以 T-01 验证结果为准。 |
| 08 §7 规则「已存 Cookie 但 nav 网络失败：保留 Cookie，返回 `NETWORK_ERROR`；不自动删除。」 | `import_cookie` 探测失败返回 `Ok(AuthStatus { stored: true, is_login: None })`，未向上抛 `NETWORK_ERROR`（307-320）。 | 偏差（E-01）；同段时序图把 `check_auth` 标注为「可选」（08:261），文档内部口径不一致，需确认以规则条目还是图为准。 |
| 08 §3「alt 不存在：S-->>A: None；A-->>U: STORAGE_ERROR/曲目已变化」（时序第 3 步） | `get_track` 返回 None 时映射 `VideoNotFound`（849）。 | 偏差（E-06），错误码归类与时序设计不符。 |
| 08 §6「旧 token 立即释放；新 token 独立。」/ §5「切歌/停止必须先释放旧 audio 与旧 token；不得重叠播放。」 | app 层提供 `release_stream` 与 `prepare_playback` 两个独立命令，不持有旧 token 句柄，无法在服务层保证「先释放旧的再注册新的」。 | 与设计边界一致（状态机在前端）；app 层无兜底，见 E-05。 |
| 08 §10 关闭流程「T->>P: shutdown（abort 全部上游）」 | `AppService::shutdown` 调用 `proxy.shutdown().await`（111-115）；退出 flush 调用点在 main.rs（T-07）。 | app 层签名符合；退出接线上下文未读，不判定。 |

### 5. 本次未覆盖

**未读 / 未逐行读取的文件与假设**

- `crates/stream-proxy`、`crates/adapters`、`crates/storage`：本轮明确不在审查范围。报告中凡涉及 token 回收、headers 拒绝、adapter 错误脱敏、storage 长度约束之处，均标注「基线可能变动」，未对其实现下结论。
- `crates/core`：仅整文件读取 `error.rs`（173 行）核对 `AppError` 形状；core 其余模块（trait 定义、Track 类型、`now_ms` 等）未读，服务层对这些类型的假设（字段语义、`Option` 含义）未逐一验证。
- `src-tauri/src/commands.rs`：仅 grep 到 `prepare_playback`（48-52）、`release_stream`（56-57）两个命令签名与透传，未逐行读参数校验与错误包装。
- `src-tauri/src/main.rs`：仅 grep 到 sink 接线（255）、命令注册（327-328）、`flush_watch_report` 调用（376）；未逐行读。该文件 `integrity_check` 调用/注册部分为待改区，本轮不判定。
- `src`（前端）：未读；前端播放器状态机、是否释放旧 token、事件监听重复注册、错误文案分支均不在本轮证据内。
- `docs/09-nonfunctional-design.md`：仅读取 §1.1–§1.4（10–54 行）并 grep 其余条目；§2 之后的性能/缓存/测试章节未整文件阅读。

**读到第几行停下 / 截断核对**

- `service.rs`：读到第 899 行（`#[cfg(test)] mod tests;`），文件结束标记紧随其后，未截断。预扫提示称 842 行，本次实测 899 行，以本次 Read 为准；差异原因未核实（可能预扫后文件有改动）。
- `events.rs`：读到第 33 行结束；预扫提示 28 行，实测 33 行。
- `lib.rs`：读到第 5 行结束；预扫提示 4 行，实测 5 行。
- `tests.rs`：读到第 955 行结束；预扫提示 840 行，实测 955 行。
- `docs/05-architecture.md`：读到第 237 行结束；预扫提示 181 行，实测 237 行。
- `docs/08-sequences.md`：读到第 384 行结束；预扫提示 339 行，实测 384 行。

**未验证的假设**

- 假设 adapter/store 经 `?` 透传的 `AppError` 消息已脱敏；未读其错误构造代码（T-02）。
- 假设代理侧在注册时拒绝含 `Cookie`/`Authorization` 的 headers；未读 stream-proxy 实现（T-01、T-06）。
- 假设 `report_history_progress` 远端取值规则不影响本地判定；未验证远端是否取最大值（T-05）。
- 假设退出时 `flush_watch_report` 在 DB 关闭与代理 shutdown 之前被调用；未读 main.rs 退出段（T-07）。
- 假设 app 层各 pub 方法均有对应 Tauri 命令暴露；未逐命令核对 commands.rs，不排除存在未使用导出。

**未跑的命令**

- 未执行 `cargo build` / `cargo test` / `cargo clippy` / `cargo fmt --check` / `cargo tree`。
- 未运行任何只读 git 历史命令（`git log`/`git show`）；未核对工作区改动与基线差异。
- 未启动应用、未做网络故障注入、未观察代理实际行为。

**tests.rs 并发场景覆盖确认**

- 955 行测试全部为顺序调用的 `#[tokio::test]`/`#[test]`；未在测试内 `tokio::spawn` 并发发起同一命令，未覆盖：并发两次 `prepare_playback`、并发 `record_playback_progress`、缓存代次竞争、锁中毒、事件 sink 重复触发。现有覆盖：过期流一次重试与二次拒绝（497-515）、Cookie 生命周期与探测失败保留（530-584）、账号档案缓存与换号清理（645-687、690-714）、扫码登录状态（725-766）、进度只增不减与节流/flush（769-902、876-902）。
- 基线说明：本报告按审查当时的工作区状态采集行号与内容。此后主智能体已修复 B-01/B-03/B-04/C-01/A-02/D-01，并调整了 docs/07、docs/09 的口径，crates/stream-proxy / crates/adapters / crates/storage 及相关文档的行号可能与当前工作区不一致；本报告不对齐重编，也不据此改判任何条目。

### 收尾自检

- [x] 每条 S1/S2 都有 `路径:行号` 和原样摘录（本轮无 S1/S2；S4 条目均含位置与摘录）
- [x] 没有一条是纯风格问题
- [x] 没有把设计意图白名单里的行为当漏洞
- [x] 第 5 节不为空
- [x] 所有行号都来自实际 Read 到的内容，没有估算
