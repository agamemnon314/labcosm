# 确定性班次实验 · shift-v1

在仓库根目录运行。普通桌面和 WebGL2 入口不变。首批工作都是合成检查，不代表实际实验室的工时或操作规程。

```sh
cargo build --locked -p sim-cli
cargo run --locked -p sim-cli -- shift scenarios/shifts/team.json team-trace.json --save-at 7 team-save.json
cargo run --locked -p sim-cli -- shift scenarios/shifts/team.json resumed.json --resume team-save.json
cargo test --locked -p sim-cli
```

## 场景与权限

[team](../scenarios/shifts/team.json) 使用 [pair](../scenarios/shifts/pair.json) 的物理实体。工作声明候选三元组 [人员, 设备, 占用拍数]，移动耗时由世界另计。known 是管理端可见拍，arrival 是人员收到工作拍，release 是最早启动拍。截止拍 due 含边界。confirm 是业务确认相对完工的时延。

每拍先结算，再处理确定性事件。人员从 WorkerPort 取得观察，结合已到达的岗位、个人、公共委托与求助做选择。资格、可见设备、在岗和资源条件先筛选。首版对剩余时间余量较小、熟悉设备和已承诺工作加权。协作倾向与其他候选比较。权重和经验分是合成参数，尚未校准。无论管理进程是否在线，同一批人员先独立提议，再按人员 ID 处理冲突。这个平局规则可能偏向低 ID。失败方下拍重新选择。反复等待时检查 decisions 中的 options、回执和最后一次有效进展。

单人检查使用明确指定人员、设备和时长的既有 StartManualCheck 命令。双人检查要求当事人实际接受求助，JointCheck 与维护动作在提交前经 check_action 预检。世界在提交时裁决。一次协作只用主作业计成一份工作，成员各有独立作业号。停工需要 interruptible，核对当前作业号后由 WorkerControl 处理。停止一旦生效，工作挂起，只有显式 start 可以重新发起。旧作业号不能作用于新作业。

临时离岗在班次层阻止接新工作，已经在做的检查收尾后离岗。原个人委托可由他人接受交接。显式指定负责人、指定设备或锁定的工作不能自动转交。locked 表示单一人员和设备在释放后优先，禁止直接改派或停止。首版不接受共享人员或设备的多个锁。该机制不保证未来时段预留，不能中断早已启动的其他工作。故障经 WorldIntervention 注入并记录回执，只有具备相应能力的设备能响应。人员在可见且位于交互位时尝试维护。

## 可选外部策略

可信事件表支持 away、fault 和 withdraw。withdraw 仅撤回已经物理完成且尚未确认的交付。已发生的产出、释放及清单分母保留。与确认在同一拍发生时，先确认，撤回请求被拒绝。运行中的停止则走下方 stop 路径。

追加 `--session assign` 或 `--session full`。宿主将每次观察以一行 JSON 写到标准输出，策略从标准输入回一行。默认一拍一次，回复可给出更晚的 next_tick 让人员在此期间继续运转。末行 end 为 true，无需回复。以下是第 0 拍示例。

```json
{"version":"shift-v1","tick":0,"actions":[{"kind":"assign","id":"normal","worker":2}]}
```

| kind | 字段 | 行为 |
| --- | --- | --- |
| assign | id, worker | 指定负责人，保留人员对顺序和设备的选择 |
| start | id, worker, station | 全权模式。指定当前要启动的工作和设备，按发出顺序和时机表达排程 |
| wait | worker, until | 全权模式。阻止该人接新工作直到指定拍 |
| stop | id, job | 全权模式。针对仍在运行的具体作业 |

管理请求按数组顺序处理。results 和下一次 replies 给出请求回执。requested 只表示收到意图，成功开工看后续 job 和 start 事实。默认观察提供已披露工作、人员技能、岗位、公开经验及资源状态。可选 --profiles 仅向管理者增加人员参数。误用权限返回拒绝，格式、版本或拍数错误结束会话。只对可信本地程序开放，进程间通信不提供对恶意代码的隔离。

## 证据和回放

宿主持有完整输入、场景、快照、管理记录和结果文件，禁止交给受测策略。facts 按 seq 从 0 排序。start、physical、release、delivery、stopped 以工作和主作业关联。使用 world 的 CompletionRecord 和取消记录，释放时校验所有成员和设备。业务确认按确定时延产生。首版每份委托对应一项最终检查，不覆盖多步骤实验的部分产出。快照包含 V8 世界、事件游标、管理承诺、待确认事实及会话记录。恢复时重放前缀，代价随保存时刻增长。

只读复盘可加载一对或多对已评分轨迹，不依赖活动世界。数据是数组，每项含 name、horizon、first（首次人员意图分歧拍或 null）和 runs（两个对象，各含 label、score、trace）。score 包含 case、evidence=delivery、makespan、on_time、total、rows。每行含 id、due、physical、delivery、time、on_time、jobs。每项作业提供 worker、station、start、release、terminal。

```sh
cargo run --locked -p sim-app --example shift_review -- comparison.json
```
