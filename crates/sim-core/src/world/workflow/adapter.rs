use super::super::World;
use super::routes::Route;
use crate::{
    EquipmentModeSpec, JobId, MaterialClaim, ProcessId, ProcessStage, SampleId, SampleLocation,
    StationId, TaskId, TaskNode,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(in crate::world) struct WorkflowAdapter {
    pub(super) pending: BTreeMap<TaskId, super::settlement::Pending>,
    pub(super) handoffs: BTreeMap<SampleId, super::settlement::Handoff>,
    pub(super) routes: BTreeMap<JobId, Route>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) timings: BTreeMap<TaskId, RouteTiming>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct RouteTiming {
    pub(super) walk: u64,
    pub(super) manual: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ExecutionRef {
    Job(JobId),
    Process(ProcessId),
}

impl World {
    /// Both directions of the index are derived from workflow-owned bindings.
    pub fn workflow_bindings(&self) -> BTreeMap<TaskId, Vec<ExecutionRef>> {
        let mut index: BTreeMap<TaskId, Vec<ExecutionRef>> = BTreeMap::new();
        let Some(wf) = self.wf() else {
            return index;
        };
        for job in self.workers.iter().filter_map(|w| w.cur_job.as_ref()) {
            for &task in self.wf_job_leased_tasks(job.id) {
                index
                    .entry(task)
                    .or_default()
                    .push(ExecutionRef::Job(job.id));
            }
        }
        for (&pid, binding) in &wf.process_bindings {
            if self
                .stations
                .iter()
                .any(|s| s.autonomous_process.as_ref().is_some_and(|p| p.id == pid))
            {
                index
                    .entry(binding.task_id)
                    .or_default()
                    .push(ExecutionRef::Process(pid));
            }
        }
        for (&bid, binding) in &wf.batch_bindings {
            if self
                .stations
                .iter()
                .any(|s| s.active_batch.as_ref().is_some_and(|b| b.id == bid))
            {
                for m in binding.members.values() {
                    index
                        .entry(m.task_id)
                        .or_default()
                        .push(ExecutionRef::Process(bid));
                }
            }
        }
        index
    }

    pub fn tasks_for_execution(&self, key: ExecutionRef) -> Vec<TaskId> {
        self.workflow_bindings()
            .into_iter()
            .filter_map(|(id, items)| items.contains(&key).then_some(id))
            .collect()
    }

    pub(in crate::world) fn admitted_mode(
        &self,
        task: TaskId,
        load: u64,
        auto: u64,
        unload: u64,
    ) -> EquipmentModeSpec {
        let mut mode = EquipmentModeSpec::immediate(load, auto, unload);
        if let Some(TaskNode::Atomic { spec, .. }) = self.expect_wf().tasks.find_node(task) {
            mode.family_id = spec.facility.family_id;
            mode.role = spec.facility.role;
        }
        mode
    }

    pub(super) fn workflow_followup(&self, task: TaskId) -> Option<crate::FollowupStep> {
        let TaskNode::Atomic { spec, .. } = self.expect_wf().tasks.find_node(task)? else {
            return None;
        };
        match &spec.material.sample_flow {
            crate::SampleFlowSpec::Single { followup, .. } => followup.clone(),
            _ => None,
        }
    }
    pub(in crate::world) fn cancellation_requested(&self, task: TaskId) -> bool {
        matches!(
            self.expect_wf().tasks.find_node(task),
            Some(TaskNode::Atomic {
                cancel_requested: true,
                ..
            })
        )
    }

    pub(in crate::world) fn sample_available_to_unload(
        &self,
        station: StationId,
        id: SampleId,
    ) -> bool {
        let Some(si) = self.sample_idx(id) else {
            return false;
        };
        let sample = &self.samples[si];
        match sample.location {
            SampleLocation::StationOutput { station_id } => station == station_id,
            SampleLocation::InsideStation { station_id } if station == station_id => {
                self.station_idx(station)
                    .and_then(|i| self.stations[i].active_batch.as_ref())
                    .is_some_and(|b| {
                        b.members.iter().any(|m| {
                            !m.released
                                && (b.awaiting_start
                                    || m.available_in_chamber && m.ticks_remaining == 0)
                                && m.sample_id == Some(id)
                        })
                    })
                    || self.process(station).is_some_and(|p| {
                        matches!(
                            p.stage,
                            ProcessStage::CompletedInChamber | ProcessStage::Loaded
                        ) && p.sample_id == Some(id)
                            && sample.claim == Some(MaterialClaim::Process(p.id))
                    })
            }
            _ => false,
        }
    }
}
