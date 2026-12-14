use super::*;
pub const CASE: &str = include_str!("../training.json");
fn world(change: impl FnOnce(&mut Value)) -> Session {
    let mut v: Value = serde_json::from_str(CASE).unwrap();
    change(&mut v);
    Session::new(&v.to_string()).unwrap()
}
fn batch(s: &Session) -> Value {
    json!({"tick":s.tick(),"version":s.goal()["version"],"id":format!("d{}",s.tick()),"commands":[],"role":s.office.role,"epoch":s.office.epoch})
}
fn idle(s: &mut Session) {
    s.advance(batch(s)).unwrap()
}

#[test]
fn physical_timeline_replays_in_flight_and_accounts_once() {
    let mut s = world(|_| {});
    for _ in 0..5 {
        idle(&mut s)
    }
    let mut other = Session::restore(&s.save()).unwrap();
    while !s.finished() {
        assert_eq!(s.observe(), other.observe());
        idle(&mut s);
        idle(&mut other)
    }
    assert_eq!(s.trace(), other.trace());
    let n = |key: &str| s.office.activity.get(key).copied().unwrap_or(0);
    assert_eq!(
        n("busy") + n("ready") + n("rest") + n("off"),
        s.tick() * s.people.len() as u64
    );
    assert!(s.b.reports.len() > 1);
    for report in &s.b.reports {
        assert_eq!(
            s.b.log
                .iter()
                .filter(|e| e["return"] == report["id"])
                .count(),
            1
        );
    }
    assert!(s.b.log.iter().any(|e| e["reply"] == "accept"));
}
#[test]
fn private_changes_do_not_change_initial_proposals() {
    let setup = |v: &mut Value| {
        v["jobs"][0]["eligible"] = json!([4, 2]);
        for q in v["rules"]["profiles"].as_array_mut().unwrap() {
            q["duration"] = json!(80)
        }
    };
    let mut a = world(setup);
    let mut b = world(|v| {
        setup(v);
        v["away"] = json!([[4, 0, 44]]);
        v["outages"] = json!([[2, 0, 20]]);
        v["draws"]["J1"]["ok"] = json!(!v["draws"]["J1"]["ok"].as_bool().unwrap());
    });
    assert_eq!(a.observe(), b.observe());
    for s in [&mut a, &mut b] {
        let v = s.w.view();
        s.office
            .work(&s.c, &mut s.b, &mut s.w, &v, s.c.rules.as_ref().unwrap(), 0);
    }
    let intents = |s: &Session| {
        s.b.log
            .iter()
            .filter(|e| e["worker"] == 1 || e["from"] == 1)
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(intents(&a)[0]["to"], 4);
    assert_eq!(intents(&a), intents(&b));
}
#[test]
fn late_sensor_frames_and_takeover_are_checked() {
    let mut s = world(|v| v["rules"]["communication"] = json!(12));
    let mut q = batch(&s);
    q["observe"] = json!({"kind":"camera","target":1});
    s.check(&q).unwrap();
    s.advance(q.clone()).unwrap();
    assert!(s.observe()["messages"].as_array().unwrap().is_empty());
    let saved = s.save();
    q["tick"] = json!(10);
    assert!(s.advance(q).is_err());
    assert_eq!(s.save(), saved);
    let mut transfer = batch(&s);
    transfer["handover"] = json!("ai");
    s.advance(transfer).unwrap();
    assert_eq!(s.observe()["messages"].as_array().unwrap().len(), 1);
    assert_eq!(s.observe()["messages"][0]["tick"], 0);
    let mut stale = batch(&s);
    stale["epoch"] = json!(0);
    assert!(s.advance(stale).is_err());
    idle(&mut s);
    assert_eq!(s.observe()["messages"][0]["tick"], 10);
}
#[test]
fn restricted_office_and_training_separation() {
    let mut s = world(|v| {
        v["channels"] = json!([]);
        v["rules"]["rights"] = json!([]);
        v["rules"]["practice"] = json!(false);
    });
    let mut q = batch(&s);
    q["observe"] = json!({"kind":"ask","target":1});
    assert!(s.advance(q).is_err());
    assert!(s.practice(3).is_err());
    let mut q = batch(&s);
    q["commands"] = json!([{"kind":"priority","id":"J1","value":1}]);
    assert!(s.advance(q).is_err());
    let mut s = world(|_| {});
    idle(&mut s);
    let a = s.practice(9).unwrap();
    let b = s.practice(11).unwrap();
    assert_eq!(a.observe(), s.observe());
    assert_eq!(a.observe(), b.observe());
    assert_ne!(a.c.draws["J1"].delay, b.c.draws["J1"].delay);
    assert_eq!(a.save(), Session::restore(&a.save()).unwrap().save());
}
#[test]
fn calendar_rejects_a_trip_that_cannot_finish() {
    let mut s = world(|v| {
        for p in v["rules"]["profiles"].as_array_mut().unwrap() {
            p["duration"] = json!(1);
            p["shift"] = json!(0)
        }
        v["jobs"][0]["eligible"] = json!([1]);
        v["jobs"][0]["owner"] = json!(1);
    });
    idle(&mut s);
    assert!(s.b.log.iter().any(|e| e["intent"] == "J1"));
    assert!(!s.b.log.iter().any(|e| e["physical"].is_number()));
}
#[test]
fn organization_changes_real_deliveries() {
    let mut a = world(|_| {});
    let mut b = world(|v| v["rules"]["cooperation"] = json!(false));
    while !a.finished() {
        idle(&mut a);
        idle(&mut b)
    }
    assert!(!b.b.log.iter().any(|e| !e["ask"].is_null()));
    assert_ne!(a.b.reports, b.b.reports);
}
#[test]
fn expertise_changes_effort_without_changing_machine_time() {
    let mut a = world(|_| {});
    let mut b = world(|v| {
        for q in v["rules"]["profiles"].as_array_mut().unwrap() {
            q["skill"] = json!(100)
        }
    });
    while !a.finished() {
        idle(&mut a);
        idle(&mut b)
    }
    assert!(a.office.activity["handling_effort"] > b.office.activity["handling_effort"]);
    assert_eq!(b.office.activity["handling_effort"], 0);
}
#[test]
fn expired_proposals_do_not_overwrite_a_started_commitment() {
    let mut s = world(|_| {});
    let x = &mut s.b.cards[0];
    x.promise = Some((P(1), S(1)));
    x.route = Some(S(1));
    x.proposed = Some((P(4), S(2), 1, 0));
    s.b.update(&s.c, 0, 1, &s.w.view(), &s.office);
    assert_eq!(s.b.cards[0].promise, Some((P(1), S(1))));
    assert_eq!(s.b.receipts.last().unwrap()["status"], "expired");
}
#[test]
fn overlaps_are_one_outage_and_unsupported_modes_fail_closed() {
    let mut s = world(|v| v["outages"] = json!([[1, 5, 15], [1, 1, 10], [1, 15, 18]]));
    idle(&mut s);
    assert!(s.w.view().stations[0].supply_interrupted);
    idle(&mut s);
    assert!(!s.w.view().stations[0].supply_interrupted);
    assert!(Session::new(&CASE.replace("EjectToOutput", "HoldInChamber")).is_err());
}
#[test]
fn explicit_camera_switch_replaces_the_scheduled_capture() {
    let mut s = world(|_| {});
    for target in [1, 1, 2] {
        let mut q = batch(&s);
        q["observe"] = json!({"kind":"camera","target":target});
        s.advance(q).unwrap();
        let f = s.observe();
        assert_eq!(f["messages"].as_array().unwrap().len(), 1);
        assert_eq!(f["messages"][0]["target"], target);
    }
}

fn relay_world() -> Session {
    world(|v| {
        let slots = v["scene"]["storage_slots"].as_array_mut().unwrap();
        for i in 1..=2 {
            slots.push(json!({"id":100+i,"name":format!("relay {i}"),
                "pos":{"x":1+i,"y":5},"interaction_pos":{"x":1+i,"y":6},
                "storage_condition":"ambient","transfer_ticks":1}));
        }
        v["rules"]["relays"] = json!([{"station":1,"slot":101},{"station":2,"slot":102}]);
    })
}

#[test]
fn relay_is_not_delivery() {
    let mut s = relay_world();
    let mut staged = Set::new();
    let mut returned = Set::new();
    let mut evidence = 0;
    while !s.finished() {
        idle(&mut s);
        for e in &s.b.log[evidence..] {
            if let Some(id) = e["staged"].as_str() {
                assert!(staged.insert(id.to_owned()));
                assert!(!returned.contains(id));
            }
            if let Some(id) = e["return"].as_str() {
                assert!(staged.contains(id));
                assert!(returned.insert(id.to_owned()));
            }
        }
        evidence = s.b.log.len();
        for report in &s.b.reports {
            let id = report["id"].as_str().unwrap();
            assert!(returned.contains(id));
            let at = s.b.log.iter().find(|e| e["return"] == id).unwrap()["tick"]
                .as_u64()
                .unwrap();
            assert_eq!(report["tick"], at + s.c.draws[id].delay);
        }
    }
    assert!(!s.b.reports.is_empty());
    assert_eq!(
        s.office.activity["issued"],
        s.b.cards.iter().filter(|x| x.route.is_some()).count() as u64
    );
    assert_eq!(s.trace(), Session::restore(&s.save()).unwrap().trace());
}

#[test]
fn reject_ambiguous_or_occupied_destination() {
    for spec in [
        json!([{"station":1,"slot":1}]),
        json!([{"station":1,"slot":999}]),
        json!([{"station":1,"slot":101},{"station":2,"slot":101}]),
        json!([{"station":1,"slot":101},{"station":1,"slot":102}]),
        json!([{"station":123,"slot":101}]),
    ] {
        let mut v: Value = serde_json::from_str(&relay_world().raw).unwrap();
        v["rules"]["relays"] = spec;
        assert!(Session::new(&v.to_string()).is_err());
    }
}

fn timed_case(outages: Value) -> Session {
    world(|v| {
        v["period"] = json!(8);
        v["rules"]["cleanup"] = json!(1);
        v["rules"]["rest_length"] = json!(0);
        v["rules"]["cooperation"] = json!(false);
        for p in v["rules"]["profiles"].as_array_mut().unwrap() {
            p["shift"] = json!(0);
            p["duration"] = json!(8);
        }
        v["jobs"].as_array_mut().unwrap().truncate(1);
        v["jobs"][0]["eligible"] = json!([1]);
        v["jobs"][0]["stations"] = json!([1]);
        v["scene"]["samples"].as_array_mut().unwrap().truncate(1);
        v["draws"] = json!({"J1":{"setup":5, "delay":14, "ok":true}});
        v["away"] = json!([]);
        v["outages"] = outages;
        v["prior"]["timing"] = json!({"setup":[1,2,3,4,5], "delay":[2,5,9,14]});
    })
}

#[test]
fn training_fork_respects_elapsed_report_time_and_startup_boundary() {
    let mut s = timed_case(json!([]));
    while s.b.cards[0].loaded.is_none() {
        idle(&mut s);
    }
    let at = s.b.cards[0].loaded.unwrap();
    while s.tick() < at + 5 {
        idle(&mut s);
    }
    assert_eq!(s.w.process(S(1)).unwrap().stage, ProcessStage::Loaded);
    let mut fork = s.practice(3).unwrap();
    assert_eq!(fork.c.draws["J1"].setup, 5);
    idle(&mut fork);
    assert_ne!(fork.w.process(S(1)).unwrap().stage, ProcessStage::Loaded);
    while s.b.cards[0].returned.is_none() {
        idle(&mut s);
    }
    let at_return = s.b.cards[0].returned.unwrap();
    while s.tick() < at_return + 13 {
        idle(&mut s);
    }
    assert!(s.b.reports.is_empty());
    for seed in 1..=5 {
        let mut fork = s.practice(seed).unwrap();
        assert_eq!(fork.c.draws["J1"].delay, 14);
        idle(&mut fork);
        assert_eq!(fork.b.reports[0]["tick"], at_return + 14);
    }
    let mut interrupted = timed_case(json!([[1, at + 3, at + 9]]));
    while interrupted.tick() < at + 9 {
        idle(&mut interrupted);
    }
    assert_eq!(
        interrupted.w.process(S(1)).unwrap().stage,
        ProcessStage::Loaded
    );
    let mut fork = interrupted.practice(1).unwrap();
    assert!((3..=5).contains(&fork.c.draws["J1"].setup));
    idle(&mut fork);
    assert_ne!(fork.w.process(S(1)).unwrap().stage, ProcessStage::Loaded);
    assert!(conditioned(&[1, 3, 5], 6, &mut |_| 0).is_err());
    assert!(conditioned(&[2, 14], 15, &mut |_| 0).is_err());
}

#[test]
fn reject_chamber_only_output_in_automatic_ejection_sessions() {
    let mut v: Value = serde_json::from_str(CASE).unwrap();
    v["scene"]["station"]["equipment"]["output_capacity"] = json!(0);
    assert!(Session::new(&v.to_string()).is_err());
}

fn pickup_case(order: &str, away: Value) -> Session {
    world(|v| {
        v["rules"]["pickup_order"] = json!(order);
        v["rules"]["policy"]["arbitration"] = json!("stable");
        v["rules"]["cooperation"] = json!(false);
        v["rules"]["rest_after"] = json!(100);
        for p in v["rules"]["profiles"].as_array_mut().unwrap() {
            p["shift"] = json!(0);
            p["duration"] = json!(80);
        }
        v["jobs"].as_array_mut().unwrap().truncate(1);
        v["scene"]["samples"].as_array_mut().unwrap().truncate(1);
        v["jobs"][0]["owner"] = json!(4);
        v["jobs"][0]["eligible"] = json!([1, 2, 4]);
        v["jobs"][0]["stations"] = json!([1]);
        v["draws"] = json!({"J1":{"setup":2,"delay":4,"ok":true}});
        v["away"] = away;
        v["outages"] = json!([]);
    })
}

#[test]
fn pickup_competition_preserves_ready_volunteers() {
    fn first_dispatch(mut s: Session) -> (u64, Value) {
        while !s.finished() && !s.b.cards[0].collected {
            idle(&mut s);
        }
        let mut actions =
            s.b.log
                .iter()
                .filter(|e| e["job"] == "J1" && !e["physical"].is_null());
        actions
            .find(|e| e["action"]["kind"] == "load_chamber")
            .unwrap();
        let next = actions.next().unwrap();
        (next["tick"].as_u64().unwrap(), next["action"].clone())
    }
    let (at, old) = first_dispatch(pickup_case("queue", json!([])));
    assert_eq!(old["kind"], "move_worker");
    assert_eq!(old["worker_id"], 1);
    for mode in ["ready", "nearby"] {
        let (tick, a) = first_dispatch(pickup_case(mode, json!([])));
        assert_eq!(tick, at);
        assert_eq!(a["kind"], "take_from_run");
        assert_eq!(a["worker_id"], 4);
    }
    // The loader is now absent. The first volunteer is one cell farther
    // from the equipment than the second. Ready alone must keep the tie.
    for (mode, worker) in [("ready", 1), ("nearby", 2)] {
        let (tick, a) = first_dispatch(pickup_case(mode, json!([[4, at, at + 2]])));
        assert_eq!(tick, at);
        assert_eq!(a["kind"], "move_worker");
        assert_eq!(a["worker_id"], worker);
    }
    // The person on site cannot finish a two-tick unload before leaving.
    // The next eligible volunteer may still approach in the same tick.
    let mut short: Value = serde_json::from_str(&pickup_case("nearby", json!([])).raw).unwrap();
    short["rules"]["profiles"][3]["duration"] = json!(at + 1);
    short["scene"]["station"]["physical_mode"]["unload_ticks"] = json!(2);
    let (tick, a) = first_dispatch(Session::new(&short.to_string()).unwrap());
    assert_eq!(tick, at);
    assert_eq!(a["kind"], "move_worker");
    assert_eq!(a["worker_id"], 2);
    let mut s = pickup_case("nearby", json!([]));
    idle(&mut s);
    let mut replay = Session::restore(&s.save()).unwrap();
    while !s.finished() {
        idle(&mut s);
        idle(&mut replay);
    }
    assert_eq!(s.trace(), replay.trace());
    assert_eq!(s.b.reports.len(), 1);
}

#[test]
fn only_delivered_camera_frames_can_be_rendered() {
    let mut s = world(|v| v["rules"]["communication"] = json!(12));
    let mut q = batch(&s);
    q["observe"] = json!({"kind":"camera","target":1});
    s.advance(q).unwrap();
    assert!(s.recorded_camera(0, 1).is_err());
    idle(&mut s);
    let before = s.save();
    let frame = s.recorded_camera(0, 1).unwrap();
    assert_eq!(s.save(), before);
    assert_eq!(frame.now_tick.0, 0);
    assert!(frame.samples.is_empty() && frame.storage_slots.is_empty());
    assert!(
        frame
            .workers
            .iter()
            .all(|w| w.name.is_empty() && w.path_remaining.is_empty())
    );
    assert_eq!(frame.stations.len(), 1);
    assert!(s.recorded_camera(10, 1).is_err());
    assert!(s.recorded_camera(0, 2).is_err());
    let mut q = batch(&s);
    q["handover"] = json!("ai");
    s.advance(q).unwrap();
    assert!(s.recorded_camera(10, 1).is_err());
    idle(&mut s);
    assert!(s.recorded_camera(20, 1).is_err());
    idle(&mut s);
    assert!(s.recorded_camera(30, 1).is_err());
}
#[test]
fn private_handover_drops_in_flight_queries_and_following() {
    for kind in ["camera", "ask", "panel"] {
        let mut s = world(|v| {
            v["private_sensors"] = json!(true);
            v["rules"]["communication"] = json!(12);
        });
        let mut q = batch(&s);
        q["observe"] = json!({"kind":kind,"target":1});
        s.advance(q).unwrap();
        let mut h = batch(&s);
        h["handover"] = json!("ai");
        s.advance(h).unwrap();
        for _ in 0..3 {
            assert_eq!(s.observe()["messages"], json!([]));
            idle(&mut s);
        }
        let mut fresh = batch(&s);
        fresh["observe"] = json!({"kind":kind,"target":1});
        s.advance(fresh).unwrap();
        idle(&mut s);
        assert_eq!(s.observe()["messages"][0]["tick"], 50);
    }
}

#[test]
fn ten_person_tour_matches_shift() {
    let mut tour = LabTour::open().unwrap();
    let mut shift = Session::new(tour::LAB).unwrap();
    assert_eq!(tour.floor().workers.len(), 10);
    assert_eq!(tour.floor().stations.len(), 10);
    assert_eq!(tour.floor().rooms.len(), 9);
    assert_eq!(tour.observe(), shift.observe());
    while !shift.finished() {
        idle(&mut shift);
        while tour.0.tick() < shift.tick() {
            let tick = tour.0.tick();
            tour.step().unwrap();
            assert_eq!(tour.0.tick(), tick + 1);
        }
        assert_eq!(tour.floor(), shift.w.view());
        assert_eq!(tour.observe(), shift.observe());
    }
    assert!(tour.finished());
    let delivered: Vec<_> = tour.deliveries().map(|(name, _, _)| name).collect();
    assert_eq!(delivered.len(), 4);
    for code in ["A·", "B·", "C·", "X·"] {
        assert_eq!(delivered.iter().filter(|n| n.starts_with(code)).count(), 1);
    }
    tour.step().unwrap();
    assert_eq!(tour.0.trace(), shift.trace());
}
