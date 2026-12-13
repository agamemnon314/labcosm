use super::World;
use crate::{
    Command, EnvironmentImpact, EquipmentModeSpec, Job, JobDriver, JobId, JobLease, PhysicalAction,
    PhysicalEventKind, ProcessRun, ProcessStage, SimTick, StationId, ToilAction, ToilCompleteMode,
    WorkerId, WorkerState,
};

impl World {
    /// One live setup job moves from a worker to a single process. Its ID
    /// cannot simultaneously refer to another job, batch or terminal record.
    fn unique_direct_setup(&self, job: JobId) -> bool {
        if job.0 == 0
            || self.wf_job_task(job).is_some()
            || self.completions.iter().any(|c| c.job_id == job)
            || self.cancellations.iter().any(|c| c.job_id == Some(job))
        {
            return false;
        }
        let workers = self
            .workers
            .iter()
            .filter_map(|w| w.cur_job.as_ref().map(|j| j.id));
        let processes = self
            .stations
            .iter()
            .flat_map(|s| {
                [
                    s.autonomous_process.as_ref().map(|p| p.setup_job_id),
                    s.active_batch.as_ref().map(|b| b.setup_job_id),
                ]
            })
            .flatten();
        workers.chain(processes).filter(|id| *id == job).count() == 1
    }

    /// Only accepted commands enter this log. A newer self-check on the same station
    /// supersedes older admissions, even when the same worker returns.
    fn self_check_admission(
        &self,
        station: StationId,
        worker: WorkerId,
        mode: EquipmentModeSpec,
    ) -> Option<SimTick> {
        if mode.load_ticks == 0
            || mode.auto_ticks == 0
            || mode != EquipmentModeSpec::immediate(mode.load_ticks, mode.auto_ticks, 0)
            || !self.stations[self.station_idx(station)?].supports_direct_self_check()
        {
            return None;
        }
        let entry = self.command_log().iter().rev().find(|entry| {
            matches!(entry.command, Command::SubmitAction {
                action: PhysicalAction::SetupSelfCheck { station_id, .. }
            } if station_id == station)
        })?;
        let expected = Command::SubmitAction {
            action: PhysicalAction::SetupSelfCheck {
                operator: worker,
                station_id: station,
                setup_ticks: mode.load_ticks,
                auto_ticks: mode.auto_ticks,
            },
        };
        (entry.command == expected && entry.tick <= self.now_tick()).then_some(entry.tick)
    }

    fn valid_direct_run(&self, station: StationId, run: &ProcessRun) -> bool {
        let Some(admitted) = self.self_check_admission(station, run.started_by, run.mode) else {
            return false;
        };
        let Some(elapsed) = self.now_tick().0.checked_sub(run.auto_start_tick.0) else {
            return false;
        };
        let Some(progress) = run.mode.auto_ticks.checked_sub(run.ticks_remaining) else {
            return false;
        };
        if !self.unique_direct_setup(run.setup_job_id)
            || run.stage != ProcessStage::Running
            || !run.products.is_empty()
            || run.environment_impact != EnvironmentImpact::ShedsParticles
            || run
                .auto_start_tick
                .0
                .checked_sub(admitted.0)
                .and_then(|delay| delay.checked_sub(run.walk_ticks))
                .is_none_or(|delay| delay < run.mode.load_ticks)
            || progress > elapsed
        {
            return false;
        }
        // A sample-free run must have exactly one matching, still-open physical start.
        let mut started = false;
        for event in self.physical_events() {
            match event.kind {
                PhysicalEventKind::ProcessStarted {
                    station: s,
                    process,
                } if process == run.id => {
                    if started || s != station || event.tick != run.auto_start_tick {
                        return false;
                    }
                    started = true;
                }
                // A prior, identical command was already consumed by another
                // process. It cannot authorize a later run on the same station.
                PhysicalEventKind::ProcessStarted { station: s, .. }
                    if s == station && event.tick > admitted =>
                {
                    return false;
                }
                PhysicalEventKind::ProcessPhysicallyCompleted { process, .. }
                | PhysicalEventKind::SampleLoaded { process, .. }
                    if process == run.id =>
                {
                    return false;
                }
                _ => {}
            }
        }
        started
    }

    fn valid_setup_driver(&self, worker: &WorkerState, job: &Job, driver: &JobDriver) -> bool {
        let [walk, setup] = driver.toils.as_slice() else {
            return false;
        };
        let Some(index) = job.target_station.and_then(|id| self.station_idx(id)) else {
            return false;
        };
        let position = self.stations[index].interaction_pos;
        if driver.ended
            || driver.work_credit_permille != 0
            || driver.admitted_operation.is_some()
            || driver.job_id != job.id
            || !self.unique_direct_setup(job.id)
            || driver.start_tick != job.start_tick
            || driver.toil_started_tick < job.start_tick
            || driver.toil_started_tick > self.now_tick()
            || walk.complete_mode != ToilCompleteMode::PatherArrival
            || walk.default_duration != job.walk_ticks
            || setup.complete_mode != ToilCompleteMode::Delay
            || setup.default_duration != job.duration_ticks
            || driver.toils.iter().any(|t| {
                t.target_pos != Some(position)
                    || t.target_station != job.target_station
                    || t.action != ToilAction::None
            })
        {
            return false;
        }
        // A direct setup consumes one work tick per interval. Walking and any
        // waiting before arrival must not count toward that processing time.
        match driver.cur_toil_index {
            Some(0) => {
                worker.pather.moving
                    && worker.pather.destination == Some(position)
                    && driver.toil_started_tick == job.start_tick
                    && driver.ticks_left_this_toil == job.walk_ticks
            }
            Some(1) => {
                !worker.pather.moving
                    && worker.pos == position
                    && driver.toil_started_tick.0 - job.start_tick.0 >= job.walk_ticks
                    && driver.ticks_left_this_toil > 0
                    && driver.ticks_spent_this_toil
                        <= self.now_tick().0 - driver.toil_started_tick.0
                    && driver
                        .ticks_left_this_toil
                        .checked_add(driver.ticks_spent_this_toil)
                        == Some(job.duration_ticks)
            }
            _ => false,
        }
    }

    pub(super) fn validate_direct_self_checks(&self) -> Result<(), String> {
        for worker in &self.workers {
            let Some(job) = &worker.cur_job else { continue };
            if !job.kind.is_setup() || self.wf_job_task(job.id).is_some() {
                continue;
            }
            let admitted = job
                .target_station
                .zip(job.equipment_mode)
                .and_then(|(station, mode)| self.self_check_admission(station, worker.id, mode));
            let lease = JobLease {
                station: job.target_station,
                attention_permille: self.task_attention_permille(None),
                ..JobLease::default()
            };
            if admitted != Some(job.start_tick)
                || job
                    .equipment_mode
                    .is_none_or(|mode| mode.load_ticks != job.duration_ticks)
                || !job.finish.is_empty()
                || job.bench.is_some()
                || job.lease != lease
                || job.environment_impact != EnvironmentImpact::ShedsParticles
                || worker
                    .cur_driver
                    .as_ref()
                    .is_none_or(|driver| !self.valid_setup_driver(worker, job, driver))
            {
                return Err(format!("invalid direct setup on {}", worker.id));
            }
        }
        for station in &self.stations {
            if let Some(run) = &station.autonomous_process
                && run.sample_id.is_none()
                && self.wf_process_task(run.id).is_none()
                && !self.valid_direct_run(station.id, run)
            {
                return Err(format!("invalid direct self-check on {}", station.id));
            }
        }
        Ok(())
    }
}
