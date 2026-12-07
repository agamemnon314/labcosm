# PD World（从零重建版 · 当前阶段 S1）

**基于 RimWorld `1.7.5028 rev893` 真实机制逆向、采用五步 Reference Research Harness 按阶段从零重建的工艺开发实验室仿真世界。**

旧版（`v0.4` / 引擎 `0.3.0`）已于提交 `ed6a30a` 打标签 **`legacy-v0.4`** 完整归档，现行主干采用“每阶段只啃一个最小问题、真源码追踪、最小真结构、先手算后写代码”的渐进小世界路线（见 [S1 阶段规格](docs/stages/S1-single-manual-work.md) 与 [研究驱动工作流](docs/research/workflow.md)）。

## 当前已实装范围（S0 + S1）

- **S0（洁净重建基线）**：主干已清空旧模拟与旧 UI，保留多端统一编译空壳（Windows / macOS / Linux 原生 `eframe` + 浏览器 WebGL2 WASM + 无头 CLI + `sim-wasm`）。
- **S1（一个人在设备旁完成一次固定时长人工检查）**：
  - 确定性整数 Tick 时钟（`SimTick` + `TickManager`，默认 `1 tick = 1s`，暂停严格隔绝现实时间流逝）；
  - 对齐 RimWorld 1.7 `JobMaker / Job / JobDriver / Toil (Delay) / CleanupCurrentJob` 的最小真结构与统一终结清理路径；
  - 固定 `8×6` 房间、`1` 名人员在操作位、`1` 台容量为 `1` 的设备、可配置检查时长（默认 `5` ticks，拒绝硬编码），严格按半开区间 `[start, start + duration)` 完成一次并同时释放人员与设备。
- 尚未进入阶段：`S2`（行走寻路）至 `S10`（双设备两道工序）及后续积木按后续执行卡逐关解锁。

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
cargo run --release --locked -p sim-cli -- validate scenarios/s1_manual_check.json
cargo run --release --locked -p sim-cli -- run scenarios/s1_manual_check.json --start --until-tick 5
cargo run --release --locked -p sim-cli -- run scenarios/s1_manual_check.json --start --duration-ticks 7 --until-tick 7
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
| [crates/sim-core](crates/sim-core/) | 纯 Rust 确定性内核（当前实现 S1 时钟、`Job/JobDriver/Toil` 与统一清理） |
| [crates/sim-app](crates/sim-app/) | 统一 `egui/eframe` 桌面 / WebGL2 客户端（含薄平台适配层 `platform/{native, web}`） |
| [crates/sim-cli](crates/sim-cli/) | 无界面场景校验与确定性推进 CLI |
| [crates/sim-wasm](crates/sim-wasm/) | 无头 `WasmWorld` 绑定（跨端数值一致性测试） |
| [web](web/) | 浏览器 WebGL2 宿主、`WorldClient` 与 Node/E2E 对齐测试 |
| [scenarios](scenarios/) | 当前阶段场景（`s1_manual_check.json`） |
| [scripts/research](scripts/research/) | 仓库外 ILSpy 反编译、符号/XML Def 索引检索与 SHA-256 指纹校验 |
| [docs](docs/) | 五步研究工作流、[阶段卡规格](docs/stages/S1-single-manual-work.md)、实测记录与 `legacy-v0.4` 归档 |

## License

项目许可证尚未确定。[第三方依赖与来源说明](THIRD_PARTY.md)。
