use eframe::egui::Vec2;
use sim_core::{GridPos, StationId, StationView, WorkerId, WorkerView, WorldView};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SelectedTarget {
    Station(StationId),
    Worker(WorkerId),
}

/// Cardinal 4-way facing matching `Verse.Rot4` (`y=0` is North/top, `y+1` is South/bottom).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Rot4 {
    North,
    East,
    South,
    West,
}

impl Rot4 {
    #[must_use]
    pub fn from_delta(dx: i32, dy: i32) -> Option<Self> {
        if dx == 0 && dy == 0 {
            return None;
        }
        if dx.abs() >= dy.abs() {
            Some(if dx > 0 { Self::East } else { Self::West })
        } else {
            Some(if dy < 0 { Self::North } else { Self::South })
        }
    }

    #[must_use]
    pub fn as_unit_vec(self) -> Vec2 {
        match self {
            Self::North => Vec2::new(0.0, -1.0),
            Self::East => Vec2::new(1.0, 0.0),
            Self::South => Vec2::new(0.0, 1.0),
            Self::West => Vec2::new(-1.0, 0.0),
        }
    }
}

#[derive(Clone, Debug)]
pub enum MoteKind {
    WorkSpark,
    AutoTelemetry,
    AutoTakeoverRing,
    TaskCancelRipple,
    TaskCompleteBadge { text: String },
}

#[derive(Clone, Debug)]
pub struct VisualMote {
    pub pos: Vec2,
    pub vel: Vec2,
    pub born_secs: f64,
    pub ttl_secs: f64,
    pub kind: MoteKind,
}

#[derive(Clone, Debug)]
pub struct ToastNotice {
    pub text: String,
    pub is_err: bool,
    pub created_secs: f64,
    pub sticky: bool,
}

/// Client-side presentation state per worker mirroring `Verse.Pawn_DrawTracker`, `PawnTweener`,
/// `PawnLeaner`, `PawnCollisionTweenerUtility`, and `Pawn_RotationTracker`.
#[derive(Clone, Debug)]
pub struct PawnVisualState {
    pub worker_id: WorkerId,
    pub tweened_pos: Vec2,
    pub lean_offset: Vec2,
    pub collision_offset: Vec2,
    pub facing: Rot4,
    pub walk_phase: f32,
    pub work_phase: f32,
}

#[derive(Clone, Debug)]
pub struct VisualStateTracker {
    pub pawns: Vec<PawnVisualState>,
    pub motes: Vec<VisualMote>,
    pub toasts: Vec<ToastNotice>,
    pub selected_at_secs: f64,
    last_completed: u64,
    last_cancelled: u64,
    was_autonomous: bool,
    last_spark_secs: f64,
    last_auto_fleck_secs: f64,
}

impl Default for VisualStateTracker {
    fn default() -> Self {
        Self {
            pawns: Vec::new(),
            motes: Vec::new(),
            toasts: Vec::new(),
            selected_at_secs: -10.0,
            last_completed: 0,
            last_cancelled: 0,
            was_autonomous: false,
            last_spark_secs: -10.0,
            last_auto_fleck_secs: -10.0,
        }
    }
}

#[must_use]
pub fn cell_center(p: GridPos) -> Vec2 {
    Vec2::new(p.x as f32 + 0.5_f32, p.y as f32 + 0.5_f32)
}

fn station_visual_center(st: &StationView) -> Vec2 {
    Vec2::new(
        st.footprint_pos.x as f32 + f32::from(st.footprint_size.width.max(1)) * 0.5_f32,
        st.footprint_pos.y as f32 + f32::from(st.footprint_size.height.max(1)) * 0.5_f32,
    )
}

fn nearest_station_footprint_cell(st: &StationView, from: GridPos) -> GridPos {
    st.footprint_cells()
        .min_by_key(|c| c.x.abs_diff(from.x) + c.y.abs_diff(from.y))
        .unwrap_or(st.footprint_pos)
}

fn desired_facing(w: &WorkerView, view: &WorldView) -> Rot4 {
    if w.moving
        && let Some(next) = w.path_remaining.first()
        && let Some(rot) = Rot4::from_delta(next.x - w.pos.x, next.y - w.pos.y)
    {
        return rot;
    }
    if w.busy {
        if let Some(st) = view.stations.iter().find(|s| {
            s.has_interaction_spot(w.pos)
                || s.occupied_by.is_some_and(|o| o.worker_id == w.id)
                || view
                    .reservations
                    .iter()
                    .any(|r| r.station_id == s.id && r.claimant == w.id)
        }) {
            let target_cell = nearest_station_footprint_cell(st, w.pos);
            if let Some(rot) = Rot4::from_delta(target_cell.x - w.pos.x, target_cell.y - w.pos.y) {
                return rot;
            }
        }
        if let Some(slot) = view
            .storage_slots
            .iter()
            .find(|sl| sl.interaction_pos == w.pos)
            && let Some(rot) = Rot4::from_delta(slot.pos.x - w.pos.x, slot.pos.y - w.pos.y)
        {
            return rot;
        }
    }
    Rot4::South
}

fn collision_offset_for(w: &WorkerView, workers: &[WorkerView]) -> Vec2 {
    let co_occupants: Vec<WorkerId> = workers
        .iter()
        .filter(|other| other.pos == w.pos)
        .map(|other| other.id)
        .collect();
    if co_occupants.len() <= 1 {
        return Vec2::ZERO;
    }
    let rank = co_occupants.iter().position(|&id| id == w.id).unwrap_or(0);
    if w.moving {
        let sign = if rank % 2 == 0 { 1.0_f32 } else { -1.0_f32 };
        let dir = w
            .path_remaining
            .first()
            .and_then(|n| Rot4::from_delta(n.x - w.pos.x, n.y - w.pos.y))
            .unwrap_or(Rot4::East)
            .as_unit_vec();
        let perp = Vec2::new(-dir.y, dir.x);
        return perp * (0.16_f32 * sign);
    }
    let angle = std::f32::consts::TAU * (rank as f32 / co_occupants.len() as f32) - 0.5_f32;
    Vec2::new(angle.cos(), angle.sin()) * 0.22_f32
}

impl VisualStateTracker {
    pub fn notify_selected(&mut self, now_secs: f64) {
        self.selected_at_secs = now_secs;
    }

    pub fn push_toast(&mut self, text: String, is_err: bool, now_secs: f64, sticky: bool) {
        if let Some(existing) = self
            .toasts
            .iter_mut()
            .find(|t| t.text == text && t.is_err == is_err)
        {
            existing.created_secs = now_secs;
            existing.sticky = sticky;
            return;
        }
        self.toasts.push(ToastNotice {
            text,
            is_err,
            created_secs: now_secs,
            sticky,
        });
        while self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    pub fn reset_from_view(&mut self, view: &WorldView, now_secs: f64, seed_smoke_ambience: bool) {
        self.pawns.clear();
        self.motes.clear();
        self.last_completed = view.completed_count;
        self.last_cancelled = view.cancelled_count;
        self.was_autonomous = view.stations.iter().any(|s| s.autonomous.is_some());
        self.selected_at_secs = now_secs;
        self.last_spark_secs = now_secs;
        self.last_auto_fleck_secs = now_secs;

        for w in &view.workers {
            let col = collision_offset_for(w, &view.workers);
            let facing = desired_facing(w, view);
            let lean = if w.busy && !w.moving {
                facing.as_unit_vec() * 0.11_f32
            } else {
                Vec2::ZERO
            };
            self.pawns.push(PawnVisualState {
                worker_id: w.id,
                tweened_pos: cell_center(w.pos) + col + lean,
                lean_offset: lean,
                collision_offset: col,
                facing,
                walk_phase: 0.0_f32,
                work_phase: 0.6_f32,
            });
        }

        if seed_smoke_ambience && view.station.autonomous.is_some() {
            let station_center = station_visual_center(&view.station);
            for (dx, dy, age) in [
                (-0.22_f32, -0.35_f32, 0.25),
                (0.18_f32, -0.46_f32, 0.55),
                (0.02_f32, -0.28_f32, 0.1),
            ] {
                self.motes.push(VisualMote {
                    pos: station_center + Vec2::new(dx, dy),
                    vel: Vec2::new(dx * 0.15_f32, -0.45_f32),
                    born_secs: now_secs - age,
                    ttl_secs: 1.4,
                    kind: MoteKind::AutoTelemetry,
                });
            }
        }
    }

    pub fn step_visuals(&mut self, view: &WorldView, subtick_alpha: f32, now_secs: f64, dt: f32) {
        if self.pawns.len() != view.workers.len()
            || !self
                .pawns
                .iter()
                .zip(view.workers.iter())
                .all(|(p, w)| p.worker_id == w.id)
        {
            self.reset_from_view(view, now_secs, false);
        }

        let dt = dt.clamp(0.0_f32, 0.1_f32);
        let station_center = station_visual_center(
            view.stations
                .iter()
                .find(|s| s.autonomous.is_some())
                .unwrap_or(&view.station),
        );
        let any_human_working = self.step_pawns(view, subtick_alpha, dt);
        self.emit_ambient_motes(view, station_center, any_human_working, now_secs);

        for m in &mut self.motes {
            m.pos += m.vel * dt;
        }
        self.motes.retain(|m| now_secs - m.born_secs < m.ttl_secs);
        self.toasts
            .retain(|t| t.sticky || (now_secs - t.created_secs) < 7.5);
    }

    fn step_pawns(&mut self, view: &WorldView, subtick_alpha: f32, dt: f32) -> bool {
        let spring_k = 1.0_f32 - (-18.0_f32 * dt.max(0.016_f32)).exp();
        let lean_k = 1.0_f32 - (-10.0_f32 * dt.max(0.016_f32)).exp();
        let mut any_human_working = false;

        for (pv, w) in self.pawns.iter_mut().zip(view.workers.iter()) {
            let facing = desired_facing(w, view);
            pv.facing = facing;

            let target_col = collision_offset_for(w, &view.workers);
            pv.collision_offset += (target_col - pv.collision_offset) * spring_k;

            let target_lean = if w.busy && !w.moving {
                facing.as_unit_vec() * 0.11_f32
            } else {
                Vec2::ZERO
            };
            pv.lean_offset += (target_lean - pv.lean_offset) * lean_k;

            let root = if w.moving
                && w.airlock_ticks_left == 0
                && w.gowning_ticks_left == 0
                && let Some(next) = w.path_remaining.first()
            {
                let a = cell_center(w.pos);
                let b = cell_center(*next);
                a + (b - a) * subtick_alpha.clamp(0.0_f32, 1.0_f32)
            } else {
                cell_center(w.pos)
            };

            let target = root + pv.collision_offset + pv.lean_offset;
            let delta = target - pv.tweened_pos;
            pv.tweened_pos += delta * spring_k;

            if w.moving || delta.length() > 0.015_f32 {
                pv.walk_phase = (pv.walk_phase + dt * 11.0_f32) % std::f32::consts::TAU;
            } else {
                pv.walk_phase *= (1.0_f32 - dt * 10.0_f32).clamp(0.0_f32, 1.0_f32);
            }

            if w.busy && !w.moving {
                any_human_working = true;
                pv.work_phase = (pv.work_phase + dt * 7.5_f32) % std::f32::consts::TAU;
            }
        }
        any_human_working
    }

    fn emit_ambient_motes(
        &mut self,
        view: &WorldView,
        station_center: Vec2,
        any_human_working: bool,
        now_secs: f64,
    ) {
        // Emit subtle ambient calibration sparks when a worker operates a bench
        if any_human_working && now_secs - self.last_spark_secs >= 0.42 {
            self.last_spark_secs = now_secs;
            let phase = (now_secs * 5.3) as f32;
            let active_bench = view
                .stations
                .iter()
                .find(|s| s.occupied_by.is_some())
                .map_or(station_center, station_visual_center);
            self.motes.push(VisualMote {
                pos: active_bench + Vec2::new(phase.sin() * 0.16_f32, 0.05_f32),
                vel: Vec2::new(phase.cos() * 0.25_f32, -0.35_f32),
                born_secs: now_secs,
                ttl_secs: 0.75,
                kind: MoteKind::WorkSpark,
            });
        }

        // Emit upward cyan telemetry flecks while any station runs autonomously
        let is_auto = view.stations.iter().any(|s| s.autonomous.is_some());
        if is_auto && !self.was_autonomous {
            self.motes.push(VisualMote {
                pos: station_center,
                vel: Vec2::ZERO,
                born_secs: now_secs,
                ttl_secs: 0.9,
                kind: MoteKind::AutoTakeoverRing,
            });
        }
        self.was_autonomous = is_auto;

        if is_auto && now_secs - self.last_auto_fleck_secs >= 0.36 {
            self.last_auto_fleck_secs = now_secs;
            let phase = (now_secs * 3.7) as f32;
            self.motes.push(VisualMote {
                pos: station_center + Vec2::new(phase.sin() * 0.22_f32, -0.18_f32),
                vel: Vec2::new(phase.cos() * 0.08_f32, -0.42_f32),
                born_secs: now_secs,
                ttl_secs: 1.25,
                kind: MoteKind::AutoTelemetry,
            });
        }

        if view.completed_count > self.last_completed {
            self.last_completed = view.completed_count;
            self.motes.push(VisualMote {
                pos: station_center + Vec2::new(0.0_f32, -0.32_f32),
                vel: Vec2::new(0.0_f32, -0.35_f32),
                born_secs: now_secs,
                ttl_secs: 1.6,
                kind: MoteKind::TaskCompleteBadge {
                    text: "+1 完成".to_owned(),
                },
            });
        }

        if view.cancelled_count > self.last_cancelled {
            self.last_cancelled = view.cancelled_count;
            self.motes.push(VisualMote {
                pos: station_center,
                vel: Vec2::ZERO,
                born_secs: now_secs,
                ttl_secs: 0.85,
                kind: MoteKind::TaskCancelRipple,
            });
        }
    }

    #[must_use]
    pub fn selection_jump(&self, now_secs: f64) -> f32 {
        (1.0_f32 - ((now_secs - self.selected_at_secs) as f32 / 0.12_f32)).clamp(0.0_f32, 1.0_f32)
    }

    #[must_use]
    pub fn pawn(&self, id: WorkerId) -> Option<&PawnVisualState> {
        self.pawns.iter().find(|p| p.worker_id == id)
    }

    #[must_use]
    pub fn is_animating(&self, view: &WorldView, now_secs: f64) -> bool {
        if !view.paused
            || !self.motes.is_empty()
            || view.stations.iter().any(|s| s.autonomous.is_some())
        {
            return true;
        }
        if (now_secs - self.selected_at_secs) < 0.2 {
            return true;
        }
        if self
            .toasts
            .iter()
            .any(|t| !t.sticky && (now_secs - t.created_secs) < 7.5)
        {
            return true;
        }
        for (pv, w) in self.pawns.iter().zip(view.workers.iter()) {
            if w.busy || w.moving {
                return true;
            }
            if (pv.tweened_pos - cell_center(w.pos)).length() > 0.008_f32 {
                return true;
            }
        }
        false
    }
}
