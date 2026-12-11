use super::World;
use crate::job::{JobKind, TOIL_BATCH_RUN};
use crate::material::Inventory;
use crate::{
    BatchMemberRun, BatchProcessMode, BatchProcessRun, CommandOutcome, EnvironmentImpact, Job,
    JobCondition, JobDriver, JobLease, PhysicalEventKind, SimTick, StartTrigger, StationId, Toil,
    ToilAction, ToilCompleteMode, WorkerId,
};

impl World {
    pub(in crate::world) fn load_carried_batch(
        &mut self,
        station: StationId,
        worker: WorkerId,
        now: SimTick,
    ) -> CommandOutcome {
        let ids = Inventory::carried_samples_of(&self.samples, worker);
        self.load_selected_batch(station, worker, now, ids)
    }
    pub(in crate::world) fn load_selected_batch(
        &mut self,
        station: StationId,
        worker: WorkerId,
        now: SimTick,
        samples: Vec<crate::SampleId>,
    ) -> CommandOutcome {
        let w = self.worker_idx(worker).expect("checked operator");
        let st = &self.stations[self.station_idx(station).expect("checked station")];
        let mode = st.physical_mode.expect("checked mode");
        let duration = mode.load_ticks;
        let id = self.ids.alloc_job_id();
        assert!(self.reservations.reserve(station, worker, id, None, now));
        for &sample in &samples {
            Inventory::claim_for_job(&mut self.samples, sample, id);
        }
        let job = Job {
            bench: None,
            finish: Default::default(),
            id,
            kind: JobKind::BatchSetupLoad,
            target_station: Some(station),
            walk_ticks: 0,
            duration_ticks: duration,
            start_tick: now,
            environment_impact: EnvironmentImpact::ShedsParticles,
            equipment_mode: Some(mode),
            lease: JobLease {
                station: Some(station),
                samples,
                attention_permille: 1000,
                ..Default::default()
            },
        };
        let delay = Toil {
            debug_name: TOIL_BATCH_RUN.into(),
            complete_mode: ToilCompleteMode::Delay,
            default_duration: duration,
            target_station: Some(station),
            target_pos: Some(self.workers[w].pos),
            action: ToilAction::None,
        };
        self.workers[w].cur_driver =
            Some(JobDriver::start(&job, vec![delay]).with_operation(st.equipment.operation));
        self.workers[w].cur_job = Some(job);
        CommandOutcome::Accepted {
            job_id: id,
            start_tick: now,
            expected_end_tick: SimTick(
                now.0
                    .saturating_add(self.workers[w].training.load_duration(duration)),
            ),
        }
    }
    pub(in crate::world) fn finish_direct_batch(
        &mut self,
        worker: WorkerId,
        job: &Job,
        condition: JobCondition,
        now: SimTick,
    ) -> Vec<crate::SampleId> {
        let station = job.target_station.expect("batch target");
        let i = self.station_idx(station).expect("batch station");
        let mode = job.equipment_mode.expect("batch mode");
        if condition != JobCondition::Succeeded {
            for &sample in &job.lease.samples {
                let receipt = self.custody_receipt(sample, worker).expect("picked up");
                Inventory::claim_for_job(&mut self.samples, sample, receipt);
            }
            return Vec::new();
        }
        let members = job
            .lease
            .samples
            .iter()
            .map(|&sample| {
                Inventory::load_into_station(&mut self.samples, sample, station);
                BatchMemberRun {
                    products: Default::default(),
                    units: 1,
                    sample_id: Some(sample),
                    total_auto_ticks: mode.auto_ticks,
                    ticks_remaining: mode.auto_ticks,
                    released: false,
                    available_in_chamber: false,
                }
            })
            .collect::<Vec<_>>();
        let process = self.ids.alloc_process_id();
        Inventory::handoff_to_batch(&mut self.samples, station, process);
        let kind = self.stations[i].batch_spec.mode;
        let ticks = if matches!(kind, BatchProcessMode::SerialBatch { .. }) {
            mode.auto_ticks.saturating_mul(members.len() as u64)
        } else {
            mode.auto_ticks
        };
        let awaiting_start = mode.start_trigger == StartTrigger::ExplicitStart;

        self.stations[i].active_batch = Some(BatchProcessRun {
            member_ordinals: Vec::new(),
            operation: self.stations[i].equipment.operation,
            id: process,
            awaiting_start,
            mode: kind,
            family_id: mode.family_id,
            started_by: worker,
            setup_job_id: job.id,
            batch_start_tick: job.start_tick,
            auto_start_tick: now,
            walk_ticks: 0,
            setup_ticks: job.duration_ticks,
            cur_member_idx: 0,
            ticks_remaining: ticks,
            total_auto_ticks: ticks,
            members,
        });
        self.physical_events
            .push(now, PhysicalEventKind::BatchLoaded { station, process });
        if !awaiting_start {
            self.physical_events
                .push(now, PhysicalEventKind::BatchStarted { station, process });
        }
        job.lease.samples.clone()
    }
}
