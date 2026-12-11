# Chrome 两种缩放的真实输入和相机

候选 bcddf35367178709fb71bb539a25ba56fc7b9c62。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

初次候选曾出现筛选弹层外点击启动时钟。最终候选独立重跑，两个尺寸都保持 t0 暂停。输入、状态过滤、列表滚动、管理窗保留和关闭、目标落到地图、拖出、resize/restore 均由浏览器操作。三组共 405 条操作或取帧记录、123 张原始 PNG，无 pageerror 或致命错误。12 个像素区域比较包含滚动表格与固定墙面、显式定位前后以及 resize 恢复。原始材料在 artifacts/ux4-review/bcddf35367178709fb71bb539a25ba56fc7b9c62，持久证据保留了操作日志、运行摘要及关键帧。

- web-replay.cjs · 5955209c1d1e194ca8f4ae871a6e876c3888dc27836b622db196d6a842c6f068
- web-input.jsonl · 891b1169274e27f031d840a930a6ac40f7aec35f9100ea33f1df5aa230f41054
- web-supplement150.jsonl · 1d9ba7e69f87454011da14ad1827634e002fc781bffa4fc80316b4619560d862
- web-verification.json · 5ec2fc0e90c528f4550f7f74ceffed03d52a744e180773eecdabac095341c0b0
- web-100-observations.jsonl · b48826922237dda6a6d53330abdb3024d5a73967ac61203b204d00c28b43e3f1
- web-150-observations.jsonl · d3a59802cf3425a5264fb895b850700d8092ccd6e9d679d46cc2252d6aa2b796
- web-supplement150-observations.jsonl · 7a4a53d0c51b47c36809b630f0e76617eddfdc0ec405fb5e4d8b9afc0a63b1a0
- web-100-06-menu-dismiss.png · b9a8f450625a4ca8276d87fcfb1d28e3462a10c61f20725d4a47211b8e158826
- web-100-32-after-map-target.png · 0a5db525fa6da15ff64f53496385f232d23dcf507d579b57cceac506f3a7d3e9
- web-100-44-drag-out.png · 01b620a4b692c215bb83ab5f01bd47652a5a0f62faccc36dd6405ac3f9897696
- web-100-45-resized.png · 0fe42d0165df3599574984f45de3331df0c1266a514c6cb5f3c5f8254981294f
- web-100-46-restored.png · efa012bef082fa4b0342aded6e9a157620287eea5a8ad614bb02863469b85516
- web-supplement150-19-restore.png · 5b84b97295553bfc38628c895be4633bdbedba0b8e27bc20a7e0f71fd52d86a9
