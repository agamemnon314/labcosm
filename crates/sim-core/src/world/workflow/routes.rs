use super::super::{CommandOutcome, PhysicalAction, World};
use crate::{
    CompletionRecord, JobCondition, JobId, ProcessStage, SampleId, SampleLocation, SimTick,
    StationId, TaskId, WorkerId,
};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Route {
    task: TaskId,
    worker: WorkerId,
    station: StationId,
    sample: SampleId,
    returning: bool,
    remaining: VecDeque<PhysicalAction>,
}

impl World {
    // Timed slot transfers are individual physical commands. Older instant-transfer
    // scenarios and composite reagent pickups keep their existing toil compiler.
    pub(in crate::world) fn begin_sample_route(
        &mut self,
        w: usize,
        station: StationId,
        task: TaskId,
        sample: SampleId,
        returning: bool,
    ) -> Option<(JobId, SimTick)> {
        use PhysicalAction::*;
        let st = &self.stations[self.station_idx(station)?];
        st.physical_mode?;
        let state = &self.samples[self.sample_idx(sample)?];
        let slot_id = if returning {
            state.home_slot
        } else if let SampleLocation::StorageSlot { slot_id } = state.location {
            slot_id
        } else {
            return None;
        };
        let home = self.storage_slots[self.slot_idx(slot_id)?].interaction_pos;
        let worker_id = self.workers[w].id;
        let sample_id = sample;
        let station_id = station;
        let (first, second, from, to) = if returning {
            (
                UnloadChamber {
                    worker_id,
                    station_id,
                    sample_id,
                },
                PlaceSample {
                    worker_id,
                    slot_id,
                    sample_id,
                },
                st.interaction_pos,
                home,
            )
        } else {
            (
                PickupSample {
                    worker_id,
                    slot_id,
                    sample_id,
                },
                LoadChamber {
                    worker_id,
                    station_id,
                    sample_id,
                },
                home,
                st.interaction_pos,
            )
        };
        let mut remaining = VecDeque::new();
        if self.workers[w].pos != from {
            remaining.push_back(MoveWorker {
                worker_id,
                destination: from,
            });
        }
        remaining.push_back(first);
        if from != to {
            remaining.push_back(MoveWorker {
                worker_id,
                destination: to,
            });
        }
        remaining.push_back(second);
        self.dispatch_leg(Route {
            task,
            worker: worker_id,
            station,
            sample,
            returning,
            remaining,
        })
    }

    fn dispatch_leg(&mut self, mut route: Route) -> Option<(JobId, SimTick)> {
        let action = route.remaining.pop_front()?;
        let outcome = self.submit_action_for(action, Some(route.task));
        let CommandOutcome::Accepted {
            job_id,
            expected_end_tick,
            ..
        } = outcome
        else {
            return None;
        };
        self.workflow.routes.insert(job_id, route);
        Some((job_id, expected_end_tick))
    }

    pub(in crate::world) fn finish_route_leg(
        &mut self,
        id: JobId,
        condition: JobCondition,
        now: SimTick,
    ) {
        let Some(route) = self.workflow.routes.remove(&id) else {
            return;
        };
        let Route {
            task,
            station,
            worker,
            sample,
            returning,
            ..
        } = route;
        let i = self.tasks.index_of(task).expect("route task");
        if condition != JobCondition::Succeeded {
            self.tasks.mark_cancelled(i, now);
            return;
        }
        if !route.remaining.is_empty() {
            if let Some((next, _)) = self.dispatch_leg(route) {
                if !self.cancellation_requested(task) {
                    self.tasks.continue_action(i, id, next);
                }
            } else {
                self.recover_route(i, worker, sample, now);
            }
        } else if returning {
            self.finish_return_route(i, task, id, worker, station, now);
        } else {
            let Some(p) = self.process(station) else {
                self.recover_route(i, worker, sample, now);
                return;
            };
            let (pid, stage, remaining) = (p.id, p.stage, p.ticks_remaining);
            if stage == ProcessStage::Loaded {
                let started = self.submit_action_for(
                    PhysicalAction::StartProcess {
                        station_id: station,
                        process_id: pid,
                    },
                    Some(task),
                );
                if !matches!(started, CommandOutcome::ProcessStarted { .. }) {
                    self.tasks
                        .request_cancel(i, crate::CancelStage::AwaitingUnloadForCancel);
                    return;
                }
            }
            self.tasks.mark_autonomous(
                i,
                worker,
                id,
                Some(station),
                now,
                SimTick(now.0.saturating_add(remaining)),
            );
        }
    }

    fn finish_return_route(
        &mut self,
        i: usize,
        task: TaskId,
        job: JobId,
        worker: WorkerId,
        station: StationId,
        now: SimTick,
    ) {
        if self.cancellation_requested(task) {
            self.tasks.mark_cancelled(i, now);
            return;
        }
        let mode = self.stations[self.station_idx(station).expect("route station")]
            .physical_mode
            .expect("route mode");
        let start_tick = match self.tasks.get(i) {
            crate::TaskNode::Atomic { created_tick, .. } => *created_tick,
            _ => now,
        };
        self.commit_task_produces(Some(task), now);
        self.tasks.mark_completed(i, worker, job, 0, now);
        self.completions.push(CompletionRecord {
            task_id: Some(task),
            job_id: job,
            worker_id: worker,
            station_id: Some(station),
            start_tick,
            completed_tick: now,
            walk_ticks: 0,
            duration_ticks: mode.load_ticks,
            auto_ticks: mode.auto_ticks,
        });
    }

    fn recover_route(&mut self, i: usize, worker: WorkerId, sample: SampleId, now: SimTick) {
        if self.samples.iter().any(|s| {
            s.id == sample && s.location == (SampleLocation::CarriedBy { worker_id: worker })
        }) {
            let w = self.worker_idx(worker).expect("route worker");
            super::super::jobs::safe_return::launch(self, i, w, now);
        } else {
            self.tasks.mark_cancelled(i, now);
        }
    }

    pub(in crate::world) fn cancel_sample_route(
        &mut self,
        i: usize,
        w: usize,
        task: TaskId,
        job: JobId,
        now: SimTick,
    ) -> CommandOutcome {
        if let Some(route) = self.workflow.routes.get(&job) {
            if route.returning {
                self.tasks
                    .request_cancel(i, crate::CancelStage::SafeUnloadAndReturn);
            } else if self.samples.iter().any(|s| {
                s.id == route.sample
                    && s.location
                        == (SampleLocation::CarriedBy {
                            worker_id: route.worker,
                        })
            }) {
                self.workflow.routes.remove(&job);
                super::super::jobs::safe_return::launch(self, i, w, now);
            } else {
                self.cleanup_current_job(w, JobCondition::InterruptForced, now);
                return CommandOutcome::Cancelled {
                    task_id: Some(task),
                    job_id: Some(job),
                    cancelled_tick: now,
                };
            }
        }
        CommandOutcome::CancelRequested {
            task_id: task,
            current_tick: now,
        }
    }

    pub(in crate::world) fn validate_routes(&self) -> Result<(), String> {
        for w in &self.workers {
            let Some(job) = &w.cur_job else { continue };
            if job.task_id.is_some()
                && job.kind.is_physical_action()
                && !self.workflow.routes.contains_key(&job.id)
            {
                return Err("missing workflow route".into());
            }
            if job.kind.requires_mode() && job.equipment_mode.is_none_or(|m| m.auto_ticks == 0) {
                return Err("missing equipment mode".into());
            }
        }
        for (&id, r) in &self.workflow.routes {
            let Some(job) = self
                .worker_idx(r.worker)
                .and_then(|i| self.workers[i].cur_job.as_ref())
            else {
                return Err("missing route job".into());
            };
            if job.id != id
                || job.task_id != Some(r.task)
                || self.sample_idx(r.sample).is_none()
                || self.station_idx(r.station).is_none()
                || self.tasks.index_of(r.task).is_none()
                || !r.matches_route(self)
            {
                return Err("invalid workflow binding".into());
            }
        }
        Ok(())
    }
}

impl Route {
    fn matches_route(&self, w: &World) -> bool {
        use PhysicalAction::*;
        let Some(si) = w.sample_idx(self.sample) else {
            return false;
        };
        let Some(st) = w.station_idx(self.station) else {
            return false;
        };
        let home = w.samples[si].home_slot;
        let Some(slot) = w.slot_idx(home) else {
            return false;
        };
        let to = if self.returning {
            w.storage_slots[slot].interaction_pos
        } else {
            w.stations[st].interaction_pos
        };
        self.remaining.len() <= 3
            && self.remaining.iter().all(|a| match *a {
                MoveWorker {
                    worker_id,
                    destination,
                } => worker_id == self.worker && destination == to,
                PickupSample {
                    worker_id,
                    sample_id,
                    slot_id,
                } => {
                    !self.returning
                        && worker_id == self.worker
                        && sample_id == self.sample
                        && w.slot_idx(slot_id).is_some()
                }
                PlaceSample {
                    worker_id,
                    sample_id,
                    slot_id,
                } => {
                    self.returning
                        && worker_id == self.worker
                        && sample_id == self.sample
                        && slot_id == home
                }
                LoadChamber {
                    worker_id,
                    sample_id,
                    station_id,
                } => {
                    !self.returning
                        && worker_id == self.worker
                        && sample_id == self.sample
                        && station_id == self.station
                }
                UnloadChamber {
                    worker_id,
                    sample_id,
                    station_id,
                } => {
                    self.returning
                        && worker_id == self.worker
                        && sample_id == self.sample
                        && station_id == self.station
                }
                StartProcess { .. } => false,
            })
    }
}
