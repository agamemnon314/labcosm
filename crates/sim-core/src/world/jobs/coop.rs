use super::World;
use crate::ids::{JobId, StationId, TaskId};
use crate::job::{
    Job, JobDriver, JobKind, JobLease, TOIL_AUTONOMOUS_SETUP, TOIL_GOTO_INTERACTION,
    TOIL_MANUAL_CHECK, Toil, ToilAction, ToilCompleteMode,
};
use crate::task::ReagentAmount;
use crate::time::SimTick;

impl World {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::world) fn launch_physical_coop_station_worker_job(
        &mut self,
        w_idx: usize,
        station_id: StationId,
        group: crate::CoopGroupId,
        worker_count: u8,
        slot_idx: usize,
        work_ticks: u64,
        auto_ticks: u64,
        environment_impact: crate::EnvironmentImpact,
        equipment_mode: Option<crate::EquipmentModeSpec>,
        finish: crate::FinishEffect,
        consumes: &[ReagentAmount],
        attention_permille: u16,
        label: Option<&str>,
        now: SimTick,
    ) -> Option<JobId> {
        let st_idx = self.station_idx(station_id)?;
        let st_inter = self.stations[st_idx].interaction_spot_for_slot(slot_idx);
        let (kind, work_toil_name) = if auto_ticks > 0 {
            (JobKind::AutonomousSetup, TOIL_AUTONOMOUS_SETUP)
        } else {
            (JobKind::ManualCheck, TOIL_MANUAL_CHECK)
        };
        let steps = if consumes.is_empty() {
            self.nav
                .find_path(&mut self.path_ws.0, self.workers[w_idx].pos, st_inter)?
        } else {
            Vec::new()
        };
        let walk_ticks = self.nav.path_ticks(&steps);
        let worker_id = self.workers[w_idx].id;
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
            "launch_physical_coop_station_worker_job reservation failed"
        );

        let reserved_reagents = self.reserve_job_reagents(consumes);
        let toils = self.build_coop_station_toils(
            station_id,
            st_inter,
            walk_ticks,
            work_ticks,
            work_toil_name,
            consumes,
        );
        let job = Job {
            bench: None,
            finish,
            environment_impact,
            equipment_mode,
            id: job_id,
            kind,
            target_station: Some(station_id),
            walk_ticks,
            duration_ticks: work_ticks,
            start_tick: now,
            lease: JobLease {
                batch_members: Vec::new(),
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
        if consumes.is_empty() {
            self.record_coop_job_start(w_idx, station_id, group, job_id, label, now);
        }
        Some(job_id)
    }

    fn record_coop_job_start(
        &mut self,
        w_idx: usize,
        station_id: StationId,
        group: crate::CoopGroupId,
        job_id: JobId,
        label: Option<&str>,
        now: SimTick,
    ) {
        let Some(st_idx) = self.station_idx(station_id) else {
            return;
        };
        let st_name = &self.stations[st_idx].name;
        let worker_id = self.workers[w_idx].id;
        let worker_name = &self.workers[w_idx].name;
        let tag = label.map_or_else(|| format!("[G{}]", group.0), str::to_owned);
        self.logs.record(
            now,
            "coop_job_start",
            format!("{tag} {worker_name}({worker_id}) 加入协同 {st_name}（{job_id}）"),
        );
    }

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
        let consumes = if is_lead {
            self.task_consumes_and_produces(task_id).0
        } else {
            Vec::new()
        };
        let environment_impact = self.admitted_impact(task_id, Some(station_id));
        let equipment_mode = (auto_ticks > 0).then(|| {
            self.admitted_mode(
                task_id.expect("automatic workflow"),
                work_ticks,
                auto_ticks,
                0,
            )
        });
        let attention_permille = self.task_attention_permille(task_id);
        let label = task_id.map(|id| format!("[{id}]"));
        let finish = if is_lead {
            self.admitted_finish(task_id, Some(station_id))
        } else {
            Default::default()
        };
        let job_id = self.launch_physical_coop_station_worker_job(
            w_idx,
            station_id,
            group,
            worker_count,
            slot_idx,
            work_ticks,
            auto_ticks,
            environment_impact,
            equipment_mode,
            finish,
            &consumes,
            attention_permille,
            label.as_deref(),
            now,
        )?;
        if let Some(tid) = task_id {
            self.wf_bind_job_tasks(job_id, vec![tid]);
        }
        if !consumes.is_empty() {
            if let Some(cond) = self.settle_workflow_launch_toils(w_idx, now) {
                self.cleanup_current_job(w_idx, cond, now);
                self.wf_unbind_job(job_id);
                return None;
            }
            self.record_coop_job_start(w_idx, station_id, group, job_id, label.as_deref(), now);
        }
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
}
