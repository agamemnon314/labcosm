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
        }) = self.tasks.find_node(id)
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
}
