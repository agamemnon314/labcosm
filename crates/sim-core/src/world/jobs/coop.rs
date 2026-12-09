use super::World;
use crate::ids::{JobId, StationId, TaskId};
use crate::job::{
    Job, JobDriver, JobKind, JobLease, TOIL_AUTONOMOUS_SETUP, TOIL_GOTO_INTERACTION,
    TOIL_MANUAL_CHECK, Toil, ToilAction, ToilCompleteMode,
};
use crate::task::{BatchController, FacilityRole, ReagentAmount, TaskNode};
use crate::time::SimTick;

impl World {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::world) fn launch_coop_station_worker_job(
        &mut self,
        w_idx: usize,
        station_id: StationId,
        task_id: Option<TaskId>,
        group: crate::CoopGroupId,
        worker_count: u8,
        slot_idx: usize,
        work_ticks: u64,
        auto_ticks: u64,
        now: SimTick,
    ) -> Option<JobId> {
        let is_lead = slot_idx == 0;
        let st_idx = self.station_idx(station_id)?;
        let st_name = self.stations[st_idx].name.clone();
        let st_inter = self.stations[st_idx].interaction_spot_for_slot(slot_idx);
        let (kind, work_toil_name) = if auto_ticks > 0 {
            (JobKind::AutonomousSetup, TOIL_AUTONOMOUS_SETUP)
        } else {
            (JobKind::ManualCheck, TOIL_MANUAL_CHECK)
        };
        let consumes = if is_lead {
            self.task_consumes_and_produces(task_id).0
        } else {
            Vec::new()
        };
        let steps = if consumes.is_empty() {
            self.nav
                .find_path(&mut self.path_ws.0, self.workers[w_idx].pos, st_inter)?
        } else {
            Vec::new()
        };
        let walk_ticks = self.nav.path_ticks(&steps);
        let worker_id = self.workers[w_idx].id;
        let worker_name = self.workers[w_idx].name.clone();
        let job_id = self.ids.alloc_job_id();
        let reserved = self.reservations.reserve_multi(
            station_id,
            worker_id,
            job_id,
            Some(group),
            worker_count,
            now,
        );
        debug_assert!(
            reserved,
            "launch_coop_station_worker_job reservation failed"
        );

        let reserved_reagents = self.reserve_job_reagents(&consumes);
        let attention_permille = self.task_attention_permille(task_id);
        let toils = self.build_coop_station_toils(
            station_id,
            st_inter,
            walk_ticks,
            work_ticks,
            work_toil_name,
            &consumes,
        );
        let job = Job {
            environment_impact: self.admitted_impact(task_id, Some(station_id)),
            equipment_mode: (auto_ticks > 0).then(|| {
                self.admitted_mode(
                    task_id.expect("automatic workflow"),
                    work_ticks,
                    auto_ticks,
                    0,
                )
            }),
            id: job_id,
            kind,
            task_id,
            target_station: Some(station_id),
            walk_ticks,
            duration_ticks: work_ticks,
            start_tick: now,
            lease: JobLease {
                batch_members: Vec::new(),
                tasks: task_id.into_iter().collect(),
                station: Some(station_id),
                samples: Vec::new(),
                reserved_reagents,
                attention_permille,
            },
        };
        let mut driver =
            JobDriver::start(&job, toils).with_operation(self.stations[st_idx].equipment.operation);
        if consumes.is_empty() && steps.is_empty() {
            self.workers[w_idx].pather.stop_dead();
            self.workers[w_idx].sync_gowning_with_pather();
            let _ = driver.advance_to_next_toil(now);
        } else if consumes.is_empty() {
            self.workers[w_idx].pather.start_path(st_inter, steps);
            self.workers[w_idx].sync_gowning_with_pather();
        }
        self.workers[w_idx].cur_job = Some(job);
        self.workers[w_idx].cur_driver = Some(driver);
        if !consumes.is_empty()
            && let Some(cond) = self.settle_instant_and_zero_walk_toils(w_idx, now)
        {
            self.cleanup_current_job(w_idx, cond, now);
            return None;
        }
        self.logs.record(
            now,
            "coop_job_start",
            format!(
                "{} {worker_name}({worker_id}) 加入协同 {st_name}（{job_id}）",
                task_id.map_or_else(|| format!("[G{}]", group.0), |id| format!("[{id}]"))
            ),
        );
        Some(job_id)
    }

    fn build_coop_station_toils(
        &self,
        station_id: StationId,
        st_inter: crate::GridPos,
        walk_ticks: u64,
        work_ticks: u64,
        work_toil_name: &str,
        consumes: &[ReagentAmount],
    ) -> Vec<Toil> {
        let mut toils = Vec::new();
        self.append_reagent_pickup_toils(&mut toils, Some(station_id), consumes);
        toils.push(Toil {
            debug_name: TOIL_GOTO_INTERACTION.to_owned(),
            complete_mode: ToilCompleteMode::PatherArrival,
            default_duration: walk_ticks,
            target_station: Some(station_id),
            target_pos: Some(st_inter),
            action: ToilAction::None,
        });
        self.append_reagent_consume_toils(&mut toils, Some(station_id), Some(st_inter), consumes);
        toils.push(Toil {
            debug_name: work_toil_name.to_owned(),
            complete_mode: ToilCompleteMode::Delay,
            default_duration: work_ticks,
            target_station: Some(station_id),
            target_pos: Some(st_inter),
            action: ToilAction::None,
        });
        toils
    }

    pub(in crate::world) fn record_coop_station_cycle(&mut self, st_idx: usize, task_id: TaskId) {
        if let Some(TaskNode::Atomic { spec, .. }) = self.tasks.find_node(task_id) {
            if spec.facility.role == FacilityRole::CleanInPlace {
                BatchController::complete_cip(&mut self.stations[st_idx].machine_state);
            } else if spec.facility.family_id.is_some()
                || self.stations[st_idx].batch_spec.max_cycles_before_cip > 0
            {
                let max_c = self.stations[st_idx].batch_spec.max_cycles_before_cip;
                BatchController::record_cycles_completed(
                    max_c,
                    &mut self.stations[st_idx].machine_state,
                    spec.facility.family_id,
                    1,
                );
            }
        }
    }
}
