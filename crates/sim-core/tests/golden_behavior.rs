use serde::{Deserialize, Serialize};
use sim_core::{
    Command, FollowupStep, JobId, RequestId, SampleId, ScenarioDef, StationId, TaskId, TaskStatus,
    WorkerId, World, WorldView,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const CHECKPOINT_TICKS: [u64; 8] = [0, 10, 25, 50, 100, 200, 400, 800];
const MAX_NORMAL_TICKS: u64 = 1000;
const MAX_FUZZ_TICKS: u64 = 800;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct GoldenRun {
    scenario: String,
    mode: String,
    seed: u64,
    final_tick: u64,
    chain: String,
    final_digest: String,
    checkpoints: BTreeMap<u64, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct GoldenSuite {
    baseline_commit: String,
    runs: Vec<GoldenRun>,
}

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9e37_79b9_7f4a_7c15
        } else {
            seed
        })
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn next_usize(&mut self, len: usize) -> usize {
        (self.next_u64() as usize) % len
    }
}

fn fnv64_bytes(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn fnv64_fold(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= u64::from(b);
        *hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
}

fn pick_fuzz_command(view: &WorldView, rng: &mut Rng) -> Command {
    let worker_id = if !view.workers.is_empty() && !rng.next_u64().is_multiple_of(5) {
        view.workers[rng.next_usize(view.workers.len())].id
    } else {
        WorkerId(999)
    };
    let station_id = if !view.stations.is_empty() && !rng.next_u64().is_multiple_of(5) {
        view.stations[rng.next_usize(view.stations.len())].id
    } else {
        StationId(999)
    };
    let task_id = if !view.tasks.is_empty() && !rng.next_u64().is_multiple_of(5) {
        view.tasks[rng.next_usize(view.tasks.len())].id
    } else {
        TaskId(999)
    };
    let active_jobs: Vec<JobId> = view
        .workers
        .iter()
        .filter_map(|w| w.active_job_id)
        .collect();
    let job_id = if !active_jobs.is_empty() && !rng.next_u64().is_multiple_of(4) {
        active_jobs[rng.next_usize(active_jobs.len())]
    } else {
        JobId(999)
    };
    let request_id = if !view.wait_queue.is_empty() && !rng.next_u64().is_multiple_of(4) {
        view.wait_queue[rng.next_usize(view.wait_queue.len())].id
    } else {
        RequestId(999)
    };

    match rng.next_u64() % 6 {
        0 => Command::CancelTask { task_id },
        1 => Command::CancelJob { job_id },
        2 => Command::RequestTask { worker_id, task_id },
        3 => Command::CancelWaitRequest { request_id },
        4 => Command::RestockReagent {
            amount: ((rng.next_u64() % 3) + 1) as u32,
        },
        _ => pick_enqueue_command(view, station_id, worker_id, rng),
    }
}

fn pick_enqueue_command(
    view: &WorldView,
    station_id: StationId,
    worker_id: WorkerId,
    rng: &mut Rng,
) -> Command {
    if !view.samples.is_empty() {
        let sample_id = if !rng.next_u64().is_multiple_of(5) {
            view.samples[rng.next_usize(view.samples.len())].id
        } else {
            SampleId(999)
        };
        let followup = if view.stations.len() >= 2 && rng.next_u64().is_multiple_of(4) {
            let st2 = view.stations[rng.next_usize(view.stations.len())].id;
            Some(FollowupStep {
                station_id: st2,
                load_ticks: 1,
                auto_ticks: 2,
                unload_ticks: 1,
                reagent_cost: 0,
            })
        } else {
            None
        };
        let reagent_cost = if view.reagent.is_some() { 1 } else { 0 };
        Command::EnqueueSampleProcess {
            station_id,
            sample_id,
            load_ticks: Some(1),
            auto_ticks: Some(2),
            unload_ticks: Some(1),
            reagent_cost,
            assigned_worker: if rng.next_u64().is_multiple_of(2) {
                Some(worker_id)
            } else {
                None
            },
            followup,
        }
    } else {
        Command::EnqueueManualCheck {
            station_id,
            duration_ticks: Some(2),
        }
    }
}

fn all_tasks_terminal(world: &World) -> bool {
    let view = world.view();
    !view.tasks.is_empty()
        && view.tasks.iter().all(|t| {
            matches!(
                t.status,
                TaskStatus::Completed { .. }
                    | TaskStatus::Cancelled { .. }
                    | TaskStatus::Expired { .. }
                    | TaskStatus::Skipped
            )
        })
        && view.workers.iter().all(|w| !w.busy && !w.moving)
}

fn verify_snapshot_roundtrip(world: &World, label: &str) {
    let snap_json = world
        .save_snapshot_json()
        .unwrap_or_else(|e| panic!("{label}: save_snapshot_json failed: {e}"));
    let mut restored = World::load_snapshot_json(&snap_json)
        .unwrap_or_else(|e| panic!("{label}: load_snapshot_json failed: {e}"));
    let mut cloned = world.clone();
    for step in 0..5 {
        cloned.step_tick();
        restored.step_tick();
        assert_eq!(
            restored.state_digest(),
            cloned.state_digest(),
            "{label}: snapshot roundtrip diverged after +{step} ticks"
        );
    }
}

fn record_checkpoint_and_chain(
    tick: u64,
    world: &World,
    outcome_json: Option<&str>,
    chain: &mut u64,
    checkpoints: &mut BTreeMap<u64, String>,
    label: &str,
) {
    let digest = world.state_digest();
    fnv64_fold(chain, &tick.to_le_bytes());
    if let Some(out) = outcome_json {
        fnv64_fold(chain, out.as_bytes());
    }
    fnv64_fold(chain, digest.as_bytes());
    if CHECKPOINT_TICKS.contains(&tick) {
        checkpoints.insert(tick, digest);
    }
    if tick == 25 || tick == 100 {
        verify_snapshot_roundtrip(world, label);
    }
}

fn run_normal_trajectory(name: &str, scenario: ScenarioDef) -> GoldenRun {
    let mut world = World::new(scenario).unwrap_or_else(|e| panic!("{name}: new failed: {e}"));
    let mut chain = 0xcbf2_9ce4_8422_2325u64;
    let mut checkpoints = BTreeMap::new();
    record_checkpoint_and_chain(0, &world, None, &mut chain, &mut checkpoints, name);

    let mut trailing = 0u64;
    let mut final_tick = 0u64;
    for tick in 1..=MAX_NORMAL_TICKS {
        world.step_tick();
        final_tick = tick;
        record_checkpoint_and_chain(tick, &world, None, &mut chain, &mut checkpoints, name);
        if all_tasks_terminal(&world) {
            trailing += 1;
            if trailing >= 3 {
                break;
            }
        }
    }

    GoldenRun {
        scenario: name.to_owned(),
        mode: "normal".to_owned(),
        seed: 0,
        final_tick,
        chain: format!("{chain:016x}"),
        final_digest: world.state_digest(),
        checkpoints,
    }
}

fn run_fuzz_trajectory(name: &str, scenario: ScenarioDef, seed_k: u64) -> GoldenRun {
    let seed = fnv64_bytes(name.as_bytes()) ^ seed_k;
    let mut rng = Rng::new(seed);
    let mut world = World::new(scenario).unwrap_or_else(|e| panic!("{name}: new failed: {e}"));
    let mut chain = 0xcbf2_9ce4_8422_2325u64;
    let mut checkpoints = BTreeMap::new();
    let label = format!("{name}#fuzz{seed_k}");
    record_checkpoint_and_chain(0, &world, None, &mut chain, &mut checkpoints, &label);

    for tick in 1..=MAX_FUZZ_TICKS {
        world.step_tick();
        let outcome_json = if (rng.next_u64() % 100) < 12 {
            let view = world.view();
            let cmd = pick_fuzz_command(&view, &mut rng);
            let outcome = world.apply_command(cmd);
            Some(serde_json::to_string(&outcome).expect("serialize outcome"))
        } else {
            None
        };
        record_checkpoint_and_chain(
            tick,
            &world,
            outcome_json.as_deref(),
            &mut chain,
            &mut checkpoints,
            &label,
        );
    }

    GoldenRun {
        scenario: name.to_owned(),
        mode: format!("fuzz_{seed_k}"),
        seed,
        final_tick: MAX_FUZZ_TICKS,
        chain: format!("{chain:016x}"),
        final_digest: world.state_digest(),
        checkpoints,
    }
}

fn collect_scenario_files(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read scenarios dir {}: {e}", dir.display()))
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            if path.extension().and_then(|s| s.to_str()) == Some("json") {
                Some(path)
            } else {
                None
            }
        })
        .collect();
    paths.sort();
    paths
}

#[test]
fn golden_behavior_matches_across_all_scenarios() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let scenarios_dir = manifest_dir.join("../../scenarios");
    let golden_path = manifest_dir.join("tests/golden/behavior_digests.json");
    let scenario_files = collect_scenario_files(&scenarios_dir);
    assert_eq!(scenario_files.len(), 23, "expected 23 scenario files");

    let mut runs = Vec::with_capacity(scenario_files.len() * 4);
    for path in &scenario_files {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .expect("utf8 filename");
        let raw = fs::read_to_string(path).expect("read scenario json");
        let scenario: ScenarioDef = serde_json::from_str(&raw).expect("parse scenario json");
        runs.push(run_normal_trajectory(name, scenario.clone()));
        for k in 1..=3 {
            runs.push(run_fuzz_trajectory(name, scenario.clone(), k));
        }
    }

    let current = GoldenSuite {
        baseline_commit: "997b0f7".to_owned(),
        runs,
    };

    if std::env::var("PD_BLESS_GOLDEN").as_deref() == Ok("1") {
        if let Some(parent) = golden_path.parent() {
            fs::create_dir_all(parent).expect("create golden dir");
        }
        let body = serde_json::to_string_pretty(&current).expect("serialize golden suite");
        fs::write(&golden_path, body).expect("write golden fixture");
        return;
    }

    let expected_raw = fs::read_to_string(&golden_path)
        .unwrap_or_else(|e| panic!("missing golden fixture {}: {e}", golden_path.display()));
    let expected: GoldenSuite =
        serde_json::from_str(&expected_raw).expect("parse golden fixture json");
    assert_eq!(current.runs.len(), expected.runs.len(), "run count");
    for (got, want) in current.runs.iter().zip(expected.runs.iter()) {
        assert_eq!(got.scenario, want.scenario);
        assert_eq!(got.mode, want.mode);
        for (tick, want_dg) in &want.checkpoints {
            let got_dg = got.checkpoints.get(tick);
            assert_eq!(
                got_dg,
                Some(want_dg),
                "golden mismatch at {} ({}) tick {}",
                want.scenario,
                want.mode,
                tick
            );
        }
        assert_eq!(
            got.chain, want.chain,
            "golden chain diverged for {} ({})",
            want.scenario, want.mode
        );
        assert_eq!(
            got.final_digest, want.final_digest,
            "final digest diverged for {} ({})",
            want.scenario, want.mode
        );
    }
}
