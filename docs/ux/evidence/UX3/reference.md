# UX3 保存失败与会话还原

RimWorld 把写出完整文件、替换现有槽、还原对象引用分成了不同步骤。三个步骤都可能失败。UX3 需要分别回答旧槽能否继续读取、当前会话是否保留、界面何时可以显示保存成功。

## 保存与覆盖

| 方法与行段 | 直接观察到的调用与失败路径 | Labcosm 的决定 |
| --- | --- | --- |
| `RimWorld.Dialog_SaveFileList_Save.DoFileInteraction` 22–32、`Verse.GameDataSaveLoader.SaveGame` 127–143 | 对话框排入保存回调后发出已保存提示，该提示不检查写入结果。回调先写版本头和游戏内容，`SafeSaver.Save` 返回后才更新上次保存的 tick。外层捕获异常并记录。 | UX-C08。以持久适配器对该操作的实际回执更新提示。保存 revision 100 期间推进到 120，成功回执只确认 100。 |
| `Verse.SafeSaver.DoSave` 85–100、`Verse.ScribeSaver.FinalizeSaving` 61–103 | 写入流程依次初始化、序列化和收尾。内部写入错误会阻止收尾，正常路径刷新并关闭写入器与流。抛出异常时，上层尝试删除本次输出并重新抛出。 | UX-C08。先写候选。写满磁盘、关闭失败、配额不足都要保留此前可读槽，并显示失败。 |
| `Verse.SafeSaver.Save` 28–77、`CleanSafeSaverFiles` 79–83、`SafeMove` 121–141 | 首次保存直接写目标。覆盖时先清理旧临时文件、写好新文件，再将原目标移开，最后将新文件移入目标名。第二次移动失败会尝试恢复旧文件，回滚本身也会失败。安装后的旧文件清理同样可能抛错。底层重试的是单次文件移动。 | UX-C08。两次移动之间，槽名可以暂时缺失。原作的回滚不能证明覆盖原子性。Native 须在替换失败后重开同一槽读取旧内容。Web 须以槽数据和索引所在事务成功提交为界。 |

## 版本与对象还原

| 方法与行段 | 直接观察到的调用与失败路径 | Labcosm 的决定 |
| --- | --- | --- |
| `RimWorld.Dialog_SaveFileList_Load.DoFileInteraction` 14–17、`Verse.GameDataSaveLoader.CheckVersionAndLoadGame` 145–151、`Verse.PreLoadUtility.CheckVersionAndLoad` 7–24 | 载入入口先读元信息，再决定直接运行载入回调还是先显示版本提示。预读异常会记日志并清理读取器，之后仍执行后面的不匹配检查。 | UX-C08。槽列表可展示元信息。实际载入须完整解析、核对封套版本、Core 格式、来源与控制方式。坏头部即呈现错误。 |
| `Verse.ScribeMetaHeaderUtility.WriteMetaHeader` 53–74、`LoadGameDataHeader` 76–117、`VersionsMatch` 119–122、`TryCreateDialogsForVersionMismatchWarnings` 124–147 | 写入游戏版本和模组信息。读取端解析版本，使用构建号比较及兼容性判断。模组不符进专用对话框，某些版本不符时允许确认后尝试载入。 | UX-C08。未知封套或控制 recipe 版本应保留旧世界并报告具体原因。Core 快照沿用已有兼容规则。 |
| `Verse.Root_Play.Start` 13–58、`Verse.SavedGameLoaderNow.LoadGameFromSaveFileNow` 8–36 | 进入实际读档前已创建并设置新的全局游戏对象。读不到游戏节点会清理并返回。读档主体抛错时清理并向外抛出。该入口没有恢复旧游戏对象的分支。 | UX-C01、C06、C08。在隔离的候选会话中还原。验证通过且操作仍有效时才替换当前会话。取消后到达的结果不能改变世界、选择或 dirty 状态。 |
| `Verse.Game.LoadGame` 560–653、`Verse.ScribeLoader.FinalizeLoading` 88–115、`Verse.CrossRefHandler.ResolveAllCrossReferences` 30–73 | 先恢复世界和地图。加载器第 103 行解析跨对象引用，第 106 行执行载入后初始化。引用解析先登记可引用对象，再逐个回填。个别回填异常被记录后继续。游戏的当前地图下标失效时也可能回退到首张地图。 | UX-C01、C06、C08。先还原候选 Core，再核对控制方式和必需的对象关系。旧会话中同号人员、设备、过程及 UI 草稿不能参与候选的校验。 |
| `Verse.Game.LoadGame` 638–644 | 当原作的载入后暂停偏好开启时，在完成回调里先推进一个 tick，再设置暂停。 | UX-C07。Labcosm 装入已存 tick 并默认暂停。J03 应在用户继续前对比 tick、材料、进行中的过程与控制方式，避免把额外一次推进当成恢复。 |

## 来源与验证边界

使用 `rw_harness.py show-method --kind decompiled` 核读本机 RimWorld 1.7.5028 rev893，由 ilspycmd 9.1.0.7988 反编译。`Assembly-CSharp.dll` 的 SHA-256 为 `2c7329071431f108378cc1d2c2b0d2a3dcebd5d3053d7bd4f60684fd00966919`。关联方法通过 `lock-stage` 写入，11 条方法证据通过 `add-claim` 锁定。[研究锁](../../../../research/rimworld-1.7.5028.lock.json)

| 反编译目录中的文件 | SHA-256 |
| --- | --- |
| `RimWorld/Dialog_SaveFileList_Save.cs` | `d6e0bb41a9ef319c7da5491f8f737831f0f7c48882d1aa5ada8bb5d7a42a273c` |
| `RimWorld/Dialog_SaveFileList_Load.cs` | `e0ac8cc0c2f85251ccd10be8d32b4cb129f7154a02190ca9df2caef7a4b2d8b3` |
| `Verse/GameDataSaveLoader.cs` | `77c7fbff97ebb99128431e6bb920a605105b6c646ab2b8f7fc3663063a0fea65` |
| `Verse/SafeSaver.cs` | `82bdbf1c63d2adf0f2cbd1f15f6f3b000e67f67f791f1aff653470e5975d1494` |
| `Verse/ScribeSaver.cs` | `498c17d577f1311bd6451c77029eca3f04398cb4e49c35a0f39ff18640f9c709` |
| `Verse/PreLoadUtility.cs` | `67922ffb2e6d7dfeada6eb01896cd625774f9f9e5bc0c73df0c873ca9d030639` |
| `Verse/ScribeMetaHeaderUtility.cs` | `558d2aa35a2efbbdbb79617fb6a06251fbeb9f6777e6f17450ae680bfd41319e` |
| `Verse/Root_Play.cs` | `ae763c2da80fca62b51d92d63f2818648b45cb86adccc4af83a5fb9d6d607d81` |
| `Verse/SavedGameLoaderNow.cs` | `7a92e83eb90b57fda5c0afde7eae39eb2c3502a0014cdaec3b440731c6fb39b6` |
| `Verse/Game.cs` | `f3d3e989388aa80bbf80a787b9de855e3ff636c683b154dade3c0dc923500a5c` |
| `Verse/ScribeLoader.cs` | `d5621892293025b678c2ea0dc07aaa08a8c6a9cf1cfa84236ab3c5e66088c3c8` |
| `Verse/CrossRefHandler.cs` | `e84730befa1f2a93d160ed96418231c7e4898761524c48961550ca857def84ff` |

上述分支和顺序已由静态源码确认。本次没有运行参考游戏，也没有测量故障概率或断电后的落盘保证。UX3 的覆盖中断、浏览器事务失败、载入取消与迟到结果，以及关闭进程或刷新页面后的恢复，需要用 Labcosm 的槽适配器和 J03/J04 直接验证。
