# UX6 布局预览、输入归属与开发工具

RimWorld 把“指针处能否放置”用在幽灵预览和最终点击两个地方，取消时由活动工具收走这次输入。它的建造确认会修改运行地图。Labcosm 的操作对象是布局草稿，整次编辑通过校验后才改变草稿并增加一条撤销记录。运行会话的替换是用户另行确认的操作。

## 放置和拖拽

| 核读的方法与行段 | 直接确认的行为及失败路径 | Labcosm 的取舍 |
| --- | --- | --- |
| `RimWorld.Designator_Place.SelectedUpdate` 134–163、`RimWorld.Designator_Build.CanDesignateCell` 446–453 | `DesignatorManager.DesignatorManagerUpdate` 第 147 行更新选中工具。越出地图或指针位于建筑信息区会跳过幽灵。普通建筑预览拿实际定义、格子和旋转调用放置校验并据此着色。地形走独立预览分支，墙挂物预览还可调整工具方向。 | UX-C06、C12。悬停只改变预览，拒绝位置显示具体理由。编辑朝向可以变，草稿内容、撤销栈和世界均应保持。 |
| `Verse.DesignatorManager.ProcessInputEvents` 87–130、`Deselect` 63–71 | 无拖绘样式时，左键按下即检查当前格，通过后执行，失败则显示拒绝原因。拖绘样式先捕获拖拽，再于左键释放时提交候选格。右键或取消键结束工具及拖拽，并消费该事件。切工具的 `Select` 40–61 先退出旧工具。 | UX-C03、C06。点击、编辑拖拽和平移各有确定的拥有者。取消后到达的释放不能提交旧动作，也不能打开地图右键菜单。 |
| `Verse.DesignationDragger.TryAddDragCell` 253–264、`Verse.Designator.DesignateMultiCell` 261–286 | 预览收集允许的格子，有拒绝理由时记录。确认多格时再次逐格检查，允许格可各自提交，最后汇总是否曾成功。混合有效和无效的输入可能部分生效。 | UX-C12。一次移动设备涉及占地和交互位，必须先验证完整候选。失败保留原文档，成功后一次撤销即可恢复全部位置。 |
| `RimWorld.Designator_Build.DesignateSingleCell` 455–546 | 原作的一般建造路径能写入运行地图的蓝图，开发模式或零建造工时还有直接写地形或生成对象的分支。 | UX-C01、C08、C12。Labcosm 编辑只写文档。“用此布局新建世界”需要验证候选并经过旧会话的未保存进展处理。草稿保存成功只能清除该文档的未保存标记。 |

## 输入和开发工具

| 核读的方法与行段 | 直接确认的行为及失败路径 | Labcosm 的取舍 |
| --- | --- | --- |
| `RimWorld.UIRoot_Play.UIRootOnGUI` 24–58、`RimWorld.MapInterface.HandleMapClicks` 94–101 | 运行界面第 43 行处理窗口栈，第 47 行进入这次地图点击分发，然后才处理所选工具的附加输入、开发工具和低优先级快捷键。地图分发要求存在当前地图且正在绘制，先交设计工具，再交目标工具。 | UX-C03。模态、编辑工具和相机共享显式的事件归属。弹层覆盖地图、失焦或切回运行时，应撤销捕获。源码调用顺序本身不足以证明 Native/Web 焦点事件一致。 |
| `Verse.DebugWindowsOpener.DevToolStarterOnGUI` 22–66、`ToggleDebugActionsMenu` 133–144 | `Verse.UIRoot.UIRootOnGUI` 第 50 行调用启动器。工具栏以及日志、动作、检查器等快捷键位于开发偏好开关内。已处理的快捷键消费事件，部分还要求正在游戏。动作菜单复用当前窗口栈中的调试窗口。 | UX-C12。开发模式使用持续可见的标记，普通模式的快捷键也应受开关约束。研究命令只操作当前会话，普通维修等动作继续由 Inspector 提供。 |
| `LudeonTK.DebugActionNode.Enter` 265–306、`LudeonTK.DebugTool.DebugToolOnGUI` 57–79 | 普通叶节点可立即执行。地图工具叶节点把带名称的工具设为当前工具。该工具在指针附近绘制名称，左键执行，右键清除当前工具，鼠标按下事件会被消费。当前工具自身的此方法没有开发偏好检查。 | UX-C03、C12。退出开发模式时还要清除待执行工具和捕获。仅隐藏工具栏不能证明先前激活的回调已清除。 |

## 本地边界与 J06 反例

既有布局编辑器的 `replace` 先比较文档，再生成验证过的预览，最后才替换草稿并保存旧版本供撤销。`layout::preview` 对候选布局构造临时世界并读取视图。该预览的生命周期独立于应用的 `replace_session`，后者才安装运行会话并推进会话代次。[草稿与撤销](../../../../crates/sim-app/src/app/maps/mod.rs) · [布局校验](../../../../crates/sim-app/src/app/maps/layout.rs) · [会话替换](../../../../crates/sim-app/src/app/mod.rs)

- 拖动设备经过合法格再到非法格，取消或释放于非法目标。草稿、撤销记录和运行世界都应保持原样，界面显示对应拒绝原因。
- 在有效目标确认一次，再发重复释放。草稿应只增加一次编辑，撤销一次同时恢复占地与交互位。无中键设备可用显式平移工具，平移一次不产生草稿修改。
- 世界和布局均有未保存修改时，布局保存完成只确认布局。若用布局新建世界时取消或旧世界保存失败，应仍能读到原世界与刚编辑的草稿。
- 开发工具已选好地图目标时关闭开发模式，再点击地图。旧开发动作应执行零次，当前世界的普通选择仍可用。

## 证据指纹

使用 `rw_harness.py show-method --kind decompiled` 核读本机 RimWorld 1.7.5028 rev893，ilspycmd 版本为 9.1.0.7988。`Assembly-CSharp.dll` 的 SHA-256 为 `2c7329071431f108378cc1d2c2b0d2a3dcebd5d3053d7bd4f60684fd00966919`。以下文件通过 `lock-stage` 登记，9 条方法证据经 `add-claim` 锁定。[研究锁](../../../../research/rimworld-1.7.5028.lock.json)

| 本机反编译文件 | SHA-256 |
| --- | --- |
| `LudeonTK/DebugActionNode.cs` | `a439806d56d98cb90b235c673d8f5b6c35924f3a9995959c32bb582c0edfe3cc` |
| `LudeonTK/DebugTool.cs` | `435e6982e2eced1535a78ee171274c97db6e4933dff95655021fa48932a9dbcf` |
| `LudeonTK/DebugTools.cs` | `76bf77d82b040658550e7f23a73177334c17df0da3b62377c9e059ae186eeaf2` |
| `RimWorld/Designator_Build.cs` | `7e2b47ca141872697b6439be6616ecb229c733e23e733325864ea58c649e7b0d` |
| `RimWorld/Designator_Place.cs` | `c3c1a6b90272fc7b2167b417f79b1725d30de26792c123d5dbaae44ecbbec649` |
| `RimWorld/MapInterface.cs` | `f96a0098b60ab744db34034ee1ca481021f5d8437c0fc5f2021b2ce79976b75c` |
| `RimWorld/UIRoot_Play.cs` | `da94564aa70192e6a527b8cc4d7d0d7024cb975a67972dbb7c1033ff67d8ac7a` |
| `Verse/DebugWindowsOpener.cs` | `a0b9d7c1473c83ae80d198f911bf44c03a9ca818d0a621b0032077e58fb52a38` |
| `Verse/DesignationDragger.cs` | `203b01a0236a1166924a8dd9c31f4fdecb07abd3e93316fa95dea68153836e43` |
| `Verse/Designator.cs` | `a0a93024666ff4d0b501eefc6e52f5ddbb423719b7e715cab4166dec8e8b2fb7` |
| `Verse/DesignatorManager.cs` | `4aed8dea6c7de6ff94cf3deebd23d016aa3c4a88be627397d5634748e8f195fd` |
| `Verse/UIRoot.cs` | `83d0714ea835c2e6197b54b47705b58976c94274d03417f53c01adc352902df3` |

本次核对的是实际输入分支、候选校验和写入目的地，均可从静态调用确定。未运行参考游戏。窗口外释放、缩放下的命中范围、关闭开发模式后的输入清理，以及布局与世界分别冷启动读取，均需用 Labcosm 的两端 J06/J08 验证。
