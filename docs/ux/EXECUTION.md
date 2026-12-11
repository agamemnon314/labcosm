# 阶段检查与独立采纳

进入每张卡，审查者从执行范围、上次采纳记录以及本次独立审查取得三个输入。外部提供的是完整 commit SHA 和用户授权的阶段集合。当前工作区的 STATE 只记录这些值。

| 时点 | 输入与行为 |
| --- | --- |
| 首次导入 | UX0 的 bootstrap 以逐字导入的提案 279f59a014f12568fc02a58451bb8e8398f8e71d 为基线。先复核该提案和原仓库规则，再读政策提案、守卫和固定反例。此路径不能通过 accepted。 |
| 形成候选 C | 提交本卡实现，运行相应门禁和真实操作。证据记录写入 docs/ux/evidence/UXn，各项通过记录绑定 C、文件路径和 SHA-256。失败、跳过、旧版本和缺项不满足退出条件。文本在计算 SHA-256 时统一 LF。 |
| 独立审查 | 审查者自行核读 C、差异、日志、必要的交互操作及图像。审查意见写入 docs/ux/reviews/UXn.md。UX0 须分别决定一般 UI 增补、研究证据提案与有限批量推进。 |
| 采纳政策 P | 仅在独立批准后采用规则，必要时单独补充根 AGENTS。审查者核对并提供 P。UX0 的原始导入版本号保留为 1.0.0-proposed，实际生效版本按不可变的 P 标识。 |
| 接受 R | 审查者出具 docs/ux/reviews/UXn.json，列明候选、审查者、结论、原文 SHA-256、逐项审过的 evidence_examined，UX0 另列 policy_commit。提交回执后，独立来源给出包含回执的 R；后续接受门从 R 比较整个证据目录、审查正文与回执。 |
| 下一阶段 | 先检验前序 accepted，再把唯一 active 切到下一张已授权的卡。起点以已接受候选及其独立回执为准。后续实现不得更改历史测试、锁源记录、合同和必需验收。 |

首次提案检验命令（仓库根）：

    python scripts/test-ux-execution.py -v
    python scripts/check-ux-execution.py --repo . --policy-base 279f59a014f12568fc02a58451bb8e8398f8e71d --authorized-stages UX0,UX1,UX2,UX3,UX4,UX5,UX6,UX7 --stage UX0 --phase bootstrap

正式检验时，由审查者从 P 提取 scripts/check-ux-execution.py 到临时目录，并用该副本运行。传入 --repo、--policy-base P、--review-tip R、--authorized-stages、--stage 和 --phase。阶段候选代码若有后续更动，应重新固定 C 并验证。证据和评审单独提交，避免回执引用包含自身的提交哈希。

证据旧目录和独立回执一经接受必须保留。已接受的卡要修改产品合同、关键验收或测试，先作为独立政策提案审查。工作目录本身没有授权能力；守卫按路径保护独立测试文件。对于 app/physical_demo.rs、art/flow_overlay.rs、hud/task_dag.rs 等与产品同文件的内联测试，审查者逐段对比原有断言和覆盖范围。仓库 CI 目前未接入这项执行守卫，本轮没有配置远程分支保护。

Windows 浏览器基线使用安装的 Chrome、工具环境的 Playwright 与本地 web/dist。先用 scripts/dev-run.cmd 在 web 目录运行 npm run build:wasm、npm run build，再设置 PD_MAP_PLAYWRIGHT 指向已安装模块，运行 scripts/dev-run.cmd node docs/ux/evidence/UX0/web-baseline.cjs。基线脚本在临时端口仅监听本机，鼠标进入“物料样本”；两张图供人工复核。已采纳目录应在单独 checkout 复测，避免覆盖原始图像。
