# 固定候选完整本地验证

候选 de6b14ec47507d19ae031865187be30be8ad4d2b。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

Windows 本地运行 20 项门禁，全部退出 0。原始输出在 artifacts/ux-ci/UX6/de6b14ec47507d19ae031865187be30be8ad4d2b。远程 CI 未运行。

| 门禁 | 命令 | 退出码 | 原始日志 SHA-256 |
| --- | --- | --- | --- |
| fmt | cargo fmt --all -- --check | 0 | e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 |
| native-binary | cargo build -p sim-app --bin labcosm --locked | 0 | 6a895300db65057b81d863040dfc524d9ba32db4ff940192059c2bef180a54b4 |
| npm-ci | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web ci --offline | 0 | 5ad7260ba01aa9157b0b67fd4050636e4f6b1ac5af37a2b360069408c4c680ec |
| wasm-build | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run build:wasm | 0 | 802aed4ab85b53b19d00e68e9719177aabb29eefb0de66a711af9cb9352be02e |
| web-build | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run build | 0 | 05dffdcbc9b460f6ca48aa987145c42c9e32bf5f1f389d2d71d0ee61bc19a552 |
| architecture | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/check-architecture.py --enforce | 0 | 2fe0f14113fb64e110baf4e2b017604794259b4df47b47455792ab5969e6f6b1 |
| physical-architecture | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/research/test-physical-architecture.py | 0 | 989f9a1dd82334378e3bbd7dd99f279e814585c68915e020b3bbce98b4db83c5 |
| tracked-assets | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/check-tracked-assets.py | 0 | cfbe674d17da5e05c693377b9c972d72d410edf6ef8452a3e114f8412d778771 |
| asset-tests | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/test-tracked-assets.py | 0 | af99742f99d16bf9e02c44ab4035499f76eea79dcddcb25ba8a8063e91fbc4c4 |
| reference | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/research/verify-rimworld-1.7-local.py | 0 | ccbfb82069c499399b0f7443c57174723ada10770a7560395e9ade7c71c2c8d4 |
| lock-schema | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe -c import json;d=json.load(open('research/rimworld-1.7.5028.lock.json',encoding='utf8'));assert d['schema_version']==2 and d['audited_decompiled_files'] and d['evidence_claims'];print('lock schema OK') | 0 | a7604e3ac3ef2a9bc455577bced1e7869822b87db0ca9511269e7591c8a37e9e |
| clippy-native | cargo clippy --workspace --all-targets --locked -- -D warnings | 0 | b86193ea8771d858164dad186ddbe3bbe4a0d2a0d83d133ebbdc5486d973a341 |
| clippy-wasm-libs | cargo clippy -p sim-core -p sim-wasm -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings | 0 | e68dbb831082090d6aab9641584d06498d66907f4c3e3d2d36c4824da23e94c8 |
| clippy-wasm-targets | cargo clippy -p sim-wasm --target wasm32-unknown-unknown --all-targets --locked -- -D warnings | 0 | 0b53209db424367e80c52cd8cde8b75e37af110438a0efde777104a1463956de |
| workspace-tests | cargo test --workspace --locked | 0 | bcf7d101fa65d79670ff2bbec0bc93494ab63c45ca2c1d96483fa5cb999c3991 |
| facility-load | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/check-facility-load.py | 0 | ac92a0682a892487bc9ce8a976e0a63533578c2a8e6b23d523a69f933f00447c |
| parity-reference | cargo build --locked -p sim-cli | 0 | 825325d1dba4a0b13e2a90e26a106bbc56856947737b406c2d6709af4e2e1e69 |
| web-check | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run check | 0 | 682a91fec0c124da65447d6b951237c8d3bdec6a469b119f666be3a05630c950 |
| web-tests | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web test | 0 | b65e95822e6b9b538a4173cd5a89e5d58d2ed8136100942723e4c0793335f924 |
| web-e2e | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run test:e2e | 0 | 86b2dc89261ef2ee9d434c32b7a1d729f3316a1e002fee730b8e03513409600e |
