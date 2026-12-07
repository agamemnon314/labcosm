# ADR-0004：以源码契约重建人员决策与任务运行基础

- 状态：已实现；验证见 [验收记录](../verification.md)
- 日期：2026-12-07
- 引擎语义：`0.3.0`；快照：`pd-world-snapshot-v2`
- 取代 ADR-0003 中的单条指派、全局候选筛选式自治、Greedy 需求兼容例外和旧 hash 兼容决策。

## 为什么改

此前“行为树”主要是返回分数列表，自治先生成全局候选再按人过滤，执行靠 `world.rs` 中的大型 AssignmentStep 状态分支。名称与 RimWorld 类似，职责和失效语义却没有逐项核对。生活设施在途不占席位、发料后的 live reservation 残留、改路后旧 path_index 事件失效等问题还会破坏实际运行。

本次把决定做什么、接手资源、执行步骤、设备独立运行和保存恢复分别建立明确契约。保留实验室自己的样品、耗材、共享工具和输出背压语义。

## 证据与适用范围

完整核对来源为 `josh-m/RW-Decompile` 的固定提交 `d5bbfd741a46452bbfbec3a38b11a122f766f057`，提交说明为 1.0 Decompile。最初建议的 codexvn 源当前 API 返回 404；Chillu1 返回 451。本次不声称复刻 1.7，也不从缺失的 XML 推断原版完整默认行为树。

[源码审计](../research/rimworld-source-audit.md)列出读到的方法、语义和适配边界，[source lock](../../research/rimworld-source.lock.json)记录 28 个文件的固定 URL 与指纹。Rust 实现独立编写；参考 C# 不进入运行时依赖或发布包。可以用 `scripts/research/verify-rimworld-reference.py --source-dir <checkout>` 复核本地参考源码。

## 决策与管理边界

```mermaid
flowchart TD
    W[世界状态与个人需求] --> T[个人 ThinkTree]
    Q[管理队列与工作设置] --> T
    T --> P[生活 JobGiver]
    T --> G[个人 WorkGiver 扫描]
    G --> C{选工方式}
    C -->|自主或指派| J[接手与资源复核]
    C -->|集中派工| D[全局提议匹配]
    D --> J
    P --> J
    J --> R[JobDriver 与 Toil 游标]
    R --> W
```

`ThinkNode::Priority` 按声明顺序尝试子节点；`PrioritySorter` 按正分排序，失败继续尝试；`Conditional` 负责分支门控；JobGiver 只提出可执行任务。相同分数按声明顺序打破平局，这是 PD 为可复现运行作出的适配，原参考源码会随机排列工作列表。

`world/decisions.rs` 用同一个个人树判断生活、排班和工作。所有模式都允许“高分需求没有可执行任务时继续尝试”，取消 Greedy 特例。急需并非一张永远禁止工作的隐形锁：设施不存在、满员或不可达时，要由实际候选决定后续行为。

`world/work_givers.rs` 的 StageWorkGiver 与 CleaningWorkGiver 分别提供候选、跳过条件和单目标可行性查询。自治先按人员分工顺序走 WorkGiver，再在该 provider 内比较任务优先级、进度和路线；扫描会考虑所有可用清洁工具与库房。工作类别相同分数时的 provider 顺序是 PD 的声明顺序，不能归因于 RimWorld 的默认 Def 数据。

集中匹配器只比较每名人员的树所允许的提议。它没有权限修改身体需要、绕过考勤、直接移动物品或抢占已经开始的作业。`WorkerTurnOrder` 仅轮转人员获得选择机会的先后，不为人员挑选任务。

`explain_worker_decision()` 和 `WorldView.worker_decisions` 为只读解释，包含尝试的 giver、评分、是否产生任务及最终选择；查询不会分配 ID、预约或改动未来模拟。

## 当前任务、待办与中断

每个人的当前 Assignment 和待执行 FIFO 队列是不同状态。每个队列最多 32 项，限制由核心与客户端共享。

| 操作 | 行为 |
| --- | --- |
| `assign_task` | 替换该人的整个待执行队列，不取消当前 Assignment |
| `enqueue_task` | 追加到队尾；拒绝重复、无效任务和满队列 |
| `clear_worker_directive` | 清空待执行队列，不取消当前任务 |
| `interrupt_worker_job` | 独立请求结束当前任务；安全时立即结束，不安全时返回 `DEFERRED` |
| `request_worker_return` | 结束可中断休闲并短暂推迟新休闲任务，不增减需求值 |

队列是意图，排队期间不占用物理资源。同一 Task 可以由一条意图独占；队首缺料时保持队序，人员仍能处理生活需求。接手时重新检查任务代次、人员资格、完整路线和全部资源。无效意图会清理；队列、延期中断和返岗期限都进入快照。

中断有两层判断。物理安全要求不能丢掉已发耗材、在手样品或共享工具，也不能删除进行中的人工/清洁作业。行为层的 `InterruptOptional` 不打断已选择的进餐、如厕、必要休息和考勤，避免多个急需之间反复重启。显式 `InterruptForced` 可以结束安全的非考勤生活活动；恢复量只按已经执行的时间计算。

载货或人工操作中的中断请求通常要等当前实验承诺完成、或工具归还后才生效；没有任意位置暂停、丢物、回滚消耗或跨人接管。中断不会改变自动选工许可，自治/集中模式可能立即选择同一 Task 的新 Assignment。要保持等待，应先设为 `managed` 或停领，再请求中断。

## 一个可保存的执行游标

Assignment 内保存 `JobDriver { toils, cursor, waiting_operation }`。`AssignmentStep` 仅是由当前步骤推导的界面/指标投影，不能独立修改。

| 任务 | 组合的主要步骤 |
| --- | --- |
| 实验工序 | 移动到库房 → 领料 → 移动到样品 → 取样 → 移动到设备 → 等待设备可操作 → 人工操作 |
| 清洁 | 到工具架 → 借工具 → 到脏设备 → 等待可操作 → 清洁 → 返回工具架 → 归还 |
| 生活 | 到设施或目标格 → 持续活动；下班再到大门离园 |

`world/job_runtime.rs` 统一推进瞬时动作，遇到移动、等待条件或 Operation 时让出执行；三个 `job_drivers` 模块实现领域副作用。Operation 完成只推进同一游标，没有另一份可分叉的任务状态机。

所有结束经过 finalizer，带 `Succeeded`、`Incompletable`、`InterruptOptional` 或 `InterruptForced` 原因。无载货且失去路线的任务可结束并释放预约；合法建造命令事先拒绝截断承诺路线。已经携带物品却被内部数据损坏困住，属于不变量错误，不能伪装为成功或静默删除货物。

人工上机后设备可能继续自动运行，此时 worker/job 结束，设备资源 owner 转为 Operation；输出留在上游时由 OutputSample 保有设备容量；样品实际取走才释放上游并形成新一代脏污。清洁结束后工具还在返还途中，设备仍不能接新工序。这些都是 PD 领域契约。

## 预约、需求、事件与参数

- 预约是 live 索引，审计历史单独存储。领出耗材后移除 shelf claim，物料转入 carried/issued 账；结束不能留下指向消失 job 的 token。
- 生活设施使用 `FacilitySlot`，在出发时原子预约，覆盖在途和实际使用。释放、取消、故障失效和拆除检查使用同一份索引。
- 清洁 TaskId 的 cycle 由设备实际再次变脏推进，取消未开始的清洁不改变代次。
- 需求按状态切换前的上下文结算；走路和故障等待不是人工操作。活动恢复随实际时间积分，取消不撤销已经恢复的部分，也没有完成时额外礼包。加班按真实排班时间交集累计。
- 初始需要由配置给出，不按 WorkerId 长度、枚举序号或未来排班制造低心情；移除工作时 joy<12% 强制摸鱼的伪源码规则。
- 行走续步用 assignment、toil index、motion generation、path index 和到达时间共同识别；施工改路保留正在进行的那一格时间并重排后续事件。
- Operation 完成同样校验 generation 和准确 deadline。恢复检查当前动作必须有有效的未来续步/完成事件，历史失效事件可以保留并被忽略。
- `needs_tuning`、`activity_tuning`、`decision_tuning`、`room_tuning` 显式进入场景与 hash。需求速率、活动收益、如厕模型及实验室房间分类是待标定的 PD 假设。房间工速默认 1000/1000；1050/850 只能由场景明确选择。工时按整数向上取整，不再隐藏封底到 1000ms 或 200‰。

`lab_settled_and_clean` 表示所有实验订单完成、工艺设备净空洁净、工具归还、无在手实验资源；正常生活活动和下一天的日历检查不阻止实验室完成。界面和 Agent 可以分别观察实验完成与人员仍在生活。

## 格式与兼容决定

行为与快照结构都改变，因此引擎语义升为 `0.3.0`，快照 schema 升为 v2。场景 v1 可继续读取，省略 tuning 使用明确默认值。旧 0.2 快照/日志不能被新引擎静默重解释；原始历史文件可在旧提交运行。新夹具由新引擎实际运行重新生成，并以 native/WASM 一致性验收。

`NudgeWorker` 在新语义中是 `RequestWorkerReturn` 的无增益别名；0.2 的需求魔法不保留。旧的 hash 兼容矩阵是 ADR-0003 的历史证据，不代表本次仍承诺同 hash。

## 当前边界

这是一套有来源证据的 PD 任务基础，不是完整 RimWorld 引擎移植。没有健康/战斗/社交/情绪崩溃、娱乐耐受、多人 job、动态人物碰撞、原版 Def XML 或自适应 Storyteller。寻路仍是四邻接 BFS，房间仍全图 flood fill，队列意图不提前预约，实验耗时仍由场景参数决定。扩大规模或新增领域规则应沿这些职责扩展，并增加能验证行为差异的测试。
