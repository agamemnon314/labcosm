use super::{TaskGraph, TaskNode};
use crate::TaskId;

impl TaskGraph {
    pub(crate) fn save_resume_credit(&mut self, idx: usize, credit: Option<u16>) {
        if let (
            TaskNode::Atomic {
                resume_credit_permille,
                ..
            },
            Some(credit),
        ) = (&mut self.nodes[idx], credit)
        {
            *resume_credit_permille = credit;
        }
    }
    pub(crate) fn take_resume_credit(&mut self, task: TaskId) -> u16 {
        let Some(i) = self.index_of(task) else {
            return 0;
        };
        match &mut self.nodes[i] {
            TaskNode::Atomic {
                resume_credit_permille,
                ..
            } => std::mem::take(resume_credit_permille),
            _ => 0,
        }
    }
}
