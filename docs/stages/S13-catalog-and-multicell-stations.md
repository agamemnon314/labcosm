# Stage S13 — 五维原型目录底座（`catalog`）与多格占地 / 多操作位“机”实体化

- 阶段卡：**S13（`5M1E Catalog Archetypes & Multi-Cell / Multi-Spot Stations`）**
- 维护日期：2026-12-08
- 上游 E1 证据基线：**RimWorld `1.7.5028 rev893`**（指纹锁 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)）
- 架构基线：[5M1E 游戏化架构总纲](../design-philosophy-5m1e.md) · [架构契约](../architecture.md)
- 前置阶段：[S12：多人协同作业与确定性班次日历](S12-cooperative-work-and-shifts.md)

---

## 1. Minimal Stage Question（最小单步问题）

> **如何在不破坏 `S1–S12` 既有 `19×4` Golden 行为摘要逐位一致性、且不在仿真内核混入任何 UI 颜色/像素依赖的前提下：**
> 1. 建立五维静态原型目录层 `crates/sim-core/src/catalog/`（`EquipmentArchetype`、`FootprintSize`、`WorkerRole`、`ContainerKind`、`StorageCondition`），把设备、人员、物料的领域语义从 `1×1` 无类型占位中分离出来；
> 2. 让“机”（`StationState`）支持矩形多格占地 `width × height`（完整封锁 `NavigationGrid` 内部占格，拦截重叠放置并驱动 `A*` 真实绕行）与有序多协同操作位（`extra_interaction_pos`），使 `S12` 多人协同班组能够分别寻路至不同操作端口并按全取全弃屏障同步作业？

- **显式非目标（冻结边界）**：
  - 深度程序化设备几何剪影（反应器搅拌桨/离心转子/ÄKTA 色谱柱）、容器托盘视觉及空间化 `TaskGraph` DAG 画布留待紧随其后的 **`UI2` 阶段卡**（本卡仅补齐 `sim-app` 的多格包围盒底盘/选框、多操作位地垫、任意占格点击拾取及 `InspectPane` 原型字段显示）；
  - 多房间内墙与气闸门拓扑（`S14`）、温敏容器超窗衰减与 `SopDef`（`S15`）、更衣与疲劳工效（`S16`）不在本卡实现。

---

## 2. Reference Research（`RimWorld 1.7.5028 rev893` 锁定证据）

通过 `rw_harness.py` 实读并锁入 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)（共 `35` 条方法级声明，`S13` 新增 `3` 条）：

| 审计对象 | 文件与行区间 | SHA-256（前 12 位） | 核实行为与 PD World 领域设计决策 |
| --- | --- | --- | --- |
| `Verse.ThingDef` | `Source/Verse/Defs/DefTypes/ThingDef.cs:56-95, 635, 1452-1455` | `93d5cbdece16` | 原型定义携带 `IntVec2 size`（默认 `One`）与单/多操作位配置（`interactionCellOffset` 与 `multipleInteractionCellOffsets` 互斥，`ConfigErrors` 校验冲突）。PD 将静态原型抽象进 `catalog/`，并在 `StationDef`/`StationState` 上定义 `archetype`、`footprint_size`、`interaction_pos` 与 `extra_interaction_pos`。 |
| `Verse.GenAdj` | `Verse/GenAdj.cs:572-599` | `3491177095e0` | `OccupiedRect` 将建筑位置与 `size` 展开为完整 `CellRect` 占格矩形，供寻路网格与放置冲突校验使用。PD 实现 `StationState::footprint_cells()` 按 `[x..x+w) × [y..y+h)` 展开全占格并写入 `NavigationGrid::from_blocked`。 |
| `Verse.ThingUtility` | `Verse/ThingUtility.cs:60-81` | `f56633baafb5` | `InteractionCellsWhenAt` 在 `multipleInteractionCellOffsets` 非空时依次投影多个操作格，否则回退单一 `InteractionCellWhenAt`。PD 为协同班组 `slot_idx` 映射 `station.interaction_spot_for_slot(slot_idx)`（`0 -> interaction_pos`，`k >= 1 -> extra_interaction_pos[k-1]` 或回退主位）。 |
| `TableMachining` / `HiTechResearchBench` | `Data/Core/Defs/ThingDefs_Buildings/Buildings_Production.xml` | `3221c30adc22` | 多格生产工作台（`<size>(3,1)</size>`、`<size>(5,2)</size>`）通过 `ParentName` 继承并附加 `PlaceWorker_PreventInteractionSpotOverlap` 防止操作位重叠。PD 在 `scenario/validate.rs` 与 `world/invariants/structure.rs` 中静态与运行期双重禁止占格/操作位重叠。 |

---

## 3. Reference Experiment 必要性评估

- 本阶段引入的矩形占格展开、非零宽高/不重叠校验以及协同槽位一一映射均为确定性离散网格几何约束与既有 `S12` 到齐屏障的直接组合，无未公开帧边界或随机并发歧义；静态源码审计 + 手算绕行步数与双操作位到达时间线即可完整验证，无需启动外部 `RimWorldWin.exe` 实验。

---

## 4. Independent Design & Architecture Impact

### 4.1 与 RimWorld 的显式领域扩展/差异

1. **左上锚点矩形展开**：RimWorld 使用中心对称 + 旋转调整（`center - (size - 1)/2`）；PD World 当前无建筑动态旋转，采用更直观的左上角锚点 `footprint_pos` 向右下展开 `[x..x+width) × [y..y+height)`，既完全兼容原有 `1×1` 坐标语义，又便于场景 JSON 精确排版与测试手算。
2. **主操作位 + 有序副操作位列表**：RimWorld `multipleInteractionCellOffsets` 与 `interactionCellOffset` 互斥；PD 保留 `interaction_pos` 作为 0 号主端口（确保 `S1–S12` 所有单人场景/测试零改动），并追加 `extra_interaction_pos: Vec<GridPos>` 作为 `1..k` 号副协同端口；当 `extra_interaction_pos` 为空时，多人协同自动共享主操作位，保持 `S12` 行为 100% 等价。
3. **纯语义无像素 `catalog/` 层**：`EquipmentArchetype`（8 类生物工艺/实验室设备原型）、`WorkerRole`、`ContainerKind`、`StorageCondition` 仅表达物理规则与领域类别，不包含 RGB 颜色或屏幕像素。`WorldView` 在默认态上使用 `#[serde(default, skip_serializing_if = "...")]`，保证所有 `S1–S12` `state_digest()` 逐位不变。

### 4.2 Architecture Impact Table（每文件 `≤ 600` 行，每函数 `≤ 100` 行）

| 模块 | 变更内容 | 单一写入者 / 分层与行数检查 |
| --- | --- | --- |
| `crates/sim-core/src/catalog/{mod,equipment,personnel,material}.rs` | 定义 `EquipmentArchetype`、`EquipmentProfile`、`FootprintSize`、`expand_footprint_cells`、`WorkerRole`、`ContainerKind`、`StorageCondition` | 基础层静态不可变原型（`R3` 零 `crate::world`），每文件 `≤ 180` 行 |
| `station.rs` · `worker.rs` · `material/{mod,ledger}.rs` | 新增 `archetype`/`footprint_size`/`extra_interaction_pos`、`role`、`container`/`storage_condition`（全带 `#[serde(default)]`）及只读几何辅助方法 | 领域层只读装配属性；由 `World::new` 从 `ScenarioDef` 一次性装配 |
| `scenario/{mod,validate,presets_s13}.rs` · `world/invariants/structure.rs` | `SCENARIO_SCHEMA_S13`；展开多格占地校验 `InvalidFootprintSize` / `StationFootprintOverlap` / `DuplicateInteractionSpot`；`S13` 旗舰车间预设 | 基础层/不变量层校验，每文件 `≤ 420` 行 |
| `world/{mod,assign/coop,jobs/coop,view}.rs` · `lib.rs` | `blocked_cells` 封锁全占格、`log_station_arrival` 支持多操作位、`coop` 按 `slot_idx` 分配操作格并逐位校验 A* 可达性、`WorldView` 默认省略投影、`lib.rs` 根导出 | 编排层（`coop.rs` 保持 `≤ 560` 行），根 API 满足 `R4` |
| `crates/sim-app` & `crates/sim-wasm` | `CameraProjection::footprint_rect`、多格底盘与选中框、多操作位地垫绘制、全占格点击命中与悬浮提示、多格朝向、`InspectPane` 原型字段及 `S13` 预设/`--smoke-preset s13` | 纯只读消费 `WorldView`，单文件 `≤ 540` 行 |

---

## 5. Hand-Calculated Timelines & Counterexamples（`tests/s13_catalog_and_multicell.rs`）

1. **`s13_01_multicell_footprint_blocks_interior_and_detours_astar`**：
   - `10×6` 房间中放置 `2×2` 设备 `ST1`（锚点 `(3,2)`，占格 `(3,2),(4,2),(3,3),(4,3)`，主操作位 `(5,2)`）；`W1` 初始在 `(2,2)`（紧邻设备左侧）。
   - 直线穿过占格 `(2,2)->(3,2)->(4,2)->(5,2)` 仅 3 步（非法）；合法绕行上侧 `(2,2)->(2,1)->(3,1)->(4,1)->(5,1)->(5,2)` 精确 **`5` 步**，作业 `work_ticks = 3`：必于 `t=5` 到达 `(5,2)`、于 **`t=8`** 完工。
2. **`s13_02_dual_interaction_spots_coop_distinct_cells_and_barrier`**：
   - `2×2` `Bioreactor`（占格 `(3,2)..=(4,3)`）配置主操作位 `(3,4)`、副操作位 `(4,4)`；协同任务 `worker_count = 2`、`work_ticks = 4`。
   - `W1` 在 `(3,5)`（距主位 `(3,4)` `1` 步），`W2` 在 `(7,4)`（距副位 `(4,4)` `3` 步）：
   - `t=0` 原子认领；`t=1` `W1` 抵达 `(3,4)` 并冻结于到达屏障；`t=3` `W2` 抵达 `(4,4)`；`t=4..=7` 同步扣减并于 **`t=7` 同时完工**，终态 `W1.pos == (3,4)`、`W2.pos == (4,4)`（分立两格绝不重叠）。
3. **`s13_03_unreachable_secondary_interaction_spot_prevents_partial_coop_claim`**：
   - 将上述副操作位 `(4,4)` 三面以障碍物/墙体封死（使 `(4,4)` 与工人不可达），主操作位 `(3,4)` 保持连通：
   - 2 人协同高优任务必须在 `t=0` 被全取全弃安全跳过（无半占预约、无 Panic），低优单人主位任务照常于 `t=0` 认领并完工。
4. **`s13_04_validation_rejects_multicell_overlaps_and_bad_sizes`**：
   - 反例覆盖：`footprint_size = 0×2`；`ST1 (2×2)` 与 `ST2 (2×1)` 在 `(4,3)` 边角重叠 1 格；副操作位落在自身占格 `(4,3)` 或另一台设备第二格；主副操作位重复；工人或样品架落在多格设备非锚点占格；以及运行时篡改快照多格尺寸触发 `load_snapshot_json` 拒收。
5. **`s13_05_flagship_snapshot_replay_and_json_parity`**：
   - `scenarios/s13_multicell_bioreactor_lab.json` 与 `ScenarioDef::s13_multicell_bioreactor_lab_default()` 反序列化完全等价；在协同与 `2×1` 绕行中途导出 `SNAPSHOT_SCHEMA_V3` 快照并读档推进，终点 `state_digest()` 与不断档全程运行逐位一致；既有 `19×4` Golden 摘要保持 **0 修改**并追加 `s13` 为第 `20×4` 组 Golden 轨迹。
