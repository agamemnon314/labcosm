//! Black-box regressions using a different roster, station IDs and task graph.
use serde_json::{Value, json};
use std::{
    fs,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

fn room() -> Value {
    let worker = |id, x| {
        json!({
            "id":id,"name":format!("Person {id}"),"pos":{"x":x,"y":3},"skills":16
        })
    };
    let station = |id, x| {
        json!({
            "id":id,"name":format!("Station {id}"),"footprint_pos":{"x":x,"y":2},
            "interaction_pos":{"x":x,"y":3},"default_check_duration_ticks":2,
            "equipment":{"service":{"max_intervals":100,"repair_ticks":2,"required_skill":16}}
        })
    };
    json!({
        "schema_version":"pd-world-s17-scenario-v1","id":"satellite","title":"Satellite",
        "room":{"width":14,"height":7},
        "worker":worker(17,2),"extra_workers":[worker(41,6),worker(79,10)],
        "station":station(31,2),"extra_stations":[station(61,6),station(89,10)]
    })
}

fn case(version: &str, choices: Value) -> Value {
    let profile = |prefer| json!({"prefer":prefer,"responsibility":3,"help":5});
    let mut data = json!({
        "version":version,"id":"satellite-shift","world":"room.json","horizon":20,
        "people":{"17":profile(31),"41":profile(61),"79":profile(89)}
    });
    let mut order = json!({
        "id":"unfamiliar-name","source":"personal","owner":17,"known":0,"arrival":0,"due":18
    });
    if version == "shift-v1" {
        order["choices"] = choices;
        order["release"] = json!(0);
        data["work"] = json!([order]);
    } else {
        order["leads"] = json!([17]);
        order["steps"] = json!([{"id":"first-stage","choices":choices}]);
        data["experiments"] = json!([order]);
    }
    data
}

fn run(world: &Value, input: &Value) -> Value {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "worker-decisions-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).unwrap();
    fs::write(path.join("room.json"), world.to_string()).unwrap();
    fs::write(path.join("case.json"), input.to_string()).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_sim-cli"))
        .current_dir(&path)
        .args(["shift", "case.json", "trace.json"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let trace = serde_json::from_slice(&fs::read(path.join("trace.json")).unwrap()).unwrap();
    fs::remove_dir_all(&path).unwrap();
    trace
}

#[test]
fn no_repair_qualification_does_not_starve_unrelated_work() {
    let mut world = room();
    world["worker"]["skills"] = json!(0);
    for version in ["shift-v1", "shift-v2"] {
        let mut input = case(version, json!([[17, 61, 1]]));
        input["events"] = json!([{"kind":"fault","tick":0,"station":31}]);
        let trace = run(&world, &input);
        assert_eq!(trace["facts"][0]["tick"], 0);
        assert_eq!(trace["facts"][0]["data"]["station"], 61);
        assert_eq!(trace["facts"][3]["kind"], "delivery");
        assert!(
            !trace["decisions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["repair"] == 31)
        );
    }
}

#[test]
fn blocked_preferred_panel_yields_to_eligible_alternative() {
    for version in ["shift-v1", "shift-v2"] {
        let mut world = room();
        let input = case(version, json!([[17, 31, 1], [17, 61, 1]]));
        assert_eq!(run(&world, &input)["facts"][0]["data"]["station"], 31);
        world["station"]["required_skills"] = json!(32);
        let trace = run(&world, &input);
        assert_eq!(trace["facts"][0]["data"]["station"], 61);
        assert_eq!(trace["facts"][3]["kind"], "delivery");
    }
}

fn public(leads: Value, choices: Value) -> Value {
    let mut input = case("shift-v2", choices);
    let order = &mut input["experiments"][0];
    order["source"] = json!("public");
    order["owner"] = Value::Null;
    order["leads"] = leads;
    input
}

#[test]
fn public_claim_by_request_rotates_after_decline_and_keeps_the_lead() {
    let mut input = public(json!([17]), json!([[79, 89, 2], [41, 61, 1]]));
    input["people"]["41"]["help"] = json!(-1);
    let trace = run(&room(), &input);
    let facts = trace["facts"].as_array().unwrap();
    assert_eq!(
        facts
            .iter()
            .map(|f| f["kind"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "ask", "decline", "ask", "accept", "start", "physical", "release", "delivery"
        ]
    );
    assert_eq!(facts[0]["data"]["to"], 41);
    assert_eq!(facts[2]["data"]["to"], 79);
    assert_eq!(facts[2]["data"]["generation"], 2);
    assert_eq!(facts[4]["data"]["worker"], 79);
    assert!(facts.iter().all(|f| f["lead"] == 17));
    input["events"] = json!([{"kind":"away","tick":0,"worker":41,"until":8}]);
    let trace = run(&room(), &input);
    assert_eq!(trace["facts"][0]["data"]["to"], 79);
}

#[test]
fn simultaneous_direct_claim_precedes_request_even_with_higher_id() {
    let input = public(json!([17, 41, 79]), json!([[79, 89, 2]]));
    let trace = run(&room(), &input);
    let decisions = trace["decisions"].as_array().unwrap();
    assert_eq!(
        decisions
            .iter()
            .filter(|d| d["tick"] == 0 && d["intent"]["ask"].is_array())
            .count(),
        2
    );
    assert_eq!(
        decisions
            .iter()
            .filter(|d| d["lost_claim"] == "first-stage")
            .count(),
        2
    );
    assert_eq!(trace["facts"][0]["kind"], "start");
    assert_eq!(trace["facts"][0]["lead"], 79);
    assert_eq!(trace["facts"][3]["kind"], "delivery");
}

#[test]
fn competing_organizers_generate_a_single_request() {
    let input = public(json!([17, 41]), json!([[79, 89, 2]]));
    let trace = run(&room(), &input);
    let facts = trace["facts"].as_array().unwrap();
    assert_eq!(facts.iter().filter(|f| f["kind"] == "ask").count(), 1);
    assert!(facts.iter().all(|f| f["lead"] == 17));
    assert_eq!(facts.last().unwrap()["kind"], "delivery");
}

fn divided_room() -> Value {
    let mut world = room();
    world["obstacles"] = json!((0..7).map(|y| json!({"x":4,"y":y})).collect::<Vec<_>>());
    world["room_zones"] = json!([
        {"id":1,"name":"visible","kind":"general_lab","seed_pos":{"x":1,"y":1}},
        {"id":2,"name":"remote","kind":"general_lab","seed_pos":{"x":8,"y":1}}
    ]);
    world
}

#[test]
fn remote_fault_and_hidden_eligibility_do_not_change_local_preferences() {
    let world = divided_room();
    for version in ["shift-v1", "shift-v2"] {
        let mut input = case(version, json!([[17, 31, 3], [17, 61, 1]]));
        let before = run(&world, &input);
        let mut hidden = world.clone();
        hidden["extra_stations"][0]["required_skills"] = json!(32);
        input["events"] = json!([{"kind":"fault","tick":0,"station":61}]);
        let after = run(&hidden, &input);
        let first = |trace: &Value| {
            trace["decisions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|d| d["worker"] == 17 && d["tick"] == 0)
                .unwrap()
                .clone()
        };
        assert_eq!(first(&before), first(&after));
        assert_eq!(before["facts"], after["facts"]);
    }
}

#[test]
fn lead_can_ask_for_an_unseen_panel_but_waits_for_a_busy_local_one() {
    let input = case("shift-v2", json!([[17, 61, 1], [41, 61, 1]]));
    let trace = run(&divided_room(), &input);
    assert_eq!(trace["facts"][0]["kind"], "ask");
    assert_eq!(trace["facts"][0]["data"]["to"], 41);
    assert_eq!(trace["facts"][2]["data"]["worker"], 41);
    assert_eq!(trace["facts"][5]["kind"], "delivery");
    let mut local = input;
    local["experiments"][0]["arrival"] = json!(1);
    local["experiments"][0]["known"] = json!(1);
    local["experiments"].as_array_mut().unwrap().push(json!({
        "id":"preceding","source":"personal","owner":41,"leads":[41],
        "known":0,"arrival":0,"due":10,"steps":[{"id":"occupy","choices":[[41,61,3]]}]
    }));
    let trace = run(&room(), &local);
    assert!(
        trace["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["intent"]["wait"].is_array())
    );
    assert!(
        !trace["facts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["kind"] == "ask")
    );
}

#[test]
fn private_lock_outside_the_room_does_not_change_the_local_inbox() {
    let mut input = case("shift-v1", json!([[17, 31, 1], [17, 61, 1]]));
    input["work"].as_array_mut().unwrap().push(json!({
        "id":"private","source":"personal","owner":41,"known":0,"arrival":0,
        "release":0,"due":12,"choices":[[41,61,3]],"locked":false
    }));
    let first = |world: &Value, input: &Value| {
        run(world, input)["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["tick"] == 0 && d["worker"] == 17)
            .unwrap()
            .clone()
    };
    let before = first(&divided_room(), &input);
    let visible_before = first(&room(), &input);
    input["work"][1]["locked"] = json!(true);
    assert_eq!(before, first(&divided_room(), &input));
    assert_ne!(visible_before, first(&room(), &input));
}

#[test]
fn lead_repairs_a_local_fault_or_asks_for_a_viable_alternative() {
    let mut input = case("shift-v2", json!([[17, 31, 1], [41, 31, 1], [79, 89, 1]]));
    input["events"] = json!([{"kind":"fault","tick":0,"station":31}]);
    let mut world = room();
    let repaired = run(&world, &input);
    assert!(
        repaired["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["tick"] == 0 && d["worker"] == 17 && d["repair"] == 31)
    );
    assert_eq!(repaired["facts"][0]["kind"], "start");
    assert_eq!(repaired["facts"][0]["data"]["station"], 31);
    assert_eq!(repaired["facts"][3]["kind"], "delivery");
    world["worker"]["skills"] = json!(0);
    let delegated = run(&world, &input);
    assert_eq!(delegated["facts"][0]["tick"], 0);
    assert_eq!(delegated["facts"][0]["kind"], "ask");
    assert_eq!(delegated["facts"][0]["data"]["to"], 79);
    assert_eq!(delegated["facts"][2]["data"]["worker"], 79);
    assert_eq!(delegated["facts"][5]["kind"], "delivery");
    assert_eq!(delegated["facts"][5]["lead"], 17);
    input["experiments"][0]["steps"][0]["choices"] = json!([[17, 31, 1], [41, 31, 1]]);
    let blocked = run(&world, &input);
    assert!(blocked["facts"].as_array().unwrap().is_empty());
}

#[test]
fn in_progress_repair_is_waitable_by_another_operator() {
    let mut input = case("shift-v2", json!([[17, 61, 1], [79, 89, 1]]));
    input["experiments"][0]["arrival"] = json!(1);
    input["events"] = json!([{"kind":"fault","tick":0,"station":61}]);
    let trace = run(&room(), &input);
    assert!(
        trace["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["tick"] == 0 && d["worker"] == 41 && d["repair"] == 61)
    );
    assert_eq!(trace["facts"][0]["kind"], "start");
    assert_eq!(trace["facts"][0]["data"]["worker"], 17);
    assert_eq!(trace["facts"][3]["kind"], "delivery");
}

#[test]
fn reciprocal_witnesses_resolve_by_shared_deadline_without_overriding_refusal() {
    let mut world = room();
    world["station"]["extra_interaction_pos"] = json!([{"x":3,"y":3}]);
    world["extra_stations"][0]["extra_interaction_pos"] = json!([{"x":7,"y":3}]);
    world["extra_stations"][1]["extra_interaction_pos"] = json!([{"x":11,"y":3}]);
    let workers = [17, 41, 79];
    for version in ["shift-v1", "shift-v2"] {
        for n in [2, 3] {
            let mut input = case(version, json!([]));
            input["horizon"] = json!(60);
            let mut work = Vec::new();
            for i in 0..n {
                let operator = workers[i];
                let helper = workers[(i + 1) % n];
                let id = format!("joint-{i}");
                let station = [31, 61, 89][i];
                let choices = json!([[operator, station, 1]]);
                let mut job = json!({"id":id,"source":"personal","owner":operator,
                    "known":0,"arrival":0,"due": if i==1 {30} else {40}});
                if version == "shift-v1" {
                    job["choices"] = choices;
                    job["helper"] = json!(helper);
                    job["release"] = json!(0);
                } else {
                    job["leads"] = json!([operator]);
                    job["steps"] =
                        json!([{"id":format!("part-{i}"),"choices":choices,"witness":helper}]);
                }
                work.push(job);
            }
            input[if version == "shift-v1" {
                "work"
            } else {
                "experiments"
            }] = json!(work);
            for help in [5, 150, -1] {
                for person in input["people"].as_object_mut().unwrap().values_mut() {
                    person["help"] = json!(help);
                }
                let trace = run(&world, &input);
                let facts = trace["facts"].as_array().unwrap();
                let starts: Vec<_> = facts.iter().filter(|f| f["kind"] == "start").collect();
                if help < 0 {
                    assert!(starts.is_empty());
                } else {
                    assert_eq!(starts.len(), n, "{version}, help={help}");
                    assert_eq!(starts[0]["id"], "joint-1");
                    assert!(
                        starts
                            .iter()
                            .all(|s| s["data"]["members"].as_object().unwrap().len() == 2)
                    );
                    assert_eq!(facts.iter().filter(|f| f["kind"] == "delivery").count(), n);
                    if n == 2 {
                        // The earlier invitation is impossible for its witness.
                        // Neither person should lose the other, admissible role.
                        let mut denied = world.clone();
                        denied["extra_stations"][0]["required_skills"] = json!(16);
                        denied["worker"]["skills"] = json!(0);
                        let trace = run(&denied, &input);
                        let delivered: Vec<_> = trace["facts"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .filter(|f| f["kind"] == "delivery")
                            .map(|f| &f["id"])
                            .collect();
                        assert_eq!(delivered, vec!["joint-0"]);
                    }
                }
            }
        }
    }
}

#[test]
fn joint_check_needs_a_second_visible_position_before_inviting_anyone() {
    for version in ["shift-v1", "shift-v2"] {
        let mut input = case(version, json!([[17, 31, 1]]));
        if version == "shift-v1" {
            input["work"][0]["helper"] = json!(41);
        } else {
            input["experiments"][0]["steps"][0]["witness"] = json!(41);
        }
        let trace = run(&room(), &input);
        assert!(trace["facts"].as_array().unwrap().is_empty());
        assert!(
            trace["decisions"]
                .as_array()
                .unwrap()
                .iter()
                .all(|d| d.get("ask").is_none())
        );
    }
}

#[test]
fn joint_station_is_selected_after_consent_and_must_admit_both_people() {
    let mut world = room();
    world["station"]["extra_interaction_pos"] = json!([{"x":3,"y":3}]);
    world["extra_stations"][0]["extra_interaction_pos"] = json!([{"x":7,"y":3}]);
    world["station"]["required_skills"] = json!(16);
    world["extra_workers"][0]["skills"] = json!(0);
    for version in ["shift-v1", "shift-v2"] {
        let mut input = case(version, json!([[17, 31, 2], [17, 61, 2]]));
        if version == "shift-v1" {
            input["work"][0]["helper"] = json!(41);
        } else {
            input["experiments"][0]["steps"][0]["witness"] = json!(41);
        }
        let trace = run(&world, &input);
        let start = trace["facts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["kind"] == "start")
            .unwrap();
        assert_eq!(start["tick"], 1);
        assert_eq!(start["data"]["station"], 61);
        assert_eq!(start["data"]["members"].as_object().unwrap().len(), 2);
        input["people"]["41"]["help"] = json!(-1);
        let denied = run(&world, &input);
        assert!(
            !denied["facts"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["kind"] == "start")
        );
    }
}

#[test]
fn rejected_v1_public_attempt_does_not_claim_the_work() {
    let mut input = case("shift-v1", json!([[17, 31, 2]]));
    input["work"].as_array_mut().unwrap().push(json!({
        "id":"public","source":"public","owner":null,"known":0,"arrival":0,"release":0,
        "due":17,"choices":[[41,31,2],[79,89,2]]
    }));
    let trace = run(&room(), &input);
    let rejection = trace["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["outcome"]["status"] == "rejected")
        .unwrap();
    assert_eq!(rejection["worker"], 41);
    assert_eq!(rejection["outcome"]["reason"]["code"], "station_occupied");
    assert_eq!(
        rejection["outcome"]["reason"]["occupied_by"]["worker_id"],
        17
    );
    assert_eq!(trace["facts"][1]["id"], "public");
    assert_eq!(trace["facts"][1]["tick"], 0);
    assert_eq!(trace["facts"][1]["data"]["worker"], 79);
}
