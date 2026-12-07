# 人员运行、工作队列与管理接口

当前引擎语义为 `0.3.0`，快照格式为 `pd-world-snapshot-v2`。结构、源码依据与领域取舍见 [ADR-0004](../adr/0004-pawn-runtime-foundation.md)。

## 人员如何选工作

每个人先判断考勤与可执行生活需求，再按分工选择工作。条件节点、顺序优先节点、动态优先节点和 JobGiver 组成实际的行为树。高分需求找不到可用设施时会继续尝试其余候选；三种选工方式使用同样的身体、排班与资源准入规则。

| 工作方式 | 实际选择 |
| --- | --- |
| 自主接活 `autonomous` | 个人按分工顺序尝试 WorkGiver，再在该 provider 中选择任务与可达目标 |
| 集中派工 `greedy` | 中央匹配器比较人员行为树允许的工作提议 |
| 等待指派 `managed` | 仅凭待执行队列领取实验/清洁工作，继续生活与考勤 |

工作面板可以设置世界默认方式和个人覆盖。切换方式改变未来选择，不直接撤销已发料、载样、上机或工具返还。

工作时间没有“低心情自动强制摸鱼”规则。休闲来自场景排班与娱乐需求；初始需求和速率由场景参数指定。返岗请求不会提高心情或扣体力。

## 在游戏中操作

底部“任务”显示可接手、阻塞、已接手和运行中任务。选择“加入待办…”将任务追加给人员；已有待办的人员仍可选，最多 32 项。任务卡显示队列位置；个人面板列出完整队列和阻塞原因。

“清空待办”只撤销尚未接手的工作。“中断当前任务”单独处理当前工作：无载货且安全时结束；在手有样品、耗材、工具或人工/清洁操作未完成时，界面显示等待安全结束。自动选工仍可能接下一项或重新领取同一任务；要暂停等待，可先切到“等待指派”或停领。

餐厅、休息室和卫生间的席位从出发时开始预约。人员会选择可达且有容量的设施，不再只检查第一个设施 ID。

## API

场景顶层可设置：

```json
{
  "work_selection_mode": "autonomous",
  "worker_work_modes": { "w-lin": "managed" },
  "decision_tuning": { "reconsider_ms": 5000 },
  "room_tuning": {
    "dedicated_speed_permille": 1000,
    "contaminated_speed_permille": 1000
  }
}
```

`needs_tuning` 配置初始需要与各状态变化率，`activity_tuning` 配置活动时长和恢复量；字段及默认值见 `needs.rs`。它们是 PD 的模型参数，尚未以真实实验室数据标定。房间速度默认中性；需要游戏规则中的倍率时应显式填写。

| Policy 命令 | 字段 | 语义 |
| --- | --- | --- |
| `set_work_selection_mode` | `mode` | 世界默认模式 |
| `set_worker_work_mode` | `worker_id`, `mode` | 个人覆盖；`null` 跟随默认 |
| `assign_task` | `worker_id`, `task_id`, `target_station_id` | 替换整个待执行队列为一项 |
| `enqueue_task` | 同上 | 追加至队尾 |
| `clear_worker_directive` | `worker_id` | 清空待执行队列 |
| `interrupt_worker_job` | `worker_id` | 结束当前任务或接受为延期中断，返回 `DEFERRED` |
| `request_worker_return` | `worker_id` | 结束可中断休闲，建立 60,000 模拟毫秒内有效的返岗意图 |

请从 `observe.view.tasks[].id` 读取身份。订单 ID 为字符串；清洁周期不能从历史请求数量推断。

```json
{"op":"observe"}
{"op":"act","command":{"kind":"enqueue_task","worker_id":"w-1","task_id":{"kind":"advance_order","order_id":"ord-1","stage_index":0},"target_station_id":"prep-1"}}
{"op":"step_until","until_ms":10000}
{"op":"observe"}
```

在自动模式下初始化会结算并接活；要先安排第一项，应从 `managed` 场景开始。队列头暂时缺料或人员未到岗时保留意图且不预约物理资源，不越过队首执行后面的工作；任务结束、代次失效、类别被停用或指定设备消失时清理失效项。

### 观察字段

- `tasks`：派生的任务板；`claimed_by` 在设备自动运行而人员已释放时可为 `null`。
- `work_queues`：完整 FIFO 待执行意图；`work_directives` 是队首的兼容视图，不是第二份状态。
- `pending_job_interruptions`：正在等待安全边界的显式中断请求。
- `return_to_work_until`：有限期返岗意图。
- `worker_decisions`：当前空闲人员尝试了哪些行为、哪些产生候选及选择了哪个 WorkGiver。忙碌人员继续其当前 job，解释列表为空。
- `workers[].assignment_kind/step_kind/step_zh`：当前工作的领域含义与执行阶段。
- `summary.lab_settled_and_clean`：实验完成且物理收尾完成；人员仍能生活与考勤。

同一时间反复观察不会改变 ID、需求、预约或事件。快照保存实际 JobDriver 游标、等待操作、队列、动作代次和资源 owner；恢复时检查双向引用和有效续步事件。

## 版本迁移

新场景默认值与人员行为会改变场景 hash 和轨迹，旧引擎日志必须由旧版本重放。新引擎检查日志语义版本，不应手工把旧文件的 `engine_semantics_version` 改成 `0.3.0`。重新生成夹具需使用 `scripts/generate-fixtures.mjs` 和 `scripts/demo-heuristic-agent.mjs` 实际运行。

旧 `NudgeWorker` 名称仍可解析，但新语义只执行无额外需求增益的返岗请求。任意位置暂停/恢复、样品丢弃或回滚、跨人交接和多人工位协作尚未实现。
