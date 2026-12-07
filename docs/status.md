# 当前进度与范围

- 本次更新：2026-12-07
- 重建基线：已在历史提交 `ed6a30a584cae9122838b302d582bd2acc7258a1` 创建归档标签 **`legacy-v0.4`**，主干从零按 `S0 + S1 → S2 → … → S10` 渐进重搓。
- 当前活跃完成阶段：**`S1–S6` 全部完工并验证通过**（[S6 阶段规格](stages/S6-autonomous-station.md)）。

## 已完成（`S0 + S1 → S6`）

1. **ILSpy + Reference Research Harness 基建**：
   - 仓库外部署 `ILSpy GUI 11.2.0.10050` 与 `ilspycmd 9.1.0.7988`（`.NET 8`），离线全量反编译本地 `RimWorld 1.7.5028 rev893`（`9,256` 个 `.cs` 文件）；
   - [rw_harness.py](../scripts/research/rw_harness.py) 索引全量 C# 类型/方法与 `14,084` 个 XML `Def`（支持 `ParentName` 继承展开），[verify-rimworld-1.7-local.py](../scripts/research/verify-rimworld-1.7-local.py) 校验证据锁 [rimworld-1.7.5028.lock.json](../research/rimworld-1.7.5028.lock.json)（已覆盖 `S1–S6` 共 `33` 个反编译 `.cs`、`2` 个官方 `Source`、`5` 个 XML `Defs`）。
2. **S0 清理 + S1 核心生命周期**：确定性整数 Tick 时钟、`Job / JobDriver / Toil(Delay)`、统一 `cleanup_current_job`。
3. **S2 空间格网与操作位**：[`spatial.rs`](../crates/sim-core/src/spatial.rs) 静态 4 邻域 BFS、`ToilCompleteMode::PatherArrival` + `PawnPather`、`toil_started_tick` 半开区间守卫、不可达原子拒绝。
4. **S3 待办任务队列**：`TaskRecord`（`Pending` 不占设备）与在职 `Job` 分离、FIFO 同刻交接。
5. **S4 取消与统一清场**：`CancelTask` / `CancelJob`、`JobCondition::InterruptForced`、防过期取消误伤与防旧任务复活。
6. **S5 双人竞争与出发前预约**：多人员支持、集中式 [`ReservationManager`](../crates/sim-core/src/reservation.rs)、`WaitRequest` FIFO 两段式公平仲裁。
7. **S6 人机时间线分离**：`AutonomousProcess`（`2t 人工启动 + 6t 自动运行`）、人员 `t=2` 释放空闲可接新活、自动阶段 `AutonomousRunNotInterruptible` 拒绝取消。
8. **多端同一套界面与无头对齐（`sim-app` / `sim-cli` / `sim-wasm` / `web`）**：
   - 原生 `pd-world.exe`（OpenGL）与浏览器 WebGL2 共用 `S1–S6` 微世界界面（6 组预设切换、双人同框与路径折线、青色自主运行进度条、任务/等待队列与取消交互）；
   - CLI 与 WASM 在 `S1–S6` 所有检验点与命令拒绝响应保持摘要完全一致（`7/7` Web 测试通过）。

## 尚未实现（严格留待后续阶段卡片）

- **S7（下一关）**：中途快照保存、损坏档案事务拒绝与命令日志重放
- **S8–S10**：物理实体 `Thing` / `ThingOwner` 转移、有限耗材守恒、双设备两道工序与阻塞传播
- **后续积木**：`Filth` 清洁、增量 `Region/Room`、`ThinkTree` + 需求与排班、原版风检查器/蓝图、`ScenPart/Storyteller` 及 PD 实验室专业工艺/Agent 接口。
