# 当前进度与范围

- 本次更新：2026-12-07
- 重建基线：已在历史提交 `ed6a30a584cae9122838b302d582bd2acc7258a1` 创建归档标签 **`legacy-v0.4`**，主干从零按 `S0 + S1 → S2 → … → S10` 渐进重搓。
- 当前活跃完成阶段：**S2（从房间另一端走到同一台设备）**，详见 [S2 阶段规格](stages/S2-walk-to-station.md)。

## 已完成（S0 + S1 + S2）

1. **ILSpy + Reference Research Harness 基建**：
   - 仓库外部署 `ILSpy GUI 11.2.0.10050` 与 `ilspycmd 9.1.0.7988`（`.NET 8`），离线全量反编译本地 `RimWorld 1.7.5028 rev893`（`9,256` 个 `.cs` 文件）；
   - [rw_harness.py](../scripts/research/rw_harness.py) 索引全量 C# 类型/方法与 `14,084` 个 XML `Def`（支持 `ParentName` 继承展开），[verify-rimworld-1.7-local.py](../scripts/research/verify-rimworld-1.7-local.py) 校验证据锁 [rimworld-1.7.5028.lock.json](../research/rimworld-1.7.5028.lock.json)（已覆盖 S1 + S2 共 20 个反编译 `.cs`、2 个官方 `Source`、4 个 XML `Defs`）。
2. **S0 清理 + S1 核心内核（`crates/sim-core`）**：
   - 归档旧 ADR/规格至 `docs/archive/legacy-v0.4/`；
   - `SimTick` / `TickManager` 确定性整数时钟、`Job` / `JobDriver` / `Toil(Delay)` / 统一 `cleanup_current_job`、不可变拒绝语义与纯只读 `view()`。
3. **S2 空间格网、操作位与步行交接（`crates/sim-core`）**：
   - [`spatial.rs`](../crates/sim-core/src/spatial.rs) 静态 4 邻域等权 BFS，确保人员不会穿越墙体或设备 `footprint_pos`；
   - `ToilCompleteMode::PatherArrival` + `PawnPather` + `JobDriver.toil_started_tick` 守卫，保证半开区间 `[0, walk) + [walk, walk + duration)` 无同刻重叠，同时保持 S1（`walk == 0`）100% 回归；
   - 接单前可达性校验拒绝不可达操作位（`RejectReason::UnreachableInteractionPos`），零世界状态修改且零设备占用泄漏。
4. **多端同一套界面与无头对接（`sim-app` / `sim-cli` / `sim-wasm` / `web`）**：
   - 原生 `pd-world.exe`（OpenGL）与浏览器 WebGL2 共用 S2 微世界交互界面，内置 4 组预设（直线 3 步、绕障 5 步、操作位不可达、S1 原地回归）、障碍墙体绘制、蓝色规划路径与预约状态指示；
   - CLI 与 WASM 在 S1 与 S2 所有手算检查点及拒绝响应保持严格摘要一致。

## 尚未实现（严格留待后续阶段卡片）

- **S3（下一关）**：待办任务集合（FIFO）与单人连续完成 3 项人工任务
- **S4**：行走途中或检查途中取消及统一清理反例
- **S5**：双人竞争与出发前 `ReservationManager` 预占及候选跳过
- **S6**：人机时间线分离（对齐 `Building_WorkTableAutonomous` / `Bill_Autonomous`）
- **S7**：中途快照保存、损坏档案事务拒绝与命令日志重放
- **S8–S10**：物理实体 `Thing` / `ThingOwner` 转移、有限耗材守恒、双设备两道工序与阻塞传播
- **后续积木**：`Filth` 清洁、增量 `Region/Room`、`ThinkTree` + 需求与排班、原版风检查器/蓝图、`ScenPart/Storyteller` 及 PD 实验室专业工艺/Agent 接口。
