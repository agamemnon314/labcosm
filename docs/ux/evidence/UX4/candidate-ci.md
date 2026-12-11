# 固定候选完整本地验证

候选 bcddf35367178709fb71bb539a25ba56fc7b9c62。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

Windows 本地运行 20 项门禁，全部退出 0。原始输出在 artifacts/ux-ci/UX4/bcddf35367178709fb71bb539a25ba56fc7b9c62。远程 CI 未运行。

| 门禁 | 命令 | 退出码 | 原始日志 SHA-256 |
| --- | --- | --- | --- |
| fmt | cargo fmt --all -- --check | 0 | e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 |
| native-binary | cargo build -p sim-app --bin labcosm --locked | 0 | 470975645f80da31faa1652bcc3dc478f749d1a7dfa6334ba43bbac1fb526c68 |
| npm-ci | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web ci --offline | 0 | f6835f84ec49d05ab9a748ed69f733ef35f7ef7dd8f519f183b2b8bf53d4e30b |
| wasm-build | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run build:wasm | 0 | 3aea08cc654eada15f1c9e0dab8df3183bdbb7816e225158332a326030f8fc30 |
| web-build | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run build | 0 | 05dffdcbc9b460f6ca48aa987145c42c9e32bf5f1f389d2d71d0ee61bc19a552 |
| architecture | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/check-architecture.py --enforce | 0 | f71f1e2fc245a66b6fbbb275ad319186d43e46578f0edf5fec9d702a6991b6a7 |
| physical-architecture | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/research/test-physical-architecture.py | 0 | 989f9a1dd82334378e3bbd7dd99f279e814585c68915e020b3bbce98b4db83c5 |
| tracked-assets | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/check-tracked-assets.py | 0 | 6809c6879c60b7342479197b2c4fb994bdc286cde7bcf1e4f6e61220d36530f8 |
| asset-tests | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/test-tracked-assets.py | 0 | 2f561c1e3ae4a3e027f33dd07e06c1452f65f7d1d414a8fe70fe5e89b2b78686 |
| reference | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/research/verify-rimworld-1.7-local.py | 0 | b3bdec6a38b24a2d94f95c829330a07f46806639423f66a50024b755d2ef686c |
| lock-schema | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe -c import json;d=json.load(open('research/rimworld-1.7.5028.lock.json',encoding='utf8'));assert d['schema_version']==2 and d['audited_decompiled_files'] and d['evidence_claims'];print('lock schema OK') | 0 | a7604e3ac3ef2a9bc455577bced1e7869822b87db0ca9511269e7591c8a37e9e |
| clippy-native | cargo clippy --workspace --all-targets --locked -- -D warnings | 0 | bd09bcd3230416108451154330a20cf59213271293647f5233bdc341546b4e2a |
| clippy-wasm-libs | cargo clippy -p sim-core -p sim-wasm -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings | 0 | 070181647a2c7659cf2a728ecd58312eac6c4c4130825d57934948394cfed4f7 |
| clippy-wasm-targets | cargo clippy -p sim-wasm --target wasm32-unknown-unknown --all-targets --locked -- -D warnings | 0 | 8950be1e8f4499f41b8e38ef15f09a0e2671be53a43aa5dec4d794320908881d |
| workspace-tests | cargo test --workspace --locked | 0 | 1730184c2c75c7cdb16aa426df2da4fb108e7cc86a3e24fa16a6dfe28c681877 |
| facility-load | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/check-facility-load.py | 0 | 24f51baf2fc06209acb295b40b7ea8e27403a1d0d60e75431689f9865c65c147 |
| parity-reference | cargo build --locked -p sim-cli | 0 | f92dab9cbe3b243772444bd8f17f10a7dd3fc483a1a264eee42aef77e5bce6e3 |
| web-check | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run check | 0 | 682a91fec0c124da65447d6b951237c8d3bdec6a469b119f666be3a05630c950 |
| web-tests | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web test | 0 | 3b017ff98f4e7cf2c247769416631865e44b45aff38e890e10396c6069b56822 |
| web-e2e | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run test:e2e | 0 | 86b2dc89261ef2ee9d434c32b7a1d729f3316a1e002fee730b8e03513409600e |
