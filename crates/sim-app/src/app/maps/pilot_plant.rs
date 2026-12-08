use super::FIVE_SUITE;
use sim_core::{GridPos, RoomId, RoomZoneKind, ScenarioDef, World};
use std::collections::HashSet;
use std::sync::OnceLock;

// The combined game scenario attaches a separately scanned gallery to the pilot plant.
// Keep a single authored layout for both choices in the editor and simulation.
const G032: RoomId = RoomId(5);
const GALLERY_LINK: RoomId = RoomId(20);

pub(crate) fn pilot_plant() -> ScenarioDef {
    static PLAN: OnceLock<ScenarioDef> = OnceLock::new();
    PLAN.get_or_init(extract_pilot_plant).clone()
}

fn extract_pilot_plant() -> ScenarioDef {
    let mut plan: ScenarioDef = serde_json::from_str(FIVE_SUITE).expect("built-in NIBRT layout");
    let view = World::new(plan.clone()).expect("valid NIBRT layout").view();
    let in_plant = |id: RoomId| id != G032 && id != GALLERY_LINK;
    let floor: HashSet<_> = view
        .rooms
        .iter()
        .filter(|r| in_plant(r.id) && r.kind != RoomZoneKind::Unmapped)
        .flat_map(|r| r.cells.iter().copied())
        .collect();
    plan.room_zones.retain(|z| in_plant(z.id));
    plan.extra_stations
        .retain(|s| floor.contains(&s.footprint_pos));
    plan.doors.retain(|d| {
        let GridPos { x, y } = d.pos;
        [(0, 1), (1, 0)].iter().any(|&(dx, dy)| {
            floor.contains(&GridPos {
                x: x - dx,
                y: y - dy,
            }) && floor.contains(&GridPos {
                x: x + dx,
                y: y + dy,
            })
        })
    });
    let doors: HashSet<_> = plan.doors.iter().map(|d| d.pos).collect();
    let mut walls = HashSet::new();
    for &GridPos { x, y } in &floor {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let p = GridPos {
                    x: x + dx,
                    y: y + dy,
                };
                if !floor.contains(&p) && !doors.contains(&p) {
                    walls.insert(p);
                }
            }
        }
    }
    plan.obstacles = walls.into_iter().collect();
    plan.obstacles.sort_unstable_by_key(|p| (p.y, p.x));
    plan.room.width = plan.obstacles.iter().map(|p| p.x as u32).max().unwrap() + 2;
    plan.id = "nibrt_pilot_plant".into();
    plan.title = "NIBRT 中试厂 · 整厂平面图".into();
    plan
}
