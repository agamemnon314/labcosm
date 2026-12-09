use super::{
    SCENARIO_SCHEMA_S1, SCENARIO_SCHEMA_S2, SCENARIO_SCHEMA_S3, SCENARIO_SCHEMA_S4,
    SCENARIO_SCHEMA_S5, SCENARIO_SCHEMA_S6, SCENARIO_SCHEMA_S7, SCENARIO_SCHEMA_S8,
    SCENARIO_SCHEMA_S9, SCENARIO_SCHEMA_S10, SCENARIO_SCHEMA_S11, SCENARIO_SCHEMA_S13,
    SCENARIO_SCHEMA_S14, SCENARIO_SCHEMA_S15, SCENARIO_SCHEMA_S16, SCENARIO_SCHEMA_S17,
    ScenarioDef, ScenarioError,
};
use crate::GridPos;
use crate::catalog::expand_footprint_cells;
use crate::ids::{SampleId, StationId, StorageSlotId, WorkerId};
use std::collections::HashSet;

struct PhysicalIds {
    station_ids: HashSet<StationId>,
    station_footprints: HashSet<GridPos>,
    worker_ids: HashSet<WorkerId>,
    sample_ids: HashSet<SampleId>,
    reagent_ids: HashSet<crate::ReagentId>,
}
impl ScenarioDef {
    pub fn validate(&self) -> Result<(), ScenarioError> {
        let PhysicalIds {
            station_ids,
            station_footprints,
            worker_ids,
            sample_ids,
            reagent_ids,
        } = self.clone().split().0.validate_entities()?;
        self.validate_initial_tasks(&station_ids, &worker_ids, &sample_ids)?;
        self.validate_task_graph(
            &station_ids,
            &station_footprints,
            &worker_ids,
            &sample_ids,
            &reagent_ids,
        )?;
        self.validate_sops_and_orders(
            &station_ids,
            &station_footprints,
            &worker_ids,
            &sample_ids,
            &reagent_ids,
        )
    }

    fn validate_initial_tasks(
        &self,
        station_ids: &HashSet<StationId>,
        worker_ids: &HashSet<WorkerId>,
        sample_ids: &HashSet<SampleId>,
    ) -> Result<(), ScenarioError> {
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

impl super::PhysicalScenarioDef {
    pub fn validate(&self) -> Result<(), ScenarioError> {
        self.validate_entities().map(|_| ())
    }

    fn validate_entities(&self) -> Result<PhysicalIds, ScenarioError> {
        let is_s1 = self.schema_version == SCENARIO_SCHEMA_S1;
        self.validate_schema_and_room()?;
        let (station_ids, station_footprints) = self.validate_stations()?;
        self.validate_extra_worker_schema()?;
        let slot_ids = self.validate_storage_slots(&station_footprints)?;
        self.validate_reagent(&station_footprints)?;
        let reagent_ids = self.validate_reagent_catalog(&station_footprints)?;
        self.validate_environment(&station_footprints)?;
        let sample_ids = self.validate_samples(&slot_ids)?;
        self.validate_thermal_samples()?;
        let worker_ids = self.validate_workers(&station_footprints)?;
        if is_s1 {
            self.validate_s1_rules()?;
        }
        Ok(PhysicalIds {
            station_ids,
            station_footprints,
            worker_ids,
            sample_ids,
            reagent_ids,
        })
    }
    fn validate_schema_and_room(&self) -> Result<(), ScenarioError> {
        const KNOWN_SCHEMAS: [&str; 16] = [
            SCENARIO_SCHEMA_S1,
            SCENARIO_SCHEMA_S2,
            SCENARIO_SCHEMA_S3,
            SCENARIO_SCHEMA_S4,
            SCENARIO_SCHEMA_S5,
            SCENARIO_SCHEMA_S6,
            SCENARIO_SCHEMA_S7,
            SCENARIO_SCHEMA_S8,
            SCENARIO_SCHEMA_S9,
            SCENARIO_SCHEMA_S10,
            SCENARIO_SCHEMA_S11,
            SCENARIO_SCHEMA_S13,
            SCENARIO_SCHEMA_S14,
            SCENARIO_SCHEMA_S15,
            SCENARIO_SCHEMA_S16,
            SCENARIO_SCHEMA_S17,
        ];
        if !KNOWN_SCHEMAS.contains(&self.schema_version.as_str()) {
            return Err(ScenarioError::UnsupportedSchema {
                found: self.schema_version.clone(),
                expected: "pd-world-s1..s17-scenario-v1",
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
        Ok(())
    }

    fn validate_extra_worker_schema(&self) -> Result<(), ScenarioError> {
        const MULTI_WORKER_SCHEMAS: [&str; 12] = [
            SCENARIO_SCHEMA_S5,
            SCENARIO_SCHEMA_S6,
            SCENARIO_SCHEMA_S7,
            SCENARIO_SCHEMA_S8,
            SCENARIO_SCHEMA_S9,
            SCENARIO_SCHEMA_S10,
            SCENARIO_SCHEMA_S11,
            SCENARIO_SCHEMA_S13,
            SCENARIO_SCHEMA_S14,
            SCENARIO_SCHEMA_S15,
            SCENARIO_SCHEMA_S16,
            SCENARIO_SCHEMA_S17,
        ];
        if !self.extra_workers.is_empty()
            && !MULTI_WORKER_SCHEMAS.contains(&self.schema_version.as_str())
        {
            return Err(ScenarioError::SchemaForbidsExtraWorkers);
        }
        Ok(())
    }

    fn validate_stations(&self) -> Result<(HashSet<StationId>, HashSet<GridPos>), ScenarioError> {
        let mut station_ids = HashSet::new();
        let mut station_footprints = HashSet::new();
        for st in std::iter::once(&self.station).chain(self.extra_stations.iter()) {
            if !station_ids.insert(st.id) {
                return Err(ScenarioError::DuplicateStationId { station_id: st.id });
            }
            if !st.footprint_size.is_valid() {
                return Err(ScenarioError::InvalidFootprintSize {
                    station_id: st.id,
                    width: st.footprint_size.width,
                    height: st.footprint_size.height,
                });
            }
            for fp in expand_footprint_cells(st.footprint_pos, st.footprint_size) {
                if !self.room.contains(fp) {
                    return Err(ScenarioError::OutOfBounds {
                        label: "station footprint",
                        pos: fp,
                        room: self.room,
                    });
                }
                if self.obstacles.contains(&fp) {
                    return Err(ScenarioError::EntityOnObstacle {
                        label: "station footprint",
                        pos: fp,
                    });
                }
                if !station_footprints.insert(fp) {
                    return Err(ScenarioError::StationFootprintOverlap {
                        station_id: st.id,
                        pos: fp,
                    });
                }
            }
            if let Some(mode) = st.physical_mode
                && [mode.load_ticks, mode.auto_ticks, mode.unload_ticks].contains(&0)
            {
                return Err(ScenarioError::InvalidDuration { duration_ticks: 0 });
            }
            for dur in [
                st.default_check_duration_ticks,
                st.default_auto_setup_ticks,
                st.default_auto_run_ticks,
            ] {
                if dur == 0 {
                    return Err(ScenarioError::InvalidDuration {
                        duration_ticks: dur,
                    });
                }
            }
            if st.batch_spec.capacity_units == 0 {
                return Err(ScenarioError::InvalidTaskGraph {
                    reason: format!("station {} batch capacity_units must be >= 1", st.id),
                });
            }
        }
        self.validate_station_interaction_spots(&station_footprints)?;
        Ok((station_ids, station_footprints))
    }

    fn validate_station_interaction_spots(
        &self,
        station_footprints: &HashSet<GridPos>,
    ) -> Result<(), ScenarioError> {
        for st in std::iter::once(&self.station).chain(self.extra_stations.iter()) {
            let mut seen_spots = HashSet::new();
            for spot in
                std::iter::once(st.interaction_pos).chain(st.extra_interaction_pos.iter().copied())
            {
                if !seen_spots.insert(spot) {
                    return Err(ScenarioError::DuplicateInteractionSpot {
                        station_id: st.id,
                        pos: spot,
                    });
                }
                if !self.room.contains(spot) {
                    return Err(ScenarioError::OutOfBounds {
                        label: "station interaction spot",
                        pos: spot,
                        room: self.room,
                    });
                }
                if station_footprints.contains(&spot) {
                    return Err(ScenarioError::StationAndInteractionOverlap { pos: spot });
                }
                if self.obstacles.contains(&spot) {
                    return Err(ScenarioError::EntityOnObstacle {
                        label: "station interaction spot",
                        pos: spot,
                    });
                }
            }
        }
        Ok(())
    }

    fn validate_storage_slots(
        &self,
        station_footprints: &HashSet<GridPos>,
    ) -> Result<HashSet<StorageSlotId>, ScenarioError> {
        let mut slot_ids = HashSet::new();
        for slot in &self.storage_slots {
            if slot.transfer_ticks == 0 {
                return Err(ScenarioError::InvalidDuration { duration_ticks: 0 });
            }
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
        Ok(slot_ids)
    }

    fn validate_reagent(&self, station_footprints: &HashSet<GridPos>) -> Result<(), ScenarioError> {
        let Some(reag) = &self.reagent else {
            return Ok(());
        };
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
        if self.obstacles.contains(&reag.stock_pos) || station_footprints.contains(&reag.stock_pos)
        {
            return Err(ScenarioError::EntityOnObstacle {
                label: "reagent stock",
                pos: reag.stock_pos,
            });
        }
        Ok(())
    }

    fn validate_samples(
        &self,
        slot_ids: &HashSet<StorageSlotId>,
    ) -> Result<HashSet<SampleId>, ScenarioError> {
        let mut sample_ids = HashSet::new();
        let mut occupied_slots = HashSet::new();
        for smp in &self.samples {
            if !sample_ids.insert(smp.id) {
                return Err(ScenarioError::DuplicateSampleId { sample_id: smp.id });
            }
            if !occupied_slots.insert(smp.home_slot) {
                return Err(ScenarioError::OccupiedHomeSlot {
                    slot_id: smp.home_slot,
                });
            }
            if !slot_ids.contains(&smp.home_slot) {
                return Err(ScenarioError::UnknownSampleHomeSlot {
                    sample_id: smp.id,
                    slot_id: smp.home_slot,
                });
            }
        }
        Ok(sample_ids)
    }

    fn validate_workers(
        &self,
        station_footprints: &HashSet<GridPos>,
    ) -> Result<HashSet<WorkerId>, ScenarioError> {
        let mut worker_ids = HashSet::new();
        for w in std::iter::once(&self.worker).chain(self.extra_workers.iter()) {
            if !worker_ids.insert(w.id) {
                return Err(ScenarioError::DuplicateWorkerId { worker_id: w.id });
            }
            if w.training.proficiency.rate_permille == 0 {
                return Err(ScenarioError::InvalidProficiency { worker_id: w.id });
            }
            if w.tray_capacity == 0 {
                return Err(ScenarioError::InvalidTrayCapacity {
                    worker_id: w.id,
                    tray_capacity: 0,
                });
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
            if let Some(sched) = &w.shift {
                if sched.cycle_ticks == 0 || sched.on_duty.is_empty() {
                    return Err(ScenarioError::InvalidShiftSchedule {
                        worker_id: w.id,
                        reason: "cycle_ticks must be >= 1 and on_duty windows non-empty".to_owned(),
                    });
                }
                for win in &sched.on_duty {
                    if win.start_tick >= win.end_tick || win.end_tick > sched.cycle_ticks {
                        return Err(ScenarioError::InvalidShiftSchedule {
                            worker_id: w.id,
                            reason: format!(
                                "window [{}, {}) out of cycle range 0..{}",
                                win.start_tick, win.end_tick, sched.cycle_ticks
                            ),
                        });
                    }
                }
            }
            if let Some(ergo) = &w.ergonomics
                && let Err(reason) = ergo.validate_bounds()
            {
                return Err(ScenarioError::InvalidWorkerErgonomics {
                    worker_id: w.id,
                    reason,
                });
            }
        }
        Ok(worker_ids)
    }

    fn validate_s1_rules(&self) -> Result<(), ScenarioError> {
        if !self.obstacles.is_empty() {
            return Err(ScenarioError::S1ForbidsObstacles);
        }
        if self.worker.pos != self.station.interaction_pos {
            return Err(ScenarioError::WorkerNotAtInteractionSpot {
                worker_pos: self.worker.pos,
                interaction_pos: self.station.interaction_pos,
            });
        }
        Ok(())
    }
}
