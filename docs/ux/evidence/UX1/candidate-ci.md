# UX1 候选验证

候选 825c2ebe8251406c0c03a60b9411ac614a670c6b。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

Windows 本地使用仓库固定工具链依次执行下列命令。Web 依赖使用离线缓存。每项退出 0，原始日志位于 artifacts/ux-ci/UX1/825c2ebe8251406c0c03a60b9411ac614a670c6b/，以下为可跨机器核对的日志指纹和命令。

| 命令 | 退出码 | 原始日志（统一 LF）SHA-256 |
| --- | --- | --- |
| cargo fmt --all -- --check | 0 | e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 |
| cargo build -p sim-app --bin labcosm --locked | 0 | 9619e9fe6660a69a8b6b16721c8daf453da310011f31a1a1f0a6fb69e1950563 |
| npm --prefix web ci --offline | 0 | 4b1a22cfd38085cde0b1038285f029494902f5f8d24602f23a0e67a9302742f9 |
| npm --prefix web run build:wasm | 0 | 41b97099fbfd0918d9b35dfa58babadeda4bba79663d31ac8067945fc74d0f6f |
| npm --prefix web run build | 0 | 05dffdcbc9b460f6ca48aa987145c42c9e32bf5f1f389d2d71d0ee61bc19a552 |
| python scripts/check-architecture.py --enforce | 0 | ce1e5df7e8a7295c4dcdabfb6906d6391c65f970f9461ecdb505125083aff323 |
| python scripts/research/test-physical-architecture.py | 0 | 94f7f87d6f8cbcd4fa58cd7f08e000039b850c645cbced8f3f2e36e5212b20d7 |
| python scripts/check-tracked-assets.py | 0 | b856674d3689f8465ebd981949ad1b2695e5f1994a5a70981209605bed162500 |
| python scripts/test-tracked-assets.py | 0 | e0cb81e8d72d57e5a525d7c8a1a8b19876e5e107ecaac6b894c68a824c9566fb |
| python scripts/research/verify-rimworld-1.7-local.py | 0 | f9543a653d77da85c151a993a85220dea9cbd6104549edb08f0e1a3098e75500 |
| python -c import json;d=json.load(open('research/rimworld-1.7.5028.lock.json',encoding='utf8'));assert d['schema_version']==2 and d['audited_decompiled_files'] and d['evidence_claims'];print('lock schema OK') | 0 | 25fa0fa16bdc1b0f529f9d1cbb3dda8eb5d873ae677c43964a98bc8b5c648e42 |
| cargo clippy --workspace --all-targets --locked -- -D warnings | 0 | edb03ffafdc20291b4df80ebe661a2d1e096c50c861fa7a68355c5a70e0c9518 |
| cargo clippy -p sim-core -p sim-wasm -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings | 0 | 5d3361dfef0b95502181a39327754d44438c35dfd238196998ad2ae4e169f87d |
| cargo clippy -p sim-wasm --target wasm32-unknown-unknown --all-targets --locked -- -D warnings | 0 | cf6ba7bc2953694c0b3c83b29e965bfe60dd9c6431a75f5f35cf2c7710ead3a3 |
| cargo test --workspace --locked | 0 | bb06f721427f6cd7fe07528cfd997efa4d0a9ef92c1dc7e4f4da395fe3f646ec |
| python scripts/check-facility-load.py | 0 | 1ab26070c2227d4bdf49c5812f9979c6129bc2974cd5f6a3efd2dc42e098d0c9 |
| cargo build --locked -p sim-cli | 0 | 103716860f5a70500053b39c6462ba270b00eba9c3d8e7c45c4e056622142072 |
| npm --prefix web run check | 0 | 682a91fec0c124da65447d6b951237c8d3bdec6a469b119f666be3a05630c950 |
| npm --prefix web test | 0 | 0115e050730095fa7b53b3bcb94cd8d2b622a30572fa1a10e4dec27ed1327291 |
| npm --prefix web run test:e2e | 0 | 86b2dc89261ef2ee9d434c32b7a1d729f3316a1e002fee730b8e03513409600e |

工作负载完成 5000 拍，7 台活跃设备有周转，停滞对照按预期识别 WrongProcess。Web e2e 验证静态资源与 WASM 过程，实际 GUI 另见双端旅程。未运行 GitHub 托管的 Ubuntu runner。
