use super::settlement::Origin;
use crate::World;
use crate::ids::{ProcessId, SampleId, StationId};
use crate::task::{SampleFlowSpec, TaskNode};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn observe_batch_member_by_binding(
        &mut self,
        station: StationId,
        process_id: ProcessId,
        member_ordinal: usize,
        now: SimTick,
    ) {
        let record_info = {
            let Some(batch) = self.expect_wf().batch_bindings.get(&process_id) else {
                return;
            };
            let Some(member) = batch.members.get(&member_ordinal) else {
                return;
            };
            (
                member.task_id,
                member.sample_id,
                crate::CompletionRecord {
                    job_id: batch.setup_job_id,
                    task_id: Some(member.task_id),
                    worker_id: batch.started_by,
                    station_id: Some(station),
                    start_tick: batch.batch_start_tick,
                    completed_tick: now,
                    walk_ticks: batch.walk_ticks,
                    duration_ticks: batch.setup_ticks,
                    auto_ticks: member.total_auto_ticks,
                },
            )
        };
        let (_, sample_id, record) = record_info;
        self.observe_ready(
            Origin::Batch {
                process: process_id,
                member: member_ordinal,
            },
            sample_id,
            record,
            now,
        );
    }

    pub(in crate::world) fn has_pending_downstream_sample_consumer(
        &self,
        producer: crate::TaskId,
        source_st: StationId,
        smp_id: SampleId,
    ) -> bool {
        self.expect_wf().tasks.iter_nodes().any(|n| match n {
            TaskNode::Atomic { spec, .. }
                if !n.is_terminal()
                    && n.id() != producer
                    && self.accepts_producer(n.id(), source_st, smp_id, Some(producer)) =>
            {
                matches!(
                    spec.material.sample_flow,
                    SampleFlowSpec::Single {
                        sample_id,
                        source_station: Some(src),
                        ..
                    } if sample_id == smp_id && src == source_st
                )
            }
            _ => false,
        })
    }
}

impl From<crate::station::batch::MachineRefusal> for crate::TaskBlockReason {
    fn from(reason: crate::station::batch::MachineRefusal) -> Self {
        use crate::station::batch::MachineRefusal as M;
        match reason {
            M::MachineNeedsCip {
                station_id,
                last_family,
            } => Self::MachineNeedsCip {
                station_id,
                last_family,
            },
            M::MachineNeedsChangeover {
                station_id,
                current_family,
                required_family,
            } => Self::MachineNeedsChangeover {
                station_id,
                current_family,
                required_family,
            },
        }
    }
}
