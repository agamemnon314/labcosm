use super::{GridPos, RoomRect, SCENARIO_SCHEMA_S11, ScenarioDef, StationDef, WorkerDef};
use crate::ids::{ReagentId, SkillMask, StationId, TaskId, WorkerId};
use crate::material::TypedReagentSupplyDef;
use crate::task::{
    AtomicTaskSpec, CostSpec, FacilitySpec, FacilityTarget, InterruptPolicy, MaterialSpec,
    PersonnelSpec, PrecedenceEdge, PrecedenceKind, ReagentAmount, SampleFlowSpec, StationBatchSpec,
    TaskGraphDef, TaskNodeDef, TimeSpec, WindowPolicy,
};
use crate::time::SimTick;
use crate::worker::{ShiftSchedule, ShiftWindow};

fn s12_workers() -> (WorkerDef, Vec<WorkerDef>) {
    let skills = SkillMask::PURIFICATION.with(SkillMask::DOCUMENTATION);
    let day_shift = Some(ShiftSchedule {
        cycle_ticks: 20,
        on_duty: vec![ShiftWindow {
            start_tick: 0,
            end_tick: 12,
        }],
    });
    let night_shift = Some(ShiftSchedule {
        cycle_ticks: 20,
        on_duty: vec![ShiftWindow {
            start_tick: 12,
            end_tick: 20,
        }],
    });
    let w1 = WorkerDef {
        id: WorkerId(1),
        name: "白班主责陈澄".to_owned(),
        pos: GridPos { x: 3, y: 3 },
        skills,
        tray_capacity: 2,
        shift: day_shift.clone(),
        ..WorkerDef::default()
    };
    let w2 = WorkerDef {
        id: WorkerId(2),
        name: "白班协同林岚".to_owned(),
        pos: GridPos { x: 2, y: 3 },
        skills,
        tray_capacity: 1,
        shift: day_shift,
        ..WorkerDef::default()
    };
    let w3 = WorkerDef {
        id: WorkerId(3),
        name: "夜班专员周舟".to_owned(),
        pos: GridPos { x: 6, y: 4 },
        skills,
        tray_capacity: 2,
        shift: night_shift,
        ..WorkerDef::default()
    };
    (w1, vec![w2, w3])
}

fn s12_stations() -> (StationDef, Vec<StationDef>) {
    let s1 = StationDef {
        id: StationId(1),
        name: "200L 生物反应器".to_owned(),
        footprint_pos: GridPos { x: 3, y: 2 },
        interaction_pos: GridPos { x: 3, y: 3 },
        default_check_duration_ticks: 4,
        default_auto_setup_ticks: 2,
        default_auto_run_ticks: 4,
        batch_spec: StationBatchSpec::default(),
        ..StationDef::default()
    };
    let s2 = StationDef {
        id: StationId(2),
        name: "QC 复核与交接台".to_owned(),
        footprint_pos: GridPos { x: 6, y: 2 },
        interaction_pos: GridPos { x: 6, y: 3 },
        default_check_duration_ticks: 4,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 2,
        batch_spec: StationBatchSpec::default(),
        ..StationDef::default()
    };
    (s1, vec![s2])
}

fn s12_t1_assembly() -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(1),
        name: "双人生物反应器装配与投料".to_owned(),
        parent_id: Some(TaskId(100)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(1),
                },
                ..FacilitySpec::default()
            },
            personnel: PersonnelSpec {
                worker_count: 2,
                required_skills: SkillMask::PURIFICATION,
                attention_permille: 1000,
            },
            material: MaterialSpec {
                consumes: vec![ReagentAmount {
                    reagent_id: ReagentId(1),
                    amount: 1,
                }],
                produces: Vec::new(),
                sample_flow: SampleFlowSpec::None,
            },
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks: 4,
                auto_ticks: 4,
                unload_ticks: 1,
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy: InterruptPolicy::NonPreemptive,
            },
            cost: CostSpec {
                fixed_cost_milli: 1000,
                facility_rate_milli_per_tick: 100,
                labor_rate_milli_per_tick: 50,
                tardiness_penalty_milli_per_tick: 0,
                priority: 200,
            },
        }),
    }
}

fn s12_t2_handoff() -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(2),
        name: "跨班次连续复核记录".to_owned(),
        parent_id: Some(TaskId(100)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(2),
                },
                ..FacilitySpec::default()
            },
            personnel: PersonnelSpec {
                worker_count: 1,
                required_skills: SkillMask::DOCUMENTATION,
                attention_permille: 1000,
            },
            material: MaterialSpec::default(),
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks: 7,
                auto_ticks: 0,
                unload_ticks: 1,
                release_tick: SimTick(7),
                due_tick: None,
                interrupt_policy: InterruptPolicy::PreemptResume,
            },
            cost: CostSpec {
                fixed_cost_milli: 0,
                facility_rate_milli_per_tick: 0,
                labor_rate_milli_per_tick: 40,
                tardiness_penalty_milli_per_tick: 0,
                priority: 100,
            },
        }),
    }
}

fn s12_t3_recheck() -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(3),
        name: "双人罐体复检与清场".to_owned(),
        parent_id: Some(TaskId(100)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(1),
                },
                ..FacilitySpec::default()
            },
            personnel: PersonnelSpec {
                worker_count: 2,
                required_skills: SkillMask::PURIFICATION,
                attention_permille: 1000,
            },
            material: MaterialSpec::default(),
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks: 4,
                auto_ticks: 0,
                unload_ticks: 1,
                release_tick: SimTick(14),
                due_tick: None,
                interrupt_policy: InterruptPolicy::NonPreemptive,
            },
            cost: CostSpec {
                fixed_cost_milli: 0,
                facility_rate_milli_per_tick: 80,
                labor_rate_milli_per_tick: 50,
                tardiness_penalty_milli_per_tick: 0,
                priority: 180,
            },
        }),
    }
}

fn s12_task_graph() -> TaskGraphDef {
    TaskGraphDef {
        nodes: vec![
            TaskNodeDef::Composite {
                id: TaskId(100),
                name: "S12 多人协同与双班次交接".to_owned(),
                parent_id: None,
                children: vec![TaskId(1), TaskId(2), TaskId(3)],
                optional: false,
            },
            s12_t1_assembly(),
            s12_t2_handoff(),
            s12_t3_recheck(),
        ],
        edges: vec![PrecedenceEdge {
            from: TaskId(1),
            to: TaskId(3),
            kind: PrecedenceKind::EndToStart,
            min_lag: 0,
            max_lag: None,
            window_policy: WindowPolicy::HardExpire,
        }],
    }
}

impl ScenarioDef {
    /// S12 flagship: 2-worker cooperative assembly + arrival barrier + shift calendar handoff.
    #[must_use]
    pub fn s12_coop_shift_lab_default() -> Self {
        let (worker, extra_workers) = s12_workers();
        let (station, extra_stations) = s12_stations();
        Self {
            schema_version: SCENARIO_SCHEMA_S11.to_owned(),
            id: "s12-coop-shift-lab".to_owned(),
            title: "S12 多人协同装配与双班次交接实验室".to_owned(),
            room: RoomRect {
                width: 12,
                height: 8,
            },
            worker,
            extra_workers,
            station,
            extra_stations,
            obstacles: Vec::new(),
            storage_slots: Vec::new(),
            samples: Vec::new(),
            reagent: None,
            reagents: vec![TypedReagentSupplyDef {
                id: ReagentId(1),
                name: "无菌装配缓冲液".to_owned(),
                stock_pos: GridPos { x: 3, y: 5 },
                interaction_pos: GridPos { x: 3, y: 4 },
                initial_stock: 4,
                unit_cost_milli: 250,
                ..TypedReagentSupplyDef::default()
            }],
            initial_tasks: Vec::new(),
            task_graph: Some(s12_task_graph()),
            institution: crate::InstitutionProfile::default(),
            schedule_policy: crate::SchedulePolicy::default(),
            dispatch_policy: crate::job::DispatchPolicy::default(),
            sops: Vec::new(),
            batch_orders: Vec::new(),
            doors: Vec::new(),
            room_zones: Vec::new(),
        }
    }
}
