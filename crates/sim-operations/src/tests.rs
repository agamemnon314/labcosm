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
