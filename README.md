# PD World（从零重建版 · 当前阶段 S2）

**基于 RimWorld `1.7.5028 rev893` 真实机制逆向、采用五步 Reference Research Harness 按阶段从零重建的工艺开发实验室仿真世界。**

旧版（`v0.4` / 引擎 `0.3.0`）已于提交 `ed6a30a` 打标签 **`legacy-v0.4`** 完整归档，现行主干采用“每阶段只啃一个最小问题、真源码追踪、最小真结构、先手算后写代码”的渐进小世界路线（见 [S1 阶段规格](docs/stages/S1-single-manual-work.md)、[S2 阶段规格](docs/stages/S2-walk-to-station.md) 与 [研究驱动工作流](docs/research/workflow.md)）。

## 当前已实装范围（S0 + S1 + S2）

- **S0（洁净重建基线）**：主干已清空旧模拟与旧 UI，保留多端统一编译骨架（Windows / macOS / Linux 原生 `eframe` + 浏览器 WebGL2 WASM + 无头 CLI + `sim-wasm`）。
- **S1（一个人在设备旁完成一次固定时长人工检查）**：
  - 确定性整数 Tick 时钟（`SimTick` + `TickManager`，默认 `1 tick = 1s`，暂停严格隔绝现实时间流逝）；
  - 对齐 RimWorld 1.7 `JobMaker / Job / JobDriver / Toil (Delay) / CleanupCurrentJob` 的最小真结构与统一终结清理路径；
  - 严格按半开区间 `[start, start + duration)` 完成并释放人员与设备。
- **S2（从房间另一端走到同一台设备）**：
  - 设备占地（`footprint_pos`，不可穿过）与人员操作位（`interaction_pos`，对照 `ThingDef.hasInteractionCell` / `GenPath.ResolvePathMode`）严格分离；
  - `ToilCompleteMode::PatherArrival`（`goto_interaction`）+ `PawnPather` + 4 邻域等权静态 BFS（绕开 `"墙体"` 障碍与设备占地）；
  - 通过 `toil_started_tick` 严格保证半开区间叠加 `[0, walk) + [walk, walk + duration)`（如 3 步直行 + 5 tick 检查 → `t=8`，5 步绕障 → `t=10`，0 步原地 S1 保持 `t=5`）；
  - 接单前可达性校验拒绝围死/不可达操作位（`RejectReason::UnreachableInteractionPos`），零占用泄漏、绝不穿墙。
- 尚未进入阶段：**`S3`（连续完成 3 项人工任务）** 至 `S10` 及后续积木按后续执行卡逐关解锁。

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
cargo run --release --locked -p sim-cli -- validate scenarios/s2_walk_to_station.json
cargo run --release --locked -p sim-cli -- run scenarios/s2_walk_to_station.json --start --until-tick 8
cargo run --release --locked -p sim-cli -- run scenarios/s2_detour_obstacle.json --start --until-tick 10
cargo run --release --locked -p sim-cli -- run scenarios/s2_unreachable.json --start --until-tick 10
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
| [crates/sim-core](crates/sim-core/) | 纯 Rust 确定性内核（时钟、`Job/JobDriver/Toil/PawnPather`、BFS 空间寻路与统一清理） |
| [crates/sim-app](crates/sim-app/) | 统一 `egui/eframe` 桌面 / WebGL2 客户端（含 S1/S2 预设切换、障碍、路径折线与检查器） |
| [crates/sim-cli](crates/sim-cli/) | 无界面场景校验与确定性推进 CLI |
| [crates/sim-wasm](crates/sim-wasm/) | 无头 `WasmWorld` 绑定（跨端数值一致性测试） |
| [web](web/) | 浏览器 WebGL2 宿主、`WorldClient` 与 Node/E2E 对齐测试 |
| [scenarios](scenarios/) | S1 与 S2 微世界场景剧本（`s1_manual_check.json`、`s2_walk_to_station.json`、`s2_detour_obstacle.json`、`s2_unreachable.json`） |
| [scripts/research](scripts/research/) | 仓库外 ILSpy 反编译、符号/XML Def 索引检索与 SHA-256 指纹校验 |
| [docs](docs/) | 五步研究工作流、[S1](docs/stages/S1-single-manual-work.md) / [S2](docs/stages/S2-walk-to-station.md) 阶段卡、实测记录与 `legacy-v0.4` 归档 |

## License

项目许可证尚未确定。[第三方依赖与来源说明](THIRD_PARTY.md)。
