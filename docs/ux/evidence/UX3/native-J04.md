# Windows 拒绝覆盖、坏槽与关闭保护

候选 7636cba2ff723a220be8b8a10ccf2b55c0924b52。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

仅在隔离的测试数据目录为第 6 拍槽设置只读属性，新增截断 JSON 的独立坏槽。现场在第 18 拍时覆盖只读槽，系统返回错误 5，菜单显示仍有未保存进展。失败前后同一槽的 SHA-256 均为 bc0018c34edd10f6f8bdbd2cb71b2f45c748aa5e661e4d4b58396252db725fa8。点载入坏槽显示具体解析错误，世界仍在。恢复测试文件属性后，读有效旧槽并选择保存并继续。磁盘槽变为第 18 拍（SHA-256 397fe7186d44121c2d0910fd388b2c8fe84b48ad33ac9101b19354939f25c599），而接着安装的旧世界停在第 6 拍且标为未保存；正常关闭提示可取消，取消后仍有同一会话。写中断和迟到应答的精确时序由 state-tests 补充。

- native-denied.png · e58316904247044747943b52e9a0e2015cc0ff7aa123ccaebc9edd8917d4641b
- native-corrupt.png · 0cfc1f138fcdf1f4944feb9e5d637f77713454a185eccb9fd22a535873c9df2b
- native-older-world.png · 8fd43061a6b5a7f9d31b2de9e5034414602c8371ba7c18d372b4e25279ea334e
- native-older-dirty.png · 0acbaa0f93830bb711e9c7e93e04399b09211bdb6373a802e6723ec4f9ac88e3
- native-close-guard.png · 88ed49ffeae984f6b9a8adeca9fcfe1560782814643dcb1ae84246a8911b84ba
- native-close-cancel.png · 0629ac9b91e6bf223ade2adcfeda704004417ae919da332ae0221ba235036d31
