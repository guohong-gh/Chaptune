# 模块 A：认证与凭据 — 防御性代码审查报告

- 审查范围：见 `docs/security/prompts/01-A-auth.md`（auth-vault、bilibili auth/wbi/md5、前端 Auth/QR 面板、account.ts、commands.rs 中五个命令）。
- 审查方式：静态只读；未执行 build/test/lint/format，未做任何 git 写操作。
- 判定标准：`docs/security/prompts/00-protocol.md`。

### 0. 结论摘要

| S1 | S2 | S3 | S4 | 高置信 | 待确认 |
|---|---|---|---|---|---|
| 0 | 0 | 1 | 5 | 3 | 5 |

未发现未授权即可触发或直接导致凭据泄漏/任意代码执行/用户数据外泄的问题（S1/S2 为 0）。凭据三条出口（日志、错误类型、前端序列化）在已读代码中均未带出 Cookie 明文。主要问题集中在：头像 URL host 白名单缺失（S3）、若干纵深防御与设计一致性缺口（S4）。

#### 必须回答的问题逐条结论

| Q编号 | 一句话结论 | 落在 §1/§2 的哪个编号 |
|---|---|---|
| Q1 | 三条出口均未带出 Cookie 明文：日志只记录 `cookie_present` 布尔；`AppError` 仅含错误码/静态中文文案/`traceId`，无 Secret 插值；返回前端的结构（`AuthStatus`/`AuthCheck`/`AccountProfile`/`QrLoginPoll`）不含凭据字段，`SecretCookie` 未 derive `Serialize`。 | §1 无条目；§4 第 5、6 行（一致项）；残余观察见 §2 待确认-4 |
| Q2 | 空串、纯空白、超 16 KiB、`\r`/`\n`/`\0` 均被拒绝；裸 SESSDATA 分支字符类拒绝 `;` 等分隔符；完整 Cookie 分支保留 `;` 多字段属设计如此。缺口：完整 Cookie 分支未限制其他控制字符/非法字符集。 | §1 A-01；§2 待确认-1 |
| Q3 | 无客户端侧最大轮询次数/最长时长上限，固定 2s 间隔、无退避；组件卸载时 cleanup 取消定时器并有 `cancelled` 守卫，在途请求返回后不再落状态；`qrcode_key` 仅存 React state，不进 localStorage/URL/日志；轮询失败进入 error 态后停止，不无限重试。 | §1 A-04 |
| Q4 | 已读失败分支（401/403/解析失败/风控映射）只产出稳定错误码，未回显 Cookie 片段、长度、前缀或请求头；映射函数仅使用 `cookie_present` 布尔。前端对非结构化 `Error` 会取 `error.message` 展示，本模块命令均返回 `AppError`，未见原始消息出口。 | §1 无条目；§2 待确认-4 |
| Q5 | 凭据条目 service/user 为固定常量；Windows 凭据管理器通用凭据的同机同用户可读性属 OS 模型（设计白名单选择 OS 凭据库）。缺口：`clear_cookie` 删除后未复核 `status=absent`。 | §1 A-03；§2 待确认-5 |
| Q6 | MD5 为标准实现且有 RFC 1321 测试向量锁定；`wts` 取本机 `SystemTime`（时钟偏移只影响可用性/签名被拒，不构成凭据泄漏）；签名参数为 mid/ps/pn/order/platform/web_location/order_avoided，不含长期秘密值；mixin key 来自会话 nav 的 wbi_img。 | §1 无条目；§4 未列偏差，判定一致 |
| Q7 | 提交成功后输入框值清空；提交失败时值保留在受控 React state（设计要求“提交后立即清空”，此处为保留以便修正）；未落入 DOM 独立 value、localStorage、sessionStorage 或 URL；`autoComplete="off"`。 | §1 A-05 |

### 1. 发现清单

| 编号 | 级别 | 类别 | 位置 | 问题 | 触发条件 | 影响 | 建议修复 | 置信度 |
|---|---|---|---|---|---|---|---|---|
| A-01 | S4 | 健壮性/输入校验 | `crates/adapters/src/bilibili/auth.rs:20-31` | 完整 Cookie 分支仅拒绝 `\r`/`\n`/`\0`，未对其余字符集做限制；非法字符要等到后续构造 `Cookie` 头时才暴露。<br>摘录（auth.rs:15,30）：<br>`|| trimmed.chars().any(\|c\| matches!(c, '\r' \| '\n' \| '\0'))`<br>`return Ok(SecretCookie::new(trimmed.to_string()));` | 用户粘贴的“完整 Cookie”中含除 `\r`/`\n`/`\0` 之外的其他控制字符或非法字符。 | 非法凭据先被写入凭据库（`set_cookie` 在校验性请求之前完成），之后每次请求构造 Cookie 头失败才报错；导入阶段无法在入库前拦截。字符集边界以 hyper `HeaderValue::from_str` 的实际允许范围为准（见 §2 待确认-1）。 | 在 `normalize_credential` 完整 Cookie 分支按可进入 HTTP 头值的字符集（可见 ASCII / obs-text，必要时空格/Tab 除外）统一校验，入库前拒绝非法字符。 | 中 |
| A-02 | S3 | 设计偏离/输入校验 | `crates/adapters/src/bilibili/auth.rs:115-130`（对照 `crates/adapters/src/bilibili/feed.rs:446-456`） | `normalize_face_url` 只升级为 https，未按设计限制 host 为 `*.hdslb.com`，也未拒绝 URL userinfo；同仓库 feed 侧的 URL 规范化函数有 host 白名单与 userinfo 拒绝，本函数没有。<br>摘录（auth.rs:126-128）：<br>`if trimmed.starts_with("https://") {`<br>`    return Some(trimmed.to_string());`<br>`}` | nav 响应 `data.face` 字段返回非 hdslb 的 https 地址，或形如 `https://user:pass@host/...` 的地址。 | 该头像 URL 会进入 `AccountProfile.face_url` 并下发前端作为 `<img src>`；违反 `docs/06-interfaces.md` §3.4“只接受 `*.hdslb.com` 的 https，其余丢弃”的白名单。图片跨域请求不携带本站 Cookie，直接账号风险有限；是否被 WebView CSP 二次拦截属模块 C 验证范围（见 §2 待确认-3）。 | 与 `feed.rs` 的 URL 规范化对齐：解析 URL、强制 https、host 必须为 `hdslb.com` 或 `*.hdslb.com`、拒绝 username/password。 | 高 |
| A-03 | S4 | 纵深防御/凭据生命周期 | `crates/app/src/service.rs:323-337`；`crates/auth-vault/src/lib.rs:61-66` | `clear_cookie` 调用 `vault.clear()` 后未重新读取凭据库复核条目确实消失，直接返回 `stored:false`；`vault.clear()` 对删除结果只区分成功/`NoEntry`，删除成功后不回读。<br>摘录（service.rs:324,332-333；lib.rs:62-63）：<br>`self.vault.clear()?;`<br>`Ok(AuthStatus {`<br>`    stored: false,`<br>`match self.entry()?.delete_credential() {` | `delete_credential` 返回 Ok 但条目实际残留（凭据库后端异常、并发写入或后端行为与预期不一致）。 | 前端与内存态认为已清除，凭据库中可能仍残留条目；要等到下次启动 `status()` 读取时才暴露。与 `docs/09-nonfunctional-design.md` §1.2 第 6 步“验证 `status=absent`”及 `docs/06-interfaces.md` §4“删除后读取必须返回 None”不完全一致。 | `clear()` 成功后再调一次 `status()`/`cookie()` 复核为空，非空则按 `CredentialStoreError` 上报。 | 中 |
| A-04 | S4 | 健壮性/资源边界 | `src/components/QrLoginPanel.tsx:61-68` | 二维码轮询无客户端侧最大轮询次数或最长等待时长上限；`pending`/`scanned` 状态按固定 `pollIntervalMs`（默认 2000ms）递归调度，无退避、无熔断计数。<br>摘录（QrLoginPanel.tsx:66-68）：<br>`timer = window.setTimeout(() => {`<br>`  void tick();`<br>`}, pollIntervalMs);` | 上游持续返回 `pending`/`scanned`，或返回的状态码未被识别为 `expired`（后端映射落 `ApiChanged` 除外），组件保持挂载。 | 轮询循环按固定节奏持续发起请求，直到组件卸载或出现 `confirmed`/`expired`/错误为止；长时间挂在账号页时产生周期性无谓请求。 | 增加总轮询时长或次数上限（对齐 B 站二维码有效期），超限转为“已过期，请刷新”；对连续失败做退避。 | 高 |
| A-05 | S4 | 设计偏离/凭据驻留 | `src/components/AuthPanel.tsx:51-56` | 导入失败时输入框值保留在 React state 中（catch 分支不清空，注释说明“保留以便修正”）；只有 `await onImport(trimmed)` 成功后才 `setValue("")`。<br>摘录（AuthPanel.tsx:52-56）：<br>`await onImport(trimmed);`<br>`setValue("");`<br>`} catch {` | 用户粘贴 Cookie 后导入被后端拒绝（格式非法、凭据库错误等）。 | Cookie 明文在失败期间继续驻留于受控 React state 与 textarea；未写入 localStorage/sessionStorage/URL。与 `docs/09-nonfunctional-design.md` §1.2 第 1 步“提交后立即清空”存在口径差异。 | 提交瞬间先把原始输入从 state 撤出（失败提示改用错误码文案），或失败时仅保留掩码/长度提示，不保留明文。 | 高 |
| A-06 | S4 | 设计偏离/WebView 边界 | `src/components/QrLoginPanel.tsx:134` | 组件使用 `dangerouslySetInnerHTML` 注入二维码 SVG markup；`docs/09-nonfunctional-design.md` §1.5 明确“前端不启用 `dangerouslySetInnerHTML`”。<br>摘录（QrLoginPanel.tsx:134）：<br>`dangerouslySetInnerHTML={{ __html: svg as string }}` | `QRCode.toString` 产出的 SVG 中混入可执行/可解析内容；当前 `session.url` 已在适配器侧校验为 https，但二维码库对 URL 的转义行为未读库源码确认（见 §2 待确认-2）。 | 若 SVG 输出未正确转义，存在把上游 URL 内容作为 HTML/SVG 标记解析的风险；当前入口数据来自 B 站 passport 且经 https 校验，直接利用门槛较高。 | 改用安全方式渲染二维码（canvas/img data URL 或对 SVG 做显式白名单序列化），移除 `dangerouslySetInnerHTML`。 | 中 |

### 2. 待确认

| 编号 | 位置 | 疑问 | 验证方法 |
|---|---|---|---|
| 待确认-1 | `crates/adapters/src/bilibili/auth.rs:11-41`；`crates/adapters/src/bilibili/api.rs:247-251,298-302` | 完整 Cookie 分支放行的其他控制字符/非可见字符，在 `HeaderValue::from_str` 处究竟是被拒绝还是被接受；若接受，是否存在头值内的异常字符。未读 hyper/reqwest 头值校验源码与 Cargo 锁定版本。 | 查 `Cargo.toml`/lock 中 hyper 版本及 `HeaderValue::from_str` 校验规则；构造含 `0x01`、`0x7f`、非 ASCII 等字符的 Cookie 跑单测，观察入库后构造头值时的报错时机与错误码。 |
| 待确认-2 | `src/components/QrLoginPanel.tsx:94-99,134` | `qrcode` npm 包 `toString(type:"svg")` 是否对输入 URL 做转义，SVG markup 中是否可能插入属性/脚本片段。未读该依赖包源码。 | 读 `node_modules/qrcode` 渲染实现；构造含 `"`、`<`、`javascript:` 等字符的 URL（适配器侧虽限 https，仍需确认库行为）观察输出 SVG 是否含未转义标记。 |
| 待确认-3 | `crates/adapters/src/bilibili/auth.rs:126-128` | 非 hdslb 的头像 URL 下发前端后，是否被生产 CSP `img-src` 拦截；CSP 配置属模块 C 范围，本次未读 `tauri.conf.json`/前端 CSP 注入代码。 | 读模块 C 的 CSP 配置与 WebView 启动代码；受控环境构造指向外部 https 主机的 `face` 字段，观察图片是否加载。 |
| 待确认-4 | `src/lib/api.ts:165-168`；`crates/adapters/src/bilibili/api.rs:467-477` | 前端 `toAppError` 对非结构化 `Error` 会取 `error.message` 展示；本模块 Tauri 命令均返回 `AppError`，但若未来某层透出原始 `Error`（含上游响应片段），消息会直接上屏。本范围内未观察到该路径。 | 全局排查 `tauri::command` 返回 `Err(anyhow::Error)`/裸 `String` 的位置；核对 WebView 中错误横幅是否只按 `code` 渲染文案。 |
| 待确认-5 | `crates/auth-vault/src/lib.rs:13-19` | 固定 service/user 名下的通用凭据，在本机 Windows 凭据管理器中的实际 ACL：同用户其他进程能否枚举/读取；本次未在真机上用凭据管理工具实测，也未引述任何外部 CVE 结论。 | 在受控本机用 Windows 凭据管理器/命令行工具查看条目可见性；确认 keyring `windows-native` 后端存储位置与 ACL。 |

### 3. 冗余与死代码

| 位置 | 类型（未使用导出 / 死分支 / 重复实现 / 冗余依赖） | 依据 |
|---|---|---|
| — | — | 范围内未发现未使用导出、死分支或重复实现。`commands.rs:197` 的 16 KiB 长度校验与 `auth.rs:9,14` 的 `MAX_COOKIE_BYTES` 重复，但属 IPC 边界与适配器内层的双保险，两处阈值一致（16 KiB），不计为冗余缺陷。 |

### 4. 与威胁模型的偏差

| 威胁模型条目（引 docs/09 §1.1 原句） | 实现现状 | 判定 |
|---|---|---|
| §1.2 凭据生命周期第 6 步：“用户清除 → `delete_credential`；验证 `status=absent`”；06 §4：“删除后读取必须返回 `None`” | `clear_cookie` 删除后未回读复核，直接返回 `stored:false`（service.rs:323-337；lib.rs:61-66） | 偏差，对应 A-03（S4） |
| 06 §3.4：“封面/头像：只接受 `*.hdslb.com` 的 https，`http://` 自动升级，其余丢弃” | `normalize_face_url` 仅做 scheme 升级，未校验 host，未拒绝 userinfo（auth.rs:115-130）；feed 侧函数有同款白名单（feed.rs:446-456） | 偏差，对应 A-02（S3） |
| §1.2 第 1 步：“用户输入 → 前端只在内存持有输入框值；提交后立即清空” | 导入失败时明文保留在 React state（AuthPanel.tsx:54-56），成功才清空 | 偏差，对应 A-05（S4） |
| §1.5：“前端不启用 `dangerouslySetInnerHTML`；错误/标题按文本渲染” | `QrLoginPanel.tsx:134` 使用 `dangerouslySetInnerHTML` 注入 SVG | 偏差，对应 A-06（S4）；数据出口为二维码库生成的 SVG，风险待确认-2 |
| §1.1：“Cookie 泄漏到日志/DB/前端 → OS 凭据库；不写 DB/日志/前端持久化；统一脱敏” | 已读日志点只记录 `cookie_present` 布尔（api.rs:352,404,453）；`SecretCookie` 未 derive `Serialize`，`Debug` 输出 `<redacted>`（traits.rs:8-26）；前端无 Cookie 持久化写入 | 一致，无偏差 |
| §1.3：“日志只记录 `cookie_present: bool`，不记录值/长度/前缀”；06 §3.8：“`qrcode_key` 只允许 1～128 位 `[A-Za-z0-9_-]`” | 轮询/请求日志只记 host/path/status/`cookie_present`；`is_safe_qr_key` 长度与字符类与契约一致（auth.rs:208-214）；`qrcode_key` 仅存前端 React state | 一致，无偏差 |
| 06 §3.3：“输入长度上限 2048 字符；Cookie 输入上限 16 KiB；拒绝 CR/LF/NUL” | Cookie 上限 16 KiB，拒绝 `\r`/`\n`/`\0`（auth.rs:9,13-18；commands.rs:197-199） | 一致，无偏差 |
| §1.1：“只透传用户可见响应；不换号、不伪造、不绕过权限与地区限制” | `check_auth`/`account_profile` 只读 nav；错误码映射按上游 code 透传语义，不绕过权限（auth.rs:43-103；api.rs:467-477） | 一致，无偏差 |

### 5. 本次未覆盖

**范围外、为闭合数据流只读打开过的文件（按规则列明）：**

- `crates/core/src/error.rs`（全文）：确认 `AppError` 字段、`new`/`Display` 不含 Secret 插值。
- `crates/core/src/traits.rs`（全文）：确认 `SecretCookie` 包装 `SecretString`、无 `Serialize` derive、`Debug` 脱敏。
- `crates/core/src/model.rs:190-260`：确认 `AuthStatus`/`AuthCheck`/`AccountProfile`/`QrLoginSession`/`QrLoginPoll` 序列化字段不含凭据。
- `crates/app/src/service.rs:280-469`：闭合 `auth_status`/`import_cookie`/`clear_cookie`/`check_auth`/`account_profile`/`qr_login_poll` 的服务层数据流，确认扫码 Cookie 不出后端。
- `crates/adapters/src/bilibili/api.rs:200-479`：闭合 Cookie 头构造、日志字段、错误码映射；确认日志仅 `cookie_present`。
- `crates/adapters/src/bilibili/mod.rs:30-64`：确认 `QrLoginPollResult` 的 `Debug` 对 cookie 脱敏。
- `crates/adapters/src/bilibili/feed.rs:95-130,435-458,495-506`：对照头像/封面 URL 白名单实现；确认 WBI `wts` 来自本机时钟。
- `crates/adapters/src/bilibili/report.rs`（全文）：确认 csrf 取自本地 Cookie 并随表单发往 B 站，未发现额外日志出口。
- `src/lib/api.ts`（全文）、`src/App.tsx:1195-1255,1777-1792`、`src/components/AccountView.tsx`（全文）：闭合 IPC 封装、前端错误归一化、头像渲染与组件挂载/卸载路径。

**未读的文件/模块：**

- 模块 B/C/D 范围：`stream-proxy`、`storage`、CSP 与 Tauri capabilities 配置（`tauri.conf.json`）、WebView2 启动参数、`ipc.ts`/事件订阅其余部分、`feed.rs`/`resolve.rs`/`url.rs`/`report.rs` 测试与其余实现、`api/tests.rs`、`service/tests.rs`。
- 前端除 `AuthPanel`/`QrLoginPanel`/`AccountView`/`account.ts`/`api.ts` 外的组件与状态管理。
- 依赖源码（`secrecy`、`keyring`、`reqwest`/hyper、`qrcode` npm 包）。

**已核对的测试 fixture：** `AuthPanel.test.tsx`、`QrLoginPanel.test.tsx` 仅使用 `abc`/`k1` 等占位值；Rust 侧测试使用 `test-sentinel`/`replacement` 等哨兵串，未发现真实 Cookie 或 SESSDATA。

**未验证的假设：**

- hyper `HeaderValue::from_str` 对控制字符/非 ASCII 的实际允许集合（待确认-1）。
- `qrcode` 库 SVG 输出的转义充分性（待确认-2）。
- 生产 CSP 是否二次拦截非 hdslb 头像（待确认-3）。
- Windows 凭据管理器条目的同机访问 ACL 实际表现（待确认-5）。
- 日志脱敏层（`RedactionLayer`/MakeWriter）的实现与实际落盘内容，属日志模块范围，本次只核对了适配器调用点传参。

**未跑的命令：** 未运行 `cargo build/test/clippy/fmt`、`npm run lint/test/build`、未执行任何 git 写操作、未安装工具；未真机发起扫码登录或访问 B 站网络接口。

**提示词行数偏差说明：** `crates/auth-vault/src/lib.rs` 实际 68 行、`tests.rs` 45 行，与提示词按“大文件”的预期不完全一致；本报告所有行号均取自实际 Read 到的内容。

### 收尾自检

- [x] 每条 S1/S2 都有 `路径:行号` 和原样摘录（本模块 S1/S2 为 0；S3/S4 条目均带位置与摘录）
- [x] 没有一条是纯风格问题
- [x] 没有把设计意图白名单里的行为（OS 凭据库、Cookie 只注 B 站域、不落盘、布尔化日志）当漏洞
- [x] 第 5 节不为空
- [x] 所有行号都来自实际 Read 到的内容，没有估算
