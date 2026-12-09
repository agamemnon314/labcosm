//! Decisions before a batch is submitted. Equipment owns all running state.
use crate::SimTick;

pub(crate) fn ready(units: u32, minimum: u32, deadline: Option<SimTick>, now: SimTick) -> bool {
    units > 0 && (units >= minimum || deadline.is_some_and(|t| now >= t))
}
