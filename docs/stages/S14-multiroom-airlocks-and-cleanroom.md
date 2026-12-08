# Stage S14 — 多房间隔离、气闸通行与洁净度闭环（“环”）

- 阶段卡：**S14（`Multi-Room Partitions, Airlocks & Cleanroom Evolution`）**
- 维护日期：2026-12-08
- 上游 E1 证据基线：**RimWorld `1.7.5028 rev893`**（指纹锁 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)）
- 架构基线：[5M1E 游戏化架构总纲](../design-philosophy-5m1e.md) · [架构契约](../architecture.md)
- 前置阶段：[UI2：五维功能美术与空间 `TaskGraph`](UI2-diegetic-art-and-dag-view.md)

---

## 1. Minimal Stage Question（最小单步问题）

> **如何在不破坏 `S1–S13` 既有 `20×4 = 80` 组 Golden 行为摘要逐位一致性的前提下，把单一房间物理空间扩展为多房间 + 门禁系统：**
> 1. 根据隔墙与门（`DoorDef`）在启动与读档时确定性切分独立密封房间（`RoomState` / `RoomZoneKind`），若围合缺失导致不同分区种子连通合并则在启动时报错拦截；
> 2. 在 `NavigationGrid` 与 `PawnPather` 中接入整数加权格子通行代价（`traversal_ticks`）与门内滞留倒计时（`step_ticks_left`），让人员穿过互锁气闸门真实耗费多 Tick；
> 3. 引入车间运行发尘（`cleanliness_permille` 按活跃工艺 Tick 衰减）、低洁净阻塞门控（`RoomCleanlinessTooLow`）与室内消杀（`FacilityRole::RoomSanitize` / `Command::EnqueueRoomSanitize`）完整闭环，并在 `sim-app` 绘出分区地坪与门体状态？

- **显式非目标（冻结边界）**：
  - 温敏容器台面暴露计时腐败与 `SopDef` 配方模板实例化留待 **`S15`**；
  - 跨洁净区换装/更衣时间与疲劳/休息恢复模型留待 **`S16`**。

---

## 2. Reference Research（`RimWorld 1.7.5028 rev893` 锁定证据）

通过 `rw_harness.py` 实读并锁入 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)（累计 `42` 条方法级声明，`S14` 新增 `4` 条）：

| 审计对象 | 文件与行区间 | SHA-256（前 12 位） | 核实行为与 PD World 领域设计决策 |
| --- | --- | --- | --- |
| `RimWorld.Building_Door` | `Source/RimWorld/Thing/Building/Various/Building_Door.cs:388-416` | `3941142f73c3` | 门作为房间边界分割不同 `Room`，对授权人员可通行但触发开/关与通行延迟。PD 将门视为拓扑分隔边界且可在 `NavigationGrid` 配置通行代价 `traversal_ticks`。 |
| `Verse.AI.Pawn_PathFollower` | `Verse.AI/Pawn_PathFollower.cs:617-730` | `8d4b5cb0ad25` | `SetupMoveIntoNextCell` 按 `CostToMoveIntoCell` 计入格子权重，并使用 `nextCellCostLeft` 在门/慢格内消耗多 Tick。PD 为 `PawnPather` 增加 `step_ticks_left` 实现多 Tick 气闸驻留。 |
| `Verse.RegionAndRoomUpdater` | `Verse/RegionAndRoomUpdater.cs:66-140` | `ac06f8bb6233` | 沿墙与门边界对室内连通格泛洪聚合形成离散 `Room`。PD 在 `environment/topology.rs` 用确定性四邻域泛洪构建 `RoomState`，并校验分区种子互不泄漏合并。 |
| `RimWorld.RoomStatWorker_Cleanliness` | `RimWorld/RoomStatWorker_Cleanliness.cs:8-26` | `1d9edbce091a` | 按密闭房间统计整体洁净指标。PD 抽象出整数 `cleanliness_permille`（0..=1000‰）及洁净室下限阈值 `min_cleanliness_permille`。 |
| `DoorBase` / `Autodoor` / `Cleanliness` | `Data/Core/Defs/.../Buildings_Structure.xml` & `RoomStats.xml` | `5e4f3958b557` / `5bac24103c89` | 原版通过 XML `Def` 定义门与房间洁净阶段阈值。PD 在 `catalog/environment.rs` 定义纯语义 `RoomZoneKind` 与 `DoorKind`。 |

---

## 3. Reference Experiment 必要性评估

- 本阶段的加权 A* 代价（Dijkstra + admissible 曼哈顿启发 `cell_cost >= 1`）、气闸门多 Tick 驻留递减、静态墙门泛洪连通性及整数千分比衰减均为确定性整数状态机，不涉及并发/异步不确定性；静态源码依据与手算路径总耗时即可完备验证。

---

## 4. Independent Design & Architecture Impact

### 4.1 与 RimWorld 的显式领域扩展/差异
1. **静拓扑分区 + 活跃工艺发尘**：PD 的 `S14` 工况重点是生物车间洁净室分区门禁与消杀恢复闭环，因此以场景静态隔墙与门构建固定房间拓扑（不做运行期动态造墙拆墙），洁净度按活跃工艺节点每秒发尘衰减，并由 `FacilityRole::RoomSanitize` 独立原子任务或 `Command::EnqueueRoomSanitize` 恢复至 `1000‰`。
2. **老剧本 Zero-Diff 兼容**：当场景 `doors` 与 `room_zones` 均为空时，`EnvironmentState` 保持 `is_empty() == true`，序列化全部跳过，确保 `S1–S13` `20×4 = 80` 组 Golden 摘要逐位不变。

### 4.2 Architecture Impact Table（每文件 `<= 600` 行，每函数 `<= 100` 行）

| 模块 | 变更内容 | 单一写入者 / 分层与行数检查 |
| --- | --- | --- |
| `crates/sim-core/src/ids.rs` & `catalog/environment.rs` | 新增 `RoomId`、`DoorId`、`RoomZoneKind`、`DoorKind` | 基础/原型层，`R3` 零 `crate::world` |
| `crates/sim-core/src/environment/{mod,topology}.rs` | `DoorDef`/`DoorState`/`RoomZoneDef`/`RoomState`/`EnvironmentState`、`build_environment`、唯一写者方法 `shed_active_rooms` / `sanitize_room` / `notify_door_activity` | `R2` 写禁令 `RE_CLEANLINESS_WRITE` 仅允许本模块写 `.cleanliness_permille` |
| `spatial/grid.rs` & `job/pather.rs` | `from_blocked_and_costs` / `path_ticks`；`PawnPather.step_ticks_left` + `pather_tick_with_cost` | 基础/领域层，保持单格默认成本=1（老场景无 diff） |
| `world/{mod,env_exec,command,enqueue,view}.rs` · `task/{mod,spec,batch}.rs` · `assign/{claim,coop}.rs` | `FacilityRole::RoomSanitize`、`TaskBlockReason::RoomCleanlinessTooLow`、`Command::EnqueueRoomSanitize`、洁净门槛拦截与活跃发尘推进、`WorldView.rooms/doors` | `env_exec.rs` 承载环境调度，防止 `world/mod.rs` / `claim.rs` 超 `600` 行 |
| `scenario/{mod,validate,validate_env,presets_s14}.rs` · `invariants/structure.rs` | `SCENARIO_SCHEMA_S14`、门/房启动校验与运行期不变量、`s14_cleanroom_airlock_lab.json`（15×9 4房3门） | 基础/不变量层校验，单文件 `<= 550` 行 |
| `crates/sim-app` & `crates/sim-wasm` & `web` | `art/environment.rs`（分区地坪/洁净警戒框/双叶气闸门动画）、气闸原地滞留插值、`派发消杀` HUD、`WasmWorld::default_s14()` 与 WASM parity | 只读消费 `WorldView` |

---

## 5. Hand-Calculated Timelines & Counterexamples（`tests/s14_cleanroom_and_airlocks.rs`）

1. **`s14_01_airlock_traversal_ticks_and_weighted_astar_route_selection`**：
   - `W1` 从 `(4,3)` 经 `3`-tick 气闸门 `(6,3)` 前往 `(8,3)`：路经 `(5,3)` 1t -> `(6,3)` 1+2=3t（在门格内 `step_ticks_left` 从 2->1->0，`t=4` 仍在门内！）-> `(7,3)` 1t -> `(8,3)` 1t，总 `walk_ticks = 6`；再做 2t 作业于 `t=8` 完工。
   - 双通道对照：短路径过 `5`-tick 气闸总耗大于稍绕行 `1`-tick 门通道，A* 自动选择总 Tick 更小的路线。
2. **`s14_02_cleanliness_shedding_blocks_grade_b_process_until_room_sanitize_completes`**：
   - B级房初值 `830‰`（最低 `800‰`）、每 Tick 发尘 `20‰`：`T1` 运行 `3` Tick 降至 `770‰`，随后 `T2` 准确触发 `TaskBlockReason::RoomCleanlinessTooLow { room_id: RM1, current_permille: 770, required_permille: 800 }`；执行 `RoomSanitize`（或 `Command::EnqueueRoomSanitize`）完工后恢复 `1000‰` 并立即唤醒 `T2`。
3. **`s14_03_enclosed_room_flood_fill_and_breach_detection_counterexamples`**：
   - 正常隔墙切分出准确细胞数；故意打通隔墙使 B/C 两区种子连通则触发 `DuplicateRoomZoneSeed` 拒收；门与障碍/工位重叠、`traversal_ticks=0`、`cleanliness > 1000` 全拒收。
4. **`s14_04_mid_airlock_and_dirty_room_snapshot_v3_roundtrip_and_tamper_reject`**：
   - 工人滞留气闸 `t=3` 读档推进至终点与连续运行摘要完全一致；篡改快照 `cleanliness_permille = 1500` 被 `load_snapshot_json` 拒收。
5. **`s14_05_flagship_s14_json_parity_replay_and_golden_invariance`**：
   - `s14_cleanroom_airlock_lab.json` 与 `ScenarioDef::s14_cleanroom_airlock_lab_default()` 等价，全流程完赛并兼容 `World::replay`；既有 `20×4 = 80` 组 Golden 摘要 `0` 修改，扩展为 `21×4 = 84` 组。
