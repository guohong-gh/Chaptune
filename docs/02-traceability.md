# Chaptune（聆章）— S1 需求追踪矩阵（初版）

- 文档版本：v0.9（S1 基线 + S3 设计落点 + S4 任务 + S5 结果 + S6 进展 + CR-04 + CR-06/07/08/09/10/11/12/13 增量）
- 日期：2026-10-22（基线）；2026-10-24（门禁/S3/S4/S5 回填）；2026-10-26（S6 本机证据回填）；2026-10-27（MSI/Range、真实账号与 CR-04 基础版回填）；2026-11-27（CR-06/07/08 多来源与桌面常驻增量，见 §11）；2026-11-27（CR-09 个人中心与托盘状态，见 §12）；2026-11-27（CR-10 扫码登录，见 §13）；2026-11-28（CR-11/CR-12 观看记录与回写、CR-13 运行状态仪表盘，见 §14）
- 状态：**S1 已冻结；S3 设计落点、S4 任务、S5 自测结果与 S6 本机进展已回填；CR-04 基础版功能实现与自动化自测完成，人工 B-13～B-15 未执行；S6 独立验收未完成；`CR-02` 仍开放；`0.1.0` 按 CR-08 为自用构建，不做公开发布**（AI 自检；PO 于 2026-10-24 授权继续开发第一版；用户于 2026-10-27 批准 CR-04、2026-11-27 批准 CR-06/07/08/09/10）
- 用途：把 FR/NFR 映射到可执行验收标准（AC）；S3/S4/S5/S6 在本文件追加设计落点、任务编号、测试用例与执行结果。
- 说明：本文件不包含架构设计或代码。验收方法中的真实视频/账号信息在 S2 选定并脱敏记录。

## 1. 验收标准（AC）定义

每条 AC 都包含“可执行步骤 + 通过条件”。真实网络用例依赖 Bilibili 可用性；自动化部分使用脱敏 fixture/mock，二者都必须执行，不能只用 mock 代替真机冒烟。

### AC-01 桌面启动与多P曲目列表

- **关联**：FR-01、FR-02、FR-03、FR-04、FR-05、NFR-08、NFR-20。
- **步骤**：
  1. 在 Windows 10 与 Windows 11 各启动一次构建产物；确认是桌面窗口，标题精确为“聆章”，不是浏览器标签页。
  2. 输入 S2/P-10 选定的公开多P视频链接（优先选择无官方章节的样本，以直接验证分P路径），点击解析。
  3. 等待解析完成，读取视频标题、曲目数量、每条曲目的标题/start/end。
  4. 对照 Bilibili 页面分P信息，断言曲目数与分P数一致，标题与分P标题一致，start=0，end=该分P时长（±1s）。
  5. 检查 UI 为简体中文，加载/成功状态可见。
- **通过条件**：窗口标题正确；曲目数量与分P一致；标题/起止时间在容差内；无控制台未处理异常。
- **工具/层级**：Tauri E2E（P-13 通过时）+ 组件/集成测试（fixture）+ 真机手动冒烟。若 P-13 不可用，按 QG-04 的 CR 替代方案执行脚本化手动步骤并录屏。
- **执行阶段**：S6。

### AC-02 只请求音频、不生成音视频文件

- **关联**：FR-06、FR-07、FR-08、FR-16、NFR-16。
- **步骤**：
  1. 使用 mock Bilibili 源记录所有上游请求（URL、方法、Range、时间）；同时准备真实视频的代理访问日志（只记 host/路径前缀，不记签名 query）。
  2. 点击一条曲目，播放 60s，执行至少 3 次 seek，切换 2 次曲目。
  3. 断言上游只出现选中的音频 URL，未出现任何视频媒体 URL；playurl API 响应中出现视频轨道元数据不算失败（D-04）。
  4. 播放前后对应用数据目录、系统临时目录、项目目录、WebView2 用户数据目录做文件快照与媒体签名扫描（`ftyp`、`moov`、ADTS 同步字等）。
  5. 检查 UI/代码无下载/导出入口。
- **通过条件**：上游请求 100% 为音频；新增媒体文件/媒体签名 = 0；无下载/导出入口。
- **工具/层级**：集成测试（mock 源 + 代理请求日志）+ 文件系统扫描 + 真机手动冒烟。
- **执行阶段**：S5 自测、S6 验收。

### AC-03 曲目 endMs 边界、切歌与自动下一首

- **关联**：FR-09、FR-10。
- **步骤**：
  1. 使用短曲目 fixture（如 5s）或 seek 到 `endMs-2s`，开启自动下一首，观察是否在 `endMs` 附近停止并切到下一首。
  2. 关闭自动下一首，重复；断言在 `endMs` 停止且不切歌。
  3. 在末曲测试“下一首”：断言停止，不越界。
  4. 在首曲测试“上一首”：断言回到本曲开头，不越界。
  5. 测试播放/暂停、进度显示、手动切歌时旧 audio 释放、旧代理流中止。
- **通过条件**：停止点与 `endMs` 误差 ≤250ms；自动下一首行为符合设置；无越界、无重叠播放、无旧流继续下载。
- **工具/层级**：播放状态机单元测试（fake timers）+ E2E/真机（实际音频）。
- **执行阶段**：S5、S6。

### AC-04 章节优先与 fallback 链

- **关联**：FR-03、FR-04、FR-05。
- **步骤**：
  1. 用脱敏 fixture 覆盖：有 ≥2 个有效章节的单P；多P且每P有章节；多P无章节；单P无章节；章节字段缺失；章节字段存在但类型错误/重叠/仅1条/end 超时长超容差。
  2. 断言各场景生成的 Track 数量、标题、start/end、顺序、cid 与策略（chapter/page/single）。
  3. 用 S2/P-02 选定的真实章节视频执行一次真实解析，人工对照播放器章节标记。
  4. 验证 D-01：多P中有章节的P用章节，无章节的P回退单曲；全无章节时列表按分P。
- **通过条件**：有效章节产生 ≥2 条章节 Track；无章节/非法章节按分P或单曲回退；不出现空列表或臆造 Track；真实样本与页面一致。
- **工具/层级**：适配器单元测试（fixture）+ 集成测试 + 真机手动。
- **执行阶段**：S5、S6。

### AC-05 重启后元数据仍在、无音频文件

- **关联**：FR-11、FR-16、NFR-16、NFR-17。
- **步骤**：
  1. 解析一个视频，记录 SQLite 中 videos/tracks 的行数与关键字段。
  2. 关闭应用，断开网络（或屏蔽 Bilibili），重新启动。
  3. 打开库视图，断言视频标题、曲目标题、起止时间、顺序、自动下一首设置与关闭前一致。
  4. 播放时断言给出网络错误而非崩溃/清空数据。
  5. 扫描应用数据、临时目录、WebView2 缓存，断言无音频/视频文件。
- **通过条件**：元数据 100% 保留；离线可查看；无媒体文件；错误可恢复。
- **工具/层级**：E2E + SQLite 查询 + 文件系统扫描。
- **执行阶段**：S6。

### AC-06 日志脱敏

- **关联**：FR-12、FR-14、NFR-01、NFR-02、NFR-12。
- **步骤**：
  1. 在测试请求中注入哨兵：`SESSDATA_TEST_SENTINEL`、`Cookie: ...`、带 `deadline/signature` 的完整流 URL、Authorization 值。
  2. 执行解析、播放、失败注入、重试、切歌、重启。
  3. 捕获控制台日志与日志文件，运行自动断言：哨兵字符串、Cookie 头、完整 URL query、签名值出现次数必须为 0。
  4. 检查错误信息、panic/backtrace、前端控制台同样不含敏感值。
- **通过条件**：所有日志渠道中敏感值出现次数 = 0；保留的 host/路径前缀/错误码足以诊断。
- **工具/层级**：Rust 日志捕获测试 + 日志文件扫描 + 前端控制台检查。
- **执行阶段**：S5、S6。

### AC-07 SourceAdapter 边界

- **关联**：FR-15、NFR-10。
- **步骤**：
  1. 静态检查 `crates/adapters` 中存在 SourceAdapter 定义，至少含 `canHandle`、`resolveVideo`、`resolveAudioStream`。
  2. 检查前端源码/依赖：不得出现 Bilibili API host、WBI 签名、Cookie 注入、DASH 解析；UI 只调用 Tauri command/服务层。
  3. 检查 `crates/stream-proxy`：不得出现 Bilibili 专有字段、签名、平台分支；只接收通用 URL/headers/Range。
  4. 检查 `crates/storage`：不得依赖 adapters/平台模型细节。
  5. 运行依赖图/静态规则检查，确认无环。
- **通过条件**：接口存在；平台逻辑只在 adapters；依赖方向符合 §7；检查脚本/评审记录留档。
- **工具/层级**：静态检查 + 代码评审 + 编译期 trait 测试。
- **执行阶段**：S3 设计评审、S5、S6。

### AC-08 验收方法完备性与追踪矩阵

- **关联**：FR-18、NFR-11。
- **步骤**：
  1. 在 S4 测试计划评审中，逐条检查每个 Must FR/NFR 是否有至少一个测试用例 ID 和执行阶段。
  2. 在 S6 追踪矩阵终版中，逐行检查需求→设计→任务→测试用例→执行结果无空链。
  3. 检查每个 AC 至少映射一条需求，每个 Must 需求至少映射一个 AC。
- **通过条件**：Must 覆盖率 100%；无孤儿需求/AC；矩阵可被第三人按图索骥复现。
- **工具/层级**：文档评审 + 脚本化矩阵检查（S5 实现后接入 CI）。
- **执行阶段**：S4、S6。

### AC-09 Cookie 安全存储

- **关联**：FR-12、FR-14、NFR-01、NFR-02。
- **步骤**：
  1. 导入哨兵 Cookie/SESSDATA；在 SQLite、配置文件、前端 localStorage/sessionStorage、日志、崩溃输出中搜索哨兵，断言不存在。
  2. 在 Windows Credential Manager 中确认存在对应条目（不读取/打印明文）；重启应用后确认可读取并显示“已登录”。
  3. 更新 Cookie、清除 Cookie，断言旧值不再被使用、条目被删除/更新。
  4. 构造重定向到非 Bilibili 域名，断言不携带 Cookie。
- **通过条件**：明文出现次数 = 0；凭据库条目存在且可更新/删除；跨域不泄漏。
- **工具/层级**：集成测试 + Windows 凭据库检查 + 文件/DB 扫描。
- **执行阶段**：S5、S6。

### AC-10 异常场景错误处理

- **关联**：FR-02、FR-03、FR-06、FR-12、FR-13、NFR-06、NFR-12。
- **步骤**：
  1. 用 mock 源注入：无权限、登录失效、签名/风控失败（如 -412，具体以 P-01 为准）、流 URL 过期（403/410）、元数据字段缺失/类型错误、无音频轨、网络超时。
  2. 断言每种情况产生稳定错误码 + 中文提示 + 恢复建议；不显示原始 Cookie/完整 URL。
  3. 断言重试次数 ≤1、无绕过行为、应用仍可操作。
  4. 用真实私有/会员/地区限制视频至少手动验证一次无权限提示（不尝试绕过）。
- **通过条件**：所有注入场景均有明确错误；无 panic/白屏；无敏感信息；无权限场景不产生视频/音频流请求。
- **工具/层级**：故障注入集成测试 + 真机手动。
- **执行阶段**：S5、S6。

### AC-11 本地流代理的 Range、隔离与上限

- **关联**：FR-08、NFR-03、NFR-04。
- **步骤**：
  1. 启动代理，使用 `netstat -ano`/`Get-NetTCPConnection` 确认只监听 127.0.0.1，端口随机。
  2. 对代理 URL 发送 `Range: bytes=0-1023`、中段 `bytes=100000-`、后缀 `bytes=-1024`、非法 `bytes=999999999-`、HEAD 请求。
  3. 断言合法 Range 返回 206 + 正确 `Content-Range`/`Content-Length`/`Accept-Ranges`；非法返回 416；HEAD 不返回 body。
  4. 尝试让代理请求任意非登记 URL、非 GET/HEAD、未知会话，断言 4xx 且无上游请求。
  5. 发起 5 路并发，断言最多 4 路被服务；用慢速 mock 源测量内存不超过上限；断开客户端，断言上游连接终止、缓冲释放。
- **通过条件**：Range 矩阵 100% 通过；仅 loopback；SSRF 拒绝；并发/内存/清理符合 NFR-04。
- **工具/层级**：Rust 集成测试 + `curl` + 进程网络/内存测量。
- **执行阶段**：S5、S6。

### AC-12 元数据幂等、设置持久化与离线库

- **关联**：FR-10、FR-11、NFR-15、NFR-17。
- **步骤**：
  1. 同一视频连续解析两次，查询 videos/tracks 行数，断言无重复、无孤儿；Track ID 稳定。
  2. 切换自动下一首设置，重启，断言保留；修改后立即生效。
  3. 断网启动，打开库视图，断言视频/曲目可读；播放给出网络错误。
  4. 运行 SQLite 完整性检查（`PRAGMA integrity_check`），断言无孤儿 track、外键/索引符合 schema。
- **通过条件**：幂等；ID 稳定；设置持久；离线可读；数据库完整。
- **工具/层级**：storage 集成测试（临时 DB）+ E2E。
- **执行阶段**：S5、S6。

### AC-13 性能目标

- **关联**：NFR-04、NFR-05。
- **步骤**：
  1. 在参考机（记录 CPU/内存/磁盘/OS/WebView2 版本）上冷启动 5 次，记录到可交互时间，取 p95。
  2. 在参考 20Mbps 网络下点击曲目 10 次，记录到首帧音频时间，取 p95。
  3. 执行 10 次 seek，记录 `seeked` 生效时间，取 p95。
  4. 用本地 mock 源测代理首字节额外开销，取 p95。
- **通过条件**：冷启动 ≤3s；首帧音频 ≤5s；seek ≤2s；代理开销 ≤100ms（均为 p95）。网络不达标时重测 3 次并记录分布。
- **工具/层级**：性能脚本 + 手动记录；结果附 S6 报告。
- **执行阶段**：S6。

### AC-14 文档、干净构建与本地校验

- **关联**：FR-01、FR-18、NFR-08、NFR-11、NFR-13、NFR-18。
- **步骤**：
  1. 在干净 Windows 10/11 VM 上按 README 安装依赖、构建、运行、执行测试。
  2. 记录耗时与失败点；陌生贡献者按贡献指南完成一次 PR 流程演练。
  3. 检查本地校验：构建、Rust 测试、前端测试、fmt/clippy/tsc/eslint 均通过（`node scripts/local-check.mjs`）；secret scanning 为 Should，可选执行。
- **通过条件**：≤30 分钟完成构建+测试；文档无缺失步骤；本地校验脚本通过；无未说明的平台假设。
- **工具/层级**：干净 VM 走查 + 本地校验脚本输出。
- **执行阶段**：S7。

### AC-15 无下载/导出/离线音频

- **关联**：FR-08、FR-16、NFR-16。
- **步骤**：
  1. 检查 UI 与命令面板：无下载、导出、离线缓存、格式转换入口。
  2. 静态检查代理/播放路径：无文件写入 API、无临时音频文件、无 `Content-Disposition` 下载。
  3. 执行播放/seek/切歌 10 分钟，扫描应用数据、临时目录、WebView2 缓存，断言无媒体文件/签名。
  4. 断网后尝试播放已解析曲目，断言失败而非使用本地缓存音频。
- **通过条件**：无入口、无文件、无离线音频；断网不能播放。
- **工具/层级**：代码审计 + 文件系统扫描 + E2E。
- **执行阶段**：S5、S6。

### AC-16 请求纪律与无预取

- **关联**：FR-06、FR-17、NFR-14。
- **步骤**：
  1. 用 mock 源统计一次解析、一次播放、一次切歌、一次失败重试的 API/媒体请求数与并发数。
  2. 断言解析不触发音频请求；播放只解析当前曲目；不预取下一首；不批量遍历；API 并发 ≤2；重试 ≤1。
  3. 检查代理日志，确认无后台定时刷新/轮询。
- **通过条件**：请求数与并发符合 FR-17/NFR-14；无预取/批量。
- **工具/层级**：mock 请求计数集成测试 + 代理日志。
- **执行阶段**：S5、S6。

### AC-17 播放 UI、键盘与可访问性

- **关联**：FR-05、FR-09、NFR-09、NFR-20。
- **步骤**：
  1. 验证播放/暂停、上一首/下一首、进度显示、选中态、错误态、中文文案。
  2. 仅用键盘完成：聚焦 URL 输入、解析、选择曲目、播放/暂停、切歌；焦点可见；按钮/输入有可读标签。
  3. 用可访问性检查工具/人工检查对比度与标签（Should 部分）。
- **通过条件**：Must 控件 100% 可用；键盘路径无死锁；Should 项记录通过/未实现，不阻塞 MVP。
- **工具/层级**：组件测试 + 真机手动 + 可访问性检查。
- **执行阶段**：S5、S6。

### AC-18 URL 输入校验

- **关联**：FR-02、FR-13、NFR-06。
- **步骤**：
  1. 单元测试输入：完整 BV URL（带 query/fragment）、裸 BV、大小写/空白、非 Bilibili 域名、空字符串、畸形 BV、b23.tv 短链。
  2. 断言合法输入提取正确 bvid；非法输入给出中文提示且不发网络请求；b23 提示使用完整 BV 链接。
- **通过条件**：合法 100% 正确；非法 100% 拒绝且无请求；无 panic。
- **工具/层级**：前端/适配器单元测试。
- **执行阶段**：S5。

### AC-19 隐私与网络出口

- **关联**：FR-17、NFR-07。
- **步骤**：
  1. 用网络捕获/代理日志记录完整流程（启动、解析、播放、切歌、重启）的外部连接。
  2. 断言只出现 Bilibili API/CDN 域名与 127.0.0.1；无遥测、分析、广告、第三方崩溃上报；无音频上传。
  3. 检查依赖与代码中无埋点 SDK。
- **通过条件**：非必要外部 host = 0；无音频上传。
- **工具/层级**：网络捕获 + 依赖审计 + 代码检查。
- **执行阶段**：S6。

### AC-20 跨平台边界与依赖方向

- **关联**：FR-15、NFR-10、NFR-19。
- **步骤**：
  1. 检查模块依赖图：core 不依赖 adapters/storage/UI；adapters 依赖 core；stream-proxy 不依赖 adapters；storage 不依赖 adapters/UI；无环。
  2. 检查 Windows 特定代码（凭据库、路径、窗口）位于平台层/`cfg` 后；core 公共接口不含 Windows 类型。
  3. 检查 Bilibili 专有逻辑只在 adapters；代理/存储/UI 无平台分支。
- **通过条件**：依赖方向符合 §7；无环；平台隔离可静态证明。
- **工具/层级**：`cargo tree`/模块检查 + 静态搜索 + 评审。
- **执行阶段**：S3、S6。

### AC-21 本地收藏与重解析保留

- **关联**：FR-19、NFR-15、NFR-16。
- **步骤**：
  1. 解析一个公开视频，收藏至少两个分段，刷新/重启应用，确认收藏页仍显示这些分段与元数据。
  2. 取消收藏其中一个，确认收藏页移除；重新收藏后再次重启，确认恢复。
  3. 对同一 `sourceVideoId` 再次解析；若分段 ID 因章节边界变化，确认按 `cid + start_ms + strategy` 能匹配的收藏仍存在。
  4. 用存储集成测试模拟重解析后某个收藏分段已不存在；断言收藏记录仍在、`available=false`，界面显示“不可用”，而不是删除记录。
  5. 执行不落盘/敏感串扫描，确认收藏操作没有生成音频/视频文件、没有写媒体缓存、没有记录 Cookie/完整流 URL。
- **通过条件**：收藏/取消收藏持久化；重启与可匹配重解析后保留；缺失分段显示“不可用”；无媒体文件；无敏感串。
- **工具/层级**：Rust storage/service 集成 + 前端组件 + S6 人工 B-13 + 文件/日志扫描。
- **执行阶段**：S5/S6。

### AC-22 本地歌单 CRUD、排序与播放全部

- **关联**：FR-20、FR-22、NFR-15、NFR-16。
- **步骤**：
  1. 创建歌单，输入名称；重命名；删除一个空歌单；空名称/纯空白名称必须被拒绝并显示中文提示。
  2. 从视频曲目、收藏页向歌单添加分段；重复添加同一分段，确认只保留一条。
  3. 对歌单执行上移/下移，重新打开确认顺序持久化；移除分段后确认列表更新。
  4. 点击“播放全部”，确认从第一个可播放分段开始；自动下一首沿当前歌单队列前进，不跳到未显示的曲目。
  5. 对同一视频重解析；可匹配成员保留，缺失成员显示“不可用”；不发起 Bilibili 收藏夹同步或额外 API 请求。
  6. 扫描数据库/应用数据目录，确认只有元数据，没有音频/视频/流 URL。
- **通过条件**：CRUD/排序/播放全部/自动下一首正确；重复添加被忽略；空名称/无效 ID 有提示且不破坏数据；重解析保留；无媒体文件。
- **工具/层级**：Rust storage/service + Tauri 命令 + 前端组件/App + S6 人工 B-14 + 扫描。
- **执行阶段**：S5/S6。

### AC-23 分段显示名重命名

- **关联**：FR-21、NFR-15。
- **步骤**：
  1. 在视频曲目、收藏页或歌单页打开重命名对话框，输入新名称并保存。
  2. 确认曲目列表与播放条显示新名称；同时可见原始标题提示（或可追溯字段）。
  3. 重启并重新解析，确认显示名与原始标题都保留；重解析可匹配时显示名不被覆盖。
  4. 清空名称并保存，确认恢复原始标题；输入纯空白/超长名称，确认被拒绝或截断并有提示。
  5. 断言重命名不改变 `startMs`/`endMs`/`orderIndex`/`sourceVideoId`，不触发音频请求。
- **通过条件**：显示名持久化；原始标题可追溯；空名称恢复原名；边界输入有提示；播放边界不变；无额外网络/媒体请求。
- **工具/层级**：Rust storage/service + 前端组件 + S6 人工 B-15。
- **执行阶段**：S5/S6。

### AC-24 当前活动队列的自动下一首

- **关联**：FR-22、FR-10、FR-06、NFR-14、NFR-16。
- **步骤**：
  1. 分别从视频曲目列表、收藏页、歌单页开始播放，记录当前可见的可播放队列。
  2. 让当前分段到达 `endMs`（或 mock 音频触发 `timeupdate`/`ended`），确认自动下一首正好是当前队列的下一条。
  3. 在队列中移除/标记不可用后重复；确认自动下一首不会跳到不可见或不可播放的曲目，末曲停止。
  4. 捕获网络/代理请求，确认自动下一首前没有预取下一首音频；只有当前曲目请求媒体。
- **通过条件**：三种入口的自动下一首均沿当前活动队列；末曲停止；不预取；不请求未显示曲目。
- **工具/层级**：前端状态机/App 测试 + mock E2E + S6 人工 B-14。
- **执行阶段**：S5/S6。

## 2. 正向矩阵：需求 → 验收标准

### 2.1 功能需求

| FR | 优先级 | 验收标准 | 主要验证层级 |
|---|---|---|---|
| FR-01 | Must | AC-01, AC-14 | E2E + 干净构建 |
| FR-02 | Must | AC-18, AC-01 | 单元 + E2E |
| FR-03 | Must | AC-01, AC-04, AC-10 | 集成 + 故障注入 |
| FR-04 | Must | AC-04, AC-01 | 适配器单元 + 真机 |
| FR-05 | Must | AC-01, AC-04, AC-17 | 组件 + E2E |
| FR-06 | Must | AC-02, AC-10, AC-16 | 集成 + 故障注入 |
| FR-07 | Must | AC-02 | 集成 + 请求断言 |
| FR-08 | Must | AC-02, AC-11, AC-15 | 代理集成 + 文件扫描 |
| FR-09 | Must | AC-03, AC-17 | 状态机 + E2E |
| FR-10 | Must | AC-03, AC-12 | 状态机 + 持久化 |
| FR-11 | Must | AC-05, AC-12 | E2E + SQLite |
| FR-12 | Must | AC-09, AC-10, AC-06 | 安全集成 + 日志 |
| FR-13 | Must | AC-10, AC-18 | 故障注入 + 单元 |
| FR-14 | Must | AC-06, AC-09 | 日志断言 |
| FR-15 | Must | AC-07, AC-20 | 静态检查 |
| FR-16 | Must | AC-15, AC-02, AC-05 | 文件扫描 + E2E |
| FR-17 | Must | AC-16, AC-19 | mock 计数 + 网络捕获 |
| FR-18 | Must | AC-14, AC-08 | 文档走查 + 矩阵审计 |
| FR-19 | Must | AC-21, AC-24 | storage/service 集成 + 前端 + 文件扫描 |
| FR-20 | Must | AC-22, AC-24 | storage/service 集成 + 前端 + 文件扫描 |
| FR-21 | Must | AC-23 | storage/service 集成 + 前端 |
| FR-22 | Must | AC-24 | 前端状态机 + mock E2E |
| FR-23 | Must | AC-25 | adapters fixture 单测 + 前端 `FeedView` 测试；真实 Cookie 冒烟未做 |
| FR-24 | Must | AC-26 | 前端开关/App 集成测试；托盘与置顶交互需手工验证 |
| FR-25 | Must | AC-27 | adapter nav fixture + service 缓存/回退 + `AccountView.test.tsx` |
| FR-26 | Must | AC-28 | `top_tooltip` 单测 + 窗口 EXSTYLE 实测；托盘勾选待手工点验 |
| FR-27 | Must | AC-29 | passport fixture 单测 + Cookie 提取 + `QrLoginPanel` 4 项 + 真实二维码实测 |
| FR-28 | Should | AC-30 | adapter 历史进度解析、storage 合并单测、service 回写节流/只进不退单测、`FeedView` 历史/UP 测试；真实历史同步与账号回写待页面实测 |
| FR-29 | Should | AC-31 | `resources` 进程树单测、`ResourceDashboard` 组件测试、真实 exe 采样实测 |

### 2.2 非功能需求

| NFR | 优先级 | 验收标准 | 主要验证层级 |
|---|---|---|---|
| NFR-01 | Must | AC-09, AC-06 | 凭据库 + 日志/文件扫描 |
| NFR-02 | Must | AC-06, AC-09 | 日志断言 |
| NFR-03 | Must | AC-11 | 网络/代理集成 |
| NFR-04 | Must | AC-11, AC-13 | 代理集成 + 性能 |
| NFR-05 | Must | AC-13 | 性能测量 |
| NFR-06 | Must | AC-10, AC-18 | 故障注入 |
| NFR-07 | Must | AC-19 | 网络捕获 |
| NFR-08 | Must | AC-01, AC-14 | 真机 + 干净构建 |
| NFR-09 | Should | AC-17 | 可访问性检查 |
| NFR-10 | Must | AC-07, AC-20 | 静态检查 |
| NFR-11 | Must | AC-08, AC-14 | 矩阵审计 + CI |
| NFR-12 | Must | AC-06, AC-10 | 日志/错误注入 |
| NFR-13 | Must | AC-14 | 本地脚本 + 干净构建 |
| NFR-14 | Must | AC-16, AC-19 | mock 计数 |
| NFR-15 | Must | AC-12 | SQLite 集成 |
| NFR-16 | Must | AC-02, AC-05, AC-15 | 文件/缓存扫描 |
| NFR-17 | Must | AC-05, AC-12 | 离线 E2E |
| NFR-18 | Should | AC-14 | 依赖审计 |
| NFR-19 | Should | AC-20 | 依赖/平台隔离检查 |
| NFR-20 | Should | AC-17 | UI/文案检查 |

## 3. 反向矩阵：验收标准 → 需求

| AC | 对应需求 | 验证类型 | 执行阶段 |
|---|---|---|---|
| AC-01 | FR-01, FR-02, FR-03, FR-04, FR-05, NFR-08, NFR-20 | E2E + 真机 | S6 |
| AC-02 | FR-06, FR-07, FR-08, FR-16, NFR-16 | 集成 + 文件扫描 | S5/S6 |
| AC-03 | FR-09, FR-10 | 状态机 + E2E | S5/S6 |
| AC-04 | FR-03, FR-04, FR-05 | 单元 + 集成 + 真机 | S5/S6 |
| AC-05 | FR-11, FR-16, NFR-16, NFR-17 | E2E + 文件扫描 | S6 |
| AC-06 | FR-12, FR-14, NFR-01, NFR-02, NFR-12 | 日志断言 | S5/S6 |
| AC-07 | FR-15, NFR-10 | 静态检查 | S6 |
| AC-08 | FR-18, NFR-11 | 文档/矩阵审计 | S4/S6 |
| AC-09 | FR-12, FR-14, NFR-01, NFR-02 | 安全集成 | S5/S6 |
| AC-10 | FR-03, FR-06, FR-12, FR-13, NFR-06, NFR-12 | 故障注入 + 真机 | S5/S6 |
| AC-11 | FR-08, NFR-03, NFR-04 | 代理集成 | S5/S6 |
| AC-12 | FR-10, FR-11, NFR-15, NFR-17 | SQLite 集成 + E2E | S5/S6 |
| AC-13 | NFR-04, NFR-05 | 性能测量 | S6 |
| AC-14 | FR-01, FR-18, NFR-08, NFR-11, NFR-13, NFR-18 | 文档/CI | S7 |
| AC-15 | FR-08, FR-16, NFR-16 | 代码审计 + 文件扫描 | S5/S6 |
| AC-16 | FR-06, FR-17, NFR-14 | mock 计数 | S5/S6 |
| AC-17 | FR-05, FR-09, NFR-09, NFR-20 | UI/可访问性 | S5/S6 |
| AC-18 | FR-02, FR-13, NFR-06 | 单元测试 | S5 |
| AC-19 | FR-17, NFR-07, NFR-14 | 网络捕获 | S6 |
| AC-20 | FR-15, NFR-10, NFR-19 | 静态检查 | S3/S6 |
| AC-21 | FR-19, NFR-15, NFR-16 | storage/service + 前端 + 扫描 | S5/S6 |
| AC-22 | FR-20, FR-22, NFR-15, NFR-16 | storage/service + 前端 + 扫描 | S5/S6 |
| AC-23 | FR-21, NFR-15 | storage/service + 前端 | S5/S6 |
| AC-24 | FR-22, FR-10, FR-06, NFR-14, NFR-16 | 前端状态机 + mock E2E | S5/S6 |
| AC-25 | FR-23, NFR-14, NFR-16 | adapters fixture + 前端 + 网络捕获 | S6 |
| AC-26 | FR-24, NFR-06 | 前端 + 托盘/置顶人工 | S6 |
| AC-27 | FR-25, NFR-07, NFR-16 | 单测 + 前端组件 + 页面实测 | S5/S6 |
| AC-28 | FR-26, NFR-06 | bin 单测 + Win32 窗口样式实测 | S5/S6 |
| AC-29 | FR-27, NFR-01, NFR-09 | adapter fixture + 前端组件 + 页面实测 | S5/S6 |
| AC-30 | FR-28 | adapter/storage/service 单测 + `FeedView` + 页面实测 | S6 |
| AC-31 | FR-29 | Rust 进程树单测 + `ResourceDashboard` 组件测试 + exe 实测 | S6 |

## 4. 覆盖率与孤儿检查（S1 初版）

| 检查项 | 结果 |
|---|---|
| Must FR 总数 / 有 AC 的数量 | 27 / 27（100%；含 CR-04 的 FR-19～FR-22、CR-06/07 的 FR-23～FR-24、CR-09 的 FR-25～FR-26、CR-10 的 FR-27） |
| Must NFR 总数 / 有 AC 的数量 | 16 / 16（100%） |
| Should NFR 总数 / 有 AC 的数量 | 4 / 4（100%） |
| AC 总数 / 有需求映射的数量 | 31 / 31（100%；含 CR-04 的 AC-21～AC-24、CR-06/07/09/10 的 AC-25～AC-29、CR-11 的 AC-30、CR-13 的 AC-31） |
| 孤儿需求（无 AC） | 0 |
| 孤儿验收标准（无需求） | 0 |

说明：AC-08 是过程性验收标准，映射到 FR-18/NFR-11，用于验证“验收方法本身完备”，不是产品功能；不构成孤儿。

## 5. 后续回填规则

- S3：在每条 FR/NFR 后追加“设计落点”（模块/接口/时序小节），不得留空；无法落点的 Must 需求视为设计门禁失败。
- S4：追加任务编号 T-xx；每个 Must 需求至少一个实现任务和一个测试任务；任务依赖不得成环。
- S6：追加测试用例 ID、执行结果、证据链接；AC-08 审计全表。
- 任何新增/删除需求或 AC，必须先走 CR，再更新本矩阵；禁止只改代码不改矩阵。

## 6. S1 追踪门禁自检

| 门禁项 | 结果 |
|---|---|
| 每条 Must 需求都有可测试的验收方法 | 通过（27 FR + 16 Must NFR 全部映射） |
| 追踪矩阵无孤儿需求 | 通过（0） |
| 追踪矩阵无孤儿验收标准 | 通过（0） |
| 四个指定异常场景均有 AC | 通过（AC-04/AC-10） |
| 验收方法包含自动化与真机/手动两层 | 通过（AC 表逐条注明；CR-04 的 AC-21～AC-24 均含自动化和人工/扫描层） |

**S1 追踪矩阵结论：初版门禁通过；S2 探针结果已回写，剩余条件由 CR-02 转入 S5/S6；CR-04 于 2026-10-27 追加 FR-19～FR-22/AC-21～AC-24；S3 设计落点见 §7。**

## 7. S3 设计落点

- 状态：S3 基线候选（AI 自检）；S4 追加任务 T-xx，S6 追加测试结果。
- 设计文档：`docs/05-architecture.md`（A）、`docs/06-interfaces.md`（I）、`docs/07-data-model.md`（D）、`docs/08-sequences.md`（Q）、`docs/09-nonfunctional-design.md`（N）。
- 规则：每条 Must 需求必须有落点；不得留空。

### 7.1 功能需求

| FR | 设计落点 | 关键接口/时序 |
|---|---|---|
| FR-01 | A §3/§4；N §8/§9 | Tauri 窗口/命令；`src-tauri`；启动/关闭时序 Q §1/§10 |
| FR-02 | I §3.3；A §6 | `SourceAdapter::can_handle`；`INVALID_URL`/`UNSUPPORTED_URL`；Q §2 |
| FR-03 | I §3/§3.1；A §3 | `SourceAdapter::resolve_video`；`view`/`player/v2`；Q §2 |
| FR-04 | I §2.1；D §3；Q §2 | `build_tracks`；`TrackStrategy`；章节/分P/单曲回退 |
| FR-05 | I §9.3；A §3.1 | React 组件边界；库/曲目/错误态；S4 UI 设计 |
| FR-06 | I §3.2/§7.1；Q §6；N §4 | 每次 `resolve_audio_stream`；`STREAM_EXPIRED`；一次重试 |
| FR-07 | I §3.2；A ADR-05；Q §3 | 只选 `dash.audio[]`；`NO_AUDIO_TRACK`；不请求视频 |
| FR-08 | I §6；N §4；Q §9 | `StreamProxy`；Range/HEAD/416；token；并发/内存 |
| FR-09 | I §9.2；Q §3–§5；N §5 | 播放器状态机；`SeekStrategy`；endMs；旧流释放 |
| FR-10 | I §9.2；D §3/§6.2；Q §4 | `autoplay_next` 设置；默认 true；到点停止/切歌 |
| FR-11 | D §3–§7；I §5；Q §2/§8 | videos/tracks/settings；事务性 upsert；离线读 |
| FR-12 | I §4；N §1.2/§1.3；Q §7 | `CredentialStore`；keyring；Cookie 只注入 API host |
| FR-13 | I §8；Q §11；N §6 | `AppError`/`ErrorCode`；中文提示；不泄漏 |
| FR-14 | N §2；A §7；I §10 | 脱敏层；滚动日志；哨兵测试 |
| FR-15 | A §3；I §3；N §9 | SourceAdapter；依赖方向；UI 不直连 B 站 |
| FR-16 | A §1.2；N §3；Q §10 | 无下载入口；代理 no-store；缓存清理/扫描 |
| FR-17 | I §3.1；N §5；Q §2/§3 | API 并发 2；一次动作一次解析；不预取；重试 1 次 |
| FR-18 | N §8；A §8；S7 README/贡献文档 | CI/构建/文档；S7 落地 |
| FR-19 | D §3.1/§6.3；I §5/§7.2；UI §5.6 | `saved_tracks` 快照；收藏/取消收藏；重解析按 `cid+start_ms+strategy` 调和；缺失 `available=false` |
| FR-20 | D §3.1/§6.3；I §5/§7.2；UI §5.6 | `playlists`/`playlist_items`；CRUD/排序/成员；重复忽略；缺失保留 |
| FR-21 | D §3.1；I §2/§5；UI §5.7 | `Track.custom_title`；`displayTitle = customTitle ?? title`；空名恢复原名 |
| FR-22 | I §9.2；UI §5.8；Q §4 | 活动队列快照；自动下一首只沿当前可见可播放队列 |

### 7.2 非功能需求

| NFR | 设计落点 | 关键接口/时序 |
|---|---|---|
| NFR-01 | I §4；N §1.2/§1.3 | 凭据库；Cookie 注入白名单；清除/更新 |
| NFR-02 | N §2；I §10 | 统一脱敏；日志断言；panic hook |
| NFR-03 | I §6；N §4.3 | 只 loopback；token；只 GET/HEAD；拒绝任意 URL |
| NFR-04 | I §6；N §4.1 | 4 路/8 MiB/32 MiB/30s；流式；abort |
| NFR-05 | N §5 | 启动/首帧/seek/代理开销；S6 测量 |
| NFR-06 | I §8；N §6 | 类型化错误；降级；无白屏/panic |
| NFR-07 | N §11 | 仅 B 站/loopback；无遥测；不上传 |
| NFR-08 | A §3/§4；N §9 | Windows 10/11；Tauri 2；WebView2 |
| NFR-09 | I §9.3；N §10 | 键盘/焦点/ARIA/对比度（Should） |
| NFR-10 | A §3；I §3；N §9 | 依赖方向；core 无平台；proxy 通用 |
| NFR-11 | I §10；N §7 | 接缝/mock/fixture/覆盖率 |
| NFR-12 | N §2 | 结构化事件；计数；脱敏 |
| NFR-13 | N §8 | CI：fmt/clippy/test/tsc/eslint/coverage |
| NFR-14 | I §3.1；N §5 | 并发/重试/无预取/无轮询 |
| NFR-15 | D §3–§7 | 迁移/事务/幂等/完整性 |
| NFR-16 | N §3；I §6 | 不落盘；no-store；缓存清理；S6 扫描 |
| NFR-17 | D §6.3；Q §8 | 离线库；播放网络错误；不清空 |
| NFR-18 | N §8 | 许可证/依赖审计（Should） |
| NFR-19 | A §3；N §9 | 平台 trait/cfg；跨平台预留（Should） |
| NFR-20 | I §9.3；N §10 | 中文 UI；英文错误码/事件名（Should） |

### 7.3 S3 落点自检

| 检查 | 结果 |
|---|---|
| 18 条 FR 全部有设计落点 | 通过 |
| 20 条 NFR 全部有设计落点 | 通过 |
| 每条 Must 至少一个接口/时序/数据落点 | 通过 |
| 未验证外部事实转为验证计划 | CR-02 + N §12 |
| 无孤儿/空链 | 通过（S4 继续补任务/测试） |

## 8. S4 任务落点

- 详细任务/依赖/DoD：`docs/12-s4-detailed-design.md` §4；测试用例：`docs/13-test-plan.md` §4。
- 规则：每个 Must 至少一个实现任务（T-xx）和一个测试任务（T-xx）；任务依赖不得成环。

### 8.1 功能需求

| FR | 实现 T-xx | 测试 T-xx |
|---|---|---|
| FR-01 | T-01, T-19, T-29 | T-35, T-36, T-39 |
| FR-02 | T-07, T-20 | T-31, T-35 |
| FR-03 | T-08, T-09, T-16 | T-31, T-33 |
| FR-04 | T-06, T-10, T-16 | T-30, T-31 |
| FR-05 | T-19, T-20 | T-35, T-36 |
| FR-06 | T-11, T-17, T-24 | T-31, T-32, T-37 |
| FR-07 | T-11, T-17 | T-31, T-32 |
| FR-08 | T-13, T-14, T-18 | T-32 |
| FR-09 | T-21 | T-35, T-36 |
| FR-10 | T-23 | T-33, T-35 |
| FR-11 | T-04, T-16 | T-33 |
| FR-12 | T-15, T-22 | T-34, T-37 |
| FR-13 | T-12, T-24 | T-31, T-35 |
| FR-14 | T-02 | T-34 |
| FR-15 | T-01, T-08, T-13 | T-30, T-31, T-32, T-33 |
| FR-16 | T-14, T-24 | T-32, T-38 |
| FR-17 | T-08, T-17 | T-31, T-36 |
| FR-18 | T-25 | T-39 |
| FR-19 | T-40, T-41, T-42 | T-44, T-45 |
| FR-20 | T-40, T-41, T-42 | T-44, T-45 |
| FR-21 | T-40, T-41, T-42 | T-44, T-45 |
| FR-22 | T-42 | T-45 |

### 8.2 非功能需求

| NFR | 实现 T-xx | 测试 T-xx |
|---|---|---|
| NFR-01 | T-15, T-22 | T-34 |
| NFR-02 | T-02 | T-34 |
| NFR-03 | T-13, T-14 | T-32 |
| NFR-04 | T-14 | T-32, T-39 |
| NFR-05 | T-27 | T-39 |
| NFR-06 | T-12, T-24 | T-31, T-35 |
| NFR-07 | T-25, T-28 | T-37, T-38 |
| NFR-08 | T-01, T-29 | T-36, T-39 |
| NFR-09 | T-19, T-20 | T-35 |
| NFR-10 | T-01, T-08, T-13 | T-30, T-31, T-32, T-33 |
| NFR-11 | T-30–T-45 | T-30–T-45 |
| NFR-12 | T-02 | T-34 |
| NFR-13 | T-25 | T-39 |
| NFR-14 | T-08, T-17, T-45 | T-31, T-36, T-45 |
| NFR-15 | T-04, T-16, T-40 | T-33, T-44 |
| NFR-16 | T-14, T-24, T-40 | T-38, T-44 |
| NFR-17 | T-04, T-16 | T-33, T-36 |
| NFR-18 | T-25 | T-39 |
| NFR-19 | T-01, T-15 | T-30, T-34 |
| NFR-20 | T-19, T-20 | T-35 |

### 8.3 S4 落点自检

| 检查 | 结果 |
|---|---|
| 22 条 FR 全部有实现+测试任务 | 通过（含 CR-04 的 FR-19～FR-22/T-40～T-45） |
| 20 条 NFR 全部有实现+测试任务 | 通过 |
| 任务依赖无环 | 通过（T-01→…→T-45；测试只依赖实现） |
| 任务有 DoD/里程碑 | 通过（`docs/12-s4-detailed-design.md` §4） |
| 测试计划覆盖 AC/CR-02 | 通过（`docs/13-test-plan.md` §4/§7） |
| 无孤儿/空链 | 通过（S5 执行时回填结果） |

## 9. S5 实现结果与证据回填

- 详细报告：`docs/15-s5-implementation-report.md`。
- 回填日期：2026-10-24。
- 结论：S5 主路径实现与自测完成；S6 独立验收和 `CR-02` 关闭前，`0.1.0` 不可发布。

### 9.1 实现任务结果

| 任务组 | 结果 | 证据 |
|---|---|---|
| T-01–T-06 | 完成 | workspace/Tauri 壳、日志、运行时配置、SQLite、core 类型/ID/TrackBuilder 测试 |
| T-07–T-12 | 完成 | BV URL、API client、view/章节/playurl、错误映射 fixture/测试 |
| T-13–T-18 | 完成 | 随机端口代理、Range/HEAD/416、凭据库、应用编排、12 个 Tauri 命令 |
| T-19–T-24 | 完成 | 中文单窗口 UI、曲目/播放器/账户/设置/错误 UX、缓存清理 |
| T-25 | 完成 | Windows CI、README、CHANGELOG、CONTRIBUTING、MIT；CI 尚未在 GitHub 实跑 |
| T-26 | 完成 | 原生 tauri-driver 真实网络 E2E 连续 6 次通过；mock 全链路 3/3 通过（debug-only、无真实网络/Cookie/媒体文件） |
| T-27 | 完成 | 2026-10-26 新 25 次 release 样本：启动 p95 1026ms、首帧 p95 803ms、seek p95 538ms、代理 Range 总往返 p95 233ms、代理纯开销约 0.66ms；seek 0/25 >2s；`docs/evidence/s6-performance/summary.json` |
| T-28 | 部分 | 10 分钟 soak、退出缓存/媒体/日志扫描通过；跨域 Cookie 代理哨兵检查通过（API 携带、媒体上游不携带），真实账号完整 Cookie/重定向仍待 S6 |
| T-29 | 部分（旧包本机冒烟；CR-04 候选待冒烟）/待 S6（干净 VM） | 2026-10-27 CR-04 后重建候选 NSIS 与 zh-CN MSI，候选未重新安装冒烟；2026-10-26 旧包 NSIS 静默安装/启动/关闭/卸载通过，退出后 4 个 WebView2 缓存目录为 0；`docs/evidence/s6-installer/nsis-smoke.json`；未签名；干净 VM 安装/卸载待 S6 |
| T-40 core/storage schema v2 | 完成 | `Track.custom_title`、`SavedTrack`/`Playlist`/`PlaylistItem`/`PlaylistDetail`；SQLite v1→v2 迁移、收藏/重命名/歌单 CRUD/排序、重解析调和、缺失 `available=false`；storage 11 测试通过 |
| T-41 AppService/Tauri 命令 | 完成 | 11 个收藏/歌单/重命名命令接线；服务编排与 `store_task`；`cargo test -p chaptune-app -p chaptune-storage` 通过；mock 命令注册通过 |
| T-42 前端库/收藏/歌单/重命名 UI | 完成 | 侧栏、收藏页、歌单索引/详情、重命名/加入歌单对话框、曲目行操作、活动队列；`npm run build` 通过 |
| T-43 文档/追踪/Excel 回写 | 完成（人工 B-13～B-15 待执行） | CR-04、SRS FR-19～FR-22、AC-21～AC-24、TC-31～TC-34、Excel 人工用例；未把 AI 自动化测试冒充人工验收 |

### 9.2 测试任务结果

| 任务组 | 结果 | 证据 |
|---|---|---|
| T-30–T-35 | 完成 | Rust 78 测试、前端 41 测试；覆盖 core/adapter/proxy/storage/auth/UI；新增 412、CDN 备份回退、本地代理开销与 CR-04 收藏/歌单/重命名边界/队列/首段上一段/下一首播放前不预取断言 |
| T-36 | 部分（CR-04 前 3/3；本轮未复跑） | 原生真实网络 E2E 6 次连续通过；mock E2E 3/3 通过（CR-04 前证据，`docs/evidence/s6-mock-e2e/summary.json`）；CR-04 后因缺 `msedgedriver` 未复跑 |
| T-37 | 部分 | 公开视频解析/播放/seek 通过；跨域 Cookie 代理哨兵通过；真实账号登录/解析/播放/自动下一段通过，媒体上游无 Cookie；SESSDATA 过期/撤销用户本机确认（条件通过）；私密/付费/地区（无样本/未测）、完整 Cookie/重定向待 S6 |
| T-38 | 完成（本机） | 10 分钟 soak 后退出：WebView2 四个媒体缓存目录缺失、TEMP 无媒体、日志无敏感串；干净 VM 待 S6 |
| T-39 | 部分（性能/覆盖率已过；VM/发布验收待办） | workspace 行覆盖率 83.07%、核心 crate 均 ≥80%、前端 80.81%（2026-11-27 自用构建复跑：46 项测试 / 80.57%）；release 构建、干净构建 128.7s、本机安装、Rust Windows target OSV 审计 0 漏洞；seek p95 538ms 已过；干净 VM 待办；`.github/workflows` 已于 2026-11-27 移除，CI 实跑不再作为门禁（CR-08） |
| T-44 storage/service 自动化 | 完成 | schema v1→v2、重解析保留/缺失不可用、歌单 CRUD/排序/重复忽略、服务编排；`cargo test --workspace` 78 测试通过 |
| T-45 前端/mock 自动化 | 部分（前端完成；mock 未复跑；人工待执行） | 前端 41 测试通过；收藏/重命名边界/歌单/加入歌单/收藏与歌单队列自动下一首/首段上一段回到开头/下一首播放前不预取/不可用收藏操作测试；mock 全链路本轮未复跑（缺 msedgedriver）；人工 B-13～B-15 未执行 |

### 9.3 覆盖率与构建证据

- `cargo llvm-cov --workspace --summary-only`：workspace 行 83.07%；core 93.42%、adapters 93.51%、stream-proxy 87.48%、storage 90.28%、app 84.18%、auth-vault 85.00%；`src-tauri` 命令/主入口未纳入单元覆盖，按既有口径单列。`--summary-only --json` 以 `*>` 捕获时退出码 0；此前 PowerShell 的 `2>&1` 把 cargo 的 stderr 当成 NativeCommandError，退出码 1 不是测试失败。
- `npm run coverage`：前端行 80.81%（41 tests，App.tsx 66.33%）。
- `npm run tauri build -- --no-bundle`：release 可执行文件构建通过。
- `npm run tauri build -- --bundles nsis`：`target/release/bundle/nsis/聆章_0.1.0_x64-setup.exe`。
- `npm run tauri build -- --bundles msi`：`target/release/bundle/msi/聆章_0.1.0_x64_zh-CN.msi`。

### 9.4 矩阵完整性检查

| 检查 | 结果 |
|---|---|
| FR-01–FR-22 仍有实现任务和测试任务 | 通过（§8.1，含 CR-04 的 T-40～T-45） |
| NFR-01–NFR-20 仍有实现任务和测试任务 | 通过（§8.2，NFR-11/14/15/16 已纳入 T-40～T-45） |
| S5 结果有报告/证据落点 | 通过（本文件 §9、`docs/15`） |
| 无孤儿任务/空链 | 通过；T-28/T-29/T-37/T-39 仍有 S6/S7 待办，T-26/T-27/T-38/T-44 已完成本机自动化部分；T-36 为 CR-04 前通过、T-45 前端完成但 mock 未复跑，均不是需求孤儿 |
| CR-02 条件有测试用例和阻止发布标记 | 通过（`docs/13-test-plan.md` §7、`docs/change-requests.md`） |
| CR-04 功能有测试用例和人工门禁 | 通过（TC-31～TC-34、B-13～B-15；人工未执行，仍阻止发布） |

### 9.5 发布状态

`CR-02` 与 CR-04 的人工门禁仍未关闭。`0.1.0` 不得发布、打 tag 或对外分发安装包；S6 必须独立执行 `docs/13-test-plan.md` 的 TC-23–TC-34，并回填真实证据。

## 10. S6 验收进展（2026-10-26 至 2026-10-27）

- 结论：**S6 未通过，`CR-02` 仍开放，CR-04 人工 B-13～B-15 未执行，`0.1.0` 不可发布**。
- 本机新增证据：10 分钟 soak + 退出扫描、25 次优化后性能采样、Range 矩阵 9/9、Rust/前端覆盖率复跑、npm/Rust 依赖审计、干净构建计时、无安装诊断模式与跨域 Cookie 代理哨兵检查、CR-04 前 mock 全链路 3 次、2026-10-26 旧包 NSIS/MSI 安装冒烟；真实账号登录/解析/播放/自动下一段诊断已补证（`docs/evidence/s6-real-account/diagnostics-summary.json`），SESSDATA 过期/撤销已由用户本机确认（条件通过；`docs/evidence/s6-real-account/sessdata-revocation.json`）。
- CR-04 基础版收藏/歌单/重命名/队列：Rust/前端自动化测试通过；SQLite v1→v2 迁移、重解析保留、缺失不可用、歌单 CRUD/排序、重命名与队列均有测试；人工 B-13～B-15 尚未执行，不能把自动化结果当人工验收。
- 详细数据：`docs/15-s5-implementation-report.md` §4.4、§4.5。
- S6 人工台账（Excel）只列人工用例；自动化测试由 AI 直接执行，结果见 `docs/15` 与 `docs/evidence/`。

### 10.1 TC 执行状态

| TC | 状态 | 证据/剩余条件 |
|---|---|---|
| TC-16 性能 | 通过（本机） | 25 次优化后 release 样本：启动 p95 1026ms、首帧 p95 803ms、seek p95 538ms、代理纯开销约 0.66ms；seek 0/25 >2s；Range 矩阵 9/9，本地 p95 1.1544ms，真实 CDN 25/25 206；仍需干净参考机/VM 复测 |
| TC-27 soak | 通过（本机） | 41 ticks、17 seeks、7 switches；2 次结尾 `ended`/2 次结束恢复为预期；0 WARN/ERROR/panic/upstream_failed；扫描 `ok=true` |
| TC-28 覆盖率 | 通过 | Rust 78 测试/workspace 行 83.07%；core 93.42%、adapters 93.51%、proxy 87.48%、storage 90.28%、app 84.18%；前端 41 测试/80.81%（App.tsx 66.33%） |
| TC-29 E2E/安装 | 部分 | 原生真实网络 E2E 连续 6 次、性能路径 25 次成功、CR-04 前 mock 全链路 3 次；最新 NSIS 安装/启动/关闭/卸载冒烟通过且退出缓存为 0（`docs/evidence/s6-installer/nsis-smoke.json`）；MSI per-user 静默安装/启动/关闭/卸载冒烟通过且退出缓存为 0（`docs/evidence/s6-installer/msi-smoke.json`，per-machine 需管理员）；干净 Windows 10/11 VM 安装/卸载待 S6 |
| TC-30 干净构建/审计 | 部分 | release/NSIS/MSI 本机构建与安装冒烟通过；干净构建 128.7s（≤30min）；Rust Windows target OSV 审计 0 漏洞；干净 VM 待办；`.github/workflows` 已删除，CI 实跑不再作为门禁（CR-08） |
| TC-31 收藏/重解析 | 自动化通过；人工未执行 | storage/service 覆盖收藏/取消收藏、重启持久化、v1→v2、重解析调和、缺失 `available=false`；前端收藏页/队列测试；人工 B-13 待用户本机执行 |
| TC-32 歌单 CRUD/排序/播放全部 | 自动化通过；人工未执行 | storage 覆盖创建/重命名/删除/添加/移除/排序/重复忽略/缺失保留；前端歌单页/加入歌单/播放全部测试；人工 B-14 待用户本机执行 |
| TC-33 分段重命名 | 自动化通过；人工未执行 | storage/service 覆盖显示名持久化、原始标题保留、空名恢复；前端对话框/列表/播放条测试；人工 B-15 待用户本机执行 |
| TC-34 活动队列/不落盘 | 自动化部分通过；人工未执行 | 前端队列测试与 mock E2E 覆盖自动下一首；新增功能只写 SQLite；2026-11-27 文件/敏感串扫描复跑 `ok=true`（`docs/evidence/s6-cr04/no-media-scan-2026-11-27.json`） |
| TC-23 真实登录/权限 | 部分（真实登录/播放/SESSDATA 已补证） | 跨域 Cookie 代理哨兵通过（假 Cookie：API `cookie_present=true`、媒体上游 `upstream_cookie_present=false`；见 `docs/15` §4.4.4）；2026-10-27 真实账号诊断：首次 nav 在 Cookie 已存在时 `api_code=-101`/`is_login=false`，重新保存后 `api_code=0`/`is_login=true`；view/player/playurl 均 0；媒体上游 206 且无 Cookie；解析 6 章、播放/自动下一段通过；见 `docs/15` §4.4.7 与 `docs/evidence/s6-real-account/diagnostics-summary.json`；SESSDATA 过期/撤销已由用户本机确认（退出后校验不通过、重新登录后通过；无日志/截图，见 `sessdata-revocation.json`）；私密/付费/地区无样本/未测，完整 Cookie/重定向仍待用户本机执行；不得在聊天中提供 SESSDATA/Cookie |
| TC-24 休眠/恢复 | 未执行 | 需真机休眠/恢复测试 |
| TC-25 真实 403/410/412 | 未执行 | mock 已覆盖；真实过期流一次重试仍待真机 |
| TC-26 权限/无音频/畸形 JSON/WBI | 部分（mock 已覆盖） | 单元/fixture 已覆盖 403→`ACCESS_DENIED`、410→`VIDEO_NOT_FOUND`、412/WBI→`SIGNATURE_FAILED`、无音频→`NO_AUDIO_TRACK`、畸形/超大 JSON→`API_CHANGED`；真实权限/无音频/畸形响应样本仍待真机 |

### 10.2 关闭顺序

1. 用户在本机完成 TC-23/24/25/26，回填脱敏证据；跨域代理哨兵、真实账号登录/播放/自动下一段、SESSDATA 过期/撤销已完成；私密/付费/地区无样本/未测（需 CR 或样本），完整 Cookie/重定向仍需复核；不得在聊天中粘贴 Cookie/SESSDATA。
2. 用户在本机完成 CR-04 的 B-13～B-15（收藏/歌单/重命名与队列），回填脱敏截图/结果；AI 自动化测试只能作为证据，不能替代人工验收。
3. 完成 TC-29 干净 Windows 10/11 VM 安装/卸载/启动（mock 3 次、NSIS/MSI 本机冒烟已完成）。
4. 完成 TC-30 干净 VM 安装/卸载/启动；`.github/workflows` 已删除，CI 实跑不再作为门禁（CR-08）；干净构建与 Rust Windows target 审计已完成。
5. 在干净参考机/VM 复测性能，确认 seek p95 与启动/首帧在参考环境仍达标。
6. 全部 Must AC、`CR-02` 条件与 CR-04 人工门禁关闭后，才可评估 `0.1.0` 发布；当前禁止 tag/分发安装包。

## 11. 0.1.0-local 增量（CR-06/CR-07/CR-08，2026-11-27）

本节只记录自用构建新增的追踪与证据，不改写 §10 的历史门禁状态；`0.1.0` 按 CR-08 不进入公开发布。

### 11.1 新增需求与验收

| FR | 优先级 | 验收 | 验证方式 |
|---|---|---|---|
| FR-23 账号态来源浏览 | Must | AC-25 | adapters fixture 单测 + 前端 `FeedView` 测试；真实 Cookie 冒烟未做 |
| FR-24 桌面常驻形态 | Must | AC-26 | 前端开关/App 集成测试；托盘与置顶交互需手工验证 |

| AC | 关联需求 | 通过条件 |
|---|---|---|
| AC-25 | FR-23, NFR-14, NFR-16 | 四个来源均可分页列出；点击条目开始播放且不切换视图；列表不写库、不落盘封面/音频；一次动作一次列表请求；失效条目（无 bvid/非 B 站封面）被剔除 |
| AC-26 | FR-24, NFR-06 | 置顶开关生效并持久化；托盘可显示/隐藏/退出；关闭窗口隐藏到托盘；第二个实例被拒绝并提示；无托盘时窗口仍可关闭 |

### 11.2 新增任务与用例

| 编号 | 状态 | 证据/剩余条件 |
|---|---|---|
| T-40 账号态来源 | 完成（自动化） | `crates/adapters/src/bilibili/{feed,wbi,md5}.rs`、`feed/tests.rs`；六个 feed 命令；`FeedView.test.tsx` 5 项 |
| T-41 桌面常驻 | 完成（自动化） | `src-tauri/src/main.rs` 托盘/置顶/单实例；`Sidebar` 两个开关；`App.test.tsx` 13 项 |
| T-42 local-check 全量 | 完成 | `docs/evidence/s7/local-check-2026-11-27.txt`：7/7 PASS（lint、测试、覆盖率、构建、fmt、clippy `-D warnings`、cargo test） |
| TC-35 账号态来源 | 自动化通过；真实冒烟未做 | fixture 覆盖收藏夹/稍后再看/关注解析与 WBI 签名向量；线上六接口未用真实 Cookie 请求 |
| TC-36 托盘/置顶/单实例 | 自动化部分通过；手工未做 | 前端开关、命令注册与单实例代码路径；真实托盘菜单/双击恢复未点验 |

### 11.3 证据与未验证项

- 无媒体扫描：`docs/evidence/s6-cr04/no-media-scan-2026-11-27.json`（`ok=true`：`mediaFiles=[]`、`existingCacheDirs=[]`、无敏感串）。
- 前端：46 项测试通过；覆盖率语句/行 80.57%；`npm run lint`、`npm run build` 通过。
- Rust：`cargo test --workspace` 通过；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过；行覆盖率未在本轮复测，沿用 S6 基线 83.07%。
- 已知未验证：真实 Cookie 下六接口、WBI 现网接受度、托盘/置顶交互、`@160w_100h_1c.webp` 封面语法（2026-11-28 已实测，20/20 加载）、`msedgedriver` 缺失导致 mock E2E 未复跑。

## 12. 0.1.0-local 增量（CR-09 个人中心与托盘状态，2026-11-27）

### 12.1 新增需求与验收

| FR | 优先级 | 验收 | 验证方式 |
|---|---|---|---|
| FR-25 个人中心 | Must | AC-27 | adapter nav 解析 fixture、service 缓存/回退单测、`AccountView.test.tsx` 5 项、App 入口测试 |
| FR-26 托盘置顶状态 | Must | AC-28 | `top_tooltip` 单测、置顶开关实测（WS_EX_TOPMOST True→False→True）、托盘菜单勾选待手工点验 |

| AC | 关联需求 | 通过条件 |
|---|---|---|
| AC-27 | FR-25, NFR-07, NFR-16 | 侧栏账号卡可进个人中心；展示昵称/UID/头像/登录态/校验时间；四来源标记可用性；无 Cookie 不发 nav；5 分钟缓存；失败回退并标 stale；头像仅 https hdslb，失败回退首字母；Cookie 明文不出现 |
| AC-28 | FR-26, NFR-06 | 托盘「窗口置顶」勾选=置顶中；tooltip 显示置顶中/未置顶；界面开关与托盘双向同步；无托盘不 panic |

### 12.2 新增任务与用例

| 编号 | 状态 | 证据/剩余条件 |
|---|---|---|
| T-46 账号档案后端 | 完成（自动化） | `core::AccountProfile`；`auth::account_profile`/`normalize_face_url`；service 5 分钟缓存与 stale 回退；`get_account_profile` 命令 |
| T-47 个人中心前端 | 完成（自动化） | `AccountView`、侧栏账号卡、`account` 视图；`AccountView.test.tsx` 5 项、`App.test.tsx` 入口用例 |
| T-48 托盘置顶状态 | 完成（自动+实测） | `CheckMenuItem` 勾选、`sync_tray_top`、tooltip 单测；窗口 EXSTYLE 实测 True→False→True |
| T-49 校验与文档 | 完成 | `local-check` 7/7 PASS（2026-11-27）；文档 01/02/06/11/20 与 CHANGELOG 回写 |
| TC-37 个人中心 | 自动化通过；真实头像未验 | nav fixture 覆盖登录/匿名/网络失败；头像 https 改写单测；真实登录态头像需本机 Cookie |
| TC-38 托盘状态 | 自动化与窗口状态通过；菜单勾选手工未做 | tooltip 文案单测；置顶开关实测；托盘菜单勾选态需用户点验 |

### 12.3 证据与未验证项

- 前端 52 项测试通过；`npm run lint`、`npx tsc -b`、`npm run build` 通过（`dist/assets/index-eNWMIeqC.js` 275.96 kB / gzip 84.53 kB）。
- Rust `cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo fmt --all` 通过。
- `node scripts/local-check.mjs` 7/7 PASS（2026-11-27）。
- 置顶实测：初始 `WS_EX_TOPMOST=True`，界面开关关闭后 `False`，再开 `True`。
- 已知未验证：真实 Cookie 下昵称/UID/头像展示；托盘菜单勾选态肉眼确认；头像图床 403/防盗链回退仅有代码兜底。

## 13. 0.1.0-local 增量（CR-10 扫码登录，2026-11-27）

### 13.1 新增需求与验收

| FR | 优先级 | 验收 | 验证方式 |
|---|---|---|---|
| FR-27 扫码登录 | Must | AC-29 | passport generate/poll fixture 单测、Cookie 提取单测、`QrLoginPanel.test.tsx` 4 项、真实二维码渲染实测 |

| AC | 关联需求 | 通过条件 |
|---|---|---|
| AC-29 | FR-27, NFR-01, NFR-09 | 点“扫码登录”生成 https 二维码；轮询显示未扫描/待确认/失效；成功后 Cookie 写入凭据库并刷新档案；凭据不出后端、不落日志；空或非法 key 不发请求 |

### 13.2 新增任务与用例

| 编号 | 状态 | 证据/剩余条件 |
|---|---|---|
| T-50 扫码登录后端 | 完成（自动化） | `bilibili::auth::login_qrcode`/`poll_login_qrcode`/`cookie_from_login_url`；passport 独立 host；`start_qr_login`/`poll_qr_login` 命令；service 确认后写 vault 并清档案缓存 |
| T-51 扫码登录前端 | 完成（自动化 + 实测） | `QrLoginPanel`（SVG 二维码、2s 轮询、四种状态、过期刷新）；`AuthPanel`/`AccountView` 透传；`App` 确认后刷新档案 |
| TC-39 扫码登录 | 自动化通过；真实扫码未验 | 4 项组件测试、adapter 6 项、service 3 项；exe 内实测 passport 请求成功且二维码可见 |

### 13.3 证据与未验证项

- adapters 49 项、app 14 项、前端 14 文件 56 项；`node scripts/local-check.mjs` 7/7 PASS（2026-11-27）。
- 构建：`dist/assets/index-yEYC4pLI.js` 304.32 kB / gzip 95.33 kB（新增 `qrcode` 依赖），CSS 23.65 kB。
- 实测：debug exe 点“扫码登录”后 `/x/passport-login/web/qrcode/generate` 返回成功，页面渲染二维码并显示“请使用 B 站手机 App 扫码”。
- 已知未验证：手机实际扫码与确认（需用户本人操作）；passport 域风控/UA 差异；二维码自然过期后的真实回退（仅单测覆盖 `86038`）。

## 14. 0.1.0-local 增量（CR-13 运行状态仪表盘，2026-11-28）

### 14.1 新增需求与验收

| 需求 | 优先级 | 验收 | 验证方式 |
|---|---|---|---|
| FR-29 运行状态仪表盘 | Should | AC-31 | `resources` 进程树单测、`ResourceDashboard` 3 项组件测试、debug exe 实际采样 |

**AC-31 本机资源仪表盘**

- 步骤：打开侧栏「运行状态」，确认每秒更新；核对 CPU、工作集内存、进程树（主进程 + WebView2 子进程）、磁盘读写、运行时长；点「暂停」后数值不再变化，点「继续」恢复；把窗口收进托盘后不再触发采样；模拟命令失败时保留上次数据并出现「重试」。
- 通过条件：数值来自本进程树而非系统总量；CPU 按整机逻辑核心归一化；内存显示占整机比例；60 秒趋势可见；暂停/隐藏不采样；失败可恢复；页面明确标注不采集网络/GPU。
- 工具/层级：Rust 单测 + 前端组件测试 + debug exe 实测。

### 14.2 新增任务与用例

| 编号 | 状态 | 证据/剩余条件 |
|---|---|---|
| T-52 资源采样后端 | 完成（自动化 + 实测） | `src-tauri/src/resources.rs`：后台每秒采样、主进程 + 后代进程归集、CPU 归一化、磁盘总量差值；`get_resource_stats` 命令；2 项进程树单测 |
| T-53 运行状态页 | 完成（自动化 + 实测） | `ResourceDashboard.tsx`：CPU/内存摘要、进程树/磁盘/采样卡、60 秒趋势、暂停/刷新、失败重试；`Sidebar` 应用组入口；`App.test.tsx` 验证侧栏点击后进入页面 |
| TC-40 资源仪表盘 | 自动化通过；真实 exe 已点验 | `ResourceDashboard.test.tsx` 3 项；debug exe 实测 `processCount=8`、`webviewProcessCount=6`、内存约 495 MB（主 63 / 子 431）、页面每秒刷新；暂停 3.2 秒后采样时间不变，点「继续」恢复刷新 |

### 14.3 证据与未验证项

- 采样实现使用 `sysinfo 0.33.1`；CPU 为进程树合计后除以逻辑核心数，内存为工作集，磁盘为两次采样的累计读写差值。
- 真实 exe 实测：侧栏入口可打开，页面显示 CPU 1.2%、495 MB 工作集（主 63 MB / 子 431 MB）、8 个进程（6 个 WebView2）、磁盘读写 889 KB/s 与 60 秒趋势；CPU 峰值 1.8%，动态纵轴生效。
- 完整门禁 `node scripts/local-check.mjs` 7/7 PASS；前端 16 文件 67 项（含 App 侧栏入口集成测试），覆盖率 80.07%；Rust 全 workspace 通过（clippy `-D warnings` 无告警）。
- 已知限制：不采集网络与 GPU（Windows 逐进程网络/GPU 口径不稳定）；采样线程每秒枚举进程，低频后台开销未做长期功耗测量；窗口隐藏跳过采样由 `document.visibilityState` 控制，未单独做托盘隐藏的长时间计时验证。

