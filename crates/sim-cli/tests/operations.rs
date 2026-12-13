use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

fn pilot(draw: usize, replies: &[(u64, &str)], valid: bool) -> Vec<Value> {
    let dir = std::env::temp_dir().join(format!(
        "lab-ops-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::create_dir_all(&dir).unwrap();
    let spec = dir.join("input.json");
    let trace = dir.join("trace.json");
    fs::write(&spec,json!({"version":"operations-pilot-v1","horizon":4,"draws":{"A":draw,"B":0,"R":0},"jobs":[
        {"id":"A","project":"red","due":4,"delay":1,"requires":{},"outcomes":[[1,true],[1,false]]},
        {"id":"B","project":"blue","due":2,"delay":0,"requires":{},"outcomes":[[2,true]]},
        {"id":"R","project":"red","due":4,"delay":0,"requires":{"A":false},"outcomes":[[1,true]]}
    ]}).to_string()).unwrap();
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
    for (tick, action) in replies {
        writeln!(input, "{}", json!({"tick":tick,"action":action})).unwrap();
    }
    drop(input);
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.success(), valid, "{:?}", out);
    let frames: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    if valid {
        assert_eq!(
            frames.last().unwrap(),
            &serde_json::from_slice::<Value>(&fs::read(&trace).unwrap()).unwrap()
        );
        fs::remove_file(trace).unwrap();
    }
    fs::remove_file(spec).unwrap();
    fs::remove_dir(dir).unwrap();
    frames
}

#[test]
fn hidden_until_report_and_no_preemption() {
    let script = [(0, "A"), (1, "B")];
    let good = pilot(0, &script, true);
    let bad = pilot(1, &script, true);
    assert_eq!(good[..2], bad[..2]);
    assert_eq!(bad[1]["ready"], json!(["B"]));
    assert_eq!(bad[1]["history"][1], json!({"tick":1,"release":"A"}));
    let events = bad[2]["history"].as_array().unwrap();
    assert_eq!(events[3], json!({"tick":2,"report":"A","ok":false}));
    assert_eq!(events[4], json!({"tick":3,"release":"B"}));
    assert_eq!(
        events.last().unwrap(),
        &json!({"tick":4,"report":"R","ok":true})
    );
    assert!(
        !good[2]["history"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["start"] == "R")
    );
}

#[test]
fn deadline_is_inclusive_and_terminal() {
    for draw in 0..2 {
        let frames = pilot(draw, &[(0, "auto")], true);
        let events = frames[1]["history"].as_array().unwrap();
        assert_eq!(events[0]["start"], "B");
        assert_eq!(events[2], json!({"tick":2,"report":"B","ok":true}));
        assert_eq!(
            events.last().unwrap(),
            &json!({"tick":4,"report":"A","ok":draw==0})
        );
    }
}

#[test]
fn rejects_stale_action_sealed_branch_and_invalid_draw() {
    pilot(1, &[(1, "A")], false);
    pilot(1, &[(0, "A"), (1, "R")], false);
    pilot(2, &[], false);
}
