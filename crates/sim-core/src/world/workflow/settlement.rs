use super::super::World;
use crate::task::precedence::{GateOutcome, eval_end_gates};
use crate::{
    CancelStage, CompletionRecord, JobId, PhysicalEventKind as E, ProcessId, SampleId,
    SampleLocation, SimTick, StationId, TaskId, WorkerId,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(super) enum Origin {
    Process(ProcessId),
    Batch { process: ProcessId, member: usize },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Pending {
    source: usize,
    origin: Origin,
    history: usize,
    record: CompletionRecord,
    sample: Option<SampleId>,
    handoff: bool,
    ready: usize,
    delivered: Option<usize>,
    manual: Option<(WorkerId, JobId)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Handoff {
    origin: Origin,
    source: usize,
    ready: usize,
    station: StationId,
    history: usize,
    task: TaskId,
}

impl World {
    pub(super) fn observe_ready(
        &mut self,
        origin: Origin,
        sample: Option<SampleId>,
        record: CompletionRecord,
        now: SimTick,
    ) {
        let task = record.task_id.expect("linked order");
        let station = record.station_id.expect("equipment");
        let i = self.expect_wf().tasks.index_of(task).expect("linked order");
        if self.expect_wf().tasks.get(i).is_terminal() {
            return;
        }
        let event = match origin {
            Origin::Process(process) => E::ProcessPhysicallyCompleted { station, process },
            Origin::Batch { process, member } => E::BatchMemberCompleted {
                station,
                process,
                member,
                sample,
            },
        };
        let Some(source) = self.physical_events().iter().rposition(|e| e.kind == event) else {
            return;
        };
        let handoff = sample.is_some_and(|s| {
            self.workflow_followup(task).is_some()
                || self.has_pending_downstream_sample_consumer(task, station, s)
        });
        let output = sample.is_some_and(|s| {
            self.sample_idx(s).is_some_and(|k| {
                self.samples[k].location
                    == (SampleLocation::StationOutput {
                        station_id: station,
                    })
            })
        });
        let history = sample.and_then(|s| self.sample_idx(s)).map_or(0, |k| {
            self.samples[k].completed_stations.len() + usize::from(!output)
        });
        let ready = sample.map_or(source, |s| {
            self.physical_events()
                .iter()
                .rposition(|e| e.kind == E::OutputAvailable { station, sample: s })
                .expect("physical availability")
        });
        self.expect_wf_mut().adapter.pending.insert(
            task,
            Pending {
                source,
                origin,
                ready,
                history,
                record,
                sample,
                handoff,
                delivered: None,
                manual: None,
            },
        );
        if self.cancellation_requested(task) {
            if sample.is_some() {
                self.expect_wf_mut()
                    .tasks
                    .request_cancel(i, CancelStage::AwaitingUnloadForCancel);
            } else {
                self.discard_settlement(task);
                self.expect_wf_mut().tasks.mark_cancelled(i, now);
            }
            return;
        }
        if let GateOutcome::HardExpired { predecessor, kind } =
            eval_end_gates(&self.expect_wf().tasks, task, now)
        {
            self.discard_settlement(task);
            self.expect_wf_mut()
                .tasks
                .mark_expired(i, predecessor, kind, now);
            return;
        }
        if output
            && handoff
            && let Some(s) = sample
        {
            self.wf_clear_sample_task_matching(s, Some(task));
        }
        if let Some(s) = sample
            && !(output && handoff)
        {
            self.expect_wf_mut()
                .tasks
                .mark_awaiting_unload(i, station, s, now);
            let name = &self.stations[self.station_idx(station).expect("station")].name;
            let location = if output { "输出位" } else { "腔内" };
            if matches!(origin, Origin::Process(_)) {
                self.logs.record(
                    now,
                    "sample_ready",
                    format!("[{task}] {name} 运行结束，{s} 停留{location}等待取回（设备保持占位）"),
                );
            }
            return;
        }
        self.settle_delivery(task, now);
    }

    fn settle_delivery(&mut self, task: TaskId, now: SimTick) {
        let i = self.expect_wf().tasks.index_of(task).expect("order");
        if let Some(sample) = self.expect_wf().adapter.pending[&task].sample
            && self.reject_compromised_return(i, sample, now)
        {
            self.discard_settlement(task);
            return;
        }
        let p = &self.expect_wf().adapter.pending[&task];
        let proof = if let Some(sample) = p.sample
            && self.sample_idx(sample).is_some_and(|i| {
                matches!(self.samples[i].location, SampleLocation::StorageSlot { .. })
            }) {
            self.physical_events()
                .iter()
                .rposition(|e| {
                    matches!(e.kind,E::SamplePlaced{sample:s,..} if s==sample) && e.tick == now
                })
                .expect("actual placement")
        } else {
            p.ready
        };
        let p = self
            .expect_wf_mut()
            .adapter
            .pending
            .get_mut(&task)
            .expect("pending order");
        p.delivered = Some(proof);
        let station = p.record.station_id;
        match eval_end_gates(&self.expect_wf().tasks, task, now) {
            GateOutcome::Wait(_) => self
                .expect_wf_mut()
                .tasks
                .mark_holding_end_gate(i, station, None, None, now),
            GateOutcome::HardExpired { predecessor, kind } => {
                self.discard_settlement(task);
                self.expect_wf_mut()
                    .tasks
                    .mark_expired(i, predecessor, kind, now);
            }
            GateOutcome::Open { soft_penalty_milli } => {
                self.close_settlement(task, soft_penalty_milli, now)
            }
        }
    }

    pub(in crate::world) fn settle_return(&mut self, record: CompletionRecord, now: SimTick) {
        let task = record.task_id.expect("return order");
        let Some(p) = self.expect_wf_mut().adapter.pending.get_mut(&task) else {
            return;
        };
        p.record = record;
        p.manual = None;
        self.settle_delivery(task, now);
    }

    pub(in crate::world) fn close_settlement(&mut self, task: TaskId, penalty: i64, now: SimTick) {
        let Some(mut p) = self.expect_wf_mut().adapter.pending.remove(&task) else {
            return;
        };
        let station = p.record.station_id.expect("equipment");
        let i = self.expect_wf().tasks.index_of(task).expect("order");
        self.expect_wf_mut().adapter.timings.remove(&task);
        if let Some(sample) = p.sample {
            self.wf_clear_sample_task_matching(sample, Some(task));
            if p.handoff
                && self
                    .expect_wf()
                    .adapter
                    .handoffs
                    .get(&sample)
                    .is_none_or(|h| h.source < p.source)
            {
                self.expect_wf_mut().adapter.handoffs.insert(
                    sample,
                    Handoff {
                        origin: p.origin,
                        source: p.source,
                        ready: p.ready,
                        station,
                        history: p.history,
                        task,
                    },
                );
            }
        }
        self.commit_task_produces(Some(task), now);
        self.expect_wf_mut().tasks.mark_completed(
            i,
            p.record.worker_id,
            p.record.job_id,
            penalty,
            now,
        );
        p.record.completed_tick = now;
        self.completions.push(p.record);
        if let Some(sample) = p.sample
            && let Some(next) = self.workflow_followup(task)
        {
            let name = self.stations[self.station_idx(station).expect("station")]
                .name
                .clone();
            self.enqueue_legacy_followup_step(station, &name, sample, task, &next, now);
        }
    }

    pub(in crate::world) fn discard_settlement(&mut self, task: TaskId) {
        let wf = self.expect_wf_mut();
        wf.adapter.timings.remove(&task);
        let Some(p) = wf.adapter.pending.remove(&task) else {
            return;
        };
        if let Some(sample) = p.sample
            && wf.sample_tasks.get(&sample).copied() == Some(task)
        {
            wf.sample_tasks.remove(&sample);
        }
        wf.process_bindings.retain(|_, b| b.task_id != task);
        for b in wf.batch_bindings.values_mut() {
            b.members.retain(|_, m| m.task_id != task);
        }
        wf.batch_bindings.retain(|_, b| !b.members.is_empty());
    }

    pub(in crate::world) fn has_delivered(&self, task: TaskId, station: StationId) -> bool {
        self.wf().is_some_and(|wf| {
            wf.adapter
                .pending
                .get(&task)
                .is_some_and(|p| p.delivered.is_some() && p.record.station_id == Some(station))
        })
    }

    pub(in crate::world) fn manually_carried(&self, task: TaskId, sample: SampleId) -> bool {
        self.wf().is_some_and(|wf| {
            wf.adapter.pending.get(&task).is_some_and(|p| {
                p.sample == Some(sample)
                    && p.manual
                        .is_some_and(|(w, j)| self.custody_receipt(sample, w) == Some(j))
            })
        })
    }

    /// Reprocessing before a required storage delivery invalidates that delivery.
    pub(in crate::world) fn observe_new_load(&mut self, sample: SampleId, now: SimTick) {
        let Some(wf) = self.wf() else {
            return;
        };
        let old = wf.adapter.pending.iter().find_map(|(&task, p)| {
            (p.sample == Some(sample) && p.manual.is_some() && p.delivered.is_none())
                .then_some(task)
        });
        if let Some(task) = old {
            self.discard_settlement(task);
            let i = self.expect_wf().tasks.index_of(task).expect("order");
            self.expect_wf_mut().tasks.mark_cancelled(i, now);
            self.logs.record(
                now,
                "delivery_interrupted",
                format!("[{task}] {sample} 在归位前进入另一轮加工"),
            );
        }
    }

    pub(in crate::world) fn reserve_manual_unload(&mut self, sample: SampleId, station: StationId) {
        let Some(wf) = self.wf() else {
            return;
        };
        if let Some((&task, _)) = wf.adapter.pending.iter().find(|(_, p)| {
            p.sample == Some(sample)
                && p.record.station_id == Some(station)
                && p.delivered.is_none()
        }) {
            self.yield_return_walk(task, station, sample);
        }
    }

    pub(in crate::world) fn observe_manual_unload(
        &mut self,
        sample: SampleId,
        station: StationId,
        worker: WorkerId,
        job: JobId,
    ) {
        let Some(wf) = self.wf_mut() else {
            return;
        };
        if let Some((_, p)) = wf.adapter.pending.iter_mut().find(|(_, p)| {
            p.sample == Some(sample)
                && p.record.station_id == Some(station)
                && p.delivered.is_none()
        }) {
            p.manual = Some((worker, job));
        }
    }

    pub(in crate::world) fn observe_manual_placement(
        &mut self,
        sample: SampleId,
        worker: WorkerId,
        job: JobId,
        now: SimTick,
    ) {
        let Some(wf) = self.wf() else {
            return;
        };
        let Some((&task, p)) =
            wf.adapter.pending.iter().find(|(_, p)| {
                p.sample == Some(sample) && p.manual.is_some_and(|(w, _)| w == worker)
            })
        else {
            return;
        };
        let mut r = p.record.clone();
        let i = self.expect_wf().tasks.index_of(task).expect("order");
        if self.cancellation_requested(task) || self.reject_compromised_return(i, sample, now) {
            if self.cancellation_requested(task) {
                self.expect_wf_mut().tasks.mark_cancelled(i, now);
            }
            self.discard_settlement(task);
            return;
        }
        r.worker_id = worker;
        r.job_id = job;
        self.settle_return(r, now);
    }

    /// ES predecessors that actually process this sample at this station identify the required run.
    pub(super) fn accepts_producer(
        &self,
        consumer: TaskId,
        station: StationId,
        sample: SampleId,
        producer: Option<TaskId>,
    ) -> bool {
        let mut expected = false;
        for e in self.expect_wf().tasks.incoming_edges(consumer) {
            if e.kind != crate::PrecedenceKind::EndToStart {
                continue;
            }
            let Some(n @ crate::TaskNode::Atomic { spec, .. }) =
                self.expect_wf().tasks.find_node(e.from)
            else {
                continue;
            };
            if n.effective_station() == Some(station)
                && matches!(spec.material.sample_flow,crate::SampleFlowSpec::Single{sample_id,..} if sample_id==sample)
            {
                if producer == Some(e.from) {
                    return true;
                }
                expected = true;
            }
        }
        !expected
    }

    pub(in crate::world) fn check_source_order(
        &self,
        consumer: TaskId,
        spec: &crate::AtomicTaskSpec,
    ) -> Result<(), crate::TaskBlockReason> {
        if let crate::SampleFlowSpec::Single {
            sample_id,
            source_station: Some(station),
            ..
        } = spec.material.sample_flow
        {
            let producer = self
                .expect_wf()
                .adapter
                .handoffs
                .get(&sample_id)
                .filter(|h| h.station == station)
                .map(|h| h.task);
            if !self.accepts_producer(consumer, station, sample_id, producer) {
                return Err(crate::TaskBlockReason::SampleUnavailable { sample_id });
            }
        }
        Ok(())
    }

    pub(in crate::world) fn can_resume_handoff(
        &self,
        sample: SampleId,
        station: StationId,
    ) -> bool {
        let Some(h) = self.expect_wf().adapter.handoffs.get(&sample) else {
            return false;
        };
        self.sample_idx(sample).is_some_and(|s| {
            self.samples[s].completed_stations.len() == h.history
                && self.samples[s].completed_stations.last() == Some(&station)
        }) && station == h.station
    }
}

mod evidence;
