# Chaptune（聆章）— S3 关键时序

- 文档版本：v0.1（S3 基线候选）
- 日期：2026-10-24
- 阶段：S3
- 状态：**S3 门禁通过**（AI 自检 + QA 检查清单；见 `docs/10-s3-gate-review.md`）
- 关联：`docs/05-architecture.md`、`docs/06-interfaces.md`、`docs/07-data-model.md`
- 说明：时序中的 URL/Cookie 均为逻辑名称；实际值不得写入日志或文档。所有外部调用以 S2 证据为限。

## 1. 启动与降级

```mermaid
sequenceDiagram
  participant T as Tauri 壳
  participant L as 日志/脱敏
  participant S as SqliteStore
  participant V as KeyringVault
  participant P as StreamProxy
  participant A as AppService
  participant U as React UI

  T->>L: 初始化控制台/滚动文件/panic hook
  T->>S: open(app_data_dir/chaptune.sqlite3) + migrate
  alt 迁移/打开失败
    S-->>T: STORAGE_ERROR
    T->>A: 构建降级服务（库/设置不可用）
  else 成功
    T->>V: 初始化 keyring(windows-native)
    alt 凭据库不可用
      V-->>T: CREDENTIAL_STORE_ERROR
      T->>A: 匿名模式；登录禁用
    end
    T->>P: bind 127.0.0.1:0 + start
    alt 代理启动失败
      P-->>T: PROXY_ERROR
      T->>A: 播放禁用；库可用
    end
    T->>A: 构建 AppService
  end
  T->>U: 打开窗口（标题“聆章”）
  U->>A: get_runtime_config
  A-->>U: proxyBaseUrl/proxyAvailable/appVersion
  U->>A: list_library + get_settings
  A-->>U: 本地元数据（无网络）
  Note over U: 启动不自动请求 Bilibili
```

## 2. 解析视频与生成曲目

```mermaid
sequenceDiagram
  participant U as UI
  participant A as AppService
  participant D as BilibiliAdapter
  participant C as Bilibili API
  participant B as TrackBuilder(core)
  participant S as SqliteStore

  U->>A: parse_video(input)
  A->>D: can_handle(input)
  alt 非法/b23/非 B 站
    D-->>A: INVALID_URL/UNSUPPORTED_URL
    A-->>U: 中文错误（无网络）
  else 合法
    A->>D: resolve_video(input)
    D->>C: GET /x/web-interface/view?bvid
    C-->>D: title/duration/pages
    alt 核心字段缺失/类型错误
      D-->>A: API_CHANGED
      A-->>U: 错误；不写库
    else 成功
      loop 每个 page（API 并发 ≤2）
        D->>C: GET /x/player/v2?bvid&cid
        alt 章节成功
          C-->>D: view_points[]
        else 章节探测失败
          D-->>D: 该P chapters=None + warning
        end
      end
      D->>B: build_tracks(TrackBuildInput)
      B-->>D: tracks + warnings
      D-->>A: ResolvedVideo
      A->>S: upsert_resolved（单事务）
      alt 写库失败
        S-->>A: STORAGE_ERROR（回滚）
        A-->>U: 错误；保留旧库
      else 成功
        A-->>U: ResolvedVideo（video/tracks/warnings）
      end
    end
  end
```

规则：

- 一次用户解析动作只触发一次 `view` + 每P一次 `player/v2`；不请求 playurl。
- API 并发 ≤2；重试最多 1 次且退避 ≥1s；认证/权限 4xx 不重试。
- 章节探测失败只降级该P，不阻塞整个视频；核心字段失败才 `API_CHANGED`。
- 写库在解析完成后短事务执行；网络请求不在事务内。

## 3. 播放曲目：解析流、注册代理、seek

```mermaid
sequenceDiagram
  participant U as UI/Player
  participant A as AppService
  participant S as SqliteStore
  participant D as BilibiliAdapter
  participant C as Bilibili API
  participant P as StreamProxy
  participant W as WebView2 audio

  U->>A: prepare_playback(trackId)
  A->>S: get_track(trackId)
  alt 不存在
    S-->>A: None
    A-->>U: STORAGE_ERROR/曲目已变化
  else 存在
    A->>D: resolve_audio_stream(track)
    D->>C: GET playurl?bvid&cid&fnval=16&fnver=0
    C-->>D: dash.audio[]
    D->>D: 只选 audio/mp4 + mp4a；最高带宽
    alt 无可用音频
      D-->>A: NO_AUDIO_TRACK
      A-->>U: 中文错误
    else 有音频
      D-->>A: AudioStreamDescriptor（https/headers/mime/fallback）
      A->>A: 校验 headers 无 Cookie/Authorization
      A->>P: register(upstream)
      P-->>A: token + 127.0.0.1 URL
      A-->>U: PlaybackSource
      U->>U: 释放旧 audio/token
      U->>W: audio.src = proxyUrl
      W->>P: GET /stream/{token} (Range)
      P->>C: GET CDN URL + Range + Referer/UA（无 Cookie）
      C-->>P: 206 + bytes
      P-->>W: 206 + audio/mp4 + no-store
      W-->>U: loadedmetadata
      U->>W: SeekStrategy.seek(startMs/1000)
      W-->>U: seeked
      U->>W: play()
      W-->>U: playing
    end
  end
```

- 每次播放/重试都重新调用 playurl；不缓存/不持久化 URL。
- 不请求 `dash.video[]` 的媒体 URL。
- 代理 URL 只在前端内存；token 不写日志/DB。
- 播放前若 descriptor `expires_at_ms` 已过期：重新解析一次；仍过期 → `STREAM_EXPIRED`。

## 4. 播放边界、自动下一首与停止

```mermaid
sequenceDiagram
  participant W as audio
  participant U as Player状态机
  participant A as AppService
  participant P as StreamProxy

  loop 每 50ms / timeupdate
    U->>W: 读取 currentTime
    alt currentTime*1000 >= endMs - 50
      U->>W: pause + 清空 src + load()
      U->>A: release_stream(oldToken)
      A->>P: release(token)
      alt 自动下一首开启且存在下一首
        U->>U: 选择下一首 → resolving
      else 关闭或末曲
        U->>U: ended/idle
      end
    end
  end
```

- 停止点目标误差 ≤250ms；50ms 定时器 + `timeupdate` 双保险。
- 关闭自动下一首：到 `endMs` 停止，不切歌。
- 末曲“下一首”：停止，不越界；首曲“上一首”：回到本曲开头。
- 切歌/停止必须先释放旧 audio 与旧 token；不得重叠播放。

## 5. 切歌与旧流中止

```mermaid
sequenceDiagram
  participant U as Player
  participant W as audio
  participant A as AppService
  participant P as StreamProxy
  participant C as CDN

  U->>W: pause()
  U->>W: removeAttribute("src") + load()
  U->>A: release_stream(oldToken)
  A->>P: release(oldToken)
  P->>C: abort upstream request
  P-->>A: 释放并发/缓冲
  U->>A: prepare_playback(newTrackId)
  A-->>U: new PlaybackSource
  U->>W: src = new proxy URL
  Note over U: 不等待旧流自然结束；旧流不得继续下载
```

- P-05 已观察 `client_abort` 121,075 字节后清理；S6 复测。
- 代理在客户端断开/释放时 abort 上游；不得后台预取下一首。

## 6. 流过期与一次重试

```mermaid
sequenceDiagram
  participant W as audio
  participant P as StreamProxy
  participant A as AppService
  participant U as Player
  participant D as BilibiliAdapter
  participant C as API

  W->>P: GET Range
  P->>C: upstream
  C-->>P: 403/410/412
  P-->>A: UpstreamStatusEvent(ExpiredOrForbidden)
  P-->>W: 403/410/412
  A-->>U: playback://stream-error {code: STREAM_EXPIRED}
  U->>W: pause + 清空 src
  U->>A: release_stream(token)
  U->>U: 显示“音频流已过期，请重试”
  U->>A: 用户点击重试 → prepare_playback(trackId)
  A->>D: resolve_audio_stream(track)（仅一次）
  alt 成功
    D-->>A: 新 descriptor
    A-->>U: 新 PlaybackSource
    U->>W: 从 startMs 重新播放
  else 失败
    D-->>A: STREAM_EXPIRED/其他错误
    A-->>U: 保留错误；不循环
  end
```

- D-10：停止当前播放；重试只重新解析一次；不做无缝中途换源。
- 不根据 URL 的 `deadline`/`upsig` 猜测过期（P-06 已证明不可靠）。
- 旧 token 立即释放；新 token 独立。

## 7. Cookie 导入、登录检查与清除

```mermaid
sequenceDiagram
  participant U as AuthPanel
  participant A as AppService
  participant D as BilibiliAdapter
  participant V as KeyringVault
  participant C as Bilibili nav
  participant L as 日志

  U->>A: import_cookie(input)
  A->>D: normalize_credential(input)
  alt 格式非法
    D-->>A: INVALID_COOKIE
    A-->>U: 中文错误（不回显输入）
  else 合法
    A->>V: set_cookie(SecretCookie)
    V-->>A: ok / CREDENTIAL_STORE_ERROR
    A->>D: check_auth()（可选）
    D->>C: GET nav + Cookie（仅 api.bilibili.com）
    C-->>D: isLogin/code
    D-->>A: AuthCheck
    A-->>U: AuthStatus {stored,isLogin}
    A->>L: 只记录 stored/isLogin/traceId，不记录 Cookie
  end

  U->>A: clear_cookie()
  A->>V: clear()
  V-->>A: ok
  A-->>U: AuthStatus {stored:false}
```

- Cookie 只在 `api.bilibili.com` 注入；`www.bilibili.com`/CDN/第三方不注入。
- 导入失败不得把输入写日志/DB/前端持久化。
- 已存 Cookie 但 nav 网络失败：保留 Cookie，返回 `NETWORK_ERROR`；不自动删除。
- 过期/撤销：`-101` + 已存 → `AUTH_EXPIRED`；S6 补测真实过期。

## 8. 离线启动与库视图

```mermaid
sequenceDiagram
  participant U as UI
  participant A as AppService
  participant S as SqliteStore
  participant N as 网络

  U->>A: list_library
  A->>S: SELECT videos/tracks/settings
  S-->>A: 本地元数据
  A-->>U: 库视图（不请求网络）
  U->>A: prepare_playback(trackId)
  A->>N: playurl（网络不可用）
  N-->>A: timeout/DNS error
  A-->>U: NETWORK_ERROR；库数据保留
```

- 离线可查看已解析视频/曲目/设置；不能播放。
- 不清空 DB、不崩溃、不白屏。

## 9. 代理请求生命周期与上限

```mermaid
sequenceDiagram
  participant W as audio
  participant P as StreamProxy
  participant R as Registry/Semaphore
  participant C as CDN

  W->>P: GET /stream/{token} + Range
  P->>R: lookup token
  alt token 未知/已释放
    P-->>W: 404（无上游请求）
  else 方法非 GET/HEAD
    P-->>W: 405（无上游请求）
  else 并发已满
    P-->>W: 429 + Retry-After: 1
  else 允许
    P->>R: acquire 4 路许可
    P->>C: GET upstream + Range + Referer/UA
    C-->>P: 200/206/416
    P-->>W: 透传状态/安全头 + no-store
    loop 流式 chunk（64 KiB）
      P->>R: 计入单流/总预算
      P-->>W: chunk
    end
    W->>P: 客户端断开
    P->>C: abort upstream
    P->>R: 释放许可/预算
  end
```

- 代理只接受注册 token；不接受任意 URL；只 GET/HEAD。
- 后缀 Range 416 透传；不自行拼接。
- 空闲 30s 回收；活动流不回收；退出立即 shutdown。
- 403/410/412/404/416/429/5xx 通过 `UpstreamStatusSink` 通知 app。

## 10. 关闭与缓存清理

```mermaid
sequenceDiagram
  participant U as UI
  participant T as Tauri
  participant P as StreamProxy
  participant S as SqliteStore
  participant F as 文件清理
  participant L as 日志

  U->>T: 关闭窗口
  T->>U: 停止播放（best effort）
  T->>P: shutdown（abort 全部上游）
  T->>S: close/checkpoint
  T->>F: 清理 WebView2 媒体缓存（best effort）
  alt 清理失败
    F-->>T: warning
    T->>L: 记录“下次启动重试”
  end
  T->>L: flush/close
```

- 清理只针对 WebView2 缓存目录，不删除 DB/日志/用户文件。
- 失败不阻止退出；S6 扫描确认无音频负载。
- 下次启动可重试清理；不得因为清理失败而崩溃。

## 11. 异常分支汇总

| 场景 | 时序落点 | 结果 |
|---|---|---|
| 非法 URL / b23 | §2 | `INVALID_URL`/`UNSUPPORTED_URL`；无网络 |
| 视频不存在/`-400`/`-404` | §2 | `VIDEO_NOT_FOUND`；不写库 |
| 无权限/403 | §2 | `ACCESS_DENIED`；不请求音频 |
| 未登录/`-101` | §2/§3/§7 | `AUTH_REQUIRED`/`AUTH_EXPIRED`；提示导入 |
| 风控 `-352` | §2/§3 | `RISK_CONTROL`；不自动循环 |
| 签名 `-412` | §2/§3 | `SIGNATURE_FAILED`；最多一次 |
| 无音频轨 | §3 | `NO_AUDIO_TRACK`；不请求视频 |
| CDN 过期 403/410/412 | §6 | `STREAM_EXPIRED`；手动一次重试 |
| 代理 416 | §9 | `RANGE_NOT_SATISFIABLE`；重新解析 |
| 并发 429 | §9 | `RATE_LIMITED`；`Retry-After` |
| SQLite 损坏 | §1/§8 | `STORAGE_ERROR`；不删库 |
| 凭据库失败 | §7 | `CREDENTIAL_STORE_ERROR`；匿名可用 |
| 网络超时/DNS | §8 | `NETWORK_ERROR`；库保留 |
| 播放器 seek 超时 | §3/§4 | `PLAYBACK_ERROR`；停止/重试 |
