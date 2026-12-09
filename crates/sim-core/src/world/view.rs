use crate::catalog::{
    CleanroomGown, EquipmentArchetype, FootprintSize, WorkerRole, expand_footprint_cells,
};
use crate::environment::{DoorView, RoomView};
use crate::ids::{JobId, ReagentId, SampleId, SkillMask, StationId, WorkerId};
use crate::job::DispatchPolicy;
use crate::material::{ReagentLedgerView, SampleView, StorageSlotView, TypedReagentLedgerView};
use crate::record::{CancellationRecord, CompletionRecord, SimLogEntry};
use crate::reservation::WaitRequest;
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

fn is_zero_u16(v: &u16) -> bool {
    *v == 0
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// Read-only UI/headless projection of [`crate::World`] state (`view()` has zero side effects).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerView {
    #[serde(default, skip_serializing_if = "crate::TrainingProfile::is_default")]
    pub training: crate::TrainingProfile,
    pub id: WorkerId,
    pub name: String,
    #[serde(default, skip_serializing_if = "WorkerRole::is_default")]
    pub role: WorkerRole,
    pub pos: GridPos,
    pub skills: SkillMask,
    #[serde(default = "default_tray_capacity")]
    pub tray_capacity: u32,
    pub busy: bool,
    pub moving: bool,
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub airlock_ticks_left: u16,
    pub cur_toil_kind: Option<String>,
    pub path_remaining: Vec<GridPos>,
    pub active_job_id: Option<JobId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery: Option<crate::HoldingForRecovery>,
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
    #[serde(default, skip_serializing_if = "CleanroomGown::is_default")]
    pub gown: CleanroomGown,
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub gowning_ticks_left: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gown_transition: Option<crate::GownTransition>,
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub fatigue_permille: u16,
    #[serde(default, skip_serializing_if = "is_false")]
    pub recovering_fatigue: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_ergonomics: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationView {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_refusals: Vec<(WorkerId, crate::ActionPhase, crate::ActionBlock)>,
    #[serde(default, skip_serializing_if = "crate::ServiceState::is_default")]
    pub service: crate::ServiceState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<crate::OperationDef>,
    pub id: StationId,
    pub name: String,
    #[serde(default, skip_serializing_if = "EquipmentArchetype::is_default")]
    pub archetype: EquipmentArchetype,
    pub footprint_pos: GridPos,
    #[serde(default, skip_serializing_if = "FootprintSize::is_default")]
    pub footprint_size: FootprintSize,
    pub interaction_pos: GridPos,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_interaction_pos: Vec<GridPos>,
    pub default_check_duration_ticks: u64,
    pub default_auto_setup_ticks: u64,
    pub default_auto_run_ticks: u64,
    #[serde(default)]
    pub batch_spec: StationBatchSpec,
    #[serde(default)]
    pub machine_state: MachineState,
    #[serde(default)]
    pub active_batch: Option<ActiveBatchRun>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub supply_interrupted: bool,
    pub occupied_by: Option<StationOccupancy>,
    pub autonomous: Option<AutonomousProcess>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<crate::ProcessRun>,
    pub output_sample: Option<SampleId>,
    #[serde(default)]
    pub output_samples: Vec<SampleId>,
    pub is_busy: bool,
}

impl StationView {
    pub fn footprint_cells(&self) -> impl Iterator<Item = GridPos> {
        expand_footprint_cells(self.footprint_pos, self.footprint_size)
    }

    #[must_use]
    pub fn contains_footprint_cell(&self, pos: GridPos) -> bool {
        self.footprint_cells().any(|c| c == pos)
    }

    #[must_use]
    pub fn all_interaction_spots(&self) -> Vec<GridPos> {
        let mut spots = Vec::with_capacity(1 + self.extra_interaction_pos.len());
        spots.push(self.interaction_pos);
        spots.extend_from_slice(&self.extra_interaction_pos);
        spots
    }

    #[must_use]
    pub fn has_interaction_spot(&self, pos: GridPos) -> bool {
        pos == self.interaction_pos || self.extra_interaction_pos.contains(&pos)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldView {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub room_capabilities: Vec<super::RoomCapability>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interlocks: Vec<(crate::DoorId, super::InterlockView)>,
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
    pub reservations: Vec<StationReservationView>,
    pub completed_count: u64,
    pub completions: Vec<CompletionRecord>,
    pub cancelled_count: u64,
    pub cancellations: Vec<CancellationRecord>,
    pub logs: Vec<SimLogEntry>,
    #[serde(default, skip_serializing_if = "DispatchPolicy::is_default")]
    pub dispatch_policy: DispatchPolicy,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doors: Vec<DoorView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rooms: Vec<RoomView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sops: Vec<crate::task::SopView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub batch_orders: Vec<crate::task::BatchOrderView>,
}

impl WorldView {
    #[must_use]
    pub fn room_at(&self, pos: GridPos) -> Option<&RoomView> {
        self.rooms.iter().find(|r| r.cells.contains(&pos))
    }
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
            training: w.training.clone(),
            id: w.id,
            name: w.name.clone(),
            role: w.role,
            pos: w.pos,
            skills: w.skills,
            tray_capacity: w.tray_capacity.max(1),
            busy: active_job_id.is_some(),
            moving: w.pather.moving,
            airlock_ticks_left: w
                .pather
                .step_ticks_left
                .saturating_sub(w.gowning_ticks_left()),
            cur_toil_kind,
            path_remaining: w.pather.remaining_steps.iter().copied().collect(),
            active_job_id,
            recovery: self.recovery_hold(w.id),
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
            gown: w.gown,
            gowning_ticks_left: w.gowning_ticks_left(),
            gown_transition: w.gown_transition,
            fatigue_permille: w.fatigue_permille,
            recovering_fatigue: w.recovering_fatigue,
            has_ergonomics: w.ergonomics.is_some(),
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
        let autonomous = st
            .autonomous_process
            .as_ref()
            .and_then(crate::ProcessRun::legacy_view);
        let process = st
            .autonomous_process
            .as_ref()
            .filter(|p| p.task_ref.is_none() || st.physical_mode.is_some())
            .cloned();
        let active_batch = st.active_batch.clone();
        let output_samples = Inventory::output_samples_of(&self.samples, st.id);
        let output_sample = output_samples.first().copied();
        let is_busy = occupied_by.is_some()
            || st.autonomous_process.is_some()
            || active_batch.is_some()
            || !output_samples.is_empty();
        StationView {
            action_refusals: self.station_refusals(st),
            service: st.service_state,
            operation: st.equipment.operation,
            id: st.id,
            name: st.name.clone(),
            archetype: st.archetype,
            footprint_pos: st.footprint_pos,
            footprint_size: st.footprint_size,
            interaction_pos: st.interaction_pos,
            extra_interaction_pos: st.extra_interaction_pos.clone(),
            default_check_duration_ticks: st.default_check_duration_ticks,
            default_auto_setup_ticks: st.default_auto_setup_ticks,
            default_auto_run_ticks: st.default_auto_run_ticks,
            batch_spec: st.batch_spec.clone(),
            supply_interrupted: st.supply_interrupted,
            machine_state: st.machine_state.clone(),
            active_batch,
            occupied_by,
            autonomous,
            process,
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

        let (storage_slots, samples) = self.project_materials();
        let (reagent, reagent_catalog) = self.project_reagents();

        let task_graph = self
            .tasks
            .installed_ref()
            .map(|graph| graph.project_graph_view())
            .unwrap_or_default();
        let cost_summary = task_graph.cost_breakdown.clone();
        let task_blocks = if self.has_workflow() {
            self.compute_task_blocks()
        } else {
            Vec::new()
        };
        let (doors, rooms) = self.physical_environment_views();
        let (sops, batch_orders) = self.project_sops_and_orders();

        WorldView {
            room_capabilities: self.room_capabilities(),
            interlocks: self
                .environment
                .doors
                .iter()
                .filter_map(|d| Some((d.id, self.interlock_state(d)?)))
                .collect(),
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
            tasks: self
                .tasks
                .installed_ref()
                .map(|graph| graph.project_legacy_records())
                .unwrap_or_default(),
            task_graph,
            cost_summary,
            task_blocks,
            wait_queue: self.wait_queue.to_vec(),
            reservations: self.reservation_views(),
            completed_count: self.completions.len() as u64,
            completions: self.completions.clone(),
            cancelled_count: self.cancellations.len() as u64,
            cancellations: self.cancellations.clone(),
            logs: self.logs.to_vec(),
            dispatch_policy: self.mounted_policy().cloned().unwrap_or_default(),
            doors,
            rooms,
            sops,
            batch_orders,
        }
    }

    pub(in crate::world) fn project_materials(&self) -> (Vec<StorageSlotView>, Vec<SampleView>) {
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
                    storage_condition: slot.storage_condition,
                }
            })
            .collect();

        let samples: Vec<SampleView> = self
            .samples
            .iter()
            .map(|smp| SampleView {
                protection: (smp.container_protection.is_some()
                    || self
                        .stations
                        .iter()
                        .any(|s| s.equipment.room_protection.is_some()))
                .then(|| self.material_protection(smp)),
                id: smp.id,
                name: smp.name.clone(),
                home_slot: smp.home_slot,
                location: smp.location,
                owner_task: smp.task_ref,
                claim: smp.claim.filter(|_| {
                    smp.task_ref.is_none()
                        && self.stations.iter().any(|s| s.physical_mode.is_some())
                }),
                completed_stations: smp.completed_stations.clone(),
                container: smp.container,
                storage_condition: smp.storage_condition,
                container_protection: smp.container_protection,
                max_ambient_exposure_ticks: smp.max_ambient_exposure_ticks,
                ambient_exposure_ticks: smp.ambient_exposure_ticks,
                thermally_compromised: smp.thermally_compromised,
            })
            .collect();

        (storage_slots, samples)
    }

    pub(in crate::world) fn project_reagents(
        &self,
    ) -> (Option<ReagentLedgerView>, Vec<TypedReagentLedgerView>) {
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
                container: r.container,
                storage_condition: r.storage_condition,
            })
            .collect();
        (reagent, reagent_catalog)
    }

    fn project_sops_and_orders(
        &self,
    ) -> (Vec<crate::task::SopView>, Vec<crate::task::BatchOrderView>) {
        let sops = self
            .sops
            .iter()
            .map(|s| crate::task::SopView {
                id: s.id,
                name: s.name.clone(),
                sample_slots: s.sample_slots,
                step_count: s.steps.len(),
            })
            .collect();
        let batch_orders = self
            .batch_orders
            .iter()
            .map(|o| crate::task::BatchOrderView {
                id: o.id,
                name: o.name.clone(),
                sop_id: o.sop_id,
                root_task_id: o.root_task_id,
                samples: o.samples.clone(),
                submitted_tick: o.submitted_tick,
                release_tick: o.release_tick,
                due_tick: o.due_tick,
            })
            .collect();
        (sops, batch_orders)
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

/// Backward compatible order annotation derived only when building a view.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationReservationView {
    pub station_id: StationId,
    pub claimant: WorkerId,
    pub job_id: JobId,
    pub task_id: Option<crate::TaskId>,
    pub reserved_tick: SimTick,
    #[serde(
        default = "crate::reservation::default_one_u8",
        skip_serializing_if = "crate::reservation::is_one_u8"
    )]
    pub max_claimants: u8,
}

impl super::World {
    pub(in crate::world) fn reservation_order(&self, worker: WorkerId) -> Option<crate::TaskId> {
        let job = self.workers[self.worker_idx(worker)?].cur_job.as_ref()?;
        // Individual physical route legs have never represented an order-level facility lease.
        if job.kind.is_physical_action() {
            None
        } else {
            job.task_id
        }
    }
    fn reservation_views(&self) -> Vec<StationReservationView> {
        self.reservations
            .all()
            .iter()
            .map(|r| StationReservationView {
                station_id: r.station_id,
                claimant: r.claimant,
                job_id: r.job_id,
                reserved_tick: r.reserved_tick,
                max_claimants: r.max_claimants,
                task_id: self.reservation_order(r.claimant),
            })
            .collect()
    }
}
