# UX2 地图选择、命令与目标校验

J02 中，陈澄右键点击分析仪时，菜单需要同时知道执行者是陈澄、目标是这台分析仪。RimWorld 的右键入口明确传入这两类信息。它还提供了一个可追踪的失败案例：菜单生成时检查可达性，随后真正下达工作时仍可能预约失败。这两个检查点支持 Labcosm 将预览与提交分开。

## 本机静态证据

用 `rw_harness.py show-method --kind decompiled` 读取本机 RimWorld 1.7.5028 rev893 的 ILSpy 反编译结果。程序集 `Assembly-CSharp.dll` 的 SHA-256 为 `2c7329071431f108378cc1d2c2b0d2a3dcebd5d3053d7bd4f60684fd00966919`，反编译器为 ilspycmd 9.1.0.7988。下表路径相对于本机反编译目录。UX2 的文件指纹和方法声明已登记在[研究锁](../../../../research/rimworld-1.7.5028.lock.json)。

| 反编译文件 | 文件 SHA-256 |
| --- | --- |
| `RimWorld/Selector.cs` | `38487bfbf160d558953dc716eed6459cd37190b5d6b3552c034255392209fcf7` |
| `RimWorld/FloatMenuMakerMap.cs` | `6690f62e103994487a7ae4b6d7378a7bcd85a111d62f457a65ce1d57aebe12c8` |
| `RimWorld/MapInterface.cs` | `f96a0098b60ab744db34034ee1ca481021f5d8437c0fc5f2021b2ce79976b75c` |
| `RimWorld/Targeter.cs` | `f0cf1772c980adc5cf1585bda18296b3ea0a60b763b3ceedc9546fa732e502c6` |
| `RimWorld/FloatMenuOptionProvider_WorkGivers.cs` | `a1905c3bc7b0c1100146af89efe48a1eae7ca770314083aa712f3fe16e3e9977` |
| `Verse.AI/Pawn_JobTracker.cs` | `44168aa031a7f9802c334c129ef38abb59db47800989cd463b90c8ba5f9ce267` |

| 读取的方法与行段 | 调用及失败路径 | Labcosm 的相应决定 |
| --- | --- | --- |
| `RimWorld.Selector.SelectUnderMouse` 594–698 | `HandleMapClicks` 第 245 行处理普通点选。无命中且未按 Shift 时清空。单命中时替换，按 Shift 可增减。重叠对象有轮换及储物特例。 | UX-C02。地图与列表共用稳定对象身份，空地可以清空。J02 对重叠候选使用可解释的优先级，必要时让用户选择。 |
| `RimWorld.Selector.SelectInsideDragBox` 417–513 | `HandleMapClicks` 第 249 行处理有效拖框。松开时若未按 Shift 则先清空。先检查人员栏，再对地图矩形候选去重并按类别优先级选取。没有对应对象时检查区域、规划，仍空则回到点选。 | UX-C02。Labcosm 框选只收人员，用于摘要与比较。J08 框住两人后，单人动作应要求指定一人。 |
| `RimWorld.Selector.HandleMapClicks` 181–267 | `SelectorOnGUI` 第 161 行调用。已有选中人员时，右键把选中人员和当前地图点击位置交给菜单生成器。原作另有自动采用选项、多人移动的分支。 | UX-C02、C03、C05。右键命中设备保持已选人员，菜单显示双方，用户明确选择动作。普通右键和工具取消各自消费一次输入。 |
| `RimWorld.FloatMenuMakerMap.GetOptions` 27–71 | 上述右键入口第 204 行调用。用选中人员、点击位置、当前地图构造上下文后才查询提供器。位置越界、无人或人员均不符合条件时返回空列表。单选不符合条件可显示原因，多选过滤不符合条件的人员。 | UX-C02、C05。Inspector 发起动作须显式指定所需人员，地图菜单保留已选人员。两入口对完整意图使用同一提供器。 |
| `RimWorld.Targeter.TargeterUpdate` 283–307 | `MapInterface.MapInterfaceUpdate` 112–119 在绘制当前地图时调用。读取鼠标下目标供源或回调高亮，默认高亮要求目标有效。该方法还支持单独的更新回调。 | UX-C06。Labcosm 的悬停和候选预览只读。工作提交须来自明确的确认事件。 |
| `RimWorld.Targeter.ProcessInputEvents` 189–259 | `MapInterface.HandleMapClicks` 94–101 把输入送给目标工具。工具先检查当前来源，再取点击位置的新目标。来源验证失败即消费点击。自定义目标验证失败会跳过执行并保留工具。未提供自定义验证时只检查目标身份有效。右键或取消键停止工具并消费事件。 | UX-C03、C05、C06。无效目标给出原因，取消消耗该次输入，不能顺势打开普通菜单。目标身份仍有效也须检查 Core 当前准入。 |
| `RimWorld.FloatMenuOptionProvider_WorkGivers.GetWorkGiverOption` 100–216 | `GetWorkGiversOptionsFor` 第 81 行调用。无对应工作且无失败理由时可省略选项。有工作但不可达时生成无路径理由。可执行分支在第 178 行用所选人员、具体工作和点击格提交。 | UX-C05。缺少参数显示缺项，参数齐全后显示真实准入结果。对同一人员和目标，Inspector 与右键应给出相同动作和阻塞理由。 |
| `Verse.AI.Pawn_JobTracker.TryTakeOrderedJobPrioritizedWork` 877–889、`TryTakeOrderedJob` 891–961 | 上述工作菜单回调进入前一方法，第 879 行交给后者。新工作入队前在第 924、943 或 953 行尝试预约，失败时清理该工作的预约并返回失败。相同当前工作可提前成功。可打断分支还可能在预约前清除原队列。 | UX-C05。采用提交时检查当前状态的原则。Labcosm 的准入、即时效果和后续完成由 Core 决定。UX2 不引入原作的工作队列、预约和中断副作用。 |

## J02 与 J08 的核验边界

- 打开菜单后让目标设备变忙。确认时应使用菜单里那个人、那台设备和当前过程身份。若被拒绝，呈现当前原因，保留实际世界结果。
- 在世界 A 预览动作，切换到世界 B，即使两者有相同的对象编号也应丢弃旧草稿。这个会话约束来自 Labcosm 的合同。右键取消、失焦释放也应产生零次提交。
- 用户暂停时仍可确认动作。即时受理结果照实显示，耗时部分等待 tick。UX-C07 的时间语义须在 Labcosm 的 Core 与双端界面核验。

本次只做静态审计。上述调用关系与拒绝分支可直接从方法体确认。鼠标命中的像素阈值、平台焦点事件送达顺序以及特定游戏帧中竞争预约的实际时序均未实测。J02 的样品流程和 J08 的取消、陈旧提交、暂停行为由 Labcosm 自身的原生端和 Web 端验证。
