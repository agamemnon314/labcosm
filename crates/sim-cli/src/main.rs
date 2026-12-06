use serde::{Deserialize, Serialize};
use sim_core::{
    AuthorityLevel, Command, CommandLogFile, Scenario, SimTime, Snapshot, StateHash, World,
    snapshot::{BranchComparisonReport, ReplayReport},
    view::WorldView,
};
use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process;
use std::time::Instant;

#[derive(Serialize)]
struct ValidateOutput {
    ok: bool,
    scenario_id: String,
    scenario_hash: StateHash,
    initial_state_hash: StateHash,
    stations: usize,
    workers: usize,
    orders: usize,
}

#[derive(Serialize)]
struct VerifySnapshotOutput {
    ok: bool,
    schema_version: String,
    scenario_id: String,
    now_ms: SimTime,
    state_hash: StateHash,
}

#[derive(Serialize)]
struct RunOutput {
    scenario_id: String,
    scenario_hash: StateHash,
    until_ms: SimTime,
    events_processed: usize,
    final_state_hash: StateHash,
    summary: sim_core::view::WorldSummaryView,
    view: WorldView,
}

#[derive(Serialize)]
struct BenchmarkEntry {
    name: String,
    scenario_id: String,
    input_hash: StateHash,
    until_ms: SimTime,
    iterations: usize,
    init_median_us: u128,
    run_median_us: u128,
    run_p95_us: u128,
    snapshot_median_us: u128,
    restore_median_us: u128,
    fork_median_us: u128,
    events_processed_total: u64,
    completed_orders: usize,
    total_orders: usize,
    final_state_hash: StateHash,
}

#[derive(Serialize)]
struct BranchBenchEntry {
    forks: usize,
    copy_total_us: u128,
    copy_median_us: u128,
    run_total_us: u128,
    cross_branch_isolated: bool,
    branch_hash_a: StateHash,
    branch_hash_b: StateHash,
}

#[derive(Serialize)]
struct BenchmarkOutput {
    os: String,
    arch: String,
    build_profile: String,
    rust_semantics_version: String,
    workloads: Vec<BenchmarkEntry>,
    branch_100x: BranchBenchEntry,
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &str) -> Result<T, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))?;
    serde_json::from_str(&raw).map_err(|e| format!("failed to parse JSON {path}: {e}"))
}

fn write_json<T: Serialize>(path: &str, value: &T) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("failed to create dir for {path}: {e}"))?;
    }
    let json =
        serde_json::to_string_pretty(value).map_err(|e| format!("JSON encode error: {e}"))?;
    fs::write(path, json).map_err(|e| format!("failed to write {path}: {e}"))
}

fn parse_u64_flag(args: &[String], flag: &str) -> Result<Option<u64>, String> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == flag {
            let val = args
                .get(i + 1)
                .ok_or_else(|| format!("missing value for {flag}"))?;
            let parsed: u64 = val
                .parse()
                .map_err(|_| format!("invalid integer for {flag}: {val}"))?;
            return Ok(Some(parsed));
        }
        i += 1;
    }
    Ok(None)
}

fn parse_str_flag<'a>(args: &'a [String], flag: &str) -> Result<Option<&'a str>, String> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == flag {
            let val = args
                .get(i + 1)
                .ok_or_else(|| format!("missing value for {flag}"))?;
            return Ok(Some(val.as_str()));
        }
        i += 1;
    }
    Ok(None)
}

fn print_stdout_json<T: Serialize>(value: &T) -> Result<(), String> {
    let s = serde_json::to_string_pretty(value).map_err(|e| format!("JSON encode error: {e}"))?;
    println!("{s}");
    Ok(())
}

fn run_cli() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    let Some(cmd) = args.get(1).map(String::as_str) else {
        return Err(
            "usage: sim-cli <validate|run|replay|verify-snapshot|compare|benchmark> ..."
                .to_string(),
        );
    };

    match cmd {
        "validate" => {
            let path = args
                .get(2)
                .ok_or("usage: sim-cli validate <scenario.json>")?;
            let scenario: Scenario = read_json(path)?;
            let world = World::new(scenario.clone()).map_err(|e| e.to_string())?;
            let out = ValidateOutput {
                ok: true,
                scenario_id: scenario.scenario_id,
                scenario_hash: world.scenario_hash().clone(),
                initial_state_hash: world.state_hash(),
                stations: scenario.stations.len(),
                workers: scenario.workers.len(),
                orders: scenario.initial_orders.len(),
            };
            print_stdout_json(&out)?;
        }
        "run" => {
            let path = args
                .get(2)
                .ok_or("usage: sim-cli run <scenario.json> --until-ms <ms> [options]")?;
            let until_raw =
                parse_u64_flag(&args[3..], "--until-ms")?.ok_or("run requires --until-ms <ms>")?;
            let until_ms = SimTime::new(until_raw)?;
            let commands_path = parse_str_flag(&args[3..], "--commands")?;
            let out_path = parse_str_flag(&args[3..], "--out")?;
            let snapshot_out = parse_str_flag(&args[3..], "--snapshot-out")?;
            let cmd_log_out = parse_str_flag(&args[3..], "--command-log-out")?;

            let scenario: Scenario = read_json(path)?;
            let (world, events_processed) = if let Some(cmd_p) = commands_path {
                let log: CommandLogFile = read_json(cmd_p)?;
                let (w, _rep) = World::replay_from_scenario(scenario, &log, until_ms)
                    .map_err(|e| e.to_string())?;
                let ev = w.view().summary.events_processed_total as usize;
                (w, ev)
            } else {
                let mut w = World::new(scenario).map_err(|e| e.to_string())?;
                let rep = w.advance_to(until_ms).map_err(|e| e.to_string())?;
                (w, rep.events_processed)
            };

            let view = world.view();
            let out = RunOutput {
                scenario_id: view.scenario_id.clone(),
                scenario_hash: view.scenario_hash.clone(),
                until_ms,
                events_processed,
                final_state_hash: world.state_hash(),
                summary: view.summary.clone(),
                view,
            };

            if let Some(p) = snapshot_out {
                let snap = world.snapshot().map_err(|e| e.to_string())?;
                write_json(p, &snap)?;
            }
            if let Some(p) = cmd_log_out {
                let log = world.command_log();
                write_json(p, &log)?;
            }
            if let Some(p) = out_path {
                write_json(p, &out)?;
            }
            print_stdout_json(&out)?;
        }
        "replay" => {
            let scen_path = args.get(2).ok_or(
                "usage: sim-cli replay <scenario.json> <commands.json> --until-ms <ms> [--out <path>] [--snapshot-out <path>]",
            )?;
            let cmd_path = args.get(3).ok_or(
                "usage: sim-cli replay <scenario.json> <commands.json> --until-ms <ms> [--out <path>] [--snapshot-out <path>]",
            )?;
            let until_raw = parse_u64_flag(&args[4..], "--until-ms")?
                .ok_or("replay requires --until-ms <ms>")?;
            let until_ms = SimTime::new(until_raw)?;
            let out_path = parse_str_flag(&args[4..], "--out")?;
            let snapshot_out = parse_str_flag(&args[4..], "--snapshot-out")?;

            let scenario: Scenario = read_json(scen_path)?;
            let log: CommandLogFile = read_json(cmd_path)?;
            let (world, report): (World, ReplayReport) =
                World::replay_from_scenario(scenario, &log, until_ms).map_err(|e| e.to_string())?;

            if let Some(p) = snapshot_out {
                let snap = world.snapshot().map_err(|e| e.to_string())?;
                write_json(p, &snap)?;
            }
            if let Some(p) = out_path {
                write_json(p, &report)?;
            }
            print_stdout_json(&report)?;
        }
        "verify-snapshot" => {
            let snap_path = args
                .get(2)
                .ok_or("usage: sim-cli verify-snapshot <snapshot.json>")?;
            let snap: Snapshot = read_json(snap_path)?;
            let world = World::restore(snap.clone()).map_err(|e| e.to_string())?;
            let out = VerifySnapshotOutput {
                ok: true,
                schema_version: snap.schema_version,
                scenario_id: snap.scenario.scenario_id,
                now_ms: world.now(),
                state_hash: world.state_hash(),
            };
            print_stdout_json(&out)?;
        }
        "compare" => {
            let snap_path = args.get(2).ok_or(
                "usage: sim-cli compare <snapshot.json> <branch_a.json> <branch_b.json> --until-ms <ms> [--out <path>]",
            )?;
            let branch_a_path = args.get(3).ok_or(
                "usage: sim-cli compare <snapshot.json> <branch_a.json> <branch_b.json> --until-ms <ms> [--out <path>]",
            )?;
            let branch_b_path = args.get(4).ok_or(
                "usage: sim-cli compare <snapshot.json> <branch_a.json> <branch_b.json> --until-ms <ms> [--out <path>]",
            )?;
            let until_raw = parse_u64_flag(&args[5..], "--until-ms")?
                .ok_or("compare requires --until-ms <ms>")?;
            let until_ms = SimTime::new(until_raw)?;
            let out_path = parse_str_flag(&args[5..], "--out")?;

            let snap: Snapshot = read_json(snap_path)?;
            let log_a: CommandLogFile = read_json(branch_a_path)?;
            let log_b: CommandLogFile = read_json(branch_b_path)?;

            let report: BranchComparisonReport = World::compare_branches(
                snap,
                branch_a_path,
                &log_a,
                branch_b_path,
                &log_b,
                until_ms,
            )
            .map_err(|e| e.to_string())?;

            if let Some(p) = out_path {
                write_json(p, &report)?;
            }
            print_stdout_json(&report)?;
        }
        "benchmark" => {
            let out_path = parse_str_flag(&args[2..], "--out")?;
            let baseline_path =
                parse_str_flag(&args[2..], "--baseline")?.unwrap_or("scenarios/pd_baseline.json");
            let stress_path = parse_str_flag(&args[2..], "--stress")?
                .unwrap_or("scenarios/stress_synthetic.json");

            let baseline_scen: Scenario = read_json(baseline_path)?;
            let stress_scen: Scenario = read_json(stress_path)?;

            let baseline_bench = bench_workload(
                "pd_baseline (3 workers, 6 orders)",
                &baseline_scen,
                SimTime::new(86_400_000)?,
                15,
            )?;
            let stress_bench = bench_workload(
                "stress_synthetic (50 workers, 240 orders)",
                &stress_scen,
                SimTime::new(86_400_000)?,
                5,
            )?;

            // 100x fork & run benchmark
            let mut base_w = World::new(baseline_scen).map_err(|e| e.to_string())?;
            base_w
                .advance_to(SimTime::new(120_000)?)
                .map_err(|e| e.to_string())?;
            let t_copy = Instant::now();
            let mut copy_times = Vec::with_capacity(100);
            let mut forks = Vec::with_capacity(100);
            for _ in 0..100 {
                let t0 = Instant::now();
                let f = base_w.fork();
                copy_times.push(t0.elapsed().as_micros());
                forks.push(f);
            }
            let copy_total_us = t_copy.elapsed().as_micros();
            copy_times.sort_unstable();
            let copy_median_us = copy_times[50];

            let horizon = SimTime::new(3_600_000)?;
            let t_run = Instant::now();
            for (idx, f) in forks.iter_mut().enumerate() {
                if idx % 2 == 0 {
                    let _ = f
                        .apply_command_now(sim_core::Command::RestockMaterial {
                            material_id: sim_core::MaterialId::new("prep_kit")?,
                            quantity: 2,
                        })
                        .map_err(|e| e.to_string())?;
                }
                f.advance_to(horizon).map_err(|e| e.to_string())?;
            }
            let run_total_us = t_run.elapsed().as_micros();
            let h0 = forks[0].state_hash();
            let h1 = forks[1].state_hash();
            let isolated = h0 != h1 && forks.iter().step_by(2).all(|f| f.state_hash() == h0);

            let out = BenchmarkOutput {
                os: env::consts::OS.to_string(),
                arch: env::consts::ARCH.to_string(),
                build_profile: if cfg!(debug_assertions) {
                    "debug"
                } else {
                    "release"
                }
                .to_string(),
                rust_semantics_version: sim_core::ENGINE_SEMANTICS_VERSION.to_string(),
                workloads: vec![baseline_bench, stress_bench],
                branch_100x: BranchBenchEntry {
                    forks: 100,
                    copy_total_us,
                    copy_median_us,
                    run_total_us,
                    cross_branch_isolated: isolated,
                    branch_hash_a: h0,
                    branch_hash_b: h1,
                },
            };
            if let Some(p) = out_path {
                write_json(p, &out)?;
            }
            print_stdout_json(&out)?;
        }
        "agent-session" => {
            let scen_path = args.get(2).ok_or(
                "usage: sim-cli agent-session <scenario.json> [--record-out <cmdlog.json>]",
            )?;
            let record_out = parse_str_flag(&args[3..], "--record-out")?;
            let scenario: Scenario = read_json(scen_path)?;
            run_agent_session(scenario, record_out)?;
        }
        other => return Err(format!("unknown subcommand {other:?}")),
    }

    Ok(())
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum AgentSessionReq {
    Observe,
    LegalActions,
    Act {
        command: Command,
    },
    StepNextEvent,
    StepUntil {
        until_ms: u64,
    },
    ForkRollout {
        #[serde(default)]
        commands: Vec<Command>,
        horizon_delta_ms: u64,
    },
    ExportLog,
    Reset,
    Quit,
}

fn write_jsonl(val: &impl Serialize) -> Result<(), String> {
    let line = serde_json::to_string(val).map_err(|e| format!("JSON encode error: {e}"))?;
    let mut out = io::stdout().lock();
    writeln!(out, "{line}").map_err(|e| format!("stdout write error: {e}"))?;
    out.flush()
        .map_err(|e| format!("stdout flush error: {e}"))?;
    Ok(())
}

fn run_agent_session(scenario: Scenario, record_out: Option<&str>) -> Result<(), String> {
    let mut world = World::new(scenario.clone()).map_err(|e| e.to_string())?;
    let stdin = io::stdin();

    for line_res in stdin.lock().lines() {
        let raw = line_res.map_err(|e| format!("stdin read error: {e}"))?;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: AgentSessionReq = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(e) => {
                write_jsonl(&serde_json::json!({
                    "ok": false,
                    "error": format!("invalid request JSON: {e}")
                }))?;
                continue;
            }
        };

        match req {
            AgentSessionReq::Observe => {
                let view = world.view();
                let scorecard = world.scorecard();
                let legal_actions = world.legal_actions(AuthorityLevel::AgentPolicy);
                write_jsonl(&serde_json::json!({
                    "ok": true,
                    "view": view,
                    "scorecard": scorecard,
                    "legal_actions": legal_actions,
                }))?;
            }
            AgentSessionReq::LegalActions => {
                let legal_actions = world.legal_actions(AuthorityLevel::AgentPolicy);
                write_jsonl(&serde_json::json!({
                    "ok": true,
                    "legal_actions": legal_actions,
                }))?;
            }
            AgentSessionReq::Act { command } => {
                match world.apply_command_checked(command, AuthorityLevel::AgentPolicy) {
                    Ok(outcome) => write_jsonl(&serde_json::json!({
                        "ok": true,
                        "outcome": outcome,
                        "scorecard": world.scorecard(),
                    }))?,
                    Err(e) => write_jsonl(&serde_json::json!({
                        "ok": false,
                        "error": e.to_string(),
                    }))?,
                }
            }
            AgentSessionReq::StepNextEvent => match world.advance_next_event() {
                Ok(report) => write_jsonl(&serde_json::json!({
                    "ok": true,
                    "report": report,
                    "scorecard": world.scorecard(),
                }))?,
                Err(e) => write_jsonl(&serde_json::json!({
                    "ok": false,
                    "error": e.to_string(),
                }))?,
            },
            AgentSessionReq::StepUntil { until_ms } => {
                let target = match SimTime::new(until_ms) {
                    Ok(t) => t,
                    Err(e) => {
                        write_jsonl(&serde_json::json!({ "ok": false, "error": e }))?;
                        continue;
                    }
                };
                match world.advance_to(target) {
                    Ok(report) => write_jsonl(&serde_json::json!({
                        "ok": true,
                        "report": report,
                        "scorecard": world.scorecard(),
                    }))?,
                    Err(e) => write_jsonl(&serde_json::json!({
                        "ok": false,
                        "error": e.to_string(),
                    }))?,
                }
            }
            AgentSessionReq::ForkRollout {
                commands,
                horizon_delta_ms,
            } => {
                let mut branch = world.fork();
                let mut outcomes = Vec::with_capacity(commands.len());
                let mut err_msg: Option<String> = None;
                for c in commands {
                    match branch.apply_command_checked(c, AuthorityLevel::AgentPolicy) {
                        Ok(o) => outcomes.push(o),
                        Err(e) => {
                            err_msg = Some(e.to_string());
                            break;
                        }
                    }
                }
                if let Some(msg) = err_msg {
                    write_jsonl(&serde_json::json!({ "ok": false, "error": msg }))?;
                    continue;
                }
                let target_raw = world.now().as_u64().saturating_add(horizon_delta_ms);
                let target = SimTime::new(target_raw)?;
                match branch.advance_to(target) {
                    Ok(_) => write_jsonl(&serde_json::json!({
                        "ok": true,
                        "outcomes": outcomes,
                        "scorecard": branch.scorecard(),
                        "final_state_hash": branch.state_hash(),
                    }))?,
                    Err(e) => write_jsonl(&serde_json::json!({
                        "ok": false,
                        "error": e.to_string(),
                    }))?,
                }
            }
            AgentSessionReq::ExportLog => {
                let log = world.command_log();
                if let Some(p) = record_out {
                    write_json(p, &log)?;
                }
                write_jsonl(&serde_json::json!({
                    "ok": true,
                    "command_log": log,
                }))?;
            }
            AgentSessionReq::Reset => {
                world = World::new(scenario.clone()).map_err(|e| e.to_string())?;
                write_jsonl(&serde_json::json!({
                    "ok": true,
                    "scorecard": world.scorecard(),
                }))?;
            }
            AgentSessionReq::Quit => {
                if let Some(p) = record_out {
                    write_json(p, &world.command_log())?;
                }
                write_jsonl(&serde_json::json!({ "ok": true, "bye": true }))?;
                return Ok(());
            }
        }
    }

    if let Some(p) = record_out {
        write_json(p, &world.command_log())?;
    }
    Ok(())
}

fn bench_workload(
    name: &str,
    scenario: &Scenario,
    until_ms: SimTime,
    iterations: usize,
) -> Result<BenchmarkEntry, String> {
    let mut init_times = Vec::with_capacity(iterations);
    let mut run_times = Vec::with_capacity(iterations);
    let mut snap_times = Vec::with_capacity(iterations);
    let mut restore_times = Vec::with_capacity(iterations);
    let mut fork_times = Vec::with_capacity(iterations);

    let mut last_events = 0u64;
    let mut last_completed = 0usize;
    let mut last_total = 0usize;
    let mut last_hash = StateHash(String::new());
    let input_hash = scenario.canonical_hash().map_err(|e| e.to_string())?;

    for _ in 0..iterations {
        let t0 = Instant::now();
        let mut w = World::new(scenario.clone()).map_err(|e| e.to_string())?;
        init_times.push(t0.elapsed().as_micros());

        let t1 = Instant::now();
        w.advance_to(until_ms).map_err(|e| e.to_string())?;
        run_times.push(t1.elapsed().as_micros());

        let t2 = Instant::now();
        let snap = w.snapshot().map_err(|e| e.to_string())?;
        snap_times.push(t2.elapsed().as_micros());

        let t3 = Instant::now();
        let _restored = World::restore(snap).map_err(|e| e.to_string())?;
        restore_times.push(t3.elapsed().as_micros());

        let t4 = Instant::now();
        let _forked = w.fork();
        fork_times.push(t4.elapsed().as_micros());

        let view = w.view();
        last_events = view.summary.events_processed_total;
        last_completed = view.summary.completed_orders;
        last_total = view.summary.total_orders;
        last_hash = w.state_hash();
    }

    init_times.sort_unstable();
    run_times.sort_unstable();
    snap_times.sort_unstable();
    restore_times.sort_unstable();
    fork_times.sort_unstable();

    let p95_idx = ((iterations * 95) / 100).min(iterations - 1);

    Ok(BenchmarkEntry {
        name: name.to_string(),
        scenario_id: scenario.scenario_id.clone(),
        input_hash,
        until_ms,
        iterations,
        init_median_us: init_times[iterations / 2],
        run_median_us: run_times[iterations / 2],
        run_p95_us: run_times[p95_idx],
        snapshot_median_us: snap_times[iterations / 2],
        restore_median_us: restore_times[iterations / 2],
        fork_median_us: fork_times[iterations / 2],
        events_processed_total: last_events,
        completed_orders: last_completed,
        total_orders: last_total,
        final_state_hash: last_hash,
    })
}

fn main() {
    if let Err(err) = run_cli() {
        eprintln!("error: {err}");
        process::exit(1);
    }
}
