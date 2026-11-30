# 模块 A：认证与凭据

> 先完整阅读并遵守 `docs/security/prompts/00-protocol.md`。

## 先读

1. `docs/09-nonfunctional-design.md` §1.1 威胁模型、§1.2 凭据生命周期、§1.3 Cookie 注入边界。
2. `docs/06-interfaces.md` 中与 auth / account 相关的接口定义。

## 审查范围（只审这些，不要扩散）

- `crates/auth-vault/src/lib.rs`、`tests.rs`
- `crates/adapters/src/bilibili/auth.rs`、`auth/tests.rs`
- `crates/adapters/src/bilibili/wbi.rs`、`md5.rs`
- `src/components/QrLoginPanel.tsx`、`AuthPanel.tsx`（对应 `.test.tsx` 只核 fixture 里的凭据字面量，见问题 8）
- `src/lib/account.ts`
- `src-tauri/src/commands.rs` 中 `import_cookie` / `clear_cookie` / `get_auth_status` / `check_auth` / `get_account_profile`

## 必须回答的问题

1. `Secret` 类型是否可能被间接输出？追踪三条出口：`tracing` 日志、错误类型（`thiserror` 的 `#[error]` 插值）、返回给前端的 serde 结构。有没有哪条路径把 cookie 明文带出去了？
2. `normalize_credential` / cookie 规范化函数能否被绕过？分别验证：空串、纯空白、超长（**>16 KiB**，契约上限见 `docs/06-interfaces.md §3.3`、`src-tauri/src/commands.rs:197`、`crates/adapters/src/bilibili/auth.rs:9`）、含 `\r\n`、含 `;` 注入多个字段、含非法字符。绕过后果是什么？
3. 二维码登录轮询：轮询上限、退避、取消路径。用户关闭对话框后轮询是否继续？`qrcode_key` 是否进日志或前端持久化？轮询失败是否无限重试？
4. 失败分支（401/403/解析失败）是否回显 cookie 片段、长度、前缀或完整请求头？
5. 凭据条目：service/user 是否为固定常量、名字是否可预测？`clear_cookie` 删除后是否**回读复核** `status=absent`？（OS 层 ACL、同机其他进程能否枚举，属运行期行为，写进报告「验证清单」，不作为静态结论）
6. WBI 签名：md5 拼接是否可预测、时间戳是否用本机时钟、签名参数是否包含可被重放的长期值？
7. 前端 `AuthPanel` 的输入框值在提交后是否真的清空？是否落在 React state 之外（DOM value、localStorage、URL）？
8. 测试 fixture 里的凭据字面量：**逐个列出实际命中的字符串**，并判定是哨兵还是真值。只写"未发现"不算完成。

## 报告

写入 `docs/security/review-A-auth.md`，按协议五节格式。
