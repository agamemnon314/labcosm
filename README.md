# Labcosm

**A deterministic spatial simulator for laboratory operations.**

**经营挑战 · 新版场景**　同一个十人班组接到四个项目。人员进库取还周转件，经过更衣间进出洁净室，空闲时去咖啡室或办公室就座。给定 960 拍，默认派工、按推荐顺序执行、滚动规划和 AI 开发的调度程序，各能完成几个项目，花多少成本？

![Labcosm 经营挑战实机回放。四组同步推进，放大 AI 班组查看项目和工具开发记录，再回到四屏比较交付数与成本。](docs/media/campaign-demo.webp)

[快速开始](#快速开始) · [回放操作指南](docs/campaign.md) · [查看原尺寸动图](docs/media/campaign-demo.webp) · [1.0 Demo 源码](https://github.com/agamemnon314/labcosm/tree/labcosm-demo-v1.0.0)

从桌面版或 Web 版主菜单打开「经营挑战」。点击任意一路放大，用时间轴逐次查看调度决定。内置回放使用虚构项目，观看无需 Python 或模型密钥。

**新增实验回放**　[看 AI 搬迁后自己改写调度工具](docs/campaign.md#看一次改版的得失) · [观看改版前后同场动图](docs/media/campaign-adaptation.webp)。在「三位作者」中打开第 78 局，到终局后轮流切换作者。面对同一个开局，三份工具改版后分别少完成 1 个、多完成 2 个、交付数不变。这里是事后选出的公开示例，留出成绩在「盲测成绩」中另列。

## 实验室世界

[复杂班组研究入口](docs/shift.md)已连接真实物料搬运、设备占用、协作改派和延迟报告。桌面和 Web 主菜单的[经营练习](docs/operations.md)与无头 CLI 共用运营会话。

[当前进度](docs/status.md) · [开发入口](START_HERE.md) · [运行班次](docs/shift.md) · [构建与验证](docs/development.md)

Labcosm 是 AI4Lab 的实验室世界引擎。人员、设备、物料与空间按同一时钟演化。将管理者从现场移走后，自治班组仍能依据收到的消息和局部规则工作。外部策略可以提出调整，由世界在动作发生前复查。

**目前可以做什么**　用桌面或 WebGL2 客户端操作现场，也可以通过无头 CLI 重放班次。单工位协议 `operations-pilot-v1` 允许在工时不确定、结果延迟送达时比较调度决策。它与多人班组分开运行。指定抽样后，世界可确定性复现同一经历。

[Physical World Core v1.0.0](https://github.com/agamemnon314/labcosm/tree/physical-core-v1.0.0) · [快速开始](#快速开始) · [架构契约](docs/architecture.md) · [验收记录](docs/stages/S20.9-acceptance.md) · [开发指南](docs/development.md)

## 为什么需要一个实验室世界？

一个实验方案在纸面上可行，不意味着它在现实实验室中能够顺利执行。

样品需要被取出、搬运、装载、处理和归位；人员必须到达正确的位置并具备相应能力；设备可以自行运行，也可能故障、断供或者因输出堵塞而无法释放物料。房间条件、冷链暴露、气闸拥堵与人员疲劳都会改变实际结果。

传统 APS 往往从任务、资源、工时和约束出发。Labcosm 从另一个方向出发：先定义实体、状态和交互规则，再让不同的决策策略进入世界，观察其执行后果。

例如，一次气闸出口阻塞可以使人员无法离开、样品无法及时入库，进而增加冷链暴露。这个结果来自空间、通行与物料保护机制的共同作用，而不是任务图预先指定的结果。

候选实验、成功概率、依赖和业务目标可以由外部系统提供。模拟器负责产生可观察的执行后果。管理策略的训练、工具生成和经济目标的评分由外部程序负责。

## 设计原则

- **Entities first, interactions second, tasks optional.** 人、机、料、环是世界事实的承载者；TaskGraph、SOP 与订单只是可选的管理工具。
- **Def ≠ State.** 静态原型定义实体的能力和规则；运行实例记录实际位置、状态、工时及历史。
- **Actions, not state edits.** 控制器提出动作请求，内核检查是否合法并执行相应状态转移；权限、环境扰动与调度策略有不同的边界。
- **One physical clock, one source of truth.** 纯物理模式与工作流模式共享同一套物理推进顺序；状态具有明确的写入者，业务结算不能替代真实物料交接。
- **Observable and reproducible.** 提供局部人员观察、全局诊断投影、物理事件、确定性快照和重放，以便检查因果关系、比较策略并复现问题。

## 世界如何运转

| 领域 | 当前模拟机制 |
| --- | --- |
| **空间与时间** | 整数 tick、多房间拓扑、多格设备、操作位、确定性寻路、互锁气闸、容量竞争与让行 |
| **人员** | 移动、人工操作、预约、多人协作、注意力、技能与熟练度、培训与独立考核、资质期限、更衣、疲劳 |
| **设备** | 独立过程身份、操作版本、显式启动与自动运行、并行/串行批、持续监护、输出背压、CIP、故障与维修 |
| **物料** | 样品位置与持有责任、装载和归位、过程溯源、容器与储位、试剂库存守恒、冷链暴露与阈值降级 |
| **环境** | 房间洁净度与保护能力、设施供给、断供储备、环境对物料的累积影响 |
| **规则与执行** | 自然规律、可配置制度安全规则、排班策略分层；受检动作、局部观察、物理事件、状态不变量 |

实体之间的相互作用比功能列表更重要。设备故障暂停原有过程，维修后继续剩余工时；培训和考核改变人员的操作权限；房间断供使保护储备逐步耗尽，静置样品也会随时间发生变化。所有这些机制都可以在没有订单和 TaskGraph 的情况下运行。

当前核心模拟的是实验室运行所需的离散状态与因果机制，而非分子尺度的科学模型或连续物理求解器。

## 架构

```mermaid
flowchart TD
    H["Human / GUI"]
    A["External policy"]
    S["sim-cli shift · observations and action checks"]
    W["Optional WorkflowRuntime<br/>TaskGraph · SOP · dispatch"]
    P["WorkerPort<br/>local observation · identity-bound actions"]
    I["Trusted host<br/>commands · interventions · global diagnostics"]
    C["Physical World Core<br/>action admission · deterministic tick · physical events"]
    H --> I
    A <-->|JSON Lines| S
    S <--> I
    W <-->|checked actions / events| C
    P <-->|actions / observations| C
    I <-->|commands / views| C
    C --- E["People · Equipment · Materials · Space · Environment"]
```

- **Physical Core** — Rust 实现的世界状态、动作准入、物理执行和事件记录。通过 `World::new_physical_only` 可独立装配，不依赖业务工作流。
- **Control boundary** — `PhysicalAction` 表达受检的具身动作；`WorkerPort` 绑定人员身份，仅暴露该人员的 `WorkerObservation` 和受限动作；`WorldIntervention` 由受信任宿主用于环境扰动。当前多人组队仍由宿主发起。
- **Optional workflow** — `WorkflowRuntime` 在物理核心之上维护 TaskGraph、SOP、订单和派工逻辑，通过动作与事件交互，不要求每个物理过程绑定一个业务任务。两种运行模式共享 `advance_interval` 推进逻辑。
- **Presentation** — 当前桌面与浏览器共用 Rust/egui 客户端。后续引擎与美术路线开放。界面通过只读投影表现设备工况、人员动作、气闸相位和物料流转，也支持手动物理操作及布局编辑。

外部程序通过 [CLI 班次会话](docs/shift.md)读取可见事实并提出动作。WorkerPort 是物理层的人员入口。宿主保管未公开结果。详见[架构契约](docs/architecture.md)。

## 快速开始

项目原名 PD World。当前主干使用 V8 快照，桌面程序名为 `labcosm`。历史 V7 快照请用 [Physical World Core v1.0.0 冻结版](https://github.com/agamemnon314/labcosm/tree/physical-core-v1.0.0) 打开。

在仓库根目录运行。Rust 版本与目标由 [rust-toolchain.toml](rust-toolchain.toml) 固定；Web 工具链及 Windows 环境说明见[开发指南](docs/development.md)。

### 1. 桌面交互

```sh
cargo run --release --locked -p sim-app --bin labcosm
```

构建产物为 `target/release/labcosm`（Windows：`labcosm.exe`，默认 Cargo target 目录）。macOS 可运行 `bash scripts/package-macos-app.sh` 生成 `Labcosm.app`。

第一次启动时，选择「新建世界 → 样品处理室」，输入名称并进入。世界从暂停开始。选中研究员，右键样品架或分析仪可以查看可用操作和拒绝原因。先前往操作位，再拾取样品、装载设备并启动处理。空格切换运行和暂停。完成后取回样品，送回储位。

| 要做的事 | 界面入口 |
| --- | --- |
| 找人、设备或物料 | 打开「管理」，按名称或状态筛选，点「定位」。洁净度图层显示房间的实测值和阈值。 |
| 处理设备异常 | 打开告警并定位设备，在详情中选执行者、前往操作位，再提交维修。设备真正修复后告警解除。 |
| 下次接着运行 | 在「会话菜单」保存或另存为。重开后选「继续」，确认世界与时间，再恢复运行。「载入运行存档」也可导入或导出文件。 |
| 改实验室布局 | 从主菜单或会话菜单打开「布局编辑器」。左栏选工具，地图预览位置和理由；点「撤销」回退。可单独保存布局、返回现场，或选择「用此布局新建世界」。 |
| 查看原始事件、单步或切换回归场景 | 在会话菜单「打开开发工具」。开发窗口操作当前世界，与普通模式共用时钟。 |

滚轮缩放，中键拖动平移。使用触控板时可点「平移 [H]」后拖动；Esc 先关闭当前菜单或取消活动工具。世界存档包含进行中的过程和控制方式，布局只保存实验室初始配置。Windows 运行槽位于 `%LOCALAPPDATA%/Labcosm/saves`；浏览器按网站来源保存，可导出文件备份。

### 2. 浏览器

安装 Node.js、npm 与匹配项目版本的 `wasm-bindgen-cli` 后：

```sh
npm --prefix web ci
npm --prefix web run build:wasm
npm --prefix web run build
python3 -m http.server 8000 --bind 127.0.0.1 --directory web/dist
```

访问 [http://127.0.0.1:8000/](http://127.0.0.1:8000/)。需要 HTTP 服务及 WebGL2，不要直接用 `file://` 打开。

### 3. 无头模拟与复现

```sh
cargo run --release --locked -p sim-cli -- validate scenarios/s17_physical.json
cargo run --release --locked -p sim-cli -- run scenarios/s17_physical.json --physical-only --until-tick 12
```

上述纯物理命令推进世界时钟，不会凭空生成业务任务。要执行具体操作，可以使用命令脚本。例如在 Bash 中重放 S20 的组合场景：

```sh
cargo run --release --locked -p sim-cli -- run \
  scenarios/demos/s20_facilities.json --physical-only \
  --commands-json "$(cat scenarios/demos/s20_commands.json)" \
  --until-tick 10
```

CLI 支持 `--save-snapshot`、`--load-snapshot` 和 `--commands-json`；WASM 也提供纯物理构造入口。普通运行无需安装 RimWorld。

### 4. 无头运营实验

```sh
cargo test --locked -p sim-cli --test operations
cargo run --locked -p sim-cli -- shift scenarios/shifts/team.json team-trace.json
```

第一条检查物理释放、延迟报告、截止边界和无效动作。第二条生成单步班次轨迹。多人协作、预演与共享工位各自的观察和命令格式见[协议指南](docs/shift.md)。这些检查无需联网调用模型。

## 历史冻结基线与验证

**Physical World Core v1.0.0** 已在 S20.9 冻结，采用 V7 快照协议。冻结提交通过了 [GitHub Actions CI](https://github.com/agamemnon314/labcosm/actions/runs/48561483929)。

| 验证项目 | S20.9 记录 |
| --- | --- |
| Rust / Web | 243 项 Rust 测试、12 项 Web 测试通过（本地验收记录）；远端 CI 通过 |
| 确定性与兼容 | 96 条历史行为轨迹归一化对照、纯物理与工作流挂载对照、V7 存读与原生/WASM 对拍 |
| 架构边界 | 257 个文件的静态守卫检查、19 项守卫反例 |
| 通行竞争 | 36 人气闸争用，断供与恢复后全部到达 |
| 持续运行 | 5,000 tick 内完成 896 次取样、加工、取件并归位的完整周转；40 人曾执行命令，七台加工设备同时有效运行峰值为 4–6 台 |

持续运行场景保留 30 台设备和 210 件样品，但实际加工负载为七台设备、14 件轮转样品。它验证的是持续周转及阶段性并发，不是全厂满载或真实生产能力。

复现压测及停摆反例：

```sh
python3 scripts/check-facility-load.py
```

数据、计量口径及实验限制见 [S20.9 验收](docs/stages/S20.9-acceptance.md) 和[验证记录](docs/verification.md)。当前不支持旧 V3/V5/V6 快照迁移。

## 研究与贡献

Labcosm 借鉴优秀模拟经营游戏的世界机制，但不将其游戏规则直接等同于实验室物理规律。RimWorld 是目前最深入的源码机制研究参考；Factorio 与 Oxygen Not Included 提供补充设计思路。

借鉴游戏机制或陈述具体行为时，按照[参考研究流程](docs/research/workflow.md)核查源码和必要的实机证据。普通开发按[改动影响](AGENTS.md)验证。专有游戏本体、反编译源码与素材不进入仓库。

工程采用四个 Rust crate：

| 路径 | 职责 |
| --- | --- |
| [`sim-core`](crates/sim-core/) | 世界状态、物理执行、规则、事件与可选工作流 |
| [`sim-app`](crates/sim-app/) | 桌面及 WebGL2 交互、诊断美术、布局编辑 |
| [`sim-cli`](crates/sim-cli/) | 无头运行、场景校验、命令与快照 |
| [`sim-wasm`](crates/sim-wasm/) | 浏览器世界接口及跨端一致性 |
| [`scenarios/`](scenarios/) | 最小机制、组合测试与演示场景 |
| [`docs/`](docs/README.md) | 设计、架构、开发指南、验证及阶段历史 |

贡献前阅读 [AGENTS.md](AGENTS.md) 与[架构契约](docs/architecture.md)。基础验证命令：

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python3 scripts/check-architecture.py --enforce
python3 scripts/research/test-physical-architecture.py
```

完整跨端构建与测试见[开发指南](docs/development.md)及 [CI 工作流](.github/workflows/ci.yml)。

## 后续方向与边界

当前运营实验覆盖合成世界中的局部决策和受检执行。真实实验室的外部数据接入、人员行为校准、任意目标变更和生产部署仍需独立验证。

现阶段不宣称真实实验室数字孪生精度、GMP 生产控制适用性、连续流体/压差仿真、全厂产能验证或自主科研闭环已经完成。更多范围说明见[当前进度](docs/status.md)。

## License

原创且可授权的代码与文档采用 [Apache License 2.0](LICENSE)，参见 [NOTICE](NOTICE)。第三方代码、字体、专有游戏与参考设施布局的权利不因该许可证而改变。

NIBRT 参考布局为示意性研究场景，不是正式测绘或官方数字孪生。公开分发包含参考布局或宿主字体的二进制、WASM 与 Web 成品前，须核对相应授权及通知；详情见 [THIRD_PARTY.md](THIRD_PARTY.md)。
