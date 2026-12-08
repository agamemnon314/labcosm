use crate::scenario::GridPos;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Single-cell-per-tick deterministic movement follower (mirrors `Verse.AI.Pawn_PathFollower`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PawnPather {
    pub moving: bool,
    pub destination: Option<GridPos>,
    pub remaining_steps: VecDeque<GridPos>,
}

impl PawnPather {
    #[must_use]
    pub fn idle() -> Self {
        Self {
            moving: false,
            destination: None,
            remaining_steps: VecDeque::new(),
        }
    }

    pub fn start_path(&mut self, dest: GridPos, steps: Vec<GridPos>) {
        if steps.is_empty() {
            self.stop_dead();
            return;
        }
        self.moving = true;
        self.destination = Some(dest);
        self.remaining_steps = VecDeque::from(steps);
    }

    pub fn stop_dead(&mut self) {
        self.moving = false;
        self.destination = None;
        self.remaining_steps.clear();
    }

    /// Advances movement by 1 cell (`1 tick / cell`).
    /// Returns `true` on the tick when the worker steps onto its final destination cell.
    pub fn pather_tick(&mut self, worker_pos: &mut GridPos) -> bool {
        if !self.moving {
            return false;
        }
        if let Some(next_cell) = self.remaining_steps.pop_front() {
            *worker_pos = next_cell;
        }
        if self.remaining_steps.is_empty() || self.destination == Some(*worker_pos) {
            self.stop_dead();
            return true;
        }
        false
    }
}
