# Chrome 持久事务失败和异步取消

候选 7636cba2ff723a220be8b8a10ccf2b55c0924b52。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

真实刷新前保护、正常离开取消、下载/上传、坏文件、未知封套/Core/控制器与存储不可用均在实际 UI 操作。对覆盖事务注入 abort 前后槽与索引摘要相同，为 3184e42fff27f599ba69d1d139f712854877b4f0f0df130389e533128c0af1db。存储不可用仍可导出当前运行。具名删除确认与取消、保留另一槽、同槽覆盖后装回旧的第 1 拍仍未保存均通过。在首页继续的慢读取转到新建目录，迟到 3.8 秒后仍留在目录。取消 A 再导入 B，A 迟到也未替换 B。数据与原始步骤见同目录 verification.json、observations.jsonl、input.jsonl。

- web-08-exit-guard.png · c47a6e6161fcf92df1188023639795a933e94e00c6ecd29c2f07b30c20d37426
- web-10-interrupted.png · e283ba8b397736d5fbe971411a0238196ea5f4adad0c78fe0a00f7d6088dcca2
- web-11-invalid.png · 403f8f4989e8b6f527e311beb89dcb5516883859893b6d6055f9b9e43737078b
- web-17-dirty-restored.png · c5d9fa042472fb7978069751fa79c3cd04cc4d0a77f4ca985b3e6e2c64ea7724
- web-20-controller.png · c8eedb9e349d7a3d7563e9a53d6b34a12d2cc7dcd005d938c5a055e194693fd4
- web-27-reading.png · cf4ec7e55d1f5b8827f7c4818ed066c8f078eaf7d77d6397dc95a5e12fded2ec
- web-30-late-reply.png · dd9b9655e336094ed98cc8b4d93918d9bbaf9750c6cb168888ee188d8fbddf9c
- web-32-after-late-catalog.png · cbf469c5ae7b118a084130986a8f84649a7a0d5991daa44c7051a43d0b347d97
