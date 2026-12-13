use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

#[test]
fn treatments_are_opt_in_and_checkpoint_bound() {
    let dir = std::env::temp_dir().join(format!("shift-study-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let play = |config: Option<Value>, flags: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sim-cli"));
        cmd.current_dir(&dir)
            .arg("shift")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/shifts/handoff.json"))
            .arg("trace");
        if let Some(policy) = config {
            fs::write(dir.join("policy"), policy.to_string()).unwrap();
            cmd.args(["--study", "policy"]);
        }
        let result = cmd.args(flags).output().unwrap();
        result.status.success().then(|| {
            serde_json::from_slice::<Value>(&fs::read(dir.join("trace")).unwrap()).unwrap()
        })
    };
    let original = play(None, &[]).unwrap();
    let config = json!({"version":"autonomy-study-v1"});
    let mut trace = play(Some(config.clone()), &["--save-at", "3", "cp"]).unwrap();
    assert_eq!(
        play(Some(config.clone()), &["--resume", "cp"]).unwrap(),
        trace
    );
    trace.as_object_mut().unwrap().remove("study");
    assert_eq!(trace, original);
    assert!(play(None, &["--resume", "cp"]).is_none());
    let mut changed = config.clone();
    changed["ablate"] = json!(["A05"]);
    assert!(play(Some(changed), &["--resume", "cp"]).is_none());
    for field in [
        json!({"ablate":["A05","A05"]}),
        json!({"version":"future"}),
        json!({"ablate":["A10"]}),
        json!({"case":"handoff"}),
    ] {
        let mut bad = config.clone();
        bad.as_object_mut()
            .unwrap()
            .extend(field.as_object().unwrap().clone());
        assert!(play(Some(bad), &[]).is_none());
    }
    fs::remove_dir_all(dir).unwrap();
}
