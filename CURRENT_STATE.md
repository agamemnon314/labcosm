# CURRENT_STATE

- 当前版本：**v0.3（RimWorld Clean-Room 室内拓扑 + 多日昼夜排班/考勤/生理摸鱼 + 14 类设备 + 全新校园 HUD）**
- 更新时间：2026-12-06
- 仓库分支与基线：`main`

## 已完成项
1. **RimWorld 架构对照与文档**：完成 [docs/research/rimworld-architecture-mapping.md](docs/research/rimworld-architecture-mapping.md)，以 Clean-Room 方式将 `ThinkNode_PrioritySorter`、`Pawn_TimetableTracker`、`Need`、`RegionAndRoomUpdater`、`Designator_Build`、`AlertsReadout` 落地为确定性 Rust 内核与 Canvas HUD。
2. **Rust 确定性内核扩展（v0.3 且 100% 兼容 v0.2）**：
   - 新增 [crates/sim-core/src/rooms.rs](crates/sim-core/src/rooms.rs)：围合房间洪泛识别、`Cleanliness` 与 `1.05×/0.85×` 工速倍率、安全拆改验证（`PaintTiles` / `PlaceStation` / `DemolishStation`）。
   - 新增 [crates/sim-core/src/think_tree.rs](crates/sim-core/src/think_tree.rs)：昼夜时段（`1h = 60,000 ms`）、24h `Schedule`、门禁/打卡机安全上下班交接、`food/rest/joy/bladder` 整数固定点累积与自发摸鱼 + `NudgeWorker` 督促返岗。
   - 新增 14 种 `StationKind` 与 6 步单抗 PD 工艺链及园区场景 [scenarios/pd_campus_v3.json](scenarios/pd_campus_v3.json)（`42×24`，5 名研究员，8 单，东侧扩建预留区）。
3. **全套自动化与真机浏览器验收**：
   - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings`、`cargo test --workspace --locked`（22/22，含 `T01`–`T23`）全部通过。
   - `npm --prefix web run check`、`build`、`test`（4/4，含 `pd_campus_v3` CLI vs WASM 哈希对齐）与 `test:e2e` 全部通过。
   - `http://127.0.0.1:8000/` 在 `1440×900` 实机浏览器完成建造扩建、24h 排班、4 维需求条、`30×` 昼夜过渡与告警跳转验收（`0` 报错、`0` 重叠）。

## 后续工作（本轮之外）
- 仓库根许可证（`LICENSE`）待项目负责人决策后补充；
- 下一阶段可视需要加入实际建材费用/建造工时、`Workflow` 物料队列上限或 RL/Agent 调度策略接入。
