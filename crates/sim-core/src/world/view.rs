use crate::ids::{JobId, ReagentId, SampleId, SkillMask, StationId, WorkerId};
use crate::job::DispatchPolicy;
use crate::material::{ReagentLedgerView, SampleView, StorageSlotView, TypedReagentLedgerView};
use crate::record::{CancellationRecord, CompletionRecord, SimLogEntry};
use crate::reservation::{StationReservation, WaitRequest};
use crate::scenario::{GridPos, RoomRect};
use crate::station::{AutonomousProcess, StationOccupancy};
use crate::task::{
    ActiveBatchRun, MachineState, StationBatchSpec, TaskBlockInfo, TaskCostBreakdown,
    TaskGraphView, TaskRecord,
};
use crate::time::SimTick;
use crate::worker::ShiftSchedule;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn default_tray_capacity() -> u32 {
    1
}

fn default_true() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

/// Read-only UI/headless projection of [`crate::World`] state (`view()` has zero side effects).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerView {
    pub id: WorkerId,
    pub name: String,
    pub pos: GridPos,
    pub skills: SkillMask,
    #[serde(default = "default_tray_capacity")]
    pub tray_capacity: u32,
    pub busy: bool,
    pub moving: bool,
    pub cur_toil_kind: Option<String>,
    pub path_remaining: Vec<GridPos>,
    pub active_job_id: Option<JobId>,
    pub ticks_spent: u64,
    pub ticks_remaining: u64,
    pub total_duration: u64,
    pub carried_sample: Option<SampleId>,
    #[serde(default)]
    pub carried_samples: Vec<SampleId>,
    #[serde(default)]
    pub active_attention_permille: u16,
    pub carried_reagent: u32,
    pub carried_reagents: BTreeMap<ReagentId, u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift: Option<ShiftSchedule>,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub on_duty: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationView {
    pub id: StationId,
    pub name: String,
    pub footprint_pos: GridPos,
    pub interaction_pos: GridPos,
    pub default_check_duration_ticks: u64,
    pub default_auto_setup_ticks: u64,
    pub default_auto_run_ticks: u64,
    #[serde(default)]
    pub batch_spec: StationBatchSpec,
    #[serde(default)]
    pub machine_state: MachineState,
    #[serde(default)]
    pub active_batch: Option<ActiveBatchRun>,
    pub occupied_by: Option<StationOccupancy>,
    pub autonomous: Option<AutonomousProcess>,
    pub output_sample: Option<SampleId>,
    #[serde(default)]
    pub output_samples: Vec<SampleId>,
    pub is_busy: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldView {
    pub scenario_id: String,
    pub scenario_title: String,
    pub room: RoomRect,
    pub obstacles: Vec<GridPos>,
    pub now_tick: SimTick,
    pub paused: bool,
    pub worker: WorkerView,
    pub workers: Vec<WorkerView>,
    pub station: StationView,
    pub stations: Vec<StationView>,
    pub storage_slots: Vec<StorageSlotView>,
    pub samples: Vec<SampleView>,
    pub reagent: Option<ReagentLedgerView>,
    pub reagent_catalog: Vec<TypedReagentLedgerView>,
    pub tasks: Vec<TaskRecord>,
    pub task_graph: TaskGraphView,
    pub cost_summary: TaskCostBreakdown,
    pub task_blocks: Vec<TaskBlockInfo>,
    pub wait_queue: Vec<WaitRequest>,
    pub reservations: Vec<StationReservation>,
    pub completed_count: u64,
    pub completions: Vec<CompletionRecord>,
    pub cancelled_count: u64,
    pub cancellations: Vec<CancellationRecord>,
    pub logs: Vec<SimLogEntry>,
    #[serde(default, skip_serializing_if = "DispatchPolicy::is_default")]
    pub dispatch_policy: DispatchPolicy,
}

use super::World;
use crate::job::ToilCompleteMode;
use crate::material::{Inventory, SampleLocation};
use crate::snapshot::RecordedCommand;
use crate::station::StationState;
use crate::worker::WorkerState;

impl World {
    pub(in crate::world) fn project_worker(&self, w: &WorkerState) -> WorkerView {
        let (active_job_id, cur_toil_kind, ticks_spent, ticks_remaining, total_duration) =
            match (&w.cur_job, &w.cur_driver) {
                (Some(job), Some(driver)) if !driver.ended => {
                    let toil_opt = driver.cur_toil();
                    let toil_name = if driver.holding_end_gate {
                        Some("hold_end_gate".to_owned())
                    } else {
                        toil_opt.map(|t| t.debug_name.clone())
                    };
                    let is_delay =
                        toil_opt.is_some_and(|t| t.complete_mode == ToilCompleteMode::Delay);
                    if is_delay {
                        (
                            Some(job.id),
                            toil_name,
                            driver.ticks_spent_this_toil,
                            driver.ticks_left_this_toil,
                            job.duration_ticks,
                        )
                    } else {
                        (
                            Some(job.id),
                            toil_name,
                            0,
                            job.duration_ticks,
                            job.duration_ticks,
                        )
                    }
                }
                _ => (None, None, 0, 0, 0),
            };
        let carried_samples = Inventory::carried_samples_of(&self.samples, w.id);
        WorkerView {
            id: w.id,
            name: w.name.clone(),
            pos: w.pos,
            skills: w.skills,
            tray_capacity: w.tray_capacity.max(1),
            busy: active_job_id.is_some(),
            moving: w.pather.moving,
            cur_toil_kind,
            path_remaining: w.pather.remaining_steps.iter().copied().collect(),
            active_job_id,
            ticks_spent,
            ticks_remaining,
            total_duration,
            carried_sample: carried_samples.first().copied(),
            carried_samples,
            active_attention_permille: w.active_attention_permille(),
            carried_reagent: w.carried_reagent_amount(ReagentId(1)),
            carried_reagents: w.carried_reagents.clone(),
            shift: w.shift.clone(),
            on_duty: w.is_on_duty(self.clock.ticks_game),
        }
    }

    pub(in crate::world) fn project_station(&self, st: &StationState) -> StationView {
        let occupied_by = self
            .reservations
            .reserved_by(st.id)
            .map(|r| StationOccupancy {
                worker_id: r.claimant,
                job_id: r.job_id,
            });
        let autonomous = st.autonomous_process.clone();
        let active_batch = st.active_batch.clone();
        let output_samples = Inventory::output_samples_of(&self.samples, st.id);
        let output_sample = output_samples.first().copied();
        let is_busy = occupied_by.is_some()
            || autonomous.is_some()
            || active_batch.is_some()
            || !output_samples.is_empty();
        StationView {
            id: st.id,
            name: st.name.clone(),
            footprint_pos: st.footprint_pos,
            interaction_pos: st.interaction_pos,
            default_check_duration_ticks: st.default_check_duration_ticks,
            default_auto_setup_ticks: st.default_auto_setup_ticks,
            default_auto_run_ticks: st.default_auto_run_ticks,
            batch_spec: st.batch_spec.clone(),
            machine_state: st.machine_state.clone(),
            active_batch,
            occupied_by,
            autonomous,
            output_sample,
            output_samples,
            is_busy,
        }
    }

    /// Pure read-only view for UI, CLI, and WASM inspection (zero mutation).
    #[must_use]
    pub fn view(&self) -> WorldView {
        let worker_views: Vec<WorkerView> = self
            .workers
            .iter()
            .map(|w| self.project_worker(w))
            .collect();
        let primary_worker = worker_views[0].clone();
        let station_views: Vec<StationView> = self
            .stations
            .iter()
            .map(|s| self.project_station(s))
            .collect();
        let primary_station = station_views[0].clone();

        let storage_slots: Vec<StorageSlotView> = self
            .storage_slots
            .iter()
            .map(|slot| {
                let occupant = self
                    .samples
                    .iter()
                    .find(|smp| smp.location == SampleLocation::StorageSlot { slot_id: slot.id })
                    .map(|smp| smp.id);
                StorageSlotView {
                    id: slot.id,
                    name: slot.name.clone(),
                    pos: slot.pos,
                    interaction_pos: slot.interaction_pos,
                    occupant,
                }
            })
            .collect();

        let samples: Vec<SampleView> = self
            .samples
            .iter()
            .map(|smp| SampleView {
                id: smp.id,
                name: smp.name.clone(),
                home_slot: smp.home_slot,
                location: smp.location,
                owner_task: smp.owner_task,
                completed_stations: smp.completed_stations.clone(),
            })
            .collect();

        let (reagent, reagent_catalog) = self.project_reagents();

        let task_graph = self.tasks.project_graph_view();
        let cost_summary = task_graph.cost_breakdown.clone();
        let task_blocks = self.compute_task_blocks();

        WorldView {
            scenario_id: self.scenario_id.clone(),
            scenario_title: self.scenario_title.clone(),
            room: self.room,
            obstacles: self.obstacles.clone(),
            now_tick: self.clock.ticks_game,
            paused: self.clock.paused,
            worker: primary_worker,
            workers: worker_views,
            station: primary_station,
            stations: station_views,
            storage_slots,
            samples,
            reagent,
            reagent_catalog,
            tasks: self.tasks.project_legacy_records(),
            task_graph,
            cost_summary,
            task_blocks,
            wait_queue: self.wait_queue.to_vec(),
            reservations: self.reservations.all().to_vec(),
            completed_count: self.completions.len() as u64,
            completions: self.completions.clone(),
            cancelled_count: self.cancellations.len() as u64,
            cancellations: self.cancellations.clone(),
            logs: self.logs.to_vec(),
            dispatch_policy: self.dispatch_policy.clone(),
        }
    }

    fn project_reagents(&self) -> (Option<ReagentLedgerView>, Vec<TypedReagentLedgerView>) {
        let reagent = self.reagents.get(&ReagentId(1)).map(|r| ReagentLedgerView {
            name: r.name.clone(),
            stock_pos: r.stock_pos,
            interaction_pos: r.interaction_pos,
            total_received: r.total_received,
            in_stock: r.in_stock,
            reserved_in_stock: r.reserved_in_stock,
            reservable: r.reservable(),
            carried_unconsumed: r.carried_unconsumed,
            total_consumed: r.total_consumed,
        });
        let reagent_catalog = self
            .reagents
            .values()
            .map(|r| TypedReagentLedgerView {
                id: r.id,
                name: r.name.clone(),
                stock_pos: r.stock_pos,
                interaction_pos: r.interaction_pos,
                total_received: r.total_received,
                total_produced: r.total_produced,
                in_stock: r.in_stock,
                reserved_in_stock: r.reserved_in_stock,
                reservable: r.reservable(),
                carried_unconsumed: r.carried_unconsumed,
                total_consumed: r.total_consumed,
                unit_cost_milli: r.unit_cost_milli,
            })
            .collect();
        (reagent, reagent_catalog)
    }

    #[must_use]
    pub fn state_digest(&self) -> String {
        let bytes = serde_json::to_vec(&self.view()).unwrap_or_default();
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        format!("{hash:016x}")
    }

    #[must_use]
    pub fn command_log(&self) -> &[RecordedCommand] {
        &self.command_log
    }
}
