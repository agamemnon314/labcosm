use sim_core::ScenarioDef;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ScenarioPreset {
    S12CoopShift,
    S11_3Bioprocess,
    S11_2BatchCip,
    S11TaskGraph,
    S10ComplexDetour,
    S10Backpressure,
    S10Pipeline,
    S9Reagent,
    S8Sample,
    S7SaveRestore,
    S6Autonomous,
    S5Contention,
    S4CancelReplace,
    S3Queue,
    S2Detour,
    S1Regression,
}

impl ScenarioPreset {
    pub const ALL: [Self; 16] = [
        Self::S12CoopShift,
        Self::S11_3Bioprocess,
        Self::S11_2BatchCip,
        Self::S11TaskGraph,
        Self::S10ComplexDetour,
        Self::S10Backpressure,
        Self::S10Pipeline,
        Self::S9Reagent,
        Self::S8Sample,
        Self::S7SaveRestore,
        Self::S6Autonomous,
        Self::S5Contention,
        Self::S4CancelReplace,
        Self::S3Queue,
        Self::S2Detour,
        Self::S1Regression,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::S12CoopShift => "S12 协同与班次",
            Self::S11_3Bioprocess => "S11.3 生物工艺旗舰",
            Self::S11_2BatchCip => "S11.2 批与 CIP",
            Self::S11TaskGraph => "S11.1 任务图",
            Self::S10ComplexDetour => "S10 迷宫绕障",
            Self::S10Backpressure => "S10 下游背压",
            Self::S10Pipeline => "S10 双机流水",
            Self::S9Reagent => "S9 试剂台账",
            Self::S8Sample => "S8 样本流转",
            Self::S7SaveRestore => "S7 快照读档",
            Self::S6Autonomous => "S6 自动自检",
            Self::S5Contention => "S5 双人争抢",
            Self::S4CancelReplace => "S4 途中取消",
            Self::S3Queue => "S3 连续排队",
            Self::S2Detour => "S2 绕障寻路",
            Self::S1Regression => "S1 原地检查",
        }
    }

    #[must_use]
    pub fn load_scenario(self) -> ScenarioDef {
        match self {
            Self::S12CoopShift => serde_json::from_str(include_str!(
                "../../../../scenarios/s12_coop_shift_lab.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s12_coop_shift_lab_default()),
            Self::S11_3Bioprocess => serde_json::from_str(include_str!(
                "../../../../scenarios/s11_3_bioprocess_flagship.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s11_3_bioprocess_flagship_default()),
            Self::S11_2BatchCip => serde_json::from_str(include_str!(
                "../../../../scenarios/s11_2_batch_and_cip.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s11_2_batch_and_cip_default()),
            Self::S11TaskGraph => serde_json::from_str(include_str!(
                "../../../../scenarios/s11_1_task_graph_gpr.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s11_1_task_graph_gpr_default()),
            Self::S10ComplexDetour => serde_json::from_str(include_str!(
                "../../../../scenarios/s10_complex_detour_lab.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s10_pipeline_default()),
            Self::S10Backpressure => serde_json::from_str(include_str!(
                "../../../../scenarios/s10_downstream_backpressure.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s10_backpressure_default()),
            Self::S10Pipeline => serde_json::from_str(include_str!(
                "../../../../scenarios/s10_two_station_pipeline.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s10_pipeline_default()),
            Self::S9Reagent => serde_json::from_str(include_str!(
                "../../../../scenarios/s9_reagent_consumables.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s9_default()),
            Self::S8Sample => serde_json::from_str(include_str!(
                "../../../../scenarios/s8_sample_lifecycle.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s8_default()),
            Self::S7SaveRestore => {
                serde_json::from_str(include_str!("../../../../scenarios/s7_save_restore.json"))
                    .unwrap_or_else(|_| ScenarioDef::s7_default())
            }
            Self::S6Autonomous => serde_json::from_str(include_str!(
                "../../../../scenarios/s6_autonomous_check.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s6_default()),
            Self::S5Contention => serde_json::from_str(include_str!(
                "../../../../scenarios/s5_two_workers_walk_contention.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s5_walk_contention_default()),
            Self::S4CancelReplace => serde_json::from_str(include_str!(
                "../../../../scenarios/s4_cancel_and_replace.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s4_default()),
            Self::S3Queue => serde_json::from_str(include_str!(
                "../../../../scenarios/s3_sequential_queue.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s3_default()),
            Self::S2Detour => serde_json::from_str(include_str!(
                "../../../../scenarios/s2_detour_obstacle.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s2_detour_default()),
            Self::S1Regression => {
                serde_json::from_str(include_str!("../../../../scenarios/s1_manual_check.json"))
                    .unwrap_or_else(|_| ScenarioDef::s1_default())
            }
        }
    }
}
