const LOCAL_RECOVERY: &str = include_str!("../../../../scenarios/demos/s21_2_local_recovery.json");
const QUANTITIES: &str = include_str!("../../../../scenarios/demos/s22_quantities.json");
const THERMAL: &str = include_str!("../../../../scenarios/demos/s23_thermal.json");
use sim_core::ScenarioDef;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ScenarioPreset {
    FacilityMap,
    S21Fifo,
    S23Thermal,
    S22Outage,
    S22Quantities,
    S21Recovery,
    S21EffectBoundary,
    S20Facilities,
    S17Physical,
    S16GowningFatigue,
    S15ColdChainSop,
    S14CleanroomAirlock,
    S13MulticellLab,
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
    pub const FLAGSHIP: [Self; 18] = [
        Self::FacilityMap,
        Self::S21Fifo,
        Self::S23Thermal,
        Self::S22Outage,
        Self::S22Quantities,
        Self::S21Recovery,
        Self::S21EffectBoundary,
        Self::S20Facilities,
        Self::S17Physical,
        Self::S16GowningFatigue,
        Self::S15ColdChainSop,
        Self::S14CleanroomAirlock,
        Self::S13MulticellLab,
        Self::S12CoopShift,
        Self::S11_3Bioprocess,
        Self::S11_2BatchCip,
        Self::S11TaskGraph,
        Self::S10ComplexDetour,
    ];

    pub const STAGE_REGRESSION: [Self; 11] = [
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
            Self::S21Recovery => "S21.2 暴露优先与现场维修",
            Self::S22Quantities => "S22 分样与测量",
            Self::S22Outage => "S22 分样与测量 · 保护中断",
            Self::S23Thermal => "S23 温控循环 · 中途断供",
            Self::S21Fifo => "S21.2 先进先出 · 故障恢复",
            Self::FacilityMap => "NIBRT 中试厂 · 整厂平面图",
            Self::S21EffectBoundary => "S21.1 清洗完工与订单确认",
            Self::S20Facilities => "S20 断供、维修与互锁气闸",
            Self::S17Physical => "S17 无订单样品链 · 12 tick",
            Self::S16GowningFatigue => "S16 洁净更衣与疲劳休整车间",
            Self::S15ColdChainSop => "S15 冷链温敏与 SOP 批次车间",
            Self::S14CleanroomAirlock => "S14 多房间气闸洁净车间",
            Self::S13MulticellLab => "S13 多格反应器与原型目录",
            Self::S12CoopShift => "S12 协同装配与双班次",
            Self::S11_3Bioprocess => "S11.3 生物工艺全流程",
            Self::S11_2BatchCip => "S11.2 批工艺与清洗",
            Self::S11TaskGraph => "S11.1 任务图与时窗",
            Self::S10ComplexDetour => "S10 迷宫绕障实验室",
            Self::S10Backpressure => "S10 下游背压阻塞",
            Self::S10Pipeline => "S10 双机样本流水线",
            Self::S9Reagent => "S9 有限试剂台账",
            Self::S8Sample => "S8 物理样本流转",
            Self::S7SaveRestore => "S7 快照存读档基线",
            Self::S6Autonomous => "S6 人机分离自检",
            Self::S5Contention => "S5 双人设备争抢",
            Self::S4CancelReplace => "S4 任务途中取消",
            Self::S3Queue => "S3 连续排队执行",
            Self::S2Detour => "S2 洁净隔断绕障",
            Self::S1Regression => "S1 单机原地检查",
        }
    }

    #[must_use]
    pub fn load_scenario(self) -> ScenarioDef {
        match self {
            Self::S21Recovery | Self::S21Fifo => {
                serde_json::from_str(LOCAL_RECOVERY).expect("checked courier fixture")
            }
            Self::S22Quantities | Self::S22Outage => {
                serde_json::from_str(QUANTITIES).expect("checked measurement fixture")
            }
            Self::S23Thermal => serde_json::from_str(THERMAL).expect("checked thermal fixture"),
            Self::FacilityMap => crate::app::maps::pilot_plant(),
            Self::S21EffectBoundary => serde_json::from_str(include_str!(
                "../../../../scenarios/demos/s21_1_effect_boundary.json"
            ))
            .expect("validated S21.1 scenario"),
            Self::S20Facilities => serde_json::from_str(include_str!(
                "../../../../scenarios/demos/s20_facilities.json"
            ))
            .expect("validated S20 demo"),
            Self::S17Physical => ScenarioDef::s17_physical(),
            Self::S16GowningFatigue => serde_json::from_str(include_str!(
                "../../../../scenarios/s16_gowning_and_fatigue_lab.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s16_gowning_and_fatigue_lab_default()),
            Self::S15ColdChainSop => serde_json::from_str(include_str!(
                "../../../../scenarios/s15_cold_chain_and_sop_lab.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s15_cold_chain_and_sop_lab_default()),
            Self::S14CleanroomAirlock => serde_json::from_str(include_str!(
                "../../../../scenarios/s14_cleanroom_airlock_lab.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s14_cleanroom_airlock_lab_default()),
            Self::S13MulticellLab => serde_json::from_str(include_str!(
                "../../../../scenarios/s13_multicell_bioreactor_lab.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s13_multicell_bioreactor_lab_default()),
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
