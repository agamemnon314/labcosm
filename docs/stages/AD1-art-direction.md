# AD1 · 不看文字能否跟住一份样品

2026-12-12 · 概念制作与离线审片，候选待独立评审。基线 8a747497096fa4bc979ec8294534dc85b7eaaf9b。只提出一个问题：从人手到设备再到人手，在不同美术方向和尺度下能否读出同一关系？五项交付属于这一张研究卡。不接入运行客户端，不更改已冻结的 UX 合同、检查、STATE 或快照。

## 参考与边界

本地 1.7.5028 rev893 的 ILSpy 方法，完整 SHA-256、调用点、失败分支与决策见 [AD1 锁](../../research/rimworld-1.7.5028.lock.json) 的 claims 和文件表。仅做静态界面结构取证，不推断游戏 tick 行为，无待判定的游戏时序问题，未做 RimWorld 运行实验。

|方法与行|文件 SHA-256 前 12 位|提取的结构与差异|
|---|---|---|
|Verse.AI.JobDriver_HaulToCell.GetReport 27–54|a851da2f9bd8|报告可以回退到目标，手上的图只能来自持有事实|
|Verse.PawnRenderNodeWorker_Carried.PostDraw 33–45，CanDrawNow 8–19|7ca7ac957b74|头像独立，携带物另绘。Humanlike 的 PawnRenderTreeDef 无父定义，检查了服装与携带节点。这里采用手部锚点与唯一归属|
|RimWorld.Designator_Place.SelectedUpdate 134–163|c3c1a6b90272|把占地、交互格与阻断反馈分开，布局编辑只产生草稿|
|RimWorld.ColonistBarColonistDrawer.HandleClicks 207–219|dbec19073abe|选人和定位分开，检查面板不自行缩放|
|Verse.Graphic_Linked.LinkedDrawMatFrom 49–64|d214cb28bd03|从邻域求边界，整厂按本项目八邻补墙，保留门洞|

## 事先的逐拍预期与反例

按 S16，48 手持，下一拍装载结束。49、50 机内余 2、1，51 输出，52 取回。任一拍出现两份 S1 即失败。更衣余 4、3、2 时移动标志不能盖掉更衣。S17 在 5 拍比较三条与四条命令，预计待启动与运行；8 拍应完成留舱。留舱不能画到输出台。整厂从 five_suite_lab 去掉 5、20 和未映射区，期望 58 × 50、26 台设备、83 件陈设。全厂同值不得强画梯度。

## Architecture Impact

|状态|唯一写入者和边界|预算|
|---|---|---|
|物理与存档|现有 sim-core；仅读 sim-cli 导出，未新增字段|Rust 零改动|
|离线证据|sample.cjs 生成 data.js，浏览器只消费；不写会话|每文件 ≤600 行，每函数 ≤100 行|
|审片页|studio.js 控制本地页签、帧和视口，motion.js 仅出图；无命令发送、无持久化|同上|

[审片入口](../art-direction/index.html) · [制作手册与复核](../art-direction/README.md)。交付停在概念评审，候选文件以 SHA-256 清单绑定。独立验收人仍须固定候选提交与证据，概念图不能替代日后客户端的原生和 WebGL2 GUI 验收。
