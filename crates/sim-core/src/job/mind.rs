use crate::time::SimTick;

/// Minimum utility lead required to suspend an active `PreemptResume` task.
pub const PREEMPT_HYSTERESIS: i64 = 5_000;

/// Baseline utility awarded to unloading an occupied station output slot.
pub const UNLOAD_UTILITY: i64 = 20_000;

/// Attention budget (in permille) consumed by a normal `AwaitingUnload` sample return job.
pub const UNLOAD_ATTENTION_PERMILLE: u16 = 200;

/// Pure deterministic integer utility inputs for ranking ready tasks (`S11.3+`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UtilityEvalInput {
    pub priority: i32,
    pub now: SimTick,
    pub remaining_duration: u64,
    pub due_tick: Option<SimTick>,
    pub tightest_window_slack: Option<i64>,
    pub is_active_cip: bool,
    pub unblocks_station_output: bool,
    pub batch_member_count: usize,
}

/// Deterministic pure-integer utility scorer. Returns `0` for uniform legacy `S1–S10` tasks
/// so equal-priority legacy workloads preserve exact `TaskId` FIFO order.
#[must_use]
pub fn score_task_utility(inp: &UtilityEvalInput) -> i64 {
    let mut score = i64::from(inp.priority).saturating_mul(10_000);
    if let Some(due) = inp.due_tick {
        let projected_end = inp.now.0.saturating_add(inp.remaining_duration) as i64;
        let slack = (due.0 as i64).saturating_sub(projected_end);
        let due_bonus = if slack <= 0 {
            25_000i64.saturating_add((-slack).min(1_000).saturating_mul(100))
        } else if slack <= 20 {
            (21 - slack).saturating_mul(1_000)
        } else {
            100
        };
        score = score.saturating_add(due_bonus);
    }
    if let Some(w_slack) = inp.tightest_window_slack {
        let win_bonus = if w_slack <= 0 {
            30_000
        } else if w_slack <= 20 {
            (21 - w_slack).saturating_mul(1_200)
        } else {
            0
        };
        score = score.saturating_add(win_bonus);
    }
    if inp.is_active_cip {
        score = score.saturating_add(12_000);
    }
    if inp.unblocks_station_output {
        score = score.saturating_add(8_000);
    }
    if inp.batch_member_count > 1 {
        let extra = (inp.batch_member_count - 1) as i64;
        score = score.saturating_add(extra.saturating_mul(4_000));
    }
    score
}
