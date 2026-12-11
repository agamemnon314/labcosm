# 固定候选完整本地验证

候选 7636cba2ff723a220be8b8a10ccf2b55c0924b52。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

Windows 本地运行 20 项门禁，全部退出 0。原始输出在 artifacts/ux-ci/UX3/7636cba2ff723a220be8b8a10ccf2b55c0924b52。远程 CI 未运行。

| 门禁 | 命令 | 退出码 | 原始日志 SHA-256 |
| --- | --- | --- | --- |
| fmt | cargo fmt --all -- --check | 0 | e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 |
| native-binary | cargo build -p sim-app --bin labcosm --locked | 0 | 9a50606094a30c85c5763d488ebeb037edd9a1394d116f15066e3535bc877ba0 |
| npm-ci | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web ci --offline | 0 | 5ad7260ba01aa9157b0b67fd4050636e4f6b1ac5af37a2b360069408c4c680ec |
| wasm-build | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run build:wasm | 0 | e9252701a1f8a1a6a856259c21f97456a76c3769ab4cf7ff7d80e92fb4a11534 |
| web-build | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run build | 0 | 05dffdcbc9b460f6ca48aa987145c42c9e32bf5f1f389d2d71d0ee61bc19a552 |
| architecture | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/check-architecture.py --enforce | 0 | 9e569d4c60b498499a53e5dd6fffac41cc0144bfa6940a754cf8f8a59549648e |
| physical-architecture | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/research/test-physical-architecture.py | 0 | 989f9a1dd82334378e3bbd7dd99f279e814585c68915e020b3bbce98b4db83c5 |
| tracked-assets | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/check-tracked-assets.py | 0 | b80c1336d08cd82501e193cabe07e0e102f3f4f19798f2e0c7508927e09efff5 |
| asset-tests | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/test-tracked-assets.py | 0 | ecb6ab68bf4e27e72ea1eb29b6d910c508ed1bd33d03a5c332df88355d18c19a |
| reference | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/research/verify-rimworld-1.7-local.py | 0 | 7207005a41bd7cf58eecb0fc8fc84b5537525d77c888a5d987ff0fca77ebfe14 |
| lock-schema | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe -c import json;d=json.load(open('research/rimworld-1.7.5028.lock.json',encoding='utf8'));assert d['schema_version']==2 and d['audited_decompiled_files'] and d['evidence_claims'];print('lock schema OK') | 0 | a7604e3ac3ef2a9bc455577bced1e7869822b87db0ca9511269e7591c8a37e9e |
| clippy-native | cargo clippy --workspace --all-targets --locked -- -D warnings | 0 | 4b630455cb67aeefc98325254794af40801a67618485d6d29620f088d4bce09a |
| clippy-wasm-libs | cargo clippy -p sim-core -p sim-wasm -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings | 0 | ab0e043a374627b8377ae58570a3916988a3f48e917b598c15217c20124f60bd |
| clippy-wasm-targets | cargo clippy -p sim-wasm --target wasm32-unknown-unknown --all-targets --locked -- -D warnings | 0 | 8a2933ae25e59188be988ea6218274cb341f13d8bc4b533f57b12ececd4be8b3 |
| workspace-tests | cargo test --workspace --locked | 0 | 067caac85e939c89cb6076056e8e8ed8c5ae1c1c564c8a8c7c5cbc931b9d7941 |
| facility-load | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/check-facility-load.py | 0 | b2b6b233ecd62b6984ff1cb79147161294d64736d5a700d607f4848d48a90746 |
| parity-reference | cargo build --locked -p sim-cli | 0 | f92dab9cbe3b243772444bd8f17f10a7dd3fc483a1a264eee42aef77e5bce6e3 |
| web-check | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run check | 0 | 682a91fec0c124da65447d6b951237c8d3bdec6a469b119f666be3a05630c950 |
| web-tests | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web test | 0 | 7f47f10bf01861602c9eee19ea13d4170108635d3f242b47628c06a180666dc5 |
| web-e2e | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run test:e2e | 0 | 86b2dc89261ef2ee9d434c32b7a1d729f3316a1e002fee730b8e03513409600e |
