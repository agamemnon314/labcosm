# UX0 既有守卫

候选 8569d78acb80fdda0b385eaac2614e09a612cf3e。合同 1.0.0-proposed。

以下命令均退出 0。

    python scripts/check-architecture.py --enforce
    [check-architecture:ENFORCE] files=271 total_violations=0 (R1=0, R2=0, R3=0, R4=0)

    python scripts/research/test-physical-architecture.py
    ...................
    ----------------------------------------------------------------------
    Ran 19 tests in 0.002s

    OK

    python scripts/check-tracked-assets.py
    tracked assets checked: 464

    python scripts/test-tracked-assets.py
    .
    ----------------------------------------------------------------------
    Ran 1 test in 1.002s

    OK

    cargo fmt --all -- --check
    退出 0，无输出

UX0 无生产代码修改。Rust 工作区测试与两端 J01/J08 属于 UX1 候选门。
