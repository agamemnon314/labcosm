use super::settlement::Origin;
use crate::World;
use crate::ids::{SampleId, StationId};
use crate::task::{ActiveBatchRun, SampleFlowSpec, TaskNode};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn observe_batch_member(
        &mut self,
        station: StationId,
        batch: &ActiveBatchRun,
        idx: usize,
        now: SimTick,
    ) {
        let member = &batch.members[idx];
        let Some(task) = member.task_ref else {
            return;
        };
        let record = crate::CompletionRecord {
            job_id: batch.setup_job_id,
            task_id: Some(task),
            worker_id: batch.started_by,
            station_id: Some(station),
            start_tick: batch.batch_start_tick,
            completed_tick: now,
            walk_ticks: batch.walk_ticks,
            duration_ticks: batch.setup_ticks,
            auto_ticks: member.total_auto_ticks,
        };
        self.observe_ready(
            Origin::Batch {
                process: batch.id,
                member: batch.member_ordinal(idx),
            },
            member.sample_id,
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
        self.tasks.iter_nodes().any(|n| match n {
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
