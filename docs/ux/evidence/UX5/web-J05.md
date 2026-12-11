# WebGL2 维修、重复拒绝与浏览器刷新

候选 0183b71af2a6e9d8729bda484bb08c28702b4700。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

独立 Chrome 操作者在第 0 拍看到故障确认仍持续，定位分析仪、选择陈澄并移动两格，第 2 拍受理维修、第 3 拍暂停保存、第 4 拍真实完工。第 4 拍再发生故障，产生独立未读轮次。两次无效移动指令合并为一条 ×2，能定位实际执行者；会话保存消息没有定位。真实刷新和读入复发存档后，消息页保持空白，物理历史仍可查到较早的维修完工。推进到第 18 拍仍只有一条告警变化。改载第 3 拍运行再完成，只生成一条新完工消息。159 条实际浏览器操作或取帧记录结束，未出现页面异常。

- web-replay.cjs · 9d83c1803b3b0023abc927eb4f14f986ad9646a4bce54bf2a35a44a31db5dab4
- web-input.jsonl · 5d45c9410d8f8f582f7062317cce2194317d44d340541dfdbdb6059be385f8d4
- web-observations.jsonl · 33e12b107a01c0b4564645f55f0d343079646ec875d37ff086f1dea624da0c6a
- web-06-one-alert.png · 679df0af625afc27abb1ad1ac2e37f4589f623bd2300a078efdf855089ff80ff
- web-08-locate.png · e507151ece1cfb4c10fccb329f1d6028d43bd071c946e088b8a077b6a124486d
- web-10-worker-explicit.png · 7a34ea62f037afc8a76bc48f91c3ee9c3ba85e53b0e420373a89ae4b1f309f10
- web-14-at-gate.png · a069c4347d71d35c94f67a6a484f4ce99e19821c33146f93a610e30164d53b65
- web-16-same-alert-maintaining.png · 431e43f67a9551a6f91a06cbe342b0f606b77d9f28780648f17b41002391a9ea
- web-19-half.png · af997e949a4fd0d07e2a019c91d16016c12544827d705da21ec2fc6ba10f74e3
- web-24-serviced.png · a8a059ccb41a62baa8d36044e96058a7049a8756b2f3ca6a0168340487d3c345
- web-26-no-current.png · 0be68872a872f824a6782e848307420f6d78ed08bf7d61f5ad1d285ea41d7c0a
- web-38-episode-timeline.png · cfd7c8ce25666d89fe1d872b83ed6025418d20ac0fe7cbe97ce4836cee1f651a
- web-39-new-unread.png · 73742ebed922276c6513530d2cbc4bfd76f500c19201521ba29a9bed683b618c
- web-41-merged-and-host.png · b6810e328013008cf1919180ce26a22c56f3f9c52f12e752cd685871e9863658
- web-46-no-replay.png · 07a756983bf31eec5427942e5810d47fdb0eb9e070ec6b138099f76a10bd8fb3
- web-47-older-event.png · a330a390f9eaed5a2853b1f833673643aef6ad2fbf332cf4294d0cdb0ef0dfa0
- web-52-one-after-ticks.png · c58822720df05e98bb93f3ca4493143cd3dfa72540981809896a6be7160d5775
- web-59-one-new-completion.png · 8b322a821e73ffce6aead210af524e2b6d9ccf132ea6f31ecc7ac740645ef6c1
- web-verification.json · 825403f9a294d99e3b805ddd2b94d4992390af2632218477ca9059811c10740e
