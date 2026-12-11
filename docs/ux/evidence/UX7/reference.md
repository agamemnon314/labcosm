# UX7 普通入口、选择与定位

同一个动作可以从按钮或快捷键发起。用户意图相同的入口应经过相同的检查并得到相同结果。选择和定位则有不同的可观察效果。选择会改变当前对象，明确要求定位时才应移动相机。RimWorld 的按钮、页签和对象定位路径为这两个边界提供了方法级依据。

## 核读结果

| 本机方法与行段 | 调用、拒绝与可观察效果 | UX7 验收反例 |
| --- | --- | --- |
| `RimWorld.MainButtonsRoot.MainButtonsOnGUI` 36–52、`RimWorld.MainButtonWorker.DoButton` 65–110、`InterfaceTryActivate` 50–63 | 主栏匹配到可用按钮的快捷键时消费事件，调用该按钮的激活入口后停止扫描。鼠标点击从第 90 行进入同一个方法。禁用按钮拦住点击，激活入口也可因教程或必须完成的地图选择拒绝打开页签。 | UX-C03、C05。相同动作从可见入口与快捷键触发，应进入同一意图和准入判断。载入或编辑模态已消费的按键不能再触发世界动作。 |
| `RimWorld.MainButtonWorker_ToggleTab.Activate` 7–10、`RimWorld.MainTabsRoot.SetCurrentTab` 37–43、`ToggleTab` 45–83 | 页签按钮把动作交给同一主窗口管理器。切换时先移除旧窗口再加入目标窗口。直接重复切换同一窗口会关闭它。要求打开指定窗则先比较当前页，相同时原样返回。 | UX-C03、C09。从告警再次进入当前对象的 Inspector，详情应保持打开。从人员管理切换到设备管理，不能叠出两个并行的主要管理窗口。 |
| `RimWorld.Selector.SelectorOnGUI` 159–171、`SelectInternal` 299–394 | 地图输入进入同一选择器。没有主窗口且选中地图对象时，第 169 行通过页签管理器打开 Inspector。选择器拒绝空、已销毁和不支持的对象，避免重复加入。第 379–385 行只在地图改变的分支显式移动地图相机。 | UX-C02、C04。普通同一世界内的点击或列表改选不会移动相机。排序不改对象。更换会话后旧选择或命令草稿不能命中新世界同号对象。 |
| `Verse.CameraJumper.TryJumpAndSelect` 16–23、`TrySelectInternal` 44–67 | “定位并选择”在目标有效时先定位再选择。实体选择路径拒绝未生成或不可选对象，在可选时最终交给普通 `Find.Selector.Select`。原作切换世界视图或地图时还会重居中。人员行第 75 行、告警第 195 行、历史行第 289 行都使用共同定位入口。 | UX-C02、C04、C10。普通选择与显式定位共用对象身份。对历史项要求定位时先验证当前会话和目标可定位性。目标失效时应保持相机并保留历史文字。 |

## Labcosm 退役核对基线

在本地提交 `dc68b7a5a4a4`，Native 的 `eframe::run_native` 和 Web 的 `WebHandle::start` 都构造 `PdLabApp`，`PdLabApp::update` 负责页面分发。这证明了两端的应用宿主一致。该提交仍有以下能复现的退役核对点，最终候选须重新检索。

- `hud/mod.rs` 仍公开旧入口 `render_rimworld_hud`。在该提交的 `crates/sim-app` 内，检索 `render_rimworld_hud(` 仅有定义命中。与此同时 `shell_devtools.rs` 仍实际调用任务、排班、物料等抽屉。可删的未调用界面与仍有调用者的研究能力应逐个核对。
- `hud/top_bar.rs` 产生 `QuickSaveSnapshot` 和 `QuickLoadSnapshot`，`shell_world.rs` 将这两个动作分发给现有快捷保存和槽列表。旧名字本身无法证明还有第二份快照存储。退役时须同查动作产生处、分发处和实际持久服务。
- `app/selection.rs` 的对象类型支持人员、设备、样品等，`tween.rs` 另有只容纳人员与设备的同名枚举，经 `portrait` 和转换实现相接。图像用的投影类型不是第二个状态写入者。退役核对要追踪谁实际持有选择，以及每条点击、定位、草稿提交路径最终写入哪里。

以下命令针对固定基线，可复现上述结果。

```text
git grep -n 'render_rimworld_hud(' dc68b7a5a4a4 -- crates/sim-app
git grep -n -E 'QuickSaveSnapshot|QuickLoadSnapshot|enum SelectedTarget' dc68b7a5a4a4 -- crates/sim-app/src
git grep -n -E 'render_(tasks|materials|schedule|logs)_drawer' dc68b7a5a4a4 -- crates/sim-app/src/app/shell_devtools.rs
```

## 来源与验证范围

本机 `rw_harness.py show-method --kind decompiled` 核读 RimWorld 1.7.5028 rev893，ilspycmd 9.1.0.7988。`Assembly-CSharp.dll` 的 SHA-256 为 `2c7329071431f108378cc1d2c2b0d2a3dcebd5d3053d7bd4f60684fd00966919`。UX7 通过 `lock-stage` 登记文件，通过 `add-claim` 锁定 7 条方法证据。[研究锁](../../../../research/rimworld-1.7.5028.lock.json)

| 本机反编译文件 | SHA-256 |
| --- | --- |
| `RimWorld/Alert.cs` | `4ddcddb76329cb7aac0f06f54355002dfac48cdc7dd8c1bcd33da1595af286bf` |
| `RimWorld/MainButtonWorker.cs` | `14ab766224fe001dc683f658580b5802346322b1f1acad7304ebec19a86ab3cd` |
| `RimWorld/MainButtonWorker_ToggleTab.cs` | `3dd02421e9f39ef7eb5f8deda67919a9b6608e187763d60c5bc1edd88caf772b` |
| `RimWorld/MainButtonsRoot.cs` | `1edcf3c661d6892dbde96738e4b721ee432c25095ee5dc6232c0b43060d4e897` |
| `RimWorld/MainTabWindow_History.cs` | `a5bbc53837f1505d44f1230929786ca1b1785539bb110e3ff68d31ff7a67c5ec` |
| `RimWorld/MainTabsRoot.cs` | `d8995a7175c022b7fa1e45682e22b04f70204fbcdbc7823259bb3d30798d5b2c` |
| `RimWorld/PawnColumnWorker_Label.cs` | `e0e784f1efb606a9382412438d713456a95ab1b517b9c37e0db6b00e7c6df324` |
| `RimWorld/Selector.cs` | `38487bfbf160d558953dc716eed6459cd37190b5d6b3552c034255392209fcf7` |
| `Verse/CameraJumper.cs` | `efad188746240dc51660a3ac0b7230f8742e5dee1dd3d417cd46b9b9bdd0c12f` |

共用调用路径和拒绝分支可由静态源码确认，本次没有启动参考游戏。UX7 的旧入口是否清除，须在最终 Labcosm 候选上结合迁移账本、调用路径和仓库检索核实。两端 J01–J08 的实际交互、不同缩放下的命中、可读性和大场景表现仍须单独验收。
