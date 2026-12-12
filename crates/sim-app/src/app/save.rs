use super::{ScenarioPreset, Session};
use serde::{Deserialize, Serialize};
use sim_core::{SNAPSHOT_SCHEMA_V8, ScenarioDef, World, WorldSnapshot, WorldView};

const FORMAT: &str = "labcosm-savegame-v1";
const PRESETS: &[(ScenarioPreset, &str)] = &[
    (ScenarioPreset::NightShift, "night-shift-60"),
    (ScenarioPreset::FacilityMap, "facility-layout"),
    (ScenarioPreset::S17Physical, "manual-sample-room"),
    (ScenarioPreset::S16GowningFatigue, "clean-workshop"),
    (ScenarioPreset::S21Fifo, "recovery-fifo"),
    (ScenarioPreset::S21Recovery, "recovery-exposure"),
    (ScenarioPreset::S22Outage, "quantities-outage"),
    (ScenarioPreset::S22Quantities, "quantities"),
    (ScenarioPreset::S23Thermal, "thermal-cycle"),
    (ScenarioPreset::S21EffectBoundary, "effect-boundary"),
    (ScenarioPreset::S20Facilities, "facilities"),
    (ScenarioPreset::S15ColdChainSop, "cold-chain"),
    (ScenarioPreset::S14CleanroomAirlock, "cleanroom-airlock"),
    (ScenarioPreset::S13MulticellLab, "multicell"),
    (ScenarioPreset::S12CoopShift, "coop-shift"),
    (ScenarioPreset::S11_3Bioprocess, "bioprocess"),
    (ScenarioPreset::S11_2BatchCip, "batch-cip"),
    (ScenarioPreset::S11TaskGraph, "task-graph"),
    (ScenarioPreset::S10ComplexDetour, "complex-detour"),
    (ScenarioPreset::S10Backpressure, "backpressure"),
    (ScenarioPreset::S10Pipeline, "pipeline"),
    (ScenarioPreset::S9Reagent, "reagent"),
    (ScenarioPreset::S8Sample, "sample"),
    (ScenarioPreset::S7SaveRestore, "save-restore"),
    (ScenarioPreset::S6Autonomous, "autonomous"),
    (ScenarioPreset::S5Contention, "contention"),
    (ScenarioPreset::S4CancelReplace, "cancel-replace"),
    (ScenarioPreset::S3Queue, "queue"),
    (ScenarioPreset::S2Detour, "detour"),
    (ScenarioPreset::S1Regression, "regression"),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Revision {
    tick: u64,
    command: u64,
    controls: u64,
}

#[derive(Default)]
pub(super) struct SavePoint {
    pub slot: Option<Slot>,
    pub written: Option<Revision>,
    pub controls: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Slot {
    pub id: String,
    pub name: String,
    pub millis: u64,
    pub tick: u64,
}

impl Slot {
    pub fn valid_id(id: &str) -> bool {
        id.len() == 32
            && id
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    }
    fn validate(&self) -> Result<(), String> {
        if !Self::valid_id(&self.id) || self.name.trim().is_empty() || self.millis == 0 {
            return Err("存档标识、名称或保存时间无效".into());
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct SaveGame {
    format: String,
    core_format: String,
    slot: Slot,
    world_name: String,
    source: String,
    layout: ScenarioDef,
    controller: String,
    controller_version: u32,
    snapshot: WorldSnapshot,
}

impl Session {
    pub(super) fn detach_slot(&mut self, id: &str) {
        if self.save.slot.as_ref().is_some_and(|s| s.id == id) {
            self.save.slot = None;
            self.save.written = None;
        }
    }
    pub(super) fn revision(&self) -> Revision {
        Revision {
            tick: self.world.now_tick().0,
            command: self.world.command_log().last().map_or(0, |entry| entry.seq),
            controls: self.save.controls,
        }
    }
    pub(super) fn is_dirty(&self) -> bool {
        self.save.written != Some(self.revision())
    }
    pub(super) fn capture(&self, slot: Slot) -> Result<String, String> {
        slot.validate()?;
        let source = PRESETS
            .iter()
            .find(|(p, _)| *p == self.preset)
            .ok_or("当前世界来源无法保存")?
            .1;
        let game = SaveGame {
            format: FORMAT.into(),
            core_format: SNAPSHOT_SCHEMA_V8.into(),
            slot,
            world_name: self.name.clone(),
            source: source.into(),
            layout: self.scenario.clone(),
            controller: if self.demo_script_enabled {
                "scenario-demo"
            } else {
                "manual"
            }
            .into(),
            controller_version: 1,
            snapshot: self.world.save_snapshot(),
        };
        serde_json::to_string(&game).map_err(|e| format!("无法封装运行存档：{e}"))
    }

    pub(super) fn from_save(json: &str, expected: Option<&str>, now: f64) -> Result<Self, String> {
        let header = header(json)?;
        if expected.is_some_and(|id| id != header.id) {
            return Err("槽标识与存档不一致".into());
        }
        let game: SaveGame =
            serde_json::from_str(json).map_err(|e| format!("运行存档缺少来源或必要数据：{e}"))?;
        let preset = PRESETS
            .iter()
            .find(|(_, key)| *key == game.source)
            .ok_or("未知的场景来源")?
            .0;
        if preset != ScenarioPreset::FacilityMap
            && preset.try_load_scenario().map_err(|e| e.to_string())? != game.layout
        {
            return Err("运行存档的初始布局与登记场景不一致".into());
        }
        if game.controller_version != 1 || game.world_name.trim().is_empty() {
            return Err("未知控制器版本或缺少世界名称".into());
        }
        let scripted = match game.controller.as_str() {
            "manual" => false,
            "scenario-demo" if preset.supports_demo() => true,
            _ => return Err("未知控制器或控制方式与场景不兼容".into()),
        };
        let mut next = Session::build(preset, game.layout, game.world_name, now)?;
        let mut world =
            World::load_snapshot(game.snapshot).map_err(|e| format!("无法恢复世界：{e}"))?;
        let view = world.view();
        if view.now_tick.0 != header.tick
            || world.has_workflow() != next.world.has_workflow()
            || !same_layout(&next.world.view(), &view)
        {
            return Err("存档的模拟拍、场景来源或设备布局与世界不一致".into());
        }
        world.set_paused(true);
        next.world = world;
        next.demo_script_enabled = scripted;
        next.visuals.reset_from_view(&next.world.view(), now, false);
        if expected.is_some() {
            next.save.slot = Some(header);
            next.save.written = Some(next.revision());
        }
        Ok(next)
    }
}

fn same_layout(initial: &WorldView, saved: &WorldView) -> bool {
    initial.scenario_id == saved.scenario_id
        && initial.room == saved.room
        && initial.obstacles == saved.obstacles
        && initial
            .doors
            .iter()
            .map(|d| (d.id, d.pos, d.kind))
            .eq(saved.doors.iter().map(|d| (d.id, d.pos, d.kind)))
        && initial
            .rooms
            .iter()
            .map(|r| (r.id, r.kind, &r.cells, &r.furnishings, &r.floor_markings))
            .eq(saved
                .rooms
                .iter()
                .map(|r| (r.id, r.kind, &r.cells, &r.furnishings, &r.floor_markings)))
        && initial
            .workers
            .iter()
            .map(|w| w.id)
            .eq(saved.workers.iter().map(|w| w.id))
        && initial
            .stations
            .iter()
            .map(|s| {
                (
                    s.id,
                    s.archetype,
                    s.footprint_pos,
                    s.footprint_size,
                    s.interaction_pos,
                )
            })
            .eq(saved.stations.iter().map(|s| {
                (
                    s.id,
                    s.archetype,
                    s.footprint_pos,
                    s.footprint_size,
                    s.interaction_pos,
                )
            }))
        && initial
            .storage_slots
            .iter()
            .map(|s| (s.id, s.interaction_pos))
            .eq(saved
                .storage_slots
                .iter()
                .map(|s| (s.id, s.interaction_pos)))
}

pub(super) fn header(json: &str) -> Result<Slot, String> {
    #[derive(Deserialize)]
    struct Header {
        format: String,
        core_format: Option<String>,
        slot: Option<Slot>,
    }
    let h: Header =
        serde_json::from_str(json).map_err(|e| format!("无法读取运行存档 JSON：{e}"))?;
    if h.format == super::maps::LAYOUT_FORMAT {
        return Err("这是布局文件。请在布局编辑器中导入；恢复运行请使用世界存档。".into());
    }
    if h.format != FORMAT {
        return Err(format!("不支持的运行存档版本 {}", h.format));
    }
    let core = h.core_format.ok_or("运行存档缺少世界版本")?;
    if core != SNAPSHOT_SCHEMA_V8 {
        return Err(format!("不支持的世界版本 {core}"));
    }
    let slot = h.slot.ok_or("运行存档缺少存档槽信息")?;
    slot.validate()?;
    Ok(slot)
}
