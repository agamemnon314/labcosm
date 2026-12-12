use serde_json::Value;
use std::{fs, path::PathBuf, process::Command};
fn run(case: &str, flags: &[&str]) -> Value {
    let input = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../scenarios/shifts/{case}.json"));
    let output = std::env::temp_dir().join(format!("shift-v2-{}-{case}.json", std::process::id()));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_sim-cli"))
            .arg("shift")
            .arg(input)
            .arg(&output)
            .args(flags)
            .status()
            .unwrap()
            .success()
    );
    let trace = serde_json::from_slice(&fs::read(&output).unwrap()).unwrap();
    fs::remove_file(output).unwrap();
    trace
}
#[test]
fn receipt_chain_and_restore() {
    let original = run("handoff", &[]);
    let facts = original["facts"].as_array().unwrap();
    assert!(facts.iter().all(|r| r["lead"] == 1));
    let observed: Vec<_> = facts
        .iter()
        .map(|r| (r["tick"].as_u64().unwrap(), r["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(
        observed,
        [
            (0, "start"),
            (2, "physical"),
            (2, "release"),
            (2, "ask"),
            (3, "accept"),
            (3, "start"),
            (5, "physical"),
            (5, "release"),
            (5, "start"),
            (6, "physical"),
            (6, "release"),
            (7, "delivery")
        ]
    );
    assert_eq!(facts[5]["data"]["worker"], 2);
    for t in ["2", "3", "4", "5", "6"] {
        let file = std::env::temp_dir().join(format!("shift-v2-{}-{t}.cp", std::process::id()));
        let path = file.to_str().unwrap();
        assert_eq!(run("handoff", &["--save-at", t, path]), original);
        assert_eq!(run("handoff", &["--resume", path]), original);
        fs::remove_file(file).unwrap();
    }
}
#[test]
fn autonomous_team() {
    let trace = run("autonomous_team_01", &[]);
    let facts = trace["facts"].as_array().unwrap();
    for (kind, n) in [("physical", 12), ("release", 12), ("delivery", 6)] {
        assert_eq!(facts.iter().filter(|f| f["kind"] == kind).count(), n);
    }
    assert!(
        facts
            .iter()
            .any(|f| f["kind"] == "start" && f["lead"] != f["data"]["worker"])
    );
    assert_eq!(trace["frames"].as_array().unwrap().len(), 0);
}
