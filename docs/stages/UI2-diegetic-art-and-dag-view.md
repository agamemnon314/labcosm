# Stage UI2 — 五维原型功能美术与空间 `TaskGraph` 可视化

- 阶段卡：**UI2（`5M1E Diegetic Vector Art & Interactive Spatial TaskGraph`）**
- 维护日期：2026-12-08
- 上游 E1 证据基线：**RimWorld `1.7.5028 rev893`**（指纹锁 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)）
- 架构基线：[5M1E 游戏化架构总纲](../design-philosophy-5m1e.md) · [架构契约](../architecture.md)
- 前置阶段：[UI1：空间布局与 60-FPS 矢量表现](UI1-visual-animation-and-hud.md) · [S13：原型目录与多格设备](S13-catalog-and-multicell-stations.md)

---

## 1. Minimal Stage Question（最小单步问题）

> **如何在严格零改动 `sim-core` 仿真规则、`WorldView` 序列化字段与 `20×4 = 80` 组既有 `state_digest()` 摘要的前提下，把 `S13` 确立的五维语义原型全面转化为可读的 2.5D 叙事性功能美术：**
> 1. **机**：按 `EquipmentArchetype` 分件重绘 `Bioreactor`（搅拌反应釜与溶氧脉冲）、`ChromatographySkid`（ÄKTA 层析柱与 UV280 峰）、`Centrifuge`（高速转子）、`BiosafetyCabinet`（层流罩）、`MixerBench`、`QcAnalyzer`、`ReportDesk` 与 `DiagnosticBench`；
> 2. **人 & 料**：按 `WorkerRole` 绘制差异化洁净服特征，按 `PawnRenderUtility` 朝向偏移手端托盘并绘制 `ContainerKind`（96孔板/洗脱液袋/储液桶/冻存管/标准管）与 `StorageCondition`（`4°C`/`-80°C`）温区标牌；
> 3. **法 & 空间联动**：移除旧版 `stations[0] -> stations[1]` 硬编码连线，改为由 `TaskGraphView.edges` / `FollowupStep` 驱动的空间工艺流向曲线，并在 `Tasks` 抽屉提供交互式双通道 `TaskGraph` DAG 视图（与场景设备双向联动选中与悬浮高亮）？

- **显式非目标（冻结边界）**：
  - 多房间内墙隔断、真实气闸门与房间洁净度/温区演化留待 **`S14`**；
  - 温敏容器台面暴露衰减与可复用 `SopDef` 模板留待 **`S15`**；
  - 洁净更衣与疲劳工效留待 **`S16`**。

---

## 2. Reference Research（`RimWorld 1.7.5028 rev893` 锁定证据）

通过 `rw_harness.py` 实读并锁入 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)（新增 `3` 条方法级声明，累计 `38` 条）：

| 审计对象 | 文件与行区间 | SHA-256（前 12 位） | 核实行为与 PD World 呈现决策 |
| --- | --- | --- | --- |
| `MainTabWindow_Research` | `RimWorld/MainTabWindow_Research.cs:844-1012` | `c4dca3330312` | `ListProjects` 采用两遍连线绘制（Pass 0 默认淡线、Pass 1 选中前置/后继加粗高亮线），随后渲染按状态着色的节点卡与内嵌进度填充。PD 在 `hud/task_dag.rs` 采用拓扑分层布局 + 两遍连线与双向选中高亮。 |
| `CompAffectedByFacilities` | `RimWorld/CompAffectedByFacilities.cs:317-330` | `aef3251cd1c7` | `PostDrawExtraSelectionOverlays` 从 `parent.TrueCenter()` 向关联设备 `TrueCenter()` 画线，并区分启用/停用材质。PD 在 `art/flow_overlay.rs` 按 `TaskGraph.edges` 连接多格占地真中心，按进行/阻塞/完工状态着色并展示 GPR 标签。 |
| `Verse.GenDraw` | `Verse/GenDraw.cs:140-290` | `3b26d5cef04e` | 世界空间线段与选中连线在世界坐标映射后叠加绘制于地面与建筑之间。PD 在地图地坪与设备图层之间叠加双遍曲线与移动脉冲箭头。 |
| `Verse.PawnRenderUtility` | `Verse/PawnRenderUtility.cs:159-210` | `ecd4daebbcb5` | `CalculateCarriedDrawPos` 按 `Rot4` 朝向施加手持物品位置与前后遮挡偏移（东/西侧移、北后置、南前置）。PD 按研究师 `Rot4` 在双手方位绘出实时移动的多品托盘与容器剪影。 |

---

## 3. Reference Experiment 必要性评估

- `UI2` 属于纯客户端 `egui::Painter` 矢量渲染、拓扑排布与 HUD 交互表现，不涉离散仿真 Tick 边界或并发规则歧义；基于已锁定的两遍连线与朝向手持偏移机制，结合 `sim-app` 单元测试与 Native OpenGL 截图实检即可闭环验证。

---

## 4. Independent Design & Architecture Impact

### 4.1 领域隔离与无幻觉原则
1. **严格零 `sim-core` 状态/摘要变更**：`sim-app` 通过 `sim_core::` 根导出只读消费 `WorldView`、`TaskGraphView`、`EquipmentArchetype`、`WorkerRole`、`ContainerKind`、`StorageCondition`，`behavior_digests.json` 全部 `20×4 = 80` 组既有摘要零修改。
2. **数据驱动消灭硬编码猜测**：废除旧 `art/station.rs` 中的 `station.id.0 >= 2` 与 `art/mod.rs` 中的 `view.stations.len() >= 2` 无边直线，及 `art/pawn.rs` 中仅凭 `worker.id.0 == 1` 判断眼镜的写法；所有视觉特征全部映射到 `EquipmentArchetype` / `WorkerRole` / `ContainerKind` / `StorageCondition` / `TaskGraphView`。

### 4.2 Architecture Impact Table（每文件 `<= 600` 行，每函数 `<= 100` 行）

| 模块 | 变更内容 | 单一写入者 / 分层与行数检查 |
| --- | --- | --- |
| `crates/sim-app/src/app/{mod,commands,smoke}.rs` | 拆出 `commands.rs` 释放 `app/mod.rs` 篇幅；新增 `TasksUiState`（`Dag`/`List`、`selected_task`、`hovered_task`）；增加 `ui2` / `ui2_s11_3` 冒烟预设 | 客户端表现状态仅属 `PdLabApp`，`app/mod.rs` `< 400` 行 |
| `crates/sim-app/src/art/containers.rs` & `storage.rs` | `ContainerKind` 5 类矢量容器造型与 `StorageCondition` 温区边框/温度角标 | 纯只读消费 `SampleView` / `StorageSlotView` / `TypedReagentLedgerView` |
| `crates/sim-app/src/art/pawn.rs` & `portrait.rs` | 按 `WorkerRole` 绘制洁净服/面罩/眼镜差异，按 `Rot4` 朝向偏移 `CarryTray` 多品托盘，按 `EquipmentArchetype` 绘制顶栏微缩图标 | 纯只读消费 `WorkerView` / `StationView` |
| `crates/sim-app/src/art/stations/{mod,common,upstream,downstream,support}.rs` | 按 `EquipmentArchetype` 拆分为 5 个模块绘制 8 类动态 2.5D 设备剪影与多格适配进度条/CIP徽标 | 删除旧单文件 `station.rs`，每文件 `<= 260` 行 |
| `crates/sim-app/src/art/flow_overlay.rs` & `art/mod.rs` | 移除硬编码连线；从 `TaskGraph.edges` + `FollowupStep` 提取空间流向链接做双遍脉冲弧线叠加，并附带单元测试 | 零实体状态改写，只读消费 `WorldView` |
| `crates/sim-app/src/hud/{task_dag,drawer_tasks,mod,colonist_bar,inspect_pane}.rs` | 新增可切换 `DAG / 列表` 视口、`compute_dag_layout` 无重叠拓扑排布（附测试）、卡片点击选中并联动聚焦对应工位 | 仅改写 `TasksUiState` 与发送 `HudAction` |

---

## 5. Verification Cases（单元测试 + 双端构建 + 原生实拍）

1. **`flow_overlay::tests`**：验证 `S13` 车间精确抽出 `S1->S2`、`S1->S3`、`S2->S4`、`S3->S4` 且选定站点/任务时正确点亮关联弧线；验证无边双机手工场景输出 `0` 条虚假流向线。
2. **`task_dag::tests`**：验证 `S13` 与 `S11.3` 旗舰图全量原子节点均被纳入 `compute_dag_layout`、遵循 `T1 < T2 < T4 < T5` 递增拓扑秩且任意两张卡片矩形无重叠。
3. **跨端与原生视觉验收**：`check-architecture --enforce` `0` 违规，Native & `wasm32` Clippy `-D warnings` 零警告，`cargo test --workspace --locked`（含 `20×4` Golden 与 `S1–S13`）全绿，`npm --prefix web`（`build:wasm`/`check`/`build`/`test` `8/8`）全绿，并以 `--smoke-preset ui2` 与 `ui2_s11_3` 实拍人工检视原型剪影、容器、空间连线与 DAG 图谱。
