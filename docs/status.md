# 当前进度与范围

- 本次更新：2026-12-07
- 重建基线：已在历史提交 `ed6a30a584cae9122838b302d582bd2acc7258a1` 创建归档标签 **`legacy-v0.4`**，主干从零按 `S0 + S1 → S10` 渐进重搓。
- 当前活跃阶段：**S1（一个人在设备旁完成一次固定时长人工检查）**，详见 [S1 阶段规格](stages/S1-single-manual-work.md)。

## 已完成（S0 + S1）

1. **ILSpy + Reference Research Harness 基建**：
   - 仓库外部署 `ILSpy GUI 11.2.0.10050` 与 `ilspycmd 9.1.0.7988`（`.NET 8`），离线全量反编译本地 `RimWorld 1.7.5028 rev893`（`9,256` 个 `.cs` 文件）；
   - [rw_harness.py](../scripts/research/rw_harness.py) 索引全量 C# 类型/方法与 `14,084` 个 XML `Def`（支持 `ParentName` 继承展开），[verify-rimworld-1.7-local.py](../scripts/research/verify-rimworld-1.7-local.py) 校验证据锁 [rimworld-1.7.5028.lock.json](../research/rimworld-1.7.5028.lock.json)。
2. **S0 清理**：归档旧 ADR/规格至 `docs/archive/legacy-v0.4/`，清空旧模拟器与旧 UI 代码，保留跨平台 Rust + `eframe` 桌面/WebGL2 骨架。
3. **S1 核心内核（`crates/sim-core`）**：
   - `SimTick` / `TickManager` 确定性整数时钟（先递增 `ticks_game` 再执行实体 Tick，暂停严格隔绝现实时间）；
   - 对齐 `RimWorld 1.7` 的 `Job` / `JobDriver` / `Toil(Delay)` / 统一 `cleanup_current_job` 状态释放路径；
   - 不可变拒绝语义（重复接单、未知 ID、非法时长 `0`、倒退推进均零副作用）、纯只读 `view()`。
4. **多端同一套界面与无头对接（`sim-app` / `sim-cli` / `sim-wasm` / `web`）**：
   - 原生 `pd-world.exe`（OpenGL）与浏览器 WebGL2 运行同一套 S1 `8×6` 微世界交互画布与检查器；
   - CLI 与 WASM 跨端完全一致（含 `duration=7` 参数防写死测试与 `WasmLoadError` 显式报错）。

## 尚未实现（严格留待后续阶段卡片）

- **S2**：空间阻挡、操作位寻路（`Goto` `Toil`）与不可达处理
- **S3**：待办任务集合（FIFO）与当前工作分离
- **S4**：行走途中或检查途中取消及统一清理反例
- **S5**：双人竞争与出发前 `ReservationManager` 预占及候选跳过
- **S6**：人机时间线分离（对齐 `Building_WorkTableAutonomous` / `Bill_Autonomous`）
- **S7**：中途快照保存、损坏档案事务拒绝与命令日志重放
- **S8–S10**：物理实体 `Thing` / `ThingOwner` 转移、有限耗材守恒、双设备两道工序与阻塞传播
- **后续积木**：`Filth` 清洁、增量 `Region/Room`、`ThinkTree` + 需求与排班、原版风检查器/蓝图、`ScenPart/Storyteller` 及 PD 实验室专业工艺/Agent 接口。
