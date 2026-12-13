mod effects;
mod extensions;
mod material;
mod path;
mod reservation;
mod self_check;
mod structure;
mod workflow;

use super::World;
use crate::ids::{StationId, StorageSlotId, WorkerId};
use std::collections::HashSet;

pub(super) struct ValidatedEntityIds {
    pub(super) stations: HashSet<StationId>,
    pub(super) workers: HashSet<WorkerId>,
    pub(super) slots: HashSet<StorageSlotId>,
}

impl World {
    /// Validates all structural, uniqueness, conservation, and relational invariants before admitting a loaded snapshot.
    pub fn validate_invariants(&self) -> Result<(), String> {
        self.validate_mount()?;
        self.validate_physical_extensions()?;
        self.validate_finish_effects()?;
        self.validate_bench_state()?;
        let ids = self.validate_structure_invariants()?;
        self.validate_path_invariants()?;
        let paused = self.wf_paused_jobs();
        self.validate_groups(&paused)?;
        self.validate_airlocks()?;
        self.validate_reservation_invariants(&ids.stations, &ids.workers)?;
        self.validate_material_invariants(&ids.stations, &ids.slots)?;
        self.validate_direct_self_checks()?;
        if self.has_workflow() {
            self.validate_workflow_invariants(&ids)?;
        }
        Ok(())
    }
}
