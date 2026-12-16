# 开发指南

[文档目录](README.md) · [第一次运行](getting-started.md) · [架构与模块](world.md#从界面到内核) · [验证记录](verification.md)

这里记录当前 Rust 工作区和 Web 构建方式。开发规则见 [AGENTS.md](../AGENTS.md)。Windows 便携工具链环境下，Cargo、Node 与 npm 命令可加 `.\scripts\dev-run.cmd` 前缀。

## 工具链

- Rust：`1.100.1`（锁定于 [rust-toolchain.toml](../rust-toolchain.toml)，含 `rustfmt`、`clippy` 与 `wasm32-unknown-unknown` target）。
- Web：Node.js `>= 24`、npm `>= 11`、`wasm-bindgen-cli` `0.2.130`。

## 桌面、WebGL2 与 CLI 运行命令

```sh
# 原生桌面端（Windows / macOS / Linux）
cargo run --release --locked -p sim-app --bin labcosm
cargo build --release --locked -p sim-app --bin labcosm

# macOS 应用包：target/release/bundle/Labcosm.app
# bash scripts/package-macos-app.sh

# 无头 CLI（完整工作流 / 纯物理世界）
cargo run --release --locked -p sim-cli -- validate scenarios/s1_manual_check.json
cargo run --release --locked -p sim-cli -- run scenarios/s17_physical.json --physical-only --until-tick 12

# NIBRT 多套件 5,000 拍单世界基准
cargo run --release --locked -p sim-core --example facility_stress_bench

# 浏览器 WebGL2 客户端
npm --prefix web ci
npm --prefix web run build:wasm
npm --prefix web run build
python3 -m http.server 8000 --bind 127.0.0.1 --directory web/dist
```

## 无头实验

在根目录运行以下命令。第一项构建宿主，第二项覆盖共享工位的三组回归，第三项运行旧版单步班次。完整协议与交互格式见[无头班次](shift.md)。

```sh
cargo build --locked -p sim-cli
cargo test --locked -p sim-cli --test operations
cargo run --locked -p sim-cli -- shift scenarios/shifts/team.json team-trace.json
```

## 经营回放与练习

[经营挑战](campaign.md)使用已录制的管理命令重建现场。用 `cargo test --locked -p sim-app --lib replay_agrees_with_campaign` 检查命令重放。桌面截图使用 `--smoke-screenshot artifacts/campaign --smoke-preset campaign`，查看 AI 开发记录则把预设改为 `campaign-detail`。

经营练习见[接口与边界](operations.md)。运行 `cargo test --locked -p sim-operations` 和 `python3 scripts/check-operations.py`，原生截图预设为 `--smoke-screenshot artifacts/operations --smoke-preset operations`。Web 使用相同主菜单入口。

## 全量自动化验证（与 `.github/workflows/ci.yml` 对齐）

普通改动运行受影响的检查。下列 Web 端到端测试使用本机 Chrome 与 Playwright Core，可沿用已有的 `PD_MAP_PLAYWRIGHT`（指向已安装的 Playwright 或 Playwright Core 模块目录）。全新环境在 `npm --prefix web ci` 后可运行 `npm --prefix web install --no-save --ignore-scripts --no-package-lock playwright-core@1.62.1`。Windows 便携启动脚本也能复用本机 Codex 已安装的驱动。CI 将驱动装入临时目录。驱动不参与产品打包。

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p sim-core -p sim-wasm -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings
cargo clippy -p sim-wasm --target wasm32-unknown-unknown --all-targets --locked -- -D warnings
cargo test --workspace --locked
python3 scripts/check-architecture.py --enforce
python3 scripts/research/test-physical-architecture.py
python3 scripts/check-tracked-assets.py
python3 scripts/test-tracked-assets.py
python3 scripts/check-facility-load.py
cargo build --release --locked -p sim-cli -p sim-app
npm --prefix web ci
npm --prefix web run build:wasm
npm --prefix web run check
npm --prefix web run build
npm --prefix web test
npm --prefix web run test:e2e
```

## 借鉴或核实 RimWorld 机制时的研究命令

- 本地逆向 Harness（Windows）：`Microsoft.NETCore.App 8.0.21`（`dotnet`）、Python `3.13+`，安装在仓库外的 `ILSpy GUI` + `ilspycmd`；具体路径按本机脚本参数配置。

运行和普通贡献不要求安装 RimWorld。仅在有权访问本地游戏并开展源码机制研究时运行下述 Harness。不可提交游戏本体、反编译源码和临时探针。工具链版本以 manifest 与脚本实际值为准。

[参考研究流程](research/workflow.md)说明如何记录来源、核实行为和区分独立设计。

```powershell
# 首次或更新反编译输出（仓库外）：
powershell -ExecutionPolicy Bypass -File scripts/research/decompile-rimworld-local.ps1
python scripts/research/rw_harness.py index

# 按阶段最小问题定向查询 C# / XML Def：
python scripts/research/rw_harness.py find-type Pawn_JobTracker
python scripts/research/rw_harness.py show-method Verse.AI.Pawn_JobTracker StartJob
python scripts/research/rw_harness.py show-def JobDef Wait

# 以下以历史 S1 为命令示例；实际执行时替换为正在核对的阶段与方法：
python scripts/research/rw_harness.py lock-stage --stage S1 --entry "decompiled:Verse.AI/JobDriver.cs" --symbols "JobDriver.DriverTick"
python scripts/research/verify-rimworld-1.7-local.py
```

仅在本地专有研究资料齐备时运行：

```sh
python3 scripts/research/verify-rimworld-1.7-local.py
```

## 分发前检查

Workspace 当前 `publish = false`，Web 包仍为 `private: true`，开源许可不等于发布到包注册表。发布二进制或 Web dist 前，核对实际依赖及通知、宿主字体许可、NIBRT 参考布局权利，并随产物包含适用的 LICENSE/NOTICE。参见 [第三方说明](../THIRD_PARTY.md)。
