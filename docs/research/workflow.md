# 研究驱动的机制开发流程（5 步 Reference Research Harness）

借鉴 RimWorld 机制或声明其行为时，按下列步骤核查涉及的代码路径。可以复用已锁定且版本与路径一致的证据，只补缺口。独立设计的核心语义变更仍要列出预期、反例和独立审查依据。日常 UI、美术、引擎试验、构建与文档改动按影响验证，见 [开发指引](../../AGENTS.md)。

## 五步标准工作流

1. **明确参考问题**。写清需要借鉴的行为、适用版本和待核对的边界。
2. **Reference Research（ILSpy + `rw_harness.py` 真源码检索）**：
   - 离线准备（首次执行）：运行 `powershell -ExecutionPolicy Bypass -File scripts/research/decompile-rimworld-local.ps1` 将本地 `RimWorld 1.7.5028 rev893` 全量反编译至仓库外目录，并运行 `python scripts/research/rw_harness.py index` 建库（输出到已 gitignore 的 `artifacts/research/rw17_index.json`）。
   - 专项检索：`python scripts/research/rw_harness.py show-type / show-method / find-refs / show-def`，必要时直接在仓库外启动 `ILSpy.exe` 可视化追踪；同时检查 `Data/*/Defs/*.xml` 的 `ParentName` 继承链。
   - 锁定证据：`python scripts/research/rw_harness.py lock-stage --stage <Sx> --entry <kind>:<path> --symbols ...` 将本轮真实阅读过的文件指纹写入 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)，并用 `python scripts/research/verify-rimworld-1.7-local.py` 验证退出码 `0`。
3. **Reference Experiment（必要时原版实机验证）**：
   - 若静态 C#/XML 阅读后对执行先后、同刻边界、UI 响应或异常清理仍有歧义，执行 `python scripts/research/rw_harness.py experiment-init --stage <Sx> --question "..."`，在本地 `RimWorldWin.exe -quicktest` / Dev Mode 中实测并记录 `Player.log` 结果（严禁将临时探针 Mod 放入仓库）。
4. **独立设计**
   - 区分参考游戏的机制、Labcosm 的领域假设和独立设计。按需在阶段卡或变更说明中记录。
   - 涉及状态或边界时说明唯一写入者、调用方向和受影响模块。新增持久字段登记在 [架构文档](../architecture.md)。
   - 推演预期时间线、状态转移和最小反例。不要从被测实现反填期望值。
5. **实现与验证**
   - 对涉及的状态转移做直接断言，覆盖相关回归。涉及可见交互时核对实际客户端。核心语义和受保护检查变更须独立审查。
   - 运行适用的[自动化检查](../development.md)，保留单一写入者、分层、公开 API、素材来源和许可检查。
   - 区分静态审计、实机观察、已运行测试和未测边界。按任务约定交付。

## 版权与安全红线

可以提交拥有所需权利的代码、文档、配置与美术素材，记录来源和分发条件。专有游戏 DLL、反编译源码、官方 Defs、未授权资产、受限书籍文本及实验探针不入库。ILSpy 与反编译输出放在仓库外，搜索缓存放在已忽略的 `artifacts/research/`。

源码研究用于理解机制，不意味着可再分发源码、资产或设施参考材料。公开 API/开发者文档、历史对照、静态源码、运行实测与独立领域设计应分别标注证据类型；不要用游戏行为代替真实实验室校准。见 [THIRD_PARTY.md](../../THIRD_PARTY.md)。
