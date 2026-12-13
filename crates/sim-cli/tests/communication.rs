//! Observe intent, consent, job receipts and revocation separately. These small
//! worlds have no manager and use neither training data nor evaluation seeds.
use serde_json::{Value, json};
use std::{
    fs,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

struct Crew {
    world: Value,
    case: Value,
    organization: Value,
}

fn order(id: &str, lead: u32, actor: u32, station: u32, at: u64, duration: u64) -> Value {
    json!({"id":id,"owner":lead,"source":"personal","leads":[lead],"known":at,
        "arrival":at,"due":20,"steps":[{"id":format!("{id}-step"),"choices":[[actor,station,duration]]}]})
}

impl Crew {
    fn new(orders: Value) -> Self {
        let mut world: Value =
            serde_json::from_str(include_str!("../../../scenarios/shifts/pair.json")).unwrap();
        for (id, x) in [(3, 6), (4, 2)] {
            let mut p = world["worker"].clone();
            p["id"] = json!(id);
            p["name"] = json!(format!("P{id}"));
            p["pos"]["x"] = json!(x);
            world["extra_workers"].as_array_mut().unwrap().push(p);
        }
        let mut case = json!({"version":"shift-v2","id":"crew","world":"room.json","horizon":20,
            "experiments":orders,"people":{}});
        for id in 1..=4 {
            case["people"][id.to_string()] = json!({"prefer":1,"help":8,"responsibility":7});
        }
        Self {
            world,
            case,
            organization: json!([]),
        }
    }

    fn waiting() -> Self {
        Self::new(json!([
            order("using", 1, 1, 1, 0, 3),
            order("next", 3, 4, 1, 0, 1)
        ]))
    }

    fn run(&self, policy: Value, resume_at: Option<u64>) -> Value {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "crew-messages-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        let mut study =
            json!({"version":"autonomy-study-v1","organization":self.organization,"policy":policy});
        if self.world.get("schedule_policy").is_some() {
            study["calendar"] = json!({"mode":"strict"});
        }
        for (name, data) in [
            ("room.json", &self.world),
            ("case.json", &self.case),
            ("policy.json", &study),
        ] {
            fs::write(dir.join(name), data.to_string()).unwrap();
        }
        let invoke = |file: &str, flags: &[&str]| {
            let result = Command::new(env!("CARGO_BIN_EXE_sim-cli"))
                .current_dir(&dir)
                .args(["shift", "case.json", file, "--study", "policy.json"])
                .args(flags)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            serde_json::from_slice::<Value>(&fs::read(dir.join(file)).unwrap()).unwrap()
        };
        let trace = if let Some(tick) = resume_at {
            let uninterrupted = invoke("full", &["--save-at", &tick.to_string(), "cp"]);
            assert_eq!(uninterrupted, invoke("resumed", &["--resume", "cp"]));
            uninterrupted
        } else {
            invoke("full", &[])
        };
        fs::remove_dir_all(dir).unwrap();
        trace
    }
}

fn times(trace: &Value, id: &str, kind: &str) -> Vec<u64> {
    trace["facts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["kind"] == kind && f["id"] == id)
        .map(|f| f["tick"].as_u64().unwrap())
        .collect()
}

#[test]
fn refusing_assistance_does_not_require_permission_or_consume_an_approver_turn() {
    let mut crew = Crew::new(json!([
        order("request", 1, 2, 2, 0, 1),
        order("own", 3, 3, 1, 2, 1)
    ]));
    crew.case["people"]["2"]["help"] = json!(-1);
    for right in ["accept", "execute"] {
        for effect in [
            json!({"kind":"petition","approver":3,"delay":1}),
            json!({"kind":"deny"}),
        ] {
            crew.organization =
                json!([{"restrictions":[{"worker":2,"right":right,"effect":effect}]}]);
            let trace = crew.run(json!({"cooperation":"recover"}), None);
            assert_eq!(times(&trace, "request", "decline").first(), Some(&1));
            assert!(times(&trace, "request", "accept").is_empty());
            assert_eq!(trace["office"]["messages"], json!([]));
            assert_eq!(times(&trace, "own", "start"), [2]);
        }
    }
}

#[test]
fn busy_reply_is_addressed_once_and_never_commits_work() {
    let crew = Crew::new(json!([
        order("owns", 4, 4, 1, 0, 3),
        order("next", 3, 4, 2, 0, 1)
    ]));
    let baseline = crew.run(json!({"prediction":"local"}), None);
    let trace = crew.run(json!({"prediction":"reply"}), Some(2));
    assert_eq!(trace["facts"], baseline["facts"]);
    assert_eq!(baseline["communication"], json!([]));
    assert_eq!(
        trace["communication"],
        json!([{"kind":"busy","sender":4,"recipient":3,
        "generation":1,"tick":1,"step":"next-step","until":4,"estimate":3}])
    );
    assert_eq!(times(&trace, "next", "accept"), [3]);
    assert_eq!(times(&trace, "next", "start"), [3]);
}

#[test]
fn busy_estimates_include_personal_travel_and_exclude_unattended_processing() {
    let walking = Crew::new(json!([
        order("owns", 1, 1, 2, 0, 1),
        order("next", 3, 1, 1, 0, 1)
    ]));
    let trace = walking.run(json!({"prediction":"reply"}), None);
    assert_eq!(times(&trace, "owns", "release"), [4]);
    assert_eq!(trace["communication"][0]["estimate"], 4);
    assert_eq!(times(&trace, "next", "stale"), [1]);
    assert_eq!(times(&trace, "next", "ask"), [0, 4]);

    let mut machine = Crew::new(json!([
        order("owns", 4, 4, 1, 0, 3),
        order("next", 3, 4, 2, 0, 1)
    ]));
    machine.case["experiments"][0]["steps"][0]["auto_ticks"] = json!(6);
    let trace = machine.run(json!({"prediction":"reply"}), None);
    assert_eq!(times(&trace, "owns", "setup_complete"), [3]);
    assert_eq!(times(&trace, "owns", "release"), [9]);
    assert_eq!(trace["communication"][0]["estimate"], 3);
    assert_eq!(times(&trace, "next", "start"), [3]);
}

#[test]
fn a_late_busy_estimate_closes_only_its_request_and_prevents_immediate_repetition() {
    let crew = Crew::new(json!([
        order("owns", 4, 4, 1, 0, 7),
        order("first", 2, 4, 2, 0, 1),
        order("second", 3, 4, 2, 0, 1)
    ]));
    let trace = crew.run(json!({"prediction":"reply"}), None);
    let messages = trace["communication"].as_array().unwrap();
    assert!(messages.len() >= 2);
    for (i, id) in ["first", "second"].iter().enumerate() {
        let t = i as u64 + 1;
        assert_eq!(messages[i]["tick"], t);
        assert_eq!(messages[i]["estimate"], 7);
        assert_eq!(messages[i]["step"], format!("{id}-step"));
        assert_eq!(times(&trace, id, "stale")[0], t);
        assert_eq!(times(&trace, id, "ask")[..2], [0, 7]);
        assert!(times(&trace, id, "accept").iter().all(|&tick| tick > 7));
    }
}

#[test]
fn a_promise_reserves_the_volunteer_but_never_preempts_the_machine() {
    let mut crew = Crew::waiting();
    let baseline = crew.run(json!({}), None);
    assert_eq!(times(&baseline, "next", "accept"), [3]);
    crew.case["experiments"]
        .as_array_mut()
        .unwrap()
        .push(order("new", 4, 4, 2, 2, 1));
    let trace = crew.run(json!({"cooperation":"promise"}), Some(2));
    assert_eq!(times(&trace, "next", "accept"), [1]);
    assert_eq!(times(&trace, "using", "release"), [3]);
    assert_eq!(times(&trace, "next", "start"), [3]);
    assert_eq!(times(&trace, "next", "delivery"), [4]);
    assert_eq!(times(&trace, "new", "start"), [4]);
    assert_eq!(
        trace["communication"],
        json!([{"kind":"promise","sender":4,"recipient":3,
        "generation":1,"tick":1,"step":"next-step","until":4,"estimate":3}])
    );
}

fn no_promise(crew: &Crew) {
    let trace = crew.run(json!({"cooperation":"promise"}), None);
    assert_eq!(times(&trace, "using", "release"), [3]);
    assert_eq!(times(&trace, "next", "ask").first(), Some(&0));
    assert!(times(&trace, "next", "accept").is_empty());
    assert!(times(&trace, "next", "start").is_empty());
    assert_eq!(trace["communication"], json!([]));
}

#[test]
fn a_busy_panel_cannot_mask_missing_permissions_skill_or_expiring_credentials() {
    for right in ["accept", "execute"] {
        let mut crew = Crew::waiting();
        crew.organization = json!([{"restrictions":[
            {"worker":4,"right":right,"effect":{"kind":"deny"}}]}]);
        no_promise(&crew);
    }
    let mut unqualified = Crew::waiting();
    unqualified.world["station"]["required_skills"] = json!(16);
    unqualified.world["extra_workers"][2]["skills"] = json!(0);
    no_promise(&unqualified);

    let mut crew = Crew::waiting();
    crew.world["station"]["equipment"]["credential"] =
        json!({"scope":{"Station":1},"policy":"StartOnly"});
    let trained = |expires| json!({"credentials":[{"scope":{"Station":1},"expires_at":expires}]});
    crew.world["worker"]["training"] = trained(20);
    crew.case["experiments"][1]["steps"][0]["choices"][0][2] = json!(2);
    for expires in [1, 3] {
        crew.world["extra_workers"][2]["training"] = trained(expires);
        no_promise(&crew);
    }
    crew.world["extra_workers"][2]["training"] = trained(4);
    let trace = crew.run(json!({"cooperation":"promise"}), None);
    assert_eq!(times(&trace, "next", "accept"), [1]);
    assert_eq!(times(&trace, "next", "start"), [3]);
    assert_eq!(times(&trace, "next", "delivery"), [5]);

    // The same work under continuous authorization needs the credential
    // through the physical completion boundary. Submission is still rechecked.
    crew.world["station"]["equipment"]["credential"]["policy"] = json!("Continuous");
    crew.world["extra_workers"][2]["training"] = trained(5);
    let trace = crew.run(json!({"cooperation":"promise"}), None);
    assert_eq!(trace["communication"], json!([]));
    assert!(!times(&trace, "next", "accept").contains(&1));
    assert!(times(&trace, "next", "delivery").is_empty());
    crew.world["extra_workers"][2]["training"] = trained(6);
    let trace = crew.run(json!({"cooperation":"promise"}), None);
    assert_eq!(times(&trace, "next", "accept"), [1]);
    assert_eq!(times(&trace, "next", "delivery"), [5]);
}

#[test]
fn promises_respect_the_step_deadline_and_close_when_a_parallel_branch_fails() {
    let mut deadline = Crew::waiting();
    deadline.case["experiments"][1]["steps"][0]["max_lag"] = json!(2);
    no_promise(&deadline);
    deadline.case["experiments"][1]["steps"][0]["max_lag"] = json!(3);
    let on_time = deadline.run(json!({"cooperation":"promise"}), None);
    assert_eq!(times(&on_time, "next", "accept"), [1]);
    assert_eq!(times(&on_time, "next", "start"), [3]);

    let mut parallel = Crew::waiting();
    parallel.case["experiments"][1]["steps"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"parallel","choices":[[3,1,1]],"max_lag":1}));
    let trace = parallel.run(json!({"cooperation":"promise"}), Some(2));
    assert_eq!(times(&trace, "next", "accept"), [1]);
    assert_eq!(times(&trace, "next", "window_failed"), [2]);
    assert_eq!(times(&trace, "next", "stale"), [2]);
    assert!(times(&trace, "next", "start").is_empty());
    let log = trace["communication"].as_array().unwrap();
    assert_eq!(log.len(), 2);
    assert_eq!(log[0]["kind"], "promise");
    assert_eq!(log[1]["kind"], "released");
    assert_eq!(log[1]["step"], "next-step");
    assert_eq!(log[1]["tick"], 2);
    assert_eq!(log[1]["generation"], 1);
}

#[test]
fn a_solo_promise_needs_time_to_reach_the_operator_spot_after_the_machine_frees() {
    let mut crew = Crew::waiting();
    crew.world["schedule_policy"] = json!({"enforce_shift_on_physical_actions":true,
        "enforce_fatigue_rest_on_physical_actions":true});
    let schedule = |end| json!({"cycle_ticks":288,"on_duty":[{"start_tick":0,"end_tick":end}]});
    let assign = |p: &mut Value| {
        p["shift"] = schedule(20);
        p["ergonomics"] = json!({"work_fatigue_per_tick_permille":1,"move_fatigue_per_tick_permille":1,
            "idle_recovery_per_tick_permille":1,"rest_room_recovery_per_tick_permille":1,
            "rest_threshold_permille":800,"resume_threshold_permille":400});
    };
    assign(&mut crew.world["worker"]);
    for p in crew.world["extra_workers"].as_array_mut().unwrap() {
        assign(p);
    }
    // x=3 is the witness spot. This solo job must start at x=2.
    crew.world["extra_workers"][2]["pos"]["x"] = json!(3);
    for end in [3, 4] {
        crew.world["extra_workers"][2]["shift"] = schedule(end);
        no_promise(&crew);
    }
    crew.world["extra_workers"][2]["shift"] = schedule(5);
    let trace = crew.run(json!({"cooperation":"promise"}), None);
    assert_eq!(times(&trace, "next", "accept"), [1]);
    assert_eq!(times(&trace, "next", "start"), [3]);
    assert_eq!(times(&trace, "next", "delivery"), [5]);
}

#[test]
fn a_lost_plan_revokes_the_exact_generation_and_allows_a_fresh_acceptance() {
    let mut crew = Crew::waiting();
    crew.case["events"] = json!([{"kind":"away","worker":4,"tick":2,"until":5}]);
    for (mode, close) in [("recover", 2), ("promise", 3)] {
        let trace = crew.run(json!({"cooperation":mode}), Some(2));
        assert_eq!(times(&trace, "next", "stale"), [close]);
        assert_eq!(times(&trace, "next", "ask"), [0, 5]);
        assert_eq!(times(&trace, "next", "accept"), [1, 6]);
        assert_eq!(times(&trace, "next", "start"), [6]);
        assert_eq!(times(&trace, "next", "delivery"), [7]);
        let messages = trace["communication"].as_array().unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["kind"], "promise");
        assert_eq!(messages[1]["kind"], "released");
        assert_eq!(messages[1]["tick"], close);
        for key in ["generation", "step", "sender", "recipient", "until"] {
            assert_eq!(messages[0][key], messages[1][key]);
        }
        let generations: Vec<_> = trace["facts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["kind"] == "accept")
            .map(|f| f["data"]["generation"].as_u64().unwrap())
            .collect();
        assert_eq!(generations, [1, 2]);
    }
}

#[test]
fn losing_the_first_station_can_try_only_an_authorized_same_tier_backup() {
    let mut crew = Crew::new(json!([
        order("direct", 1, 1, 1, 1, 1),
        order("first", 2, 4, 1, 0, 1),
        order("backup", 3, 4, 2, 0, 1)
    ]));
    let single = crew.run(json!({"fallback":false,"cooperation":"recover"}), None);
    let fallback = crew.run(json!({"fallback":true,"cooperation":"recover"}), None);
    for trace in [&single, &fallback] {
        assert_eq!(times(trace, "direct", "start"), [1]);
        let selected = trace["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["worker"] == 4 && d["tick"] == 1 && d.get("intent").is_some())
            .unwrap();
        assert_eq!(selected["intent"]["work"], json!(["first-step", 1, 1]));
    }
    assert!(!times(&single, "backup", "start").contains(&1));
    assert_eq!(times(&fallback, "backup", "start"), [1]);
    assert_eq!(times(&fallback, "backup", "accept"), [1]);
    assert!(!times(&fallback, "first", "accept").contains(&1));
    for right in ["accept", "execute"] {
        crew.organization = json!([{"steps":["backup-step"],"restrictions":[
            {"worker":4,"right":right,"effect":{"kind":"deny"}}]}]);
        let denied = crew.run(json!({"fallback":true,"cooperation":"recover"}), None);
        assert!(times(&denied, "backup", "accept").is_empty());
        assert!(times(&denied, "backup", "start").is_empty());
    }
}
