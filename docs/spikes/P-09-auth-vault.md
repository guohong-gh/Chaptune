# P-09 登录/SESSDATA 与安全存储 — 执行记录

- 状态：**有条件通过（真实登录核心通过；过期/撤销、跨域、权限细分 `[未验证]`）**
- 执行日期：2026-10-22（安全存储）；2026-10-24（真实认证）
- 环境：Windows 11 Build 26300；Rust 1.99.1；`keyring 3.6.3`；Node.js 22.20.0。
- 关联：FR-12、FR-13、NFR-09、AC-06、AC-09。
- 敏感信息：本记录不含真实 Cookie/SESSDATA；真实凭据只写入本机 Windows Credential Manager，探针完成后已删除；夹具为脱敏计数。

## 1. 安全存储（已执行）

- 最小 Rust spike：`spikes/vault-probe`。
- 使用 `keyring::Entry::new("com.chaptune.probe", "sessdata-sentinel")`。
- **重要配置发现**：`keyring 3.6.3` 的 `default` features 为空；不显式启用 `windows-native` 时会退化为内存 mock 存储（同进程可读写、跨进程读不到，且不会写入 Credential Manager）。本探针已改为 `keyring = { version = "3", features = ["windows-native"] }`，并重新执行。
- 跨进程结果（每次启动独立进程）：

```text
write_ok
read_ok prefix=SENTINEL_V1_
update_ok
read_ok prefix=SENTINEL_V2_
delete_ok
read_error=No matching entry found in secure storage
```

- `cmdkey /list` 中可见目标：`LegacyGeneric:target=sessdata-sentinel.com.chaptune.probe`，用户名为 `sessdata-sentinel`；删除后再查已不再显示；未打印密码。
- 说明：启用 `windows-native` 后确实使用 Windows Credential Manager；写入、跨进程读取、更新、删除均生效，删除后读取返回无条目。
- 未验证：应用进程崩溃后的残留、多个 Windows 用户账户隔离、凭据轮换、凭据管理器策略禁用时的错误映射。
- **生产约束**：必须显式启用 `windows-native`（或改用 DPAPI 并走 CR）；不得使用无 feature 的 mock 后端，也不得把“同进程读写成功”当成凭据库通过。

## 2. 真实认证（已执行 2026-10-24）

- 用户在自己的终端运行 `spikes/auth-probe/write-sessdata.cmd`，通过隐藏输入把测试账号 SESSDATA 写入 Windows Credential Manager；未在聊天/仓库/普通文件中传递。
- `auth-probe status` 返回 `present`；`cmdkey /list` 可见 `LegacyGeneric:target=bili-test-sessdata.com.chaptune.probe`。
- 只读探测（独立进程读取凭据；`Cookie: SESSDATA=<redacted>`）结果：

| 请求 | 结果 |
|---|---|
| `GET /x/web-interface/nav` | HTTP 200，`code=0`，`isLogin=true`，`message=OK` |
| `GET /x/web-interface/view?bvid=BV1Xdnc6jEbL` | `code=0`，1 个分P，标题存在 |
| `GET /x/player/v2?bvid=BV1Xdnc6jEbL&cid=42895607731` | `code=0`，`view_points` 6 段 |
| `GET /x/player/playurl?...&fnval=16` | `code=0`，`dash.audio` 3 条 |

- 结论：**SESSDATA 单独足以让本次公开样本的 `nav` 返回登录态；`player/v2` 与 `playurl` 也正常。** 未使用 `buvid3`/`bili_jct`，因此“最小 Cookie 集合”只证明了 SESSDATA 路径。
- 脱敏夹具：`docs/spikes/fixtures/P-09-auth.json`（只含 code/isLogin/计数/布尔值，不含 Cookie、SESSDATA、用户名或完整 URL）。
- 验证完成后已执行 `auth-probe delete`；`status=absent`，`cmdkey` 不再显示目标。
- 负向对照（无 Cookie / 伪造 SESSDATA）：`nav` 返回 `code=-101`、`isLogin=false`；说明未登录/失效路径可识别。

### 仍未验证

- 真实 SESSDATA **过期/被撤销**后的具体错误与恢复；没有主动注销测试账号（避免影响账号）。
- 私有、付费、充电专属、地区限制内容的权限错误；没有可用样本，也未尝试绕过。
- Cookie 是否会被发送到非 B 站域：本探针只对 B 站 API 设置 Cookie；生产代理的 host 白名单与重定向行为需在 S5/S6 验证。
- 完整 Cookie（含 `bili_jct` 等）的导入格式与最小集合。

## 3. 结论

- **安全存储通过**：启用 `windows-native` 后，Windows Credential Manager 可跨进程写入/读取/更新/删除，满足“不把 SESSDATA 明文放配置文件”的基本要求；但必须显式启用该 feature。
- **真实认证核心通过**：测试 SESSDATA 单独使 `nav.isLogin=true`，`view`/`player/v2`/`playurl` 均返回 `code=0`；凭据跨进程可读，测试后删除。
- **P-09 为有条件通过**：过期/撤销、跨域 Cookie、权限细分与完整 Cookie 仍未验证；不得声称 AC-09 全部通过。
- 因此 S2 门禁仍未关闭，S3 不能开始。

## 4. 解除剩余条件所需

1. 过期/撤销：用测试账号主动注销或等待 SESSDATA 失效，再执行一次 `nav`/`playurl`，记录 `-101` 或其他错误；不得影响真实用户账号。
2. 权限细分：准备私有/付费/地区限制样本，只观察错误提示，不尝试绕过。
3. 跨域：在 S5/S6 的本地代理中构造重定向到非 B 站域，断言不携带 Cookie；本探针不覆盖生产代理。
4. 用户已选择保留登录功能，**不采用 CR-01 匿名 MVP**；若未来改变范围，需重新开 CR 并更新 FR-12/AC-09。

## 5. 对 S3 的影响

- P-09 核心已通过，但过期/跨域/权限条件未闭环；S3 的认证/安全存储实现不得声称 AC-06/AC-09 全部通过。
- 代理必须默认不带 Cookie；只有 B 站 API/媒体 host 白名单请求才注入凭据，且日志只记录“已注入/未注入”。
