# Windows 桌面 · 失败事务和取消

候选 faacaaa9033752f60af2dfc07019be746e32e6a0。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

Windows 11 Pro build 26300，Ryzen 7 5800X3D、32 GiB、Radeon RX 9070。

第14拍覆盖隔离的只读 t8 槽，Windows 拒绝访问（错误5），旧槽 SHA-256 完全相等。点击截断坏槽载入，界面显示 JSON EOF；退出错误页面、Alt+F4 后取消，仍是原世界第14拍。恢复可写后成功持久保存第14拍并再切换到故障场景。异步回调交错的时序由状态测试覆盖。

- native-J04-01-frame-019.png · 8ab6439a11949877285704340a50088d3744e9063da4ae81d61eaf8f8846fd4f
- native-J04-02-frame-020.png · 741275fff9844542f9d7ed62b0bbb97ebbd25deb8c3c7567a8b28a671f2c795b
- native-J04-03-frame-023.png · e63a6e5568b73ea9b064884e5a8e968906a69288c247271c1b8d0433fc3dc9c2
- native-J04-04-frame-024.png · ceb1766c67ebdfdb3849de0153cb1bb21d9ab644368982c07720c62628092a35
- native-J04-05-frame-029.png · 9eaa3bbcc7d0dfec35c9a38d692935ec6c587bb0b98262ac1229974da07c7a7b
- native-J04-06-storage-failure-faacaaa.json · 153265cfc0ef516b8004b9ba2a166b4d0da3f55b0de66116928177ba4e61b06a
