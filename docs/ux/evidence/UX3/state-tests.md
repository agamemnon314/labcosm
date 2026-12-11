# 存档、失败及异步回调的直接断言

候选 7636cba2ff723a220be8b8a10ccf2b55c0924b52。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

sim-app 36 项通过。本卡九项覆盖同一进程内版本与来源拒绝、真实 I/O 失败、当前及候选槽失效、同代与跨代异步顺序。手算时刻见 design.md。

- test app::save_tests::choosing_new_world_while_continue_is_reading_keeps_catalog_and_ignores_the_old_reply ... ok
- test app::save_tests::controller_and_paused_world_commands_each_invalidate_a_pending_save ... ok
- test app::save_tests::cancelled_read_duplicate_and_previous_generation_cannot_install_a_world ... ok
- test app::save_tests::failed_or_cancelled_io_preserves_previous_slot_and_the_unfinished_departure ... ok
- test app::save_tests::a_candidate_loses_its_save_point_when_the_departing_world_overwrites_or_deletes_its_slot ... ok
- test app::save_tests::delayed_commit_only_cleans_its_captured_revision_and_never_accepts_two_transactions ... ok
- test app::save_tests::envelope_preserves_live_process_identity_and_both_controller_recipes_without_advancing ... ok
- test app::save_tests::invalid_envelopes_and_slot_mismatches_preserve_dirty_original_and_recent_slot ... ok
- test app::save_tests::failed_native_write_and_publish_preserve_old_file_and_clean_temporary_files ... ok
