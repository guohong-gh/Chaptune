## 关联

- 任务：T-xx
- 需求：FR-xx / NFR-xx（行为变更必填；范围或验收标准变更时附 CR-xx）

## 变更说明

<!-- 做了什么、为什么、影响范围；接口、架构、数据或安全变更需附评审记录 -->

## 验证

CI（`.github/workflows/ci.yml`）会执行同等检查；本地至少执行以下命令并贴关键输出。

前端（语句/行覆盖率 ≥60%，见 `vite.config.ts`）：

```powershell
npm run lint
npm test
npm run coverage
npm run build
```

Rust（workspace 行覆盖 ≥70%，关键 crate ≥80%）：

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo llvm-cov --workspace --fail-under-lines 70
cargo llvm-cov -p chaptune-core --fail-under-lines 80
cargo llvm-cov -p chaptune-adapters --fail-under-lines 80
cargo llvm-cov -p chaptune-stream-proxy --fail-under-lines 80
cargo llvm-cov -p chaptune-storage --fail-under-lines 80
```

结果摘要：

<!-- 粘贴失败/通过的关键行；完整日志不必提交 -->

## 测试与验收

- 新增/修改的测试：
- 覆盖的验收标准（AC-xx）：

## 文档与追踪

- [ ] 已更新 `docs/02-traceability.md`（任务或需求状态变化时）
- [ ] 已更新 `CHANGELOG.md`（用户可见变更）
- [ ] 已更新相关设计/测试文档（如适用）

## 安全自查

- [ ] 未提交真实 Cookie/SESSDATA、签名流 URL、音频/视频文件、数据库或日志
- [ ] 涉及日志、凭据、文件写入或网络请求时，已说明脱敏与边界处理
- [ ] 未新增下载、导出、离线缓存或绕过权限的能力

## UI 变更

<!-- 有 UI 变更时附截图或录屏（不含敏感信息）；无则删除本节 -->
