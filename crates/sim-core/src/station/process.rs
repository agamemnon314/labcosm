use super::{AutonomousProcess, StationState};
use crate::catalog::FacilityRole;
use crate::ids::{FamilyId, JobId, ProcessId, SampleId, TaskId, WorkerId};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StartTrigger {
    ImmediateOnLoad,
    ExplicitStart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompletionDisposition {
    EjectToOutput,
    HoldInChamber,
}

/// Fixed at admission. A running machine never looks up order parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipmentModeSpec {
    pub load_ticks: u64,
    pub auto_ticks: u64,
    pub unload_ticks: u64,
    pub start_trigger: StartTrigger,
    pub completion_disposition: CompletionDisposition,
    #[serde(default)]
    pub family_id: Option<FamilyId>,
    #[serde(default)]
    pub role: FacilityRole,
}

impl EquipmentModeSpec {
    pub fn immediate(load_ticks: u64, auto_ticks: u64, unload_ticks: u64) -> Self {
        Self {
            load_ticks,
            auto_ticks,
            unload_ticks,
            start_trigger: StartTrigger::ImmediateOnLoad,
            completion_disposition: CompletionDisposition::EjectToOutput,
            family_id: None,
            role: FacilityRole::Process,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcessStage {
    Loaded,
    Running,
    CompletedInChamber,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessRun {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<crate::OperationDef>,
    pub id: ProcessId,
    pub mode: EquipmentModeSpec,
    pub environment_impact: crate::EnvironmentImpact,
    pub stage: ProcessStage,
    pub task_ref: Option<TaskId>,
    pub started_by: WorkerId,
    pub setup_job_id: JobId,
    pub task_start_tick: SimTick,
    pub auto_start_tick: SimTick,
    pub walk_ticks: u64,
    pub ticks_remaining: u64,
    pub sample_id: Option<SampleId>,
}

impl ProcessRun {
    #[must_use]
    pub fn legacy_view(&self) -> Option<AutonomousProcess> {
        Some(AutonomousProcess {
            task_id: self.task_ref?,
            started_by: self.started_by,
            setup_job_id: self.setup_job_id,
            task_start_tick: self.task_start_tick,
            auto_start_tick: self.auto_start_tick,
            walk_ticks: self.walk_ticks,
            setup_ticks: self.mode.load_ticks,
            ticks_spent: self.mode.auto_ticks.saturating_sub(self.ticks_remaining),
            ticks_remaining: self.ticks_remaining,
            total_auto_ticks: self.mode.auto_ticks,
            sample_id: self.sample_id,
            holding_end_gate: false,
        })
    }

    pub(crate) fn start_run(&mut self, now: SimTick) {
        assert_eq!(self.stage, ProcessStage::Loaded);
        self.auto_start_tick = now;
        self.stage = ProcessStage::Running;
    }

    /// Returns true exactly on the transition to physical completion.
    pub(crate) fn tick_run(&mut self, now: SimTick) -> bool {
        if self.stage != ProcessStage::Running || now <= self.auto_start_tick {
            return false;
        }
        self.ticks_remaining = self.ticks_remaining.saturating_sub(1);
        if self.ticks_remaining != 0 {
            return false;
        }
        self.stage = ProcessStage::CompletedInChamber;
        true
    }
}

impl StationState {
    pub(crate) fn holds_finished_sample(&self, mode: Option<EquipmentModeSpec>) -> bool {
        self.output_capacity() == 0
            || mode
                .is_some_and(|m| m.completion_disposition == CompletionDisposition::HoldInChamber)
    }

    pub(crate) fn stage_load(&mut self, mut process: ProcessRun, now: SimTick) {
        assert!(self.autonomous_process.is_none() && self.active_batch.is_none());
        process.operation = self.equipment.operation;
        if process.mode.start_trigger == StartTrigger::ImmediateOnLoad {
            process.start_run(now);
        }
        self.autonomous_process = Some(process);
    }

    pub(crate) fn detach_order(&mut self) {
        if let Some(p) = self.autonomous_process.as_mut() {
            p.task_ref = None;
        }
    }

    pub(crate) fn take_process(&mut self) -> Option<ProcessRun> {
        self.autonomous_process.take()
    }
}

impl super::batch::BatchMemberRun {
    pub(crate) fn detach_order(&mut self) {
        self.task_ref = None;
    }
}

impl super::BatchProcessRun {
    pub(crate) fn start_batch(&mut self, now: SimTick) {
        self.awaiting_start = false;
        self.auto_start_tick = now;
    }
}

impl StationState {
    pub(crate) fn running_id(&self) -> Option<ProcessId> {
        self.autonomous_process
            .as_ref()
            .filter(|p| p.stage == ProcessStage::Running)
            .map(|p| p.id)
            .or_else(|| {
                self.active_batch
                    .as_ref()
                    .filter(|b| !b.awaiting_start && b.ticks_remaining > 0)
                    .map(|b| b.id)
            })
    }
}
