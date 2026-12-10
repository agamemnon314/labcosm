use super::*;

/// A complete scene with no implicit graph, orders or dispatch policy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhysicalScenarioDef {
    pub schema_version: String,
    pub id: String,
    pub title: String,
    pub room: RoomRect,
    pub worker: WorkerDef,
    #[serde(default)]
    pub extra_workers: Vec<WorkerDef>,
    pub station: StationDef,
    #[serde(default)]
    pub extra_stations: Vec<StationDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub obstacles: Vec<GridPos>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doors: Vec<crate::environment::DoorDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub room_zones: Vec<crate::environment::RoomZoneDef>,
    #[serde(default)]
    pub storage_slots: Vec<StorageSlotDef>,
    #[serde(default)]
    pub samples: Vec<SampleDef>,
    #[serde(default)]
    pub reagent: Option<ReagentSupplyDef>,
    #[serde(default)]
    pub reagents: Vec<TypedReagentSupplyDef>,
    #[serde(default, skip_serializing_if = "crate::InstitutionProfile::is_default")]
    pub institution: crate::InstitutionProfile,
    #[serde(default, skip_serializing_if = "crate::SchedulePolicy::is_default")]
    pub schedule_policy: crate::SchedulePolicy,
}

/// Optional control definitions applied once, at assembly.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowScenarioOverlay {
    #[serde(default)]
    pub initial_tasks: Vec<InitialTaskDef>,
    #[serde(default)]
    pub task_graph: Option<TaskGraphDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sops: Vec<SopDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub batch_orders: Vec<BatchOrderDef>,
    #[serde(default, skip_serializing_if = "DispatchPolicy::is_default")]
    pub dispatch_policy: DispatchPolicy,
}

impl ScenarioDef {
    #[must_use]
    pub fn split(self) -> (PhysicalScenarioDef, WorkflowScenarioOverlay) {
        let Self {
            schema_version,
            id,
            title,
            room,
            worker,
            extra_workers,
            station,
            extra_stations,
            obstacles,
            doors,
            room_zones,
            storage_slots,
            samples,
            reagent,
            reagents,
            institution,
            schedule_policy,
            initial_tasks,
            task_graph,
            sops,
            batch_orders,
            dispatch_policy,
        } = self;
        (
            PhysicalScenarioDef {
                schema_version,
                id,
                title,
                room,
                worker,
                extra_workers,
                station,
                extra_stations,
                obstacles,
                doors,
                room_zones,
                storage_slots,
                samples,
                reagent,
                reagents,
                institution,
                schedule_policy,
            },
            WorkflowScenarioOverlay {
                initial_tasks,
                task_graph,
                sops,
                batch_orders,
                dispatch_policy,
            },
        )
    }
}

impl PhysicalScenarioDef {
    #[must_use]
    pub fn with_workflow(self, overlay: WorkflowScenarioOverlay) -> ScenarioDef {
        let Self {
            schema_version,
            id,
            title,
            room,
            worker,
            extra_workers,
            station,
            extra_stations,
            obstacles,
            doors,
            room_zones,
            storage_slots,
            samples,
            reagent,
            reagents,
            institution,
            schedule_policy,
        } = self;
        let WorkflowScenarioOverlay {
            initial_tasks,
            task_graph,
            sops,
            batch_orders,
            dispatch_policy,
        } = overlay;
        ScenarioDef {
            schema_version,
            id,
            title,
            room,
            worker,
            extra_workers,
            station,
            extra_stations,
            obstacles,
            doors,
            room_zones,
            storage_slots,
            samples,
            reagent,
            reagents,
            institution,
            schedule_policy,
            initial_tasks,
            task_graph,
            sops,
            batch_orders,
            dispatch_policy,
        }
    }
}
