mod actions;
mod airlocks;
pub use airlocks::{AirlockPassage, AirlockView};
pub(super) mod assign;
mod batch_exec;
mod batch_tick;
mod cancel;
pub mod command;
mod coop;
mod coop_shift;
mod recovery;
pub use coop::{CoopExecutionSession, CoopMember, CoopRole};
pub use recovery::HoldingForRecovery;
mod end_gates;
mod enqueue;
mod enqueue_graph;
mod env_exec;
mod ergo_exec;
mod invariants;
mod jobs;
mod mind_exec;
mod persistence;
mod runner;
mod sop_thermal_exec;
mod stations;
mod workflow;
pub use workflow::{ExecutionRef, PhysicalProjection};
mod toil_exec;
pub mod view;

pub use actions::{ActionBlock, ActionCategory, ActionCheck, ActionPhase, PhysicalAction};
pub use command::{Command, CommandOutcome, RejectReason, SimError};
pub use view::{StationReservationView, StationView, WorkerView, WorldView};

use crate::environment::{EnvironmentState, build_environment};
use crate::ids::{
    ReagentId, SampleId, StationId, StorageSlotId, TaskId, UniqueIdsManager, WorkerId,
};
use crate::job::{DispatchPolicy, JobCondition, PawnPather};
use crate::material::{Inventory, ReagentLedger, SampleLocation, SampleState, StorageSlotState};
use crate::record::{CancellationRecord, CompletionRecord, EventLog};
use crate::reservation::{ReservationManager, WaitQueue};
use crate::scenario::{GridPos, RoomRect, ScenarioDef, ScenarioError};
use crate::snapshot::RecordedCommand;
use crate::spatial::{NavigationGrid, SearchWorkspace};
use crate::station::StationState;
use crate::task::{BatchOrderRecord, SopDef, TaskGraph, lower_initial_task};
use crate::time::{SimTick, TickManager};
use crate::worker::WorkerState;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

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
    pub work_pos: Option<GridPos>,
    pub environment_impact: crate::EnvironmentImpact,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    coop_sessions: Vec<CoopExecutionSession>,
    pub(super) tasks: TaskGraph,
    pub(super) wait_queue: WaitQueue,
    #[serde(default)]
    pub(super) unattended_unbound: Vec<UnattendedUnboundRun>,
    pub(super) completions: Vec<CompletionRecord>,
    pub(super) cancellations: Vec<CancellationRecord>,
    pub(super) logs: EventLog,
    physical_events: crate::record::PhysicalEventLog,
    workflow: workflow::WorkflowAdapter,
    #[serde(default)]
    pub(super) dispatch_policy: DispatchPolicy,
    #[serde(default = "default_next_command_seq")]
    pub(super) next_command_seq: u64,
    #[serde(default)]
    pub(super) command_log: Vec<RecordedCommand>,
    #[serde(default, skip_serializing_if = "EnvironmentState::is_empty")]
    pub(super) environment: EnvironmentState,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) sops: Vec<SopDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) batch_orders: Vec<BatchOrderRecord>,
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
            training: w.training,
            load_experience_ticks: 0,
            id: w.id,
            name: w.name,
            role: w.role,
            pos: w.pos,
            skills: w.skills,
            tray_capacity: w.tray_capacity.max(1),
            shift: w.shift,
            ergonomics: w.ergonomics,
            gown: crate::catalog::CleanroomGown::LabCoat,
            gown_transition: None,
            fatigue_permille: 0,
            recovering_fatigue: false,
            supervising: Vec::new(),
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
            archetype: st.archetype,
            footprint_pos: st.footprint_pos,
            footprint_size: st.footprint_size,
            interaction_pos: st.interaction_pos,
            extra_interaction_pos: st.extra_interaction_pos,
            default_check_duration_ticks: st.default_check_duration_ticks,
            default_auto_setup_ticks: st.default_auto_setup_ticks,
            default_auto_run_ticks: st.default_auto_run_ticks,
            batch_spec: st.batch_spec,
            physical_mode: st.physical_mode,
            equipment: st.equipment,
            supply_interrupted: false,
            required_skills: st.required_skills.unwrap_or(crate::SkillMask::NONE),
            autonomous_process: None,
            active_batch: None,
            machine_state: crate::task::MachineState::CleanReady,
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
        let workers = build_workers(scenario.worker.clone(), scenario.extra_workers.clone());
        let stations = build_stations(scenario.station.clone(), scenario.extra_stations.clone());
        let storage_slots = scenario
            .storage_slots
            .iter()
            .cloned()
            .map(|s| StorageSlotState {
                transfer_ticks: s.transfer_ticks,
                id: s.id,
                name: s.name,
                pos: s.pos,
                interaction_pos: s.interaction_pos,
                reserved_for_sample: None,
                storage_condition: s.storage_condition,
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
                task_ref: None,
                claim: None,
                completed_stations: Vec::new(),
                container: smp.container,
                storage_condition: smp.storage_condition,
                max_ambient_exposure_ticks: smp.max_ambient_exposure_ticks,
                ambient_exposure_ticks: 0,
                thermally_compromised: false,
            })
            .collect();
        let reagents = build_reagents(&scenario);

        let (mut tasks, next_tid, batch_orders) =
            sop_thermal_exec::assemble_initial_graph_and_orders(&scenario, &stations)?;
        let sops = scenario.sops;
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

        let environment = build_environment(
            scenario.room,
            &scenario.obstacles,
            &scenario.doors,
            &scenario.room_zones,
        )
        .map_err(|err| ScenarioError::InvalidTaskGraph {
            reason: format!("environment topology error: {err:?}"),
        })?;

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
            coop_sessions: Vec::new(),
            tasks,
            wait_queue: WaitQueue::default(),
            unattended_unbound: Vec::new(),
            completions: Vec::new(),
            cancellations: Vec::new(),
            physical_events: Default::default(),
            workflow: Default::default(),
            logs: EventLog::with_init(SimTick(0), "init", "世界初始化完成（准备接受实验指令）"),
            dispatch_policy: scenario.dispatch_policy,
            next_command_seq: 1,
            command_log: Vec::new(),
            environment,
            sops,
            batch_orders,
            nav: NavigationGrid::default(),
            path_ws: ScratchSearchWorkspace::default(),
        };
        world.rebuild_nav_grid();
        world.init_workers_ergonomics();
        world.arbitrate_work(SimTick(0));
        world.refresh_airlocks();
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

    /// Queries the same connected components used by the live pathfinder.
    #[must_use]
    pub fn can_reach(&self, start: GridPos, goal: GridPos) -> bool {
        self.nav.can_reach(start, goal)
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.clock.set_paused(paused);
    }

    #[must_use]
    pub fn subtick_progress(&self) -> f32 {
        self.clock.subtick_progress()
    }

    #[must_use]
    pub fn dispatch_policy(&self) -> &DispatchPolicy {
        &self.dispatch_policy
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
            || !Inventory::output_samples_of(&self.samples, station_id).is_empty()
            || self.station_idx(station_id).is_some_and(|i| {
                self.stations[i].autonomous_process.is_some()
                    || self.stations[i].active_batch.is_some()
            })
    }

    pub(in crate::world) fn rebuild_nav_grid(&mut self) {
        let blocked = self.blocked_cells();
        let door_costs = self.environment.door_costs();
        self.nav = NavigationGrid::from_blocked_and_costs(self.room, &blocked, &door_costs);
    }

    pub(in crate::world) fn blocked_cells(&self) -> Vec<GridPos> {
        let station_cells: usize = self
            .stations
            .iter()
            .map(|st| usize::from(st.footprint_size.width) * usize::from(st.footprint_size.height))
            .sum();
        let mut blocked = Vec::with_capacity(
            self.obstacles.len() + station_cells + self.storage_slots.len() + self.reagents.len(),
        );
        blocked.extend_from_slice(&self.obstacles);
        for room in &self.environment.rooms {
            if room.kind == crate::RoomZoneKind::Unmapped {
                blocked.extend_from_slice(&room.cells);
            }
            for fixture in &room.furnishings {
                blocked.extend(fixture.cells());
            }
        }
        for st in &self.stations {
            blocked.extend(st.footprint_cells());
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
        let activity = self.sample_interval();
        let now = self.clock.increment_tick();
        self.accrue_step_tick_costs();
        self.step_thermal_exposure_tick(now);

        let mut state_freed = self.tick_unattended_unbound(now);
        state_freed |= self.tick_autonomous_stations(now);
        state_freed |= self.tick_batch_stations(now);
        for i in 0..self.workers.len() {
            state_freed |= self.stop_expired_authorization(i, now);
        }
        let frozen_coop_jobs = self.compute_frozen_coop_jobs(now);
        let blocked = self.airlock_blocked_workers();
        for w_idx in 0..self.workers.len() {
            if !blocked.contains(&self.workers[w_idx].id)
                && self.step_worker_tick(w_idx, now, &frozen_coop_jobs)
            {
                state_freed = true;
            }
        }
        self.step_environment_tick(&activity, now);
        state_freed |= self.step_worker_ergonomics_tick(&activity, now);
        if self.settle_holding_end_gates(now) {
            state_freed = true;
        }
        if self.suspend_off_shift_preemptible_tasks(now) {
            state_freed = true;
        }
        self.handoff_off_duty(now);
        let shift_entered = self.any_worker_entered_shift(now);
        if state_freed || shift_entered || self.any_time_gated_task_ready(now) {
            self.arbitrate_work(now);
            if self.settle_holding_end_gates(now) {
                self.arbitrate_work(now);
            }
        } else {
            self.sweep_expired_pending_tasks(now);
        }
        self.refresh_groups();
        self.refresh_airlocks();
        debug_assert_eq!(self.validate_invariants(), Ok(()));
        now
    }

    fn step_worker_tick(
        &mut self,
        w_idx: usize,
        now: SimTick,
        frozen_coop_jobs: &HashSet<crate::ids::JobId>,
    ) -> bool {
        if self.workers[w_idx]
            .cur_driver
            .as_ref()
            .is_some_and(|d| d.holding_for_recovery)
        {
            return self.resume_recovery(w_idx, now);
        }
        if self.stop_invalid_installation(w_idx, now) {
            return true;
        }
        let arrived = self.step_worker_pather_with_gowning(w_idx, now);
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
        if self.workers[w_idx]
            .cur_job
            .as_ref()
            .is_some_and(|j| frozen_coop_jobs.contains(&j.id))
        {
            return false;
        }

        let driver_out = self.workers[w_idx].tick_admitted_work(now);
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
        if self.finish_direct_group(w_idx, cond, now) {
            return true;
        }
        if let Some(coop_tid) = self.worker_active_coop_task(w_idx) {
            return self.handle_coop_worker_job_end(w_idx, coop_tid, cond, now);
        }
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
            && self.stations[st_idx].has_interaction_spot(pos)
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
        self.tasks.has_newly_ready_time_gated_task(now)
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
        self.advance_real_time_with(dt_secs, speed_multiplier, |_| {})
    }
}
