# P04 班表与工时

`shift-v2` 通过 `--study policy.json` 选择工时实验。省略 `calendar` 保留历史协议、决策与断点格式。启用时提供这个配置即可执行零计划加班的对照组。

```json
{"version":"autonomy-study-v1","calendar":{"mode":"strict","overtime_ticks":0}}
```

世界场景的 `schedule_policy` 需同时打开 `enforce_shift_on_physical_actions` 和 `enforce_fatigue_rest_on_physical_actions`。每名员工都要显式给出非空、不重叠的 `shift` 和有效的 `ergonomics`。标准日班采用每天 288 拍的下列配置。测试可独立改变每人的班次。疲劳参数仅用于模拟。

```json
{
  "shift": {
    "cycle_ticks": 288,
    "on_duty": [
      {"start_tick": 108, "end_tick": 144},
      {"start_tick": 156, "end_tick": 216}
    ]
  },
  "ergonomics": {
    "work_fatigue_per_tick_permille": 10,
    "move_fatigue_per_tick_permille": 5,
    "idle_recovery_per_tick_permille": 100,
    "rest_room_recovery_per_tick_permille": 100,
    "rest_threshold_permille": 800,
    "resume_threshold_permille": 400
  }
}
```

## 准入与执行

- `calendar: {}` 与 `strict` 零额度相同。用 `{"mode":"budget","overtime_ticks":2}` 显式授权每人每周期在最后一段班后延长两拍。宿主在构建 World 前扩展物理班表，保留原表供核账。正额度不能越过周期末，也不填补午休。延长窗口内允许新开工，未用额度不结转。World 按生效班表计算疲劳和恢复。
- `World::now_tick` 提供唯一时钟。区间左闭右开。手工、维修、双人和设备设置的预计人员占用必须落在当前连续窗口内。路程使用物理动作预计回执，双人以较晚到达者为准，双方同意后分别检查剩余班时。到点恰好释放合法。自动设置结束之后只有明确声明的无人值守机器段可以计划跨班。
- 离岗、休班和强制恢复期间不产生新的人员提议或接受求助。班次和强制恢复状态变化会唤醒管理器。全权 `start` 仍是待执行指令，不能替代见证同意或跳过提交检查。已开始作业可能因可恢复的暂时断供、通道阻塞等延误而跨班。保留原物理作业及其实际占用，禁止借用这段时间开新工。

需要维修的设备故障会使直接人工检查失效。World 在下一次物理推进时取消作业，双人检查同步释放双方和工位。班次宿主记录 stopped 和 release，重新尝试需要新的准入与协作同意。故障与可恢复断供分开处理，后者按设备策略暂停并保留原作业。已进入无人阶段的设备沿用设备维护逻辑，托管工作仍由原工作流负责。

## 轨迹与复核

启用后的报告包含 `calendar.mode`、`calendar.overtime_ticks` 及以人员编号为键的 `calendar.workers`。每人的 `regular` 保存原班表。每拍裁决后、World 推进前按实际 `active_job_id` 和恢复状态记录 `[t,t+1)`。连续同类同作业压缩为 `intervals`。每段含 `start`、`end`、`kind`、`job`、起点 `fatigue_permille` 和 `moving_ticks`。

| 人员字段 | 计量口径 |
|---|---|
| `regular_ticks` | 原班内作业占用，含路程、等待伙伴、维修 |
| `overtime_ticks` | 在授权扩展窗口内的实际作业占用 |
| `in_flight_ticks` | 已开始的作业超出生效窗口后仍占用人员的时间，含可恢复的断供暂停。到观察终点仍未完成也计入 |
| `moving_ticks` | 上述作业占用中起点处于 `moving` 的子集，含路径停留和通行等待，不含自行前往休息室 |
| `recovery_ticks` | 无作业且 World 标记为强制恢复的拍数，含非工作时段，区间 `job` 为空。普通闲置留空 |
| `peak_fatigue_permille`、`final_fatigue_permille` | 含终点的疲劳峰值和观察终点值 |

双人执行按各自作业编号记账。自动设备在 `setup_complete` 释放人员。占用、交付分别从区间和物理回执核算。保存点绑定研究配置，恢复时重新执行前缀并比对世界和工时记录，修改额度或伪造账本均会拒绝。

运行 `cargo test --locked -p sim-cli --test calendar` 可复核这些边界。
