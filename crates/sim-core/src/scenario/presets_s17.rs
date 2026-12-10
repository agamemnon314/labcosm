use super::{PhysicalScenarioDef, SCENARIO_SCHEMA_S17, ScenarioDef, WorkflowScenarioOverlay};
use crate::{
    AtomicTaskSpec, Credential, CredentialPolicy, CredentialRule, CredentialScope, FacilityRole,
    FacilitySpec, FacilityTarget, FamilyId, PersonnelSpec, PrecedenceEdge, PrecedenceKind, SimTick,
    SkillMask, TaskGraphDef, TaskId, TaskNodeDef, TimeSpec, WindowPolicy,
};

impl PhysicalScenarioDef {
    /// A blueprint parsed directly, without deserializing control definitions.
    #[must_use]
    pub fn s17_bench() -> Self {
        serde_json::from_str(include_str!("../../../../scenarios/s17_physical.json"))
            .expect("built-in physical blueprint")
    }
}

impl ScenarioDef {
    /// Direct bench actions first. A small changeover graph is released at t=12.
    #[must_use]
    pub fn s17_pd_development() -> Self {
        let mut floor = PhysicalScenarioDef::s17_bench();
        floor.id = "s17_pd_development".into();
        floor.title = "S17 · PD 直接操作与小批换型".into();
        floor.station.batch_spec.max_cycles_before_cip = 1;
        let station_id = floor.station.id;
        let nodes = [Some(1), None, Some(2), None]
            .into_iter()
            .enumerate()
            .map(|(index, family)| {
                let role = if family.is_some() {
                    FacilityRole::Process
                } else {
                    FacilityRole::CleanInPlace
                };
                TaskNodeDef::Atomic {
                    id: TaskId(index as u64 + 1),
                    name: family.map_or_else(|| "换型 CIP".into(), |n| format!("小批试制 {n}")),
                    parent_id: None,
                    optional: false,
                    assigned_worker: None,
                    auto_claim: true,
                    spec: Box::new(AtomicTaskSpec {
                        facility: FacilitySpec {
                            target: FacilityTarget::Station { station_id },
                            role,
                            family_id: family.map(FamilyId),
                            ..Default::default()
                        },
                        personnel: PersonnelSpec {
                            required_skills: SkillMask::NONE,
                            ..Default::default()
                        },
                        time: TimeSpec {
                            work_ticks: 2,
                            unload_ticks: 0,
                            release_tick: SimTick(12),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                }
            })
            .collect();
        let edges = (1..4)
            .map(|i| PrecedenceEdge {
                from: TaskId(i),
                to: TaskId(i + 1),
                kind: PrecedenceKind::EndToStart,
                min_lag: 0,
                max_lag: None,
                window_policy: WindowPolicy::HardExpire,
            })
            .collect();
        floor.with_workflow(WorkflowScenarioOverlay {
            task_graph: Some(TaskGraphDef { nodes, edges }),
            ..Default::default()
        })
    }

    /// Synthetic access-control and witness exercise using the existing room topology.
    #[must_use]
    pub fn s17_gmp_witness() -> Self {
        let (mut floor, mut overlay) = Self::s16_gowning_and_fatigue_lab_default().split();
        floor.schema_version = SCENARIO_SCHEMA_S17.into();
        floor.id = "s17_gmp_witness".into();
        floor.title = "S17 · GMP 洁净区双人见证".into();
        overlay.batch_orders.truncate(1);
        let sop = &mut overlay.sops[0];
        sop.name = "合成批次见证与交接".into();
        let signoff = &mut sop.steps[0];
        signoff.name = "双人核对".into();
        signoff.consumes.clear();
        signoff.auto_ticks = 0;
        signoff.personnel.worker_count = 2;
        let scope = CredentialScope::Operation(crate::OperationScopeId(sop.id.0));
        floor.station.equipment.credential = Some(CredentialRule {
            scope,
            policy: CredentialPolicy::Continuous,
        });
        floor.station.equipment.joint_witness = true;
        let qualification = Credential {
            issued_by_session: None,
            scope,
            expires_at: Some(SimTick(500)),
        };
        floor.worker.training.credentials.push(qualification);
        let witness = &mut floor.extra_workers[0];
        witness.skills = witness.skills.with(signoff.personnel.required_skills);
        witness.training.credentials.push(qualification);
        floor.with_workflow(overlay)
    }
}
