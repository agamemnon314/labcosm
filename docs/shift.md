# 无头班次与运营协议

[文档目录](README.md) · [命令行上手](getting-started.md#无头模拟与复现) · [架构契约](architecture.md)

按要研究的决策选择协议。以下会话由同一个 `sim-cli shift` 按输入版本分派。十人班组的[经营挑战](campaign.md#实现与复验)另用 `sim-cli campaign`。

| 想研究的决定 | 从哪里读起 |
| --- | --- |
| 何时等待一份报告 | [单人共享工位](#共享工位--operations-pilot-v1) |
| 如何接手、搬运和协作 | [复杂班组](#复杂班组研究入口--operations-team-v1) · [经营练习与多室现场](operations.md) |
| 如何区分完工、交付与班次截止 | [单步班次](#单步班次--shift-v1) |
| 人员如何选择、求助和改派 | [多步骤班次](#多步骤自治班次--shift-v2) · [班表与工时](shift-calendar.md) |
| 如何预演或根据结果选路 | [管理预演](#forecast-v1) · [研发会话](#研发会话) |

## 复杂班组研究入口 · operations-team-v1

运行 `cargo test --locked -p sim-cli --test team` 检查真实样品搬运和延迟结果。使用 `sim-cli shift case.json trace.json` 启动。每班分八个决策时点，回复带 tick、当前目标 version 和 commands 数组，空数组交还自治。工单依赖由已送达报告开放。可信运行器负责渲染局部相机投影、隔离模型和计分，不得将原始输入、相机图元或完整轨迹交给受测程序。

该入口独立组合现有 World 的移动、取放、装卸、自动加工和输出位。它用班组名单、离岗窗口和延迟求助模拟分工，未接入完整 shift-v2 疲劳与组织制度。当前可从头回放，不能直接载入旧班次断点。

`sim-cli shift` 根据输入版本选用会话。单步交付用 `shift-v1`，多步骤协作用 `shift-v2`，已知规则预演用其 `forecast-v1` 扩展。研发实验使用独立的 `research-v1`。比较共享工位的条件调度时使用以下协议。

## 共享工位 · operations-pilot-v1

```sh
cargo test --locked -p sim-cli --test operations
```

[完整示例和断言](../crates/sim-cli/tests/operations.rs)由测试进程写入输入并逐行通信。自行接入时运行 `sim-cli shift case.json trace.json`。输入由可信宿主持有，包含版本、horizon、按前置关系排列的 jobs 和按作业 ID 密封的 draws。独立确定每项作业的工时与成功结果，执行顺序不会改变抽样。宿主实现见 [operations.rs](../crates/sim-cli/src/shift/v2/operations.rs)。

1. 每次占用一名操作员和一台仪器，中途不可抢占。物理完成后资源先释放，过了作业的 delay 才报告结果。要求成功或失败的后继都必须等到报告。
2. 需要外部决策时，标准输出给出 tick、ready 和 history。标准输入回复同拍的 JSON 行，如 `{"tick":0,"action":"wait"}`。动作可以是就绪 ID、等待一拍的 wait 或按最早截止自治的 auto。过期和非法动作被拒绝。
3. 只有一项就绪且无待送报告时自动开工。到达 horizon 仍交付到期报告，不再开工。外部程序按实际报告及截止拍计分，终帧历史写入 trace.json。

此入口从头运行，不支持班次断点恢复。固定抽样能复现执行，不能把未发生的结果提前发给策略。共享工位没有多人协商、物料搬运或临时插单。

## 多步骤自治班次 · shift-v2

### forecast-v1

在 v2 会话加 `--session assign --profiles --forecast known`，全权时换成 `full`。支持默认班组和可选日历。首帧 forecast.rules 给出布局、设备、班表和规则，每帧 forecast.announced 给出新公告的完整依赖，facts 给出上次观察后的公开事实，remaining 为剩余查询轮数。全权组对就绪单人步骤另收到 open_choices，列出当拍通过物理及班窗预检的人机组合，正式提交仍需复核。真实输入表、退回的外部事件、未公告工单不下发。

每次观察可先发一行 `{"version":"forecast-v1","tick":0,"plans":[[],[{"kind":"assign","id":"E1","worker":2}]]}`，tick 必须匹配。每场最多 24 轮，每帧至多一次，每次 1–8 个不同的动作序列。返回同版本同拍的 branches，按输入顺序给出每条指令的 results、已公告实验 delivery（未交为 null）、额外人拍 extra、执行 timeline 和模拟 ticks。首拍执行指令后保持管理静默直至终点。然后照常发送一次 shift-v2 回复，宿主逐条重新检查。单条拒绝不会撤销同批其他有效指令。双人见证需先明确负责人，指定操作者必须是负责人，尚未兑现的见证操作指令阻止冲突改派。

只有可信评测端能选择 `--forecast oracle`。它保留全部外部未来，仅用于事后重演及 F 对照。两种模式均在可信轨迹 forecast_mode 标记。策略端仅取得公开流与受限查询函数。此处信任启动器，不提供隔离任意恶意本机程序的安全沙箱。断点恢复重算每个查询并严格对比。

[两人手算例](../scenarios/shifts/handoff.json)、[四人三站](../scenarios/shifts/autonomous_team_01.json)和[连续三班](../scenarios/shifts/continuous_03.json)随源码提供。CLI 读取 version 并分派。v1 走原入口，不自动改写历史输入。两种版本均只用于合成世界。

```sh
cargo build --release --locked -p sim-cli
cargo test --locked -p sim-cli --test autonomy
cargo run --release --locked -p sim-cli -- shift scenarios/shifts/handoff.json first.json --save-at 3 saved.json
cargo run --release --locked -p sim-cli -- shift scenarios/shifts/handoff.json second.json --resume saved.json
cargo run --release --locked -p sim-cli -- shift scenarios/shifts/autonomous_team_01.json team.json
cargo run --release --locked -p sim-cli -- shift scenarios/shifts/continuous_03.json long.json
```

### 人员如何选择

班次宿主为每个人构建信箱。个人只能比较本人收到的工作、可见设备、已披露的时间约束与个人记忆。候选资格、离岗日历和依赖图由宿主投影。设备准入先按本人可见的选项预检，提交时由物理世界重查。维修需要实际能力，联合检查需双方先独立同意，随后在操作人已选中的这一步内按其排序复核可用工位。

无主实验允许候选负责人通过求助认领，即使本人没有首步操作资格。同拍优先处理能直接开工的认领，再处理无主求助。每类内部按稳定身份顺序裁决。责任与步骤执行人分别记录。管理者不能用新的启动指令覆盖已接受的协助。未生效的撤回不会触发额外管理观察。重复选项、混用 `--fork` 和 `--resume` 均拒绝。

人员策略是手工设计的局部效用评分，含维修优先、承诺优先和同分仲裁规则。观察、技能、拥堵与协作会改变结果。规则权重与求助有效期没有通过训练或现实数据校准。管理者模型在候选人及暂缓动作之间排序。不能据此推断人员学会了规划，或管理者能处理任意实验拓扑。

### 身份与时间

- 实验按 `known` 披露，人员在 `arrival` 后收到工作。非公共工作须明确初始负责人。公共事项可由候选人认领。管理者只能在 `leads` 中改派。
- `steps` 使用拓扑顺序和全场唯一 ID。每个 `choices` 三元组给出人员、设备和操作拍数。每名候选者还须满足 `skill`。时窗锚点取实验到达和所有前序实际完成的最大值。启动不得早于 `release` 或锚点加 `min_lag`，最后允许启动拍为锚点加 `max_lag`。超窗记录失败，保留已发生的物理事实。
- 单人检查在 `PhysicalAction::ManualCheck` 下预检并重查。指定 `witness` 时，由可操作的负责人邀请独立见证人，合格双方同拍同意后提交 JointCheck。此类步骤要求全部负责人候选都能操作，暂不支持再委托第三人。指定 `auto_ticks` 时由一人启动设备自检，`setup_complete` 释放人员，设备仍占用。只有匹配物理过程身份的完成事件才解锁后续。自检仅支持立即运行的普通设备。
- 同一实验可有多个已就绪步骤。负责人缺少某一步的操作资格时，按公开资格和离岗日历提出限时请求。接收方次拍起可自行选择，负协作偏好明确拒绝，忙碌可能导致过期。每步至多一项活动请求。改派撤销未接受请求，已承诺和已开工作业继续。终止后按实际回执释放。主动停止的步骤进入暂停，需明确重新启动。
- 每个空闲在岗人员使用独立信箱、当前可见面板、自己的偏好和记忆。距离为曼哈顿估计。手工作业开工时公布预计结束拍，只有看到相同设备及占用者时才可参考。设备自主过程直接读取可见剩余时间。估计失效时标记未知，逐拍重看。评分结合剩余路径、时间余量、责任、协作、经验和切换。先全员形成提议，再按稳定人员顺序裁决，争用失败记录退避。编号置换可能改变结果。
- 物理回执及确认在当拍外生事件前处理。全部步骤完成后延迟 `confirm` 拍交付，等待确认期间可撤回。业务分母始终按实验数计算。班界只产生观察机会。断点位于当拍外生事件前，续跑先重建并核对前缀。反事实用 `--fork saved.json`，仅允许改人员行为参数、等待开关和未发生事件，保留原始断点作为分支起点。

### 会话与复盘

`--session assign` 只允许 `assign(id,worker)`。全权 `--session full` 还允许 `start(id,step,worker,station)`、`wait(worker,until)` 和 `stop(id,step,job)`。启动回执仅表示接受约束。单独加 `--profiles` 才公开行为参数。受测策略只能收到实时 JSON Lines 观察，完整结果与断点由评测方持有。示范回复如下。

```json
{"version":"shift-v2","tick":0,"actions":[{"kind":"assign","id":"E1","worker":2}],"next_tick":4}
```

`actions` 留空时人员继续自治。事件先于预约拍触发时，未到期预约仍有效。结尾有 `end=true`。完整轨迹按 seq 关联实验、步骤、负责人、实际作业和参与者。策略仓提供独立回执校验和 comparison.json。桌面复盘使用下面的 v1 启动命令，支持 v2、首个执行分歧和评分列表。将指针放在占用条上可见实际负责人和执行人员。事后结果与当时的授权观察分开查看。

## 单步班次 · shift-v1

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

单人检查使用明确指定人员、设备和时长的`PhysicalAction::ManualCheck` 动作。双人检查要求当事人实际接受求助，JointCheck 与维护动作在提交前经 check_action 预检。世界在提交时裁决。一次协作只用主作业计成一份工作，成员各有独立作业号。停工需要 interruptible，核对当前作业号后由 WorkerControl 处理。停止一旦生效，工作挂起，只有显式 start 可以重新发起。旧作业号不能作用于新作业。

临时离岗在班次层阻止接新工作，已经在做的检查收尾后离岗。原个人委托可由他人接受交接。显式指定负责人、指定设备或锁定的工作不能自动转交。locked 表示单一人员和设备在释放后优先，禁止直接改派或停止。首版不接受共享人员或设备的多个锁。该机制不保证未来时段预留，不能中断早已启动的其他工作。故障经 WorldIntervention 注入并记录回执，只有具备相应能力的设备能响应。需要维修的故障使直接人工检查在下一次物理推进时取消，同组同步释放。显式停工须再次下令，故障中断的工作会按原归属重新进入待办。新的交付必须来自新的开工与完成回执。人员在可见且位于交互位时尝试维护。

## 两版班次的双人见证

操作人先邀请，见证人下一拍起可以同意或拒绝。可见设备只有一个交互位时不发起双人作业。个人首选是已邀请的双人工作时，可以同时提出同一优先级的其他自愿角色，负协作倾向不会变成同意。裁决只在双方都提出的同一工作上配对，按共同的交期和工作或步骤标识处理环形请求。操作人的设备选择仍按其个人评分排序。

双方同意后先检查组合资格，未通过的组合不占用任何一方。未配成的人可以做本人已提出的同级其他工作。提交前复查实际资源，仍可能输给同拍的其他提议。轨迹保留个人首选 `intent`，若裁决结果不同，另记 `coordinated`，最终开工以 `start` 为准。这些候选只在当前拍存在，不进入快照。交期相同的标识顺序和人员编号都可能影响竞争结果。持续阻塞、拒绝和短时窗仍可能导致未交付。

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

## 研发会话

同一条 `sim-cli shift input.json trace.json` 命令按 version 选择 research-v1。输入由 project、lab（shift-v2 配方模板）、truth（密封目标与联合潜在结果）组成。见[研发协议（需设计仓权限）](https://github.com/agamemnon314/ai4lab-design/blob/main/interfaces/research-v1.md)。只将标准输出的公开帧和 preview 方法交给受测策略。各行 JSON 请求均带当前 tick。op 为 run 时 batch 是有序能力 ID 数组，空数组表示等待。preview 的 paths 是一到 512 条各含一至三批的路径，每帧最多八次查询，仅返回运营时序。finish 提交从零计的 target。完整回放包含密封信息，限事后审计。
