pub(super) mod assign;
mod cancel;
pub mod command;
mod end_gates;
mod enqueue;
mod enqueue_graph;
mod invariants;
mod jobs;
mod persistence;
mod stations;
mod toil_exec;
pub mod view;

pub use command::{Command, CommandOutcome, RejectReason, SimError};
pub use view::{StationView, WorkerView, WorldView};

use crate::ids::{
    JobId, ReagentId, SampleId, StationId, StorageSlotId, TaskId, UniqueIdsManager, WorkerId,
};
use crate::job::{JobCondition, PawnPather};
use crate::material::{Inventory, ReagentLedger, SampleLocation, SampleState, StorageSlotState};
use crate::record::{CancellationRecord, CompletionRecord, EventLog};
use crate::reservation::{ReservationManager, WaitQueue};
use crate::scenario::{GridPos, RoomRect, ScenarioDef, ScenarioError};
use crate::snapshot::RecordedCommand;
use crate::spatial::{NavigationGrid, SearchWorkspace};
use crate::station::StationState;
use crate::task::precedence::{GateOutcome, eval_end_gates, eval_start_gates};
use crate::task::{
    PrecedenceKind, TaskGraph, TaskNode, TaskStatus, build_from_task_graph_def, lower_initial_task,
};
use crate::time::{SimTick, TickManager};
use crate::worker::WorkerState;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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

/// Active timer for an unattended (`worker_count == 0`) unbound atomic task (`S11.1+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnattendedUnboundRun {
    pub task_id: TaskId,
    pub started_tick: SimTick,
    pub ticks_remaining: u64,
    pub total_ticks: u64,
}

/// Single authoritative S1–S11.1 simulation world.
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
    pub(super) reagents: BTreeMap<ReagentId, ReagentLedger>,
    pub(super) reservations: ReservationManager,
    pub(super) tasks: TaskGraph,
    pub(super) wait_queue: WaitQueue,
    #[serde(default)]
    pub(super) unattended_unbound: Vec<UnattendedUnboundRun>,
    pub(super) completions: Vec<CompletionRecord>,
    pub(super) cancellations: Vec<CancellationRecord>,
    pub(super) logs: EventLog,
    #[serde(default = "default_next_command_seq")]
    pub(super) next_command_seq: u64,
    #[serde(default)]
    pub(super) command_log: Vec<RecordedCommand>,
    #[serde(skip)]
    pub(super) nav: NavigationGrid,
    #[serde(skip)]
    pub(super) path_ws: ScratchSearchWorkspace,
}

fn build_workers(
    primary: crate::scenario::WorkerDef,
    extra: Vec<crate::scenario::WorkerDef>,
) -> Vec<WorkerState> {
    std::iter::once(primary)
        .chain(extra)
        .map(|w| WorkerState {
            id: w.id,
            name: w.name,
            pos: w.pos,
            skills: w.skills,
            pather: PawnPather::idle(),
            cur_job: None,
            cur_driver: None,
            carried_reagents: BTreeMap::new(),
        })
        .collect()
}

fn build_stations(
    primary: crate::scenario::StationDef,
    extra: Vec<crate::scenario::StationDef>,
) -> Vec<StationState> {
    std::iter::once(primary)
        .chain(extra)
        .map(|st| StationState {
            id: st.id,
            name: st.name,
            footprint_pos: st.footprint_pos,
            interaction_pos: st.interaction_pos,
            default_check_duration_ticks: st.default_check_duration_ticks,
            default_auto_setup_ticks: st.default_auto_setup_ticks,
            default_auto_run_ticks: st.default_auto_run_ticks,
            autonomous_process: None,
        })
        .collect()
}

fn build_reagents(scenario: &ScenarioDef) -> BTreeMap<ReagentId, ReagentLedger> {
    let mut map = BTreeMap::new();
    if let Some(def) = &scenario.reagent {
        map.insert(ReagentId(1), ReagentLedger::from_def(def));
    }
    for typed in &scenario.reagents {
        map.insert(typed.id, ReagentLedger::from_typed_def(typed));
    }
    map
}

impl World {
    pub fn new(scenario: ScenarioDef) -> Result<Self, ScenarioError> {
        scenario.validate()?;
        let initial_tasks = scenario.initial_tasks.clone();
        let task_graph_def = scenario.task_graph.clone();

        let workers = build_workers(scenario.worker.clone(), scenario.extra_workers.clone());
        let stations = build_stations(scenario.station.clone(), scenario.extra_stations.clone());
        let storage_slots = scenario
            .storage_slots
            .iter()
            .cloned()
            .map(|s| StorageSlotState {
                id: s.id,
                name: s.name,
                pos: s.pos,
                interaction_pos: s.interaction_pos,
                reserved_for_sample: None,
            })
            .collect();
        let samples = scenario
            .samples
            .iter()
            .cloned()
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
        let reagents = build_reagents(&scenario);

        let (mut tasks, next_tid) = if let Some(graph_def) = task_graph_def {
            build_from_task_graph_def(graph_def).map_err(|err| ScenarioError::InvalidTaskGraph {
                reason: err.to_string(),
            })?
        } else {
            (TaskGraph::default(), 1)
        };
        let mut ids = UniqueIdsManager {
            next_task_id: next_tid,
            ..UniqueIdsManager::default()
        };
        for t in initial_tasks {
            let task_id = ids.alloc_task_id();
            let st_idx = stations
                .iter()
                .position(|s| s.id == t.station_id)
                .expect("validated initial task station");
            tasks.push_node(lower_initial_task(task_id, t, &stations[st_idx]));
        }

        let mut world = Self {
            scenario_id: scenario.id,
            scenario_title: scenario.title,
            room: scenario.room,
            obstacles: scenario.obstacles,
            clock: TickManager::new(),
            ids,
            workers,
            stations,
            storage_slots,
            samples,
            reagents,
            reservations: ReservationManager::default(),
            tasks,
            wait_queue: WaitQueue::default(),
            unattended_unbound: Vec::new(),
            completions: Vec::new(),
            cancellations: Vec::new(),
            logs: EventLog::with_init(SimTick(0), "init", "世界初始化完成（准备接受实验指令）"),
            next_command_seq: 1,
            command_log: Vec::new(),
            nav: NavigationGrid::default(),
            path_ws: ScratchSearchWorkspace::default(),
        };
        world.rebuild_nav_grid();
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
            || Inventory::output_sample_of(&self.samples, station_id).is_some()
            || self
                .station_idx(station_id)
                .is_some_and(|i| self.stations[i].autonomous_process.is_some())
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
                + self.reagents.len(),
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
        for reag in self.reagents.values() {
            if reag.stock_pos != reag.interaction_pos {
                blocked.push(reag.stock_pos);
            }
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
        self.accrue_step_tick_costs();

        let mut state_freed = self.tick_unattended_unbound(now);
        state_freed |= self.tick_autonomous_stations(now);
        for w_idx in 0..self.workers.len() {
            if self.step_worker_tick(w_idx, now) {
                state_freed = true;
            }
        }
        if self.settle_holding_end_gates(now) {
            state_freed = true;
        }
        if state_freed || self.any_time_gated_task_ready(now) {
            self.arbitrate_work(now);
            if self.settle_holding_end_gates(now) {
                self.arbitrate_work(now);
            }
        } else {
            self.sweep_expired_pending_tasks(now);
        }
        debug_assert_eq!(self.validate_invariants(), Ok(()));
        now
    }

    fn tick_unattended_unbound(&mut self, now: SimTick) -> bool {
        let mut progressed = false;
        let mut finished = Vec::new();
        for (i, run) in self.unattended_unbound.iter_mut().enumerate() {
            if now <= run.started_tick {
                continue;
            }
            run.ticks_remaining = run.ticks_remaining.saturating_sub(1);
            if run.ticks_remaining == 0 {
                finished.push(i);
            }
        }
        for i in finished.into_iter().rev() {
            let run = self.unattended_unbound.remove(i);
            let Some(t_idx) = self.tasks.index_of(run.task_id) else {
                continue;
            };
            match eval_end_gates(&self.tasks, run.task_id, now) {
                GateOutcome::Open { soft_penalty_milli } => {
                    self.commit_task_produces(Some(run.task_id), now);
                    self.tasks.mark_completed(
                        t_idx,
                        WorkerId(0),
                        JobId(0),
                        soft_penalty_milli,
                        now,
                    );
                    self.completions.push(CompletionRecord {
                        job_id: JobId(0),
                        task_id: Some(run.task_id),
                        worker_id: WorkerId(0),
                        station_id: None,
                        start_tick: run.started_tick,
                        completed_tick: now,
                        walk_ticks: 0,
                        duration_ticks: run.total_ticks,
                        auto_ticks: run.total_ticks,
                    });
                    progressed = true;
                }
                GateOutcome::Wait(_) => {
                    self.unattended_unbound.push(run);
                    self.tasks
                        .mark_holding_end_gate(t_idx, None, None, None, now);
                }
                GateOutcome::HardExpired { predecessor, kind } => {
                    self.tasks.mark_expired(t_idx, predecessor, kind, now);
                    progressed = true;
                }
            }
        }
        progressed
    }

    fn step_worker_tick(&mut self, w_idx: usize, now: SimTick) -> bool {
        let arrived = {
            let w = &mut self.workers[w_idx];
            w.pather.pather_tick(&mut w.pos)
        };
        if arrived {
            self.log_station_arrival(w_idx, now);
            let arrival_cond = self.workers[w_idx]
                .cur_driver
                .as_mut()
                .and_then(|d| d.notify_pather_arrived(now));
            if let Some(cond) = arrival_cond {
                return self.finish_or_hold_worker_job(w_idx, cond, now);
            }
            if let Some(cond) = self.settle_instant_and_zero_walk_toils(w_idx, now) {
                return self.finish_or_hold_worker_job(w_idx, cond, now);
            }
            return false;
        }

        let driver_out = self.workers[w_idx]
            .cur_driver
            .as_mut()
            .and_then(|d| d.driver_tick(now));
        let mut freed = false;
        if let Some((maybe_action, end_condition)) = driver_out {
            if let Some(act) = maybe_action
                && self.execute_toil_action(w_idx, act, now)
            {
                freed = true;
            }
            if let Some(cond) = end_condition {
                freed |= self.finish_or_hold_worker_job(w_idx, cond, now);
            } else if maybe_action.is_some()
                && let Some(cond) = self.settle_instant_and_zero_walk_toils(w_idx, now)
            {
                freed |= self.finish_or_hold_worker_job(w_idx, cond, now);
            }
        }
        freed
    }

    fn finish_or_hold_worker_job(
        &mut self,
        w_idx: usize,
        cond: JobCondition,
        now: SimTick,
    ) -> bool {
        if cond == JobCondition::Succeeded {
            if let Some(penalty) = self.try_complete_worker_job(w_idx, now) {
                self.cleanup_current_job_with_penalty(w_idx, JobCondition::Succeeded, penalty, now);
                return true;
            }
            return false;
        }
        self.cleanup_current_job(w_idx, cond, now);
        true
    }

    fn log_station_arrival(&mut self, w_idx: usize, now: SimTick) {
        let pos = self.workers[w_idx].pos;
        let w_name = self.workers[w_idx].name.clone();
        if let Some(st_id) = self.workers[w_idx]
            .cur_job
            .as_ref()
            .and_then(|j| j.target_station)
            && let Some(st_idx) = self.station_idx(st_id)
            && pos == self.stations[st_idx].interaction_pos
        {
            let st_name = self.stations[st_idx].name.clone();
            self.logs.record(
                now,
                "job_arrive",
                format!(
                    "{w_name} 已到达 {st_name} 操作位 ({},{})，开始操作",
                    pos.x, pos.y
                ),
            );
        }
    }

    fn any_time_gated_task_ready(&self, now: SimTick) -> bool {
        self.tasks.iter_nodes().any(|node| match node {
            TaskNode::Atomic {
                id,
                spec,
                auto_claim: true,
                status: TaskStatus::Pending,
                ..
            } => {
                (spec.time.release_tick == now
                    || self.tasks.iter_edges().any(|e| {
                        e.to == *id
                            && matches!(
                                e.kind,
                                PrecedenceKind::EndToStart | PrecedenceKind::StartToStart
                            )
                    }))
                    && now >= spec.time.release_tick
                    && matches!(
                        eval_start_gates(&self.tasks, *id, now),
                        GateOutcome::Open { .. }
                    )
            }
            _ => false,
        })
    }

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

    pub fn advance_real_time(&mut self, dt_secs: f64, speed_multiplier: u32) -> u64 {
        let ticks = self.clock.consume_real_time(dt_secs, speed_multiplier);
        for _ in 0..ticks {
            self.step_tick();
        }
        ticks
    }
}
