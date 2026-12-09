use crate::material::Inventory;
use crate::task::precedence::{GateOutcome, eval_end_gates};
use crate::{BatchMemberRun, SimTick, StationId, TaskId, TaskStatus, World};

pub(in crate::world) enum BatchRelease {
    Wait,
    Manual,
    Transfer,
}

impl World {
    /// A finished member can remain in the chamber while its order waits for a predecessor.
    pub(in crate::world) fn batch_release_gate(
        &mut self,
        station: StationId,
        member: &mut BatchMemberRun,
        now: SimTick,
        manual: bool,
    ) -> BatchRelease {
        let task = member.task_ref.expect("linked member");
        let idx = self.tasks.index_of(task).expect("valid task");
        let status = self.tasks.get(idx).atomic_status();
        if matches!(
            status,
            Some(TaskStatus::AwaitingUnload { .. } | TaskStatus::InProgress { .. })
        ) {
            return BatchRelease::Wait;
        }
        let cancelling = self.cancellation_requested(task);
        if !cancelling {
            match eval_end_gates(&self.tasks, task, now) {
                GateOutcome::Wait(_) => {
                    if !member.holding_end_gate {
                        self.tasks
                            .mark_holding_end_gate(idx, Some(station), None, None, now);
                        member.holding_end_gate = true;
                    }
                    return BatchRelease::Wait;
                }
                GateOutcome::HardExpired { predecessor, kind } => {
                    self.tasks.mark_expired(idx, predecessor, kind, now);
                    Self::detach_batch_order(&mut self.samples, member);
                    return BatchRelease::Transfer;
                }
                GateOutcome::Open { .. } => {}
            }
        }
        member.holding_end_gate = false;
        if manual && let Some(sample) = member.sample_id {
            if !cancelling {
                self.tasks.mark_awaiting_unload(idx, station, sample, now);
            }
            return BatchRelease::Manual;
        }
        BatchRelease::Transfer
    }

    fn detach_batch_order(
        samples: &mut [crate::material::SampleState],
        member: &mut BatchMemberRun,
    ) {
        member.holding_end_gate = false;
        if let Some(sample) = member.sample_id {
            Inventory::detach_order(samples, sample);
            member.detach_order();
        } else {
            member.released = true;
        }
    }

    pub(in crate::world) fn settle_batch_hold(
        &mut self,
        st: usize,
        task: TaskId,
        detach: bool,
        now: SimTick,
    ) -> bool {
        let Some(m) = self.stations[st].active_batch.as_mut().and_then(|b| {
            b.members
                .iter_mut()
                .find(|m| m.task_ref == Some(task) && m.holding_end_gate)
        }) else {
            return false;
        };
        if detach {
            Self::detach_batch_order(&mut self.samples, m);
        }
        self.release_batch_members(st, now);
        true
    }
}
