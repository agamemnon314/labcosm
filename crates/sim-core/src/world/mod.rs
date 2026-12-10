mod actions;
mod airlocks;
mod assembly;
mod facilities;
mod interlocks;
pub use airlocks::{AirlockPassage, AirlockView};
pub use facilities::RoomCapability;
pub use interlocks::{GatePhase, InterlockView};
pub(super) mod assign;
mod batch_exec;
mod batch_tick;
mod cancel;
pub mod command;
mod coop;
mod coop_shift;
mod physical_step;
mod recovery;
pub use coop::{CoopExecutionSession, CoopMember, CoopRole};
pub use recovery::HoldingForRecovery;
mod end_gates;
mod enqueue;
mod enqueue_graph;
mod env_exec;
mod ergo_exec;
mod intervention;
mod invariants;
mod jobs;
mod mind_exec;
mod persistence;
pub use persistence::{RecordedCommand, ReplayError, WorldSnapshot};
mod runner;
mod sop_thermal_exec;
mod stations;
mod workflow;
pub use workflow::ExecutionRef;
mod projection;
pub mod projection_types;
pub use projection::PhysicalProjection;
pub use projection_types::{
    ObservedBatchSummary, ObservedDoorView, ObservedReagentView, ObservedSampleView,
    ObservedSlotView, ObservedStationPanel, ObservedWorkerPresence, WorkerObservation,
};
mod toil_exec;
pub mod view;
pub mod view_types;

pub use actions::{
    ActionBlock, ActionCategory, ActionCheck, ActionDiagnostic, ActionPhase, PhysicalAction,
};
pub use command::{Command, CommandOutcome, RejectReason, SimError, WorldIntervention};
pub use view::WorldView;
pub use view_types::{
    ActiveBatchView, AutonomousProcess, BatchMemberView, ProcessRunView, SampleView,
    StationReservationView, StationView, WorkerView,
};

use crate::environment::{EnvironmentState, build_environment};
use crate::ids::{
    JobId, ReagentId, SampleId, StationId, StorageSlotId, TaskId, UniqueIdsManager, WorkerId,
};
use crate::job::{DispatchPolicy, JobCondition, PawnPather};
use crate::material::{Inventory, ReagentLedger, SampleLocation, SampleState, StorageSlotState};
use crate::record::{CancellationRecord, CompletionRecord, EventLog};
use crate::reservation::ReservationManager;
use crate::scenario::{GridPos, RoomRect, ScenarioDef, ScenarioError};
use crate::spatial::{NavigationGrid, SearchWorkspace};
use crate::station::StationState;
use crate::task::lower_initial_task;
use crate::time::{SimTick, TickManager};
use crate::worker::WorkerState;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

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
#[serde(deny_unknown_fields)]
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
    pub(super) completions: Vec<CompletionRecord>,
    pub(super) cancellations: Vec<CancellationRecord>,
    pub(super) logs: EventLog,
    physical_events: crate::record::PhysicalEventLog,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    workflow_runtime: Option<Box<workflow::WorkflowRuntime>>,
    #[serde(default = "default_next_command_seq")]
    pub(super) next_command_seq: u64,
    #[serde(default)]
    pub(super) command_log: Vec<RecordedCommand>,
    #[serde(default, skip_serializing_if = "EnvironmentState::is_empty")]
    pub(super) environment: EnvironmentState,
    #[serde(default, skip_serializing_if = "crate::InstitutionProfile::is_default")]
    pub(super) institution: crate::InstitutionProfile,
    #[serde(default, skip_serializing_if = "crate::SchedulePolicy::is_default")]
    pub(super) schedule_policy: crate::SchedulePolicy,
    #[serde(skip)]
    pub(super) nav: NavigationGrid,
    #[serde(skip)]
    pub(super) path_ws: ScratchSearchWorkspace,
}

impl World {
    #[must_use]
    pub const fn institution(&self) -> crate::InstitutionProfile {
        self.institution
    }

    #[must_use]
    pub const fn schedule_policy(&self) -> crate::SchedulePolicy {
        self.schedule_policy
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
        static FALLBACK: std::sync::LazyLock<DispatchPolicy> =
            std::sync::LazyLock::new(DispatchPolicy::default);
        self.mounted_policy().unwrap_or_else(|| &FALLBACK)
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

    /// Pure physical tick without mounting or touching any workflow runtime (`S20.5`).
    pub fn step_physical_tick(&mut self) -> SimTick {
        let mut blocked = self.airlock_blocked_workers();
        self.route_to_passing_bays(&mut blocked);
        let activity = self.sample_interval(&blocked, &[]);
        let now = self.clock.increment_tick();
        self.step_thermal_exposure_tick(now);
        self.step_room_reserves();
        let serviced = self.service_interval_owners();
        let _ = self.tick_autonomous_stations(now);
        let (_, batch_logs) = self.tick_batch_stations(now);
        self.record_batch_completion_logs(&batch_logs, now);
        self.finish_service_intervals(serviced, now);
        let empty = BTreeSet::new();
        for i in 0..self.workers.len() {
            if self.detect_expired_authorization(i, now).is_some()
                && !self.finish_direct_group(i, JobCondition::InterruptForced, now, &empty)
            {
                self.cleanup_current_job(i, JobCondition::InterruptForced, now);
            }
        }
        let frozen_coop_jobs = self.compute_frozen_coop_jobs(now, &empty);
        let mut out = physical_step::PhysicalStepOutcome::default();
        for w_idx in 0..self.workers.len() {
            if blocked.contains(&self.workers[w_idx].id) {
                continue;
            }
            let _ = self.step_worker_tick(
                w_idx,
                now,
                &frozen_coop_jobs,
                &empty,
                &empty,
                false,
                &mut out,
            );
        }
        self.step_environment_tick(&activity, now);
        let _ = self.step_worker_ergonomics_tick(&activity, now);
        self.handoff_off_duty(now);
        self.refresh_groups(&empty);
        self.refresh_airlocks();
        debug_assert_eq!(self.validate_invariants(), Ok(()));
        now
    }

    pub fn step_tick(&mut self) -> SimTick {
        if !self.has_workflow() {
            return self.step_physical_tick();
        }
        let pre = self.step_workflow_pre_tick();
        let mut blocked = self.airlock_blocked_workers();
        self.route_to_passing_bays(&mut blocked);
        let activity = self.sample_interval(&blocked, &pre.extra_shedding);
        let now = self.clock.increment_tick();
        self.accrue_step_tick_costs();
        self.step_thermal_exposure_tick(now);
        self.step_room_reserves();

        let mut state_freed = self.tick_unattended_unbound(now);
        let serviced = self.service_interval_owners();
        state_freed |= self.tick_autonomous_stations(now);
        let (batch_freed, batch_logs) = self.tick_batch_stations(now);
        state_freed |= batch_freed;
        self.finish_service_intervals(serviced, now);
        let mut out = physical_step::PhysicalStepOutcome::default();
        self.sync_workflow_events(&out, now);
        self.record_batch_completion_logs(&batch_logs, now);
        for i in 0..self.workers.len() {
            if let Some(jid) = self.detect_expired_authorization(i, now) {
                self.interrupt_workflow_job(i, jid, now);
                state_freed = true;
            }
        }
        let (paused_jobs, managed_jobs) = self.workflow_tick_sets();
        let frozen_coop_jobs = self.compute_frozen_coop_jobs(now, &managed_jobs);
        for w_idx in 0..self.workers.len() {
            if blocked.contains(&self.workers[w_idx].id) {
                continue;
            }
            let before = self.workers[w_idx].pos;
            state_freed |= self.step_worker_tick(
                w_idx,
                now,
                &frozen_coop_jobs,
                &paused_jobs,
                &managed_jobs,
                true,
                &mut out,
            );
            state_freed |= self.apply_worker_physical_outcome(&mut out, now);
            let after = self.workers[w_idx].pos;
            state_freed |= before != after
                && self.in_airlock(before)
                && self.preemptible_job(w_idx, now).is_some();
        }
        self.step_environment_tick(&activity, now);
        let (ergo_changed, started_rest) = self.step_worker_ergonomics_tick(&activity, now);
        state_freed |= ergo_changed;
        out.started_rest = started_rest;
        self.step_workflow_post_tick(now, state_freed, out);
        let (paused_after, _) = self.workflow_tick_sets();
        self.refresh_groups(&paused_after);
        self.refresh_airlocks();
        debug_assert_eq!(self.validate_invariants(), Ok(()));
        now
    }

    #[allow(clippy::too_many_arguments)]
    fn step_worker_tick(
        &mut self,
        w_idx: usize,
        now: SimTick,
        frozen_coop_jobs: &HashSet<JobId>,
        paused_jobs: &BTreeSet<JobId>,
        managed_jobs: &BTreeSet<JobId>,
        defer_job_end: bool,
        out: &mut physical_step::PhysicalStepOutcome,
    ) -> bool {
        if self.workers[w_idx]
            .cur_driver
            .as_ref()
            .is_some_and(|d| d.holding_for_recovery)
        {
            return self.resume_recovery(w_idx, now, out, defer_job_end);
        }
        let cur_paused = self.workers[w_idx]
            .cur_job
            .as_ref()
            .is_some_and(|j| paused_jobs.contains(&j.id));
        if let Some(jid) = self.detect_invalid_installation(w_idx, now, cur_paused) {
            if defer_job_end && managed_jobs.contains(&jid) {
                out.interrupted_jobs.push((w_idx, jid));
            } else {
                self.cleanup_current_job(w_idx, JobCondition::InterruptForced, now);
            }
            return true;
        }
        let arrived = self.step_worker_pather_with_gowning(w_idx, now);
        if arrived {
            return self.step_worker_arrival(w_idx, now, managed_jobs, defer_job_end, out);
        }
        let Some(cur_jid) = self.workers[w_idx].cur_job.as_ref().map(|j| j.id) else {
            return false;
        };
        if frozen_coop_jobs.contains(&cur_jid) || paused_jobs.contains(&cur_jid) {
            return false;
        }

        let joint = self
            .coop_sessions
            .iter()
            .any(|s| s.members.iter().any(|m| m.worker == self.workers[w_idx].id));
        if defer_job_end {
            self.restore_work_credit(w_idx, now);
        }
        let driver_out = self.workers[w_idx].tick_admitted_work(now, joint);
        let mut freed = false;
        if let Some((maybe_action, end_condition)) = driver_out {
            if let Some(act) = maybe_action
                && self.execute_toil_action(w_idx, act, now, out)
            {
                freed = true;
            }
            if let Some(cond) = end_condition {
                freed |= self.complete_worker_step_job(
                    w_idx,
                    cond,
                    now,
                    managed_jobs,
                    defer_job_end,
                    out,
                );
            } else if maybe_action.is_some()
                && let Some(cond) = self.settle_instant_and_zero_walk_toils_with(w_idx, now, out)
            {
                freed |= self.complete_worker_step_job(
                    w_idx,
                    cond,
                    now,
                    managed_jobs,
                    defer_job_end,
                    out,
                );
            }
        }
        freed
    }

    fn step_worker_arrival(
        &mut self,
        w_idx: usize,
        now: SimTick,
        managed_jobs: &BTreeSet<JobId>,
        defer_job_end: bool,
        out: &mut physical_step::PhysicalStepOutcome,
    ) -> bool {
        if self.workers[w_idx].cur_job.is_none() {
            self.hold_blocked_direct_return(w_idx);
            return true;
        }
        self.log_station_arrival(w_idx, now);
        let arrival_cond = self.workers[w_idx]
            .cur_driver
            .as_mut()
            .and_then(|d| d.notify_pather_arrived(now));
        if let Some(cond) = arrival_cond {
            return self.complete_worker_step_job(
                w_idx,
                cond,
                now,
                managed_jobs,
                defer_job_end,
                out,
            );
        }
        if let Some(cond) = self.settle_instant_and_zero_walk_toils_with(w_idx, now, out) {
            return self.complete_worker_step_job(
                w_idx,
                cond,
                now,
                managed_jobs,
                defer_job_end,
                out,
            );
        }
        if !defer_job_end && !out.interrupted_jobs.is_empty() {
            out.interrupted_jobs.clear();
            self.cleanup_current_job(w_idx, JobCondition::InterruptForced, now);
            return true;
        }
        false
    }

    fn complete_worker_step_job(
        &mut self,
        w_idx: usize,
        cond: JobCondition,
        now: SimTick,
        managed_jobs: &BTreeSet<JobId>,
        defer_job_end: bool,
        out: &mut physical_step::PhysicalStepOutcome,
    ) -> bool {
        if defer_job_end {
            out.finished_workers.push((w_idx, cond));
            return false;
        }
        if self.finish_direct_group(w_idx, cond, now, managed_jobs) {
            return true;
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
        self.wf()
            .is_some_and(|wf| wf.tasks.has_newly_ready_time_gated_task(now))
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
