use super::State;
pub(super) use sim_operations::strategy::*;

impl State {
    pub fn policy(&self) -> Policy {
        self.study
            .as_ref()
            .and_then(|s| s.policy)
            .unwrap_or_default()
    }
}
