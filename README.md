# PD Lab World

**一个面向人类玩家与 AI 智能体的工艺开发实验室模拟世界。**

PD Lab World 受到 RimWorld 和 Factorio 的启发，将实验室中的人员、设备、样品、物料和实验工序建模为一个可交互的离散事件世界。玩家通过制定运营策略来管理实验室；外部智能体可以使用同样的运营动作进行观察、决策和评估。

项目目前聚焦于实验室运营仿真与可复现的策略实验，而非真实生化过程或自主科学发现。

## 核心能力

- **实验室模拟**：人员寻路、样品搬运、多阶段工艺、资源预约、设备清洁、故障恢复及上下游阻塞。
- **园区运营**：房间布局、跨天排班、人员需求、库存补给、备用设备和常驻运营策略。
- **人员自治与任务管理**：组合行为树、按人扫描的 WorkGiver、可保存的任务步骤、FIFO 待办与安全中断；自主接活、集中匹配和指派遵守共同的身体、考勤和资源边界。
- **场景编辑**：可配置的实验室布局、人员、工艺和预定事件；运营权限与导演模式分离。
- **可复现推演**：确定性事件队列、完整快照、命令重放、分支比较与状态哈希。
- **Agent 接口**：通过 JSON Lines 协议观察世界、查询合法动作、执行策略和评估反事实分支。

## 快速开始

先克隆仓库并进入项目目录。需要安装 Rust（使用 [rust-toolchain.toml](rust-toolchain.toml) 中锁定的工具链）及所在平台的原生构建依赖。

### 桌面客户端

```sh
cargo run --release --locked -p sim-app --bin pd-world
```

桌面客户端不需要浏览器或 HTTP 服务。Windows 可通过 `cargo build --release --locked -p sim-app --bin pd-world` 生成 `target/release/pd-world.exe`；macOS 默认启用原生 Metal（wgpu）渲染，也可运行 `./scripts/package-macos-app.sh` 打包为可双击启动的 `target/release/bundle/PD Lab World.app`。仓库不跟踪编译后的可执行文件与应用包。

新开局默认进入自治研发园区。在底部“工作”调整选工方式，在“任务”查看阻塞与指派人员；[操作与接口说明](docs/spec/worker-autonomy.md)包含三种模式及新命令。原集中派工场景仍可从场景菜单载入。当前引擎语义为 0.3.0，快照为 v2；旧日志须由旧引擎运行，详见[迁移与架构说明](docs/adr/0004-pawn-runtime-foundation.md)。

### 浏览器客户端

额外需要 Node.js 24+、npm 11+、Python 3.10+ 及与项目锁定版本一致的 wasm-bindgen CLI（0.2.130）。

```sh
cargo install wasm-bindgen-cli --version 0.2.130 --locked
npm --prefix web ci
npm --prefix web run build:wasm
npm --prefix web run build
python3 -m http.server 8000 --bind 127.0.0.1 --directory web/dist
```

访问 [http://127.0.0.1:8000/](http://127.0.0.1:8000/)。需要支持 WebGL2 的浏览器；不支持直接打开 `file://` 页面。中文字体及跨平台构建注意事项见[开发指南](docs/development.md)。

### Headless 模拟与 Agent

```sh
cargo run --release --locked -p sim-cli -- run scenarios/pd_campus_v3.json --until-ms 2880000
cargo build --release --locked -p sim-cli
node scripts/demo-heuristic-agent.mjs
```

也可以启动交互会话：

```sh
cargo run --release --locked -p sim-cli -- agent-session scenarios/pd_campus_v3.json
```

在标准输入逐行发送 JSON（如 `{"op":"observe"}`），从标准输出读取响应。现有示例使用启发式策略，并非 LLM 或训练后的智能体。更多命令及测试方法见[开发指南](docs/development.md)。

## 项目结构

| 路径 | 职责 |
| --- | --- |
| [crates/sim-core](crates/sim-core/) | 确定性离散事件内核、资源与行为规则、快照 |
| [crates/sim-app](crates/sim-app/) | 共用的 egui 桌面 / WebGL2 客户端 |
| [crates/sim-cli](crates/sim-cli/) | 无界面仿真、Agent 会话、重放与基准 |
| [crates/sim-wasm](crates/sim-wasm/) | 无界面 WASM 绑定 |
| [web](web/) | 浏览器宿主、构建与跨端测试 |
| [scenarios](scenarios/) | 场景定义 |
| [fixtures](fixtures/) | 命令日志与测试夹具 |
| [scripts](scripts/) | 开发、场景生成与演示脚本 |
| [docs](docs/) | 开发文档、架构、规格与验证记录 |

## 开发与协作

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

修改世界规则时应保持资源守恒、确定性及 native/WASM 一致性。建议在独立分支开发，通过 Pull Request 提交变更，并为新规则补充相应测试。

- [机制与算法研究知识库](docs/research/README.md)：RimWorld 架构、游戏 AI 算法、Mod 与验证资料；基础机制开发遵循 [研究工作流](docs/research/workflow.md)。
- [开发指南](docs/development.md)
- [当前进度与范围](docs/status.md)
- [架构及完整文档索引](docs/README.md)
- [验收记录](docs/verification.md) · [已知限制](docs/known-limitations.md)

## License

项目许可证尚未确定。[第三方依赖与来源说明](THIRD_PARTY.md)。
