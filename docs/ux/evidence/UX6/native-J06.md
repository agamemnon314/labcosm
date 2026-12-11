# Windows 布局编辑与旧会话隔离

候选 de6b14ec47507d19ae031865187be30be8ad4d2b。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

Windows 原生进程 29092，2160×1350，系统 150%。第 4 拍暂停。由整厂切到 8×6 初始布局后，门在地板 (5,4) 显示红框和原因，Esc 回查看。在 (5,1) 放反应器，重复点击被拒绝；一次撤销回到一台设备。再次放置后，离开、换图、导入均可取消。分别在隔离存储的布局路径及世界目录制造真实 Windows 写入失败，两个候选均未覆盖旧数据；取消回编辑器仍有两台设备。恢复写入条件后保存布局，返回的一台设备世界仍停在第 4 拍，菜单仍提示运行未保存。双向误载都显示错误；运行导入布局的错误使用底层字段名，留待 UX7 改善。用编辑过的布局新建后，第 0 拍有两台设备且保留新名称。

- native-invalid-preview.png · b36ca778aa613c6f899e2a3cbff488d1d72ff07b374a86d7882bc229555b74e5
- native-valid-preview.png · c4e3e3193149b85f8ecd8d53d29aad1a8db1107277344333814f5bd4744c62e9
- native-occupied.png · 1b93b10e74afe79f9b906c9d8f3ff17f54eda13f8ec02929488d555bd63ca2d5
- native-undo.png · b65a487fd5bfd4fbd81e4d0142f3a2c2cc38bc966aa41a2fc69dcfb670040b04
- native-cancel-open.png · 43a977bbd1cf40b870d53947aac5de1aa3ea771fe4900c40ce81c0a8addd0102
- native-cancel-import.png · 0b82549afe7907f107cacdc54b8234947bbfbd9c931c94b6b2aa82b08362c3b5
- native-layout-write-error.png · ea574214d56ab364aa364b5928ac828a96af5295bd38f28e2357c635e033c860
- native-world-write-error.png · e3da77c2ce34ea5d2b773a17488b5ed02538ca2b05c63eb8d101d09a28aef2f1
- native-draft-survives.png · 3b1de51f638725bb40da93b09333fd9393f9fe8ec379ac769c260e01e606b05f
- native-world-still-dirty.png · b3160d17cfa64301d63e0e77648edd09d5c1d94a06ac319856c3015ebd67e0ea
- native-reject-layout-in-world.png · 88c170eec5b140f988fe0e1edd321f2aac97500ea3bf37d9c455c75dae5f0747
- native-cold-reject-world-in-editor.png · fb87fe672f93c83fbc872c6d27f90fee736283718529274314709ba146cbce0a
- native-cold-new-world.png · 9b22d1d13b15a84790364d4c0f1385c4688379100f0402dc1af4b6b0f27d3454
