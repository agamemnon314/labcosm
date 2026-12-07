#![forbid(unsafe_code)]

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
        "Usage:\n  sim-cli validate <scenario.json>\n  sim-cli run <scenario.json> [--load-snapshot <snap.json>] [--save-snapshot <snap.json>] [--start] [--duration-ticks N] [--commands-json <json>] [--until-tick T]"
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        print_usage();
        return ExitCode::from(2);
    };

    match cmd {
        "validate" => {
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
        "run" => {
            let mut scenario_path: Option<String> = None;
            let mut idx = 1;
            if let Some(first) = args.get(1)
                && !first.starts_with("--")
            {
                scenario_path = Some(first.clone());
                idx = 2;
            }
            let mut do_start = false;
            let mut duration_override: Option<u64> = None;
            let mut commands_json: Option<String> = None;
            let mut load_snapshot_path: Option<String> = None;
            let mut save_snapshot_path: Option<String> = None;
            let mut until_tick: u64 = 0;

            while idx < args.len() {
                match args[idx].as_str() {
                    "--start" => {
                        do_start = true;
                        idx += 1;
                    }
                    "--duration-ticks" => {
                        let Some(val) = args.get(idx + 1) else {
                            eprintln!("missing value for --duration-ticks");
                            return ExitCode::from(2);
                        };
                        match val.parse::<u64>() {
                            Ok(n) => duration_override = Some(n),
                            Err(e) => {
                                eprintln!("invalid --duration-ticks '{val}': {e}");
                                return ExitCode::from(2);
                            }
                        }
                        idx += 2;
                    }
                    "--commands-json" => {
                        let Some(val) = args.get(idx + 1) else {
                            eprintln!("missing value for --commands-json");
                            return ExitCode::from(2);
                        };
                        commands_json = Some(val.clone());
                        idx += 2;
                    }
                    "--load-snapshot" => {
                        let Some(val) = args.get(idx + 1) else {
                            eprintln!("missing value for --load-snapshot");
                            return ExitCode::from(2);
                        };
                        load_snapshot_path = Some(val.clone());
                        idx += 2;
                    }
                    "--save-snapshot" => {
                        let Some(val) = args.get(idx + 1) else {
                            eprintln!("missing value for --save-snapshot");
                            return ExitCode::from(2);
                        };
                        save_snapshot_path = Some(val.clone());
                        idx += 2;
                    }
                    "--until-tick" => {
                        let Some(val) = args.get(idx + 1) else {
                            eprintln!("missing value for --until-tick");
                            return ExitCode::from(2);
                        };
                        match val.parse::<u64>() {
                            Ok(t) => until_tick = t,
                            Err(e) => {
                                eprintln!("invalid --until-tick '{val}': {e}");
                                return ExitCode::from(2);
                            }
                        }
                        idx += 2;
                    }
                    other => {
                        eprintln!("unknown flag: {other}");
                        return ExitCode::from(2);
                    }
                }
            }

            let mut world = if let Some(snap_path) = load_snapshot_path {
                let raw = match fs::read_to_string(&snap_path) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("Error reading snapshot '{snap_path}': {e}");
                        return ExitCode::from(1);
                    }
                };
                match World::load_snapshot_json(&raw) {
                    Ok(w) => w,
                    Err(e) => {
                        eprintln!("Error loading snapshot '{snap_path}': {e}");
                        return ExitCode::from(1);
                    }
                }
            } else {
                let Some(path) = scenario_path else {
                    print_usage();
                    return ExitCode::from(2);
                };
                let scenario = match load_scenario(&path) {
                    Ok(s) => s,
                    Err(err) => {
                        eprintln!("Error: {err}");
                        return ExitCode::from(1);
                    }
                };
                match World::new(scenario) {
                    Ok(w) => w,
                    Err(err) => {
                        eprintln!("Error initializing world: {err}");
                        return ExitCode::from(1);
                    }
                }
            };

            let start_outcome = if do_start {
                let v0 = world.view();
                Some(world.apply_command(Command::StartManualCheck {
                    worker_id: v0.worker.id,
                    station_id: v0.station.id,
                    duration_ticks: duration_override,
                }))
            } else {
                None
            };

            let mut command_outcomes = Vec::new();
            if let Some(raw_cmds) = commands_json {
                let cmds: Vec<TimedCommand> = match serde_json::from_str(&raw_cmds) {
                    Ok(c) => c,
                    Err(e) => {
                        eprintln!("Invalid --commands-json: {e}");
                        return ExitCode::from(2);
                    }
                };
                for tc in cmds {
                    let tick = match SimTick::new(tc.at_tick) {
                        Ok(t) => t,
                        Err(err) => {
                            eprintln!("Invalid command at_tick {}: {err}", tc.at_tick);
                            return ExitCode::from(1);
                        }
                    };
                    if let Err(err) = world.advance_to(tick) {
                        eprintln!("Command timeline advance error: {err}");
                        return ExitCode::from(1);
                    }
                    command_outcomes.push(world.apply_command(tc.cmd));
                }
            }

            let target = match SimTick::new(until_tick) {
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

            if let Some(snap_path) = save_snapshot_path {
                let snap_json = match world.save_snapshot_json() {
                    Ok(j) => j,
                    Err(err) => {
                        eprintln!("Snapshot serialize error: {err}");
                        return ExitCode::from(1);
                    }
                };
                if let Err(err) = fs::write(&snap_path, snap_json) {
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
        _ => {
            print_usage();
            ExitCode::from(2)
        }
    }
}
