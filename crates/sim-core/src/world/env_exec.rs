use super::World;
use crate::{
    CleanroomGown, EnvironmentImpact, FacilityRole, GridPos, ProcessStage, RoomId, RoomZoneKind,
    SimTick, TaskBlockReason, TaskId, WorkerTickActivity,
};
use std::collections::BTreeSet;

pub(super) struct Interval {
    pub(super) workers: Vec<(WorkerTickActivity, CleanroomGown, bool)>,
    shedding: BTreeSet<RoomId>,
}

impl World {
    pub(in crate::world) fn unclean_room(
        &self,
        pos: GridPos,
        role: FacilityRole,
    ) -> Option<&crate::RoomState> {
        self.environment.room_at(pos).filter(|r| {
            role == FacilityRole::Process && r.cleanliness_permille < r.min_cleanliness_permille
        })
    }
    pub(in crate::world) fn check_room_cleanliness_gate(
        &self,
        pos: GridPos,
        role: FacilityRole,
    ) -> Result<(), TaskBlockReason> {
        if let Some(rm) = self.unclean_room(pos, role) {
            return Err(TaskBlockReason::RoomCleanlinessTooLow {
                room_id: rm.id,
                current_permille: rm.cleanliness_permille,
                required_permille: rm.min_cleanliness_permille,
            });
        }
        Ok(())
    }

    pub(super) fn sample_interval(
        &self,
        blocked: &std::collections::HashSet<crate::WorkerId>,
    ) -> Interval {
        let mut interval = Interval {
            workers: Vec::with_capacity(self.workers.len()),
            shedding: BTreeSet::new(),
        };
        let mut shed = |pos: GridPos| {
            if let Some(r) = self.environment.room_at(pos) {
                interval.shedding.insert(r.id);
            }
        };
        for w in &self.workers {
            let activity = if blocked.contains(&w.id) {
                if w.supervising.is_empty() {
                    WorkerTickActivity::Waiting
                } else {
                    WorkerTickActivity::Supervising
                }
            } else {
                w.interval_activity()
            };
            let resting = self
                .environment
                .room_at(w.pos)
                .is_some_and(|r| r.kind == RoomZoneKind::OfficeRest);
            interval.workers.push((activity, w.gown, resting));
            if w.pather.moving {
                continue;
            }
            if let Some(job) = &w.cur_job
                && job.environment_impact == EnvironmentImpact::ShedsParticles
            {
                shed(
                    job.target_station
                        .and_then(|id| self.station_idx(id))
                        .map_or(w.pos, |i| self.stations[i].footprint_pos),
                );
            }
        }
        for station in &self.stations {
            if station
                .active_batch
                .as_ref()
                .is_some_and(|b| !b.awaiting_start && b.ticks_remaining > 0)
                && station.can_run()
                || station.autonomous_process.as_ref().is_some_and(|p| {
                    station.can_run()
                        && p.stage == ProcessStage::Running
                        && p.environment_impact == EnvironmentImpact::ShedsParticles
                })
            {
                shed(station.footprint_pos);
            }
        }
        for run in &self.unattended_unbound {
            if run.environment_impact == EnvironmentImpact::ShedsParticles
                && let Some(p) = run.work_pos
            {
                shed(p);
            }
        }
        interval
    }

    pub(super) fn step_environment_tick(&mut self, interval: &Interval, now: SimTick) {
        for w in &self.workers {
            if w.pather.moving {
                self.environment.notify_door_activity(w.pos, now);
            }
        }
        if !interval.shedding.is_empty() {
            self.environment
                .shed_active_rooms(&interval.shedding.iter().copied().collect::<Vec<_>>());
        }
    }

    pub(in crate::world) fn sanitize_physical_room(&mut self, rid: crate::RoomId, now: SimTick) {
        if self.environment.sanitize_room(rid) {
            self.logs.record(
                now,
                "room_sanitized",
                format!("{rid} 洁净消杀完成，洁净度恢复 1000‰"),
            );
        }
    }

    pub(in crate::world) fn commit_room_impact(
        &mut self,
        tid: TaskId,
        impact: EnvironmentImpact,
        now: SimTick,
    ) -> bool {
        let EnvironmentImpact::SanitizesRoom(rid) = impact else {
            return false;
        };
        let Some(rname) = self.environment.room_by_id(rid).map(|r| r.name.clone()) else {
            return false;
        };
        if self.environment.sanitize_room(rid) {
            self.logs.record(
                now,
                "room_sanitized",
                format!("[{tid}] 已完成 {rname}({rid}) 洁净消杀，洁净度恢复 1000‰"),
            );
            return true;
        }
        false
    }
}
