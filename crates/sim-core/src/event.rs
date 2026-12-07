use crate::ids::{AssignmentId, MaterialId, OperationId, StationId, WorkerId};
use crate::time::SimTime;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub const MAX_SYNC_CHAIN_STEPS: usize = 10_000;

/// Event phase within the same simulation millisecond.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum EventPhase {
    /// Physical world transitions (movement step arrival, operation completion, auto-repair).
    WorldChange = 0,
    /// Coalesced work discovery and dispatch wakeup.
    Dispatch = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EventPayload {
    WorkerStepArrived {
        worker_id: WorkerId,
        assignment_id: AssignmentId,
        motion_generation: u64,
        toil_index: usize,
        path_index: usize,
    },
    OperationCompleted {
        operation_id: OperationId,
        generation: u64,
    },
    StationAutoRepaired {
        station_id: StationId,
        repair_generation: u64,
    },
    MaterialDelivered {
        material_id: MaterialId,
        quantity: u64,
        is_policy_auto: bool,
    },
    ScheduledIncident {
        index: usize,
    },
    ReturnToWorkExpired {
        worker_id: WorkerId,
        until_ms: SimTime,
    },
    CalendarTick,
    DispatchWakeup,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledEvent {
    pub time_ms: SimTime,
    pub phase: EventPhase,
    pub event_sequence: u64,
    pub payload: EventPayload,
}

impl ScheduledEvent {
    pub fn sort_key(&self) -> (SimTime, EventPhase, u64) {
        (self.time_ms, self.phase, self.event_sequence)
    }
}

impl Ord for ScheduledEvent {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.sort_key().cmp(&other.sort_key())
    }
}

impl PartialOrd for ScheduledEvent {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Deterministic min-heap event queue keyed by `(time_ms, phase, event_sequence)`.
#[derive(Clone, Debug, Default)]
pub struct EventQueue {
    heap: BinaryHeap<Reverse<ScheduledEvent>>,
}

impl EventQueue {
    pub fn new() -> Self {
        Self {
            heap: BinaryHeap::new(),
        }
    }

    pub fn push(&mut self, event: ScheduledEvent) {
        self.heap.push(Reverse(event));
    }

    pub fn peek(&self) -> Option<&ScheduledEvent> {
        self.heap.peek().map(|r| &r.0)
    }

    pub fn pop(&mut self) -> Option<ScheduledEvent> {
        self.heap.pop().map(|r| r.0)
    }

    pub fn len(&self) -> usize {
        self.heap.len()
    }

    pub fn is_empty(&self) -> bool {
        self.heap.is_empty()
    }

    pub fn to_sorted_vec(&self) -> Vec<ScheduledEvent> {
        let mut items: Vec<ScheduledEvent> = self.heap.iter().map(|r| r.0.clone()).collect();
        items.sort();
        items
    }

    pub fn from_sorted_vec(events: Vec<ScheduledEvent>) -> Self {
        let mut heap = BinaryHeap::with_capacity(events.len());
        for ev in events {
            heap.push(Reverse(ev));
        }
        Self { heap }
    }
}
