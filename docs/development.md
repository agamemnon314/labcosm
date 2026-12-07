# 开发指南

适用于当前四 crate Rust workspace（v0.4）。以下命令均从仓库根目录运行，除非另有说明。

## 工具链

- Rust 及 Cargo：由根目录 [rust-toolchain.toml](../rust-toolchain.toml) 锁定为 1.100.1，包含 rustfmt、Clippy、rust-analyzer 和 wasm32-unknown-unknown target。建议通过 rustup 管理。
- 桌面：需要系统对应的 Rust 原生链接器及图形/窗口系统依赖。客户端基于 eframe/egui + glow；Linux 启用了 X11 与 Wayland。具体系统依赖随平台而异。
- Web：Node.js >= 24、npm >= 11、Python >= 3.10；wasm-bindgen-cli 0.2.130（与 Rust crate 同版）。
- 依赖使用 Cargo.lock 和 web/package-lock.json 锁定；不要随意升级工具链或改变引擎语义。

Windows 现有便携工具链是可选的本地环境，而非仓库构建前提。仅当工具位于仓库相对路径 `../../tools/pd-world` 时，才使用 `dev.cmd` 打开开发终端或执行 `.\dev.cmd check`；也可运行 `.\scripts\dev-run.cmd cargo test --workspace --locked`。其他机器直接使用自己的工具链即可。

## 桌面与浏览器

```sh
cargo run --release --locked -p sim-app --bin pd-world
cargo build --release --locked -p sim-app --bin pd-world
```

程序位于 target/release/，不提交构建后的可执行文件。场景与 AI Demo 轨迹内置于应用；浏览器端使用 localStorage 与文件导入导出，原生端本地保存的剧本在 Windows/Linux 位于可执行文件同级 `saved_scenarios/`，在 macOS 位于 `~/Library/Application Support/pd-world/saved_scenarios/`（均可通过 `PD_WORLD_DATA_DIR` 覆盖）。

macOS 下默认使用 Metal（wgpu）后端，支持 Retina、触控板双指捏合/平滑缩放、`H` 键视角居中及 `Ctrl + 左键` 等价右键；如需调试回退 OpenGL，可设置 `PD_WORLD_RENDERER=glow`。打包原生 `.app` 应用包（无需管理员权限）：

```sh
./scripts/package-macos-app.sh
open "target/release/bundle/PD Lab World.app"
```

```sh
cargo install wasm-bindgen-cli --version 0.2.130 --locked
npm --prefix web ci
npm --prefix web run build:wasm
npm --prefix web run build
python3 -m http.server 8000 --bind 127.0.0.1 --directory web/dist
```

浏览器访问 http://127.0.0.1:8000/。服务端应以 application/wasm 提供 WASM。web/dist/ 包含构建后的 JS、WASM、CSS、场景和命令夹具；运行时不依赖外部 CDN。

构建脚本会从 PD_WORLD_FONT 或系统候选路径寻找中文字体，并复制至 web/dist/fonts/cjk-ui.ttf；缺少字体时可能只能使用内置 ASCII 字形。分发 Web 构建之前，应显式指定允许再分发的字体并履行对应许可要求，不要默认系统字体可以再分发。见[第三方说明](../THIRD_PARTY.md)。

## 无界面 CLI

```sh
cargo run --release --locked -p sim-cli -- validate scenarios/pd_campus_v3.json
cargo run --release --locked -p sim-cli -- run scenarios/pd_baseline.json --until-ms 86400000
cargo run --release --locked -p sim-cli -- run scenarios/blocked_analysis.json --until-ms 7200000 --out artifacts/checkpoint.json --snapshot-out artifacts/world.snapshot.json
cargo run --release --locked -p sim-cli -- verify-snapshot artifacts/world.snapshot.json
cargo run --release --locked -p sim-cli -- replay scenarios/pd_baseline.json fixtures/commands/fault_recovery.json --until-ms 86400000 --out artifacts/replay.json
cargo run --release --locked -p sim-cli -- compare artifacts/world.snapshot.json fixtures/commands/branch_a.json fixtures/commands/branch_b.json --until-ms 86400000 --out artifacts/comparison.json
cargo run --release --locked -p sim-cli -- benchmark --out artifacts/benchmarks.json
```

输出时间单位为整数模拟毫秒；启用 day_cycle 的场景另有游戏时钟换算。

## Agent 会话

```sh
cargo build --release --locked -p sim-cli
node scripts/demo-heuristic-agent.mjs
cargo run --release --locked -p sim-cli -- agent-session scenarios/pd_campus_v3.json --record-out artifacts/agent_log.json
```

通过 stdin/stdout 交换 JSON Lines。示例请求：

```json
{"op":"observe"}
{"op":"legal_actions"}
{"op":"fork_rollout","commands":[],"horizon_delta_ms":900000}
{"op":"step_until","until_ms":60000}
{"op":"export_log"}
{"op":"quit"}
```

另支持 act、step_next_event、reset。以 [CLI 实现](../crates/sim-cli/src/main.rs)、[Command 类型](../crates/sim-core/src/commands.rs)及[Agent 类型](../crates/sim-core/src/agent.rs)为准。

演示脚本会重写 fixtures/commands/agent_campus_v3_demo.json；运行后检查 diff，不要无意提交夹具变化。默认只授予 AgentPolicy 权限，不允许导演类命令。分支推演不会修改原世界。

## 验证

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo check -p sim-wasm --target wasm32-unknown-unknown --locked
cargo clippy -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings
cargo build --release --locked -p sim-cli
npm --prefix web ci
npm --prefix web run build:wasm
npm --prefix web run check
npm --prefix web run test
npm --prefix web run build
npm --prefix web run test:e2e
```

Web 一致性测试需要预先构建 native sim-cli 和 WASM；test:e2e 需要 web/dist。浏览器实际交互仍应进行人工走查。已有结果见[验收记录](verification.md)和[性能基准](benchmarks.md)，不是每次提交的自动认证。

## 协作约定

- 在分支中开发并通过 PR 说明变更、测试结果和未验证项目。
- 业务规则放在 sim-core，UI 和绑定层不复制模拟状态。
- 改变时间、事件、资源生命周期或快照语义时，补充验收用例并核对历史 hash；必要时显式升级兼容协议。
- 不提交 target/、web/dist/、web/pkg*/、node_modules/、本地存档、构建产物或凭据。
- 新增第三方代码或资产前明确来源与许可。许可证决定由项目负责人作出。
