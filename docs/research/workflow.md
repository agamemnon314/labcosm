# 研究驱动的机制开发流程（5 步 Reference Research Harness）

适用：每一个递增开发阶段（`S1`–`S16`、UI 阶段及后续机制积木）。每次只解决当前阶段卡片的一个核心问题，按以下五步严格执行，做完一卡停下验收后再开下一卡。

## 五步标准工作流

1. **提出本阶段的最小问题**：只定义本阶段新增的一个难点与显式非目标，严禁顺手扩大范围去泛读尚未引入的系统（例如 S1 只问“一人在设备旁如何开始、推进、完成并清理一次工作”，绝不提前研究需求、房间评分或复杂寻路）。
2. **Reference Research（ILSpy + `rw_harness.py` 真源码检索）**：
   - 离线准备（首次执行）：运行 `powershell -ExecutionPolicy Bypass -File scripts/research/decompile-rimworld-local.ps1` 将本地 `RimWorld 1.7.5028 rev893` 全量反编译至仓库外目录，并运行 `python scripts/research/rw_harness.py index` 建库（输出到已 gitignore 的 `artifacts/research/rw17_index.json`）。
   - 专项检索：`python scripts/research/rw_harness.py show-type / show-method / find-refs / show-def`，必要时直接在仓库外启动 `ILSpy.exe` 可视化追踪；同时检查 `Data/*/Defs/*.xml` 的 `ParentName` 继承链。
   - 锁定证据：`python scripts/research/rw_harness.py lock-stage --stage <Sx> --entry <kind>:<path> --symbols ...` 将本轮真实阅读过的文件指纹写入 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)，并用 `python scripts/research/verify-rimworld-1.7-local.py` 验证退出码 `0`。
3. **Reference Experiment（必要时原版实机验证）**：
   - 若静态 C#/XML 阅读后对执行先后、同刻边界、UI 响应或异常清理仍有歧义，执行 `python scripts/research/rw_harness.py experiment-init --stage <Sx> --question "..."`，在本地 `RimWorldWin.exe -quicktest` / Dev Mode 中实测并记录 `Player.log` 结果（严禁将临时探针 Mod 放入仓库）。
4. **Independent Design（最小真结构 + 架构影响表 + 手算预期）**：
   - 提炼“最小真结构”：只实现本阶段需要的功能范围，但保留经过研究并适用于实验室的职责与所有权边界（避免写出后续阶段必定推翻重写的临时假结构）。
   - **必填 Architecture Impact 表格**：写明本次新增/修改状态字段的**唯一写入者**、涉及的模块分层与边界（`sim-core` API/编排/领域/基础层或 `sim-app` 模块），以及是否严守单文件 `≤ 600` 行与单函数 `≤ 100` 行上限（参见 [architecture.md](../architecture.md)）。
   - 显式写清 PD 的领域裁剪与自定义假设，先手算预期时间线、状态转移与最小反例，再动 Rust 代码。
   - 阶段设计文档沉淀至 `docs/stages/<Sx>-*.md`（参见 [S1-single-manual-work.md](../stages/S1-single-manual-work.md)）。
5. **Implement & Verify（Rust 实现、架构护栏与停步门禁）**：
   - 仅实现当前阶段卡片的 `core` 状态转移、极简可运行视觉入口与无头回归测试（绝不提前接入未到阶段的系统；严禁用被测引擎输出反填期望答案）。
   - 必须通过 `python scripts/check-architecture.py --enforce`（`≤ 600` 行/文件、单一写入者 `R2`、分层 `R3`、根 API `R4`，零白名单）与 `clippy::too_many_lines`（`≤ 100` 行/函数，`-D warnings`）。
   - 如实区分“已运行验证”“仅静态审计”“未测边界”；本卡全部 6 项交付物（可运行小场景、行为规格、源码依据、手算预期、含反例回归测试、实测与边界）满足后**立即停止**，等待下一张卡片启动指令。

## 版权与安全红线

只向 git 提交脚本、SHA-256 证据锁（`research/*.lock.json`）、原创阶段设计/研究笔记与独立编写的 Rust 代码。外部专有游戏 DLL、反编译 `.cs`、官方 `.xml`、游戏美术/音频资产及未获许可的书籍文本一律不进入公开仓库；`ILSpy` 工具本体与反编译输出树必须置于仓库外，搜索缓存置于已忽略的 `artifacts/`。

源码研究用于理解机制，不意味着可再分发源码、资产或设施参考材料。公开 API/开发者文档、历史对照、静态源码、运行实测与独立领域设计应分别标注证据类型；不要用游戏行为代替真实实验室校准。见 [THIRD_PARTY.md](../../THIRD_PARTY.md)。
