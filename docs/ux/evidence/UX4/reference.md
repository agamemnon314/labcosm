# UX4 对象详情、管理表格与房间图层

RimWorld 在对象详情中读取当前所选对象，在表格中用具体对象响应点击，在地图上从命中格查找房间。这三条路径分别回答“正在看谁”“点了哪一行”“该格的数据来自哪里”。Labcosm 的 J07 需要让同一对象经过搜索、排序、定位后仍能回到自己的 Inspector，同时让房间读数显示其来源和阈值。

## 对象详情

| 本机方法及行段 | 直接观察 | UX-C02、C09 的取舍 |
| --- | --- | --- |
| `RimWorld.MainTabWindow_Inspect.DoPaneContents` 162–172、`RimWorld.InspectPaneFiller.DrawInspectStringFor` 179–212 | `InspectPaneUtility.InspectPaneOnGUI` 第 257–261 行先检查可见条件。普通详情要求单选，储物组有单独分支。详情读取传入对象的描述，有低优先级描述时追加。读取异常进入诊断处理。 | 单选的首屏显示该人员、设备、样品、储位或房间的事实和主要阻塞。多人选择显示比较摘要。缺失信息、数值零和不适用分别呈现。 |
| `RimWorld.InspectPaneUtility.UpdateTabs` 183–215 | `MainTabWindow_Inspect.WindowUpdate` 第 346 行更新页签。只更新当前可见且类型匹配的已开页签，找不到匹配项便关闭。对象可提供的页签由 `MainTabWindow_Inspect.CurTabs` 96–121 决定。 | 对象详情按实际能力展开。工作入口依当前会话是否具备 Workflow 能力，已具备时即使没有任务也应能创建第一项。后一项是 Labcosm 自己的约束。 |

## 表格中的对象身份

| 本机方法及行段 | 直接观察 | UX-C02、C04、C09 的取舍 |
| --- | --- | --- |
| `RimWorld.MainTabWindow_Quests.SortQuestsByTab` 288–311、`DoRow` 313–402 | `DoQuestsList` 第 222 行建立待显示列表。状态谓词和名称搜索均通过的对象进入列表，然后按当前页签所需的时间字段排序。第 258–261 行为空结果画提示。每一行按任务对象判断高亮，点击直接把该对象交给 `Select`。 | 管理窗口用搜索和状态筛选生成行，操作携带类型化 ID。已有选择被筛除时，不能改成结果第一行，清空搜索也不能创建新选择。 |
| `RimWorld.PawnTable.RecachePawns` 270–287、`PawnTableOnGUI` 131–215 | 重建人员列表先按名称排序，有活动排序列时用该列比较器稳定排序，最后应用主要排序函数。绘制时将对应人员传给单元格处理器，选中行查询同一对象。视区外跳过单元格绘制，其他循环仍遍历列表。 | 同名人员需以稳定身份区分。排序后原选人员、详情和地图轮廓应一致。大场景耗时需用 Labcosm 实测，不能从裁剪行直接推断整表开销。 |
| `RimWorld.PawnColumnWorker_Label.DoCell` 27–87 | `PawnTableOnGUI` 第 179 行传入具体人员。第 36 行以该对象查询选择，第 73–78 行在点击后把同一对象交给定位并选择。 | Labcosm 明确区分“选择”和“选择并定位”。普通选择、打开窗口、排序均应保持相机位置。世界更换时使旧行身份失效。 |

## 房间图层

| 本机方法及行段 | 直接观察 | UX-C11 的取舍 |
| --- | --- | --- |
| `Verse.EnvironmentStatsDrawer.ShouldShowRoomStats` 65–85、`DrawRoomOverlays` 181–195 | 鼠标格须位于当前地图范围内、未被迷雾遮挡，并能解析出有角色的房间。禁用房间显示或条件不符时不画该房间边界。`MapInterface.MapInterfaceUpdate` 第 119–120 行分别调度选中轮廓和房间覆盖。`ShouldShowWindowNow` 52–63 还检查输入遮挡。 | Labcosm 展示启用图层后各房间的洁净度。用实际房间格子确定覆盖区域，保留对象选择、轮廓及正常输入。无房间的格子显示无房间数据。 |
| `Verse.EnvironmentStatsDrawer.DoRoomInfo` 197–251 | `FillWindow` 第 164 行传入鼠标下的房间。详情读取当前房间的具体统计量，再由统计定义给出格式和分级。隐藏统计通常不画，缺少分级描述时标签留空。 | 以真实读模型提供的单位和最低阈值绘图，用户能看到“这个房间现在是多少，要求是多少”。原作的房间角色、分级和模糊遮蔽条件无需引入。 |

Labcosm 的 `RoomView` 已提供房间 ID、格子集合、当前洁净度及最低洁净度，单位为千分比。Core 的房间不变量限制两项在 0–1000，已有流程判断以当前值严格低于最低值为条件，并限定处理工位。图层可以解释一个数值是否低于该房间阈值，实际动作仍由 Core 判断。J07 的边界例为同一房间 699‰、700‰ 对照最低 700‰，以及一个不属于房间的格子。等于阈值时显示达标，无房间数据不能画成 0‰。[房间投影](../../../../crates/sim-core/src/environment/mod.rs) · [范围约束](../../../../crates/sim-core/src/world/invariants/structure.rs) · [既有阈值判断](../../../../crates/sim-core/src/world/env_exec.rs)

## 来源与验证范围

本机 `rw_harness.py show-method --kind decompiled` 读取 RimWorld 1.7.5028 rev893 的 ilspycmd 9.1.0.7988 反编译结果。程序集 SHA-256 为 `2c7329071431f108378cc1d2c2b0d2a3dcebd5d3053d7bd4f60684fd00966919`。UX4 以 `lock-stage` 登记下列文件，并以 `add-claim` 登记 11 条方法证据。[研究锁](../../../../research/rimworld-1.7.5028.lock.json)

| 本机反编译文件 | SHA-256 |
| --- | --- |
| `RimWorld/MainTabWindow_Inspect.cs` | `f59a26a82778f990b0eb69dcd3cf93ae97bdc96f740f6fe84047da9fadbc9b26` |
| `RimWorld/InspectPaneFiller.cs` | `ece3a2ea2aeba2b56570954cb459eb317a740a4e7deae7f7af17623a34fa8b50` |
| `RimWorld/InspectPaneUtility.cs` | `d2a018314e2ad0a9bc569f7acb60c903422ae0b3b478ed4f399fe0b5cbd3394c` |
| `RimWorld/MainTabWindow_Quests.cs` | `0a609a848d8abca2add931fc17ef72c561e0bbe69ed63a285b2d20d4f97c483a` |
| `RimWorld/MainTabWindow_PawnTable.cs` | `80de03407a66f1c449ba7370602553842854bf6594f7788a3ce662025fd38cf2` |
| `RimWorld/PawnTable.cs` | `567e9518f62528a7862c3069d665620b7a820c64e444de84aced2c3d3866ccab` |
| `RimWorld/PawnColumnWorker_Label.cs` | `e0e784f1efb606a9382412438d713456a95ab1b517b9c37e0db6b00e7c6df324` |
| `RimWorld/MapInterface.cs` | `f96a0098b60ab744db34034ee1ca481021f5d8437c0fc5f2021b2ce79976b75c` |
| `Verse/EnvironmentStatsDrawer.cs` | `a15b8a8484ed6fb4e05a31ecf1308b5eb68cde77eb586268c56d30933fcd1948` |

本次核实的是静态调用、身份传递和可见性分支。未运行参考游戏。Labcosm 的可读性、选择轮廓和命中的实际叠加效果、同号跨会话失效、列表规模表现仍须用原生端与 Web 端的 J07/J08 验证。
