# 开发指南

适用于从零重建架构的四 crate Rust workspace（当前阶段 **S1–S6**）。Windows 便携工具链环境下命令前加 `.\scripts\dev-run.cmd`。

## 工具链

- Rust：`1.100.1`（锁定于 [rust-toolchain.toml](../rust-toolchain.toml)，含 `rustfmt`、`clippy` 与 `wasm32-unknown-unknown` target）。
- Web：Node.js `>= 24`、npm `>= 11`、`wasm-bindgen-cli` `0.2.130`。
- 本地逆向 Harness（Windows）：`Microsoft.NETCore.App 8.0.21`（`dotnet`）、Python `3.13+`，仓库外 `C:\Users\agame\Documents\Codex\tools\ilspy\`（`ILSpy GUI` + `ilspycmd`）。

## 阶段研究工作流（每个新阶段必走）

```powershell
# 首次或更新反编译输出（仓库外）：
powershell -ExecutionPolicy Bypass -File scripts/research/decompile-rimworld-local.ps1
python scripts/research/rw_harness.py index

# 按阶段最小问题定向查询 C# / XML Def：
python scripts/research/rw_harness.py find-type Pawn_JobTracker
python scripts/research/rw_harness.py show-method Verse.AI.Pawn_JobTracker StartJob
python scripts/research/rw_harness.py show-def JobDef Wait

# 锁入当前阶段实际核对的文件指纹并校验：
python scripts/research/rw_harness.py lock-stage --stage S1 --entry "decompiled:Verse.AI/JobDriver.cs" --symbols "JobDriver.DriverTick"
python scripts/research/verify-rimworld-1.7-local.py
```

## 桌面、WebGL2 与 CLI 运行命令

```sh
# 原生桌面端（Windows / macOS / Linux）
cargo run --release --locked -p sim-app --bin pd-world
cargo build --release --locked -p sim-app --bin pd-world

# 无头 CLI
cargo run --release --locked -p sim-cli -- validate scenarios/s1_manual_check.json
cargo run --release --locked -p sim-cli -- run scenarios/s1_manual_check.json --start --until-tick 5

# 浏览器 WebGL2 客户端
npm --prefix web run build:wasm
npm --prefix web run build
python3 -m http.server 8000 --bind 127.0.0.1 --directory web/dist
```

## 全量自动化验证

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked -p sim-cli -p sim-app
npm --prefix web run build:wasm
npm --prefix web run check
npm --prefix web run build
npm --prefix web test
npm --prefix web run test:e2e
python scripts/research/verify-rimworld-1.7-local.py
```
