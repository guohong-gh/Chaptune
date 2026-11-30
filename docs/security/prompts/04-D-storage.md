# 模块 D：本地存储

> 先完整阅读并遵守 `docs/security/prompts/00-protocol.md`。

## 先读

1. `docs/09-nonfunctional-design.md` §1.1（"SQLite 损坏/注入"）。
2. `docs/07-data-model.md`（表结构与约束，用于判断实现是否偏离设计）。

## 审查范围

- `crates/storage/src/sqlite.rs`（主体）
- `crates/storage/src/lib.rs`
- `crates/storage/src/sqlite/tests.rs`（只用于确认边界行为是否被测）

## 必须回答的问题

1. **SQL 构造方式**：全仓库检索 `format!`、`+`、`push_str` 与 SQL 关键字同现的位置。是否有表名/列名/排序字段被动态拼接（参数化只能绑值，不能绑标识符）？
2. **迁移**：用 `PRAGMA user_version` 还是手工判断？迁移中途失败会留下什么状态（半建表、半加列）？重复执行是否幂等？
3. **事务边界**：多条写语句（如删除播放列表 + 删除其条目）是否包在同一个 `transaction()` 里？没有事务会出现什么不一致？
4. **输入上限**：`rename_track` / `create_playlist` / `rename_playlist` 的字符串是否有长度上限？谁负责截断——前端、命令层还是存储层？若三层都没有，超长输入会怎样（DB 膨胀、UI 卡死）？
5. **DB 路径**：路径来自哪里（`app_data_dir`？环境变量？用户输入？）？是否可能被重定向到任意位置？
6. **文件与并发**：连接是否 `Mutex<Connection>` 且跨 `.await` 持有？是否有 `busy_timeout`？并发写会直接报错吗？
7. **WAL 与退出**：代码里**是否存在 `wal_checkpoint` 调用点**？退出路径是否显式 checkpoint？（强杀后 `-wal` 是否残留明文属运行期行为，写进「验证清单」，不作静态结论）
8. **损坏恢复**：`integrity_check` 有吗？DB 损坏时是 panic、静默重建（丢数据）还是报错？

## 报告

写入 `docs/security/review-D-storage.md`。凡是"前端已经限制了长度"的判断，必须给出前端那处代码的 `路径:行号`，否则按"未限制"记。
