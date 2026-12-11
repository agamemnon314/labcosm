use super::{save::Slot, save_io::Reply, save_transaction::Operation, *};

fn session(name: &str) -> Session {
    let p = ScenarioPreset::S17Physical;
    Session::build(p, p.load_scenario(), name.into(), 0.).unwrap()
}
fn slot(at: u64) -> Slot {
    Slot {
        id: "a0123456789012345678901234567890".into(),
        name: "进行中的过程".into(),
        millis: 300,
        tick: at,
    }
}
fn finish(app: &mut PdLabApp, id: u64, result: Result<Option<String>, String>) {
    app.finish_save(Reply { ticket: id, result }, &egui::Context::default(), 33.);
}

#[test]
fn envelope_preserves_live_process_identity_and_both_controller_recipes_without_advancing() {
    for scripted in [false, true] {
        let mut source = session("已命名世界");
        source.demo_script_enabled = true;
        source.step_demo(6);
        source.demo_script_enabled = scripted;
        let view = source.world.view();
        let id = slot(6);
        let data = source.capture(id.clone()).unwrap();
        let mut restored = Session::from_save(&data, Some(&id.id), 50.).unwrap();
        assert!(restored.world.is_paused() && restored.last_time_secs.is_none());
        assert!(!restored.is_dirty() && restored.selected.is_none());
        assert_eq!(restored.name, "已命名世界");
        assert_eq!(restored.demo_script_enabled, scripted);
        assert_eq!(restored.world.now_tick().0, 6);
        assert_eq!(restored.world.view().station.process, view.station.process);
        assert!(view.station.process.is_some());
        assert_eq!(restored.world.view().samples, view.samples);
        restored.step_demo(6);
        source.step_demo(6);
        assert_eq!(
            restored.world.save_snapshot_json().unwrap(),
            source.world.save_snapshot_json().unwrap()
        );
        assert!(Session::from_save(&data, None, 50.).unwrap().is_dirty());
    }
}

#[test]
fn invalid_envelopes_and_slot_mismatches_preserve_dirty_original_and_recent_slot() {
    let mut app = PdLabApp::default();
    app.replace_session(session("现场"));
    let s = app.active.as_mut().unwrap();
    s.step_demo(2);
    s.selected = Some(SelectedTarget::Worker(s.scenario.worker.id));
    let active = s.world.save_snapshot_json().unwrap();
    let valid = s.capture(slot(2)).unwrap();
    let root: serde_json::Value = serde_json::from_str(&valid).unwrap();
    let mut failures = vec!["{".to_owned()];
    for (key, new_value) in [
        ("/format", "v900"),
        ("/core_format", "v0"),
        ("/snapshot/schema_version", "v0"),
        ("/controller", "unavailable"),
        ("/source", "unknown"),
    ] {
        let mut doc = root.clone();
        *doc.pointer_mut(key).unwrap() = new_value.into();
        failures.push(doc.to_string());
    }
    for (field, value) in [
        ("controller_version", serde_json::json!(98)),
        ("layout", serde_json::Value::Null),
    ] {
        let mut doc = root.clone();
        doc[field] = value;
        failures.push(doc.to_string());
    }
    let mut changed = root.clone();
    changed["slot"]["tick"] = 45.into();
    failures.push(changed.to_string());
    for json in failures {
        let id = app.saves.begin(app.generation, Operation::Import).unwrap();
        finish(&mut app, id, Ok(Some(json)));
        assert!(app.error.is_some());
        let s = app.active.as_ref().unwrap();
        assert_eq!(s.world.save_snapshot_json().unwrap(), active);
        assert!(s.is_dirty() && s.selected.is_some() && s.save.slot.is_none());
        assert_eq!(app.generation, 1);
    }
    assert!(Session::from_save(&valid, Some("b0123456789012345678901234567890"), 0.).is_err());
    let mut edited = root;
    edited["layout"]["room"]["width"] = 20.into();
    assert!(Session::from_save(&edited.to_string(), None, 0.).is_err());
}

#[test]
fn delayed_commit_only_cleans_its_captured_revision_and_never_accepts_two_transactions() {
    let mut app = PdLabApp::default();
    app.replace_session(session("测试"));
    app.active.as_mut().unwrap().step_demo(100);
    let s = app.active.as_ref().unwrap();
    let captured = s.capture(slot(100)).unwrap();
    let op = Operation::Write {
        slot: slot(100),
        point: s.revision(),
        leave: false,
    };
    let id = app.saves.begin(app.generation, op).unwrap();
    assert!(!app.saves.cancel_read());
    assert!(app.saves.begin(app.generation, Operation::Import).is_err());
    app.active.as_mut().unwrap().step_demo(20);
    finish(&mut app, id, Ok(Some(String::new())));
    let s = app.active.as_ref().unwrap();
    assert!(s.is_dirty());
    assert_eq!(s.save.slot, Some(slot(100)));
    assert_eq!(
        Session::from_save(&captured, None, 0.)
            .unwrap()
            .world
            .now_tick()
            .0,
        100
    );
    assert_eq!(s.world.now_tick().0, 120);
    let fresh = app
        .saves
        .begin(
            app.generation,
            Operation::Write {
                slot: slot(120),
                point: s.revision(),
                leave: false,
            },
        )
        .unwrap();
    finish(&mut app, id, Err("过期".into()));
    assert!(app.saves.pending.is_some() && app.error.is_none());
    finish(&mut app, fresh, Ok(Some(String::new())));
    assert!(!app.active.as_ref().unwrap().is_dirty());
    finish(&mut app, id, Ok(Some(String::new())));
    assert_eq!(app.active.as_ref().unwrap().save.slot, Some(slot(120)));
}

#[test]
fn controller_and_paused_world_commands_each_invalidate_a_pending_save() {
    for controls in [true, false] {
        let mut app = PdLabApp::default();
        app.replace_session(session("手动"));
        let s = app.active.as_mut().unwrap();
        let old = s.revision();
        let op = Operation::Write {
            slot: slot(0),
            point: old,
            leave: false,
        };
        let ticket = app.saves.begin(app.generation, op).unwrap();
        if controls {
            for _ in 0..2 {
                s.dispatch_world_action(&s.world.view(), HudAction::ToggleDemoScript, 2.);
            }
        } else {
            let v = s.world.view();
            let pickup = sim_core::PhysicalAction::PickupSample {
                worker_id: v.worker.id,
                sample_id: v.samples[0].id,
                slot_id: v.samples[0].home_slot,
            };
            s.run_command(sim_core::Command::SubmitAction { action: pickup }, 2.);
        }
        assert_ne!(s.revision(), old);
        finish(&mut app, ticket, Ok(Some(String::new())));
        let s = app.active.as_ref().unwrap();
        assert!(s.is_dirty() && s.world.is_paused());
        assert_eq!(s.world.now_tick().0, 0);
    }
}

#[test]
fn cancelled_read_duplicate_and_previous_generation_cannot_install_a_world() {
    let mut app = PdLabApp::default();
    app.replace_session(session("当前"));
    let a = session("旧 A").capture(slot(0)).unwrap();
    let b = session("新 B").capture(slot(0)).unwrap();
    let first = app.saves.begin(app.generation, Operation::Import).unwrap();
    assert!(app.saves.cancel_read());
    let second = app.saves.begin(app.generation, Operation::Import).unwrap();
    assert!(app.saves.begin(app.generation, Operation::Import).is_err());
    finish(&mut app, first, Ok(Some(a.clone())));
    assert_eq!(app.active.as_ref().unwrap().name, "当前");
    finish(&mut app, second, Ok(Some(b)));
    assert_eq!(app.page, Page::Confirm);
    app.discard(&egui::Context::default());
    assert_eq!(app.generation, 2);
    assert_eq!(app.active.as_ref().unwrap().name, "新 B");
    let write = app
        .saves
        .begin(
            app.generation,
            Operation::Write {
                slot: slot(0),
                point: app.active.as_ref().unwrap().revision(),
                leave: false,
            },
        )
        .unwrap();
    app.replace_session(session("第三个同号人员的世界"));
    finish(&mut app, write, Ok(Some(String::new())));
    finish(&mut app, second, Ok(Some(a)));
    let s = app.active.as_ref().unwrap();
    assert_eq!(s.name, "第三个同号人员的世界");
    assert!(s.save.slot.is_none() && s.is_dirty() && s.selected.is_none());
}

#[test]
fn failed_or_cancelled_io_preserves_previous_slot_and_the_unfinished_departure() {
    let mut app = PdLabApp::default();
    app.replace_session(session("现场"));
    let s = app.active.as_mut().unwrap();
    s.save.slot = Some(slot(0));
    s.save.written = Some(s.revision());
    s.step_demo(1);
    app.request(Destination::Main);
    let s = app.active.as_ref().unwrap();
    let write = app
        .saves
        .begin(
            app.generation,
            Operation::Write {
                slot: slot(1),
                point: s.revision(),
                leave: true,
            },
        )
        .unwrap();
    finish(&mut app, write, Err("配额不足".into()));
    assert_eq!(app.error.as_deref(), Some("配额不足"));
    assert!(app.pending.is_some() && app.page == Page::Confirm);
    let s = app.active.as_ref().unwrap();
    assert!(s.is_dirty());
    assert_eq!(s.save.slot, Some(slot(0)));
    app.cancel();
    let import = app.saves.begin(app.generation, Operation::Import).unwrap();
    finish(&mut app, import, Ok(None));
    assert!(app.pending.is_none() && app.active.is_some());
    assert_eq!(app.active.as_ref().unwrap().world.now_tick().0, 1);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn failed_native_write_and_publish_preserve_old_file_and_clean_temporary_files() {
    use std::{
        fs,
        io::{self, Write},
    };
    let dir = std::env::temp_dir().join(format!("labcosm-ux3-{}", save_io::new_id(1)));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("slot.labcosm");
    save_native::publish(&path, true, |f| f.write_all(b"old")).unwrap();
    assert!(
        save_native::publish(&path, false, |f| {
            f.write_all(b"partial")?;
            Err(io::Error::other("injected"))
        })
        .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), b"old");
    assert!(save_native::publish(&path, true, |f| f.write_all(b"collision")).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"old");
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let reader = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        assert!(save_native::publish(&path, false, |f| f.write_all(b"cannot replace")).is_err());
        drop(reader);
        assert_eq!(fs::read(&path).unwrap(), b"old");
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    save_native::publish(&path, false, |f| f.write_all(b"new")).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"new");
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn a_candidate_loses_its_save_point_when_the_departing_world_overwrites_or_deletes_its_slot() {
    for deleting in [false, true] {
        let mut app = PdLabApp::default();
        let mut first = session("原运行");
        first.step_demo(10);
        let meta = slot(10);
        let bytes = first.capture(meta.clone()).unwrap();
        let mut live = Session::from_save(&bytes, Some(&meta.id), 0.).unwrap();
        live.step_demo(1);
        app.replace_session(live);
        let read = app
            .saves
            .begin(app.generation, Operation::Read(meta.id.clone()))
            .unwrap();
        finish(&mut app, read, Ok(Some(bytes)));
        assert_eq!(app.page, Page::Confirm);
        let op = if deleting {
            Operation::Delete(meta.id.clone())
        } else {
            Operation::Write {
                slot: slot(11),
                point: app.active.as_ref().unwrap().revision(),
                leave: true,
            }
        };
        let ticket = app.saves.begin(app.generation, op).unwrap();
        finish(&mut app, ticket, Ok(Some(String::new())));
        if deleting {
            app.discard(&egui::Context::default());
        }
        let restored = app.active.as_ref().unwrap();
        assert_eq!(restored.world.now_tick().0, 10);
        assert!(restored.is_dirty() && restored.save.slot.is_none());
        if !deleting {
            assert_eq!(app.saves.rows[0].slot.as_ref().unwrap().tick, 11);
        }
    }
}

#[test]
fn choosing_new_world_while_continue_is_reading_keeps_catalog_and_ignores_the_old_reply() {
    let mut app = PdLabApp::default();
    let meta = slot(0);
    let json = session("旧世界").capture(meta.clone()).unwrap();
    let ticket = app
        .saves
        .begin(app.generation, Operation::Read(meta.id))
        .unwrap();
    app.open_catalog();
    assert_eq!(app.page, Page::New);
    finish(&mut app, ticket, Ok(Some(json)));
    assert_eq!(app.page, Page::New);
    assert!(app.active.is_none());
    assert_eq!(app.generation, 0);
}

#[test]
fn layout_in_world_loader_points_to_editor() {
    let initial = session("仍在运行的世界");
    let layout =
        serde_json::json!({"format": super::maps::LAYOUT_FORMAT, "layout": initial.scenario});
    let result = Session::from_save(&layout.to_string(), None, 0.);
    assert!(result.err().unwrap().contains("布局编辑器"));
}
