use serde_json::Value;
use std::{fs, path::PathBuf, process::Command};

fn trace(name: &str, extra: &[&str]) -> Value {
    let path =
        std::env::temp_dir().join(format!("labcosm-shift-{name}-{}.json", std::process::id()));
    let case = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../scenarios/shifts/{name}.json"));
    let status = Command::new(env!("CARGO_BIN_EXE_sim-cli"))
        .arg("shift")
        .arg(case)
        .arg(&path)
        .args(extra)
        .status()
        .unwrap();
    assert!(status.success());
    let result = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    fs::remove_file(path).unwrap();
    result
}

#[test]
fn a_service_fault_releases_the_ticket_for_a_new_attempt() {
    let run = trace("disruption", &[]);
    let task: Vec<_> = run["facts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["id"] == "normal")
        .collect();
    let kinds: Vec<_> = task.iter().map(|r| r["kind"].as_str().unwrap()).collect();
    assert_eq!(
        kinds,
        [
            "start", "stopped", "release", "start", "physical", "release", "delivery"
        ]
    );
    assert_eq!(task[1]["tick"], 2);
    assert_ne!(task[0]["job"], task[3]["job"]);
    assert!(task[..3].iter().all(|r| r["job"] == task[0]["job"]));
    assert!(task[3..].iter().all(|r| r["job"] == task[3]["job"]));
}

#[test]
fn unassisted_competition_and_cooperation() {
    let a = trace("team", &[]);
    let decisions = a["decisions"].as_array().unwrap();
    let proposals: Vec<_> = decisions
        .iter()
        .filter(|v| v["tick"] == 0 && v["intent"].is_object())
        .collect();
    assert_eq!(proposals.len(), 2);
    assert!(proposals.iter().all(|v| v["intent"]["Work"][1] == 1));
    assert!(
        decisions
            .iter()
            .any(|v| v["outcome"]["reason"]["code"] == "station_occupied")
    );
    assert_eq!(a["facts"][1]["data"]["station"], 2);
    let facts = a["facts"].as_array().unwrap();
    assert_eq!(facts.iter().filter(|f| f["kind"] == "delivery").count(), 5);
    let release = facts
        .iter()
        .find(|f| f["kind"] == "release" && f["id"] == "joint")
        .unwrap();
    assert_eq!(release["data"]["members"].as_object().unwrap().len(), 2);
    assert_eq!(a, trace("team", &[]));
}

#[test]
fn delayed_confirmation_survives_snapshot() {
    let save = std::env::temp_dir().join(format!("shift-checkpoint-{}.json", std::process::id()));
    let path = save.to_str().unwrap();
    let a = trace("single", &["--save-at", "4", path]);
    let b = trace("single", &["--resume", path]);
    fs::remove_file(save).unwrap();
    assert_eq!(a, b);
    assert_eq!(a["facts"][1]["kind"], "physical");
    assert_eq!(a["facts"][1]["tick"], 4);
    assert_eq!(a["facts"][3]["kind"], "delivery");
    assert_eq!(a["facts"][3]["tick"], 8);
}
