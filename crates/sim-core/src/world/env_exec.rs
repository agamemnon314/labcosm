use super::{CommandOutcome, RejectReason, World};
use crate::GridPos;
use crate::ids::{RoomId, TaskId, WorkerId};
use crate::task::{
    AtomicTaskSpec, FacilityRole, FacilitySpec, FacilityTarget, TaskBlockReason, TaskNode,
    TaskStatus, TimeSpec,
};
use crate::time::SimTick;
use std::collections::BTreeSet;

impl World {
    pub(in crate::world) fn check_room_cleanliness_gate(
        &self,
        pos: GridPos,
        role: FacilityRole,
    ) -> Result<(), TaskBlockReason> {
        if role != FacilityRole::Process {
            return Ok(());
        }
        if let Some(rm) = self.environment.room_at(pos)
            && rm.cleanliness_permille < rm.min_cleanliness_permille
        {
            return Err(TaskBlockReason::RoomCleanlinessTooLow {
                room_id: rm.id,
                current_permille: rm.cleanliness_permille,
                required_permille: rm.min_cleanliness_permille,
            });
        }
        Ok(())
    }

    pub(in crate::world) fn step_environment_tick(&mut self, now: SimTick) {
        let mut active_rooms: BTreeSet<RoomId> = BTreeSet::new();

        for w in &self.workers {
            if w.pather.moving {
                self.environment.notify_door_activity(w.pos, now);
                continue;
            }
            let Some(job) = &w.cur_job else {
                continue;
            };
            let Some(tid) = job.task_id else {
                continue;
            };
            let Some(TaskNode::Atomic {
                spec,
                bound_station,
                ..
            }) = self.tasks.find_node(tid)
            else {
                continue;
            };
            if spec.facility.role != FacilityRole::Process {
                continue;
            }
            let ref_pos = bound_station
                .or(job.target_station)
                .and_then(|sid| self.station_idx(sid))
                .map(|idx| self.stations[idx].footprint_pos)
                .or(match spec.facility.target {
                    FacilityTarget::Unbound { work_pos: Some(p) } => Some(p),
                    _ => None,
                })
                .unwrap_or(w.pos);
            if let Some(rm) = self.environment.room_at(ref_pos) {
                active_rooms.insert(rm.id);
            }
        }

        for st in &self.stations {
            let process_running = st.active_batch.is_some()
                || st.autonomous_process.as_ref().is_some_and(|proc| {
                    matches!(
                        proc.task_ref.and_then(|id| self.tasks.find_node(id)),
                        Some(TaskNode::Atomic { spec, .. }) if spec.facility.role == FacilityRole::Process
                    )
                });
            if process_running && let Some(rm) = self.environment.room_at(st.footprint_pos) {
                active_rooms.insert(rm.id);
            }
        }

        for run in &self.unattended_unbound {
            if let Some(TaskNode::Atomic { spec, .. }) = self.tasks.find_node(run.task_id)
                && spec.facility.role == FacilityRole::Process
                && let FacilityTarget::Unbound { work_pos: Some(p) } = spec.facility.target
                && let Some(rm) = self.environment.room_at(p)
            {
                active_rooms.insert(rm.id);
            }
        }

        if !active_rooms.is_empty() {
            let list: Vec<RoomId> = active_rooms.into_iter().collect();
            self.environment.shed_active_rooms(&list);
        }
    }

    pub(in crate::world) fn apply_room_sanitize_if_needed(
        &mut self,
        task_id: Option<TaskId>,
        fallback_pos: Option<GridPos>,
        now: SimTick,
    ) -> bool {
        let Some(tid) = task_id else {
            return false;
        };
        let Some(TaskNode::Atomic {
            spec,
            bound_station,
            ..
        }) = self.tasks.find_node(tid)
        else {
            return false;
        };
        if spec.facility.role != FacilityRole::RoomSanitize {
            return false;
        }
        let target_pos = bound_station
            .and_then(|sid| self.station_idx(sid))
            .map(|idx| self.stations[idx].footprint_pos)
            .or(match spec.facility.target {
                FacilityTarget::Unbound { work_pos: Some(p) } => Some(p),
                _ => None,
            })
            .or(fallback_pos);
        let Some(pos) = target_pos else {
            return false;
        };
        let Some((rid, rname)) = self
            .environment
            .room_at(pos)
            .map(|r| (r.id, r.name.clone()))
        else {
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
        self.tasks.push_node(TaskNode::Atomic {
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
