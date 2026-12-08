use super::{
    SCENARIO_SCHEMA_S1, SCENARIO_SCHEMA_S2, SCENARIO_SCHEMA_S3, SCENARIO_SCHEMA_S4,
    SCENARIO_SCHEMA_S5, SCENARIO_SCHEMA_S6, SCENARIO_SCHEMA_S7, SCENARIO_SCHEMA_S8,
    SCENARIO_SCHEMA_S9, SCENARIO_SCHEMA_S10, ScenarioDef, ScenarioError,
};
use std::collections::HashSet;

impl ScenarioDef {
    /// Validates all structural invariants of an S1–S10 scenario before initializing a world.
    pub fn validate(&self) -> Result<(), ScenarioError> {
        let is_s1 = self.schema_version == SCENARIO_SCHEMA_S1;
        let is_s2 = self.schema_version == SCENARIO_SCHEMA_S2;
        let is_s3 = self.schema_version == SCENARIO_SCHEMA_S3;
        let is_s4 = self.schema_version == SCENARIO_SCHEMA_S4;
        let is_s5 = self.schema_version == SCENARIO_SCHEMA_S5;
        let is_s6 = self.schema_version == SCENARIO_SCHEMA_S6;
        let is_s7 = self.schema_version == SCENARIO_SCHEMA_S7;
        let is_s8 = self.schema_version == SCENARIO_SCHEMA_S8;
        let is_s9 = self.schema_version == SCENARIO_SCHEMA_S9;
        let is_s10 = self.schema_version == SCENARIO_SCHEMA_S10;
        if !is_s1
            && !is_s2
            && !is_s3
            && !is_s4
            && !is_s5
            && !is_s6
            && !is_s7
            && !is_s8
            && !is_s9
            && !is_s10
        {
            return Err(ScenarioError::UnsupportedSchema {
                found: self.schema_version.clone(),
                expected: "pd-world-s1..s10-scenario-v1",
            });
        }
        if self.room.width < 3 || self.room.height < 3 {
            return Err(ScenarioError::InvalidRoomDimensions {
                width: self.room.width,
                height: self.room.height,
            });
        }
        for &obs in &self.obstacles {
            if !self.room.contains(obs) {
                return Err(ScenarioError::OutOfBounds {
                    label: "obstacle",
                    pos: obs,
                    room: self.room,
                });
            }
        }

        let mut station_ids = HashSet::new();
        let mut station_footprints = HashSet::new();
        for st in std::iter::once(&self.station).chain(self.extra_stations.iter()) {
            if !station_ids.insert(st.id) {
                return Err(ScenarioError::DuplicateStationId { station_id: st.id });
            }
            if !self.room.contains(st.footprint_pos) {
                return Err(ScenarioError::OutOfBounds {
                    label: "station footprint",
                    pos: st.footprint_pos,
                    room: self.room,
                });
            }
            if !self.room.contains(st.interaction_pos) {
                return Err(ScenarioError::OutOfBounds {
                    label: "station interaction spot",
                    pos: st.interaction_pos,
                    room: self.room,
                });
            }
            if st.footprint_pos == st.interaction_pos {
                return Err(ScenarioError::StationAndInteractionOverlap {
                    pos: st.footprint_pos,
                });
            }
            if self.obstacles.contains(&st.footprint_pos) {
                return Err(ScenarioError::EntityOnObstacle {
                    label: "station footprint",
                    pos: st.footprint_pos,
                });
            }
            if st.default_check_duration_ticks == 0 {
                return Err(ScenarioError::InvalidDuration {
                    duration_ticks: st.default_check_duration_ticks,
                });
            }
            if st.default_auto_setup_ticks == 0 {
                return Err(ScenarioError::InvalidDuration {
                    duration_ticks: st.default_auto_setup_ticks,
                });
            }
            if st.default_auto_run_ticks == 0 {
                return Err(ScenarioError::InvalidDuration {
                    duration_ticks: st.default_auto_run_ticks,
                });
            }
            station_footprints.insert(st.footprint_pos);
        }

        if !self.extra_workers.is_empty()
            && !is_s5
            && !is_s6
            && !is_s7
            && !is_s8
            && !is_s9
            && !is_s10
        {
            return Err(ScenarioError::SchemaForbidsExtraWorkers);
        }

        let mut slot_ids = HashSet::new();
        for slot in &self.storage_slots {
            if !slot_ids.insert(slot.id) {
                return Err(ScenarioError::DuplicateStorageSlotId { slot_id: slot.id });
            }
            if !self.room.contains(slot.pos) {
                return Err(ScenarioError::OutOfBounds {
                    label: "storage slot",
                    pos: slot.pos,
                    room: self.room,
                });
            }
            if !self.room.contains(slot.interaction_pos) {
                return Err(ScenarioError::OutOfBounds {
                    label: "storage slot interaction",
                    pos: slot.interaction_pos,
                    room: self.room,
                });
            }
            if self.obstacles.contains(&slot.pos) || station_footprints.contains(&slot.pos) {
                return Err(ScenarioError::EntityOnObstacle {
                    label: "storage slot",
                    pos: slot.pos,
                });
            }
        }

        if let Some(reag) = &self.reagent {
            if !self.room.contains(reag.stock_pos) {
                return Err(ScenarioError::OutOfBounds {
                    label: "reagent stock",
                    pos: reag.stock_pos,
                    room: self.room,
                });
            }
            if !self.room.contains(reag.interaction_pos) {
                return Err(ScenarioError::OutOfBounds {
                    label: "reagent interaction",
                    pos: reag.interaction_pos,
                    room: self.room,
                });
            }
            if self.obstacles.contains(&reag.stock_pos)
                || station_footprints.contains(&reag.stock_pos)
            {
                return Err(ScenarioError::EntityOnObstacle {
                    label: "reagent stock",
                    pos: reag.stock_pos,
                });
            }
        }

        let mut sample_ids = HashSet::new();
        for smp in &self.samples {
            if !sample_ids.insert(smp.id) {
                return Err(ScenarioError::DuplicateSampleId { sample_id: smp.id });
            }
            if !slot_ids.contains(&smp.home_slot) {
                return Err(ScenarioError::UnknownSampleHomeSlot {
                    sample_id: smp.id,
                    slot_id: smp.home_slot,
                });
            }
        }

        let mut worker_ids = HashSet::new();
        for w in std::iter::once(&self.worker).chain(self.extra_workers.iter()) {
            if !worker_ids.insert(w.id) {
                return Err(ScenarioError::DuplicateWorkerId { worker_id: w.id });
            }
            if !self.room.contains(w.pos) {
                return Err(ScenarioError::OutOfBounds {
                    label: "worker",
                    pos: w.pos,
                    room: self.room,
                });
            }
            if station_footprints.contains(&w.pos) {
                return Err(ScenarioError::WorkerOnStationFootprint { pos: w.pos });
            }
            if self.obstacles.contains(&w.pos) {
                return Err(ScenarioError::EntityOnObstacle {
                    label: "worker",
                    pos: w.pos,
                });
            }
        }

        if is_s1 {
            if !self.obstacles.is_empty() {
                return Err(ScenarioError::S1ForbidsObstacles);
            }
            if self.worker.pos != self.station.interaction_pos {
                return Err(ScenarioError::WorkerNotAtInteractionSpot {
                    worker_pos: self.worker.pos,
                    interaction_pos: self.station.interaction_pos,
                });
            }
        }
        for task in &self.initial_tasks {
            if !station_ids.contains(&task.station_id) {
                return Err(ScenarioError::UnknownTaskStation {
                    station_id: task.station_id,
                });
            }
            if let Some(wid) = task.assigned_worker
                && !worker_ids.contains(&wid)
            {
                return Err(ScenarioError::UnknownAssignedWorker { worker_id: wid });
            }
            if let Some(sid) = task.sample_id
                && !sample_ids.contains(&sid)
            {
                return Err(ScenarioError::UnknownTaskSample { sample_id: sid });
            }
            if let Some(follow) = &task.followup {
                if !station_ids.contains(&follow.station_id) {
                    return Err(ScenarioError::UnknownTaskStation {
                        station_id: follow.station_id,
                    });
                }
                if follow.load_ticks == 0 || follow.auto_ticks == 0 || follow.unload_ticks == 0 {
                    return Err(ScenarioError::InvalidDuration { duration_ticks: 0 });
                }
            }
            let d = task.duration_ticks.unwrap_or(if task.autonomous {
                self.station.default_auto_setup_ticks
            } else {
                self.station.default_check_duration_ticks
            });
            if d == 0 {
                return Err(ScenarioError::InvalidDuration { duration_ticks: 0 });
            }
            if task.autonomous {
                let auto_d = task
                    .auto_ticks
                    .unwrap_or(self.station.default_auto_run_ticks);
                if auto_d == 0 {
                    return Err(ScenarioError::InvalidDuration { duration_ticks: 0 });
                }
            }
        }
        Ok(())
    }
}
