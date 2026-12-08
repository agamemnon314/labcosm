# PD World（从零重建版 · 已完成 S1–S10.3）

**基于 RimWorld `1.7.5028 rev893` 真实机制逆向、采用五步 Reference Research Harness 按阶段从零重建的工艺开发实验室仿真世界。**

旧版（`v0.4` / 引擎 `0.3.0`）已于提交 `ed6a30a` 打标签 **`legacy-v0.4`** 完整归档，现行主干采用“每阶段只啃一个最小问题、真源码追踪、最小真结构、先手算后写代码”的渐进小世界路线（见 [研究驱动工作流](docs/research/workflow.md)、[架构契约](docs/architecture.md) 与 [docs/stages/](docs/stages/)）。

## 已实装范围（`S0 + S1 → S10 + S10.1 + S10.2 + S10.3 + UI1`）

- **S0（洁净重建基线）**：多端统一编译骨架（桌面原生 `eframe` + 浏览器 WebGL2 WASM + 无头 CLI + `sim-wasm`）。
- **S1（原地人工设备检查）**：确定性整数 Tick 时钟（`SimTick` + `TickManager`，`1 tick = 1s`，暂停严格隔绝现实时间）、`Job/JobDriver/Toil(Delay)/cleanup_current_job`，严守半开区间 `[start, end)`。
- **S2（空间格网、占地与操作位）**：物理占地（`footprint_pos`，不可穿透）与 `interaction_pos` 分离、4 邻域静态 BFS 绕障碍、到达接力不重叠 `[0, W) + [W, W+D)`、接单前不可达原子拒绝。
- **S3（连续接活队列）**：持久化待办任务 `TaskRecord`（`Pending` 不占设备）与在制 `Job` 分离，FIFO 同刻无间隙交接 `[0,3) + [3,8)`。
- **S4（靶向取消与统一清场）**：支持待办、步行中或人工工作中按 `TaskId`/`JobId` 取消，统一经过 `cleanup_current_job(InterruptForced)` 释放占有，严格免疫旧任务过期取消误伤与旧任务复活。
- **S5（双人争抢与出发前预约）**：引入多人员（`W1`/`W2`）、集中式 `ReservationManager` 出发前独占预占，以及 `WaitRequest` 请求 FIFO 公平仲裁（禁止刚完工人插队）。
- **S6（人机时间线分离）**：引入设备自主过程 `AutonomousProcess`（`2t 人工启动 + 6t 自动运行`）；人员于 `t=2` 释放空闲、设备于 `[2,8)` 独立完成并释放、自动阶段拒绝中断（`AutonomousRunNotInterruptible`）。
- **S7（版本化快照与命令重放）**：新增 [`snapshot.rs`](crates/sim-core/src/snapshot.rs)（`SNAPSHOT_SCHEMA_V2`、`WorldSnapshot`、`RecordedCommand`、`World::save_snapshot_json` / `load_snapshot_json` / `try_replace_from_snapshot_json` / `replay`），在途行走/人工操作/自主运行/等待队列任意时刻保存与恢复均与连续运行状态及摘要完全一致，损坏或版本不匹配档案在检验阶段原子拒绝且零副作用。
- **S8（唯一物理样本全生命周期与安全归位）**：新增 [`material/`](crates/sim-core/src/material/)（`SampleId`、`StorageSlotId`、`Inventory` 与互斥 `SampleLocation::{StorageSlot, CarriedBy, InsideStation, StationOutput}`），实装“取样 → 携行 → 装机 → 自主运行 → 输出位占位阻塞下一单 → 卸载 → 归位家槽位”多 Toil 流程，并执行“已在手/设备中取消不可销毁或瞬移，强制安全归位”规则。
- **S9（有限试剂台账与全局守恒）**：实装双轨 `ReagentLedger`，在每个 tick 严守 `total_received == in_stock + carried_unconsumed + total_consumed` 与 `reservable == in_stock - reserved_in_stock`；缺料生成可见 `TaskBlockReason::MissingReagent`、支持 `RestockReagent` 即时唤醒；装机前取消全额退库、装机后投入则永久核销不可退回。
- **S10（双机串联流水线与下游背压）**：全面泛化为多设备（`stations: Vec<StationState>`）与线性 `A -> B` 工序（`FollowupStep`）；当下游 `B` 被占用时，样本物理停留在上游 `A` 的 `StationOutput` 产生阻塞链（`DownstreamStationBusy(S2)` + `StationOutputBlocked(S1)`），一旦 `B` 释放即跨站触发卸载移栽与上游连锁疏通。
- **S10.1（基础机制巩固）**：修复下游任务取消遗留上游 `output_sample`、打破 `wait_queue` 与卸载/下游任务循环死锁、补全双向 `validate_invariants()` 逐 Tick 校验与试剂账本 `checked` 算术，并将 Research Harness 升级至 `schema_version: 2` 方法级证据锁（见 [S10.1 阶段卡](docs/stages/S10.1-foundation-consolidation.md)）。
- **S10.2（空间格网、O(1) 可达性与复杂迷宫压测）**：引入基于 RimWorld `1.7` `PathGrid` + `Reachability` 的 `NavigationGrid`（$O(1)$ 连通分量 `can_reach`）与 `SearchWorkspace`（`generation` 版本戳零分配确定性 A*）、渲染端 `WallMask`（取代 `Vec::contains` 线性扫描），并落地 `36×22` 多区迷宫剧本 `s10_complex_detour_lab.json` 与 `pathfinding_bench` 基准验证（见 [S10.2 阶段卡](docs/stages/S10.2-navigation-grid-and-detour-bench.md)）。
- **S10.3（基于 RimWorld 职责边界的架构重置）**：彻底拆解巨型单文件（`world.rs` 4,102 行 / `art.rs` 2,133 行 / `hud.rs` 1,645 行 → 93 个模块文件，最大 527 行）、建立 `TaskBoard` / `Inventory` / `ReservationManager` / `WaitQueue` / `EventLog` 单一写入者、删除手持/输出位冗余字段、以 `JobKind` + 两层清理替代 `JOB_DEF_*` 字符串分支，并通过 `check-architecture.py --enforce` 与 `clippy::too_many_lines` 固化上限（见 [架构契约](docs/architecture.md) 与 [S10.3 阶段卡](docs/stages/S10.3-architecture-reset.md)）。
- **UI1（RimWorld 启发式空间 HUD、60-FPS 动画与 2.5D 程序化美术）**：完整可视化单/双工位设备、冷链样本架、试剂储存柜及剩余瓶数、人员手持样本管/试剂瓶、设备输出待取/阻塞红标、`任务单` 抽屉阻塞因果链与样本去向追踪、`快存 S7` / `读档 S7` / `+样本流转` / `补料 +1` Gizmo 与 `S1–S10` 全预设切换。

## 快速启动与验证

### 桌面客户端（原生 OpenGL / macOS Metal）
```sh
cargo run --release --locked -p sim-app --bin pd-world
```
Windows 便携工具链环境下使用 `.\scripts\dev-run.cmd cargo build --release --locked -p sim-app --bin pd-world`。

### 浏览器客户端（WebGL2 + WASM）
```sh
npm --prefix web run build:wasm
npm --prefix web run build
python3 -m http.server 8000 --bind 127.0.0.1 --directory web/dist
```
浏览器访问 [http://127.0.0.1:8000/](http://127.0.0.1:8000/)（须经静态 HTTP 服务提供 `.wasm`，不支持直接双击 `file://`）。

### 无界面 CLI（含 S7 快照保存/恢复）
```sh
cargo run --release --locked -p sim-cli -- validate scenarios/s10_downstream_backpressure.json
cargo run --release --locked -p sim-cli -- run scenarios/s10_downstream_backpressure.json --until-tick 45
cargo run --release --locked -p sim-cli -- run scenarios/s7_save_restore.json --until-tick 4 --save-snapshot tmp_snap.json
cargo run --release --locked -p sim-cli -- run --load-snapshot tmp_snap.json --until-tick 20
```

### 全量测试、架构护栏与源码研究 Harness
```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p sim-core --all-targets --locked -- -D warnings -W clippy::too-many-lines
cargo clippy -p sim-core -p sim-wasm -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings
cargo test --workspace --locked
python scripts/check-architecture.py --enforce
npm --prefix web run check
npm --prefix web test
npm --prefix web run test:e2e
python scripts/research/verify-rimworld-1.7-local.py
```

## 仓库结构

| 路径 | 职责 |
| --- | --- |
| [crates/sim-core](crates/sim-core/) | 分层纯 Rust 确定性内核（`world/` 编排 · `task/board.rs`、`material/inventory.rs`、`reservation/`、`record.rs` 单一写入者 · `job/` + `world/jobs/` 两层清理 · `spatial/` `NavigationGrid` + 零分配 A* · `snapshot.rs` `V2` 快照） |
| [crates/sim-app](crates/sim-app/) | 模块化 `egui/eframe` 桌面 / WebGL2 客户端（`app/` 生命周期、`art/` 2.5D 程序化美术、`hud/` RimWorld 启发式面板与控件、`tween.rs` / `camera.rs` / `theme.rs`） |
| [crates/sim-cli](crates/sim-cli/) | 无界面场景校验与确定性推进 CLI（支持 `--commands-json`、`--save-snapshot` 与 `--load-snapshot`） |
| [crates/sim-wasm](crates/sim-wasm/) | 无头 `WasmWorld` 绑定（`S1–S10` 默认预设、`apply_command_json`、快照存取与跨端摘要校验） |
| [web](web/) | 浏览器 WebGL2 宿主、`WorldClient` 与 `S1–S10` Node/E2E 对齐测试 |
| [scenarios](scenarios/) | `S1–S10.2` 微世界场景剧本（共 15 份校验场景 JSON，含 `s10_complex_detour_lab.json`） |
| [scripts/research](scripts/research/) | 仓库外 ILSpy 反编译、符号/XML Def 索引检索与 `RimWorld 1.7.5028` SHA-256 指纹校验 |
| [docs](docs/) | 五步研究工作流、[S1–S10 阶段卡规格](docs/stages/)、实测记录与 `legacy-v0.4` 归档 |

## License

项目许可证尚未确定。[第三方依赖与来源说明](THIRD_PARTY.md)。
