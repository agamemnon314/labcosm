use crate::station::batch::BatchController;
use crate::{FacilityRole, FamilyId, SkillMask, StationId, TaskBlockReason, World};
impl World {
    /// Legacy orders may request the installed single-sample recipe when every physical parameter agrees.
    pub(in crate::world) fn check_operation_translation(
        &self,
        station_id: StationId,
        spec: &crate::AtomicTaskSpec,
    ) -> Result<(), TaskBlockReason> {
        let st = &self.stations[self
            .station_idx(station_id)
            .ok_or(TaskBlockReason::Unreachable)?];
        if (st.equipment.joint_witness && spec.personnel.worker_count < 2)
            || (spec.personnel.worker_count == 0
                && (st.required_skills != SkillMask::NONE
                    || st.equipment.remote_console.is_some()
                    || st.equipment.named_start
                    || st.equipment.credential.is_some()
                    || st.equipment.supervision.is_some()
                    || st
                        .physical_mode
                        .is_some_and(|m| m.start_trigger == crate::StartTrigger::ExplicitStart)))
        {
            return Err(TaskBlockReason::CredentialRequired { station_id });
        }
        if matches!(spec.material.sample_flow, crate::SampleFlowSpec::None)
            && spec.time.auto_ticks > 0
            && (st.equipment.named_start
                || st.equipment.remote_console.is_some()
                || st
                    .physical_mode
                    .is_some_and(|m| m.start_trigger == crate::StartTrigger::ExplicitStart))
        {
            return Err(TaskBlockReason::CredentialRequired { station_id });
        }
        let Some(op) = st.equipment.operation else {
            return Ok(());
        };
        if let crate::OperationDef::Check {
            duration,
            witness_skill,
            ..
        } = op
            && spec.personnel.worker_count == 2
            && spec.personnel.required_skills.satisfies(witness_skill)
            && spec.time.work_ticks == duration.get()
            && spec.time.auto_ticks == 0
            && spec.time.unload_ticks == 0
            && spec.material.consumes.is_empty()
            && spec.material.produces.is_empty()
            && matches!(spec.material.sample_flow, crate::SampleFlowSpec::None)
            && spec.personnel.attention_permille == 1000
        {
            return Ok(());
        }
        if let (
            crate::OperationDef::Load { container, .. },
            Some(mode),
            crate::SampleFlowSpec::Single { sample_id, .. },
        ) = (op, st.physical_mode, &spec.material.sample_flow)
            && spec.personnel.worker_count == 1
            && spec.personnel.attention_permille == 1000
            && spec.material.consumes.is_empty()
            && spec.material.produces.is_empty()
            && (mode.load_ticks, mode.auto_ticks, mode.unload_ticks)
                == (
                    spec.time.work_ticks,
                    spec.time.auto_ticks,
                    spec.time.unload_ticks,
                )
            && mode.role == spec.facility.role
            && mode.family_id == spec.facility.family_id
            && self
                .sample_idx(*sample_id)
                .is_some_and(|i| self.samples[i].container == container)
        {
            return Ok(());
        }
        Err(TaskBlockReason::OperationVersionRequired { station_id })
    }
    pub(in crate::world) fn check_facility_environment_gate(
        &self,
        station: StationId,
        role: FacilityRole,
        family: Option<FamilyId>,
    ) -> Result<(), TaskBlockReason> {
        let st = &self.stations[self
            .station_idx(station)
            .ok_or(TaskBlockReason::Unreachable)?];
        if !st.can_run() {
            return Err(if st.service_state.job.is_some() {
                TaskBlockReason::EquipmentUnderRepair {
                    station_id: station,
                }
            } else if st.service_state.fault {
                TaskBlockReason::EquipmentFault {
                    station_id: station,
                }
            } else {
                TaskBlockReason::EquipmentWithoutSupply {
                    station_id: station,
                }
            });
        }
        BatchController::check_machine_compatibility(station, &st.machine_state, role, family)?;
        self.check_room_cleanliness_gate(st.footprint_pos, role)
    }

    pub(in crate::world) fn check_personnel_gate(
        skills: SkillMask,
        available: u16,
        required: SkillMask,
        attention: u16,
    ) -> Result<(), TaskBlockReason> {
        if !skills.satisfies(required) {
            return Err(TaskBlockReason::NoQualifiedWorker {
                required_skills: required,
            });
        }
        if available < attention {
            return Err(TaskBlockReason::WorkerAttentionExceeded {
                required_permille: attention,
                available_permille: available,
            });
        }
        Ok(())
    }
}

impl World {
    pub(in crate::world) fn resume_work_duration(&self, id: crate::TaskId, work: u64) -> u64 {
        let Some(crate::TaskNode::Atomic {
            resume_credit_permille,
            status: crate::TaskStatus::Suspended { last_worker_id, .. },
            spec,
            ..
        }) = self.expect_wf().tasks.find_node(id)
        else {
            return work;
        };
        if spec.personnel.worker_count != 1
            || spec.time.auto_ticks != 0
            || !matches!(spec.material.sample_flow, crate::SampleFlowSpec::None)
            || spec.primary_station_hint().is_none()
        {
            return work;
        }
        self.worker_idx(*last_worker_id).map_or(work, |i| {
            self.workers[i]
                .training
                .check_duration_credit(work, *resume_credit_permille)
        })
    }

    pub(in crate::world) fn check_room_cleanliness_gate(
        &self,
        pos: crate::GridPos,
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

    pub(in crate::world) fn check_worker_fatigue_block(
        &self,
        spec: &crate::AtomicTaskSpec,
        now: crate::SimTick,
    ) -> Option<TaskBlockReason> {
        let req_count = usize::from(spec.personnel.worker_count);
        if req_count == 0 {
            return None;
        }
        let avail_qual = self
            .workers
            .iter()
            .filter(|w| {
                w.skills.satisfies(spec.personnel.required_skills) && w.is_available_for_work(now)
            })
            .count();
        if avail_qual >= req_count {
            return None;
        }
        let resting = self
            .workers
            .iter()
            .filter(|w| {
                w.skills.satisfies(spec.personnel.required_skills)
                    && w.is_on_duty(now)
                    && w.recovering_fatigue
            })
            .min_by_key(|w| {
                (
                    w.fatigue_permille
                        .saturating_sub(w.resume_threshold_permille()),
                    w.id,
                )
            })?;
        Some(TaskBlockReason::WorkerFatigued {
            worker_id: resting.id,
            fatigue_permille: resting.fatigue_permille,
            resume_threshold_permille: resting.resume_threshold_permille(),
        })
    }

    pub(in crate::world) fn awaiting_unload_fatigue_block(
        &self,
        reachable: &[&crate::WorkerState],
        now: crate::SimTick,
    ) -> Option<TaskBlockReason> {
        if reachable.iter().any(|w| w.is_available_for_work(now)) {
            return None;
        }
        let resting = reachable
            .iter()
            .copied()
            .filter(|w| w.is_on_duty(now) && w.recovering_fatigue)
            .min_by_key(|w| {
                (
                    w.fatigue_permille
                        .saturating_sub(w.resume_threshold_permille()),
                    w.id,
                )
            })?;
        Some(TaskBlockReason::WorkerFatigued {
            worker_id: resting.id,
            fatigue_permille: resting.fatigue_permille,
            resume_threshold_permille: resting.resume_threshold_permille(),
        })
    }
}
