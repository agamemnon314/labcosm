use super::HudAction;
use crate::theme::{AMBER_BRIGHT, AUTO_CYAN, TEXT_MUTED};
use eframe::egui;
use sim_core::WorldView;
const LOCAL_RECOVERY: &str = include_str!("../../../../scenarios/demos/s21_2_local_recovery.json");
const QUANTITIES: &str = include_str!("../../../../scenarios/demos/s22_quantities.json");
const THERMAL: &str = include_str!("../../../../scenarios/demos/s23_thermal.json");
use sim_core::ScenarioDef;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ScenarioPreset {
    NightShift,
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
            Self::NightShift => "松川研究所 · 夜班",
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
    pub(crate) fn supports_demo(self) -> bool {
        matches!(
            self,
            Self::S17Physical
                | Self::S20Facilities
                | Self::S21Fifo
                | Self::S21Recovery
                | Self::S22Outage
                | Self::S22Quantities
                | Self::S23Thermal
        )
    }

    #[must_use]
    pub fn load_scenario(self) -> ScenarioDef {
        self.try_load_scenario()
            .expect("validated bundled scenario")
    }

    pub fn try_load_scenario(self) -> Result<ScenarioDef, serde_json::Error> {
        match self {
            Self::NightShift => serde_json::from_str(include_str!(
                "../../../../scenarios/demos/night_shift_60.json"
            )),
            Self::S21Recovery | Self::S21Fifo => serde_json::from_str(LOCAL_RECOVERY),
            Self::S22Quantities | Self::S22Outage => serde_json::from_str(QUANTITIES),
            Self::S23Thermal => serde_json::from_str(THERMAL),
            Self::FacilityMap => Ok(crate::app::maps::pilot_plant()),
            Self::S21EffectBoundary => serde_json::from_str(include_str!(
                "../../../../scenarios/demos/s21_1_effect_boundary.json"
            )),
            Self::S20Facilities => serde_json::from_str(include_str!(
                "../../../../scenarios/demos/s20_facilities.json"
            )),
            Self::S17Physical => {
                serde_json::from_str(include_str!("../../../../scenarios/s17_physical.json"))
            }
            Self::S16GowningFatigue => serde_json::from_str(include_str!(
                "../../../../scenarios/s16_gowning_and_fatigue_lab.json"
            )),
            Self::S15ColdChainSop => serde_json::from_str(include_str!(
                "../../../../scenarios/s15_cold_chain_and_sop_lab.json"
            )),
            Self::S14CleanroomAirlock => serde_json::from_str(include_str!(
                "../../../../scenarios/s14_cleanroom_airlock_lab.json"
            )),
            Self::S13MulticellLab => serde_json::from_str(include_str!(
                "../../../../scenarios/s13_multicell_bioreactor_lab.json"
            )),
            Self::S12CoopShift => serde_json::from_str(include_str!(
                "../../../../scenarios/s12_coop_shift_lab.json"
            )),
            Self::S11_3Bioprocess => serde_json::from_str(include_str!(
                "../../../../scenarios/s11_3_bioprocess_flagship.json"
            )),
            Self::S11_2BatchCip => serde_json::from_str(include_str!(
                "../../../../scenarios/s11_2_batch_and_cip.json"
            )),
            Self::S11TaskGraph => serde_json::from_str(include_str!(
                "../../../../scenarios/s11_1_task_graph_gpr.json"
            )),
            Self::S10ComplexDetour => serde_json::from_str(include_str!(
                "../../../../scenarios/s10_complex_detour_lab.json"
            )),
            Self::S10Backpressure => serde_json::from_str(include_str!(
                "../../../../scenarios/s10_downstream_backpressure.json"
            )),
            Self::S10Pipeline => serde_json::from_str(include_str!(
                "../../../../scenarios/s10_two_station_pipeline.json"
            )),
            Self::S9Reagent => serde_json::from_str(include_str!(
                "../../../../scenarios/s9_reagent_consumables.json"
            )),
            Self::S8Sample => serde_json::from_str(include_str!(
                "../../../../scenarios/s8_sample_lifecycle.json"
            )),
            Self::S7SaveRestore => {
                serde_json::from_str(include_str!("../../../../scenarios/s7_save_restore.json"))
            }
            Self::S6Autonomous => serde_json::from_str(include_str!(
                "../../../../scenarios/s6_autonomous_check.json"
            )),
            Self::S5Contention => serde_json::from_str(include_str!(
                "../../../../scenarios/s5_two_workers_walk_contention.json"
            )),
            Self::S4CancelReplace => serde_json::from_str(include_str!(
                "../../../../scenarios/s4_cancel_and_replace.json"
            )),
            Self::S3Queue => serde_json::from_str(include_str!(
                "../../../../scenarios/s3_sequential_queue.json"
            )),
            Self::S2Detour => serde_json::from_str(include_str!(
                "../../../../scenarios/s2_detour_obstacle.json"
            )),
            Self::S1Regression => {
                serde_json::from_str(include_str!("../../../../scenarios/s1_manual_check.json"))
            }
        }
    }
}

pub(crate) fn developer_presets(
    ui: &mut egui::Ui,
    view: &WorldView,
    preset: ScenarioPreset,
    actions: &mut Vec<HudAction>,
) {
    egui::ComboBox::from_id_salt("preset_combo")
        .selected_text(
            egui::RichText::new(if preset == ScenarioPreset::FacilityMap {
                &view.scenario_title
            } else {
                preset.label()
            })
            .strong()
            .size(12.0)
            .color(AMBER_BRIGHT),
        )
        .width(152.0_f32)
        .show_ui(ui, |ui| {
            ui.label(
                egui::RichText::new("综合演示（旗舰）")
                    .size(10.5)
                    .strong()
                    .color(AUTO_CYAN),
            );
            for p in ScenarioPreset::FLAGSHIP {
                if ui.selectable_label(preset == p, p.label()).clicked() {
                    actions.push(HudAction::SelectPreset(p));
                }
            }
            ui.separator();
            ui.label(
                egui::RichText::new("阶段回归验证")
                    .size(10.5)
                    .strong()
                    .color(TEXT_MUTED),
            );
            for p in ScenarioPreset::STAGE_REGRESSION {
                if ui.selectable_label(preset == p, p.label()).clicked() {
                    actions.push(HudAction::SelectPreset(p));
                }
            }
        });
}
