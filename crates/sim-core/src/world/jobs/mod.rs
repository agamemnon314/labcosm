mod autonomous_setup;
mod batch_cancel;
pub(in crate::world) mod batch_load;
mod cancel;
mod coop;
mod direct_batch;
mod manual_check;
pub(super) mod physical_sample;
mod reagents;
pub(in crate::world) mod safe_return;
mod sample_load;
mod sample_unload;
pub(in crate::world) mod unbound_work;

use super::World;
use crate::ids::{JobId, SampleId, StationId, TaskId, WorkerId};
use crate::job::{
    Job, JobCondition, JobDriver, JobKind, JobLease, TOIL_GOTO_INTERACTION, Toil, ToilAction,
    ToilCompleteMode,
};
use crate::scenario::GridPos;
use crate::task::TaskKind;
use crate::time::SimTick;

impl World {
    /// A service fault needs exclusive station access to repair. Terminate
    /// direct checks as one group before work can advance or report success.
    /// Temporary supply interruptions and unattended cycles retain their own
    /// recovery semantics. Managed jobs remain the responsibility of the host.
    pub(super) fn interrupt_faulted_checks(
        &mut self,
        now: SimTick,
        managed: &std::collections::BTreeSet<JobId>,
    ) -> bool {
        let mut released = false;
        for i in 0..self.workers.len() {
            let Some(job) = self.workers[i].cur_job.as_ref() else {
                continue;
            };
            if job.kind != JobKind::ManualCheck || managed.contains(&job.id) {
                continue;
            }
            let Some(station) = job.target_station.and_then(|id| self.station_idx(id)) else {
                continue;
            };
            if !self.stations[station].service_state.fault {
                continue;
            }
            if !self.finish_direct_group(i, JobCondition::InterruptForced, now, managed) {
                self.cleanup_current_job(i, JobCondition::InterruptForced, now);
            }
            released = true;
        }
        released
    }

    fn admitted_check_duration(&self, w: usize, work: u64) -> u64 {
        if self.workers[w]
            .cur_job
            .as_ref()
            .is_some_and(|j| j.kind.practices_check())
        {
            self.workers[w].training.check_duration_credit(
                work,
                self.workers[w]
                    .cur_job
                    .as_ref()
                    .and_then(|j| self.wf_job_task(j.id))
                    .and_then(|id| self.wf()?.tasks.find_node(id))
                    .map_or(0, |n| {
                        if let crate::TaskNode::Atomic {
                            resume_credit_permille,
                            ..
                        } = n
                        {
                            *resume_credit_permille
                        } else {
                            0
                        }
                    }),
            )
        } else {
            work
        }
    }
    pub(in crate::world) fn launch_task_job(
        &mut self,
        w_idx: usize,
        station_id: StationId,
        task_id: Option<TaskId>,
        kind: TaskKind,
        steps: Vec<GridPos>,
        now: SimTick,
    ) -> Option<(JobId, SimTick)> {
        if let TaskKind::SampleProcess {
            sample_id,
            reagent_cost: 0,
            source_station: None,
            ..
        } = kind
            && let Some(task) = task_id
            && self.stations[self.station_idx(station_id)?]
                .physical_mode
                .is_some()
            && self.task_consumes_and_produces(Some(task)).0.is_empty()
        {
            return self.begin_sample_route(w_idx, station_id, task, sample_id, false);
        }
        Some(match kind {
            TaskKind::SampleProcess {
                sample_id,
                load_ticks,
                auto_ticks,
                unload_ticks,
                reagent_cost,
                ..
            } => sample_load::launch(
                self,
                w_idx,
                station_id,
                task_id.expect("sample process always has task_id"),
                sample_id,
                load_ticks,
                auto_ticks,
                unload_ticks,
                reagent_cost,
                now,
            ),
            TaskKind::ManualCheck { duration_ticks } => {
                manual_check::launch(self, w_idx, station_id, task_id, duration_ticks, steps, now)
            }
            TaskKind::AutonomousSelfCheck {
                setup_ticks,
                auto_ticks,
            } => autonomous_setup::launch(
                self,
                w_idx,
                station_id,
                task_id,
                setup_ticks,
                auto_ticks,
                steps,
                now,
            ),
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::world) fn launch_sample_unload_job(
        &mut self,
        w_idx: usize,
        task_id: TaskId,
        station_id: StationId,
        sample_id: SampleId,
        unload_ticks: u64,
        attention_permille: u16,
        now: SimTick,
    ) {
        if self.station_idx(station_id).is_some_and(|i| {
            self.stations[i].physical_mode.is_some()
                || self.samples.iter().any(|s| {
                    s.id == sample_id
                        && s.location == (crate::SampleLocation::InsideStation { station_id })
                })
        }) {
            self.begin_sample_route(w_idx, station_id, task_id, sample_id, true);
            return;
        }
        sample_unload::launch(
            self,
            w_idx,
            task_id,
            station_id,
            sample_id,
            unload_ticks,
            attention_permille,
            now,
        );
    }

    pub(in crate::world) fn release_worker_job_without_task_mutation(
        &mut self,
        w_idx: usize,
    ) -> Option<Job> {
        self.stop_or_exit(w_idx);
        let worker_id = self.workers[w_idx].id;
        let mut job = self.workers[w_idx].cur_job.take()?;
        self.workers[w_idx].cur_driver = None;
        self.reservations.release_claimed_by(worker_id, job.id);
        self.release_job_reagent_reservations(&mut job);
        let leased = self.wf_job_leased_tasks(job.id).to_vec();
        for &smp_id in &job.lease.samples {
            if let Some(si) = self.sample_idx(smp_id)
                && self.samples[si].claim == Some(crate::MaterialClaim::Job(job.id))
            {
                crate::material::Inventory::release_claim(&mut self.samples[si]);
            }
            for &tid in &leased {
                self.wf_clear_sample_task_matching(smp_id, Some(tid));
            }
        }
        self.wf_unbind_job(job.id);
        Some(job)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn launch_station_delay_job(
        &mut self,
        w_idx: usize,
        station_id: StationId,
        task_id: Option<TaskId>,
        kind: JobKind,
        work_toil_name: &str,
        work_ticks: u64,
        extra_auto: u64,
        steps: Vec<GridPos>,
        now: SimTick,
    ) -> (JobId, SimTick) {
        let (consumes, _) = self.task_consumes_and_produces(task_id);
        let st_idx = self.station_idx(station_id).expect("valid station");
        let work_ticks = self.resolve_effective_work_ticks(st_idx, task_id, work_ticks);
        let st_name = self.stations[st_idx].name.clone();
        let st_inter = self.stations[st_idx].interaction_pos;
        if !consumes.is_empty() {
            return self.launch_station_reagent_delay_job(
                w_idx,
                station_id,
                &st_name,
                st_inter,
                task_id,
                kind,
                work_toil_name,
                work_ticks,
                extra_auto,
                &consumes,
                now,
            );
        }

        let worker_id = self.workers[w_idx].id;
        let worker_name = self.workers[w_idx].name.clone();
        let job_id = self.ids.alloc_job_id();
        let reserved = self
            .reservations
            .reserve(station_id, worker_id, job_id, None, now);
        debug_assert!(
            reserved,
            "launch_station_delay_job called while station reserved"
        );

        let walk_ticks = self.nav.path_ticks(&steps);
        let attention_permille = self.task_attention_permille(task_id);
        let job = Job {
            bench: None,
            finish: self.admitted_finish(task_id, Some(station_id)),
            environment_impact: self.admitted_impact(task_id, Some(station_id)),
            equipment_mode: None,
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
                reserved_reagents: Vec::new(),
                attention_permille,
            },
        };
        if let Some(tid) = task_id {
            self.wf_bind_job_tasks(job_id, vec![tid]);
        }
        let toils = vec![
            Toil {
                debug_name: TOIL_GOTO_INTERACTION.to_owned(),
                complete_mode: ToilCompleteMode::PatherArrival,
                default_duration: walk_ticks,
                target_station: Some(station_id),
                target_pos: Some(st_inter),
                action: ToilAction::None,
            },
            Toil {
                debug_name: work_toil_name.to_owned(),
                complete_mode: ToilCompleteMode::Delay,
                default_duration: work_ticks,
                target_station: Some(station_id),
                target_pos: Some(st_inter),
                action: ToilAction::None,
            },
        ];
        let mut driver = JobDriver::start(&job, toils);
        self.start_station_delay_driver(w_idx, &mut driver, st_inter, steps, now);
        self.workers[w_idx].cur_job = Some(job);
        self.workers[w_idx].cur_driver = Some(driver);

        let expected_end_tick = SimTick(
            now.0
                .saturating_add(walk_ticks)
                .saturating_add(self.admitted_check_duration(w_idx, work_ticks))
                .saturating_add(extra_auto),
        );
        self.record_station_delay_start_log(
            now,
            task_id,
            worker_id,
            &worker_name,
            &st_name,
            st_inter,
            job_id,
            walk_ticks,
            work_ticks,
            extra_auto,
            expected_end_tick,
        );
        (job_id, expected_end_tick)
    }

    fn start_station_delay_driver(
        &mut self,
        w_idx: usize,
        driver: &mut JobDriver,
        st_inter: GridPos,
        steps: Vec<GridPos>,
        now: SimTick,
    ) {
        if steps.is_empty() {
            self.workers[w_idx].pather.stop_dead();
            self.workers[w_idx].sync_gowning_with_pather();
            let _ = driver.advance_to_next_toil(now);
        } else {
            self.workers[w_idx].pather.start_path(st_inter, steps);
            self.workers[w_idx].sync_gowning_with_pather();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn record_station_delay_start_log(
        &mut self,
        now: SimTick,
        task_id: Option<TaskId>,
        worker_id: WorkerId,
        worker_name: &str,
        st_name: &str,
        st_inter: GridPos,
        job_id: JobId,
        walk_ticks: u64,
        work_ticks: u64,
        extra_auto: u64,
        expected_end_tick: SimTick,
    ) {
        let task_prefix = task_id.map_or_else(String::new, |tid| format!("[{tid}] "));
        let phase_desc = if extra_auto > 0 {
            format!("启动 {work_ticks} + 自动 {extra_auto}")
        } else {
            format!("检查 {work_ticks}")
        };
        self.logs.record(
            now,
            "job_start",
            if walk_ticks == 0 {
                format!(
                    "{task_prefix}{worker_name}({worker_id}) 就地开始操作 {st_name}（{job_id}, {phase_desc} ticks，预计 t={expected_end_tick} 完成）"
                )
            } else {
                format!(
                    "{task_prefix}{worker_name}({worker_id}) 预约并出发前往 {st_name} 操作位 ({},{})（{job_id}, 步行 {walk_ticks} + {phase_desc} ticks，预计 t={expected_end_tick} 完成）",
                    st_inter.x, st_inter.y
                )
            },
        );
    }

    pub(in crate::world) fn task_attention_permille(&self, task_id: Option<TaskId>) -> u16 {
        if let Some(tid) = task_id
            && let Some(crate::task::TaskNode::Atomic { spec, .. }) =
                self.wf().and_then(|wf| wf.tasks.find_node(tid))
        {
            spec.personnel.attention_permille.min(1000)
        } else {
            1000
        }
    }

    fn resolve_effective_work_ticks(
        &self,
        st_idx: usize,
        task_id: Option<TaskId>,
        base_ticks: u64,
    ) -> u64 {
        if let Some(tid) = task_id
            && let Some(crate::task::TaskNode::Atomic {
                spec,
                work_progress_ticks,
                ..
            }) = self.wf().and_then(|wf| wf.tasks.find_node(tid))
        {
            let eff = crate::task::BatchController::effective_setup_work_ticks(
                &self.stations[st_idx].batch_spec,
                &self.stations[st_idx].machine_state,
                spec.facility.role,
                spec.facility.family_id,
                spec.time.work_ticks,
            )
            .max(base_ticks);
            eff.saturating_sub(*work_progress_ticks).max(1)
        } else {
            base_ticks
        }
    }

    pub(in crate::world) fn cleanup_current_job(
        &mut self,
        w_idx: usize,
        condition: JobCondition,
        now: SimTick,
    ) {
        self.cleanup_current_job_with_penalty(w_idx, condition, 0, now);
    }

    pub(in crate::world) fn cleanup_current_job_with_penalty(
        &mut self,
        w_idx: usize,
        condition: JobCondition,
        end_penalty_milli: i64,
        now: SimTick,
    ) {
        let was_moving = self.workers[w_idx].pather.moving;
        self.stop_or_exit(w_idx);
        let worker_id = self.workers[w_idx].id;
        let worker_name = self.workers[w_idx].name.clone();

        let Some(job) = self.workers[w_idx].cur_job.take() else {
            return;
        };
        let job_id = job.id;
        self.workers[w_idx].cur_driver = None;
        self.reservations.release_claimed_by(worker_id, job_id);

        self.dispatch_job_end(
            worker_id,
            &worker_name,
            job,
            condition,
            was_moving,
            end_penalty_milli,
            now,
        );
        self.wf_unbind_job(job_id);
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch_job_end(
        &mut self,
        worker_id: WorkerId,
        worker_name: &str,
        job: Job,
        condition: JobCondition,
        was_moving: bool,
        end_penalty_milli: i64,
        now: SimTick,
    ) {
        match job.kind {
            JobKind::Handling | JobKind::ChamberTransfer => {
                self.end_route_job(
                    worker_id,
                    job,
                    condition,
                    was_moving,
                    end_penalty_milli,
                    now,
                );
            }
            JobKind::ManualCheck => {
                manual_check::on_end(
                    self,
                    worker_id,
                    worker_name,
                    job,
                    condition,
                    was_moving,
                    end_penalty_milli,
                    now,
                );
            }
            JobKind::UnboundWork => {
                unbound_work::on_end(
                    self,
                    worker_id,
                    worker_name,
                    job,
                    condition,
                    was_moving,
                    end_penalty_milli,
                    now,
                );
            }
            JobKind::AutonomousSetup => {
                autonomous_setup::on_end(
                    self,
                    worker_id,
                    worker_name,
                    job,
                    condition,
                    was_moving,
                    now,
                );
            }
            JobKind::SampleLoad => {
                sample_load::on_end(
                    self,
                    worker_id,
                    worker_name,
                    job,
                    condition,
                    was_moving,
                    now,
                );
            }
            JobKind::BatchSetupLoad => {
                batch_load::on_end(
                    self,
                    worker_id,
                    worker_name,
                    job,
                    condition,
                    was_moving,
                    now,
                );
            }
            JobKind::SampleUnloadReturn => {
                sample_unload::on_end(
                    self,
                    worker_id,
                    worker_name,
                    job,
                    condition,
                    was_moving,
                    end_penalty_milli,
                    now,
                );
            }
            JobKind::SafeReturn => {
                safe_return::on_end(
                    self,
                    worker_id,
                    worker_name,
                    job,
                    condition,
                    was_moving,
                    now,
                );
            }
        }
    }

    fn end_route_job(
        &mut self,
        worker_id: WorkerId,
        job: Job,
        condition: JobCondition,
        was_moving: bool,
        end_penalty_milli: i64,
        now: SimTick,
    ) {
        let job_id = job.id;
        let start_tick = job.start_tick;
        let walk_ticks = job.walk_ticks;
        let task_id = self.wf_job_task(job_id);
        physical_sample::on_end(self, worker_id, job, condition, was_moving, now);
        if let Some(tid) = task_id
            && condition != JobCondition::Succeeded
            && let Some(rec) = self.cancellations.last_mut()
        {
            rec.task_id = Some(tid);
        }
        if self.has_workflow() {
            self.finish_route_leg(
                job_id,
                start_tick,
                walk_ticks,
                condition,
                end_penalty_milli,
                now,
            );
        }
    }

    pub(super) fn release_job_reagent_reservations(&mut self, job: &mut Job) {
        for item in std::mem::take(&mut job.lease.reserved_reagents) {
            if item.amount > 0
                && let Some(reag) = self.reagents.get_mut(&item.reagent_id)
            {
                reag.try_release_reservation(item.amount)
                    .expect("valid typed reagent reservation on release");
            }
        }
    }

    pub(in crate::world) fn settle_workflow_launch_toils(
        &mut self,
        w_idx: usize,
        now: SimTick,
    ) -> Option<JobCondition> {
        let mut out = super::physical_step::PhysicalStepOutcome::default();
        let cond = self.settle_instant_and_zero_walk_toils_with(w_idx, now, &mut out);
        let _ = self.apply_worker_physical_outcome(&mut out, now);
        cond
    }
}

fn separate_changeover(toils: &mut Vec<Toil>, label: &str, extra: u64) {
    if extra == 0 {
        return;
    }
    if let Some(i) = toils.iter().position(|t| t.debug_name == label) {
        let mut change = toils[i].clone();
        change.debug_name = "changeover".into();
        change.action = ToilAction::None;
        change.default_duration = extra;
        toils[i].default_duration = toils[i].default_duration.saturating_sub(extra);
        toils.insert(i, change);
    }
}
