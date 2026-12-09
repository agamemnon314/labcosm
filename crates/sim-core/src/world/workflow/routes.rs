use super::super::{CommandOutcome, PhysicalAction, World};
use crate::{
    CompletionRecord, JobCondition, JobId, ProcessStage, SampleId, SampleLocation, SimTick,
    StationId, TaskId, WorkerId,
};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Route {
    pub(super) task: TaskId,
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
        if !returning {
            st.physical_mode?;
        }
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
                self.sample_process(sample_id).map_or(
                    UnloadChamber {
                        worker_id,
                        station_id,
                        sample_id,
                    },
                    |process_id| TakeFromRun {
                        worker_id,
                        station_id,
                        sample_id,
                        process_id,
                    },
                ),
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

    pub(super) fn yield_return_walk(&mut self, task: TaskId, station: StationId, sample: SampleId) {
        let Some((&job, r)) = self.workflow.routes.iter().find(|(_, r)| {
            r.task == task
                && r.returning
                && r.remaining.front().is_some_and(|a| {
                    matches!(
                        a,
                        PhysicalAction::UnloadChamber { .. } | PhysicalAction::TakeFromRun { .. }
                    )
                })
        }) else {
            return;
        };
        let w = self.worker_idx(r.worker).expect("route worker");
        self.workflow.routes.remove(&job);
        self.release_worker_job_without_task_mutation(w);
        if !self.cancellation_requested(task) {
            let i = self.tasks.index_of(task).unwrap();
            let now = self.now_tick();
            self.tasks.mark_awaiting_unload(i, station, sample, now);
        }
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
        penalty: i64,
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
            self.workflow.timings.remove(&task);
            self.tasks.mark_cancelled(i, now);
            return;
        }
        if !route.remaining.is_empty() {
            if let Some((next, _)) = self.dispatch_leg(route) {
                if !self.cancellation_requested(task) {
                    self.tasks.continue_action(i, id, next);
                }
            } else if returning && self.sample_available_to_unload(station, sample) {
                self.tasks
                    .request_cancel(i, crate::CancelStage::AwaitingUnloadForCancel);
            } else {
                self.recover_route(i, worker, sample, now);
            }
        } else if returning {
            self.finish_return_route(&route, id, penalty, now);
        } else {
            let Some(p) = self.process(station) else {
                self.recover_route(i, worker, sample, now);
                return;
            };
            let (pid, stage, remaining) = (p.id, p.stage, p.ticks_remaining);
            if stage == ProcessStage::Loaded {
                let started = self.submit_action_for(
                    PhysicalAction::StartRun {
                        operator: worker,
                        remote: false,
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

    pub(super) fn has_return_route(&self, id: JobId) -> bool {
        self.workflow.routes.get(&id).is_some_and(|r| r.returning)
    }
    pub(in crate::world) fn is_return_commit(&self, id: JobId) -> bool {
        self.has_workflow()
            && self
                .workflow
                .routes
                .get(&id)
                .is_some_and(|r| r.returning && r.remaining.is_empty())
    }
    pub(in crate::world) fn discard_route(&mut self, id: JobId) {
        if let Some(r) = self.workflow.routes.remove(&id) {
            self.workflow.timings.remove(&r.task);
        }
    }

    fn finish_return_route(&mut self, route: &Route, job: JobId, _penalty: i64, now: SimTick) {
        let Route {
            task,
            worker,
            station,
            sample,
            ..
        } = *route;
        let i = self.tasks.index_of(task).expect("linked task");
        let timing = self.workflow.timings.remove(&task).unwrap_or_default();
        if self.reject_compromised_return(i, sample, now) {
            self.discard_settlement(task);
            return;
        }
        if self.cancellation_requested(task) {
            self.discard_settlement(task);
            self.tasks.mark_cancelled(i, now);
            return;
        }
        let mode = self.stations[self.station_idx(station).expect("route station")]
            .physical_mode
            .unwrap_or_else(|| match self.tasks.get(i) {
                crate::TaskNode::Atomic { spec, .. } => self.admitted_mode(
                    task,
                    spec.time.work_ticks,
                    spec.time.auto_ticks,
                    spec.time.unload_ticks,
                ),
                _ => unreachable!("atomic route"),
            });
        let start_tick = match self.tasks.get(i) {
            crate::TaskNode::Atomic { started_tick, .. } => started_tick.unwrap_or(now),
            _ => now,
        };
        self.settle_return(
            CompletionRecord {
                task_id: Some(task),
                job_id: job,
                worker_id: worker,
                station_id: Some(station),
                start_tick,
                completed_tick: now,
                walk_ticks: timing.walk,
                duration_ticks: timing.manual,
                auto_ticks: mode.auto_ticks,
            },
            now,
        );
    }

    fn recover_route(&mut self, i: usize, worker: WorkerId, sample: SampleId, now: SimTick) {
        self.workflow.timings.remove(&self.tasks.get(i).id());
        if self.samples.iter().any(|s| {
            s.id == sample && s.location == (SampleLocation::CarriedBy { worker_id: worker })
        }) {
            let w = self.worker_idx(worker).expect("route worker");
            super::super::jobs::safe_return::launch(self, i, w, now);
        } else {
            self.tasks.mark_cancelled(i, now);
        }
    }

    /// The old operator must not finish a transfer after losing a continuous credential.
    /// Keep physical custody on the equipment and request a qualified recovery operator.
    pub(in crate::world) fn interrupt_unlicensed_unload(
        &mut self,
        w: usize,
        i: usize,
        task: TaskId,
    ) -> bool {
        let Some(job) = self.workers[w].cur_job.as_ref() else {
            return false;
        };
        let sample = if let Some(r) = self.workflow.routes.get(&job.id).filter(|r| r.returning) {
            r.sample
        } else if job.kind.is_unload_return() {
            let Some(sample) = job.primary_sample() else {
                return false;
            };
            sample
        } else {
            return false;
        };
        let id = job.id;
        self.discard_route(id);
        self.release_worker_job_without_task_mutation(w);
        crate::material::Inventory::bind_owner(&mut self.samples, sample, task);
        self.tasks
            .request_cancel(i, crate::CancelStage::AwaitingUnloadForCancel);
        true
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
                self.discard_route(job);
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
                TakeFromRun {
                    worker_id,
                    sample_id,
                    station_id,
                    process_id,
                } => {
                    self.returning
                        && worker_id == self.worker
                        && sample_id == self.sample
                        && station_id == self.station
                        && w.sample_process(sample_id) == Some(process_id)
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
                _ => false,
            })
    }
}
