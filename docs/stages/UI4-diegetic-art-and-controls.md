# UI4 · S17-S20 2.5D 叙事性功能美术诊断补齐与物理交互闭环

## 阶段问题

如何在严格零修改 `sim-core` 物理推进规则、`24×4` 既有 Golden 摘要与 `S1-S16`/`S20.4` 行为轨迹的前提下，消除 S17-S20 内核状态在 2.5D 画布与顶栏卡片上的视觉失真（例如故障停机或断供仍亮青色运行灯），补齐断供储备/互锁气闸/自保护容器/人员资质功能美术，并在原生桌面与 WebGL2/WASM 客户端打通 `PhysicalAction`、`WorldIntervention` 与 `PhysicalEvent` 日志闭环？

## 参考与边界

通过本地 `research/rimworld-1.7.5028.lock.json` 已锁定符号审计 RimWorld 1.7.5028 rev893 的诊断叠加与面板投影模式：
- `RimWorld/OverlayDrawer.cs`（SHA-256: `48b91b80c49162eb9c035160be3c634aad85db7dad37c2188b995e20b96c1ab6`）与 `RimWorld/CompPowerTrader.cs`（SHA-256: `3dbb45749a790d96ee46643748c202720db2faa8e531079b09f0979ce54f99e6`）+ `RimWorld/CompBreakdownable.cs`（SHA-256: `7e4ce020548d3bfa6a37b8fadc4fb587b2f6592aae343e93959693fcec5c5f25`）：断电与机械故障具有高于“已排程/运行中”的独立告警覆层，且故障态在维修前阻断设备继续推进，不能沿用正常供电运行态的外观指示。
- `RimWorld/Building_Door.cs`（SHA-256: `2c8ad80783bcc91a745e6f8d2f4d1b8f9d3cb332c678a8f4e3d822452f807586`）：气闸/门体除开合动画外，必须在通道阻塞或断电锁闭时向画布投影门扇与状态指示。
- `RimWorld/ColonistBarColonistDrawer.cs`（SHA-256: `dbec19073abea3ae5cfc9ac355c406c418749a415ee7d4990d9b77ee412c4254`）与 `RimWorld/InspectPaneUtility.cs`（SHA-256: `d2a018314e2ad0a9bc569f7acb60c903422ae0b3b478ed4f399fe0b5cbd3394c`）：顶栏缩略卡片与底栏检视面板必须和画布实体共用同一套只读优先级状态机，且所有拒绝/异常原因以玩家可读标签呈现而非原始调试枚举。

PD World 的领域差异与约束：
- 保持 `catalog/` 纯语义无像素常量，全部色彩与几何图元留在 `sim-app/src/art/` 与 `sim-app/src/hud/`；
- 原生桌面（OpenGL）与浏览器（WebGL2）共享 `sim-app` 同一套画布与 HUD 代码；`sim-wasm` 与 `web/src/world-client.ts` 同步补齐 `physical_only`、`default_s17`/`default_s20`、`submit_action_json` 与 `apply_intervention_json` 类型绑定。

## 独立设计

### 1. `sim-core` 只读 `WorldView` 投影补齐（零逻辑修改）
- `WorldView` 新增：
  - `has_workflow: bool`（`#[serde(default = "default_true", skip_serializing_if = "is_true")]`）：让前端在无工作流模式下精确隐藏旧派单按钮并切换物理控制台。
  - `physical_events: Vec<PhysicalEvent>`（`#[serde(default, skip_serializing_if = "Vec::is_empty")]`）：只读投影 `self.physical_events.entries().to_vec()`，供运行日志抽屉展示物理事实流。
- `StorageSlotView` 新增：
  - `room_supplied: bool`（`#[serde(default, skip_serializing_if = "std::ops::Not::not")]`）：用于区分依赖房间供电的冷储位与独立供电冷储位。
- `World::state_digest()` 在序列化 `WorldView` 前清空临时副本上的 `physical_events`，保证所有 `24×4` Golden 摘要（`behavior_digests.json`）与 `S1-S16`/`S20.4` 摘要逐位不变；快照 `WorldSnapshot` 继续完整保存和恢复 `physical_events`。

### 2. 2.5D 诊断功能美术修复与补齐
- **工位状态与灯效修复（`art/stations/common.rs`、`art/portrait.rs`、`hud/colonist_bar.rs`）**：
  - 状态优先级修正为：`under_repair`（维修中，琥珀灯+扳手+维修进度条） > `fault`（故障停机，红/琥珀警示灯+“故障”徽标+暂停进度条） > `supply_interrupted`（断供停机，暗化剪影+“断供”徽标+暂停进度条） > `output_blocked` > `needs_cip` > `has_output` > `auto/batch` > `human_active_worker` > `reserved_en_route` > `idle`。
  - `StationDrawCtx::is_running()` 在 `fault || supply_interrupted` 时强制返回 `false`，消除故障机仍闪烁青色运行灯的视觉失真；顶栏设备卡片同步显示“维修中 / 故障停机 / 断供停机”。
- **环境与储位（`art/environment.rs`、`art/storage.rs`）**：
  - 房间标牌联动 `RoomCapability`：断供或保护机组故障/维修时绘制红色/琥珀告警徽标与 `reserve_left / reserve_max` 储备倒计时条；储备归零时房间单元叠印轻度保护失效警示底色。
  - 互锁气闸 `draw_interlocked_faces`：绘制 `bay_a`/`bay_b` 让行位地板标志，并按 `GatePhase` 绘制 `ExitBlocked`（“出口受阻”红/琥珀脉冲）、`NoSupply`（“断供闭锁”）、`Dwelling`（“互锁 Nt”）、`Approaching`（“让行归位”）及排队人数 `队K`。
  - 储位区分 `slot.room_supplied`：房间供电冷位标注“房供”，所在房间断供且储备归零时转红标注“房供失效”；独立冷位标注“独立 4°C/-80°C”。
- **自保护容器、人员资质与可读拒因（`art/containers.rs`、`art/pawn_ergo.rs`、`art/pawn.rs`、`hud/physical_status.rs`）**：
  - `ContainerKind` 在 `container_protection.is_some()` 时绘制双层保温隔热外壳与“保”微标；托盘热暴露胶囊区分 `ProtectionSource::Container`（“自保”）。
  - 研究员头顶/铭牌与人员卡片新增资质徽标：凭证过期（“证过期”，红）、已结业待考核（“待考核”，黄）、有效持证（“持证”，绿）、维修作业中（“修”，黄）。
  - `hud/physical_status.rs` 移除 `{reason:?}` / `{:?}` 原始调试格式，改为全枚举中文可读拒因与中文凭证范围/到期描述。

### 3. `sim-app` 与 `sim-wasm` 物理交互闭环
- `PdLabApp` 增加 `demo_script_enabled: bool`（默认 `true`），并提供顶部与面板开关「脚本演示 / 手动物理操作」。
- `!view.has_workflow` 时，隐藏旧派单按钮（任务流程/派单调试不再发送会触发 `WorkflowBlocked` 的指令，房间消杀按钮自动改发 `PhysicalAction::SanitizeRoom`）。
- 新增 `crates/sim-app/src/hud/physical_controls.rs`：在选中工位/人员检视面板与 `[F6]` 调试面板提供核心 `PhysicalAction`（移动、取样、放回、装载/选择装载 `LoadSelection`、启动、卸载、维修、培训、考核、消杀）及 `WorldIntervention::SetStationSupply` 断供/复电注入按钮；`render_logs_drawer` 展示 `PhysicalEvent` 时间线。
- `crates/sim-wasm/src/lib.rs` 新增 `default_s17`、`default_s20`、`submit_action_json`、`apply_intervention_json`；`web/src/world-client.ts` 同步补全 `PhysicalAction`、`WorldIntervention`、`PhysicalEvent`、`has_workflow`、`room_supplied` 类型与调用方法。

## Architecture Impact

| 状态 / 模块 | 唯一写入者 | 边界与预算 |
| --- | --- | --- |
| `WorldView.{has_workflow, physical_events}`, `StorageSlotView.room_supplied` | `World` 只读投影（无新持久字段） | 零物理逻辑改动；`view.rs` ~515 行 ≤ 600 |
| `PdLabApp.demo_script_enabled` | `sim-app` 客户端 UI 状态 | 仅控制演示脚本开关，不进入 `sim-core` |
| `crates/sim-app/src/hud/physical_controls.rs` | `sim-app` HUD 纯展示与 `HudAction` 发送 | 单文件 ≤ 320 行；`inspect_pane.rs` 保持 < 520 行 |
| `crates/sim-app/src/art/{stations/common.rs, environment.rs, storage.rs, containers.rs, pawn_ergo.rs, portrait.rs}` | `sim-app` 纯 2.5D 绘制 | 仅读取 `&WorldView`；全部文件 ≤ 600 行、函数 ≤ 100 行 |
| `crates/sim-wasm/src/lib.rs`, `web/src/world-client.ts` | WASM/TS 边界胶水 | 仅透传序列化 JSON，不实现仿真逻辑 |

## 手算预期与反例

1. **S20 `t=4` 视觉诊断一致性**：
   - `t=3` 发生 `EquipmentFault` 后，`S1` 处于 `ProcessStage::Running` 且 `service.fault == true`，在 `t=4` 画布与顶栏工位卡必须显示红色“故障停机”而非青色运行灯；
   - 同拍 `RM1` 断供储备耗尽（`supplied == false, reserve_left == 0`），房间标牌显示“断供失效!”且储备条归零；`Slot 2`（`room_supplied: true`）显示“房供失效”，`Slot 1`（`room_supplied: false`）维持正常独立 `4°C`；`Door 1` 处于 `ExitBlocked` 显示“出口受阻”。
2. **断供暗化与修复闭环反例**：
   - 切换关闭“脚本演示”并向 `S1` 注入 `WorldIntervention::SetStationSupply { available: false }`，画布显示暗化剪影与“断供”标识；恢复供电并在选中工位点击 `Maintain` 维修，完成后故障灯熄灭并可继续启动/卸载。
3. **无工作流按钮防护反例**：
   - 在 `S17Physical` / `S20Facilities`（`view.has_workflow == false`）下，旧派单与 `EnqueueRoomSanitize` 按钮不再暴露，手动操作不会因误发工作流指令收到 `WorkflowBlocked`。
4. **Golden 摘要兼容反例**：
   - 补齐 `WorldView` 与 `StorageSlotView` 新字段后，`cargo test --workspace --locked` 中的 `golden_behavior_matches_across_all_scenarios`（24×4）与 `wasm-parity.test.mjs` 必须保持 100% 一致。
