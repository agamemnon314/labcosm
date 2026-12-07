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

## 当前 Rust 入口

| 模块 | 实际职责与可以检查的接口 |
| --- | --- |
| [think_tree.rs](../../crates/sim-core/src/think_tree.rs) | `ThinkNode::{Priority, PrioritySorter, Conditional, JobGiver}`、只读 `ThinkContext`、`DecisionTuning` 和记录实际尝试的 `DecisionTrace` |
| [world/decisions.rs](../../crates/sim-core/src/world/decisions.rs) | 个人决策、当前工作重新考虑、共同资格检查与可选集中匹配；`explain_worker_decision` 用相同只读路径说明候选结果 |
| [world/work_givers.rs](../../crates/sim-core/src/world/work_givers.rs) | `WorkGiver` 提供器契约、工序/清洁提供器和 `work_for_worker`；按个人类别顺序，再在提供器内选择可达目标，检查全部工具/库房候选 |
| [world/task_board.rs](../../crates/sim-core/src/world/task_board.rs) | 只读任务发现、任务身份和阻塞解释；不分配工作或占用资源 |
| [world/worker_commands.rs](../../crates/sim-core/src/world/worker_commands.rs) | 替换/追加/清除待执行队列、显式中断请求、返岗意图及失效清理；意图入队不占物理资源 |
| [world/work_selection.rs](../../crates/sim-core/src/world/work_selection.rs) | 统一复核提议并提交；自主、集中和指派都经相同领取路径 |
| [jobs.rs](../../crates/sim-core/src/jobs.rs) | 序列化 `JobDriver { toils, cursor, waiting_operation }`、`Toil`、结束原因与中断结果；`AssignmentStep` 为派生展示信息 |
| [world/job_runtime.rs](../../crates/sim-core/src/world/job_runtime.rs) 与 `world/job_drivers/*` | 共用瞬时动作推进、异步操作等待/完成、工序/清洁/生活动作、终结清理和运行时不变量；领域动作仍需独立定义 |
| [resources.rs](../../crates/sim-core/src/resources.rs)、[lab.rs](../../crates/sim-core/src/lab.rs) | 多资源事务、owner 与 token 索引、设施席位和物料/样品守恒；到达占位不代替预占 |
| [needs.rs](../../crates/sim-core/src/needs.rs) | 初始化与参数、状态相关消耗、活动期间恢复、场外恢复、跨排班时间结算；个人选择与生理积分分开 |
| [rooms.rs](../../crates/sim-core/src/rooms.rs)、[scenario.rs](../../crates/sim-core/src/scenario.rs) | `room_tuning` 显式管理房间假设；专业房间/污染房间速度默认均为 1000，只有场景显式选择才有加成/减速；与需求、活动、决策参数一起验证 |
| [world/navigation.rs](../../crates/sim-core/src/world/navigation.rs)、[spatial.rs](../../crates/sim-core/src/spatial.rs)、[event.rs](../../crates/sim-core/src/event.rs) | 路径与当前动作绑定；路线代次、动作索引、格索引及到达时刻校验；施工重排保留已开始的物理段并安排新到达事件 |
| [world/event_validation.rs](../../crates/sim-core/src/world/event_validation.rs) | 操作完成事件同时核对身份、代次、暂停状态与精确完成时刻；恢复时验证未暂停操作有当前完成事件，允许队列保留失效历史事件 |

这是一套针对现有实验室工作类型的基础运行时，不是完整原版运行时移植。普通工作、自动仪器操作与产物占位各有生命周期；新增领域动作仍需定义对应的前置条件、物理副作用和安全结束方式。路径仍使用四邻接 BFS，尚未加入人员碰撞、动态避让和不同地形成本。

管理接口已经区分当前承诺和待执行意图：`AssignTask` 替换整条待执行队列，`EnqueueTask` 追加 FIFO 队列，`ClearWorkerDirective` 清空全部待执行项；这三者都不直接取消正在执行的工作。`InterruptWorkerJob` 单独请求中断，尚未携带实验资源的工作可释放预约并结束，已经携带样品、耗材、工具或进入不可中断操作的工作先安全收尾。队列在领取前不预占物理资源，领取时重新核对状态，过期项由统一路径清理。界面展示完整待执行队列和延期中断状态，不能再将该机制描述为单个指派标签。

`think_tree_runtime` 测试验证顺序与动态优先契约、条件组合、失败后的后续选择、稳定同分以及不由人员 ID 选择低娱乐活动。`navigation_runtime` 验证已走到第二格以后的施工重排、旧/重复/错误时刻事件、当前物理段保护，以及快照恢复后分块推进的一致性。`event_contracts` 验证缺失或错误时刻的当前完成事件不能恢复，同代额外事件不会提前或重复执行，故障暂停保留剩余工作并在修复后续时。这些验证的是 PD 的明确契约，未声称运行了 RimWorld 对照二进制。

## 必须明确保留的领域差异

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

## 纠正旧映射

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

迁移范围和整体验证结果，以本次基础运行时的 ADR、代码和验收记录为准；本表给出源码支持的责任边界与具体 Rust 入口，不承诺复制原版全部系统。
