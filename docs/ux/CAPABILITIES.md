# UX0 能力与状态所有权

| 用户动作 | 必需的操作者与目标 | 立即变化 / 随时间变化 | 只读判断、撤回和状态所有者 |
| --- | --- | --- | --- |
| 选择、定位、开始/取消目标模式 | 选择一个有效的世界对象，生成草稿时显示实际 actor | 只变客户端焦点、相机和草稿；换代清空 | 同一 Session generation + ObjectRef。Esc 一次取消最上层。多选首轮只读 |
| 前往操作位 | worker + 指定可走地格 | 准入时产生 JobId，步进后位置改变 | World::check_action(MoveWorker)，WorkerControl::Stop 按 job 停止。位置与路径归 WorkerState |
| 拾取、放置 | worker + 指定 sample 与 slot | 先占用人和物料，实际工作结束才转移唯一位置 | PickupSample / PlaceSample 共用 Core 校验；旧样本 ID、满托盘、错误位置要展示原因。已完成的拾取不因停工还原 |
| 装载与选装 | worker + 样本 + station；有版本的设备还要 version 与明确样本列表 | 作业期间预约，装载提交时物料进入设备并取得 process 身份 | 单动作检查或选择接口自身的版本校验，提交时再查。Job 与物料、设备过程归 Core |
| 启动设备 / 批处理 | 具身入口明确 worker、station 与 process；历史硬件另有设备启动接口 | 现有过程由 Loaded 进入 Running；按拍推进，受供给、监督与占用约束 | StartRun / StartProcess / StartBatchRun 的现有准入。启动后不显示无依据的撤销 |
| 取回 | worker + sample + station + 原 process | 作业耗时后位置转为随身 | TakeFromRun 在提交时核对身份，拒绝热态/运行中；不猜首份输出 |
| 维修 | worker、station、当前故障代次 | 预约并可能消耗备件，完工改变服务状态 | Maintain 检查授权、位置、代次。停止按 JobId，已用物料不回滚 |
| 停止/休息去向 | 具身人员与其正在执行的 JobId / 明确休息地点 | 合法停止即时或延至安全点。指定地点影响后续休息选择 | WorkerControl 路径复核作业归属，旧 ID 无效。停止不是宿主强行取消 |
| 培训/考核、消杀、定量台操作 | 按各 Core 变体明确导师/学员/考官、房间、台面或物料份额 | 接受后有作业寿命，结果只在各自的物理提交边界生效 | 按现有 check_action / worker port。设备、人员技能、洁净度、份额与读数由原模块持有 |
| 创建工作/订单、取消/调整派工 | Workflow 能力与实际 station、SOP、TaskId、policy；某些创建可指派人员 | 入队、取消或改策略，后续由 Workflow 分派与确认 | 原 Command API 复核。没有 Workflow 时不展示该管理页，有 Workflow 而零项时可创建。工作流内存及游标由 Core snapshot 保存 |
| 故障、断供恢复、补料 | 宿主显式选择 station 或 reagent；无具身 actor | 立即改变供给、故障或库存，维修/暴露影响后续拍 | WorldIntervention，开发专用。确认消息不能恢复实际条件 |
| 编辑布局 | LayoutDocument 草稿与指定地格/设备 | 立即修改草稿，Undo 回退，用户选择新建才产生候选 Session | 现有地图校验、撤销与存储，运行和草稿各有代次与脏标记 |
| 存档/继续/导入 | 命名槽、完整会话、明确来源/控制方式与快照 | 捕获时点后写入，持久成功才标记这个版本已保存；失败/迟到不能替换当前运行 | 原 V8 快照只含世界。UX3 外层封套补场景来源、控制方式/脚本及所需 UI 恢复字段。加载候选完整验证、一次交换，默认暂停 |

## 架构影响与缺口

| 唯一所有者 | 允许的读写与复用 | 反例 / 验证 |
| --- | --- | --- |
| Core World 和原物理模块 | 只读 WorldView、check_action、WorkerObservation；提交经原 Command/WorkerControl，宿主隔离。无复合行动或新世界执行规则 | 菜单显示后目标改变，提交必须正常拒绝 |
| SessionHost / SessionUiState | 唯一活动世界、generation、控制 recipe、暂停意图；选择草稿按 generation 失效 | 两个世界复用 W1 ID 也不能复用操作员草稿 |
| InputRouter / Camera | 单一输入消费者，画布相机持有绝对中心、缩放；控件只绘制与请求命令 | 同一 Escape 不能同时关菜单和清选择 |
| Inspect / Management / Alerts | 只读既有人员、工位、样本、槽位、房间、服务与事件投影；首个图层使用已有房间洁净度与阈值 | 目前没有预批准的新增 Core 投影字段。缺口若出现，先记录字段、用途、读者与只读边界供审查 |
| SaveGame / LayoutDocument | 两类持久文档分别校验与标记，Core 快照整体复用 | 保存草稿不清除运行脏标记，保存 t100 后继续到 t120 仍有新进展 |

本阶段无新生产持久字段。后续沿用 Rust 文件 600 行、函数 100 行门禁；新增客户端字段在对应卡登记所有者。
