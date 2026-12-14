use super::view_types::{
    ActiveBatchView, AutonomousProcess, ProcessRunView, SampleView, StationReservationView,
    StationView, WorkerView,
};
use crate::environment::{DoorView, RoomView};
use crate::ids::{ReagentId, WorkerId};
use crate::job::DispatchPolicy;
use crate::material::{ReagentLedgerView, StorageSlotView, TypedReagentLedgerView};
use crate::record::{CancellationRecord, CompletionRecord, SimLogEntry};
use crate::reservation::WaitRequest;
use crate::scenario::{GridPos, RoomRect};
use crate::station::StationOccupancy;
use crate::task::{TaskBlockInfo, TaskCostBreakdown, TaskGraphView, TaskRecord};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldView {
    #[serde(default, skip_serializing_if = "crate::QuantityView::is_empty")]
    pub quantities: crate::QuantityView,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub has_workflow: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub physical_events: Vec<crate::PhysicalEvent>,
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

use super::{RecordedCommand, World};
use crate::job::ToilCompleteMode;
use crate::material::{Inventory, SampleLocation};
use crate::station::StationState;
use crate::worker::WorkerState;

impl World {
    pub(in crate::world) fn project_worker_with(
        &self,
        w: &WorkerState,
        holding_end_gate: bool,
    ) -> WorkerView {
        let (active_job_id, cur_toil_kind, ticks_spent, ticks_remaining, total_duration) =
            match (&w.cur_job, &w.cur_driver) {
                (Some(job), Some(driver)) if !driver.ended => {
                    let toil_opt = driver.cur_toil();
                    let toil_name = if holding_end_gate {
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

    pub(in crate::world) fn project_worker(&self, w: &WorkerState) -> WorkerView {
        let holding = w
            .cur_job
            .as_ref()
            .is_some_and(|j| self.wf_is_job_holding_end_gate(j.id));
        self.project_worker_with(w, holding)
    }

    pub(in crate::world) fn project_station_physical(&self, st: &StationState) -> StationView {
        let occupied_by = self
            .reservations
            .reserved_by(st.id)
            .map(|r| StationOccupancy {
                worker_id: r.claimant,
                job_id: r.job_id,
            });
        let active_batch = st
            .active_batch
            .as_ref()
            .map(|b| ActiveBatchView::from_physical(b, None));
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
            autonomous: None,
            process: st
                .autonomous_process
                .as_ref()
                .map(|p| ProcessRunView::from_physical(p, None)),
            output_sample,
            output_samples,
            is_busy,
        }
    }

    pub(in crate::world) fn project_station(&self, st: &StationState) -> StationView {
        let mut view = self.project_station_physical(st);
        let wf = self.wf();
        if let Some(p) = &st.autonomous_process {
            let binding = wf.and_then(|rt| rt.process_bindings.get(&p.id));
            view.autonomous = binding.map(|b| AutonomousProcess {
                task_id: b.task_id,
                started_by: p.started_by,
                setup_job_id: p.setup_job_id,
                task_start_tick: b.task_start_tick,
                auto_start_tick: p.auto_start_tick,
                walk_ticks: p.walk_ticks,
                setup_ticks: p.mode.load_ticks,
                ticks_spent: p.mode.auto_ticks.saturating_sub(p.ticks_remaining),
                ticks_remaining: p.ticks_remaining,
                total_auto_ticks: p.mode.auto_ticks,
                sample_id: p.sample_id,
                holding_end_gate: false,
            });
            view.process = if binding.is_some() && st.physical_mode.is_none() {
                None
            } else {
                Some(ProcessRunView::from_physical(p, binding))
            };
        }
        view.active_batch = st.active_batch.as_ref().map(|b| {
            let binding = wf.and_then(|rt| rt.batch_bindings.get(&b.id));
            ActiveBatchView::from_physical(b, binding)
        });
        view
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
            .wf()
            .map(|wf| wf.tasks.project_graph_view())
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
            quantities: self.quantities.view(|_| true, |_| true),
            has_workflow: self.has_workflow(),
            physical_events: self.physical_events.entries().to_vec(),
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
                .wf()
                .map(|wf| wf.tasks.project_legacy_records())
                .unwrap_or_default(),
            task_graph,
            cost_summary,
            task_blocks,
            wait_queue: self
                .wf()
                .map(|wf| wf.wait_queue.to_vec())
                .unwrap_or_default(),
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

    pub(in crate::world) fn project_materials_physical(
        &self,
    ) -> (Vec<StorageSlotView>, Vec<SampleView>) {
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
                    room_supplied: slot.room_supplied,
                }
            })
            .collect();

        let samples: Vec<SampleView> = self
            .samples
            .iter()
            .map(|smp| SampleView {
                protection: (smp.container_protection.is_some()
                    || self
                        .slot_idx(smp.home_slot)
                        .is_some_and(|i| self.storage_slots[i].room_supplied)
                    || self
                        .stations
                        .iter()
                        .any(|s| s.equipment.room_protection.is_some()))
                .then(|| self.material_protection(smp)),
                id: smp.id,
                name: smp.name.clone(),
                home_slot: smp.home_slot,
                location: smp.location,
                owner_task: None,
                claim: self.material_claim(smp.id),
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

    pub(in crate::world) fn project_materials(&self) -> (Vec<StorageSlotView>, Vec<SampleView>) {
        let (storage_slots, mut samples) = self.project_materials_physical();
        for (idx, smp) in self.samples.iter().enumerate() {
            let owner_task = self.wf_sample_task(smp.id);
            let claim = smp.claim.filter(|_| {
                owner_task.is_none() && self.stations.iter().any(|s| s.physical_mode.is_some())
            });
            samples[idx] = super::view_types::SampleView {
                owner_task,
                claim,
                ..samples[idx].clone()
            };
        }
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
        let Some(wf) = self.wf() else {
            return (Vec::new(), Vec::new());
        };
        let sops = wf
            .sops
            .iter()
            .map(|s| crate::task::SopView {
                id: s.id,
                name: s.name.clone(),
                sample_slots: s.sample_slots,
                step_count: s.steps.len(),
            })
            .collect();
        let batch_orders = wf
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
        let mut view = self.view();
        // PhysicalEvent log is projected in WorldView for UI diagnostics without perturbing historical digests.
        view.physical_events.clear();
        let bytes = serde_json::to_vec(&view).unwrap_or_default();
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

impl super::World {
    pub(in crate::world) fn reservation_order(&self, worker: WorkerId) -> Option<crate::TaskId> {
        let job = self.workers[self.worker_idx(worker)?].cur_job.as_ref()?;
        // Individual physical route legs have never represented an order-level facility lease.
        if job.kind.is_physical_action() {
            None
        } else {
            self.wf_job_task(job.id)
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
