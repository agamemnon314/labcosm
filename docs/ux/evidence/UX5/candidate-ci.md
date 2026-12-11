# 固定候选完整本地验证

候选 0183b71af2a6e9d8729bda484bb08c28702b4700。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

Windows 本地运行 20 项门禁，全部退出 0。原始输出在 artifacts/ux-ci/UX5/0183b71af2a6e9d8729bda484bb08c28702b4700。远程 CI 未运行。

| 门禁 | 命令 | 退出码 | 原始日志 SHA-256 |
| --- | --- | --- | --- |
| fmt | cargo fmt --all -- --check | 0 | e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 |
| native-binary | cargo build -p sim-app --bin labcosm --locked | 0 | b308d0675f47e5fd7b7633d11edf9f9d8dca2102af64a0024d891c01856be7f6 |
| npm-ci | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web ci --offline | 0 | 5ad7260ba01aa9157b0b67fd4050636e4f6b1ac5af37a2b360069408c4c680ec |
| wasm-build | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run build:wasm | 0 | 4db73fe810f97f0e417f4f021efc5957fb89bb48174802bebd145be902299da1 |
| web-build | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run build | 0 | 05dffdcbc9b460f6ca48aa987145c42c9e32bf5f1f389d2d71d0ee61bc19a552 |
| architecture | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/check-architecture.py --enforce | 0 | 3dc958ff17b1125998b175ee1abc22e5b14e96fa158ddb9f6be6afd6be5504c5 |
| physical-architecture | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/research/test-physical-architecture.py | 0 | 989f9a1dd82334378e3bbd7dd99f279e814585c68915e020b3bbce98b4db83c5 |
| tracked-assets | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/check-tracked-assets.py | 0 | c15c3caf8c963421fb051cd68b1dff39166b0ef09386d90c84abc9cdd334d54d |
| asset-tests | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/test-tracked-assets.py | 0 | 51ce244ce4aad19cd9f1f7d772c603a5712e1543f5f411dab341c2150d0d25ba |
| reference | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/research/verify-rimworld-1.7-local.py | 0 | 5665a898ba479c5ea59c56f4e62aa8f0e74c27b93921b1d71dfc17b73a18ea54 |
| lock-schema | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe -c import json;d=json.load(open('research/rimworld-1.7.5028.lock.json',encoding='utf8'));assert d['schema_version']==2 and d['audited_decompiled_files'] and d['evidence_claims'];print('lock schema OK') | 0 | a7604e3ac3ef2a9bc455577bced1e7869822b87db0ca9511269e7591c8a37e9e |
| clippy-native | cargo clippy --workspace --all-targets --locked -- -D warnings | 0 | 1ca9f1cd257413a16d7c0f0b08417c366733c16bbbed2c92f4b81989f8321640 |
| clippy-wasm-libs | cargo clippy -p sim-core -p sim-wasm -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings | 0 | 070181647a2c7659cf2a728ecd58312eac6c4c4130825d57934948394cfed4f7 |
| clippy-wasm-targets | cargo clippy -p sim-wasm --target wasm32-unknown-unknown --all-targets --locked -- -D warnings | 0 | 8950be1e8f4499f41b8e38ef15f09a0e2671be53a43aa5dec4d794320908881d |
| workspace-tests | cargo test --workspace --locked | 0 | 60a80debd744fab355bf5e43bfd7d37da11358fb98bb81bb2bf8bbd6565d15f4 |
| facility-load | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/check-facility-load.py | 0 | fe287c2817c560b24f620965b7fa3ad1974537b238394e6c84225d1422ba2520 |
| parity-reference | cargo build --locked -p sim-cli | 0 | 29b5eb7e6828fd2e1c45fec9c88ddf581e48fee458005e18d12a35400858745b |
| web-check | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run check | 0 | 682a91fec0c124da65447d6b951237c8d3bdec6a469b119f666be3a05630c950 |
| web-tests | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web test | 0 | 8b628886ae1c84373d5f6c53be399148bedf38cccd6b7bd54258a199ab34eede |
| web-e2e | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run test:e2e | 0 | 86b2dc89261ef2ee9d434c32b7a1d729f3316a1e002fee730b8e03513409600e |
