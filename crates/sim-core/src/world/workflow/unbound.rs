use super::super::World;
use crate::task::precedence::{GateOutcome, eval_end_gates};
use crate::{CompletionRecord, JobId, SimTick, WorkerId};
impl World {
    pub(in crate::world) fn tick_unattended_unbound(&mut self, now: SimTick) -> bool {
        let mut progressed = false;
        let mut finished = Vec::new();
        for (i, run) in self
            .expect_wf_mut()
            .unattended_unbound
            .iter_mut()
            .enumerate()
        {
            if now <= run.started_tick || run.ticks_remaining == 0 {
                continue;
            }
            run.ticks_remaining = run.ticks_remaining.saturating_sub(1);
            if run.ticks_remaining == 0 {
                finished.push(i);
            }
        }
        for i in finished.into_iter().rev() {
            let mut run = self.expect_wf_mut().unattended_unbound.remove(i);
            let Some(t_idx) = self.expect_wf().tasks.index_of(run.task_id) else {
                continue;
            };
            let products = std::mem::take(&mut run.products);
            self.apply_products(&products, now);
            if let crate::EnvironmentImpact::SanitizesRoom(room) = run.environment_impact {
                self.sanitize_with_receipt(room, &products.receipt, now);
                run.environment_impact = crate::EnvironmentImpact::Neutral;
            }
            match eval_end_gates(&self.expect_wf().tasks, run.task_id, now) {
                GateOutcome::Open { soft_penalty_milli } => {
                    self.expect_wf_mut().tasks.mark_completed(
                        t_idx,
                        WorkerId(0),
                        JobId(0),
                        soft_penalty_milli,
                        now,
                    );
                    self.completions.push(CompletionRecord {
                        job_id: JobId(0),
                        task_id: Some(run.task_id),
                        worker_id: WorkerId(0),
                        station_id: None,
                        start_tick: run.started_tick,
                        completed_tick: now,
                        walk_ticks: 0,
                        duration_ticks: run.total_ticks,
                        auto_ticks: run.total_ticks,
                    });
                    progressed = true;
                }
                GateOutcome::Wait(_) => {
                    let wf = self.expect_wf_mut();
                    wf.unattended_unbound.push(run);
                    wf.tasks.mark_holding_end_gate(t_idx, None, None, None, now);
                }
                GateOutcome::HardExpired { predecessor, kind } => {
                    self.expect_wf_mut()
                        .tasks
                        .mark_expired(t_idx, predecessor, kind, now);
                    progressed = true;
                }
            }
        }
        progressed
    }
}
