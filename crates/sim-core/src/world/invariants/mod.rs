mod extensions;
mod material;
mod path;
mod reservation;
mod structure;

use super::World;
use crate::ids::{StationId, StorageSlotId, TaskId, WorkerId};
use std::collections::HashSet;

pub(super) struct ValidatedEntityIds {
    pub(super) stations: HashSet<StationId>,
    pub(super) workers: HashSet<WorkerId>,
    pub(super) slots: HashSet<StorageSlotId>,
    pub(super) tasks: HashSet<TaskId>,
}

impl World {
    /// Validates all structural, uniqueness, conservation, and relational invariants before admitting a loaded snapshot.
    pub fn validate_invariants(&self) -> Result<(), String> {
        self.validate_mount()?;
        self.validate_physical_extensions()?;
        let ids = self.validate_structure_invariants()?;
        self.validate_path_invariants()?;
        if self.has_workflow() {
            self.validate_routes()?;
            self.validate_settlements()?;
        }
        self.validate_groups()?;
        self.validate_airlocks()?;
        self.validate_reservation_invariants(&ids.stations, &ids.workers, &ids.tasks)?;
        self.validate_material_invariants(&ids.stations, &ids.slots, &ids.tasks)?;
        Ok(())
    }
}
