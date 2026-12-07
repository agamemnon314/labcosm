# PD World（从零重建版 · 当前阶段 S1–S6）

**基于 RimWorld `1.7.5028 rev893` 真实机制逆向、采用五步 Reference Research Harness 按阶段从零重建的工艺开发实验室仿真世界。**

旧版（`v0.4` / 引擎 `0.3.0`）已于提交 `ed6a30a` 打标签 **`legacy-v0.4`** 完整归档，现行主干采用“每阶段只啃一个最小问题、真源码追踪、最小真结构、先手算后写代码”的渐进小世界路线（见 [研究驱动工作流](docs/research/workflow.md) 与 [docs/stages/](docs/stages/)）。

## 当前已实装范围（`S0 + S1 → S6`）

- **S0（洁净重建基线）**：主干已清空旧模拟与旧 UI，保留多端统一编译骨架（桌面原生 `eframe` + 浏览器 WebGL2 WASM + 无头 CLI + `sim-wasm`）。
- **S1（原地人工设备检查）**：确定性整数 Tick 时钟（`SimTick` + `TickManager`，`1 tick = 1s`，暂停严格隔绝现实时间）、`Job/JobDriver/Toil(Delay)/cleanup_current_job`，严守半开区间 `[start, end)`。
- **S2（空间格网、占地与操作位）**：物理占地（`footprint_pos`，不可穿透）与 `interaction_pos` 分离、4 邻域等权静态 BFS 绕障碍、到达接力不重叠 `[0, W) + [W, W+D)`、接单前不可达原子拒绝。
- **S3（连续接活队列）**：持久化待办任务 `TaskRecord`（`Pending` 不占设备）与在制 `Job` 分离，FIFO 同刻无间隙交接 `[0,3) + [3,8)`。
- **S4（靶向取消与统一清场）**：支持待办、步行中或人工工作中按 `TaskId`/`JobId` 取消，统一经过 `cleanup_current_job(InterruptForced)` 释放占有，严格免疫旧任务过期取消误伤与旧任务复活。
- **S5（双人争抢与出发前预约）**：引入多人员（`W1`/`W2`）、集中式 `ReservationManager` 出发前独占预占，以及 `WaitRequest` 请求 FIFO 公平仲裁（禁止刚完工人插队）。
- **S6（人机时间线分离）**：引入设备自主过程 `AutonomousProcess`（`2t 人工启动 + 6t 自动运行`）；人员于 `t=2` 释放空闲、设备于 `[2,8)` 独立完成并释放、自动阶段拒绝中断（`AutonomousRunNotInterruptible`）。
- **UI1（RimWorld 启发式空间 HUD、60-FPS 动画与纯程序化 2.5D 美术）**：在零第三方贴图版权风险且完全不改动 `sim-core` 确定性内核的前提下，以真实逆向 RimWorld `1.7.5028` 24 份渲染/UI 源码为基础，实装 `PawnTweener` 子刻度连续插值与弹簧平滑、`Rot4` 朝向与工作倾身、`Graphic_Linked` 4-bit 连通 2.5D 洁净室墙体/气闸门/三联试剂转盘与实时波形示波检查台、`Fleck` 微粒、顶部 `ColonistBar`、左下 `InspectPane + ITab`、矢量图标 `Gizmo` 方格阵列、交互平移缩放镜头与右下 `TimeControls`。
- 尚未进入阶段：**`S7`（中途保存与重放）** 至 `S10`（双设备两道工序）及后续扩展积木。

## 快速启动与验证

### 桌面客户端（原生 OpenGL / macOS Metal）
```sh
cargo run --release --locked -p sim-app --bin pd-world
```
Windows 便携工具链环境下使用 `.\scripts\dev-run.cmd cargo build --release --locked -p sim-app --bin pd-world`。

### 浏览器客户端（WebGL2 + WASM）
```sh
npm --prefix web run build:wasm
npm --prefix web run build
python3 -m http.server 8000 --bind 127.0.0.1 --directory web/dist
```
浏览器访问 [http://127.0.0.1:8000/](http://127.0.0.1:8000/)（须经静态 HTTP 服务提供 `.wasm`，不支持直接双击 `file://`）。

### 无界面 CLI
```sh
cargo run --release --locked -p sim-cli -- validate scenarios/s6_autonomous_check.json
cargo run --release --locked -p sim-cli -- run scenarios/s6_autonomous_check.json --until-tick 8
cargo run --release --locked -p sim-cli -- run scenarios/s5_two_workers_contention.json --until-tick 8
cargo run --release --locked -p sim-cli -- run scenarios/s3_sequential_queue.json --until-tick 8
```

### 全量测试与源码研究 Harness
```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings
cargo test --workspace --locked
npm --prefix web run check
npm --prefix web test
npm --prefix web run test:e2e
python scripts/research/verify-rimworld-1.7-local.py
```

## 仓库结构

| 路径 | 职责 |
| --- | --- |
| [crates/sim-core](crates/sim-core/) | 纯 Rust 确定性内核（时钟、`Job/JobDriver/Toil/PawnPather`、BFS 寻路、任务队列、取消、`ReservationManager`、自主设备过程） |
| [crates/sim-app](crates/sim-app/) | 统一 `egui/eframe` 桌面 / WebGL2 客户端（2.5D 洁净室程序化美术、`PawnTweener` 60-FPS 动画、`ColonistBar`/`InspectPane`/`Gizmo`/`TimeControls` 空间 HUD 与 `S1–S6` 预设） |
| [crates/sim-cli](crates/sim-cli/) | 无界面场景校验与确定性推进 CLI（含 `--commands-json` 时序命令回归） |
| [crates/sim-wasm](crates/sim-wasm/) | 无头 `WasmWorld` 绑定（支持 `apply_command_json` 与跨端摘要一致性校验） |
| [web](web/) | 浏览器 WebGL2 宿主、`WorldClient` 与 Node/E2E 对齐测试 |
| [scenarios](scenarios/) | `S1–S6` 微世界场景剧本（`s1`–`s6` 共 9 份校验场景 JSON） |
| [scripts/research](scripts/research/) | 仓库外 ILSpy 反编译、符号/XML Def 索引检索与 SHA-256 指纹校验 |
| [docs](docs/) | 五步研究工作流、[S1–S6 阶段卡规格](docs/stages/)、实测记录与 `legacy-v0.4` 归档 |

## License

项目许可证尚未确定。[第三方依赖与来源说明](THIRD_PARTY.md)。
