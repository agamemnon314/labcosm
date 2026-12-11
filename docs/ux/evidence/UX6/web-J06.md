# WebGL2 布局与运行分开持久化

候选 de6b14ec47507d19ae031865187be30be8ad4d2b。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

独立 Chrome，1280×720、100%。editor 共 128 步，通过 UI 验证原地重复放置及一次撤销；真实布局和世界导入错误、写入失败和旧世界保存失败后恢复均有可操作出口。只脏世界的刷新触发浏览器确认并可取消；写入布局只清布局 dirty。原始观察与可复跑输入附后。

- web-replay.cjs · 369e70c5ef2a968293115d34c441281a68ca028b03506a2bd137755e6c749a78
- web-verification.json · e6c5861355208f4fea21c72db732c57e23e35bc8eb23794ea1e8ec263a1cedf4
- web-editor-inputs.jsonl · 8d7f34bb5d5b9c2026258eb3f00a6566d7bdb845e8318535aebaeb666022177b
- web-editor-observations.jsonl · 73bc140ac5c09090c5ef221baf22a54053158fa2692ef647ff44afc0bcedb83f
- web-editor-06-invalid.png · 7849dbb143beb34455169cb713c5798ceefd1980f445390de6fea40c9059457e
- web-editor-13-single-undo.png · 82452f0212e3beceb69277b3a5ae0c8715342395bc0f50826b8fc023d1d52736
- web-editor-15-world-file-in-editor.png · ded1118a3ce666a2ee59a95513b42985129075deb17a3e5cc885f413aa31f2fb
- web-editor-19-stay-on-save-error.png · 71f4fbd4b392a7a1d375e8ff6362b3afd0a52257320e14574f8d84b32a7a81b9
- web-editor-20-world-guard.png · 88045af205daade0afca5551b73fd7e00b4fb0322d25de937f345c17adfe4ee5
- web-editor-23-world-save-failed.png · a6f398787c9959b40b6b7924830afb5ed6907b1aeb3c99783b5afa3a6dc89e6f
- web-editor-24-recovered.png · eb3b36a97f99282c4f1cf86c6a8dcb79a1e3271e42d74de272ada771b2bdf8ef
- web-editor-27-still-dirty.png · 319926b4c5d349a938b6f7d6d3bb887d5571f7929b4131224f0840808b5a8eea
- web-editor-29-world-wrongtype.png · 5509d58d00c01e7a3d26c657c3ce3ad09143e4230649524c36203538ced0cbbc
- web-editor-38-world-from-layout.png · 7fb41da9e60239fab204a3a7d652331669bc8dce6995408f63f45867cca31434
