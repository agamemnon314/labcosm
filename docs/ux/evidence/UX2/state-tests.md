# 选择与原子动作回归

候选 67b89ebad5f130817f82ef45d51d45199ff29f9a。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

工作区测试通过，其中 sim-app 27 项。本卡 7 项分别覆盖 12 拍物理结果、准入竞争、具名停止与过程身份、换代与取消、弹层外点击、同帧拖框及房间外取消。手算的 t0→t12 时刻与原生实操一致。

- test app::command_tests::menus_and_inspectors_share_the_actor_and_revalidate_before_submission ... ok
- test app::command_tests::secondary_click_outside_the_room_cancels_target_before_the_next_map_click ... ok
- test app::command_tests::generation_cancellation_and_multi_selection_do_not_issue_jobs ... ok
- test app::command_tests::shared_commands_complete_the_manual_twelve_tick_cycle ... ok
- test app::command_tests::stop_targets_exact_job_and_completed_process_identity_cannot_be_reused ... ok
- test app::command_tests::releasing_a_single_frame_box_uses_the_original_press_and_no_click_follows ... ok
- test app::command_tests::outside_click_dismisses_context_without_starting_the_clock ... ok
