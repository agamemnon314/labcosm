# 已知限制与工程边界 (PD Lab World v0.4)

在保留确定性离散事件内核与 v0.2/v0.3 语义兼容的前提下，v0.4 当前保持如下工程边界与已知限制：

1. **工艺时长与科学模型**
   - 全部实验工序采用场景 JSON 中定义的固定毫秒时长与整份耗材消耗；房间洁净度通过 `work_speed_permille`（如 `1050` / `850`）确定性缩放工效时长，但仍不模拟随机实验成功率、真实流体/生化动力学或气体压差传播。
2. **人员移动与协同**
   - 人物采用四邻接单位格确定性 BFS 移动；允许同格错位绘制，不实现人物碰撞避让或多人同机协同作业；生活设施（餐厅/休息室/卫生间）支持配置的 `facility_capacity` 并发席位。
3. **生活与考勤行为树简化规则**
   - 生理需求（`food` / `rest` / `joy` / `bladder`）采用事件边界精确整数累计器实现可重放分块不变性；摸鱼与生活动作以有限时长 `PersonalActivityKind` 表达，暂不引入人物社交好感度或长期心情崩溃事件链。
4. **局内建造与权限环分离**
   - 原即时修改拓扑/设备/故障注入的 `Architect` 与 `[GOD]` 工具已划归 **God Mode（`AuthorityLevel::DirectorGodMode`）** 导演沙盒权限；开启后立即生效并标记 `god_mode_tainted`，暂不模拟建造工程银币与施工读条（仍在规划范围内）。
5. **取消订单与 AI 轨迹回放细节**
   - `CancelOrder` 命令仍返回明确拒绝（`accepted: false, reason_code: "CANCEL_UNSUPPORTED"`），不中途销毁样品或回滚已消耗物料。
   - 浏览器端 `AgentReplayController` 逐时间步重放 `CommandLogFile` 时仅按策略轨迹推进已接受决策并拦截历史越权动作；如记录本身已显式执行过合法的 `director_god_mode` 动作，仍会按导演模式标记 `god_mode_tainted`。
6. **分支与快照规模**
   - `World::fork()` 采用完整状态深拷贝；更大规模长期优化仍可考虑结构共享（CoW）。
7. **工具链与许可**
   - 当前 Windows 开发机采用便携 GNU 工具链（Rust `1.100.1` `x86_64-pc-windows-gnu`）；仓库根许可证尚未选定（TBD）。
8. **浏览器运行前提**
   - WASM 演示必须通过 `http://127.0.0.1` 等本地 HTTP 服务提供（需正确 `application/wasm` MIME 头），不支持直接 `file://` 双击打开 HTML。
9. **人员自治与工作指派**
   - 自治为确定性的个人选工与轮转机会，尚无 LLM、学习行为、社交或全局通量最优保证；每人只保存一项待执行指派。
   - 工作方式切换、撤销指派都不取消已承诺的搬运或操作；尚未实现通用中断、工作交接和物料回滚。
   - 新返岗请求不直接修改需求值。旧 `NudgeWorker` 仅为历史日志保留原语义，新客户端使用 `RequestWorkerReturn`。详见 [ADR-0003](adr/0003-worker-autonomy-and-dispatch.md)。
