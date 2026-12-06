# PD 业务范围、状态生命周期与验收矩阵规范（M0 冻结版）

本文为 M0/v0.2 的业务规格基线；新增园区与运营机制见[当前进度](../status.md)。

## 1. 实体与所有权生命周期

### 1.1 设备类型与容量
- `Storage`（库房）：存放初始耗材库存与原始待处理样品（容量不限）。
- `Prep`（准备台）：单槽处理工位（容量 `1`），`requires_cleaning = true`。
- `Chromatography`（层析系统）：单槽处理工位（容量 `1`），`requires_cleaning = true`。
- `Analytics`（分析仪）：单槽处理工位（容量 `1`），`requires_cleaning = true`，可初始设为 `Standby`（备用）。
- `Archive`（归档架）：接收完成样品的终点工位，具有显式 `archive_capacity: u32`（`> 0`），`requires_cleaning = false`。
- `ToolDock`（工具架）：存放共享清洁工具（`SharedTool`）的取还工位。

### 1.2 处理设备生命周期
```text
Clean + Empty
  ──[Assignment 原子预占 StationCapacity]──> Reserved
  ──[人员携带耗材与样品到入口，消耗 issued_unconsumed -> consumed]──> ManualLoading (Operation)
  ──[Manual 结束，若含 auto_ms]──> AutoRunning (Operation 持有 StationCapacity，Worker 立即释放)
  ──[Auto 结束（或无 auto_ms 的 Manual 结束）]──> OutputReady (OutputSample 持有 StationCapacity)
  ──[下游人员物理取走样品]──> Empty + Dirty (释放上游 OutputSample 预占)
  ──[人员借用 SharedTool]──> CleaningInProgress (CleanStation Operation)
  ──[clean_ms 结束]──> WaitingToolReturn (人员走回 ToolDock)
  ──[人员归还 SharedTool 到 ToolDock]──> Clean + Empty + 释放工具/工位预占
```

### 1.3 样品位置枚举与物料守恒
- 样品唯一位置：`Stored(StationId)` | `Carried(WorkerId)` | `OnStation(StationId)` | `Archived(StationId)`。所有转移通过 `move_sample` 同步更新样品表与持有方索引。
- 物料账本守恒恒等式：
  `total_received == shelf_available_total + issued_unconsumed + consumed + scrapped`
  其中 `shelf_reservable = shelf_available_total - sum(reserved_on_shelf)`。

## 2. 初始核心场景参数规格

1. **`scenarios/single_order.json`（M1 手算验证）**
   - 地图：8×6 房间格网，含 `Storage(1,1)`、`Prep(4,1)`、`Archive(6,4)`、`ToolDock(1,4)`。
   - 1 名人员（`w-1`，初始在 `(1,1)`，步速 `1000 ms/格`），1 份样品订单（`Prep`: 人工 `5000 ms` + 自动 `10000 ms`，消耗 `prep_kit` ×1；`Archive`: 人工 `2000 ms`），1 份清洁工具（`clean_ms = 4000 ms`）。
   - 关键手算时刻可通过步数 × 1000 + 各阶段固定时长精确验算。
2. **`scenarios/pd_baseline.json`（M2 默认基线）**
   - 3 名研究员（`w-lin`, `w-chen`, `w-zhou`），6 份委托订单（`ord-1`..`ord-6`），**仅 4 份** `prep_kit` 准备耗材；
   - 2 台准备台（`prep-1`, `prep-2`）、2 台层析系统（`chrom-1`, `chrom-2`）、1 台启用分析仪（`ana-1`）+ 1 台备用分析仪（`ana-2`, `Standby`）、1 套共享清洁工具（`tool-clean-1`）、1 个归档架（`archive-1`, 容量 64）、1 个库房（`storage-1`）。
   - 不补料时最终恰好完成 4 单，剩余 2 单明确报告等待 `prep_kit` 缺料；补料 ≥2 份后全部 6 单可完成。
3. **`scenarios/blocked_analysis.json`（下游阻塞验收）**
   - 两台分析仪初始均设为 `Draining`（关闭接收新单），其余工序可正常运行。运行至 2 小时（`7_200_000 ms`）时，上游层析/准备设备输出位逐步被产出样品占满，后续实验受阻，人员进入空闲，等待原因明确列示无可用下游分析工位与输出位占用关系。
4. **`scenarios/cleaning_contention.json`（共享工具竞争）**
   - 多台设备同时待清洁，只有 1 套 `tool-clean-1`，验证清洁工具从领取、移动、作业到归还全流程严格互斥。
5. **`scenarios/fault_recovery.json` + `fixtures/commands/fault_recovery.json`**
   - 包含活跃运行中注入故障（手动维修与自然修复）、同刻命令边界测试场景。
6. **`scenarios/analysis_capacity_controlled.json`**
   - 准备与层析富余（各 3 台），分析仪受限（1 台启用 + 1 台备用），用于反事实分支比较验证增加分析仪后的吞吐/完成时间改善。
7. **`scenarios/stress_synthetic.json`**
   - 50 名人员、240 份订单（每单 4 道工序，共 960 个阶段实例）的合成压力场景，用于基准测试。

## 3. 验收矩阵追踪（T01–T20）

| 编号 | 验证焦点 | 核心断言 |
|---|---|---|
| T01 | 单订单手算时刻 | 上机、自动结束、释放人、归档、清洁归还毫秒数精确等于手算 |
| T02 | 缺料与补料 | 4 份耗材最多完成 4 单；补料 2 份后 6 单全部完成 |
| T03 | 多人争抢同一料/样 | 绝不出现两名人员同时领取同一份最后耗材或同一样品 |
| T04 | 多资源原子预约失败 | 缺少任一目标（如工位满但物料足）时不留下部分预占 |
| T05 | 单槽设备容量 | 处理设备上同时最多仅存在 1 份样品 |
| T06 | 下游全关阻塞传播 | 输出位占满后向上游传播，无人可执行时工人保持空闲 |
| T07 | 下游恢复与清洁顺序 | 取样后原工位才变脏，工具归还后才重新可接单 |
| T08 | 清洁工具互斥 | 同一工具不会同时被两台设备或两人占有 |
| T09 | 停用人员安全收尾 | 停用后完成当前运送/装样，之后不再领取新任务 |
| T10 | 无人值守不受停人影响 | 所有人员停领后，已启动自动运行的设备照常完成 |
| T11 | 故障暂停与 generation 失效 | 剩余工作按实际耗时扣减；旧完成事件失效，无双重完成 |
| T12 | 同刻 `after_settle` 边界 | 同刻完成与派工已结算后，再应用停工命令不撤回已领任务 |
| T13 | 分块与只读 `view()` 一致性 | 17ms / 1000ms / 单步与整段推进及 1000 次 `view()` 产生相同 hash |
| T14 | 5 类进行中状态快照恢复 | 行走、人工装样、自动运行、故障暂停、归还工具途中恢复后 hash 一致 |
| T15 | 命令日志重放 | 同刻多命令及被拒命令结果与终态 hash 完全复现 |
| T16 | native / WASM 一致性 | 同场景、同日志、同终点在 `sim-cli` 与 `sim-wasm` 得到相同 `state_hash` |
| T17 | 损坏存档事务式保护 | 非法版本/篡改 hash/破损守恒报错拒绝，且原世界不受破坏 |
| T18 | 空间/样品/账本不变量 | 路径不穿墙与设备；样品位置唯一；物料守恒始终成立 |
| T19 | 分支隔离与公平比较 | 两分支互不污染；未完成订单不计入平均完成时长 |
| T20 | Web 真实 WASM 连接 | 全部操作走 Rust；WASM 缺失时显式报错，绝不退回 JS 假数据 |
