# Source Register — PD Lab World v0.2

编写日期：2026-12-06  
目的：记录本项目调研过的公开资料、机制映射、许可边界与核实层级，严格区分“机制调研参考”与“进入交付代码的第三方依赖”。

## 1. 仓库许可状态

- 当前仓库（`pd-world`）尚未包含根 `LICENSE` 文件，项目整体开源/商用许可状态为：**待定（TBD / Unlicensed pending project owner decision）**。
- 本轮不导入任何 RimWorld 官方 DLL、XML、纹理、音频或反编译代码，也不将任何 GPL 代码（如 Project Porcupine / 旧版 v0.1 原型）逐句翻译为 Rust。
- 调研时确认工作区相邻目录（`C:\Users\agame\Documents\Codex\projects\`）中不存在旧浏览器版 `v0.1` 源码目录，因此 v0.2 完全依据 `PD_LAB_RUST_CODEX_PLAN.md` 中独立表述的 PD 业务规格实现。

## 2. 外部资料核实记录

| ID | 来源 | URL / 固定版本 | 许可 | 用途 | 实际核实层级 |
|---|---|---|---|---|---|
| S1 | RimWorld Official EULA | <https://rimworldgame.com/eula/> | 专有商业 EULA | 确认学习查看与资源独立传播边界 | 计划文档已核实条文引用；不导入任何官方资产 |
| S2 | GNU GPL FAQ — TranslateCode | <https://www.gnu.org/licenses/gpl-faq.html#TranslateCode> | GPL 文档说明 | 确认“代码翻译成另一种语言仍属于修改”的合规边界 | 计划文档已核实官方条款；严禁翻译 GPL 代码 |
| S3 | BulletTrain222/rim-rs | `b61b88f353b386bc8b4e58e0ab08f15f106a6273` (`README.md`, `crates/rimworld_sim/Cargo.toml`, `THIRD_PARTY_NOTICES.md`) | 公开实验性仓库 | 参考纯 Rust 模拟 crate（`rimworld_sim`）与 Bevy 渲染层解耦布局 | 已核实仓库架构定位与依赖边界（`rimworld_sim` 不依赖 Bevy）；未编译运行、未直接引用代码 |
| S4 | Project Porcupine / v0.1 参考说明 | <https://github.com/OrderOfThePorcupine/ProjectPorcupine> | GPL | 仅作业务行为概念对照（任务、搬运、预占）；本机无相邻 v0.1 目录 | 未导入、未翻译任何代码 |
| S5 | Bevy ECS System Ordering Docs | <https://docs.rs/bevy_ecs/latest/bevy_ecs/system/> | MIT / Apache-2.0 | 确认通用 ECS 不会自动赋予确定性业务顺序 | 文档参考；本轮不引入 Bevy |
| S6 | asynchronics/nexosim | <https://github.com/asynchronics/nexosim> | MIT / Apache-2.0 | 参考离散事件仿真完整队列与模型状态 save/restore 语义 | 已查阅 save/restore 文档；本轮不引入为依赖 |
| S7 | wasm-bindgen Serde Guide | <https://rustwasm.github.io/docs/wasm-bindgen/reference/arbitrary-data-with-serde.html> | MIT / Apache-2.0 | 参考 WASM 边界 JSON/Serde 传递规范 | 文档参考；采用 `wasm-bindgen =0.2.130` 字符串边界 |
| S8 | RWDevathon/ExampleMending & RimWorld Modding Wiki | <https://github.com/RWDevathon/ExampleMending> | 公开 Mod 教学示例 | 理解 `WorkGiver` → `JobDriver.TryMakePreToilReservations` → `Toil` 分步执行模型 | 机制研究；未拷贝任何示例代码 |

## 3. 六类核心机制映射（Section 2.1）

### 3.1 世界状态如何产生可执行工作
- **观察到的机制**：RimWorld `WorkGiver` 扫描世界状态，检查前置条件、材料与工位可用性后产生具体 `Job`。
- **PD 采用方式**：`World` 仅在初始化与状态变化后的 `phase 1 (DispatchWakeup)` 扫描当前未完成订单（`ExperimentOrder`）与待清洁设备（`Station.cleanliness == Dirty`），生成并派发可执行工作（`AdvanceSampleStage` / `CleanStation`）。
- **与原项目不同处**：不每 tick 轮询扫描，也不允许只读 `view()` 触发工作发现；只有状态转移或外部命令才能调度 `DispatchWakeup`。
- **验收场景**：`T01`, `T02`, `T06`, `T13`。

### 3.2 工作选择与确定性排序
- **观察到的机制**：根据工作类别优先级、人员技能/偏好与目标距离选择最优候选。
- **PD 采用方式**：人员配置 `work_preferences: BTreeMap<WorkCategory, u8>`（`0` 禁用，`1..=4` 优先级数值越小越优先）；派工采用全确定性字典序元组 `(worker_pref_rank, urgency_rank, u8::MAX - stage_index, total_bfs_tiles, primary_id, worker_id, target_station_id)`，完全不使用 `HashMap` 或浮点距离。
- **与原项目不同处**：固定 4 邻接 BFS 格网路径与纯整型全序打破所有同分，保证 native 与 WASM 100% 一致。
- **验收场景**：`T01`, `T03`, `T16`, `T18`。

### 3.3 多目标原子预占与失败一致性
- **观察到的机制**：`JobDriver.TryMakePreToilReservations` 在动作开始前预占目标物体与工位。
- **PD 采用方式**：提供 `try_reserve_all(owner, requests)`，先完整校验内部冲突与所有目标（人员、样品取样权、货架物料数量、目标工位容量/清洁权、共享清洁工具），全部满足才一次性提交；任一不足则零变更返回。释放需校验 `ReservationTokenId` 与 `ReservationOwner`。
- **与原项目不同处**：引入多所有权主体（`Assignment`、`Operation`、`OutputSample`），避免人员离开后误释放设备。
- **验收场景**：`T03`, `T04`, `T05`, `T08`。

### 3.4 分步有状态动作
- **观察到的机制**：`Toil` 序列将走动、取料、操作和放置拆分为带前置校验的原子步骤。
- **PD 采用方式**：`Assignment` 维护显式步骤状态机（取耗材 → 取样品 → 走到目标入口 → 人工操作 / 借工具 → 清洁 → 归还工具）。移动通过逐格边 `WorkerStepArrived` 事件推进，非零耗时事件驱动，零耗时动作在有上限的同步状态机内完成。
- **与原项目不同处**：渲染器仅依据 `WorkerMotion { from, to, starts_at_ms, arrives_at_ms }` 进行纯视觉插值，不参与到达与完成判定。
- **验收场景**：`T01`, `T14`, `T18`。

### 3.5 人员离开后设备独立运行与产物保留
- **观察到的机制**：生产台需要持续占用工作台，而自动设备在启动后可脱离操作者运行。
- **PD 采用方式**：研究员完成人工装样（`ManualStageWork`）后，若工序含 `auto_ms`，工位预占从 `Assignment` 转移给 `Operation`，研究员立即释放；自动段完成后所有权转移给 `OutputSample`，设备进入 `OutputReady` 并持续阻塞上游，直到下游人员物理取走样品。
- **与原项目不同处**：单槽处理设备输出容量严格为 `1`；产物未取走前无法接新样，也无法进入清洁流程。
- **验收场景**：`T05`, `T06`, `T07`, `T10`。

### 3.6 故障、停用、清洁、等待与恢复
- **观察到的机制**：设备故障或污染需维护人员/工具处理，否则工作暂停或不可用。
- **PD 采用方式**：
  - `Dirty` 设备须由人员领取唯一共享清洁工具（`SharedTool`），走到设备执行 `clean_ms`，**再走回工具架归还工具后**，设备才恢复 `Clean`；
  - `InjectFault` 按实际已运行时间扣减 `remaining_ms` 并递增 `Operation.generation`，使队列中旧的 `OperationCompleted` 自动失效；修复后以新 `generation` 重新调度剩余时长；
  - 人员/设备停用遵循“已完成承诺安全收尾、不再接新单”；结构化 `WaitingReason` 如实列出所有阻塞原因（不伪造唯一全局瓶颈）。
- **与原项目不同处**：严格遵循 `after_settle` 外部命令边界与 `OperationId + generation` 事件失效语义。
- **验收场景**：`T06`, `T07`, `T08`, `T09`, `T11`, `T12`, `T14`, `T15`。
