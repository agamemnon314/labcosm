# 机制研究来源登记

核实日期：2026-12-07。此表记录实际读到的资料及其支持范围；仓库依赖另见 [THIRD_PARTY.md](../../THIRD_PARTY.md)。

通用研究资料和阅读路线另见 [机制与算法知识库](README.md)；新增文献线索不自动升级为已核实源码证据。

## 当前主力本地基线（RimWorld 1.7.5028 rev893）

- **来源**：用户准备的本地正版/研究副本 `RimWorld 1.7.5028 rev893`（`Assembly-CSharp.dll` `15,654,400` 字节，SHA-256 `2c7329071431f108378cc1d2c2b0d2a3dcebd5d3053d7bd4f60684fd00966919`，含 `Data/*/Defs/*.xml` 全套官方扩展包与随附 `Source/` 43 个参考文件）。
- **反编译工具**：仓库外独立部署 `ilspycmd` `9.1.0.7988`（`ICSharpCode.Decompiler`）与 `ILSpy` GUI `11.2.0.10050`，全量反编译输出至仓库外 `tools/rimworld-1.7-decompiled/Assembly-CSharp`（`9,256` 个 `.cs` 文件）。
- **索引与校验工具**：`scripts/research/decompile-rimworld-local.ps1`、`scripts/research/rw_harness.py`、`scripts/research/verify-rimworld-1.7-local.py`；已由各递增阶段实际阅读并锁定的文件指纹见 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)（目前已锁入 **S1** 阶段的 13 个反编译 `.cs`、1 个官方 `Source/` `.cs` 与 2 个 `JobDefs` `.xml`）。

```bash
python scripts/research/verify-rimworld-1.7-local.py
```

## 历史 1.0 公开源码基线（保留对照）

本轮可完整读取、固定提交并独立核对的来源是 [josh-m/RW-Decompile](https://github.com/josh-m/RW-Decompile/tree/d5bbfd741a46452bbfbec3a38b11a122f766f057)，提交 **`d5bbfd741a46452bbfbec3a38b11a122f766f057`**，提交说明为 `1.0 Decompile`，日期为 2018-10-25。它是 **RimWorld 1.0** 的架构参考，不是先前提到的 1.7 源码。

[Properties/AssemblyInfo.cs](https://github.com/josh-m/RW-Decompile/blob/d5bbfd741a46452bbfbec3a38b11a122f766f057/Properties/AssemblyInfo.cs) 记录程序集版本 `1.0.6864.30166`。按同提交 [VersionControl](https://github.com/josh-m/RW-Decompile/blob/d5bbfd741a46452bbfbec3a38b11a122f766f057/RimWorld/VersionControl.cs) 的换算方法，可推导游戏版本为 `1.0.2059 rev1005`。该推导不代表已实际运行游戏核验版本。

每个核对文件的不可变链接、Git blob SHA-1、原始字节 SHA-256 和核对方法见 [rimworld-source.lock.json](../../research/rimworld-source.lock.json)。登记文件保存证据索引，不包含上游 C# 源文件。详细语义见 [源码核对记录](rimworld-source-audit.md)。

已有本地参考 checkout 后，可在本项目根目录执行校验：

```bash
python scripts/research/verify-rimworld-reference.py --source-dir /path/to/RW-Decompile
```

命令中的脚本路径以本项目根目录为基准；脚本会自行定位本项目 source lock。它只读取本地 checkout，验证 HEAD、28 个文件的字节数、SHA-256、Git blob ID 及 HEAD 树中的记录，不下载或向项目复制反编译代码。成功返回 0，证据不匹配返回 1，输入/读取错误返回 2。

| 来源 | 本轮实际结果 | 可用于支持的结论 |
| --- | --- | --- |
| `codexvn/RimWorldDecompiled` | GitHub API 的 `commits/main` 返回 404；未取得完整、可固定的版本 | 不能用搜索摘要证明此前的“1.7.4985 已完整核对”说法 |
| `Chillu1/RimWorldDecompiled` | GitHub API 返回 451，响应注明 `Repository access blocked`、`dmca` | 本轮未把它作为完整源码基线 |
| `josh-m/RW-Decompile` | GitHub 文件读取及独立 git checkout 均成功，提交一致 | 以下人员决策、工作提供器、执行生命周期、预约和需求类在该 1.0 提交中的行为 |

## 已核对的核心文件组

| 文件组 | 实际核对内容 | 不据此推断的内容 |
| --- | --- | --- |
| `ThinkNode`、`ThinkNode_Priority`、`ThinkNode_PrioritySorter`、`ThinkNode_Conditional`、`ThinkNode_JobGiver` | 树节点的组合、分数筛选、失败后继续尝试、Job 产生接口 | 缺少对应 XML 时，不能还原完整人类主树的节点顺序 |
| `JobGiver_Work`、`Pawn_WorkSettings`、`WorkGiver`、`WorkGiver_Scanner` | 以单个 pawn 为参数按个人分工扫描候选；类别优先级、同类优先级、可达性、目标优先级与距离 | 不能将 PD 的全局候选元组和跨人员轮转说成原版算法 |
| `Pawn_JobTracker`、`Job`、`JobQueue`、`ThinkNode_QueuedJob` | 当前 Job 与 Driver、待执行队列、常驻树覆盖、订单抢占、可暂停工作重新入队、统一终结 | 不能承诺任意工序都能无损中断或完整恢复 Driver 的每个中间状态 |
| `JobDriver`、`Toil`、`ToilCompleteMode`、`JobCondition` | 预占入口、动作序列、进入/更新/结束动作、到达或延时完成、失败条件、异常退避 | 不代表 PD 的旧 `AssignmentStep` 大型匹配已经具有这些扩展边界 |
| `ReservationManager` | pawn + job + target + layer 的预约、容量/数量检查、释放；强制订单的特殊抢占 | 不代表上游提供 PD 的多资源原子事务与设备所有权转移语义 |
| `Pawn_NeedsTracker`、`Need_Joy`、`Need_Rest`、`JobGiver_GetFood`、`JobGiver_GetRest`、`ThinkNode_Priority_GetJoy` | 定期需求更新，具体需求与时间表的优先级，恢复/消耗条件 | 不支持“娱乐低于 12% 必定强制摸鱼”、PD 的尿意系统或按排班降低初始娱乐值 |
| `RoomRoleWorker_Laboratory` | 用研究台数量产生房间角色评分 | 不支持 PD 的实验室种类划分、混放污染规则和 1050/850 工速倍率 |

## PD 明确自定的规则

这些设计可以保留或调整，但需要通过 PD 的业务规格和行为测试论证，不能以 RimWorld 类名代替证据：

- 整数模拟毫秒、离散事件队列、稳定平局规则、快照与跨端确定性。
- 工作人员打卡上下班、园区外恢复、尿意、实验室领域的休息设施。
- 原子领取人员、样品、耗材、工位和工具，以及 `Assignment → Operation → OutputSample` 的设备占用转移。
- 自动仪器脱离人员持续运行、设备产物等待下游取样、归还共享工具后结束清洁承诺。
- 集中派工、自治接活和外部指派并存；暂未领取的管理意图不占物理资源。
- 需求速率、恢复量、活动时长、房间加成、事件安排等参数。场景通过 `needs_tuning`、`activity_tuning`、`decision_tuning` 和 `room_tuning` 明示相应假设。房间速度默认 `1000/1000`，即中性；过去的 `1050/850` 只有明确场景配置时才应用，不能称为上游原值或已校准结果。

## 历史资料记录

以下是早期文档保留的调研线索。本轮没有重新逐项读取、编译或验证它们，不作为上述源码结论的替代证据。

| 来源 | 历史用途 | 本轮核实范围 |
| --- | --- | --- |
| [BulletTrain222/rim-rs](https://github.com/BulletTrain222/rim-rs/tree/b61b88f353b386bc8b4e58e0ab08f15f106a6273) | 模拟 crate 与渲染层分离的工程布局 | 未重新核对 |
| [Project Porcupine](https://github.com/OrderOfThePorcupine/ProjectPorcupine) | 工作、搬运和预占的概念参考 | 未重新核对；本轮无代码导入 |
| [Bevy ECS System Ordering](https://docs.rs/bevy_ecs/latest/bevy_ecs/system/) | 系统顺序的工程参考 | 未重新核对；未引入 Bevy |
| [nexosim](https://github.com/asynchronics/nexosim) | 离散事件与状态保存概念 | 未重新核对；未引入为依赖 |
| [wasm-bindgen Serde Guide](https://rustwasm.github.io/docs/wasm-bindgen/reference/arbitrary-data-with-serde.html) | WASM 边界的数据传递 | 未重新核对；实际依赖以 manifest/lock 为准 |
| [ExampleMending](https://github.com/RWDevathon/ExampleMending) | WorkGiver、JobDriver 与 Toil 教学 | 未重新核对；不能据教学示例宣称已逐函数审阅原版 |

旧版登记中关于 EULA、GPL 和“官方鼓励”的措辞不作为本轮代码研究的结论。本轮依据固定源码研究机制，以 Rust 独立实现 PD 的领域规则，不向交付仓库导入游戏代码或资产。
