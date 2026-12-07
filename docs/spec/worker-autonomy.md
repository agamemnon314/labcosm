# 工作方式与任务指派

## 在游戏中操作

新开局默认进入“自治研发园区”。在底部 **工作 Work** 中选择默认工作方式：

- **自主接活**：研究员按个人分工与路程挑选下一项工作。
- **集中派工**：调度器在所有可用人员与任务之间匹配。
- **等待指派**：人员处理生活需求，实验与清洁由管理者安排。

人员行的“选工方式”可覆盖默认设置；选择“跟随默认”清除覆盖。调整对下一项工作生效，不会中止已经接手的搬运、上机或清洁。

底部 **任务 Tasks** 显示当前工序、清洁、已接手和执行中的工作。阻塞任务会保留，便于看到缺料、设备忙、故障或人员未就绪。使用“指派给…”安排人员；人员忙碌时，意图会等待其完成当前工作。已指派的任务显示接手人，并允许撤销尚未执行的指派。

每个人只能保留一项待执行指派。选择另一项前可先撤销。若指定人员停领、下班或不能工作，该任务会等待此人；可以撤销指派让其他人员自动选择。

选中正在摸鱼的人员时可“请求返岗”。请求不增加其心情或恢复体力；紧急需求与下班仍生效。工作面板显示意图的剩余有效时间。

## 场景设置

在场景 JSON 顶层增加以下字段即可启用受管模式，并单独让某个工人自治。人员 ID 必须存在于场景中。

```json
{
  "work_selection_mode": "managed",
  "worker_work_modes": {
    "w-lin": "autonomous"
  }
}
```

省略字段的旧场景采用 `greedy`，无人员覆盖。若希望在第一个任务接手之前下达管理指令，初始场景应设为 `managed`。运行中切换模式不会撤回此前的接活。

## 外部管理者接口

通过 `sim-cli agent-session` 或原有 WASM 命令接口发送命令。新命令属于 Policy 域，不需要导演模式。

| 命令 | 字段 | 作用 |
| --- | --- | --- |
| `set_work_selection_mode` | `mode` | 修改世界默认方式 |
| `set_worker_work_mode` | `worker_id`, `mode` | 设置个人方式；`mode: null` 恢复跟随默认 |
| `assign_task` | `worker_id`, `task_id`, `target_station_id` | 安排下一项工作；设备为 `null` 或省略时自动选择匹配设备 |
| `clear_worker_directive` | `worker_id` | 撤销该人的待执行指派 |
| `request_worker_return` | `worker_id` | 请求结束可中断摸鱼，保留有限期返岗意图 |

`observe` 的 `view` 包含 `work_selection_mode`、`worker_work_modes`、`tasks`、`work_directives` 和 `return_to_work_until`。时间仍使用整数模拟毫秒。

先观察任务，直接使用返回的 `tasks[].id`，不要根据设备名称拼接清洁周期。例如在受管的 `single_order` 场景中：

```json
{"op":"observe"}
{"op":"act","command":{"kind":"assign_task","worker_id":"w-1","task_id":{"kind":"advance_order","order_id":"ord-1","stage_index":0},"target_station_id":"prep-1"}}
{"op":"step_until","until_ms":10000}
{"op":"observe"}
```

订单 ID 使用 `ord-1` 这样的字符串，工序 ID 的 `stage_index` 从 0 开始。清洁 ID 形如 `{"kind":"clean_station","station_id":"prep-1","cycle":1}`，同一设备的下一轮清洁使用不同周期。

### 解读任务状态

| 状态 | 含义 |
| --- | --- |
| `available` | 当前存在可以接手这项工作的人员与资源；受管模式仍需下达指派 |
| `blocked` | 需求存在，某些接活条件暂不满足；查看 `blocking_reasons` |
| `claimed` | 已成功接手并预约资源，可能还在行走或搬运 |
| `running` | 正在执行工序、自动运行或清洁收尾 |

`claimed_by` 在设备自动运行、人员已释放时可以为 `null`。这不表示设备任务空闲。`directed_to` 表示尚未接手的管理指派，不等于资源预约。

管理者可以指派暂时缺料的任务；它在补料后再次尝试接活。它不能以旧阶段 ID 重领已经推进的任务，也不能绕过工作类别、考勤、需求、路线或资源校验。拒绝原因以 `CommandOutcome.reason_code` 为准。

API 再次向同一人下达 `assign_task` 会替换其尚未接手的指派，不会取消正在执行的 Assignment。界面中可先撤销旧指派再选择新任务。

### 比较策略

同一初始场景可分别设置为 `greedy` 与 `autonomous` 比较通量；需要外部逐项决策时使用 `managed`。不要将轮转机会理解成最优调度保证。

运行中的模式与待执行意图会进入快照和命令日志。使用原有 `snapshot`、`restore`、`fork_rollout`、重放及分支比较接口即可，不需要客户端复制调度状态。直接生成场景时应比较相同世界参数，并明确模式设置带来的场景 hash 差异。

实现边界与兼容决策见 [ADR-0003](../adr/0003-worker-autonomy-and-dispatch.md)。
