//! The demo extends the tour's north and south wings with an enclosed
//! service floor. Corridor cells carry traffic only.
use super::*;
use sim_core::{
    DoorDef, DoorId, DoorKind, Furnishing, FurnitureKind as F, GridPos, RoomId, RoomZoneDef,
    RoomZoneKind as Zone, StorageCondition, WorkerErgonomics,
};

fn at(x: i32, y: i32) -> GridPos {
    GridPos { x, y }
}
fn fixture(kind: F, x: i32, y: i32) -> Furnishing {
    Furnishing {
        kind,
        pos: at(x, y),
        size: Default::default(),
    }
}
fn room(
    scene: &mut ScenarioDef,
    name: &str,
    kind: Zone,
    seed_pos: GridPos,
    furnishings: Vec<Furnishing>,
) {
    scene.room_zones.push(RoomZoneDef {
        id: RoomId(scene.room_zones.iter().map(|r| r.id.0).max().unwrap_or(0) + 1),
        name: name.into(),
        kind,
        seed_pos,
        furnishings,
        floor_markings: vec![],
        initial_cleanliness_permille: 1000,
        min_cleanliness_permille: None,
        shed_per_tick_permille: None,
    });
}
fn door(scene: &mut ScenarioDef, pos: GridPos, kind: DoorKind, name: &str) {
    scene.doors.push(DoorDef {
        id: DoorId(scene.doors.iter().map(|d| d.id.0).max().unwrap_or(0) + 1),
        name: name.into(),
        kind,
        pos,
        max_occupants: 1,
        interlock: None,
        traversal_ticks: None,
    });
}
fn south(p: &mut GridPos) {
    if p.y >= 13 {
        p.y += 6;
    }
}

pub(super) fn build(scene: &mut ScenarioDef, layout: usize) {
    scene.id = "operations-demo-v2".into();
    scene.room.height += 6;
    for p in &mut scene.obstacles {
        south(p);
    }
    for d in &mut scene.doors {
        south(&mut d.pos);
    }
    for r in &mut scene.room_zones {
        south(&mut r.seed_pos);
        for f in &mut r.furnishings {
            south(&mut f.pos);
        }
        for m in &mut r.floor_markings {
            south(&mut m.pos);
        }
        match r.id.0 {
            1 => {
                r.name = "公共走廊".into();
                r.seed_pos = at(0, 9);
            }
            3 => {
                r.name = "洁净室".into();
                r.kind = Zone::CleanroomGradeC;
                // Gown changes are enabled independently of fatigue and room decay.
                r.shed_per_tick_permille = Some(0);
            }
            9 => {
                r.name = "配液乙".into();
                r.kind = Zone::GeneralLab;
            }
            _ => {}
        }
    }
    for st in std::iter::once(&mut scene.station).chain(&mut scene.extra_stations) {
        south(&mut st.footprint_pos);
        south(&mut st.interaction_pos);
        for spot in &mut st.extra_interaction_pos {
            south(spot);
        }
    }
    for w in std::iter::once(&mut scene.worker).chain(&mut scene.extra_workers) {
        south(&mut w.pos);
        w.ergonomics = Some(WorkerErgonomics {
            enforce_cleanroom_gown: true,
            initial_fatigue_permille: 0,
            work_fatigue_per_tick_permille: 0,
            move_fatigue_per_tick_permille: 0,
            sterile_suit_fatigue_bonus_permille: 0,
            idle_recovery_per_tick_permille: 1,
            rest_room_recovery_per_tick_permille: 1,
            rest_threshold_permille: 1000,
            resume_threshold_permille: 0,
        });
    }

    // The north wing already has outer doors. All routes to the two
    // clean-room work spots now cross the same changing room.
    for x in 9..=20 {
        if [11, 18].contains(&x) {
            door(scene, at(x, 4), DoorKind::Airlock, "内门");
        } else {
            scene.obstacles.push(at(x, 4));
        }
    }
    room(
        scene,
        "更衣间",
        Zone::ChangingRoom,
        at(14, 5),
        vec![fixture(F::Cabinet, 9, 5), fixture(F::Cabinet, 20, 5)],
    );

    // Each room opens to just one cross-aisle. A shortest path between
    // work sites cannot cut through the coffee room or the stores.
    for (left, right, entry, name, kind) in [
        (0, 7, 7, "咖啡室", Zone::OfficeRest),
        (9, 16, 16, "冷藏室", Zone::ColdStorage4C),
        (19, 26, 19, "常温库", Zone::GeneralLab),
        (28, 35, 28, "办公室", Zone::OfficeRest),
    ] {
        for x in left..=right {
            for y in [10, 16] {
                scene.obstacles.push(at(x, y));
            }
        }
        for x in [left, right] {
            if x == 0 || x == 35 {
                continue;
            }
            for y in 11..=15 {
                if x == entry && y == 13 {
                    door(scene, at(x, y), DoorKind::StandardDoor, name);
                } else {
                    scene.obstacles.push(at(x, y));
                }
            }
        }
        let mut furniture = vec![];
        if kind == Zone::OfficeRest {
            let start = if left == 0 { 0 } else { left + 1 };
            for (x, y) in [(1, 11), (3, 11), (5, 11), (2, 14), (4, 14)] {
                furniture.push(fixture(F::Chair, start + x, y));
            }
            let (edge, desk) = if left == 0 {
                (0, F::Counter)
            } else {
                (35, F::Console)
            };
            let table = if left == 0 { F::Worktable } else { F::Console };
            for (x, y) in [(2, 11), (4, 11), (3, 14)] {
                furniture.push(fixture(table, start + x, y));
            }
            furniture.push(fixture(desk, edge, 12));
            furniture.push(fixture(F::Worktable, edge, 14));
            furniture.push(fixture(F::Display, edge, 11));
        }
        room(scene, name, kind, at(left + 2, 13), furniture);
    }

    // Choose actual banks, not permutations of the same cells.
    let columns = [[1, 4], [2, 5], [1, 6]][layout];
    for (i, (item, slot)) in scene
        .samples
        .iter_mut()
        .zip(&mut scene.storage_slots)
        .enumerate()
    {
        let cold = i % 2 == 0;
        let x = if cold {
            9 + columns[(i / 2) % 2]
        } else {
            26 - columns[(i / 2) % 2]
        };
        let top = i < 4;
        slot.pos = at(x, if top { 11 } else { 15 });
        slot.interaction_pos = at(x, if top { 12 } else { 14 });
        slot.room_supplied = cold;
        slot.storage_condition = if cold {
            StorageCondition::Cold4C
        } else {
            StorageCondition::Ambient
        };
        item.storage_condition = slot.storage_condition;
        slot.name = format!("{}柜 {}", if cold { "冷藏" } else { "常温" }, i / 2 + 1);
    }
}

#[cfg(test)]
pub(super) fn test_game(layout: usize) -> Campaign {
    Campaign::new(Config {
        version: "operations-demo-v2".into(),
        seed: 71,
        layout,
        environment: 1,
        horizon: 960,
    })
    .unwrap()
}
#[test]
fn stores_and_changing_room_are_physical() {
    use sim_core::{CleanroomGown, ProtectionSource};
    let mut banks = Set::new();
    for layout in 0..3 {
        let mut g = test_game(layout);
        let v = g.floor();
        let mut positions = Set::new();
        for s in &v.storage_slots {
            let room = v.room_at(s.pos).unwrap();
            assert!(matches!(room.name.as_str(), "常温库" | "冷藏室"));
            assert_eq!(v.room_at(s.interaction_pos).unwrap().id, room.id);
            assert!(positions.insert((s.pos.x, s.pos.y)));
            let token = v.samples.iter().find(|m| Some(m.id) == s.occupant).unwrap();
            if room.kind == Zone::ColdStorage4C {
                assert_eq!(
                    token.protection,
                    Some((ProtectionSource::Room, StorageCondition::Cold4C))
                );
            } else {
                assert_eq!(s.storage_condition, StorageCondition::Ambient);
            }
            for w in &v.workers {
                assert!(g.world.can_reach(w.pos, s.interaction_pos));
            }
        }
        assert_eq!(positions.len(), 8);
        assert!(banks.insert(positions));
        assert_eq!(
            v.storage_slots.iter().filter(|s| s.room_supplied).count(),
            4
        );
        let id = P(1);
        for (dest, expected) in [
            (v.stations[2].interaction_pos, CleanroomGown::CleanSuitC),
            (v.storage_slots[0].interaction_pos, CleanroomGown::LabCoat),
        ] {
            let action = PhysicalAction::MoveWorker {
                worker_id: id,
                destination: dest,
            };
            g.world.check_action(&action).unwrap();
            assert!(matches!(
                g.world.apply_command(Command::SubmitAction { action }),
                CommandOutcome::Accepted { .. }
            ));
            let mut starts = 0;
            let mut changing = false;
            for _ in 0..100 {
                advance_physics(&mut g.world);
                let view = g.floor();
                let w = &view.workers[0];
                if w.gowning_ticks_left > 0 {
                    assert_eq!(view.room_at(w.pos).unwrap().kind, Zone::ChangingRoom);
                    if !changing {
                        starts += 1;
                    }
                }
                changing = w.gowning_ticks_left > 0;
                if !w.busy {
                    break;
                }
            }
            let end = g.floor();
            assert_eq!(starts, 1);
            assert_eq!(end.workers[0].pos, dest);
            assert_eq!(end.workers[0].gown, expected);
        }
    }
}
