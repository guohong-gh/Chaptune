# Chaptune 防御性代码审查 · 汇总与收口

- 审查对象：`F:\vibeCoding\Chaptune` 工作区（Tauri 2 + React 19 + Rust workspace），Rust ≈ 11k 行、前端 ≈ 5k 行
- 审查方式：10 个模块由子智能体**逐文件静态只读**审查；未安装任何 SAST/SCA 工具链，SCA 使用仓库自带 `scripts/rust-osv-audit.mjs` + 锁文件核对
- 审查口径：`docs/security/prompts/00-protocol.md`（S1–S4 分级、证据制四项、设计意图白名单）
- 本文件是收口件：修复台账、未修队列、系统性问题、SCA 裁决、规则草案、必补测试、基线与局限

---

## 1. 总览

| 模块 | 单元 | 代码量 | S1 | S2 | S3 | S4 | 报告 |
|---|---|---|---|---|---|---|---|
| A | 认证与凭据 | 1.4k | 0 | 0 | 1 | 5 | `review-A-auth.md` |
| B | 本地流代理 | 1.9k | 0 | 1 | 2 | 3 | `review-B-stream-proxy.md` |
| C | B 站适配层 | 2.5k | 0 | 0 | 1 | 3 | `review-C-adapters.md` |
| D | 本地存储 | 1.6k | 0 | 0 | 1 | 4 | `review-D-storage.md` |
| E | 应用服务层 | 1.7k | 0 | 0 | 0 | 6 | `review-E-service.md` |
| F | Tauri 宿主与 IPC | 1.9k | 0 | 0 | 3 | 5 | `review-F-tauri-host.md` |
| G | 前端壳层 | 2.3k | 0 | 0 | 4 | 4 | `review-G-frontend-app.md` |
| H | 浏览列表视图 | 1.9k | 0 | 0 | 0 | 5 | `review-H-frontend-views.md` |
| I | 播放/账户/对话框 | 1.6k | 0 | 0 | 1 | 6 | `review-I-frontend-ui.md` |
| J | 供应链与配置 | 0.4k + 锁文件 | 0 | 0 | 1 | 2 | `review-J-supply-chain.md` |
| **合计** | | **≈ 17k** | **0** | **1** | **14**（去重 13） | **43** | 10 份 |

另记录 41 条「待确认」：运行期行为、仓库外信息（tauri registry 内容、上游接口语义）或需实测才能定性的观察项。它们不参与分级，逐条写在各自报告 §2。

结论：**无 S1**；唯一 S2（B-01 预算旁路）已修；13 条唯一 S3 全部修完（含批 2/3 新增的 8 条）；S4 已修 7 条（含文档口径）。第二轮把「CSP 分离 / capabilities 白名单 / 禁 `dangerouslySetInnerHTML`」做成了 `scripts/config-guard.mjs` 里的可执行断言，并接入 `local-check`。

流程侧记录：批 2/3 的 6 个模块中 5 个首轮通过，H 因 §1 表格列数不合规（协议要求十列）返工一次。事后按编排器的复盘给协议补了三处：摘录里的 `|` 必须转义、自检清单加「§1 每行恰好 10 个分隔单元」、§4 标题前缀约定。

---

## 2. 已修复（本轮）

| 原编号 | 级别 | 位置 | 改动要点 | 回归测试 | 状态 |
|---|---|---|---|---|---|
| B-01 | S2 | `crates/stream-proxy/src/lib.rs` | `PrefetchGuard::drop` 的预取改为先申请并发额度与字节预算（`PREFETCH_CONCURRENCY = 2`），拿不到就记 `proxy_prefetch_skipped` 直接返回；额度与 budget 随任务同寿命持有。保留「断开也预取」的原产品意图，只堵预算旁路 | `prefetch_slot_never_bypasses_concurrency_or_byte_budget` | 通过 |
| B-03 | S3 | 同上 | 单 token 缓存窗口 32 MiB → 16 MiB，新增 `MAX_ENTRIES = 8`（8 × 16 MiB ≤ 128 MiB 总预算），插入后淘汰 `active == 0` 的最久未访问条目，全忙时允许临时超限 | `registry_evicts_idle_entries_beyond_the_cap` | 通过 |
| B-04 | S3 | 同上 | 注册侧新增 `is_private_host`：拒绝私网/环回/链路本地/未指定地址与 `localhost`、`*.localhost`（含 IPv6 方括号剥离）；不做 DNS 解析 | `rejects_private_and_loopback_hosts_on_registration` | 通过 |
| C-01 | S3 | `crates/adapters/src/bilibili/api.rs` | 抽 `read_body_capped`：`bytes_stream()` 逐块累加、越界即返回 `ApiChanged`；调用点加 `Content-Length` 快路径预检 | `aborts_an_endless_response_body_once_it_exceeds_the_cap` | 通过 |
| A-02 | S3 | `crates/adapters/src/bilibili/url.rs`（`feed.rs`、`auth.rs` 委托） | 新增 `normalize_image_url`：`//`/`http://` → https、强制 https、拒 userinfo/password/fragment、host 必须 `hdslb.com` 或其子域 | `image_url_only_accepts_the_hdslb_host` | 通过 |
| D-01 | S3 | `crates/storage/src/sqlite.rs` | `integrity_check` 下沉到 `from_connection`：`open` 与 `open_in_memory` 都过检，失败上抛 `STORAGE_ERROR`，启动路径按既有逻辑降级为 `UnavailableStore` | `open_rejects_a_database_holding_orphan_tracks` | 通过 |
| A-05 | S4 | `src/components/AuthPanel.tsx` | 提交前清空输入框，`catch` 分支不回填明文 | `AuthPanel`「saves a trimmed cookie and clears the input」 | 通过 |
| A-06 | S4 | `src/components/QrLoginPanel.tsx`（+ 测试 mock） | 二维码改 `QRCode.toDataURL()` + `<img>`，移除 `dangerouslySetInnerHTML` | `QrLoginPanel`「starts a session and renders the QR code」 | 通过 |
| B-05 | S4 | `crates/stream-proxy/src/lib.rs` | CORS 拆成 `tauri_origin`（恒放行）与 `dev_origin`（仅 `cfg!(debug_assertions)` 的 1420 两源） | `forwards_get_head_range_and_cors_without_cache` | 通过 |
| C-04 | S4 | `crates/adapters/src/bilibili/feed.rs`、`report.rs` | bvid 校验统一委托 `url::is_bvid`（严格 12 位、BV + 10 位 ASCII 字母数字） | `video_aid_rejects_input_that_is_not_a_bvid` | 通过 |
| D-05 | S4 | `crates/storage/src/sqlite.rs` | `parse_strategy` 显式列 `single`，未知值记 `storage_unknown_strategy` warn 后降级 | 无新增单测（warn 分支未覆盖 → 见 §7） | 通过 |
| D-02 | S4 | `docs/07-data-model.md` | §3.2 补 v3 `watch_records` DDL（`CHECK`、两索引、`user_version = 3`）与三条说明 | 文档 | 完成 |
| B-06 | S4 | `docs/09-nonfunctional-design.md` | 预算口径改为 4 路 / 单流 64 MiB / 总 128 MiB / 空闲 30s，并说明 8 MiB 会掐断长音频 | 文档 | 完成 |
| F-01 = J-01 | S3 | `src-tauri/tauri.conf.json` | 生产 `csp` 去掉 1420 三源，新增 `devCsp` 承接开发期 HMR；`scripts/config-guard.mjs` 断言生产 CSP 不含 1420 | `node scripts/config-guard.mjs`（已接入 local-check） | 通过 |
| G-01～G-04 | S3 | `src-tauri/src/commands.rs` | 新增 `require_text` / `optional_text`（按字符计，超长拒绝不截断）：歌单名 80、曲目标题 120、观看标题 200 / 作者 100；`record_playback_progress` 的 bvid 走适配层 `is_valid_bvid`，封面只留 hdslb 归一化结果 | `require_text_rejects_blank_and_overlong_values`、`optional_text_normalizes_blank_and_keeps_the_limit`、`cover_url_only_survives_for_the_hdslb_image_host` | 通过 |
| F-02 | S3 | `src-tauri/src/main.rs` | 单实例改「端口 + 握手」：只有回出 `chaptune-single-instance <pid>` 才判定已在运行；端口被别的程序占用时记录并继续启动。`--allow-multiple` / `--mock-e2e` 旁路只在 debug 构建生效 | `probe_recognizes_our_own_instance`、`probe_rejects_a_foreign_listener_on_the_same_port` | 通过 |
| F-04 | S3 | `commands.rs`、`AuthPanel.tsx`、`AccountView.tsx`、`App.tsx`、`lib/api.ts` | `import_cookie` 增 `replace_existing`：已存凭据且未确认则返回错误。前端在已登录时先进入「确认覆盖 / 取消」，确认后才带 `true` 重发 | `AuthPanel`「asks before overwriting a saved cookie」 | 通过 |
| I-01 | S3 | `src/lib/useFocusTrap.ts` + 三个对话框 | 抽 `useFocusTrap`：打开收焦点、Tab/Shift+Tab 首尾回绕、Esc 关闭、卸载把焦点还给原元素 | `RenameDialog`「keeps Tab inside the dialog and closes on Escape」、`AddToPlaylistDialog` 同名用例 | 通过 |

**D-01 的取舍说明**：修在构造入口而不是 `main.rs` 启动分支——`UnavailableStore` 之外任何调用方都拿不到损坏的库，这条路径天然不会再被遗忘。**没有新增 Tauri 诊断命令**：自定义命令不受 capability 约束，新增一个「读库健康状态」的 IPC 面只增加攻击面，不做。

验证：`cargo test --workspace` 143 passed / 0 failed（app 18、adapters 59、core 19、auth-vault 2、storage 13、stream-proxy 17、src-tauri 23、其余 0 测 crate）；`npm test` 84 passed / 17 files；`cargo clippy --workspace --all-targets -- -D warnings` 通过；`node scripts/local-check.mjs quick` 5/5 PASS（config guard + lint + 前端测试 + fmt + clippy）；`npm run build`（tsc + vite）通过。

---

## 3. 未修 · Top 10 队列

**S3 已清零**（批 2/3 新增的 8 条在第二轮全部修完）。剩下的是 S4 与一条供应链升级，按「影响面 × 成本」排序：

| # | 编号 | 级别 | 一句话 | 建议改法 | 预估 |
|---|---|---|---|---|---|
| 1 | RUSTSEC-2026-0459 | 供应链 | `rusqlite 0.32` 的 `bundled` SQLite < 3.54.0，见 §5 | 升 `rusqlite 0.41` + `libsqlite3-sys 0.39`（MSRV 1.88/1.89），或改用系统 SQLite | 3 h |
| 2 | H-03 | S4 | 列表无虚拟化、分页无限追加，前端无条数封顶 | 客户端封顶 + 窗口化渲染 | 2 h |
| 3 | E-01 / E-02 / E-03 / H-04 / D-04 | S4 | 错误吞噬族：`.ok()`、`if let Ok`、`catch {}` 静默丢弃，无留痕。E-01 还和 `docs/08 §7` 的「网络失败返回 `NETWORK_ERROR`」直接冲突 | 统一约定「吞错必须留痕」，E-01/E-02 先按时序文档改错误码 | 2 h |
| 4 | E-05 | S4 | `AppService` 不记录当前 token，异常放弃时无 app 侧兜底释放 | 记录 current token，下次 `prepare` 前 best-effort 释放 | 1 h |
| 5 | G-06 | S4 | `onMediaPause` 的 250 ms `setTimeout` 未保存句柄，cleanup 不清 | 句柄入 ref，cleanup 统一 clear | 20 min |
| 6 | I-06 | S4 | 错误横幅原样渲染 `error.message`，组件层不脱敏；上游是否含 URL/路径仍待确认 | 与 E/F 的结论串起来后，在 `ErrorBanner` 加一次白名单过滤 | 40 min |
| 7 | C-03 | S4 | 音频轨 `baseUrl`/`backupUrl` 只校验 https，未做 host 白名单 | 复用 `normalize_image_url` 的同款 host 判定，允许 `*.bilivideo.com` | 1 h |
| 8 | D-03 | S4 | 观看记录 `title` 等三层都无长度上限（命令层已在 G-04 封顶，存储层仍缺） | 存储层加与命令层一致的上限，防止绕过 IPC 写入 | 40 min |
| 9 | A-03 | S4 | `clear_cookie` 调 `vault.clear()` 后未回读凭据库复核 | 清除后读一次确认条目已消失，失败记 error | 30 min |
| 10 | B-02 | S4 | token 生成是 `uuid v4 simple`（32 hex），与文档一致但无断言 | 加一条断言 token 长度/字符集的测试，防以后改生成方式 | 15 min |

其余 S4（A-01、A-04、C-02、D-06、D-07、E-04、E-06、F-03、F-05～F-08、G-05、G-07、G-08、H-01、H-02、H-05、I-02～I-05、I-07、J-02、J-03）留在各报告原表，按需取用。

---

## 4. 系统性问题

1. **开发期配置与生产共用一个静态文件**：CORS 已在 B-05 修掉（dev 源仅 debug 构建），但 CSP 仍在 `tauri.conf.json` 里一份到底（F-01/J-01）。同一类问题两处只修了一处——说明缺一条「dev-only 开关必须走构建期分支」的约定。
2. **自定义 Tauri command 不受 capability 约束**：`core:default` 只管插件命令，`commands.rs` 里的每个 `#[tauri::command]` 天然对前端全权限。因此**所有入参校验必须在命令层**，而现在大量透传给 service（F-03、G-01～G-04、I-05 同源）。这是本仓库最大的结构性假设，建议写进 `docs/09` 的威胁模型。
3. **错误吞噬没有约定**：app 层六把 `std::sync::Mutex` 全用 `.lock().ok()`（E-04），`check_auth` 失败被 `Err(_) => None`（E-01/E-02），观看记录读取 `.ok()` 后按 0 起算（E-03），前端 `catch` 吞成空数组（H-04）。单条都是 S4，合起来是「故障不可观测」。
4. **前端资源生命周期只增不删**：`feedMetaRef` 无淘汰（G-07）、250 ms 定时器不跟踪（G-06）、列表分页无封顶（H-03）。与 B-03 的注册表无界是同一类思维惯性。
5. **文档与实现漂移**：D-01（实现了但没调用）、D-02（表建了但没写进数据模型）、B-06（文档写 8 MiB、代码是 64 MiB）、E-06（错误码与时序文档不符）。设计文档被当成「写过」而非「对得上」。

---

## 5. 依赖与供应链（SCA）

`node scripts/rust-osv-audit.mjs`：`packages=338 vulnerable=4`。四条 RUSTSEC 逐条裁决（advisory 原文取自 OSV API）：

| Advisory | 包 | 结论 | 依据 | 处置 |
|---|---|---|---|---|
| RUSTSEC-2026-0459 / CVE-2026-119375 | `libsqlite3-sys 0.30.1`（`rusqlite 0.32` `bundled`） | **真实受影响** | 打开 DB 时若同目录存在攻击者写入、页大小不同的 `-wal`，普通查询可能返回进程页缓存里的未初始化字节；本地向量，需受害方打开文件。修复版 `libsqlite3-sys 0.39.0`（SQLite 3.54.0），随 `rusqlite 0.41` 发布 | 升级依赖（Top 10 #6）。当前实际暴露很低：攻击者要能往 `%APPDATA%` 数据目录写 `-wal`，等同同用户代码执行 |
| RUSTSEC-2026-0592 / GHSA-hrj5-67jp-wqp9 | `url 2.5.8` | **不可达** | `Url::origin()` 对嵌套 `blob:` 递归导致栈溢出（进程 abort），2.5.9 修。仓库全量检索 `.origin()` 调用 = 0 | 随下次依赖更新升到 2.5.9，不单列 |
| RUSTSEC-2026-0594 / GHSA-8wcq-xq25-7fhm | `cookie 0.18.2` | **不适用** | 仅 Unix `fork()` 后在 fork 线程上用私有 Cookie（`PrivateJar`）才复用 nonce；Windows 不受影响，且本仓库不用 `PrivateJar` | 不处理 |
| RUSTSEC-2026-0543 | `chrono 0.4.45` | **信息性** | unmaintained（全版本），非漏洞。仓库无 `chrono::` 直接引用，属传递依赖 | 记录维护风险，不处理 |

供应链信任点（J-03）：Cargo 走 `rsproxy.cn` 镜像、npm 399 条 `resolved` 全部指向 `registry.npmmirror.com`。现有保护只有锁文件的 checksum/integrity，未配置注册表签名。建议保持锁文件入库，发布构建前用官方 registry 复校一次。

冗余依赖（J-02）：`chaptune-core` 声明了 `async-trait` 与 `thiserror` 但零引用，可直接删（未修，属 S4）。

---

## 6. Semgrep 规则草案

本轮没装 Semgrep（用户明确否掉工具链路线）。以下规则是给「以后如果接入」用的最小集合，覆盖本轮命中最多的形态；不接入也不影响本报告结论。

```yaml
rules:
  - id: chaptune-rust-mutex-lock-ok
    languages: [rust]
    severity: WARNING
    message: 取锁吞掉 PoisonError（E-04 同族）；要么记日志，要么注释写明持锁区间不会 panic
    pattern: $M.lock().ok()

  - id: chaptune-rust-command-string-without-limit
    languages: [rust]
    severity: ERROR
    message: tauri command 的 String 入参必须在命令层做长度/空白校验（G-01~G-04 同族）
    patterns:
      - pattern-inside: |
          #[tauri::command]
          fn $F(..., $X: String, ...) -> $R { ... }
      - pattern-not-inside: |
          fn $F(...) { ... require_text($X, ...) ... }
    # 说明：Semgrep 做不了可靠数据流，这条只能当「提示」用，需人工复核

  - id: chaptune-ts-dangerously-set-inner-html
    languages: [typescript, tsx]
    severity: ERROR
    message: 禁止 dangerouslySetInnerHTML（A-06 已修，防回归）
    pattern: <$EL dangerouslySetInnerHTML={...} />

  - id: chaptune-ts-inner-html-assign
    languages: [typescript, tsx]
    severity: WARNING
    message: 直接写 innerHTML 等同 XSS 面，改用 React 文本插值
    pattern: $EL.innerHTML = $X

  - id: chaptune-config-dev-origin-in-csp
    languages: [json]
    severity: ERROR
    message: 生产配置不得出现 1420 开发源（F-01/J-01）
    pattern-regex: '"(http|ws)://(localhost|127\.0\.0\.1):1420'

  - id: chaptune-rust-plain-http-literal
    languages: [rust]
    severity: WARNING
    message: 上游字面量应为 https（仅允许 mock-e2e 测试模块例外）
    pattern-regex: '"http://[^"]+"'
```

配套门禁已经落地，不依赖 Semgrep：`scripts/config-guard.mjs` 负责三条硬断言——生产 CSP 不含 `1420`、`capabilities` 只留 `core:default`、`src` 下 `dangerouslySetInnerHTML` 命中数必须为 0。它已经是 `local-check` 的第一步，`dangerouslySetInnerHTML` 与 1420 两条规则不再需要单独装工具。

---

## 7. 必补测试

| # | 对应 | 测试内容 | 状态 |
|---|---|---|---|
| 1 | G-01～G-04 | 命令层超长/纯空白入参被拒（四条命令各一例） | helper 已测（3 条）；四条命令的接线仍无端到端用例 |
| 2 | F-01/J-01 | 构建产物断言：生产 CSP 不含 1420 | 已补：`scripts/config-guard.mjs` |
| 3 | F-02 | 端口被占用时的行为（不退出 / 给出可读错误），以及 `--allow-multiple` 在 release 下无效 | 握手探测已测（2 条）；「占用后继续启动」仍需集成用例 |
| 4 | F-04 | 覆盖既有凭据时缺确认标记 → 拒绝 | 前端确认流程已测；命令层拒绝分支未测 |
| 5 | I-01 | 对话框 Tab 首尾回绕、Esc 关闭 | 已补（RenameDialog / AddToPlaylistDialog） |
| 6 | H-03 | 分页追加到上限后不再增长 | 待补 |
| 7 | D-05 | `parse_strategy` 未知值：返回 `Single` 且发出 `storage_unknown_strategy`（需 tracing 测试订阅器） | 待补 |
| 8 | E-01/E-02 | `check_auth` 失败时返回 `NETWORK_ERROR` 而非 `stored=true, is_login=None` | 待补（先要定错误码口径） |
| 9 | E-05 | 连续两次 `prepare_playback` 后旧 token 被释放 | 待补 |
| 10 | B-02 | token 位数/字符集约定（当前 uuid v4 simple = 32 hex，已与文档对齐，缺断言） | 待补 |

---

## 8. 基线、局限与复现

**基线**：A–D 四份报告写于第一轮修复前；E–J 六份写于批 2/3 进行中（各自 §5 已有基线声明）。两轮修复改动了 `stream-proxy/lib.rs`、`adapters/api.rs`、`url.rs`、`auth.rs`、`feed.rs`、`report.rs`、`storage/sqlite.rs`、`src-tauri/main.rs`、`commands.rs`、`tauri.conf.json`、`QrLoginPanel.tsx`、`AuthPanel.tsx`、`RenameDialog.tsx`、`AddToPlaylistDialog.tsx`、`CloseDialog.tsx`。**因此报告 §1 的「位置」列行号可能有偏移**，定位时以函数名/符号为准，或 `git diff` 对照。

**局限**：

- 纯静态审查，没有运行时验证；41 条待确认项（运行期残留、上游接口语义、tauri registry 内容）需要动态测试或仓库外信息才能定性。
- 未审 `node_modules`；未做 WebView XSS 实弹；未联网打 B 站真实接口。
- 单实例握手解决的是「端口被占就拒绝启动」，不是「同机进程一定无法抢锁」：真正想并存的两个实例仍可能在 `--allow-multiple`（debug）下同时写同一个 SQLite 文件，这是调试开关的既定代价。
- `integrity_check` 现在每次 `SqliteStore::open` 都跑完整 `PRAGMA integrity_check` + `foreign_key_check`。个人库量级（几 MB～几十 MB）在启动时多几十毫秒，可接受；若将来库变大，改 `PRAGMA quick_check` 即可，语义换成「快速页校验」。
- 分级是本仓库自定义口径（S1 可利用/越权、S2 可放大、S3 设计偏离/纵深防御缺口、S4 健壮性与一致性），不可直接与 CVSS 对照。

**复现**：

```powershell
cd F:\vibeCoding\Chaptune
node scripts/local-check.mjs quick     # config guard + lint + 前端测试 + fmt + clippy
cargo test --workspace                 # 143 个 Rust 测试
node scripts/config-guard.mjs          # 单跑配置断言（CSP / capabilities / dangerouslySetInnerHTML）
node scripts/rust-osv-audit.mjs        # 338 包，4 条 advisory
```
