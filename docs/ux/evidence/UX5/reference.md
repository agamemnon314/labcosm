# UX5 持续告警、短消息与对象历史

J05 要回答三个不同问题：设备此刻是否仍有故障、刚提交的维修是否受理、哪一拍真正完成了维修。RimWorld 的持续告警会重新读取世界条件，短消息有单独的显示期限，历史记录又能在定位目标失效后继续阅读。Labcosm 可沿用这些边界，故障身份和修复时刻则由自己的 Core 决定。

## RimWorld 的可核对路径

| 本机方法与行段 | 实际行为及边界 |
| --- | --- |
| `RimWorld.AlertsReadout.CheckAddOrRemoveAlert` 253–276，`RimWorld.Alert.Recalculate` 130–138 | `AlertsReadoutUpdate` 第 110 行等位置调用前者。重新取报告后，只有活跃且尚未登记的告警实例才加入并调用 `Notify_Started`。再次检查同一活跃实例不重发开始通知。报告不活跃、强制移除或检查抛错时会移除实例。此后若报告重新为真，可以再次触发开始通知。 |
| `RimWorld.Alert_PasteDispenserNeedsHopper.GetReport` 47–50，`RimWorld.AlertReport.CulpritsAre` 109–115 | 分配器告警在 `BadDispensers` 10–38 重新查找没有相邻料斗的设备，把所有命中设备交给同一份报告。对这个 `List<Thing>` 重载，非空列表即可激活。两台设备都缺料斗时，修好其中一台只缩短对象列表，整个告警仍然活跃。 |
| `RimWorld.Alert.OnClick` 170–198，`Verse.CameraJumper.TryJumpAndSelect` 16–23 | 点击时重新取报告，过滤无效目标，按点击方向轮换仍有效的目标。没有目标时不跳转。有目标时在同一目标上执行定位和选择。 |
| `Verse.Messages.AcceptsMessage` 126–147、`Message(Message, bool)` 55–73、`Update` 21–29 | 空文本不接受。已有相同文本和相同顺序目标的活跃消息，同帧重复直接忽略，后续帧重复会刷新原消息并闪烁。新消息可按标志进入档案，活跃列表只留最近 12 条并清除过期项。消息合并的依据与告警实例的身份不同。 |
| `Verse.LetterStack.ReceiveLetter(Letter, …)` 56–84、`RemoveLetter` 86–90 | 符合展示条件的即时信件记录到达 tick，进入信件栏，也交给档案。延迟信件先排入等待队列。移出信件栏时只移除该条并调用其移除钩子，此方法不删除档案。原作另有按偏好暂停的分支，Labcosm 告警默认保持用户的时间意图。 |
| `RimWorld.Archive.Add` 27–42、`CheckCullArchivables` 81–104 | 同一个已归档对象不会重复加入，新条目按创建 tick 排序。裁剪预算为 200 条未固定且当前允许裁剪的条目，所以总条数可能超过 200。 |
| `RimWorld.MainTabWindow_History.DoArchivableRow` 199–297，`Verse.CameraJumper.CanJump` 165–193 | 行先画名称和创建时间。右键第 287 行检查当前目标能否定位后才跳转，普通点击打开档案。对物体和地图格，检查涉及当前仍存在的地图、有效位置及边界。`Verse.Message.Draw` 144–202 对短消息也有独立的定位检查。 |
| `RimWorld.Archive.Notify_MapRemoved` 106–112，`Verse.LookTargets.Notify_MapRemoved` 317–320 | 地图被移除时，档案逐条通知定位目标列表，目标列表清除属于该地图的引用。档案文本仍可存在。Labcosm 的历史定位还须校验会话代次，以免旧条目命中新会话同号设备。 |

## Labcosm 的事实来源与反例

- **设备故障。** 当前状态取设备的 `service.fault`。维修必须由匹配的工作成功结束，才会清除故障并推进服务代次。成功完成时另有 `EquipmentServiced` 物理事件。人工注入故障的入口写诊断日志，运行过程触发故障的入口会发 `EquipmentFault`。单靠查找一种事件会漏掉进入会话时已经故障的设备。无法追溯开始时间时，应显示首次观察时间。[服务状态](../../../../crates/sim-core/src/station/service.rs) · [手动故障入口](../../../../crates/sim-core/src/world/intervention.rs) · [运行故障事件](../../../../crates/sim-core/src/world/actions/service.rs) · [维修完工](../../../../crates/sim-core/src/world/jobs/physical_sample.rs)
- **供给与保护。** 工位投影提供 `supply_interrupted`，同一设备的 `SupplyChanged` 记录供给操作。重复设置相同供给值也可产生日志事件，持续告警应以实际状态转换为准。样品投影的 `protection` 是可选值；有读数时可用既有 `StorageCondition::is_satisfied_by` 核对实际条件，缺读数时显示未知。已发生的样品损害与此刻的保护不足分别呈现，恢复保护不能被描述为撤销已有损害。[工位和样品投影](../../../../crates/sim-core/src/world/view.rs) · [供给更新](../../../../crates/sim-core/src/world/intervention.rs) · [保护条件](../../../../crates/sim-core/src/catalog/material.rs) · [实际损害条件](../../../../crates/sim-core/src/material/inventory.rs)
- **载入与历史。** 当前版本的世界快照包含整个 `World` 及已有的物理事件日志。UI 可以回看所恢复的事件切片，绑定新会话时从该切片末尾接收新消息，活跃问题由当前世界重新派生。展示上限和最早可见时刻应明确。物理事件没有记录的历史，以及旧会话的点击、确认与消息，均不能还原成新事件。[世界快照](../../../../crates/sim-core/src/world/persistence.rs) · [世界持有的日志](../../../../crates/sim-core/src/world/mod.rs) · [事件类型和顺序](../../../../crates/sim-core/src/record.rs)

**J05 手算反例。** 同一会话中，设备 A、B 同时故障，应有两条活跃记录。确认 A、连续推进、受理 A 的维修，A 和 B 都继续活跃。A 维修成功时只结束 A 的本轮记录。A 再次故障产生新轮次，B 仍是最初那一轮。若保存时 A 尚未修完，载入后从故障位重新显示 A，旧的受理和完工信息不能重播为新消息。历史目标已消失时保留文字并说明无法定位。

## 证据指纹

使用 `rw_harness.py show-method --kind decompiled` 核读本机 RimWorld 1.7.5028 rev893，反编译器为 ilspycmd 9.1.0.7988。`Assembly-CSharp.dll` SHA-256 为 `2c7329071431f108378cc1d2c2b0d2a3dcebd5d3053d7bd4f60684fd00966919`。UX5 的文件指纹及 11 条方法证据已由 `lock-stage` 和 `add-claim` 登记。[研究锁](../../../../research/rimworld-1.7.5028.lock.json)

| 反编译文件 | SHA-256 |
| --- | --- |
| `RimWorld/AlertsReadout.cs` | `33952e6278899ab51b33fbbf93bb38ba889495112fcb6c261026048c6fd860d6` |
| `RimWorld/Alert.cs` | `4ddcddb76329cb7aac0f06f54355002dfac48cdc7dd8c1bcd33da1595af286bf` |
| `RimWorld/Alert_PasteDispenserNeedsHopper.cs` | `2443b45eca448eeb599e18bf273298ce060fbe0cdafcc10ded6df4ee5f769f9b` |
| `RimWorld/AlertReport.cs` | `2ea860b56a899b2105f1117b5ab2f298025823d8b752888bc21d0bd4b6440fa0` |
| `Verse/Messages.cs` | `10c566f80e2d89c90654075a496eaabafb8fed7e018009206f93ce2b6ab42a1a` |
| `Verse/Message.cs` | `e96ac259f4d165ddbd2f4bfe247e1275f72a351483d500494cf0ab75e1996fc8` |
| `Verse/LetterStack.cs` | `29da4eb4760bf30a7b4a37de2e9c59b06a58b11a9f907c4fff7c61fbd948903a` |
| `RimWorld/Archive.cs` | `a5873ed22c12d6781e6ef3fcb9ff6e1d1bf829616ed0cf6cf81e2fdbd2b99091` |
| `RimWorld/MainTabWindow_History.cs` | `a5bbc53837f1505d44f1230929786ca1b1785539bb110e3ff68d31ff7a67c5ec` |
| `Verse/LookTargets.cs` | `068b985b825a5ddad3a622c8e1655cf04b0817051fe318302d0c912325ce874c` |
| `Verse/CameraJumper.cs` | `efad188746240dc51660a3ac0b7230f8742e5dee1dd3d417cd46b9b9bdd0c12f` |

本次没有启动参考游戏。告警列表的增删、重新取报告、归档与定位失败均有直接静态分支。实际出现延迟和音效节流未测量，也未用作 Labcosm 的时序依据。J05 的两端用户旅程仍需在 Labcosm 的原生端与 Web 端验证。
