# UX0 方法级参考证据

本次在本机 RimWorld 1.7.5028 rev893 的仓库外 ILSpy 输出中逐一核对方法和调用路径。下表的 SHA-256 指向整个反编译文件，行号限定审计片段。方法、调用者、失败分支和设计选择均以 UX0 项写入 research/rimworld-1.7.5028.lock.json。

| 旅程问题 | 本地文件、方法与 SHA-256 | 静态观察 | Labcosm 决策及反例 |
| --- | --- | --- | --- |
| 怎样保留选中的操作员？ | RimWorld/Selector.cs L181–267，RimWorld.Selector.HandleMapClicks，`38487bfbf160d558953dc716eed6459cd37190b5d6b3552c034255392209fcf7` | 左键释放区分点选和拖选，右键把当前人员与命中位置传给上下文路径。 | UX-C02，J02/J08。选陈澄后右键设备仍保留陈澄；多选首轮只读，不执行默认行动。 |
| 怎样构造与目标相关的命令？ | RimWorld/FloatMenuMakerMap.cs L27–71，RimWorld.FloatMenuMakerMap.GetOptions，`6690f62e103994487a7ae4b6d7378a7bcd85a111d62f457a65ce1d57aebe12c8` | 选择、落点及当前地图共同构成上下文，越界位置不生成选项。 | UX-C05，J02。在设备菜单打开后改变目标状态，提交须再次校验并解释拒绝，不能替换人或设备。 |
| 一个 Esc 应关闭几层？ | Verse/WindowStack.cs L260–270，Verse.WindowStack.Notify_PressedCancel，`05c78872a4e9f10e43a05221b0fd2933bdaf1659f378ad71f0ae6839beaf2514` | 倒序寻找可接收事件的窗口，通知第一个符合条件的窗口后停止。 | UX-C03，J08。两层窗口加一个已选对象时，第一次 Esc 只关顶层。文字组合、滚轮与失焦仍分别验证。 |
| 目标取消会不会误开菜单？ | RimWorld/Targeter.cs L189–259，RimWorld.Targeter.ProcessInputEvents，`f0cf1772c980adc5cf1585bda18296b3ea0a60b763b3ceedc9546fa732e502c6` | 取消键或右键结束目标模式并消费输入；拒绝的目标也消费该次输入。 | UX-C06，J02/J08。右键取消后既不派发命令，也不开另一个菜单。 |
| 故障何时出现与消失？ | RimWorld/AlertsReadout.cs L253–276，RimWorld.AlertsReadout.CheckAddOrRemoveAlert，`33952e6278899ab51b33fbbf93bb38ba889495112fcb6c261026048c6fd860d6` | 重新检查状态，首次激活才添加并通知，条件消失时移除。 | UX-C10，J05。确认故障后继续几拍仍显示同一次故障，实际维修结束才撤除；再次发生另计轮次。 |
| 加载失败时谁保有旧运行？ | Verse/GameDataSaveLoader.cs L153–166，Verse.GameDataSaveLoader.LoadGame，`77c7fbff97ebb99128431e6bb920a605105b6c646ab2b8f7fc3663063a0fea65` | 字符串重载先排入预载流程，并在新读取完成前处置旧游戏。 | UX-C01/C08，J03/J04。实验室需要保住进行中的会话：候选损坏、取消或迟到时，保留当前运行及两类脏状态。 |

本阶段没有运行参考游戏，没有用同类游戏的公开演示推定方法级实现；六条判断都能从上述明确分支得到。Labcosm 的点击证据单列在 BASELINE.md。没有引入参考游戏代码、资源或 XML。上述路径均不依赖 Def 继承。

复核命令为 python scripts/research/rw_harness.py show-method --help 与 python scripts/research/verify-rimworld-1.7-local.py。Windows 本地目录使用项目研究脚本记录的路径，追踪文件只保存声明与指纹。
