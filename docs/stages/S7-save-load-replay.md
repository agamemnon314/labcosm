# S7：保存到一半，恢复后继续（版本化快照与命令重放）

- 阶段卡：**S7（`Mid-Run Snapshot & Replay`）**
- 维护日期：2026-12-07
- 上游 E1 证据基线：**RimWorld `1.7.5028 rev893`**（[rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)）
- 前置阶段：[S6：人员可以离开，设备继续运行](S6-autonomous-station.md)

---

## Step 1：最小问题与严格隔离边界

> **当模拟正处于“人员在途行走 / 人工在位操作 / 设备独立自动运行 / 他人等待队列”任意中间时刻时，如何序列化世界状态并在加载前校验版本与结构不变量，使恢复后继续推进与连续运行产出完全一致的结果，且损坏或旧版存档绝不破坏运行中的世界？**

---

## Step 2：Reference Research（`RimWorld 1.7.5028 rev893`）

- `Verse/GameDataSaveLoader.cs`（`SaveGame` / `CheckVersionAndLoadGame`）在写入根节点前先写元数据版本头（`ScribeMetaHeaderUtility.WriteMetaHeader`），加载先验版本与完整性再切换 `Current.Game`。
- `Verse/TickManager.cs` 将 `ticksGameInt`、`curTimeSpeed` 等时钟状态序列化（`IExposable`），加载后继续同一整数逻辑时钟推进。
- `Verse.AI/Pawn_JobTracker.cs`、`RimWorld/Building_WorkTableAutonomous.cs` 与 `Bill_Autonomous.cs` 将 `curJob`、`curDriver`、路径队列、`activeBill` 与 `formingTicks`、`state` 一并持久化，而非只保存统计计数。

---

## Step 3 & Step 4：Independent Design

1. 新增 [`snapshot.rs`](../../crates/sim-core/src/snapshot.rs)：定义 `SNAPSHOT_SCHEMA_V1 = "pd-world-snapshot-v1"`、`WorldSnapshot`、`RecordedCommand`、`SnapshotError`、`ReplayError`。
2. `World` 记录所有已被接受的外部命令（`command_log` + 单调 `next_command_seq`，被拒绝的命令绝不写入以维持原子零副作用）；`load_snapshot` 在替换世界前强制执行版本校验与 `validate_invariants()`，并清零残留小数帧累积 `real_time_accum_secs`。
3. 校验失败时 `try_replace_from_snapshot_json` 返回结构化 `SnapshotError` 并保持当前运行世界 100% 未修改。

### 手算预期时间线（`scenarios/s7_save_restore.json`）
- `W1` 从 `(1,1)` 步行 3 格到 `(4,1)`（`[0,3)`），人工启动 `2t`（`[3,5)`）后于 `t=5` 释放空闲，设备独立自动运行 `6t`（`[5,11)`）于 `t=11` 完成 `T1`；
- `W2` 在 `(6,1)` 持有 `T2` 并排队等待，直到 `t=11` 设备释放后步行 `2` 格（`[11,13)`）+ 人工检查 `4t`（`[13,17)`），于 `t=17` 完成 `T2`（累计完成数 `2`）。
- 分别于 `t=1`（行走中+等待）、`t=4`（人工操作+等待）、`t=7`（自主运行+W1空闲+W2等待）保存快照再恢复推进至 `t=20`，状态及摘要均须与连续运行完全一致。
