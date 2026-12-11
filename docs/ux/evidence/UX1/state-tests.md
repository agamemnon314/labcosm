# UX1 状态与输入回归

候选 825c2ebe8251406c0c03a60b9411ac614a670c6b。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

cargo test --workspace --locked 的 sim-app 通过全部 20 项。以下六项针对本卡的错误分支和实际状态。

- test app::session_tests::resize_and_drawer_changes_preserve_actual_zoom_and_world_anchor_until_fit ... ok
- test app::session_tests::menu_visibility_and_speed_preserve_pause_and_do_not_replay_elapsed_time ... ok
- test app::session_tests::regression_scenarios_keep_their_controller_only_at_the_explicit_development_entry ... ok
- test app::session_tests::new_session_is_explicit_and_a_rejected_or_cancelled_replacement_keeps_the_original ... ok
- test app::session_tests::a_complete_pointer_gesture_in_one_frame_pans_exactly_once ... ok
- test app::session_tests::one_key_event_has_one_consumer ... ok
