# RimWorld 架构参照与 PD 的实现边界

本映射依据已完整读取的 **RimWorld 1.0** 反编译提交 `d5bbfd741a46452bbfbec3a38b11a122f766f057`。它替代早期仅凭教程、类名和演示行为写下的对应表。源码方法与限定范围见 [源码核对记录](rimworld-source-audit.md)，不可变链接和文件指纹见 [source lock](../../research/rimworld-source.lock.json)。

## 基础架构的责任划分

| 责任 | 已核对的上游机制 | PD 需要保持的边界 |
| --- | --- | --- |
| 世界事实 | WorkGiver 从地图/对象状态发现潜在目标 | 订单、设备、样品、材料和设施是事实来源；任务看板是只读派生视图，不成为第二份事实库 |
| 个人决策 | 条件节点、顺序节点、动态优先节点调用工作提供器，返回具体 Job | 根据本人需求、日程和分工尝试可行方案；叶节点失败后继续尝试；固定顺序保证可重放 |
| 工作提供器 | `JobGiver_Work` 按一个 pawn 的 `Pawn_WorkSettings` 扫描 `WorkGiver` | 订单推进、清洁等提供器按当前人员扫描，输出不带副作用的提议；中央策略只在集中派工模式介入选择 |
| 管理意图 | 玩家强制工作、优先工作和有序 `JobQueue` | 指派与队列由管理接口写入；选工模式不代替人员生理状态，不绕过真实路线和资源条件 |
| 执行所有权 | `Pawn_JobTracker` 保存当前 Job/Driver 与队列并统一处理终结 | 一人只有一个当前人员工作；自动设备可有独立运行生命周期；运行中的承诺与未领取意图分开 |
| 动作执行 | `JobDriver` 组合 Toil，提供进入、完成、失败、清理生命周期 | 可序列化动作计划配合离散事件；走路、取放、延时、完成都有共用边界；来源信息不能只用作 UI 标签 |
| 资源预约 | 开始执行前预约，以 pawn/job/target 追踪并在终结时释放 | 人员、样品、耗材、设备、工具、设施席位有显式 owner；失败原子回退；设备与产物占用不随人员离开被误释放 |
| 取消与恢复 | 条件化中断、可暂停 Job 入队、统一清理、错误等待退避 | 显式结束原因与安全中断策略；不可直接丢弃样品和工具；旧事件需身份/代次校验 |
| 需求演化 | 需求 tracker 定期更新，JobGiver 读需求决定行为 | 整数分段积分；状态改变前结算旧时间段；数值参数集中并标注为 PD 假设 |

## 当前 Rust 入口（S16/UI3，2026-12-09 核对）

> 说明：早先 `legacy-v0.4` 标签中的 `think_tree.rs`、`needs.rs`、`rooms.rs` 已归档；当前主干按 RimWorld `1.7.5028` 证据锁与 [architecture.md](../architecture.md) 分为严格单向的四层职责模块：

| 职责 | 当前 Rust 模块入口 | 说明 |
| --- | --- | --- |
| 公共 API 契约 | [crates/sim-core/src/lib.rs](../../crates/sim-core/src/lib.rs) | 精选稳定根导出；外部 crate 与测试不得穿透内部子模块 |
| 世界容器与编排 | [world/mod.rs](../../crates/sim-core/src/world/mod.rs)、[world/command.rs](../../crates/sim-core/src/world/command.rs)、[world/enqueue.rs](../../crates/sim-core/src/world/enqueue.rs)、[world/cancel.rs](../../crates/sim-core/src/world/cancel.rs)、[world/toil_exec.rs](../../crates/sim-core/src/world/toil_exec.rs)、[world/stations.rs](../../crates/sim-core/src/world/stations.rs)、[world/view.rs](../../crates/sim-core/src/world/view.rs)、[world/persistence.rs](../../crates/sim-core/src/world/persistence.rs) | 对应 `Verse.Map` 与命令/视图/持久化编排，自身不保存第二份事实状态 |
| 派工与排队仲裁 | [world/assign/](../../crates/sim-core/src/world/assign/)（`claim` / `unload` / `grant` / `refresh`） | 统一候选排序及安全兜底；支持 Utility/FIFO/FixedOrder，仍为中央控制。见 `unified.rs`、`unified_collect.rs` 与 `job/policy.rs` |
| 两层 Job 清理与多态 | [job/](../../crates/sim-core/src/job/)（`JobKind`、`JobDriver`、`Toil`、`PawnPather`）与 [world/jobs/](../../crates/sim-core/src/world/jobs/)（`mod` + 各类 Job 执行文件） | 对应 `Pawn_JobTracker.CleanupCurrentJob` + `JobDriver.Cleanup` 两层清理与 `Job.MakeDriver` 唯一派发点 |
| 任务图（单一写入者） | [task/graph.rs](../../crates/sim-core/src/task/graph.rs)、[task/ready.rs](../../crates/sim-core/src/task/ready.rs) | `TaskGraph` 管理任务生命周期与 ReadyIndex；仍与物理执行相耦合 |
| 物理样本与试剂（单一写入者） | [material/mod.rs](../../crates/sim-core/src/material/mod.rs)、[material/inventory.rs](../../crates/sim-core/src/material/inventory.rs)、[material/ledger.rs](../../crates/sim-core/src/material/ledger.rs) | `Inventory` 为 `SampleLocation`/`owner_task`/`ReagentLedger` 唯一写入者；手持与输出位样本从 `SampleState` 单源推导 |
| 预约与等待意图 | [reservation/mod.rs](../../crates/sim-core/src/reservation/mod.rs)、[reservation/wait_queue.rs](../../crates/sim-core/src/reservation/wait_queue.rs) | `ReservationManager` 与 `WaitQueue` 分离物理预约与等待意图 |
| 空间格网与寻路 | [spatial/mod.rs](../../crates/sim-core/src/spatial/mod.rs)、[spatial/grid.rs](../../crates/sim-core/src/spatial/grid.rs)、[spatial/astar.rs](../../crates/sim-core/src/spatial/astar.rs) | `NavigationGrid`（$O(1)$ 连通分量 `can_reach`）与 `SearchWorkspace` 零分配 A* |
| 历史与日志 | [record.rs](../../crates/sim-core/src/record.rs) | `EventLog::record` 为仿真日志唯一写入入口 |
| 快照与结构不变量 | [snapshot.rs](../../crates/sim-core/src/snapshot.rs)（`SNAPSHOT_SCHEMA_V3`）与 [world/invariants/](../../crates/sim-core/src/world/invariants/) | 状态与跨实体双向关系原子校验 |
| 客户端 HUD 与美术 | [crates/sim-app/src/app/](../../crates/sim-app/src/app/)、[art/](../../crates/sim-app/src/art/)、[hud/](../../crates/sim-app/src/hud/)、[tween.rs](../../crates/sim-app/src/tween.rs) | 纯表现层与只读 `WorldView` 消费端，原生 OpenGL 与 WebGL2 共用 |

这是一套针对现有实验室工作类型的基础运行时，不是完整原版运行时移植。普通工作、自动仪器操作与产物占位各有生命周期；新增领域动作仍需定义对应的前置条件、物理副作用和安全结束方式。当前使用四邻接加权 A*；尚未加入通用人员碰撞、动态避让及真正的气闸互锁和容量排队。

## 历史 legacy-v0.4 机制记录（非当前 API）

以下保留早期设计及当时的测试名称；`AssignTask`、`EnqueueTask`、`ClearWorkerDirective`、`InterruptWorkerJob` 与早期 ThinkTree 并非当前主干已提供的接口。现行命令见 [world/command.rs](../../crates/sim-core/src/world/command.rs)，现行覆盖见 [verification.md](../verification.md)。

旧版管理接口区分当前承诺和待执行意图：`AssignTask` 替换整条待执行队列，`EnqueueTask` 追加 FIFO 队列，`ClearWorkerDirective` 清空全部待执行项；这三者都不直接取消正在执行的工作。`InterruptWorkerJob` 单独请求中断，尚未携带实验资源的工作可释放预约并结束，已经携带样品、耗材、工具或进入不可中断操作的工作先安全收尾。队列在领取前不预占物理资源，领取时重新核对状态，过期项由统一路径清理。界面展示完整待执行队列和延期中断状态，不能再将该机制描述为单个指派标签。

`think_tree_runtime` 测试验证顺序与动态优先契约、条件组合、失败后的后续选择、稳定同分以及不由人员 ID 选择低娱乐活动。`navigation_runtime` 验证已走到第二格以后的施工重排、旧/重复/错误时刻事件、当前物理段保护，以及快照恢复后分块推进的一致性。`event_contracts` 验证缺失或错误时刻的当前完成事件不能恢复，同代额外事件不会提前或重复执行，故障暂停保留剩余工作并在修复后续时。这些验证的是 PD 的明确契约，未声称运行了 RimWorld 对照二进制。

## 历史领域差异与待复核设计（不代表当前实现）

PD 的目标是实验室仿真和策略比较，因此以下差异应由项目自己的规格与测试支持：

- **仿真时钟：** 上游按 tick 更新；PD 使用确定性离散事件和整数模拟毫秒，供 native/WASM、快照恢复和分支比较共同使用。
- **树节点评分：** 顺序 `Priority` 不按分数跳过叶子，动态 `PrioritySorter` 才过滤零分并排序。PD 当前静态组合节点以子节点最高分作为子树分数，原版允许节点单独配置分数；声明顺序用于稳定同分，未复制原版的随机工作列表。
- **到岗与下班：** 上游的 Sleep 是时间分配偏好，工作节点仍可给分；PD 的 Sleep 时段可定义为离场/不接实验承诺。这是园区考勤模型，不是数字格式转换。
- **指派：** 上游部分排队工作在入队时就预约。PD 可以在真正领取前只保存管理意图，避免无人执行时锁住实验资源，但必须在文档中明确该差异。
- **样品和设备：** PD 将预约从人员 Assignment 转交给自动 Operation，再转交给 OutputSample。上游人员工作清理逻辑不能直接代表这种实验设备生命周期。
- **安全收尾：** 上游工作清理可能把携带物放到地上；PD 若没有合法的地面样品存储，必须延期中断或完成安全归还。
- **参数：** 尿意、设施服务时长、场外恢复、实验室类别、污染惩罚、活动偏好都是 PD 领域设计。它们应能被单独调参、验证和替换。
- **房间速度：** `Scenario.room_tuning` 默认 `dedicated_speed_permille = 1000`、`contaminated_speed_permille = 1000`，不会凭房间标签自动产生尚未标定的速度差。要研究旧 `1050/850` 假设，应显式写入场景并在实验结果中报告该配置。
- **需求模型范围：** 当前需求模型采用状态与选择分离、活动过程恢复和区间结算；未复刻上游按需求类别改变衰减率、娱乐耐受、健康修正等完整生理系统，也未声称已按真实实验室人员数据标定。

## 历史 1.0 基线下的旧映射纠正

| 早期表述 | 修正后的证据与结论 |
| --- | --- |
| “已经以 1.7 原版源码为基础” | 首个来源当前无法固定和完整读取；本轮基线为明确固定的 1.0 提交 |
| “Work 9000 / Anything 5500 / Sleep 3000 / Joy 2000 是当前 PD 等价实现” | 这些源分数在 1.0 可以核对；PD 旧实现 Sleep 实为离场与工作 0，因此不能称为等价转换 |
| “低 joy 自动触发 RimWorld 的强制摸鱼” | 所核对的 joy 提供器不含该规则；取消这项源码归因，任何 PD 压力模型需独立规格 |
| “RoomRoleWorker_Laboratory 对应 1050/850 工速” | 原类存在，但只按研究台数量评分；PD 倍率不是该类的实现 |
| “Assignment 等于完整 JobDriver/Toil 框架” | 都表达分步工作，但旧大型匹配缺少独立提供器、可组合动作与统一终结的架构边界；需要以实际调用路径验证重构 |
| “定时 Incident 列表等于 Storyteller” | 当前只能称为预定事件执行；未证实已实现自适应故事调度 |
| “原行为 hash 不变即机制正确” | hash 兼容验证与机制正确性是不同验收目标；修复需求积分或抢占语义后需要明确版本变化 |

## 证据使用方式

新增行为应在规格或 ADR 中分别写出：参考的源文件/方法、PD 的领域差异、会改变的可观测行为和对应的行为测试。不能仅添加原版类名就宣布对齐，也不因为一个合理的 PD 设计不同于原版就将其判为缺陷。

当前实现与验证以 [状态页](../status.md)、[阶段规格](../README.md) 和代码为准。本页的 RimWorld 1.0 审计为历史参照；后续阶段的本地 1.7.5028 证据见 [来源登记](source-register.md) 与 [证据锁](../../research/rimworld-1.7.5028.lock.json)。不承诺复制原版全部系统。
