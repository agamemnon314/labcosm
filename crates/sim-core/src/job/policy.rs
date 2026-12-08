use super::mind::PREEMPT_HYSTERESIS;
use crate::ids::{TaskId, WorkerId};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;

/// Replaceable central scheduling policy ranking ready candidates and governing preemption (`S11.5 R6`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "policy", rename_all = "snake_case")]
pub enum DispatchPolicy {
    /// Deterministic integer utility scorer with `PREEMPT_HYSTERESIS` protection (`S11.3+` default).
    #[default]
    Utility,
    /// Strict arrival/creation FIFO order (`(created_tick, lead_task_id)`); never preempts running work.
    Fifo,
    /// External solver priority list (`task_order` indices win; unscheduled tasks fall back in FIFO).
    FixedOrder {
        task_order: Vec<TaskId>,
        #[serde(default)]
        allow_preempt: bool,
    },
}

/// Policy-neutral candidate metadata emitted by Layer-1 candidate enumeration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CandidatePolicyMeta {
    pub lead_task_id: TaskId,
    pub member_tasks: Vec<TaskId>,
    pub created_tick: SimTick,
    pub utility_score: i64,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PolicyRankKey {
    Utility {
        neg_utility: Reverse<i64>,
        lead_task_id: TaskId,
    },
    Fifo {
        created_tick: SimTick,
        lead_task_id: TaskId,
    },
    FixedOrder {
        bucket: u8,
        order_idx: usize,
        created_tick: SimTick,
        lead_task_id: TaskId,
    },
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum IncumbentEvictKey {
    Utility {
        utility_score: i64,
        worker_id: WorkerId,
    },
    Fifo {
        rev_created: Reverse<SimTick>,
        rev_task: Reverse<TaskId>,
        worker_id: WorkerId,
    },
    FixedOrder {
        rev_pos: Reverse<usize>,
        rev_task: Reverse<TaskId>,
        worker_id: WorkerId,
    },
}

impl DispatchPolicy {
    #[must_use]
    pub const fn is_default(&self) -> bool {
        matches!(self, Self::Utility)
    }

    #[must_use]
    pub(crate) fn fixed_pos(&self, member_tasks: &[TaskId], lead: TaskId) -> usize {
        let Self::FixedOrder { task_order, .. } = self else {
            return usize::MAX;
        };
        let iter = if member_tasks.is_empty() {
            std::slice::from_ref(&lead).iter()
        } else {
            member_tasks.iter()
        };
        iter.filter_map(|tid| task_order.iter().position(|x| x == tid))
            .min()
            .unwrap_or(usize::MAX)
    }

    #[must_use]
    pub(crate) fn rank_key(&self, meta: &CandidatePolicyMeta) -> PolicyRankKey {
        match self {
            Self::Utility => PolicyRankKey::Utility {
                neg_utility: Reverse(meta.utility_score),
                lead_task_id: meta.lead_task_id,
            },
            Self::Fifo => PolicyRankKey::Fifo {
                created_tick: meta.created_tick,
                lead_task_id: meta.lead_task_id,
            },
            Self::FixedOrder { .. } => {
                let order_idx = self.fixed_pos(&meta.member_tasks, meta.lead_task_id);
                PolicyRankKey::FixedOrder {
                    bucket: u8::from(order_idx == usize::MAX),
                    order_idx,
                    created_tick: meta.created_tick,
                    lead_task_id: meta.lead_task_id,
                }
            }
        }
    }

    #[must_use]
    pub(crate) fn should_preempt(
        &self,
        cand: &CandidatePolicyMeta,
        cur: &CandidatePolicyMeta,
    ) -> bool {
        match self {
            Self::Utility => {
                cand.utility_score > cur.utility_score.saturating_add(PREEMPT_HYSTERESIS)
            }
            Self::Fifo => false,
            Self::FixedOrder { allow_preempt, .. } => {
                *allow_preempt
                    && self.fixed_pos(&cand.member_tasks, cand.lead_task_id)
                        < self.fixed_pos(&cur.member_tasks, cur.lead_task_id)
            }
        }
    }

    #[must_use]
    pub(crate) fn incumbent_evict_key(
        &self,
        worker_id: WorkerId,
        cur: &CandidatePolicyMeta,
    ) -> IncumbentEvictKey {
        match self {
            Self::Utility => IncumbentEvictKey::Utility {
                utility_score: cur.utility_score,
                worker_id,
            },
            Self::Fifo => IncumbentEvictKey::Fifo {
                rev_created: Reverse(cur.created_tick),
                rev_task: Reverse(cur.lead_task_id),
                worker_id,
            },
            Self::FixedOrder { .. } => IncumbentEvictKey::FixedOrder {
                rev_pos: Reverse(self.fixed_pos(&cur.member_tasks, cur.lead_task_id)),
                rev_task: Reverse(cur.lead_task_id),
                worker_id,
            },
        }
    }
}
