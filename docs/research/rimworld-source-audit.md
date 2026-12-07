# RimWorld 人员运行机制：固定源码核对

核对日期：2026-12-07。上游仅指 `josh-m/RW-Decompile` 的固定提交 [`d5bbfd741a46452bbfbec3a38b11a122f766f057`](https://github.com/josh-m/RW-Decompile/tree/d5bbfd741a46452bbfbec3a38b11a122f766f057)，即 1.0 反编译记录。文件指纹见 [source lock](../../research/rimworld-source.lock.json)，来源可用性及版本边界见 [来源登记](source-register.md)。

此文区分源码事实与 PD 设计选择。检验架构时应沿调用与状态转移核对，不能仅凭相似类名判断实现完成度。

## 1. 决策树产生具体 Job

[`ThinkNode_Priority.TryIssueJobPackage`](https://github.com/josh-m/RW-Decompile/blob/d5bbfd741a46452bbfbec3a38b11a122f766f057/Verse.AI/ThinkNode_Priority.cs) 按子节点顺序调用，取得第一个有效 `ThinkResult` 即返回。某个节点没有工作，不阻止后面的节点继续尝试。

[`ThinkNode_PrioritySorter.TryIssueJobPackage`](https://github.com/josh-m/RW-Decompile/blob/d5bbfd741a46452bbfbec3a38b11a122f766f057/Verse.AI/ThinkNode_PrioritySorter.cs) 反复选择分数大于零且达到 `minPriority` 的最高分子节点。若该节点未能提供有效工作，就从本次候选中移除，继续尝试。子节点初始工作列表会随机插入，因此不能把 PD 的固定同分顺序称为原版行为。

[`ThinkNode_Conditional`](https://github.com/josh-m/RW-Decompile/blob/d5bbfd741a46452bbfbec3a38b11a122f766f057/Verse.AI/ThinkNode_Conditional.cs) 用条件包裹子树；[`ThinkNode_JobGiver`](https://github.com/josh-m/RW-Decompile/blob/d5bbfd741a46452bbfbec3a38b11a122f766f057/Verse.AI/ThinkNode_JobGiver.cs) 将 `TryGiveJob` 的结果包装为含来源节点的决策结果。树的职责是选择下一项工作，工作执行和资源变更由另一层承担。

**对 PD 的约束：** 应有可组合的条件、顺序优先和动态优先节点，以及能返回“无可用 Job”的叶节点。高分需求没有可达设施时应尝试可行的后续方案；若实验室另有“生理需求未满足就禁止实验”的规则，应将其显式定义为领域资格条件。把所有判断写成一个平铺 `if` 列表，或者只改成树形枚举但仍由全局派工决定结果，都没有完成这个边界。

## 2. WorkGiver 按单个人扫描世界

[`Pawn_WorkSettings.CacheWorkGiversInOrder`](https://github.com/josh-m/RW-Decompile/blob/d5bbfd741a46452bbfbec3a38b11a122f766f057/RimWorld/Pawn_WorkSettings.cs) 按个人启用的工作类别和优先级生成工作提供器顺序。`0` 为停用，`1..4` 数字小的优先；类别同分时还有 `naturalPriority`，类别内有 `priorityInType`。紧急与普通提供器分开缓存。

[`JobGiver_Work.TryIssueJobPackage`](https://github.com/josh-m/RW-Decompile/blob/d5bbfd741a46452bbfbec3a38b11a122f766f057/RimWorld/JobGiver_Work.cs) 以一个 pawn 为参数，按其提供器顺序扫描。它先检查能否使用提供器，尝试 `NonScanJob`，然后通过 `WorkGiver_Scanner` 搜索物体或格子，综合提供器的优先级、可达性和距离产生具体 Job。`HasJobOnThing/Cell` 与 `JobOnThing/Cell` 必须一致；发现目标但未能生成 Job 会记录错误。

**对 PD 的约束：** 订单工序、清洁等应是独立工作提供器，输入为当前人员与只读世界，输出为工作提议。管理者改变工作类别、排班、订单优先级与队列；中央匹配器可成为可选策略，但自治人员不应依赖先生成“全世界所有人×所有任务”再给个人筛一次的候选池。提交提议时仍必须复核并原子预占，扫描结果不能当成预约。

## 3. JobTracker 控制当前工作、覆盖与队列

[`Pawn_JobTracker`](https://github.com/josh-m/RW-Decompile/blob/d5bbfd741a46452bbfbec3a38b11a122f766f057/Verse.AI/Pawn_JobTracker.cs) 明确保存 `curJob`、`curDriver` 和 `jobQueue`。核心调用的职责如下：

| 方法 | 固定源码中可见的行为 |
| --- | --- |
| `JobTrackerTick` | 每 30 个 pawn 哈希间隔 tick 检查常驻树；推进当前 Driver；处理工作过期；空闲时寻找下一工作 |
| `DetermineNextJob` | 先检查常驻树，再检查主树；主树异常走错误恢复 |
| `ShouldStartJobFromThinkTree` | 检查新 Job、来源节点与 `IsContinuation`，防止同类持续工作被重复重新启动 |
| `StartJob` | 处理旧工作结束或可暂停工作入队；创建新 Driver；先预约再设置和开始动作序列 |
| `CheckForJobOverride` | 重新决策并在需要时以可选中断原因切换 Job |
| `TryTakeOrderedJob` | 设置玩家强制标记，考虑当前工作能否被玩家打断和队列修饰键；队首/队尾、清队列和立即中断都有明确分支 |
| `EndCurrentJob` | 记录结束原因并调用统一清理；错误/寻路错误后以短暂 Wait 退避；正常结束再寻找工作 |
| `CleanupCurrentJob` | 按条件释放当前 Job 的预约，标记 Driver 结束并执行 finish，清当前引用，校验预约；尝试将携带物品放下 |

`StartJob(resumeCurJobAfterwards: true)` 仅在旧 `JobDef.suspendable` 时把旧 Job 放回队首，并在清理时保留预约。它不是“任意动作都能从原始执行索引继续”的保证。重新入队的是 Job，恢复路径会重新创建 Driver。

[`JobQueue`](https://github.com/josh-m/RW-Decompile/blob/d5bbfd741a46452bbfbec3a38b11a122f766f057/Verse.AI/JobQueue.cs) 保存有序工作项，支持前插、后插、提取和出队。[`ThinkNode_QueuedJob`](https://github.com/josh-m/RW-Decompile/blob/d5bbfd741a46452bbfbec3a38b11a122f766f057/Verse.AI/ThinkNode_QueuedJob.cs) 决定何时给出队首工作；在其条件下会丢弃不能开始的队首项并清除预约。该版本的 `CanBeginNow` 主要涉及卧床/倒地资格，不能把这个方法名解释成完整资源与路线验证。

**对 PD 的约束：** 运行中的工作、管理意图、可恢复工作必须分开。终结应记录成功、目标失效、路线失效、请求中断等原因，并统一处理预约、设施席位、事件失效和人员当前状态。对携带样品、已领耗材、借出的工具，应定义安全收尾边界；原版“放到地上”不能直接套用到没有地面样品存储语义的实验室。PD 的待指派意图不预占资源是明确适配，因为原版某些排队路径会先做预约。

## 4. Driver 与 Toil 提供共用执行生命周期

[`JobDriver`](https://github.com/josh-m/RW-Decompile/blob/d5bbfd741a46452bbfbec3a38b11a122f766f057/Verse.AI/JobDriver.cs) 的扩展点包括 `TryMakePreToilReservations` 与 `MakeNewToils`。Driver 保存当前动作索引、剩余时间、下一动作索引、结束状态等。进入新动作前会清理旧动作并检查全局/当前动作结束条件，再执行进入动作；瞬时动作可继续推进。到达通知推进 `PatherArrival`，计时结束推进 `Delay`，寻路失败以显式错误结束。

[`Toil`](https://github.com/josh-m/RW-Decompile/blob/d5bbfd741a46452bbfbec3a38b11a122f766f057/Verse.AI/Toil.cs) 分离 `initAction`、更新动作、失败/结束条件和 `finishActions`。finish 既可能在进入下一步时执行，也可能因整个工作结束而执行。扩展一个工作应主要组合动作和条件，而不是给中央世界状态机不断增加一套从头到尾的特例。

[`JobCondition`](https://github.com/josh-m/RW-Decompile/blob/d5bbfd741a46452bbfbec3a38b11a122f766f057/Verse.AI/JobCondition.cs) 区分成功、无法完成、可选/强制中断、队列失效、一般错误、寻路错误等原因。[`ToilCompleteMode`](https://github.com/josh-m/RW-Decompile/blob/d5bbfd741a46452bbfbec3a38b11a122f766f057/Verse.AI/ToilCompleteMode.cs) 区分瞬时、到达、延时、忙碌结束和不自动完成。两者分别回答“整个工作为何结束”和“当前动作何时完成”。

**对 PD 的约束：** 使用可序列化的 Rust 动作计划和显式状态，不必移植 C# 回调结构。离散事件驱动可以继续保留，但进入、到达、延时完成、失败和清理必须走共用路径。旧事件应由工作身份/代次验证，瞬时推进应有确定的上限，避免失败后在同一模拟时刻无限重试。

## 5. 预约是工作生命周期的一部分

[`ReservationManager`](https://github.com/josh-m/RW-Decompile/blob/d5bbfd741a46452bbfbec3a38b11a122f766f057/Verse.AI/ReservationManager.cs) 的记录包括 claimant、job、target、maxPawns、stackCount 和 layer。`CanReserve` 检查存在性、地图、数量、其他预约与容量；`Reserve` 创建记录；`ReleaseClaimedBy(pawn, job)` 以工作为单位清理。某些强制 Job 可抢占其他人的工作，其语义不能推及普通自治领取。

**对 PD 的约束：** 设施容量必须包含已领取、尚在路上的人员。到达时再插入 `facility_occupants` 不能替代事先席位预约。预约应有明确 owner，并在完成、失败、取消、设施失效与恢复时满足同一守恒规则。PD 的 `try_reserve_all` 多资源事务、自动仪器的独立 owner、产物占设备直到取样，属于领域设计，不能冒称原版已经提供。

## 6. 需求与排班：可以证实什么

| 源方法 | 本次确实读到的行为 | PD 应如何表述 |
| --- | --- | --- |
| `JobGiver_Work.GetPriority` | Work 9、Anything 5.5、Sleep 3、Joy 2 | 这是该 1.0 源码的工作节点分数。PD 如果把 Sleep 定义为下班，应说明它改变了时间表语义 |
| `ThinkNode_Priority_GetJoy.GetPriority` | 首先检查需求、开局时间与 `allowJoy`；Anything 在 joy<0.35 时给 6，Joy 在 joy<0.95 时给 7，Sleep 在 joy<0.95 时给 2 | 不支持“Work 下 joy<0.12 得分 9.2 强制摸鱼” |
| `JobGiver_GetRest.GetPriority` | Work 返回 0；其他时段检查休息阈值/睡眠条件，通常给 8 | PD 的咖啡休息、下班与重度疲劳禁工需独立定义 |
| `Need_Rest.NeedInterval` | 按休息状态恢复或按类别衰减，耗尽足够久后有概率强制躺下 | 强制睡眠不是强制娱乐；不应混同 |
| `Need_Joy.SetInitialLevel/NeedInterval/GainJoy` | 初始值随机 0.5–0.6；分段消耗；娱乐类型耐受影响恢复 | 没有按紧排班降低初始 joy 以保证演示剧情的规则 |
| `Pawn_NeedsTracker.NeedsTrackerTick` | 每 150 个 pawn 哈希间隔 tick 更新需求 | PD 用整数分段积分是仿真适配；应正确结算状态改变前的时间段 |

这些阈值来自各 C# 方法。缺少对应 XML 时不声称已验证每个 `TimeAssignmentDef` 的最终配置，也不声称已还原整棵主树的实际节点排列。全部类名的路径和指纹可从 source lock 查到。

## 7. 对早期文档的纠正

- `RoomRoleWorker_Laboratory` **确实存在**，不能将其类名本身判为臆造。该类的 [`GetScore`](https://github.com/josh-m/RW-Decompile/blob/d5bbfd741a46452bbfbec3a38b11a122f766f057/RimWorld/RoomRoleWorker_Laboratory.cs) 只按研究台数量评分，未定义 PD 专业实验室的分类、洁净度和工速倍率。
- 本轮将 PD 房间速度假设移到显式 `room_tuning`，默认专业/污染房间均为 1000 千分比。`1050/850` 可由场景明确选择，不能再作为不加说明的“源码参数”。需求、活动和决策参数也分别进入 `needs_tuning`、`activity_tuning`、`decision_tuning`。
- 本提交的完整路径树没有 `JobGiver_Slack` 文件，所核对的 joy 决策方法也没有 12% 强制摸鱼逻辑。不能由此断言所有未来版本或 Mod 都不存在同名类；足以否定把 PD 当前规则无条件归为本次参考源码。
- PD 的定时故障/补料/插单列表不是已经实现原版 `Storyteller` 自适应调度。此前未核对的 UI、蓝图、房间、事件与政策系统应标记为概念参考或 PD 自定实现。
- 测试通过、跨端 hash 一致和旧快照兼容只证明各自的验证目标，不能证明与 RimWorld 机制一致。源码对照与行为回归需要分别记录。

## 8. 后续实现的验收问题

1. 一个工作提供器无可用目标时，是否继续尝试本人的下一个提供器？两个工作类别同分时是否有明确的稳定顺序？
2. 指令队列、当前工作与预约是否分别保存，重放/恢复后选择是否一致？
3. 个人设施是否在走路前预约席位？首个设施不可达时能否选下一个可达设施？
4. 工作结束的所有原因是否经过同一清理契约？取消后旧到达/完成事件是否无效？
5. 携带样品、发出的耗材、借用工具在打断/故障/地图变更后是否守恒？
6. 每个状态边界之前是否已按旧状态结算需求？一次推进和任意分块推进是否一致？
7. 新工作类型是否可以复用动作原语、失败条件和清理，而不需要重写整个中央状态机？
8. 源码支持的结构、PD 的域约束和未校准数值是否在文档和配置中分别标明？
