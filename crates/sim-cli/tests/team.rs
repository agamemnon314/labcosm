use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

fn exercise(ok: bool, stale: bool) -> (Vec<Value>, Value) {
    let dir = std::env::temp_dir().join(format!(
        "team-{}-{:?}-{ok}-{stale}",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::create_dir_all(&dir).unwrap();
    let mut scene: Value =
        serde_json::from_str(include_str!("../../../scenarios/demos/s23_thermal.json")).unwrap();
    scene["station"]["physical_mode"]["completion_disposition"] = json!("EjectToOutput");
    let spec = dir.join("case.json");
    let trace = dir.join("trace.json");
    fs::write(&spec,json!({"version":"operations-team-v1","scene":scene,"period":32,"horizon":64,
 "away":[],"outages":[],"handoff":[[0,1]],"channels":["panel"],"prior":{},
 "goals":[{"at":0,"version":1,"rule":"ok"}],
 "draws":{"A":{"setup":1,"delay":5,"ok":ok},"B":{"setup":1,"delay":1,"ok":true}},
 "jobs":[{"id":"A","arrival":0,"due":30,"p":50,"weight":2,"owner":1,"eligible":[1],"stations":[1],"requires":{}},
 {"id":"B","arrival":0,"due":60,"p":100,"weight":1,"owner":1,"eligible":[1],"stations":[1],"requires":{"A":false}}]}).to_string()).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_sim-cli"))
        .arg("shift")
        .arg(&spec)
        .arg(&trace)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for tick in (0..64).step_by(4) {
        let cmds = if tick == 0 {
            json!([{"kind":"assign","id":"B","worker":1,"station":1}])
        } else {
            json!([])
        };
        writeln!(input,"{}",json!({"tick":tick,"version":if stale{2}else{1},"commands":cmds,"observe":{"kind":"camera","target":1}})).unwrap();
    }
    drop(input);
    let out = child.wait_with_output().unwrap();
    assert_eq!(
        out.status.success(),
        !stale,
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let lines = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let log = if stale {
        Value::Null
    } else {
        serde_json::from_slice(&fs::read(&trace).unwrap()).unwrap()
    };
    fs::remove_dir_all(dir).unwrap();
    (lines, log)
}
#[test]
fn delivery_waits_for_return_and_conditional_successor_waits_for_report() {
    let (a, one) = exercise(true, false);
    let (b, two) = exercise(false, false);
    let t = two["reports"][0]["tick"].as_u64().unwrap();
    assert_eq!(one["reports"].as_array().unwrap().len(), 1);
    assert_eq!(two["reports"].as_array().unwrap().len(), 2);
    assert_eq!(a[1]["receipts"][0]["status"], "rejected");
    for (x, y) in a
        .iter()
        .zip(b)
        .take_while(|(f, _)| f["tick"].as_u64().unwrap() < t)
    {
        assert_eq!(*x, y);
        assert_eq!(x["messages"], json!([]));
    }
    let events = two["log"].as_array().unwrap();
    let returned = events.iter().find(|e| e["return"] == "A").unwrap();
    assert_eq!(returned["tick"].as_u64().unwrap() + 5, t);
    assert!(
        events
            .iter()
            .filter(|e| e["job"] == "B")
            .all(|e| e["tick"].as_u64().unwrap() >= t)
    );
}
#[test]
fn stale_goal_rejected() {
    exercise(true, true);
}
