use serde::{Deserialize, Serialize};
use sim_core::agent::{AgentScorecard, AuthorityLevel, LegalActionSpace};
use sim_core::hash::StateHash;
use sim_core::ids::{RecipeId, WorkerId};
use sim_core::jobs::OrderPriority;
use sim_core::policy::{
    AutoRestockRule, BacklogStandbyRule, DirtyCleaningBoostRule, ScheduledIncidentDef,
    StandingPolicySet,
};
use sim_core::scenario::{
    InitialOrderDef, Scenario, StationAvailability, StationDef, StationKind, TimeAssignment,
    WorkCategory, WorkerDef,
};
use sim_core::spatial::{GridPos, MapDef, Orientation};
use sim_core::view::{
    CalendarView, MaterialView, StationMetricsView, StationView, ToolView, WorkerMetricsView,
    WorkerView, WorldSummaryView, WorldView,
};
use sim_core::world::World;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

pub const AGENT_DEMO_LOG_JSON: &str =
    include_str!("../../../fixtures/commands/agent_campus_v3_demo.json");

pub struct BuiltinScenarioMeta {
    pub id: &'static str,
    pub title_zh: &'static str,
    pub subtitle_zh: &'static str,
    pub json: &'static str,
}

pub const BUILTIN_SCENARIOS: &[BuiltinScenarioMeta] = &[
    BuiltinScenarioMeta {
        id: "pd_campus_v3",
        title_zh: "生物医药研发园区",
        subtitle_zh: "42×24 完整园区 · 5 人跨班次考勤 · 6 步单抗工艺",
        json: include_str!("../../../scenarios/pd_campus_v3.json"),
    },
    BuiltinScenarioMeta {
        id: "pd_baseline",
        title_zh: "标准 PD 工艺室",
        subtitle_zh: "31×20 经典六室布局 · 3 人小组 · 6 份委托基线",
        json: include_str!("../../../scenarios/pd_baseline.json"),
    },
    BuiltinScenarioMeta {
        id: "blocked_analysis",
        title_zh: "下游分析阻塞演练",
        subtitle_zh: "分析仪停机致上游满槽背压 · 排查与疏通对照",
        json: include_str!("../../../scenarios/blocked_analysis.json"),
    },
    BuiltinScenarioMeta {
        id: "fault_recovery",
        title_zh: "设备突发故障演练",
        subtitle_zh: "层析运行中故障停机 · 抢修恢复与工时继承",
        json: include_str!("../../../scenarios/fault_recovery.json"),
    },
    BuiltinScenarioMeta {
        id: "cleaning_contention",
        title_zh: "共享洗消竞争演练",
        subtitle_zh: "多台设备争抢单一清洁套件 · 洗消瓶颈调控",
        json: include_str!("../../../scenarios/cleaning_contention.json"),
    },
    BuiltinScenarioMeta {
        id: "analysis_capacity_controlled",
        title_zh: "双分析仪扩容对照",
        subtitle_zh: "主备分析仪启停控制 · 并行通量收益对比",
        json: include_str!("../../../scenarios/analysis_capacity_controlled.json"),
    },
    BuiltinScenarioMeta {
        id: "single_order",
        title_zh: "单批次全流程验证",
        subtitle_zh: "单人单样品标准工艺基准 · 精确时序核验",
        json: include_str!("../../../scenarios/single_order.json"),
    },
];

pub fn builtin_json(id: &str) -> &'static str {
    BUILTIN_SCENARIOS
        .iter()
        .find(|b| b.id == id)
        .map(|b| b.json)
        .unwrap_or(BUILTIN_SCENARIOS[0].json)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomScenarioEntry {
    pub id: String,
    pub name_zh: String,
    pub json: String,
}

pub fn saved_scenarios_dir() -> PathBuf {
    let base = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("saved_scenarios")
}

pub fn load_custom_scenarios() -> Vec<CustomScenarioEntry> {
    let dir = saved_scenarios_dir();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        if let Ok(raw) = std::fs::read_to_string(&path)
            && let Ok(sc) = serde_json::from_str::<Scenario>(&raw)
        {
            out.push(CustomScenarioEntry {
                id: sc.scenario_id,
                name_zh: sc.name_zh,
                json: raw,
            });
        }
    }
    out.sort_by(|a, b| a.name_zh.cmp(&b.name_zh));
    out
}

pub fn save_custom_scenario(scenario: &Scenario) -> Result<PathBuf, String> {
    let dir = saved_scenarios_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe_id: String = scenario
        .scenario_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = dir.join(format!("{safe_id}.scenario.json"));
    let json = serde_json::to_string_pretty(scenario).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn delete_custom_scenario(id: &str) {
    let dir = saved_scenarios_dir();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(raw) = std::fs::read_to_string(&path)
            && let Ok(sc) = serde_json::from_str::<Scenario>(&raw)
            && sc.scenario_id == id
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub fn pick_open_json_file() -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OPENFILENAMEW,
    };

    let mut file_buf = vec![0u16; 512];
    let filter: Vec<u16> = "JSON Files (*.json)\0*.json\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "导入 JSON 文件\0".encode_utf16().collect();

    // SAFETY: Win32 GetOpenFileNameW reads valid null-terminated UTF-16 buffers on stack/vec.
    unsafe {
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut ofn) != 0 {
            let end = file_buf
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(file_buf.len());
            Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..end])))
        } else {
            None
        }
    }
}

pub fn pick_save_json_file(default_name: &str) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetSaveFileNameW, OFN_EXPLORER, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OPENFILENAMEW,
    };

    let mut file_buf = vec![0u16; 512];
    for (i, ch) in default_name.encode_utf16().take(500).enumerate() {
        file_buf[i] = ch;
    }
    let filter: Vec<u16> = "JSON Files (*.json)\0*.json\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let def_ext: Vec<u16> = "json\0".encode_utf16().collect();
    let title: Vec<u16> = "导出 JSON 文件\0".encode_utf16().collect();

    // SAFETY: Win32 GetSaveFileNameW reads valid null-terminated UTF-16 buffers on stack/vec.
    unsafe {
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as u32;
        ofn.lpstrDefExt = def_ext.as_ptr();
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR;
        if GetSaveFileNameW(&mut ofn) != 0 {
            let end = file_buf
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(file_buf.len());
            Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..end])))
        } else {
            None
        }
    }
}

pub fn availability_label_zh(av: StationAvailability) -> &'static str {
    match av {
        StationAvailability::Active => "就绪运行",
        StationAvailability::Standby => "冷备待命",
        StationAvailability::Draining => "排空停接",
    }
}

pub fn priority_label_zh(p: OrderPriority) -> &'static str {
    match p {
        OrderPriority::Low => "低优",
        OrderPriority::Normal => "常规",
        OrderPriority::High => "高优",
        OrderPriority::Urgent => "加急",
    }
}

pub fn format_duration_human_zh(ms: u64) -> String {
    let sec = (ms + 500) / 1000;
    if sec < 60 {
        format!("{sec} 秒")
    } else {
        let min = sec / 60;
        let rem = sec % 60;
        if rem == 0 {
            format!("{min} 分钟")
        } else {
            format!("{min} 分 {rem} 秒")
        }
    }
}

pub fn format_sim_clock(ms: u64, cal: Option<&CalendarView>) -> String {
    if let Some(c) = cal {
        format!(
            "第 {} 天 · {:02}:{:02}",
            c.day_index, c.hour_of_day, c.minute_of_hour
        )
    } else {
        let total_s = ms / 1000;
        let m = total_s / 60;
        let s = total_s % 60;
        format!("{m:02}:{s:02}")
    }
}

pub fn format_assignment_label_zh(raw: Option<&str>) -> String {
    match raw {
        None => "无".to_string(),
        Some(s) => {
            if let Some(rest) = s.split("AssignmentId(").nth(1)
                && let Some(num) = rest.split(')').next()
            {
                return format!("派工单 #{num}");
            }
            s.to_string()
        }
    }
}

pub fn orientation_label_zh(o: Orientation) -> &'static str {
    match o {
        Orientation::South => "朝南 (入口在下方)",
        Orientation::North => "朝北 (入口在上方)",
        Orientation::East => "朝东 (入口在右侧)",
        Orientation::West => "朝西 (入口在左侧)",
    }
}

pub fn next_orientation(o: Orientation) -> Orientation {
    match o {
        Orientation::South => Orientation::West,
        Orientation::West => Orientation::North,
        Orientation::North => Orientation::East,
        Orientation::East => Orientation::South,
    }
}

pub fn detect_station_orientation(st: &StationDef) -> Orientation {
    if st.footprint.is_empty() {
        return Orientation::South;
    }
    let min_x = st.footprint.iter().map(|p| p.x).min().unwrap_or(0);
    let max_x = st.footprint.iter().map(|p| p.x).max().unwrap_or(0);
    let min_y = st.footprint.iter().map(|p| p.y).min().unwrap_or(0);
    let max_y = st.footprint.iter().map(|p| p.y).max().unwrap_or(0);
    if st.entry_pos.y < min_y {
        Orientation::North
    } else if st.entry_pos.y > max_y {
        Orientation::South
    } else if st.entry_pos.x > max_x {
        Orientation::East
    } else if st.entry_pos.x < min_x {
        Orientation::West
    } else {
        Orientation::South
    }
}

pub const ALL_WORK_CATS: &[(WorkCategory, &str)] = &[
    (WorkCategory::BufferPrep, "配液制备"),
    (WorkCategory::Prep, "样品制备"),
    (WorkCategory::Centrifuge, "离心澄清"),
    (WorkCategory::Chromatography, "层析纯化"),
    (WorkCategory::Tff, "超滤换液"),
    (WorkCategory::Analytics, "分析检测"),
    (WorkCategory::Archive, "留样归档"),
    (WorkCategory::Cleaning, "设备洗消"),
];

pub fn build_shift_hours(id: &str) -> (&'static str, Vec<TimeAssignment>) {
    let hours = (0..24)
        .map(|h| match id {
            "mid" => {
                if h < 9 {
                    TimeAssignment::Sleep
                } else if (12..16).contains(&h) || (17..21).contains(&h) {
                    TimeAssignment::Work
                } else if h == 16 {
                    TimeAssignment::Joy
                } else {
                    TimeAssignment::Anything
                }
            }
            "late" => {
                if (2..11).contains(&h) {
                    TimeAssignment::Sleep
                } else if (16..20).contains(&h) || (21..=23).contains(&h) || h == 0 {
                    TimeAssignment::Work
                } else if h == 20 {
                    TimeAssignment::Joy
                } else {
                    TimeAssignment::Anything
                }
            }
            "flex" => {
                if !(6..23).contains(&h) {
                    TimeAssignment::Sleep
                } else if (8..20).contains(&h) {
                    TimeAssignment::Work
                } else {
                    TimeAssignment::Anything
                }
            }
            _ => {
                if !(7..22).contains(&h) {
                    TimeAssignment::Sleep
                } else if (8..12).contains(&h) || (13..17).contains(&h) {
                    TimeAssignment::Work
                } else if h == 12 {
                    TimeAssignment::Joy
                } else {
                    TimeAssignment::Anything
                }
            }
        })
        .collect();
    let label = match id {
        "mid" => "中班",
        "late" => "晚班",
        "flex" => "机动班",
        _ => "早班",
    };
    (label, hours)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StorytellerPresetId {
    LinMo,
    ZhouLan,
    ChenGong,
    Sandbox,
}

pub struct StorytellerPreset {
    pub id: StorytellerPresetId,
    pub name_zh: &'static str,
    pub subtitle_zh: &'static str,
    pub summary_zh: &'static str,
    pub lead_time_ms: u64,
    pub policy_mode: PolicyPresetMode,
    pub starts_god_mode: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PolicyPresetMode {
    None,
    RestockOnly,
    FullAuto,
}

pub const STORYTELLERS: &[StorytellerPreset] = &[
    StorytellerPreset {
        id: StorytellerPresetId::LinMo,
        name_zh: "林墨 · 标准稳态验证",
        subtitle_zh: "平稳基线 · 无突发事故",
        summary_zh: "严格按照标准作业规程（SOP）有序推进实验，无预定设备故障与临时插单，适合工艺通量验证与受控对标。",
        lead_time_ms: 0,
        policy_mode: PolicyPresetMode::None,
        starts_god_mode: false,
    },
    StorytellerPreset {
        id: StorytellerPresetId::ZhouLan,
        name_zh: "周岚 · 临床申报冲刺",
        subtitle_zh: "15秒采购交期 · 急单增援",
        summary_zh: "耗材请购存在 15 秒冷链配送交期，开局第 6 分钟临床项目组将紧急插单，建议配合安全库存预警采购条例。",
        lead_time_ms: 15_000,
        policy_mode: PolicyPresetMode::RestockOnly,
        starts_god_mode: false,
    },
    StorytellerPreset {
        id: StorytellerPresetId::ChenGong,
        name_zh: "陈工 · 老旧产线大考",
        subtitle_zh: "高负荷故障考验 · 启用自动扩能",
        summary_zh: "连续高通量运行下关键纯化/分析设备将发生中途故障与脏污积压，必须及时唤醒备用机组与指派 CIP 洗消。",
        lead_time_ms: 15_000,
        policy_mode: PolicyPresetMode::FullAuto,
        starts_god_mode: false,
    },
    StorytellerPreset {
        id: StorytellerPresetId::Sandbox,
        name_zh: "自由沙盒 · 实验室总工",
        subtitle_zh: "开局解锁即时扩建与物资空投",
        summary_zh: "开局即进入开发者导演视角，随时现场增建房室、调整设备布局、增派团队成员或触发故障极限测试（沙盒模式）。",
        lead_time_ms: 0,
        policy_mode: PolicyPresetMode::None,
        starts_god_mode: true,
    },
];

pub fn build_standing_policies_for_mode(
    draft: &Scenario,
    mode: PolicyPresetMode,
    lead_time_ms: u64,
) -> StandingPolicySet {
    if mode == PolicyPresetMode::None {
        return StandingPolicySet::default();
    }
    let auto_restock = draft
        .materials
        .iter()
        .map(|m| AutoRestockRule {
            material_id: m.id.clone(),
            enabled: true,
            trigger_at_or_below: 2,
            order_qty: 4,
            lead_time_ms,
            max_pending: 2,
        })
        .collect();
    if mode == PolicyPresetMode::RestockOnly {
        return StandingPolicySet {
            auto_restock,
            backlog_standby: Vec::new(),
            dirty_cleaning_boost: DirtyCleaningBoostRule::default(),
        };
    }

    let mut counts: BTreeMap<StationKind, usize> = BTreeMap::new();
    for s in &draft.stations {
        *counts.entry(s.kind).or_insert(0) += 1;
    }
    let backlog_standby = [
        StationKind::BufferPrep,
        StationKind::Prep,
        StationKind::Centrifuge,
        StationKind::Chromatography,
        StationKind::Tff,
        StationKind::Analytics,
    ]
    .into_iter()
    .filter(|k| {
        counts.get(k).copied().unwrap_or(0) >= 2
            || draft
                .stations
                .iter()
                .any(|s| s.kind == *k && s.initial_availability == StationAvailability::Standby)
    })
    .map(|station_kind| BacklogStandbyRule {
        station_kind,
        enabled: true,
        activate_at_backlog: 1,
        drain_at_or_below: 0,
    })
    .collect();

    StandingPolicySet {
        auto_restock,
        backlog_standby,
        dirty_cleaning_boost: DirtyCleaningBoostRule {
            enabled: true,
            trigger_dirty_count: 1,
        },
    }
}

pub fn apply_storyteller_preset(draft: &mut Scenario, preset_id: StorytellerPresetId) {
    let preset = STORYTELLERS
        .iter()
        .find(|p| p.id == preset_id)
        .unwrap_or(&STORYTELLERS[0]);
    draft.procurement_lead_time_ms = if preset.lead_time_ms > 0 {
        Some(preset.lead_time_ms)
    } else {
        None
    };
    draft.standing_policies =
        build_standing_policies_for_mode(draft, preset.policy_mode, preset.lead_time_ms);

    let mut incidents = Vec::new();
    match preset_id {
        StorytellerPresetId::ZhouLan => {
            if let Some(rec) = draft.recipes.first() {
                incidents.push(ScheduledIncidentDef::ArriveOrder {
                    at_ms: sim_core::time::SimTime(360_000),
                    order_code: "EMG-01".to_string(),
                    recipe_id: rec.id.clone(),
                    priority: OrderPriority::Urgent,
                });
            }
            if let Some(mat) = draft.materials.first() {
                incidents.push(ScheduledIncidentDef::SupplyDelivery {
                    at_ms: sim_core::time::SimTime(420_000),
                    material_id: mat.id.clone(),
                    quantity: 6,
                });
            }
        }
        StorytellerPresetId::ChenGong => {
            let st = draft
                .stations
                .iter()
                .find(|s| {
                    s.kind == StationKind::Analytics
                        && s.initial_availability == StationAvailability::Active
                })
                .or_else(|| {
                    draft
                        .stations
                        .iter()
                        .find(|s| s.kind == StationKind::Chromatography)
                })
                .or_else(|| {
                    draft
                        .stations
                        .iter()
                        .find(|s| s.kind != StationKind::Storage && s.kind != StationKind::Archive)
                });
            if let Some(target) = st {
                incidents.push(ScheduledIncidentDef::InjectStationFault {
                    at_ms: sim_core::time::SimTime(240_000),
                    station_id: target.id.clone(),
                    auto_repair_after_ms: Some(45_000),
                    reason_zh: "高频运行传感器漂移报警（45秒自检修复）".to_string(),
                });
            }
        }
        StorytellerPresetId::LinMo | StorytellerPresetId::Sandbox => {}
    }
    draft.scheduled_incidents = incidents;
}

pub fn incident_summary_zh(inc: &ScheduledIncidentDef, sc: &Scenario) -> String {
    let time = format_duration_human_zh(inc.at_ms().0);
    match inc {
        ScheduledIncidentDef::InjectStationFault {
            station_id,
            auto_repair_after_ms,
            ..
        } => {
            let st_name = sc
                .stations
                .iter()
                .find(|s| &s.id == station_id)
                .map(|s| s.name_zh.as_str())
                .unwrap_or(station_id.as_str());
            let repair = match auto_repair_after_ms {
                Some(ms) => format!("{}后自动修复", format_duration_human_zh(*ms)),
                None => "需人工抢修".to_string(),
            };
            format!("开局后 {time} · {st_name} 突发故障（{repair}）")
        }
        ScheduledIncidentDef::ArriveOrder {
            order_code,
            priority,
            ..
        } => {
            format!(
                "开局后 {time} · 临床急单 {order_code}（{}）",
                priority_label_zh(*priority)
            )
        }
        ScheduledIncidentDef::SupplyDelivery {
            material_id,
            quantity,
            ..
        } => {
            let mat_name = sc
                .materials
                .iter()
                .find(|m| &m.id == material_id)
                .map(|m| m.name_zh.as_str())
                .unwrap_or(material_id.as_str());
            format!("开局后 {time} · 冷链补给到货 {mat_name} ×{quantity}")
        }
    }
}

#[derive(Clone)]
pub struct OrderBatch {
    pub recipe_id: RecipeId,
    pub priority: OrderPriority,
    pub count: usize,
}

pub fn group_orders_into_batches(orders: &[InitialOrderDef]) -> Vec<OrderBatch> {
    let mut out: Vec<OrderBatch> = Vec::new();
    for o in orders {
        if let Some(b) = out
            .iter_mut()
            .find(|b| b.recipe_id == o.recipe_id && b.priority == o.priority)
        {
            b.count += 1;
        } else {
            out.push(OrderBatch {
                recipe_id: o.recipe_id.clone(),
                priority: o.priority,
                count: 1,
            });
        }
    }
    out
}

pub fn materialize_order_batches(batches: &[OrderBatch]) -> Vec<InitialOrderDef> {
    let mut out = Vec::new();
    let mut seq = 1usize;
    for b in batches {
        for _ in 0..b.count {
            out.push(InitialOrderDef {
                order_code: format!("ORD-{seq:03}"),
                recipe_id: b.recipe_id.clone(),
                priority: b.priority,
            });
            seq += 1;
        }
    }
    out
}

pub fn random_researcher_name(used: &BTreeSet<String>, seed: usize) -> String {
    const SURNAMES: &[&str] = &["林", "陈", "沈", "苏", "许", "顾", "周", "叶", "温", "唐"];
    const GIVEN: &[&str] = &["然", "澄", "墨", "微", "言", "清", "衡", "岚", "宁", "轩"];
    for off in 0..100 {
        let s = SURNAMES[(seed * 7 + off * 3) % SURNAMES.len()];
        let g = GIVEN[(seed * 11 + off * 5) % GIVEN.len()];
        let cand = format!("{s}{g}");
        if !used.contains(&cand) {
            return cand;
        }
    }
    format!("研究员{}", seed + 1)
}

pub fn create_random_worker(draft: &Scenario, seed_offset: usize) -> WorkerDef {
    let used_names: BTreeSet<String> = draft.workers.iter().map(|w| w.name_zh.clone()).collect();
    let used_ids: BTreeSet<String> = draft
        .workers
        .iter()
        .map(|w| w.id.as_str().to_string())
        .collect();
    let mut idx = draft.workers.len() + 1 + seed_offset;
    let id = loop {
        let cand = format!("w-staff-{idx}");
        if !used_ids.contains(&cand) {
            break WorkerId::new(cand).expect("valid worker id");
        }
        idx += 1;
    };

    let anchor = draft
        .stations
        .iter()
        .find(|s| s.kind == StationKind::Timeclock)
        .or_else(|| {
            draft
                .stations
                .iter()
                .find(|s| s.kind == StationKind::Storage)
        })
        .map(|s| s.entry_pos)
        .or_else(|| draft.workers.first().map(|w| w.start_pos))
        .unwrap_or_else(|| GridPos::new(2, 2));

    let shift_ids = ["early", "mid", "late", "flex"];
    let (shift_label, hours) = build_shift_hours(shift_ids[idx % shift_ids.len()]);
    let mut prefs = BTreeMap::new();
    for (ci, (cat, _)) in ALL_WORK_CATS.iter().enumerate() {
        let rank = ((idx + ci * 2) % 4) as u8 + 1;
        prefs.insert(*cat, rank);
    }

    WorkerDef {
        id,
        name_zh: random_researcher_name(&used_names, idx),
        start_pos: anchor,
        walk_ms_per_tile: 1000,
        initially_active: true,
        preferences: prefs,
        initial_schedule: Some(hours),
        shift_label_zh: Some(shift_label.to_string()),
    }
}

pub fn build_preview_world_view(draft: &Scenario) -> WorldView {
    if let Ok(world) = World::new(draft.clone()) {
        return world.view();
    }

    let stations = draft
        .stations
        .iter()
        .map(|s| StationView {
            id: s.id.clone(),
            name_zh: s.name_zh.clone(),
            kind: s.kind,
            kind_zh: s.kind.label_zh().to_string(),
            footprint: s.footprint.clone(),
            entry_pos: s.entry_pos,
            availability: s.initial_availability,
            availability_zh: availability_label_zh(s.initial_availability).to_string(),
            cleanliness_kind: "clean".to_string(),
            cleanliness_zh: "已清洁".to_string(),
            slot_kind: "empty".to_string(),
            slot_zh: "空闲".to_string(),
            sample_id: None,
            reserved_by: None,
            operation_id: None,
            operation_kind: None,
            operation_total_ms: None,
            operation_remaining_ms: None,
            faulted: false,
            fault_reason_zh: None,
            fault_repair_remaining_ms: None,
            archived_count: 0,
            archive_capacity: s.archive_capacity,
            metrics: StationMetricsView::default(),
            facility_capacity: s.facility_capacity,
            facility_occupants: Vec::new(),
            room_id: None,
            work_speed_permille: 1000,
        })
        .collect();

    let workers = draft
        .workers
        .iter()
        .map(|w| WorkerView {
            id: w.id.clone(),
            name_zh: w.name_zh.clone(),
            pos: w.start_pos,
            motion: None,
            active: w.initially_active,
            preferences: w.preferences.clone(),
            assignment_id: None,
            assignment_kind: None,
            step_zh: w
                .shift_label_zh
                .clone()
                .or_else(|| Some("待命".to_string())),
            carried_sample: None,
            carried_materials: BTreeMap::new(),
            carried_tool: None,
            metrics: WorkerMetricsView::default(),
            step_kind: None,
            target_station_id: None,
            step_progress_permille: None,
            attendance: Some("on_duty".to_string()),
            is_slacking: false,
            needs: None,
            schedule: w.initial_schedule.clone(),
            current_time_assignment: Some(TimeAssignment::Work),
            shift_label_zh: w.shift_label_zh.clone(),
        })
        .collect();

    let materials = draft
        .materials
        .iter()
        .map(|m| MaterialView {
            material_id: m.id.clone(),
            name_zh: m.name_zh.clone(),
            unit_zh: m.unit_zh.clone(),
            total_received: m.initial_stock,
            shelf_available_total: m.initial_stock,
            shelf_reserved: 0,
            shelf_reservable: m.initial_stock,
            issued_unconsumed: 0,
            consumed: 0,
            scrapped: 0,
        })
        .collect();

    let tools = draft
        .tools
        .iter()
        .map(|t| ToolView {
            id: t.id.clone(),
            name_zh: t.name_zh.clone(),
            dock_station_id: t.dock_station_id.clone(),
            accepting_reservations: t.initially_accepting,
            state_kind: "docked".to_string(),
            state_zh: "已归位".to_string(),
            holder_worker_id: None,
        })
        .collect();

    WorldView {
        scenario_id: draft.scenario_id.clone(),
        scenario_name_zh: draft.name_zh.clone(),
        scenario_hash: StateHash::from_canonical_bytes(draft.scenario_id.as_bytes()),
        state_hash: StateHash::from_canonical_bytes(b"preview"),
        now_ms: sim_core::time::SimTime(0),
        map: MapDef {
            width: draft.map.width,
            height: draft.map.height,
            tiles: draft.map.tiles.clone(),
            rooms: draft.map.rooms.clone(),
        },
        stations,
        workers,
        samples: Vec::new(),
        orders: Vec::new(),
        materials,
        tools,
        reservations: Vec::new(),
        waiting_reasons: Vec::new(),
        recent_events: Vec::new(),
        summary: WorldSummaryView {
            total_orders: draft.initial_orders.len(),
            completed_orders: 0,
            in_progress_orders: 0,
            blocked_orders: 0,
            all_orders_completed: false,
            lab_settled_and_clean: true,
            has_pending_effective_events: false,
            next_effective_event_ms: None,
            completed_order_durations_ms: Vec::new(),
            avg_completed_order_duration_ms: None,
            events_processed_total: 0,
        },
        calendar: draft.day_cycle.as_ref().map(|dc| CalendarView {
            day_index: 1,
            hour_of_day: dc.start_hour,
            minute_of_hour: 0,
            phase_of_day: "day".to_string(),
            ambient_light_permille: 1000,
            ms_per_game_hour: dc.ms_per_game_hour,
        }),
        god_mode: false,
        god_mode_tainted: false,
        standing_policies: draft.standing_policies.clone(),
        pending_deliveries: BTreeMap::new(),
        scorecard: AgentScorecard {
            now_ms: sim_core::time::SimTime(0),
            completed_orders: 0,
            total_orders: draft.initial_orders.len(),
            in_progress_orders: 0,
            blocked_orders: 0,
            mean_completed_cycle_ms: None,
            total_worker_slack_count: 0,
            pending_dirty_stations: 0,
            god_mode_tainted: false,
        },
        affordances: LegalActionSpace {
            authority: AuthorityLevel::AgentPolicy,
            god_mode_active: false,
            god_mode_tainted: false,
            entity_affordances: BTreeMap::new(),
            available_recipe_ids: draft.recipes.iter().map(|r| r.id.clone()).collect(),
            available_material_ids: draft.materials.iter().map(|m| m.id.clone()).collect(),
            global_actions: Vec::new(),
        },
    }
}

pub fn is_placement_locally_valid(
    view: &WorldView,
    kind: StationKind,
    top_left: GridPos,
    orientation: Orientation,
) -> bool {
    use sim_core::spatial::TileKind;
    let (footprint, entry_pos) = kind.blueprint_geometry(top_left, orientation);
    let w = view.map.width;
    let h = view.map.height;
    let occupied: BTreeSet<(u16, u16)> = view
        .stations
        .iter()
        .flat_map(|s| s.footprint.iter().map(|p| (p.x, p.y)))
        .collect();

    for p in &footprint {
        if p.x >= w || p.y >= h {
            return false;
        }
        let t = view.map.tiles[(p.y as usize) * (w as usize) + (p.x as usize)];
        if kind == StationKind::CampusGate {
            if t != TileKind::Floor && t != TileKind::Outdoor {
                return false;
            }
        } else if t != TileKind::Floor {
            return false;
        }
        if occupied.contains(&(p.x, p.y)) {
            return false;
        }
    }

    if entry_pos.x >= w || entry_pos.y >= h {
        return false;
    }
    let et = view.map.tiles[(entry_pos.y as usize) * (w as usize) + (entry_pos.x as usize)];
    !(et == TileKind::Wall || occupied.contains(&(entry_pos.x, entry_pos.y)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_world_view_handles_both_valid_and_mid_edit_invalid_drafts() {
        let mut sc: Scenario = serde_json::from_str(builtin_json("pd_campus_v3")).unwrap();
        let valid_view = build_preview_world_view(&sc);
        assert!(!valid_view.map.rooms.is_empty());

        // Break connectivity deliberately and ensure synthetic preview still succeeds cleanly.
        sc.stations.retain(|s| s.kind != StationKind::Storage);
        let fallback_view = build_preview_world_view(&sc);
        assert_eq!(fallback_view.stations.len(), sc.stations.len());
        assert_eq!(fallback_view.workers.len(), sc.workers.len());
    }

    #[test]
    fn default_station_id_helper_produces_valid_id() {
        assert!(sim_core::ids::StationId::new("prep-1").is_ok());
    }
}
