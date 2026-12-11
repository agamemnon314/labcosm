# 固定候选完整本地验证

候选 faacaaa9033752f60af2dfc07019be746e32e6a0。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

Windows 本地运行 20 项门禁，全部退出 0。原始输出在 artifacts/ux-ci/UX7/faacaaa9033752f60af2dfc07019be746e32e6a0。远程 CI 未运行。

| 门禁 | 命令 | 退出码 | 原始日志 SHA-256 |
| --- | --- | --- | --- |
| fmt | cargo fmt --all -- --check | 0 | e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 |
| native-binary | cargo build -p sim-app --bin labcosm --locked | 0 | 7da9af4668873673f795ff23facd5227580fb9f9efbab975c92137430bdf5f6c |
| npm-ci | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web ci --offline | 0 | 5ad7260ba01aa9157b0b67fd4050636e4f6b1ac5af37a2b360069408c4c680ec |
| wasm-build | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run build:wasm | 0 | c252f5e543624d33866269742f13822b876582adde430dd3d2c6387cf21fcc49 |
| web-build | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run build | 0 | 05dffdcbc9b460f6ca48aa987145c42c9e32bf5f1f389d2d71d0ee61bc19a552 |
| architecture | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/check-architecture.py --enforce | 0 | 9c26507b6e090a3827cdd711118e81248bcdc5d19f5ba47fab3b1e6f03363b1b |
| physical-architecture | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/research/test-physical-architecture.py | 0 | 989f9a1dd82334378e3bbd7dd99f279e814585c68915e020b3bbce98b4db83c5 |
| tracked-assets | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/check-tracked-assets.py | 0 | 0d9ea49ab822ea3e335538b5127bda55d4fe07a2263738a3e1e33d9692a0a2f0 |
| asset-tests | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/test-tracked-assets.py | 0 | 33e471c0115b644eac64a04717c1c29496610747f1972560ada401324861e778 |
| reference | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/research/verify-rimworld-1.7-local.py | 0 | a0e3e87959ba47c7cdca84eb546ddaf2493a5070c96e43fd13b870f232139576 |
| lock-schema | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe -c import json;d=json.load(open('research/rimworld-1.7.5028.lock.json',encoding='utf8'));assert d['schema_version']==2 and d['audited_decompiled_files'] and d['evidence_claims'];print('lock schema OK') | 0 | a7604e3ac3ef2a9bc455577bced1e7869822b87db0ca9511269e7591c8a37e9e |
| clippy-native | cargo clippy --workspace --all-targets --locked -- -D warnings | 0 | 53ef1a79ce8f91794c307c7ed89ea6f4438e216da197da40c615084990e350d3 |
| clippy-wasm-libs | cargo clippy -p sim-core -p sim-wasm -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings | 0 | ea1be55cf1f47563fb83c1be801479d4a5bc7e483dd0924f8a46c5106b440f3d |
| clippy-wasm-targets | cargo clippy -p sim-wasm --target wasm32-unknown-unknown --all-targets --locked -- -D warnings | 0 | 0b53209db424367e80c52cd8cde8b75e37af110438a0efde777104a1463956de |
| workspace-tests | cargo test --workspace --locked | 0 | e121aa106346d36542067ce8f5aa4144f0adedb10773063aa5581cd80f0d19ea |
| facility-load | C:/Program Files/WindowsApps/OpenAI.CodexPrimaryRuntime.v26-1209-1414-0_26.1209.1414.0_x64__3k8sg7r9htsxt/dependencies/python/python.exe scripts/check-facility-load.py | 0 | d2d31dd29b06131c075779a1c0b76b3c7b06104c280f1711ad1fa1368b0730b6 |
| parity-reference | cargo build --locked -p sim-cli | 0 | 825325d1dba4a0b13e2a90e26a106bbc56856947737b406c2d6709af4e2e1e69 |
| web-check | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run check | 0 | 682a91fec0c124da65447d6b951237c8d3bdec6a469b119f666be3a05630c950 |
| web-tests | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web test | 0 | 35f55b044f8edec6392bf458a875224a7d401a38a9a7789c6c4d1d2de03d21ca |
| web-e2e | C:\Users\agame\Documents\Codex\tools\pd-world\node\node.exe C:\Users\agame\Documents\Codex\tools\pd-world\node\node_modules\npm\bin\npm-cli.js --prefix web run test:e2e | 0 | 86b2dc89261ef2ee9d434c32b7a1d729f3316a1e002fee730b8e03513409600e |
