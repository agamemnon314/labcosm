# PD World

**A deterministic, spatial laboratory simulation world for AI4Lab.**

面向 AI4Lab 的 Rust 实验室仿真世界：在同一时空中表达人员、设备、物料、房间、资源竞争和工艺执行，使人、智能体与优化算法能够在可观察、可重放的环境中研究实验室运作。

**Physical World Core v1** 覆盖 S1–S20.9 和 UI1–UI4，使用 `SNAPSHOT_SCHEMA_V7`。[S20.9 验收](docs/stages/S20.9-acceptance.md)给出七台设备持续周转的实测结果，正式版本以 `physical-core-v1.0.0` 标签为准。

客观物理世界内核（空间、人、机、料、环、具身动作 `PhysicalAction`、环境扰动 `WorldIntervention`、三层准入规则与局部感官投影 `WorkerObservation`）已与可选上层 `WorkflowRuntime`（`TaskGraph`、SOP 与中央派工）彻底解耦。`World::new_physical_only`、`sim-cli --physical-only` 与 `WasmWorld.physical_only` 可完全不挂载工作流独立运行。PD、CRO、NPP、生产等特定组织方式是上层客户端策略，而非物理内核的必选假设。本原型仍不是经验证的真实实验室数字孪生、GMP 生产控制软件或已完成的自主科研平台。

## 当前能力

| 领域 | 已实现的原型机制 |
| --- | --- |
| 时间与空间 | 整数 tick、格网、多格设备及操作位、确定性 A*、多房间洁净分区、互锁气闸与让行位 |
| 人员与资质 | 技能位掩码、岗位角色、班次、多人协同、师徒培训与独立考核授权、熟练度、更衣与疲劳滞回 |
| 设备与物料 | 人机时间线分离、自动运行、并行/串行批、CIP 清洗、故障维修与断供、主动房间冷链/洁净保护、样品与多品试剂守恒 |
| 三层规则与局部观察 | 自然规律（恒定强制）/ 制度安全（`InstitutionProfile`）/ 排班策略（`SchedulePolicy`）分层、`WorldIntervention` 隔离与局部 `WorkerObservation` |
| 可选工作流客户端 | 可选 `Option<Box<WorkflowRuntime>>`：层次 `TaskGraph`、四类 GPR 与时间窗、SOP/批次订单、`Utility/FIFO/FixedOrder`、事件游标结算 |
| 验证与 CI | `SNAPSHOT_SCHEMA_V7`、命令重放、NIBRT 多套件模糊/压测、Golden 回归、架构静态守卫（`R1–R4`）、GitHub Actions 跨端 CI |
| 界面 | 原生与 WebGL2 共用 Rust 2.5D 诊断功能美术、物理事件流、手动物理操作面板、交互式任务 DAG、车间地图编辑器 |

详细实现范围、已知限制与基线详情：[当前进度](docs/status.md) · [架构契约](docs/architecture.md) · [验证记录](docs/verification.md)。真实科学实验结果/测量模型、连续流体/压差 CFD、BO/外部 Agent 训练闭环及通用 Mod 插件 ABI 不在 **Physical World Core v1** 范围内。

## 快速启动

在仓库根目录执行。安装 Rust/rustup（版本及目标由 `rust-toolchain.toml` 固定）；浏览器构建还需 Node.js、npm 和与 manifest 匹配的 `wasm-bindgen-cli`。完整环境与 Windows 便携工具链说明见 [开发指南](docs/development.md)。

### 桌面

```sh
cargo run --release --locked -p sim-app --bin pd-world
```

### 浏览器

```sh
npm --prefix web ci
npm --prefix web run build:wasm
npm --prefix web run build
python3 -m http.server 8000 --bind 127.0.0.1 --directory web/dist
```

打开 [http://127.0.0.1:8000/](http://127.0.0.1:8000/)。不要用 `file://` 直接打开。Web 构建可能复制宿主机字体；本地预览不代表可公开再分发，见 [第三方说明](THIRD_PARTY.md)。

### 无头 CLI

```sh
cargo run --release --locked -p sim-cli -- validate scenarios/s16_gowning_and_fatigue_lab.json
cargo run --release --locked -p sim-cli -- run scenarios/s17_physical.json --physical-only --until-tick 12
cargo run --release --locked -p sim-cli -- run scenarios/s7_save_restore.json --until-tick 4 --save-snapshot tmp_snap.json
cargo run --release --locked -p sim-cli -- run --load-snapshot tmp_snap.json --until-tick 20
```

### 车间地图

在桌面或 Web 界面打开“车间地图”，查看、移动与新增工位、调整墙门、保存/导入/导出布局，或从编辑后的场景重新启动模拟。内置 NIBRT 参考布局包含整厂版本（`58×50`）和带独立 G032 展厅的游戏合图（`80×50`）；二者是示意性模拟场景，不是测绘图或正式设施数字孪生。参见 [UI3 阶段卡](docs/stages/UI3-facility-map-editor.md) 与 [来源及许可边界](THIRD_PARTY.md)。

## 工程结构

| 路径 | 职责 |
| --- | --- |
| [`crates/sim-core`](crates/sim-core/) | 确定性物理世界内核、5M1E 实体状态、三层准入与可选 `WorkflowRuntime` 客户端 |
| [`crates/sim-app`](crates/sim-app/) | 原生/浏览器共用 eframe/egui 客户端、2.5D 诊断美术、HUD、物理操作面板、地图编辑器 |
| [`crates/sim-cli`](crates/sim-cli/) | 场景校验、纯物理/工作流无头推进、命令与快照 |
| [`crates/sim-wasm`](crates/sim-wasm/) | WASM 世界接口（含 `physical_only` / `default_s17` / `default_s20`）与跨端验证 |
| [`web`](web/) | Web 宿主、构建与跨端测试 |
| [`scenarios`](scenarios/) | 渐进小世界、组合场景和参考布局 JSON |
| [`docs`](docs/README.md) | 当前状态、架构、开发/验证指南、阶段规格与历史档案 |
| [`scripts/research`](scripts/research/) / [`research`](research/) | 本地机制研究工具、物理边界单测与证据指纹锁 |
| [`.github/workflows/ci.yml`](.github/workflows/ci.yml) | Rust / WASM / Web / `R1–R4` 静态守卫自动化 CI |

## 开发与研究

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python3 scripts/check-architecture.py --enforce
python3 scripts/research/test-physical-architecture.py
npm --prefix web run check
npm --prefix web test
```

遵循 [AGENTS.md](AGENTS.md) 与 [五步研究工作流](docs/research/workflow.md)：先明确一个最小机制问题，核实参考证据，写出独立设计与手算反例，再实现、验证并停步 review。RimWorld 的本地版本证据锁只记录指纹和机制研究；运行 PD World 不需要安装 RimWorld。Factorio、Oxygen Not Included 等参考尚未建立同等深度的源码证据链。历史重建基线保留于 `legacy-v0.4` 标签（`ed6a30a`）。

## License

本项目可授权的原创软件与文档采用 [Apache License 2.0](LICENSE)（SPDX: `Apache-2.0`）。允许商业使用、修改、再分发及独立扩展，须遵守原协议的通知、修改标注等条件。第三方代码、字体、游戏或设施参考内容仍受各自权利约束；本项目不授予未持有的第三方权利。参见 [NOTICE](NOTICE) 和 [THIRD_PARTY.md](THIRD_PARTY.md)。
