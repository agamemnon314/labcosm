#![forbid(unsafe_code)]

mod shift;

use serde::{Deserialize, Serialize};
use sim_core::{Command, CommandOutcome, ScenarioDef, SimTick, World, WorldView};
use std::env;
use std::fs;
use std::process::ExitCode;

#[derive(Deserialize)]
struct TimedCommand {
    at_tick: u64,
    cmd: Command,
}

#[derive(Serialize)]
struct RunReport {
    now_tick: SimTick,
    completed_count: u64,
    cancelled_count: u64,
    start_outcome: Option<CommandOutcome>,
    command_outcomes: Vec<CommandOutcome>,
    view: WorldView,
    state_digest: String,
}

fn load_scenario(path: &str) -> Result<ScenarioDef, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("failed to read '{path}': {e}"))?;
    let scenario: ScenarioDef =
        serde_json::from_str(&raw).map_err(|e| format!("invalid scenario JSON '{path}': {e}"))?;
    scenario.validate().map_err(|e| e.to_string())?;
    Ok(scenario)
}

fn print_usage() {
    eprintln!(
        "Usage:\n  sim-cli validate <scenario.json>\n  sim-cli run <scenario.json> [--physical-only] [--load-snapshot <snap.json>] [--save-snapshot <snap.json>] [--start] [--duration-ticks N] [--commands-json <json>] [--until-tick T]\n  sim-cli shift <case.json> <trace.json> [--session assign|full] [--profiles] [--save-at T path] [--resume path]"
    );
}

struct RunArgs {
    scenario_path: Option<String>,
    do_start: bool,
    physical_only: bool,
    duration_override: Option<u64>,
    commands_json: Option<String>,
    load_snapshot_path: Option<String>,
    save_snapshot_path: Option<String>,
    until_tick: u64,
}

fn take_arg<'a>(args: &'a [String], idx: usize, flag: &str) -> Result<&'a str, ExitCode> {
    args.get(idx + 1).map(String::as_str).ok_or_else(|| {
        eprintln!("missing value for {flag}");
        ExitCode::from(2)
    })
}

fn parse_run_args(args: &[String]) -> Result<RunArgs, ExitCode> {
    let mut idx = 1;
    let mut parsed = RunArgs {
        scenario_path: None,
        do_start: false,
        physical_only: false,
        duration_override: None,
        commands_json: None,
        load_snapshot_path: None,
        save_snapshot_path: None,
        until_tick: 0,
    };
    if let Some(first) = args.get(1)
        && !first.starts_with("--")
    {
        parsed.scenario_path = Some(first.clone());
        idx = 2;
    }
    while idx < args.len() {
        match args[idx].as_str() {
            "--physical-only" => {
                parsed.physical_only = true;
                idx += 1;
            }
            "--start" => {
                parsed.do_start = true;
                idx += 1;
            }
            "--duration-ticks" => {
                let val = take_arg(args, idx, "--duration-ticks")?;
                parsed.duration_override = Some(val.parse::<u64>().map_err(|e| {
                    eprintln!("invalid --duration-ticks '{val}': {e}");
                    ExitCode::from(2)
                })?);
                idx += 2;
            }
            "--commands-json" => {
                parsed.commands_json = Some(take_arg(args, idx, "--commands-json")?.to_owned());
                idx += 2;
            }
            "--load-snapshot" => {
                parsed.load_snapshot_path =
                    Some(take_arg(args, idx, "--load-snapshot")?.to_owned());
                idx += 2;
            }
            "--save-snapshot" => {
                parsed.save_snapshot_path =
                    Some(take_arg(args, idx, "--save-snapshot")?.to_owned());
                idx += 2;
            }
            "--until-tick" => {
                let val = take_arg(args, idx, "--until-tick")?;
                parsed.until_tick = val.parse::<u64>().map_err(|e| {
                    eprintln!("invalid --until-tick '{val}': {e}");
                    ExitCode::from(2)
                })?;
                idx += 2;
            }
            other => {
                eprintln!("unknown flag: {other}");
                return Err(ExitCode::from(2));
            }
        }
    }
    Ok(parsed)
}

fn cmd_validate(args: &[String]) -> ExitCode {
    let Some(path) = args.get(1) else {
        print_usage();
        return ExitCode::from(2);
    };
    match load_scenario(path) {
        Ok(s) => {
            println!(
                "OK {} ({}x{}, default_duration={})",
                s.id, s.room.width, s.room.height, s.station.default_check_duration_ticks
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Validation error: {err}");
            ExitCode::from(1)
        }
    }
}

fn load_or_init_world(opts: &RunArgs) -> Result<World, ExitCode> {
    if opts.physical_only && opts.load_snapshot_path.is_some() {
        eprintln!("The snapshot already defines the mounted modules. Omit --physical-only.");
        return Err(ExitCode::from(2));
    }
    if let Some(snap_path) = &opts.load_snapshot_path {
        let raw = fs::read_to_string(snap_path).map_err(|e| {
            eprintln!("Error reading snapshot '{snap_path}': {e}");
            ExitCode::from(1)
        })?;
        return World::load_snapshot_json(&raw).map_err(|e| {
            eprintln!("Error loading snapshot '{snap_path}': {e}");
            ExitCode::from(1)
        });
    }
    let Some(path) = &opts.scenario_path else {
        print_usage();
        return Err(ExitCode::from(2));
    };
    if opts.physical_only {
        let raw = fs::read_to_string(path).map_err(|e| {
            eprintln!("Cannot read physical blueprint: {e}");
            ExitCode::from(1)
        })?;
        let blueprint = serde_json::from_str(&raw).map_err(|e| {
            eprintln!("Invalid physical blueprint: {e}");
            ExitCode::from(1)
        })?;
        return World::new_physical_only(blueprint).map_err(|e| {
            eprintln!("Invalid physical world: {e}");
            ExitCode::from(1)
        });
    }
    let scenario = load_scenario(path).map_err(|err| {
        eprintln!("Error: {err}");
        ExitCode::from(1)
    })?;
    World::new(scenario).map_err(|err| {
        eprintln!("Error initializing world: {err}");
        ExitCode::from(1)
    })
}

fn apply_timed_commands(
    world: &mut World,
    raw_cmds: &str,
) -> Result<Vec<CommandOutcome>, ExitCode> {
    let cmds: Vec<TimedCommand> = serde_json::from_str(raw_cmds).map_err(|e| {
        eprintln!("Invalid --commands-json: {e}");
        ExitCode::from(2)
    })?;
    let mut outcomes = Vec::with_capacity(cmds.len());
    for tc in cmds {
        let tick = SimTick::new(tc.at_tick).map_err(|err| {
            eprintln!("Invalid command at_tick {}: {err}", tc.at_tick);
            ExitCode::from(1)
        })?;
        if let Err(err) = world.advance_to(tick) {
            eprintln!("Command timeline advance error: {err}");
            return Err(ExitCode::from(1));
        }
        outcomes.push(world.apply_command(tc.cmd));
    }
    Ok(outcomes)
}

fn cmd_run(args: &[String]) -> ExitCode {
    let opts = match parse_run_args(args) {
        Ok(o) => o,
        Err(code) => return code,
    };
    let mut world = match load_or_init_world(&opts) {
        Ok(w) => w,
        Err(code) => return code,
    };
    let start_outcome = opts.do_start.then(|| {
        let v0 = world.view();
        world.apply_command(Command::StartManualCheck {
            worker_id: v0.worker.id,
            station_id: v0.station.id,
            duration_ticks: opts.duration_override,
        })
    });
    let command_outcomes = match &opts.commands_json {
        Some(raw) => match apply_timed_commands(&mut world, raw) {
            Ok(out) => out,
            Err(code) => return code,
        },
        None => Vec::new(),
    };
    let target = match SimTick::new(opts.until_tick) {
        Ok(t) => t,
        Err(err) => {
            eprintln!("Invalid --until-tick: {err}");
            return ExitCode::from(1);
        }
    };
    if let Err(err) = world.advance_to(target) {
        eprintln!("Advance error: {err}");
        return ExitCode::from(1);
    }
    if let Some(snap_path) = &opts.save_snapshot_path {
        let snap_json = match world.save_snapshot_json() {
            Ok(j) => j,
            Err(err) => {
                eprintln!("Snapshot serialize error: {err}");
                return ExitCode::from(1);
            }
        };
        if let Err(err) = fs::write(snap_path, snap_json) {
            eprintln!("Failed writing snapshot '{snap_path}': {err}");
            return ExitCode::from(1);
        }
    }
    let view = world.view();
    let report = RunReport {
        now_tick: view.now_tick,
        completed_count: view.completed_count,
        cancelled_count: view.cancelled_count,
        start_outcome,
        command_outcomes,
        state_digest: world.state_digest(),
        view,
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&report).expect("serialize report")
    );
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("campaign") => {
            use std::io::{BufRead, Write};
            let mut game = None;
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                let result = sim_operations::campaign::exchange(&mut game, &line);
                println!(
                    "{}",
                    result.unwrap_or_else(|e| serde_json::json!({"error":e}))
                );
                if std::io::stdout().flush().is_err() {
                    return ExitCode::FAILURE;
                }
            }
            ExitCode::SUCCESS
        }
        Some("validate") => cmd_validate(&args),
        Some("shift") => match shift::run(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("shift: {e}");
                ExitCode::FAILURE
            }
        },
        Some("run") => cmd_run(&args),
        _ => {
            print_usage();
            ExitCode::from(2)
        }
    }
}
