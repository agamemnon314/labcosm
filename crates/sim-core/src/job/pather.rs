use crate::scenario::GridPos;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

fn is_zero_u16(v: &u16) -> bool {
    *v == 0
}

/// Deterministic cell-by-cell movement follower with weighted airlock dwell (`S14+`,
/// mirrors `Verse.AI.Pawn_PathFollower.SetupMoveIntoNextCell` + `nextCellCostLeft`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PawnPather {
    pub moving: bool,
    pub destination: Option<GridPos>,
    pub remaining_steps: VecDeque<GridPos>,
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub step_ticks_left: u16,
}

impl PawnPather {
    #[must_use]
    pub fn idle() -> Self {
        Self {
            moving: false,
            destination: None,
            remaining_steps: VecDeque::new(),
            step_ticks_left: 0,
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
        self.step_ticks_left = 0;
    }

    pub fn stop_dead(&mut self) {
        self.moving = false;
        self.destination = None;
        self.remaining_steps.clear();
        self.step_ticks_left = 0;
    }

    /// Advances movement by 1 tick using uniform 1-tick/cell cost.
    pub fn pather_tick(&mut self, worker_pos: &mut GridPos) -> bool {
        self.pather_tick_with_cost(worker_pos, |_| 1)
    }

    /// Advances movement by 1 tick, spending `cost_of(cell)` ticks when entering a weighted door/airlock cell.
    /// Returns `true` on the tick when the worker finishes dwelling on its final destination cell.
    pub fn pather_tick_with_cost(
        &mut self,
        worker_pos: &mut GridPos,
        mut cost_of: impl FnMut(GridPos) -> u16,
    ) -> bool {
        if !self.moving {
            return false;
        }
        if self.step_ticks_left > 0 {
            self.step_ticks_left -= 1;
            if self.step_ticks_left == 0
                && (self.remaining_steps.is_empty() || self.destination == Some(*worker_pos))
            {
                self.stop_dead();
                return true;
            }
            return false;
        }
        if let Some(next_cell) = self.remaining_steps.pop_front() {
            *worker_pos = next_cell;
            let cost = cost_of(next_cell).max(1);
            if cost > 1 {
                self.step_ticks_left = cost - 1;
                return false;
            }
        }
        if self.remaining_steps.is_empty() || self.destination == Some(*worker_pos) {
            self.stop_dead();
            return true;
        }
        false
    }
}
