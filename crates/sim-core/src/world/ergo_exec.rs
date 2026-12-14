use super::World;
use crate::catalog::{CleanroomGown, RoomZoneKind};
use crate::ids::WorkerId;
use crate::scenario::GridPos;
use crate::time::SimTick;
use crate::worker::FatigueTickOutcome;

impl World {
    pub(super) fn init_workers_ergonomics(&mut self) {
        for w_idx in 0..self.workers.len() {
            let room_kind = self
                .environment
                .room_at(self.workers[w_idx].pos)
                .map(|r| r.kind);
            self.workers[w_idx].init_ergonomics(room_kind);
            if self.workers[w_idx].recovering_fatigue {
                self.dispatch_worker_to_rest_room(w_idx);
            }
        }
    }

    // While crossing a changing room the first room beyond its doors
    // determines the outfit. No destination or public route is rewritten.
    fn gown_zone(&self, worker: usize, cell: GridPos) -> Option<RoomZoneKind> {
        let room = self.environment.room_at(cell)?;
        if room.kind != RoomZoneKind::ChangingRoom {
            return Some(room.kind);
        }
        let next = self.workers[worker]
            .pather
            .remaining_steps
            .iter()
            .filter_map(|&p| self.environment.room_at(p))
            .find(|r| r.kind != RoomZoneKind::ChangingRoom)?;
        Some(if next.kind.required_gown() == CleanroomGown::LabCoat {
            RoomZoneKind::ChangingRoom
        } else {
            next.kind
        })
    }

    pub(super) fn step_worker_pather_with_gowning(&mut self, w_idx: usize, now: SimTick) -> bool {
        let was_dwelling = self.workers[w_idx].pather.step_ticks_left > 0;
        if was_dwelling {
            self.workers[w_idx].tick_gowning_dwell();
        }

        let mut gown_event: Option<(CleanroomGown, CleanroomGown, u16, GridPos)> = None;
        let next_step_preview = if self.workers[w_idx].pather.moving && !was_dwelling {
            self.workers[w_idx].pather.remaining_steps.front().copied()
        } else {
            None
        };
        let extra_gowning = if let Some(next_cell) = next_step_preview
            && let Some(zone) = self.gown_zone(w_idx, next_cell)
            && let Some((old_g, new_g, extra)) = self.workers[w_idx].on_enter_room_gowning(zone)
        {
            gown_event = Some((old_g, new_g, extra, next_cell));
            extra
        } else {
            0
        };

        let arrived = {
            let nav = &self.nav;
            let w = &mut self.workers[w_idx];
            w.pather
                .pather_tick_with_cost(&mut w.pos, |p| nav.cost_at(p).saturating_add(extra_gowning))
        };
        self.workers[w_idx].sync_gowning_with_pather();

        if let Some((old_g, new_g, extra, cell)) = gown_event {
            let w_name = self.workers[w_idx].name.clone();
            self.logs.record(
                now,
                "gown_change",
                format!(
                    "{w_name} 在 ({},{}) 开始更换洁净服：{} -> {}（更衣驻留 {extra}t）",
                    cell.x,
                    cell.y,
                    old_g.label_cn(),
                    new_g.label_cn()
                ),
            );
        }
        arrived
    }

    pub(super) fn step_worker_ergonomics_tick(
        &mut self,
        interval: &super::env_exec::Interval,
        now: SimTick,
    ) -> (bool, Vec<WorkerId>) {
        let mut changed = false;
        let mut started_rest = Vec::new();
        for w_idx in 0..self.workers.len() {
            self.workers[w_idx].sync_gowning_with_pather();
            let in_rest_room = self
                .environment
                .room_at(self.workers[w_idx].pos)
                .is_some_and(|r| r.kind == RoomZoneKind::OfficeRest);
            let (activity, gown, was_resting) = interval.workers[w_idx];
            match self.workers[w_idx].tick_fatigue(now, was_resting, activity, gown) {
                FatigueTickOutcome::StartedRest => {
                    changed = true;
                    let wid = self.workers[w_idx].id;
                    let w_name = self.workers[w_idx].name.clone();
                    let fat = self.workers[w_idx].fatigue_permille;
                    let rest_t = self.workers[w_idx].rest_threshold_permille();
                    started_rest.push(wid);
                    self.logs.record(
                        now,
                        "fatigue_rest_start",
                        format!(
                            "{w_name} 疲劳达 {fat}‰（阈值 {rest_t}‰），暂停派工并前往休息区恢复"
                        ),
                    );
                    self.dispatch_worker_to_rest_room(w_idx);
                }
                FatigueTickOutcome::Recovered => {
                    changed = true;
                    if self.workers[w_idx].cur_job.is_none() && self.workers[w_idx].pather.moving {
                        self.stop_or_exit(w_idx);
                    }
                    let w_name = self.workers[w_idx].name.clone();
                    let fat = self.workers[w_idx].fatigue_permille;
                    let resume_t = self.workers[w_idx].resume_threshold_permille();
                    self.logs.record(
                        now,
                        "fatigue_recovered",
                        format!(
                            "{w_name} 休整恢复完毕（疲劳降至 {fat}‰ <= {resume_t}‰），恢复待命"
                        ),
                    );
                }
                FatigueTickOutcome::Unchanged => {
                    if self.workers[w_idx].recovering_fatigue
                        && self.workers[w_idx].cur_job.is_none()
                        && !self.workers[w_idx].pather.moving
                        && !in_rest_room
                    {
                        self.dispatch_worker_to_rest_room(w_idx);
                    }
                }
            }
        }
        (changed, started_rest)
    }

    fn dispatch_worker_to_rest_room(&mut self, w_idx: usize) {
        if !self.workers[w_idx].supervising.is_empty()
            || self.workers[w_idx].cur_job.is_some()
            || self.workers[w_idx].pather.moving
        {
            return;
        }
        let start = self.workers[w_idx].pos;
        let rest_cells: Vec<GridPos> = self
            .environment
            .rooms
            .iter()
            .filter(|r| r.kind == RoomZoneKind::OfficeRest)
            .flat_map(|r| r.cells.iter().copied())
            .collect();
        let rest_cells = self
            .rest_destinations
            .get(&self.workers[w_idx].id)
            .map_or(rest_cells, |p| vec![*p]);
        if rest_cells.is_empty() || rest_cells.contains(&start) {
            return;
        }

        struct RestSpotCandidate {
            key: (bool, u64, i32, i32),
            dest: GridPos,
            steps: Vec<GridPos>,
        }

        let mut best: Option<RestSpotCandidate> = None;
        for cell in rest_cells {
            if !self.nav.can_reach(start, cell) {
                continue;
            }
            let Some(steps) = self.nav.find_path(&mut self.path_ws.0, start, cell) else {
                continue;
            };
            let is_spot = self.stations.iter().any(|s| s.has_interaction_spot(cell))
                || self
                    .storage_slots
                    .iter()
                    .any(|sl| sl.interaction_pos == cell || sl.pos == cell)
                || self
                    .reagents
                    .values()
                    .any(|r| r.interaction_pos == cell || r.stock_pos == cell);
            let ticks = self.nav.path_ticks(&steps);
            let key = (is_spot, ticks, cell.y, cell.x);
            if best.as_ref().is_none_or(|b| key < b.key) {
                best = Some(RestSpotCandidate {
                    key,
                    dest: cell,
                    steps,
                });
            }
        }
        if let Some(chosen) = best
            && !chosen.steps.is_empty()
        {
            self.workers[w_idx]
                .pather
                .start_path(chosen.dest, chosen.steps);
            self.workers[w_idx].sync_gowning_with_pather();
        }
    }
}
