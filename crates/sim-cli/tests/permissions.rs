use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
fn run(org: Value, flags: &[&str]) -> Option<Value> {
    let dir = std::env::temp_dir().join(format!("office-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/shifts/handoff.json");
    fs::write(
        dir.join("policy"),
        json!({"version":"autonomy-study-v1","organization":org,
      "policy":{"priority":"conditional","persistence":"event","fallback":true}})
        .to_string(),
    )
    .unwrap();
    Command::new(env!("CARGO_BIN_EXE_sim-cli"))
        .current_dir(&dir)
        .arg("shift")
        .arg(file)
        .args(["trace", "--study", "policy"])
        .args(flags)
        .output()
        .unwrap()
        .status
        .success()
        .then(|| serde_json::from_slice(&fs::read(dir.join("trace")).unwrap()).unwrap())
}

#[test]
fn applications_are_scoped_replayable_and_never_approve_themselves() {
    let rules = |approver: Value| {
        json!([{"experiments":["E1"],"lead":1,"restrictions":[{"worker":1,"right":"delegate",
          "effect":{"kind":"petition","approver":approver,"delay":1}}]},{"steps":["E1.1"],"executor":2}])
    };
    let allowed = rules(json!(2));
    let t = run(allowed.clone(), &["--save-at", "3", "pending"]).unwrap();
    let log = &t["office"]["messages"];
    assert_eq!(log[0]["kind"], "petition");
    assert_eq!(log[1]["kind"], "approved");
    assert_eq!(log[1]["tick"], 3);
    let facts = t["facts"].as_array().unwrap();
    assert_eq!(
        facts.iter().find(|x| x["kind"] == "ask").unwrap()["tick"],
        4
    );
    assert!(facts.iter().all(|x| x["lead"] == 1));
    assert_eq!(facts.last().unwrap()["kind"], "delivery");
    assert_eq!(run(allowed, &["--resume", "pending"]).unwrap(), t);
    let blocked = run(rules(Value::Null), &[]).unwrap();
    assert_eq!(blocked["office"]["messages"].as_array().unwrap().len(), 1);
    assert!(
        !blocked["facts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["kind"] == "ask")
    );
    assert!(run(rules(json!(1)), &[]).is_none());
    assert!(run(json!([{"steps":["E1.1"],"executor":1}]), &[]).is_none());
    assert!(run(json!([{"experiments":["E1"],"lead":2}]), &[]).is_none());
    let denied=run(json!([{"steps":["E1.1"],"restrictions":[{"worker":2,"right":"accept","effect":{"kind":"deny"}}]}]),&[]).unwrap();
    assert!(
        denied["facts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|x| x["kind"] != "accept")
    );

    let dir = std::env::temp_dir().join(format!("office-{}", std::process::id()));
    let policy = rules(Value::Null);
    run(policy.clone(), &["--save-at", "1", "empty"]).unwrap();
    let path = dir.join("empty");
    let mut checkpoint: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    checkpoint["state"]["office"] = json!({"log":[],"applications":[{"worker":1,"right":"delegate","approver":2,"step":"E1.1","ready":0,"approved":0}]});
    fs::write(&path, checkpoint.to_string()).unwrap();
    assert!(run(policy, &["--resume", "empty"]).is_none());
    fs::remove_dir_all(dir).unwrap();
}
