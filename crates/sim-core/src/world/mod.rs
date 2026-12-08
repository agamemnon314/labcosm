mod assign;
mod cancel;
pub mod command;
mod enqueue;
mod invariants;
mod jobs;
mod persistence;
mod stations;
mod toil_exec;
pub mod view;

pub use command::{Command, CommandOutcome, RejectReason, SimError};
pub use view::{StationView, WorkerView, WorldView};

use crate::ids::{SampleId, StationId, StorageSlotId, UniqueIdsManager, WorkerId};
use crate::job::PawnPather;
use crate::material::{ReagentLedger, SampleLocation, SampleState, StorageSlotState};
use crate::record::{CancellationRecord, CompletionRecord, SimLogEntry};
use crate::reservation::{ReservationManager, WaitRequest};
use crate::scenario::{GridPos, RoomRect, ScenarioDef, ScenarioError};
use crate::snapshot::RecordedCommand;
use crate::spatial::{NavigationGrid, SearchWorkspace};
use crate::station::StationState;
use crate::task::{TaskKind, TaskRecord, TaskStatus};
use crate::time::{SimTick, TickManager};
use crate::worker::WorkerState;
use serde::{Deserialize, Serialize};

fn default_next_command_seq() -> u64 {
    1
}

#[derive(Clone, Debug, Default)]
pub(super) struct ScratchSearchWorkspace(pub(super) SearchWorkspace);

impl PartialEq for ScratchSearchWorkspace {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

/// Single authoritative S1–S10 simulation world.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct World {
    pub(super) scenario_id: String,
    pub(super) scenario_title: String,
    pub(super) room: RoomRect,
    pub(super) obstacles: Vec<GridPos>,
    pub(super) clock: TickManager,
    pub(super) ids: UniqueIdsManager,
    pub(super) workers: Vec<WorkerState>,
    pub(super) stations: Vec<StationState>,
    #[serde(default)]
    pub(super) storage_slots: Vec<StorageSlotState>,
    #[serde(default)]
    pub(super) samples: Vec<SampleState>,
    #[serde(default)]
    pub(super) reagent: Option<ReagentLedger>,
    pub(super) reservations: ReservationManager,
    pub(super) tasks: Vec<TaskRecord>,
    pub(super) wait_queue: Vec<WaitRequest>,
    pub(super) completions: Vec<CompletionRecord>,
    pub(super) cancellations: Vec<CancellationRecord>,
    pub(super) logs: Vec<SimLogEntry>,
    #[serde(default = "default_next_command_seq")]
    pub(super) next_command_seq: u64,
    #[serde(default)]
    pub(super) command_log: Vec<RecordedCommand>,
    #[serde(skip)]
    pub(super) nav: NavigationGrid,
    #[serde(skip)]
    pub(super) path_ws: ScratchSearchWorkspace,
}

impl World {
    pub fn new(scenario: ScenarioDef) -> Result<Self, ScenarioError> {
        scenario.validate()?;
        let initial_tasks = scenario.initial_tasks;

        let mut workers = Vec::with_capacity(1 + scenario.extra_workers.len());
        workers.push(WorkerState {
            id: scenario.worker.id,
            name: scenario.worker.name,
            pos: scenario.worker.pos,
            pather: PawnPather::idle(),
            cur_job: None,
            cur_driver: None,
            carried_sample: None,
            carried_reagent: 0,
        });
        for extra in scenario.extra_workers {
            workers.push(WorkerState {
                id: extra.id,
                name: extra.name,
                pos: extra.pos,
                pather: PawnPather::idle(),
                cur_job: None,
                cur_driver: None,
                carried_sample: None,
                carried_reagent: 0,
            });
        }

        let mut stations = Vec::with_capacity(1 + scenario.extra_stations.len());
        stations.push(StationState {
            id: scenario.station.id,
            name: scenario.station.name,
            footprint_pos: scenario.station.footprint_pos,
            interaction_pos: scenario.station.interaction_pos,
            default_check_duration_ticks: scenario.station.default_check_duration_ticks,
            default_auto_setup_ticks: scenario.station.default_auto_setup_ticks,
            default_auto_run_ticks: scenario.station.default_auto_run_ticks,
            autonomous_process: None,
            output_sample: None,
        });
        for extra_st in scenario.extra_stations {
            stations.push(StationState {
                id: extra_st.id,
                name: extra_st.name,
                footprint_pos: extra_st.footprint_pos,
                interaction_pos: extra_st.interaction_pos,
                default_check_duration_ticks: extra_st.default_check_duration_ticks,
                default_auto_setup_ticks: extra_st.default_auto_setup_ticks,
                default_auto_run_ticks: extra_st.default_auto_run_ticks,
                autonomous_process: None,
                output_sample: None,
            });
        }

        let storage_slots: Vec<StorageSlotState> = scenario
            .storage_slots
            .into_iter()
            .map(|s| StorageSlotState {
                id: s.id,
                name: s.name,
                pos: s.pos,
                interaction_pos: s.interaction_pos,
                reserved_for_sample: None,
            })
            .collect();

        let samples: Vec<SampleState> = scenario
            .samples
            .into_iter()
            .map(|smp| SampleState {
                id: smp.id,
                name: smp.name,
                home_slot: smp.home_slot,
                location: SampleLocation::StorageSlot {
                    slot_id: smp.home_slot,
                },
                owner_task: None,
                completed_stations: Vec::new(),
            })
            .collect();

        let reagent = scenario.reagent.as_ref().map(ReagentLedger::from_def);

        let mut world = Self {
            scenario_id: scenario.id,
            scenario_title: scenario.title,
            room: scenario.room,
            obstacles: scenario.obstacles,
            clock: TickManager::new(),
            ids: UniqueIdsManager::default(),
            workers,
            stations,
            storage_slots,
            samples,
            reagent,
            reservations: ReservationManager::default(),
            tasks: Vec::new(),
            wait_queue: Vec::new(),
            completions: Vec::new(),
            cancellations: Vec::new(),
            logs: vec![SimLogEntry {
                tick: SimTick(0),
                kind: "init".to_owned(),
                message: "世界初始化完成（准备接受实验指令）".to_owned(),
            }],
            next_command_seq: 1,
            command_log: Vec::new(),
            nav: NavigationGrid::default(),
            path_ws: ScratchSearchWorkspace::default(),
        };
        world.rebuild_nav_grid();

        for t in initial_tasks {
            let task_id = world.ids.alloc_task_id();
            let st_idx = world
                .station_idx(t.station_id)
                .expect("validated initial task station");
            let kind = if let Some(sample_id) = t.sample_id {
                let load = t
                    .duration_ticks
                    .unwrap_or(world.stations[st_idx].default_auto_setup_ticks);
                let auto = t
                    .auto_ticks
                    .unwrap_or(world.stations[st_idx].default_auto_run_ticks);
                let unload = t.unload_ticks.unwrap_or(1);
                TaskKind::SampleProcess {
                    sample_id,
                    load_ticks: load,
                    auto_ticks: auto,
                    unload_ticks: unload,
                    reagent_cost: t.reagent_cost,
                    source_station: None,
                    followup: t.followup,
                }
            } else if t.autonomous {
                let setup = t
                    .duration_ticks
                    .unwrap_or(world.stations[st_idx].default_auto_setup_ticks);
                let auto = t
                    .auto_ticks
                    .unwrap_or(world.stations[st_idx].default_auto_run_ticks);
                TaskKind::AutonomousSelfCheck {
                    setup_ticks: setup,
                    auto_ticks: auto,
                }
            } else {
                let duration = t
                    .duration_ticks
                    .unwrap_or(world.stations[st_idx].default_check_duration_ticks);
                TaskKind::ManualCheck {
                    duration_ticks: duration,
                }
            };
            world.tasks.push(TaskRecord {
                id: task_id,
                station_id: t.station_id,
                kind,
                assigned_worker: t.assigned_worker,
                auto_claim: true,
                status: TaskStatus::Pending,
                created_tick: SimTick(0),
                cancel_requested: false,
                parent_task_id: None,
            });
        }
        world.arbitrate_work(SimTick(0));
        Ok(world)
    }

    #[must_use]
    pub fn now_tick(&self) -> SimTick {
        self.clock.ticks_game
    }

    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.clock.paused
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.clock.set_paused(paused);
    }

    /// Presentation-only sub-tick interpolation factor `[0.0, 1.0)` (`0.0` while paused).
    #[must_use]
    pub fn subtick_progress(&self) -> f32 {
        self.clock.subtick_progress()
    }

    pub(in crate::world) fn worker_idx(&self, worker_id: WorkerId) -> Option<usize> {
        self.workers.iter().position(|w| w.id == worker_id)
    }

    pub(in crate::world) fn station_idx(&self, station_id: StationId) -> Option<usize> {
        self.stations.iter().position(|s| s.id == station_id)
    }

    pub(in crate::world) fn sample_idx(&self, sample_id: SampleId) -> Option<usize> {
        self.samples.iter().position(|s| s.id == sample_id)
    }

    pub(in crate::world) fn slot_idx(&self, slot_id: StorageSlotId) -> Option<usize> {
        self.storage_slots.iter().position(|s| s.id == slot_id)
    }

    pub(in crate::world) fn station_is_busy(&self, station_id: StationId) -> bool {
        self.reservations.is_reserved(station_id)
            || self.station_idx(station_id).is_some_and(|i| {
                let st = &self.stations[i];
                st.autonomous_process.is_some() || st.output_sample.is_some()
            })
    }

    pub(in crate::world) fn rebuild_nav_grid(&mut self) {
        let blocked = self.blocked_cells();
        self.nav = NavigationGrid::from_blocked(self.room, &blocked);
    }

    pub(in crate::world) fn blocked_cells(&self) -> Vec<GridPos> {
        let mut blocked = Vec::with_capacity(
            self.obstacles.len()
                + self.stations.len()
                + self.storage_slots.len()
                + usize::from(self.reagent.is_some()),
        );
        blocked.extend_from_slice(&self.obstacles);
        for st in &self.stations {
            blocked.push(st.footprint_pos);
        }
        for slot in &self.storage_slots {
            if slot.pos != slot.interaction_pos {
                blocked.push(slot.pos);
            }
        }
        if let Some(reag) = &self.reagent
            && reag.stock_pos != reag.interaction_pos
        {
            blocked.push(reag.stock_pos);
        }
        blocked
    }

    pub(in crate::world) fn sample_pickup_pos(
        &self,
        sample_id: SampleId,
    ) -> Option<(GridPos, Option<StationId>)> {
        let smp = self.samples.get(self.sample_idx(sample_id)?)?;
        match smp.location {
            SampleLocation::StorageSlot { slot_id } => self
                .slot_idx(slot_id)
                .map(|i| (self.storage_slots[i].interaction_pos, None)),
            SampleLocation::StationOutput { station_id } => self
                .station_idx(station_id)
                .map(|i| (self.stations[i].interaction_pos, Some(station_id))),
            SampleLocation::CarriedBy { .. } | SampleLocation::InsideStation { .. } => None,
        }
    }

    pub fn step_tick(&mut self) -> SimTick {
        let now = self.clock.increment_tick();
        let mut state_freed = self.tick_autonomous_stations(now);

        for w_idx in 0..self.workers.len() {
            let arrived = {
                let w = &mut self.workers[w_idx];
                w.pather.pather_tick(&mut w.pos)
            };
            if arrived {
                let pos = self.workers[w_idx].pos;
                let w_name = self.workers[w_idx].name.clone();
                if let Some(st_id) = self.workers[w_idx]
                    .cur_job
                    .as_ref()
                    .map(|j| j.target_station)
                    && let Some(st_idx) = self.station_idx(st_id)
                    && pos == self.stations[st_idx].interaction_pos
                {
                    let st_name = self.stations[st_idx].name.clone();
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "job_arrive".to_owned(),
                        message: format!(
                            "{w_name} 已到达 {st_name} 操作位 ({},{})，开始操作",
                            pos.x, pos.y
                        ),
                    });
                }
                let arrival_cond = self.workers[w_idx]
                    .cur_driver
                    .as_mut()
                    .and_then(|d| d.notify_pather_arrived(now));
                if let Some(cond) = arrival_cond {
                    self.cleanup_current_job(w_idx, cond, now);
                    state_freed = true;
                    continue;
                }
                if let Some(cond) = self.settle_instant_and_zero_walk_toils(w_idx, now) {
                    self.cleanup_current_job(w_idx, cond, now);
                    state_freed = true;
                }
                continue;
            }

            let driver_out = self.workers[w_idx]
                .cur_driver
                .as_mut()
                .and_then(|d| d.driver_tick(now));
            if let Some((maybe_action, end_condition)) = driver_out {
                if let Some(act) = maybe_action
                    && self.execute_toil_action(w_idx, act, now)
                {
                    state_freed = true;
                }
                if let Some(cond) = end_condition {
                    self.cleanup_current_job(w_idx, cond, now);
                    state_freed = true;
                } else if maybe_action.is_some()
                    && let Some(cond) = self.settle_instant_and_zero_walk_toils(w_idx, now)
                {
                    self.cleanup_current_job(w_idx, cond, now);
                    state_freed = true;
                }
            }
        }

        if state_freed {
            self.arbitrate_work(now);
        }
        debug_assert_eq!(self.validate_invariants(), Ok(()));
        now
    }

    /// Advances simulation monotonically to `target` ticks.
    pub fn advance_to(&mut self, target: SimTick) -> Result<u64, SimError> {
        let current = self.clock.ticks_game;
        if target < current {
            return Err(SimError::BackwardAdvance { current, target });
        }
        let delta = target.0 - current.0;
        for _ in 0..delta {
            self.step_tick();
        }
        Ok(delta)
    }

    /// Advances wall-clock frame delta when unpaused; does nothing while paused.
    pub fn advance_real_time(&mut self, dt_secs: f64, speed_multiplier: u32) -> u64 {
        let ticks = self.clock.consume_real_time(dt_secs, speed_multiplier);
        for _ in 0..ticks {
            self.step_tick();
        }
        ticks
    }
}
