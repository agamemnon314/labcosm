//! End-to-end study cases. Time, fatigue, jobs and their receipts come from the
//! same CLI as the historical shift fixtures.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "shift-calendar-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn run(
        &self,
        world: &Value,
        case: &Value,
        calendar: Option<&Value>,
        extra: &[&str],
        reply: Option<Value>,
    ) -> Result<Value, String> {
        fs::write(self.0.join("room.json"), world.to_string()).unwrap();
        fs::write(self.0.join("case.json"), case.to_string()).unwrap();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sim-cli"));
        cmd.current_dir(&self.0)
            .args(["shift", "case.json", "trace.json"]);
        if let Some(policy) = calendar {
            let mut study = json!({"version":"autonomy-study-v1"});
            if !policy.is_null() {
                study["calendar"] = policy.clone();
            }
            fs::write(self.0.join("study.json"), study.to_string()).unwrap();
            cmd.args(["--study", "study.json"]);
        }
        let mut child = cmd
            .args(extra)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        if let Some(request) = reply {
            let mut stdin = child.stdin.take().unwrap();
            for frame in request.as_array().unwrap() {
                writeln!(stdin, "{frame}").unwrap();
            }
        }
        let result = child.wait_with_output().unwrap();
        if !result.status.success() {
            return Err(String::from_utf8_lossy(&result.stderr).into_owned());
        }
        Ok(serde_json::from_slice(&fs::read(self.0.join("trace.json")).unwrap()).unwrap())
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn room() -> Value {
    let mut world: Value =
        serde_json::from_str(include_str!("../../../scenarios/shifts/pair.json")).unwrap();
    world["schedule_policy"] = json!({
        "enforce_shift_on_physical_actions":true,
        "enforce_fatigue_rest_on_physical_actions":true
    });
    world["extra_workers"][0]["pos"] = json!({"x":3,"y":3});
    for name in ["worker", "extra_workers"] {
        let person = if name == "worker" {
            &mut world[name]
        } else {
            &mut world[name][0]
        };
        person["shift"] = json!({"cycle_ticks":288,"on_duty":[
            {"start_tick":108,"end_tick":144},{"start_tick":156,"end_tick":216}
        ]});
        person["ergonomics"] = json!({
            "work_fatigue_per_tick_permille":10,"move_fatigue_per_tick_permille":5,
            "idle_recovery_per_tick_permille":100,"rest_room_recovery_per_tick_permille":100,
            "rest_threshold_permille":800,"resume_threshold_permille":400
        });
    }
    world
}

fn case(arrival: u64, duration: u64, horizon: u64) -> Value {
    json!({
        "version":"shift-v2","id":"crew","world":"room.json","horizon":horizon,
        "people":{"1":{"prefer":1,"help":8,"responsibility":4},
                  "2":{"prefer":2,"help":8,"responsibility":4}},
        "experiments":[{"id":"a","owner":1,"source":"personal","leads":[1],
            "known":arrival,"arrival":arrival,"due":horizon,
            "steps":[{"id":"x","choices":[[1,1,duration]]}]}]
    })
}

fn run(world: &Value, case: &Value, calendar: Value) -> Value {
    Fixture::new()
        .run(world, case, Some(&calendar), &[], None)
        .unwrap()
}

fn facts<'a>(trace: &'a Value, kind: &str) -> Vec<&'a Value> {
    trace["facts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["kind"] == kind)
        .collect()
}

#[test]
fn calendar_is_optional_and_validates_real_worker_configuration() {
    let legacy: Value =
        serde_json::from_str(include_str!("../../../scenarios/shifts/pair.json")).unwrap();
    let fixture = Fixture::new();
    let c = case(0, 2, 6);
    let raw = fixture.run(&legacy, &c, None, &[], None).unwrap();
    let mut study = fixture
        .run(&legacy, &c, Some(&Value::Null), &[], None)
        .unwrap();
    study.as_object_mut().unwrap().remove("study");
    assert_eq!(study, raw);
    assert!(!raw.as_object().unwrap().contains_key("calendar"));
    assert!(
        fixture
            .run(&legacy, &c, Some(&json!({})), &[], None)
            .is_err()
    );
    for field in [
        "enforce_shift_on_physical_actions",
        "enforce_fatigue_rest_on_physical_actions",
    ] {
        let mut world = room();
        world["schedule_policy"][field] = json!(false);
        assert!(
            fixture
                .run(&world, &c, Some(&json!({})), &[], None)
                .is_err()
        );
    }
    for field in ["shift", "ergonomics"] {
        let mut invalid = room();
        invalid["extra_workers"][0][field] = Value::Null;
        assert!(
            fixture
                .run(&invalid, &c, Some(&json!({})), &[], None)
                .is_err()
        );
    }
    for invalid in [
        json!({"mode":"strict","overtime_ticks":1}),
        json!({"mode":"budget","overtime_ticks":0}),
        json!({"mode":"budget","overtime_ticks":u64::MAX}),
        json!({"mode":"unlimited"}),
    ] {
        assert!(fixture.run(&room(), &c, Some(&invalid), &[], None).is_err());
    }
}

#[test]
fn a_legacy_checkpoint_cannot_hide_a_ledger_behind_an_absent_policy() {
    let fixture = Fixture::new();
    let world = room();
    let c = case(108, 3, 115);
    let snapshot = |name, policy: Option<&Value>| {
        fixture
            .run(&world, &c, policy, &["--save-at", "109", name], None)
            .unwrap();
        serde_json::from_slice::<Value>(&fs::read(fixture.0.join(name)).unwrap()).unwrap()
    };
    let mut legacy = snapshot("legacy", None);
    let study = snapshot("study", Some(&json!({})));
    assert!(legacy["state"].get("calendar").is_none());
    legacy["state"]["calendar"] = study["state"]["calendar"].clone();
    legacy["state"]["calendar"]["policy"] = Value::Null;
    fs::write(fixture.0.join("forged"), legacy.to_string()).unwrap();
    let failure = fixture
        .run(&world, &c, None, &["--resume", "forged"], None)
        .unwrap_err();
    assert!(
        failure.contains("checkpoint diverges from replay"),
        "{failure}"
    );
}

#[test]
fn lunch_gate_includes_travel_and_setup_but_not_unattended_time() {
    let world = room();
    let ordinary = run(&world, &case(142, 2, 165), json!({}));
    assert_eq!(facts(&ordinary, "start")[0]["tick"], 142);
    assert_eq!(facts(&ordinary, "physical")[0]["tick"], 144);
    let late = run(
        &world,
        &case(143, 2, 165),
        json!({"mode":"budget","overtime_ticks":2}),
    );
    assert_eq!(facts(&late, "start")[0]["tick"], 156);
    let mut distant = case(143, 1, 165);
    distant["experiments"][0]["steps"][0]["choices"] = json!([[1, 2, 1]]);
    let walking = run(&world, &distant, json!({}));
    assert_eq!(facts(&walking, "start")[0]["tick"], 156);
    assert_eq!(walking["calendar"]["workers"]["1"]["regular_ticks"], 4);
    assert_eq!(walking["calendar"]["workers"]["1"]["moving_ticks"], 3);
    let mut automatic = case(143, 1, 165);
    automatic["experiments"][0]["steps"][0]["auto_ticks"] = json!(5);
    let machine = run(&world, &automatic, json!({}));
    assert_eq!(facts(&machine, "setup_complete")[0]["tick"], 144);
    assert_eq!(facts(&machine, "delivery")[0]["tick"], 149);
    let ledger = &machine["calendar"]["workers"]["1"];
    assert_eq!(ledger["regular_ticks"], 1);
    assert_eq!(ledger["in_flight_ticks"], 0);
    assert_eq!(ledger["overtime_ticks"], 0);
}

#[test]
fn overtime_extends_only_the_last_window_and_replay_verifies_the_ledger() {
    let calendar = json!({"mode":"budget","overtime_ticks":2});
    let world = room();
    let c = case(215, 3, 222);
    assert!(facts(&run(&world, &c, json!({})), "start").is_empty());
    let fixture = Fixture::new();
    let trace = fixture
        .run(
            &world,
            &c,
            Some(&calendar),
            &["--save-at", "217", "saved.json"],
            None,
        )
        .unwrap();
    let ledger = &trace["calendar"]["workers"]["1"];
    assert_eq!(ledger["regular_ticks"], 1);
    assert_eq!(ledger["overtime_ticks"], 2);
    assert_eq!(ledger["in_flight_ticks"], 0);
    assert_eq!(ledger["intervals"][1]["start"], 216);
    assert_eq!(ledger["intervals"][1]["end"], 218);
    assert_eq!(
        ledger["intervals"][1]["job"],
        facts(&trace, "start")[0]["job"]
    );
    let resume = ["--resume", "saved.json"];
    assert_eq!(
        trace,
        fixture
            .run(&world, &c, Some(&calendar), &resume, None)
            .unwrap()
    );
    assert!(
        fixture
            .run(&world, &c, Some(&json!({})), &resume, None)
            .is_err()
    );
    let snapshot = fixture.0.join("saved.json");
    let mut tampered: Value = serde_json::from_slice(&fs::read(&snapshot).unwrap()).unwrap();
    tampered["state"]["calendar"]["workers"]["1"]["overtime_ticks"] = json!(0);
    fs::write(snapshot, tampered.to_string()).unwrap();
    assert!(
        fixture
            .run(&world, &c, Some(&calendar), &resume, None)
            .is_err()
    );
    let last = run(&world, &case(216, 2, 222), calendar.clone());
    assert_eq!(facts(&last, "start")[0]["tick"], 216);
    assert!(facts(&run(&world, &case(217, 2, 222), calendar), "start").is_empty());
}

#[test]
fn a_witness_and_an_operator_must_each_fit_the_joint_reservation() {
    let mut c = case(140, 2, 165);
    c["experiments"][0]["steps"][0]["witness"] = json!(2);
    let accepted = run(&room(), &c, json!({}));
    assert_eq!(facts(&accepted, "start")[0]["tick"], 141);
    for id in ["1", "2"] {
        let mut world = room();
        let short = if id == "1" {
            &mut world["worker"]
        } else {
            &mut world["extra_workers"][0]
        };
        short["shift"]["on_duty"][0]["end_tick"] = json!(142);
        let trace = run(&world, &c, json!({}));
        let start = facts(&trace, "start")[0];
        assert!(start["tick"].as_u64().unwrap() >= 156);
        for who in ["1", "2"] {
            let ledger = &trace["calendar"]["workers"][who];
            assert_eq!(ledger["regular_ticks"], 2);
            assert_eq!(ledger["intervals"][0]["job"], start["data"]["members"][who]);
        }
    }
}

#[test]
fn repairs_must_fit_and_a_fault_releases_both_workers_before_the_break() {
    let mut repair = case(143, 1, 164);
    repair["events"] = json!([{"kind":"fault","tick":143,"station":1}]);
    let mut world = room();
    world["extra_workers"][0]["pos"] = json!({"x":5,"y":3});
    let trace = run(&world, &repair, json!({}));
    let ledger = &trace["calendar"]["workers"]["1"];
    assert_eq!(ledger["intervals"][0]["start"], 156);
    assert_eq!(ledger["intervals"][0]["end"], 158);
    assert_eq!(facts(&trace, "start")[0]["tick"], 158);
    let mut delayed = case(141, 2, 147);
    delayed["experiments"][0]["steps"][0]["witness"] = json!(2);
    delayed["events"] = json!([{"kind":"fault","tick":143,"station":1}]);
    let interrupted = run(&room(), &delayed, json!({}));
    let started = facts(&interrupted, "start");
    assert_eq!(started.len(), 1);
    assert_eq!(started[0]["tick"], 142);
    for kind in ["stopped", "release"] {
        let receipt = facts(&interrupted, kind);
        assert_eq!(receipt.len(), 1);
        assert_eq!(receipt[0]["tick"], 144);
        assert_eq!(receipt[0]["job"], started[0]["job"]);
    }
    assert!(facts(&interrupted, "physical").is_empty());
    assert!(facts(&interrupted, "delivery").is_empty());
    for id in ["1", "2"] {
        let ledger = &interrupted["calendar"]["workers"][id];
        assert_eq!(ledger["regular_ticks"], 2);
        assert_eq!(ledger["in_flight_ticks"], 0);
        assert_eq!(ledger["overtime_ticks"], 0);
        assert_eq!(ledger["intervals"].as_array().unwrap().len(), 1);
        assert_eq!(
            ledger["intervals"][0]["job"],
            started[0]["data"]["members"][id]
        );
        assert_eq!(ledger["intervals"][0]["end"], 144);
    }
}

#[test]
fn fatigue_recovery_blocks_new_work_and_is_charged_without_a_job() {
    let mut world = room();
    let person = &mut world["worker"];
    person["shift"]["on_duty"] = json!([{"start_tick":0,"end_tick":10}]);
    person["ergonomics"]["work_fatigue_per_tick_permille"] = json!(300);
    person["ergonomics"]["rest_threshold_permille"] = json!(500);
    person["ergonomics"]["resume_threshold_permille"] = json!(200);
    let mut c = case(0, 2, 7);
    c["experiments"][0]["steps"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"y","after":["x"],"choices":[[1,1,1]]}));
    let trace = run(&world, &c, json!({}));
    let starts = facts(&trace, "start");
    assert_eq!(starts.len(), 2);
    assert_eq!(starts[1]["tick"], 6);
    let ledger = &trace["calendar"]["workers"]["1"];
    assert_eq!(ledger["regular_ticks"], 3);
    assert_eq!(ledger["recovery_ticks"], 4);
    assert_eq!(ledger["peak_fatigue_permille"], 600);
    assert_eq!(ledger["final_fatigue_permille"], 500);
    assert_eq!(ledger["intervals"][1]["kind"], "recovery");
    assert_eq!(ledger["intervals"][1]["job"], Value::Null);
}

#[test]
fn full_control_cannot_force_resting_or_late_starts() {
    let c = case(0, 2, 2);
    let mut world = room();
    for reason in ["off", "recovering", "window"] {
        if reason == "recovering" {
            world["worker"]["shift"]["on_duty"] = json!([{"start_tick":0,"end_tick":10}]);
            world["worker"]["ergonomics"]["initial_fatigue_permille"] = json!(900);
        } else if reason == "window" {
            world["worker"]["shift"]["on_duty"][0]["end_tick"] = json!(1);
            world["worker"]["ergonomics"]["initial_fatigue_permille"] = json!(0);
        }
        let mut replies = json!([{"version":"shift-v2","tick":0,
            "actions":[{"kind":"start","id":"a","step":"x","worker":1,"station":1}]}]);
        if reason == "window" {
            replies
                .as_array_mut()
                .unwrap()
                .push(json!({"version":"shift-v2","tick":1,"actions":[]}));
        }
        let trace = Fixture::new()
            .run(
                &world,
                &c,
                Some(&json!({})),
                &["--session", "full"],
                Some(replies),
            )
            .unwrap();
        assert!(facts(&trace, "direct").is_empty());
        assert!(facts(&trace, "start").is_empty());
        let frame = &trace["frames"][0];
        assert_eq!(frame["results"][0]["ok"], false);
        assert_eq!(
            frame["observation"]["staff"][0]["recovering_fatigue"],
            reason == "recovering"
        );
        if reason == "window" {
            assert_eq!(trace["frames"][1]["observation"]["tick"], 1);
            assert_eq!(frame["results"][0]["reason"], "calendar_window");
        }
    }
}

#[test]
fn a_persons_overtime_window_repeats_without_bankable_credit() {
    let mut world = room();
    world["worker"]["shift"] = json!({"cycle_ticks":6,"on_duty":[{"start_tick":0,"end_tick":2}]});
    let mut c = case(2, 1, 10);
    c["experiments"][0]["steps"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "id":"second","after":["x"],"release":8,"choices":[[1,1,1]]
        }));
    let trace = run(&world, &c, json!({"mode":"budget","overtime_ticks":1}));
    let ledger = &trace["calendar"]["workers"]["1"];
    assert_eq!(ledger["intervals"][0]["start"], 2);
    assert_eq!(ledger["intervals"][1]["start"], 8);
    assert_eq!(ledger["overtime_ticks"], 2);
    assert_eq!(ledger["regular_ticks"], 0);
}
