# RimWorld 底层机制与 PD Lab World v0.4 架构映射

本文档记录 PD Lab World（v0.3–v0.4）如何以干净独立（clean-room）的纯 Rust 确定性实现，借鉴 RimWorld 官方公开鼓励学习的 `Assembly-CSharp.dll`（`Verse`、`Verse.AI` 与 `RimWorld` 命名空间）核心架构，禁止直接拷贝专有 C# 源码或游戏美术/音频资产。

---

## 1. 核心机制对照表

| RimWorld 原版类 / Def | 核心原理 | PD Lab World 实现位置 |
|---|---|---|
| `Verse.AI.ThinkNode_PrioritySorter`<br/>`RimWorld.JobGiver_Work.GetPriority` | 按当前时间表权重与需求紧迫度对所有 `JobGiver` 打分排序：`Work=9.0`、`Anything=5.5`、`Sleep=3.0`、`Joy=2.0` | [crates/sim-core/src/think_tree.rs](../../crates/sim-core/src/think_tree.rs)（使用 `u16` 定点千分率 `9000 / 5500 / 3000 / 2000`，消除浮点跨端差异） |
| `RimWorld.Pawn_TimetableTracker`<br/>`RimWorld.TimeAssignmentDef` | 24 小时逐时排班数组（`Anything` / `Work` / `Joy` / `Sleep`），影响工作优先级与休班离场 | `WorkerColonyState.schedule: Vec<TimeAssignment>` + `Command::SetWorkerSchedule` + 前端 `日程 Schedule` 涂抹面板 |
| `RimWorld.Need_Food`<br/>`RimWorld.Need_Rest`<br/>`RimWorld.Need_Joy`（+ `Bladder`） | 持续生理消耗与关键阈值触发，过度压缩 `Joy` 会反噬产出强迫性娱乐/摸鱼 | `WorkerNeeds`（`0..=1000` 千分比，按事件边界精确累计 `permille_ms` 保证 `T13` 任意分块一致）；当 `Work` 时段 `joy < 120` 时，`JobGiver_Slack` 得分升至 `9200 > Work(9000)` |
| `Verse.RegionAndRoomUpdater`<br/>`RimWorld.RoomRoleWorker_Laboratory`<br/>`RimWorld.RoomStatDef` | 四邻接洪水填充识别封闭房间，依据室内建筑自动定性角色并计算 `Cleanliness` 与工速修正 | [crates/sim-core/src/rooms.rs](../../crates/sim-core/src/rooms.rs)（`recompute_enclosed_rooms`、`1050` 专业洁净室加成、`850` 混用污染惩罚） |
| `RimWorld.Designator_Build` (`Rot4`, `InteractionCell`) | 玩家选择蓝图，按 `R` 旋转方向，在地面渲染绿/红虚影与交互格准星，即时铺设地板/墙体/自动门与工作台 | `Command::{PaintTiles, PlaceStation, DemolishStation}` + [web/src/architect.ts](../../web/src/architect.ts)（v0.4 起划归 God Mode 权限域） |
| `RimWorld.AlertsReadout` | 画面右侧边缘纵向排列按严重度分色的即时警报条，点击循环跳转定位并打开关联检查器/Gizmos | [web/src/alerts.ts](../../web/src/alerts.ts)（含 `研究员摸鱼中` 一键抓包与 `#ins-nudge-worker` 督促返岗） |
| `RimWorld.Page_ScenarioEditor`<br/>`RimWorld.ScenarioUI` + `Listing_ScenEdit`<br/>`RimWorld.Page_SelectStoryteller`<br/>`RimWorld.Page_ConfigureStartingPawns` | 独立三步顺序立项流：`Page_SelectScenario` / `Page_ScenarioEditor`（左栏列表 + `编辑模式` 开关 + `FloatMenu` `添加规则部件`，右栏 `ScenPart` 模块化卡片栈） → `Page_SelectStoryteller`（4 位运行规程叙事者与突发事件预设） → `Page_ConfigureStartingPawns`（左栏团队与工种覆盖检查、中栏履历与 24h 作息、右栏 `1-4` 工种条），并配合全屏实景 `LabRenderer` 蓝图测绘模式 | `Scenario::validate_report` + `World::export_as_scenario` + [web/src/scenario-studio.ts](../../web/src/scenario-studio.ts) + [web/src/blueprint-editor.ts](../../web/src/blueprint-editor.ts) + [web/src/scenario-preview.ts](../../web/src/scenario-preview.ts) |
| `RimWorld.Bill_Production`<br/>`RimWorld.DrugPolicy` | 声明式常驻生产/补充策略（触发阈值、补充量、积压备机扩能、脏台清洁提权） | [crates/sim-core/src/policy.rs](../../crates/sim-core/src/policy.rs)（`StandingPolicySet`）+ [web/src/policies-drawer.ts](../../web/src/policies-drawer.ts) |
| `RimWorld.Storyteller`<br/>`RimWorld.IncidentQueue` | 基于世界时刻表编排预定突发事件流（故障、紧急插单、补给到货），独立于运营者权限环 | `ScheduledIncidentDef` + `EventPayload::{MaterialDelivered, ScheduledIncident}` + [crates/sim-core/src/world.rs](../../crates/sim-core/src/world.rs) |
| `Verse.DebugSettings.godMode`<br/>`Verse.DebugActionsMenu` | 运行中显式上帝/导演模式切换；默认禁用造物/故障注入作弊项，开启后明确污染标记 `god_mode_tainted` | [crates/sim-core/src/agent.rs](../../crates/sim-core/src/agent.rs)（`AuthorityLevel::{AgentPolicy, DirectorGodMode}`、`CommandDomain`、`LegalActionSpace`）+ `sim-cli agent-session` |

---

## 2. 向后兼容（Zero-Regression）原则

1. `Scenario` 仅在显式配置 `day_cycle` 时启用日夜历法、排班考勤与生活需求；原有 `v0.2` 场景（`single_order`、`pd_baseline`、`blocked_analysis` 等）缺省 `day_cycle = None`，所有行为与 `CanonicalWorldState` SHA-256 哈希保持 100% 字节级一致。
2. 所有在既有结构上扩展的可选字段均标记 `#[serde(default, skip_serializing_if = "...")]`。
3. 生理需求衰减采用全整型累加与事件边界对齐，严格满足 `T13` 任意 `advance_to` 分块不变性与 native/WASM 同哈希契约。
