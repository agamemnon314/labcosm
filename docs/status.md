# 当前进度与范围

- 本次更新：2026-12-08
- 重建基线：已在历史提交 `ed6a30a584cae9122838b302d582bd2acc7258a1` 创建归档标签 **`legacy-v0.4`**，主干从零按 `S0 + S1 → S2 → … → S10 → S10.1 → S10.2` 渐进重搓。
- 当前活跃完成阶段：**`S1–S10 + S10.1 + S10.2` 全部完工并独立实测通过**（[S10.2 阶段规格](stages/S10.2-navigation-grid-and-detour-bench.md)）。

## 已完成（`S0 + S1 → S10 + S10.1 + S10.2`）

1. **ILSpy + Reference Research Harness 基建（`schema_version: 2` 方法级证据锁）**：
   - 仓库外部署 `ILSpy GUI 11.2.0.10050` 与 `ilspycmd 9.1.0.7988`（`.NET 8`），离线全量反编译本地 `RimWorld 1.7.5028 rev893`（`9,256` 个 `.cs` 文件）；
   - [rw_harness.py](../scripts/research/rw_harness.py) 索引全量 C# 类型/方法与 `14,084` 个 XML `Def`（支持 `ParentName` 继承展开），禁止跨文件广播 `--symbols` 并支持逐方法/行区间 `add-claim`；
   - [verify-rimworld-1.7-local.py](../scripts/research/verify-rimworld-1.7-local.py) 校验证据锁 [rimworld-1.7.5028.lock.json](../research/rimworld-1.7.5028.lock.json)（覆盖 `1` 个程序集、`63` 个反编译 `.cs`、`2` 个官方 `Source`、`5` 个 XML `Defs` 与 `15` 条方法级行为证据，逐行验证符号真实存在）。
2. **S1–S6 核心闭环**：确定性整数 Tick 时钟、4 邻域空间与操作位分离、Pending/Job 分离、靶向取消与防过期误伤、双人预约与 FIFO 仲裁、人机时间线分离（`AutonomousProcess`）。
3. **S7 版本化快照与命令重放**：[`snapshot.rs`](../crates/sim-core/src/snapshot.rs) 支持 `SNAPSHOT_SCHEMA_V1`、`save_snapshot_json` / `load_snapshot_json` / `try_replace_from_snapshot_json` 与 `World::replay`。
4. **S8–S10 物理样本、有限试剂与双机流水线**：[`material.rs`](../crates/sim-core/src/material.rs) 建模 `SampleLocation` 唯一物理所有权与 `ReagentLedger` 双轨守恒账本；多设备泛化与 `FollowupStep` 下游背压阻塞级联疏通。
5. **S10.1 基础机制巩固（Foundation Consolidation）**：
   - 修复下游任务 `Pending` / 取样前 `InProgress` / 退料后取消导致上游 `output_sample` 永久滞留的缺陷；
   - 打破 `wait_queue` 与 `dispatch_awaiting_unloads` / `refresh_worker_requests` 之间的循环等待死锁；
   - 补全 `validate_invariants()` 双向不变量校验并在 `step_tick()` 末尾逐 Tick 启用 `debug_assert_eq!(self.validate_invariants(), Ok(()))`；
   - 试剂账本全部切换至 `checked_add` / `checked_sub` 与前置条件校验（杜绝 `saturating_*` 掩盖溢出/超扣）。
6. **S10.2 空间格网、O(1) 可达性、零分配 A* 与复杂迷宫压测**：
   - [`spatial.rs`](../crates/sim-core/src/spatial.rs) 引入 `NavigationGrid`（平坦 `u16` 代价表 + 静态 4 邻域连通分量 `can_reach` $O(1)$）与 `SearchWorkspace`（`generation` 版本戳零分配确定性 Manhattan A*）；
   - [`art.rs`](../crates/sim-app/src/art.rs) 引入每帧 `WallMask`（取代 `Vec::contains` 线性扫描，60 帧 `128×80` 查询从 `2417.69 ms` 降至 `0.66 ms`）与 4 人配色板/镜头缩放适配；
   - 落地 `36×22` 多区迷宫剧本 [`s10_complex_detour_lab.json`](../scenarios/s10_complex_detour_lab.json) 与基准工具 [`pathfinding_bench.rs`](../crates/sim-core/examples/pathfinding_bench.rs)，实测 `64×40` / `128×80` 多工人样本仿真提速 `6.74×–7.87×`。
7. **多端同一套界面与无头对齐（`sim-app` / `sim-cli` / `sim-wasm` / `web`）**：
   - 原生桌面 OpenGL 与浏览器 WebGL2 共用 `S1–S10.2` 2.5D 洁净室界面；
   - CLI 与 WASM 在 `S1–S10.2` 关键检验点与拒绝响应保持摘要完全一致（Rust `56/56` + Web `8/8` + E2E 通过）。

## 已知限制与尚未建模范围

- **上游参考深度不对称**：`RimWorld 1.7.5028` 已建立 E1 级源码与方法行区间证据锁；**Factorio 目前尚未完成同等深度的反编译/源码对照研究**。
- **尚未建模与待建积木**：
  - **动态建筑增量网格**：当前 `NavigationGrid` 在 `World::new` / `World::load_snapshot` 静态构建一次（满足无动态拆建场景）；引入动态建墙/改门后需按 `RimWorld 12×12 Region/Room` 增量脏格更新；
  - **后续阶段**：`Filth` 清洁、动态建墙与增量区域分区、个体 `ThinkTree` 自治、需求/排班、多格旋转建筑及 PD 实验室专业工艺/Agent 接口。
