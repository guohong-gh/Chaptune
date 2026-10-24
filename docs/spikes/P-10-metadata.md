# P-10 视频元数据/分P字段 — 执行记录

- 状态：**通过**
- 执行日期：2026-10-22
- 环境：Windows；Node.js v22.20.0；公开视频；未登录。
- 关联：FR-03、FR-04、AC-01。
- 敏感信息：仅公开视频元数据。

## 1. 实际执行

### 多P样本

- bvid：`BV1SknF6KE5g`
- 标题：《绝区零》菲欧妮EP | 1% Battery Girl 低电量女孩
- `duration=904`
- `pages` 长度 4：

| page | cid | part | duration |
|---|---|---|---|
| 1 | 42888006782 | 《绝区零》菲欧妮EP | 229 |
| 2 | 42888069708 | 日-《绝区零》菲欧妮EP | 225 |
| 3 | 42888070158 | 英-《绝区零》菲欧妮EP | 225 |
| 4 | 42888071892 | 韩-《绝区零》菲欧妮EP | 225 |

- 4 个分P时长合计 904，与总时长一致。

### 额外多P样本（覆盖 3 个以上）

| bvid | 标题 | 总时长 | 分P数 | 分P时长合计 | 差值 |
|---|---|---:|---:|---:|---:|
| `BV1zua36mEfH` | 【星穹铁道】爱,幽灵与机器人 活动攻略 | 996 | 7 | 996 | 0 |
| `BV1jeJX6bEY5` | 【昨日海】YW-EX-1至YW-EX-8挂机流 | 1484 | 9 | 1484 | 0 |
| `BV1pFhd6zEPZ` | 【4K自然人文纪录片】极致新疆（6集全） | 17723 | 6 | 17723 | 0 |

- 三个样本的 `pages[].page` 连续、`cid` 唯一、`part` 非空；每个分P的 `duration` 均为秒。
- 夹具：`docs/spikes/fixtures/P-10-metadata.json`，保留 bvid/title/duration/pages 的 cid/page/part/duration，不含 URL/Cookie。

### 单P样本

- bvid：`BV1Xdnc6jEbL`
- 标题：中文已死：为什么我们越来越不敢好好说话？
- `duration=427`
- `pages` 长度 1：cid 42895607731，part 同标题，duration 427。
- 该样本的 `player/v2` 返回 6 条 `view_points`（见 P-02）。

### 字段

`view.data` 可稳定读取：`bvid`、`title`、`duration`、`pages[].cid`、`pages[].page`、`pages[].part`、`pages[].duration`。未发现需要 WBI 才能读取这些字段。

## 2. 结论

- 视频/分P字段足以支撑 AC-01 的曲目列表生成；4/4 样本（4 个多P + 1 个单P）字段可读，分P时长合计与总时长差值均为 0。
- 多P无章节时，按分P生成 Track：start=0，end=分P时长，标题取 part。
- 单P有章节时，按章节生成 Track；单P无章节时整段单曲。
- 缺失字段/分P为空/时长缺失等异常未实际抓取，`[未验证]`；S4 用 fixture 覆盖。

## 3. 对 S1/S3 的影响

- FR-03/FR-04 的数据来源明确：`view` 提供视频/分P，`player/v2` 提供 `view_points`。
- 解析阶段应同时保存 `cid`，播放时按 Track 的 cid 重新获取音频流。
- 分P标题可能重复（本例前三个前缀不同），UI 需允许重复标题，不应以标题作为唯一键；使用 cid/稳定 ID。
