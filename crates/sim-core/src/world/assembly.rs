use super::workflow::WorkflowRuntime;
use super::*;
use crate::scenario::PhysicalScenarioDef;

fn build_workers(
    primary: crate::scenario::WorkerDef,
    extra: Vec<crate::scenario::WorkerDef>,
) -> Vec<WorkerState> {
    std::iter::once(primary)
        .chain(extra)
        .map(|w| WorkerState {
            training: w.training,
            load_experience_ticks: 0,
            id: w.id,
            name: w.name,
            role: w.role,
            pos: w.pos,
            skills: w.skills,
            tray_capacity: w.tray_capacity.max(1),
            shift: w.shift,
            ergonomics: w.ergonomics,
            gown: crate::catalog::CleanroomGown::LabCoat,
            gown_transition: None,
            fatigue_permille: 0,
            recovering_fatigue: false,
            supervising: Vec::new(),
            pather: PawnPather::idle(),
            cur_job: None,
            cur_driver: None,
            carried_reagents: BTreeMap::new(),
        })
        .collect()
}

fn build_stations(
    primary: crate::scenario::StationDef,
    extra: Vec<crate::scenario::StationDef>,
) -> Vec<StationState> {
    std::iter::once(primary)
        .chain(extra)
        .map(|st| StationState {
            id: st.id,
            name: st.name,
            archetype: st.archetype,
            footprint_pos: st.footprint_pos,
            footprint_size: st.footprint_size,
            interaction_pos: st.interaction_pos,
            extra_interaction_pos: st.extra_interaction_pos,
            default_check_duration_ticks: st.default_check_duration_ticks,
            default_auto_setup_ticks: st.default_auto_setup_ticks,
            default_auto_run_ticks: st.default_auto_run_ticks,
            batch_spec: st.batch_spec,
            physical_mode: st.physical_mode,
            equipment: st.equipment,
            supply_interrupted: false,
            service_state: Default::default(),
            reserve_left: st.equipment.room_protection.map_or(0, |d| d.reserve_ticks),
            required_skills: st.required_skills.unwrap_or(crate::SkillMask::NONE),
            autonomous_process: None,
            active_batch: None,
            machine_state: crate::task::MachineState::CleanReady,
        })
        .collect()
}

fn build_reagents(scenario: &PhysicalScenarioDef) -> BTreeMap<ReagentId, ReagentLedger> {
    let mut map = BTreeMap::new();
    if let Some(def) = &scenario.reagent {
        map.insert(ReagentId(1), ReagentLedger::from_def(def));
    }
    for typed in &scenario.reagents {
        map.insert(typed.id, ReagentLedger::from_typed_def(typed));
    }
    map
}

impl World {
    /// Legacy scene documents opt into the workflow even if initially empty.
    pub fn new(scenario: ScenarioDef) -> Result<Self, ScenarioError> {
        scenario.validate()?;
        let stations = build_stations(scenario.station.clone(), scenario.extra_stations.clone());
        let (mut tasks, next_tid, batch_orders) =
            sop_thermal_exec::assemble_initial_graph_and_orders(&scenario, &stations)?;
        let (physical, overlay) = scenario.split();
        let mut ids = UniqueIdsManager {
            next_task_id: next_tid,
            ..UniqueIdsManager::default()
        };
        for t in overlay.initial_tasks {
            let task_id = ids.alloc_task_id();
            let st_idx = stations
                .iter()
                .position(|s| s.id == t.station_id)
                .expect("validated initial task station");
            tasks.push_node(lower_initial_task(task_id, t, &stations[st_idx]));
        }

        let mut world = Self::assemble(physical, stations)?;
        world.ids = ids;
        world.workflow_runtime = Some(Box::new(WorkflowRuntime::new(
            tasks,
            overlay.dispatch_policy,
            overlay.sops,
            batch_orders,
        )));
        world.arbitrate_work(SimTick(0));
        world.refresh_airlocks();
        Ok(world)
    }

    pub fn new_physical_only(scenario: PhysicalScenarioDef) -> Result<Self, ScenarioError> {
        scenario.validate()?;
        let stations = build_stations(scenario.station.clone(), scenario.extra_stations.clone());
        Self::assemble(scenario, stations)
    }

    #[must_use]
    pub fn has_workflow(&self) -> bool {
        self.workflow_runtime.is_some()
    }

    #[must_use]
    pub fn mounted_policy(&self) -> Option<&DispatchPolicy> {
        self.workflow_runtime
            .as_deref()
            .map(|wf| &wf.dispatch_policy)
    }

    pub(super) fn validate_mount(&self) -> Result<(), String> {
        if self.has_workflow() {
            return Ok(());
        }
        if self.ids.next_task_id != 1 || self.ids.next_request_id != 1 {
            return Err("workflow data in a physical-only world".into());
        }
        Ok(())
    }

    fn assemble(
        scenario: PhysicalScenarioDef,
        stations: Vec<StationState>,
    ) -> Result<Self, ScenarioError> {
        let workers = build_workers(scenario.worker.clone(), scenario.extra_workers.clone());
        let storage_slots = scenario
            .storage_slots
            .iter()
            .cloned()
            .map(|s| StorageSlotState {
                room_supplied: s.room_supplied,
                transfer_ticks: s.transfer_ticks,
                id: s.id,
                name: s.name,
                pos: s.pos,
                interaction_pos: s.interaction_pos,
                reserved_for_sample: None,
                storage_condition: s.storage_condition,
            })
            .collect();
        let samples = scenario
            .samples
            .iter()
            .cloned()
            .map(|smp| SampleState {
                id: smp.id,
                name: smp.name,
                home_slot: smp.home_slot,
                location: SampleLocation::StorageSlot {
                    slot_id: smp.home_slot,
                },
                claim: None,
                last_process: None,
                completed_stations: Vec::new(),
                container: smp.container,
                storage_condition: smp.storage_condition,
                container_protection: smp.container_protection,
                max_ambient_exposure_ticks: smp.max_ambient_exposure_ticks,
                ambient_exposure_ticks: 0,
                thermally_compromised: false,
            })
            .collect();
        let reagents = build_reagents(&scenario);

        let environment = build_environment(
            scenario.room,
            &scenario.obstacles,
            &scenario.doors,
            &scenario.room_zones,
        )
        .map_err(|err| ScenarioError::InvalidTaskGraph {
            reason: format!("environment topology error: {err:?}"),
        })?;

        let mut world = Self {
            quantities: crate::material::quantities::QuantityInventory::from_samples(
                &scenario.samples,
            )
            .map_err(|reason| ScenarioError::InvalidTaskGraph { reason })?,
            scenario_id: scenario.id,
            scenario_title: scenario.title,
            room: scenario.room,
            obstacles: scenario.obstacles,
            clock: TickManager::new(),
            ids: UniqueIdsManager::default(),
            workers,
            stations,
            storage_slots,
            samples,
            reagents,
            reservations: ReservationManager::default(),
            coop_sessions: Vec::new(),
            rest_destinations: Default::default(),
            stop_requests: Default::default(),
            completions: Vec::new(),
            cancellations: Vec::new(),
            physical_events: Default::default(),
            workflow_runtime: None,
            logs: EventLog::with_init(SimTick(0), "init", "世界初始化完成（准备接受实验指令）"),
            next_command_seq: 1,
            command_log: Vec::new(),
            environment,
            institution: scenario.institution,
            schedule_policy: scenario.schedule_policy,
            nav: NavigationGrid::default(),
            path_ws: ScratchSearchWorkspace::default(),
        };
        world.rebuild_nav_grid();
        world
            .complete_gate_layout()
            .map_err(|reason| ScenarioError::InvalidTaskGraph { reason })?;
        world
            .validate_equipment_definitions()
            .map_err(|reason| ScenarioError::InvalidTaskGraph { reason })?;
        world.init_workers_ergonomics();
        world.refresh_airlocks();
        Ok(world)
    }
}
