# 架构与本地参考核对

候选 67b89ebad5f130817f82ef45d51d45199ff29f9a。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

[check-architecture:ENFORCE] files=281 total_violations=0 (R1=0, R2=0, R3=0, R4=0)

Verified local RimWorld 1.7.5028 rev893 (schema v2: 1 assembly, 104 decompiled .cs, 3 official Source .cs, 9 XML Def files, 96 method claims).

既有物理架构 19 项通过，固定执行政策及原有测试保留。UX2 新增 9 条方法证据，详细路径及 SHA-256 见 reference.md。记录为静态审计，本卡未运行参考游戏。

Core 规则无改动。工作区 native 和 wasm Clippy 已运行，详见 candidate-ci.md。选择、交互及命令入口的唯一写入者登记于 docs/architecture.md。
