use super::super::{CommandOutcome, RejectReason, World};
use crate::{
    AtomicTaskSpec, EnvironmentImpact, FacilityRole, FacilitySpec, FacilityTarget, RoomId, SimTick,
    StationId, TaskId, TaskNode, TaskStatus, TimeSpec, WorkerId,
};

impl World {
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

    pub(in crate::world) fn admitted_impact(
        &self,
        task: Option<TaskId>,
        station: Option<StationId>,
    ) -> EnvironmentImpact {
        let Some(TaskNode::Atomic { spec, .. }) =
            task.and_then(|t| self.expect_wf().tasks.find_node(t))
        else {
            return EnvironmentImpact::ShedsParticles;
        };
        match spec.facility.role {
            FacilityRole::RoomSanitize => {
                let pos = station
                    .and_then(|id| self.station_idx(id))
                    .map(|i| self.stations[i].footprint_pos)
                    .or(match spec.facility.target {
                        FacilityTarget::Unbound { work_pos } => work_pos,
                        _ => None,
                    });
                pos.and_then(|p| self.environment.room_at(p))
                    .map_or(EnvironmentImpact::Neutral, |r| {
                        EnvironmentImpact::SanitizesRoom(r.id)
                    })
            }
            FacilityRole::Process => EnvironmentImpact::ShedsParticles,
            _ => EnvironmentImpact::Neutral,
        }
    }

    pub(in crate::world) fn enqueue_room_sanitize(
        &mut self,
        room_id: RoomId,
        duration_ticks: Option<u64>,
        assigned_worker: Option<WorkerId>,
    ) -> CommandOutcome {
        let Some(rm) = self.environment.room_by_id(room_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownRoom { room_id },
            };
        };
        let room_name = rm.name.clone();
        let sanitize_pos = rm
            .cells
            .iter()
            .copied()
            .find(|&p| self.nav.is_walkable(p) && self.environment.door_at(p).is_none());
        let Some(work_pos) = sanitize_pos else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownRoom { room_id },
            };
        };
        if let Some(wid) = assigned_worker
            && self.worker_idx(wid).is_none()
        {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownWorker { worker_id: wid },
            };
        }
        let duration = duration_ticks.unwrap_or(3);
        if duration == 0 {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidDuration {
                    duration_ticks: duration,
                },
            };
        }

        let now = self.clock.ticks_game;
        let task_id = self.ids.alloc_task_id();
        let spec = AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Unbound {
                    work_pos: Some(work_pos),
                },
                role: FacilityRole::RoomSanitize,
                ..FacilitySpec::default()
            },
            time: TimeSpec {
                work_ticks: duration,
                ..TimeSpec::default()
            },
            ..AtomicTaskSpec::default()
        };
        self.expect_wf_mut().tasks.push_node(TaskNode::Atomic {
            id: task_id,
            name: format!("洁净区消杀 {room_name}"),
            parent_id: None,
            optional: false,
            legacy_kind: None,
            spec: Box::new(spec),
            bound_station: None,
            assigned_worker,
            auto_claim: true,
            status: TaskStatus::Pending,
            created_tick: now,
            started_tick: None,
            completed_tick: None,
            estimated_end_tick: None,
            work_progress_ticks: 0,
            resume_credit_permille: 0,
            cancel_requested: false,
            legacy_parent_task_id: None,
            accrued_cost: Default::default(),
        });
        self.logs.record(
            now,
            "room_sanitize_enqueued",
            format!("已派发 {task_id}：对 {room_name}({room_id}) 执行洁净消杀（{duration} ticks）"),
        );

        let started_job_id = self
            .arbitrate_work(now)
            .into_iter()
            .find(|(tid, _)| *tid == task_id)
            .map(|(_, jid)| jid);
        CommandOutcome::TaskEnqueued {
            task_id,
            started_job_id,
        }
    }
}
