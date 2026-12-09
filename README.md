# PD World

**A deterministic, spatial laboratory simulation world for AI4Lab.**

面向 AI4Lab 的 Rust 实验室仿真世界：在同一时空中表达人员、设备、物料、房间、资源竞争和工艺执行，使人、智能体与优化算法能够在可观察、可重放的环境中研究实验室运作。

当前为研究与工程原型（S1–S16 + UI1–UI3），不是经验证的真实实验室数字孪生、GMP 生产控制软件或已完成的自主科研平台。现有实现含 TaskGraph、SOP 与中央派工；下一步拟将客观实体机制与工作流/管理策略进一步解耦，使无 TaskGraph 的物理操作也能运行。PD、CRO、NPP、生产等特定组织方式是未来的扩展，而非物理内核必须采用的管理模式。

## 当前能力

| 领域 | 已实现的原型机制 |
| --- | --- |
| 时间与空间 | 整数 tick、格网、多格设备及操作位、确定性 A*、加权门通行、静态房间拓扑 |
| 人员 | 技能位掩码、岗位、班次、多人协作、注意力、托盘搬运、更衣与疲劳的简化模型 |
| 设备与物料 | 人机时间线分离、自动运行、并行/串行批、清洗换型、样品位置、试剂守恒、输出阻塞、冷链暴露 |
| 工作流与派工 | 层次 TaskGraph、四类 GPR 与时间窗、SOP/批次订单、Utility/FIFO/FixedOrder、抢占恢复、资源租约 |
| 验证 | V3 快照、命令重放、状态不变量、golden 回归、CLI/WASM 对照 |
| 界面 | 原生与 WebGL2 共用 Rust 2.5D 画布、HUD、任务 DAG、场景布局编辑器 |

详细实现范围、已知限制和下一步：[当前进度](docs/status.md) · [架构契约](docs/architecture.md) · [验证记录](docs/verification.md)。完整资质/熟练度、真正的气闸互锁与容量竞争、设备能力体系、科学实验结果模型和外部 Agent/BO 闭环仍待实现。

## 快速启动

在仓库根目录执行。安装 Rust/rustup（版本及目标由 `rust-toolchain.toml` 固定）；浏览器构建还需 Node.js、npm 和与 manifest 匹配的 wasm-bindgen CLI。完整环境与 Windows 便携工具链说明见 [开发指南](docs/development.md)。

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
cargo run --release --locked -p sim-cli -- run scenarios/s10_downstream_backpressure.json --until-tick 45
cargo run --release --locked -p sim-cli -- run scenarios/s7_save_restore.json --until-tick 4 --save-snapshot tmp_snap.json
cargo run --release --locked -p sim-cli -- run --load-snapshot tmp_snap.json --until-tick 20
```

### 车间地图

在桌面或 Web 界面打开“车间地图”，查看、移动与新增工位、调整墙门、保存/导入/导出布局，或从编辑后的场景重新启动模拟。内置 NIBRT 参考布局包含整厂版本和带独立 G032 展厅的游戏合图；二者是示意性模拟场景，不是测绘图或正式设施数字孪生。参见 [UI3 阶段卡](docs/stages/UI3-facility-map-editor.md) 与 [来源及许可边界](THIRD_PARTY.md)。

## 工程结构

| 路径 | 职责 |
| --- | --- |
| [`crates/sim-core`](crates/sim-core/) | 确定性世界内核、实体状态、空间、工作执行、当前工作流和调度机制 |
| [`crates/sim-app`](crates/sim-app/) | 原生/浏览器共用 eframe/egui 客户端、程序化美术、HUD、地图编辑器 |
| [`crates/sim-cli`](crates/sim-cli/) | 场景校验、无头推进、命令与快照 |
| [`crates/sim-wasm`](crates/sim-wasm/) | WASM 世界接口与跨端验证 |
| [`web`](web/) | Web 宿主、构建与跨端测试 |
| [`scenarios`](scenarios/) | 渐进小世界、组合场景和参考布局 JSON |
| [`docs`](docs/README.md) | 当前状态、架构、开发/验证指南、阶段规格与历史档案 |
| [`scripts/research`](scripts/research/) / [`research`](research/) | 本地机制研究工具、来源与证据指纹锁 |

## 开发与研究

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python scripts/check-architecture.py --enforce
npm --prefix web run check
npm --prefix web test
```

遵循 [AGENTS.md](AGENTS.md) 与 [五步研究工作流](docs/research/workflow.md)：先明确一个最小机制问题，核实参考证据，写出独立设计与手算反例，再实现、验证并停步 review。RimWorld 的本地版本证据锁只记录指纹和机制研究；运行 PD World 不需要安装 RimWorld。Factorio、Oxygen Not Included 等参考尚未建立同等深度的源码证据链。历史重建基线保留于 `legacy-v0.4` 标签（`ed6a30a`）。

## License

本项目可授权的原创软件与文档采用 [Apache License 2.0](LICENSE)（SPDX: `Apache-2.0`）。允许商业使用、修改、再分发及独立扩展，须遵守原协议的通知、修改标注等条件。第三方代码、字体、游戏或设施参考内容仍受各自权利约束；本项目不授予未持有的第三方权利。参见 [NOTICE](NOTICE) 和 [THIRD_PARTY.md](THIRD_PARTY.md)。
