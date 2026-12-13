//! Pair every intervention with the same CLI inputs and an empty treatment list.
//! Compare the behavior that should change, not just the echoed study metadata.
use serde_json::{Value, json};
use std::{fs, process::Command};

fn order(id: &str, owner: u32, choices: Value, tick: u64) -> Value {
    json!({"id":id,"source":"personal","owner":owner,"leads":[owner],
        "known":tick,"arrival":tick,"due":20,
        "steps":[{"id":format!("{id}-work"),"choices":choices}]})
}

fn pair(name: &str, configure: impl FnOnce(&mut Value, &mut Value)) -> [Value; 2] {
    let mut world: Value =
        serde_json::from_str(include_str!("../../../scenarios/shifts/pair.json")).unwrap();
    let mut case = json!({
        "version":"shift-v2","id":"independent","world":"room.json","horizon":20,
        "people":{"1":{"prefer":1,"help":30,"responsibility":10},
                  "2":{"prefer":2,"help":30,"responsibility":10}},
        "experiments":[order("ask",1,json!([[2,2,1]]),0)]
    });
    configure(&mut world, &mut case);
    let dir =
        std::env::temp_dir().join(format!("shift-intervention-{name}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("room.json"), world.to_string()).unwrap();
    fs::write(dir.join("case.json"), case.to_string()).unwrap();
    let result = [json!([]), json!([name])].map(|ablate| {
        let policy = json!({"version":"autonomy-study-v1","ablate":ablate});
        fs::write(dir.join("policy.json"), policy.to_string()).unwrap();
        let trace = if ablate.as_array().unwrap().is_empty() {
            "control.json"
        } else {
            "arm.json"
        };
        let output = Command::new(env!("CARGO_BIN_EXE_sim-cli"))
            .current_dir(&dir)
            .args(["shift", "case.json", trace, "--study", "policy.json"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&fs::read(dir.join(trace)).unwrap()).unwrap()
    });
    fs::remove_dir_all(dir).unwrap();
    result
}

fn intent(trace: &Value, worker: u32, tick: u64) -> Value {
    trace["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["tick"] == tick && f["worker"] == worker && f.get("intent").is_some())
        .map_or(Value::Null, |f| f["intent"].clone())
}

fn public(case: &mut Value) {
    let order = &mut case["experiments"][0];
    order["owner"] = Value::Null;
    order["source"] = json!("public");
}

#[test]
fn a01_unclaimed_work_needs_direct_claim() {
    let [base, arm] = pair("A01", |_, c| public(c));
    assert_eq!(intent(&base, 1, 0)["ask"], json!(["ask-work", 2]));
    assert!(arm["facts"].as_array().unwrap().is_empty());
}

#[test]
fn a02_declared_option_blocks_request_but_cannot_bypass_fault() {
    let [base, arm] = pair("A02", |world, c| {
        world["worker"]["skills"] = json!(0);
        c["experiments"][0]["steps"][0]["choices"] = json!([[2, 2, 1], [1, 1, 1]]);
        c["events"] = json!([{"kind":"fault","tick":0,"station":1}]);
    });
    assert_eq!(intent(&base, 1, 0)["ask"], json!(["ask-work", 2]));
    assert!(intent(&arm, 1, 0).is_null());
    assert!(arm["facts"].as_array().unwrap().is_empty());
}

#[test]
fn a03_do_available_work_before_organizing() {
    let [base, arm] = pair("A03", |_, c| {
        c["experiments"]
            .as_array_mut()
            .unwrap()
            .push(order("own", 1, json!([[1, 1, 1]]), 0));
    });
    assert_eq!(intent(&base, 1, 0)["ask"], json!(["ask-work", 2]));
    assert_eq!(intent(&arm, 1, 0)["work"], json!(["own-work", 1, 1]));
}

#[test]
fn a04_remove_help_bonus_when_own_work_arrives() {
    let [base, arm] = pair("A04", |_, c| {
        c["experiments"]
            .as_array_mut()
            .unwrap()
            .push(order("own", 2, json!([[2, 2, 1]]), 1));
    });
    assert_eq!(intent(&base, 2, 1)["work"], json!(["ask-work", 2, 1]));
    assert_eq!(intent(&arm, 2, 1)["work"], json!(["own-work", 2, 1]));
}

#[test]
fn a05_double_request_duration_without_implicit_consent() {
    let traces = pair("A05", |_, c| {
        let step = &mut c["experiments"][0]["steps"][0];
        step["choices"] = json!([[1, 1, 1]]);
        step["witness"] = json!(2);
        c["events"] = json!([{"kind":"away","worker":2,"tick":0,"until":9}]);
    });
    for (trace, tick) in traces.iter().zip([4, 8]) {
        assert_eq!(trace["facts"][0]["kind"], "ask");
        assert_eq!(trace["facts"][0]["data"]["until"], tick);
        assert_eq!(trace["facts"][1]["kind"], "expired");
        assert_eq!(trace["facts"][1]["tick"], tick);
    }
}

#[test]
fn a06_reverse_same_tier_arbitration_after_unchanged_intents() {
    let [base, arm] = pair("A06", |_, c| {
        public(c);
        c["experiments"][0]["leads"] = json!([1, 2]);
        c["experiments"][0]["steps"][0]["choices"] = json!([[1, 1, 1], [2, 2, 1]]);
    });
    for worker in [1, 2] {
        assert_eq!(intent(&base, worker, 0), intent(&arm, worker, 0));
    }
    assert_eq!(base["facts"][0]["lead"], 1);
    assert_eq!(arm["facts"][0]["lead"], 2);
}

#[test]
fn a07_remove_wait_but_keep_the_real_station_lease() {
    let [base, arm] = pair("A07", |_, c| {
        c["experiments"] = json!([
            order("busy", 2, json!([[2, 1, 3]]), 0),
            order("later", 1, json!([[1, 1, 1]]), 1)
        ]);
    });
    assert_eq!(intent(&base, 1, 1)["wait"][0], "later-work");
    assert!(intent(&arm, 1, 1).is_null());
    assert_eq!(base["facts"], arm["facts"]);
}

#[test]
fn a08_do_not_repair_an_unrelated_panel() {
    let [base, arm] = pair("A08", |_, c| {
        c["experiments"][0]["steps"][0]["choices"] = json!([[1, 2, 1]]);
        c["events"] = json!([{"kind":"fault","tick":0,"station":1}]);
    });
    assert_eq!(intent(&base, 1, 0)["repair"][0], 1);
    assert_eq!(intent(&arm, 1, 0)["work"], json!(["ask-work", 2, 1]));
}
