use sim_core::{
    DoorDef, DoorId, DoorKind, EquipmentArchetype, GridPos, RoomId, RoomZoneDef, RoomZoneKind,
    ScenarioDef, StationDef, StationId, World, WorldView,
};
use std::collections::HashSet;

pub(super) fn stations(plan: &ScenarioDef) -> impl Iterator<Item = &StationDef> {
    std::iter::once(&plan.station).chain(&plan.extra_stations)
}

pub(super) fn ports(st: &StationDef) -> impl Iterator<Item = GridPos> + '_ {
    std::iter::once(st.interaction_pos).chain(st.extra_interaction_pos.iter().copied())
}

pub(super) fn station_at(view: &WorldView, p: GridPos) -> Option<StationId> {
    view.stations
        .iter()
        .find(|s| s.contains_footprint_cell(p))
        .map(|s| s.id)
}

pub(super) fn preview(plan: &ScenarioDef) -> Result<WorldView, String> {
    // Bound document work before invoking topology or allocating a navigation grid.
    if plan.room.width > 256 || plan.room.height > 256 {
        return Err("编辑器支持最大 256 × 256 格地图".into());
    }
    if stations(plan).any(|s| !plan.room.contains(s.footprint_pos))
        || plan.room_zones.iter().any(|z| z.id.0 > u32::MAX - 65537)
    {
        return Err("设备锚点或分区编号超出范围".into());
    }
    let world = World::new(plan.clone()).map_err(placement_error)?;
    let view = world.view();
    let start = plan.worker.pos;
    let mut used = HashSet::new();
    let stores = view
        .storage_slots
        .iter()
        .map(|s| (&s.name, s.interaction_pos))
        .chain(
            view.reagent_catalog
                .iter()
                .map(|r| (&r.name, r.interaction_pos)),
        );
    for (name, access) in stores {
        if !world.can_reach(start, access) {
            return Err(format!("无法到达「{name}」的存取位置"));
        }
    }
    for st in stations(plan) {
        for port in ports(st) {
            if !world.can_reach(start, port) {
                return Err(format!(
                    "无法到达「{}」操作位 ({}, {})",
                    st.name, port.x, port.y
                ));
            }
            if !used.insert(port) || plan.doors.iter().any(|d| d.pos == port) {
                return Err(format!("「{}」操作位与门或其他操作位重叠", st.name));
            }
        }
    }
    for z in plan
        .room_zones
        .iter()
        .filter(|z| z.kind != RoomZoneKind::Unmapped)
    {
        if !view
            .rooms
            .iter()
            .find(|r| r.id == z.id)
            .is_some_and(|r| r.cells.iter().any(|&p| world.can_reach(start, p)))
        {
            return Err(format!("「{}」需要可通行的入口", z.name));
        }
    }
    Ok(view)
}

fn placement_error(error: sim_core::ScenarioError) -> String {
    use sim_core::ScenarioError::*;
    let (reason, pos) = match error {
        StationFootprintOverlap { pos, .. } => ("与已有设备占地重叠", pos),
        DuplicateInteractionSpot { pos, .. } => ("操作位已被占用", pos),
        OutOfBounds { pos, .. } => ("超出布局边界", pos),
        StationAndInteractionOverlap { pos } => ("设备占地与操作位重叠", pos),
        WorkerOnStationFootprint { pos } => ("设备占地与人员位置重叠", pos),
        EntityOnObstacle { pos, .. } => ("此格的对象与障碍物重叠", pos),
        DoorOverlap { pos, .. } => ("门的位置与其他对象重叠", pos),
        InvalidRoomSeed { pos, .. } => ("分区起点需要可通行的地格", pos),
        other => return other.to_string(),
    };
    format!("{reason}（{}, {}）", pos.x, pos.y)
}

pub(super) fn place(
    plan: &mut ScenarioDef,
    at: GridPos,
    kind: EquipmentArchetype,
) -> Result<StationId, String> {
    let id = stations(plan)
        .map(|s| s.id.0)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or("设备编号已满")?;
    let profile = kind.profile();
    let pos = GridPos {
        x: at.x,
        y: at.y + i32::from(profile.recommended_footprint.height),
    };
    let extra = (1..profile.recommended_interaction_ports)
        .map(|offset| GridPos {
            x: pos.x + i32::from(offset),
            y: pos.y,
        })
        .collect();
    plan.extra_stations.push(StationDef {
        id: StationId(id),
        name: kind.label_cn().into(),
        archetype: kind,
        footprint_pos: at,
        footprint_size: profile.recommended_footprint,
        interaction_pos: pos,
        extra_interaction_pos: extra,
        default_check_duration_ticks: 4,
        default_auto_setup_ticks: 2,
        default_auto_run_ticks: 6,
        ..StationDef::default()
    });
    Ok(StationId(id))
}

pub(super) fn station_mut(
    plan: &mut ScenarioDef,
    id: StationId,
) -> Result<&mut StationDef, String> {
    std::iter::once(&mut plan.station)
        .chain(&mut plan.extra_stations)
        .find(|s| s.id == id)
        .ok_or_else(|| "请选择设备".into())
}

pub(super) fn translate(plan: &mut ScenarioDef, id: StationId, at: GridPos) -> Result<(), String> {
    let st = station_mut(plan, id)?;
    let dx = at.x - st.footprint_pos.x;
    let dy = at.y - st.footprint_pos.y;
    st.footprint_pos = at;
    for p in std::iter::once(&mut st.interaction_pos).chain(&mut st.extra_interaction_pos) {
        p.x += dx;
        p.y += dy;
    }
    Ok(())
}

pub(super) fn remove_station(plan: &mut ScenarioDef, id: StationId) -> Result<(), String> {
    if plan.station.id == id {
        if plan.extra_stations.is_empty() {
            return Err("场景至少需要一台设备".into());
        }
        plan.station = plan.extra_stations.remove(0);
    } else {
        plan.extra_stations.retain(|s| s.id != id);
    }
    Ok(())
}

pub(super) fn wall(plan: &mut ScenarioDef, p: GridPos) {
    plan.doors.retain(|d| d.pos != p);
    if !plan.obstacles.contains(&p) {
        plan.obstacles.push(p);
    }
}

pub(super) fn door(plan: &mut ScenarioDef, p: GridPos) -> Result<(), String> {
    if plan.doors.iter().any(|d| d.pos == p) {
        return Ok(());
    }
    if !plan.obstacles.contains(&p) {
        return Err("请点击墙格开门".into());
    }
    plan.obstacles.retain(|w| *w != p);
    let id = plan
        .doors
        .iter()
        .map(|d| d.id.0)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or("门编号已满")?;
    plan.doors.push(DoorDef {
        interlock: None,
        max_occupants: 1,
        id: DoorId(id),
        name: "通行门".into(),
        pos: p,
        kind: DoorKind::StandardDoor,
        traversal_ticks: None,
    });
    Ok(())
}

pub(super) fn name_room(
    plan: &mut ScenarioDef,
    id: RoomId,
    p: GridPos,
    name: &str,
) -> Result<(), String> {
    if let Some(z) = plan.room_zones.iter_mut().find(|z| z.id == id) {
        z.name = name.into();
    } else {
        plan.room_zones.push(RoomZoneDef {
            furnishings: Vec::new(),
            floor_markings: Vec::new(),
            id,
            name: name.into(),
            seed_pos: p,
            kind: RoomZoneKind::GeneralLab,
            initial_cleanliness_permille: 1000,
            min_cleanliness_permille: None,
            shed_per_tick_permille: None,
        });
    }
    Ok(())
}

pub(super) fn add_furnishing(
    plan: &mut ScenarioDef,
    room: &sim_core::RoomView,
    item: sim_core::Furnishing,
) -> Result<(), String> {
    if room.kind == RoomZoneKind::Unmapped {
        return Err("请选择参观区内的地格".into());
    }
    name_room(plan, room.id, item.pos, &room.name)?;
    let zone = plan
        .room_zones
        .iter_mut()
        .find(|z| z.id == room.id)
        .ok_or("房间不存在")?;
    zone.furnishings.push(item);
    Ok(())
}

pub(super) fn remove_furnishing(plan: &mut ScenarioDef, item: sim_core::Furnishing) {
    for room in &mut plan.room_zones {
        room.furnishings.retain(|f| *f != item);
    }
}
