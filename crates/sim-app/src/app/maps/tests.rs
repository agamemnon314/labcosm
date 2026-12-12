use super::*;
use sim_core::{Command, SimTick, World};

fn cell(x: i32, y: i32) -> GridPos {
    GridPos { x, y }
}

// Renderer-specific regression. Layout and input guarantees have separate tests below.
// Compare every submitted batch, including scissor rectangles and callback identities.
fn egui_batches(draw: impl FnMut(&egui::Context)) -> Vec<(egui::Rect, egui::Shape)> {
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(920.0, 620.0),
        )),
        time: Some(1.0),
        ..Default::default()
    };
    let frame = ctx.run(input, draw);
    ctx.tessellate(frame.shapes, frame.pixels_per_point)
        .into_iter()
        .map(|batch| {
            let shape = match batch.primitive {
                egui::epaint::Primitive::Mesh(mesh) => egui::Shape::mesh(mesh),
                egui::epaint::Primitive::Callback(callback) => egui::Shape::Callback(callback),
            };
            (batch.clip_rect, shape)
        })
        .collect()
}

fn compare_with_simulation(editor: &mut MapEditor) -> Vec<(egui::Rect, egui::Shape)> {
    use crate::app::world_canvas::{CanvasViewport, WorldCanvas};
    use crate::hud::TasksUiState;
    use crate::tween::SelectedTarget;

    let live = World::new(editor.plan.clone()).unwrap().view();
    assert_eq!(editor.view, live);
    let mut visuals = VisualStateTracker::default();
    visuals.reset_from_view(&live, 0.0, false);
    let mut camera = editor.camera.clone();
    let actual = egui_batches(|ctx| editor.canvas(ctx));
    let expected = egui_batches(|ctx| {
        let scene = WorldCanvas {
            view: &live,
            visuals: &visuals,
            selected: editor.selected.map(SelectedTarget::Station),
            tasks: &TasksUiState::default(),
            now: 1.0,
            subtick: 0.0,
        };
        let space = CanvasViewport::Simulation {
            viewport: ctx.screen_rect(),
            over_hud: false,
        };
        scene.show(ctx, &mut camera, space, |_, _, _| {});
    });
    // A callback alone cannot prove that this renderer drew any pixels.
    assert!(actual.iter().any(|(_, shape)| {
        matches!(shape, egui::Shape::Mesh(mesh) if !mesh.indices.is_empty())
    }));
    assert!(
        actual == expected,
        "editor and live scene produced different egui batches"
    );
    actual
}

#[test]
fn egui_editor_and_simulation_match_across_move_rejection_and_undo() {
    let mut editor = MapEditor::builtin();
    editor.select(Some(cell(15, 42)));
    let original = compare_with_simulation(&mut editor);
    editor.tool = Tool::Move;
    editor.click(cell(16, 42)).unwrap();
    let moved = compare_with_simulation(&mut editor);
    assert!(original != moved);
    editor.tool = Tool::Move;
    assert!(editor.click(cell(20, 42)).is_err());
    assert!(compare_with_simulation(&mut editor) == moved);
    editor.undo();
    assert!(compare_with_simulation(&mut editor) == original);
}

#[test]
fn moving_equipment_by_pointer_uses_the_displayed_cells_after_pan_and_zoom() {
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(940.0, 620.0));
    let mut editor = MapEditor::builtin();
    editor.camera.zoom = 1.6;
    editor.camera.pan_cells = egui::vec2(-9.0, 10.0);
    editor.tool = Tool::Move;
    let mut viewport = screen;
    let mut frame = |editor: &mut MapEditor, events| {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::SidePanel::left("tools")
                .exact_width(245.0)
                .show(ctx, |_| {});
            viewport = ctx.available_rect();
            editor.canvas(ctx);
        });
        viewport
    };
    let rect = frame(&mut editor, vec![]);
    let proj = editor.camera.projection_in(rect, editor.plan.room);
    for (x, y) in [(18, 43), (16, 42)] {
        let pos = proj.cell_rect(x, y).center();
        assert!(rect.contains(pos));
        for pressed in [true, false] {
            frame(
                &mut editor,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
    }
    assert_eq!(editor.plan.station.footprint_pos, cell(16, 42));
    assert_eq!(editor.view.station.interaction_pos, cell(16, 44));
}

#[test]
fn five_suites_have_equipment_and_are_reachable_in_the_simulator() {
    let editor = MapEditor::combined();
    let p = editor.scenario();
    let counts = [
        ("上游车间", 5),
        ("下游车间", 9),
        ("培养基配制间", 6),
        ("清洗间", 5),
        ("G032 分析实验室（独立展厅）", 4),
        ("控制室", 1),
    ];
    assert_eq!(
        editor
            .view
            .rooms
            .iter()
            .filter(|r| r.kind != sim_core::RoomZoneKind::Unmapped)
            .count(),
        19
    );
    assert_eq!(p.doors.len(), 18);
    for (room, count) in counts {
        let zone = editor.view.rooms.iter().find(|r| r.name == room).unwrap();
        assert_eq!(
            layout::stations(p)
                .filter(|s| zone.cells.contains(&s.footprint_pos))
                .count(),
            count
        );
    }
    let mut world = World::new(p.clone()).unwrap();
    for s in layout::stations(p) {
        world.apply_command(Command::EnqueueManualCheck {
            station_id: s.id,
            duration_ticks: Some(1),
        });
    }
    world.advance_to(SimTick(2400)).unwrap();
    assert_eq!(world.view().completions.len(), 30);
}

#[test]
fn pilot_plant_shows_the_overhead_footprint_and_preserves_it_in_the_combined_layout() {
    use sim_core::RoomZoneKind;
    let plant = MapEditor::builtin();
    let combined = MapEditor::combined();
    assert_eq!((plant.plan.room.width, plant.plan.room.height), (58, 50));
    let world = World::new(plant.plan.clone()).unwrap();
    for (x, y, id) in [
        (17, 14, 8),
        (16, 21, 9),
        (31, 19, 10),
        (49, 6, 11),
        (48, 12, 12),
        (53, 15, 13),
        (48, 20, 14),
        (38, 20, 19),
        (6, 17, 16),
        (4, 21, 17),
        (9, 21, 18),
        (7, 29, 6),
    ] {
        let p = cell(x, y);
        let room = plant.view.room_at(p).unwrap();
        assert_eq!(room.id, RoomId(id));
        assert_ne!(room.kind, RoomZoneKind::Unmapped);
        assert!(world.can_reach(plant.plan.worker.pos, p));
        assert_eq!(room.cells, combined.view.room_at(p).unwrap().cells);
    }
    for p in [
        cell(5, 6),
        cell(10, 27),
        cell(6, 36),
        cell(54, 26),
        cell(54, 34),
    ] {
        assert_eq!(plant.view.room_at(p).unwrap().kind, RoomZoneKind::Unmapped);
        assert!(!world.can_reach(plant.plan.worker.pos, p));
    }
    assert!(
        plant
            .view
            .rooms
            .iter()
            .all(|r| r.id != RoomId(5) && r.id != RoomId(20))
    );
    for p in [cell(4, 21), cell(9, 21)] {
        let room = plant.view.room_at(p).unwrap();
        assert!(
            room.floor_markings
                .iter()
                .any(|m| m.kind == sim_core::FloorMarkingKind::BlueFloor
                    && sim_core::expand_footprint_cells(m.pos, m.size).any(|c| c == p))
        );
        assert!(world.can_reach(plant.plan.worker.pos, p));
    }
    assert_eq!(plant.view.stations.len(), 26);
}

#[test]
fn pilot_plant_groups_and_g032_bench_rows_survive_export() {
    use EquipmentArchetype::{AnalyticalBench, DiskStackCentrifuge, PilotBioreactor};
    let map = MapEditor::combined();
    let json = serde_json::to_string(map.scenario()).unwrap();
    let restored: ScenarioDef = serde_json::from_str(&json).unwrap();
    let view = World::new(restored).unwrap().view();
    let room = |x, y| &view.room_at(cell(x, y)).unwrap().name;
    assert_eq!(room(29, 41), "上游车间");
    assert!(view.obstacles.contains(&cell(30, 41)));
    assert_eq!(room(31, 41), "下游车间");
    assert_eq!(room(27, 29), "控制室");
    assert_eq!(room(16, 24), "主通廊");
    assert_eq!(room(16, 4), "培养基配制间");
    assert_eq!(room(32, 6), "清洗间");
    assert_eq!(
        view.stations
            .iter()
            .filter(|s| s.archetype == PilotBioreactor)
            .count(),
        3
    );
    for st in view
        .stations
        .iter()
        .filter(|s| matches!(s.archetype, PilotBioreactor | DiskStackCentrifuge))
    {
        assert_eq!(view.room_at(st.footprint_pos).unwrap().name, "上游车间");
    }
    let benches: Vec<_> = view
        .stations
        .iter()
        .filter(|s| s.archetype == AnalyticalBench)
        .map(|s| {
            (
                s.footprint_pos,
                s.footprint_size.width,
                s.footprint_size.height,
            )
        })
        .collect();
    assert_eq!(
        benches,
        [
            (cell(60, 5), 17, 2),
            (cell(59, 10), 15, 2),
            (cell(58, 16), 12, 2)
        ]
    );
}

#[test]
fn editor_moves_footprint_and_ports_atomically_and_undo_restores_original() {
    let mut e = MapEditor::builtin();
    let orig = e.plan.clone();
    let initial_view = World::new(orig.clone()).unwrap().view();
    assert_eq!(e.view, initial_view);
    e.select(Some(cell(15, 42)));
    e.tool = Tool::Move;
    e.click(cell(16, 42)).unwrap();
    assert_eq!(e.plan.station.footprint_pos, cell(16, 42));
    assert_eq!(e.plan.station.interaction_pos, cell(16, 44));
    assert_eq!(e.plan.station.extra_interaction_pos, vec![cell(17, 44)]);
    e.tool = Tool::Move;
    let valid = e.plan.clone();
    let moved_view = World::new(valid.clone()).unwrap().view();
    assert_eq!(e.view, moved_view);
    assert_ne!(initial_view, moved_view);
    assert!(e.click(cell(20, 42)).is_err());
    assert_eq!(e.plan, valid);
    assert_eq!(e.view, moved_view);
    e.undo();
    assert_eq!(e.plan, orig);
    assert_eq!(e.view, initial_view);
}

#[test]
fn door_relocation_preserves_reachability_and_named_partitions() {
    let mut e = MapEditor::builtin();
    e.tool = Tool::Wall;
    assert!(e.click(cell(18, 26)).is_err());
    e.tool = Tool::Door;
    e.click(cell(19, 26)).unwrap();
    e.tool = Tool::Wall;
    e.click(cell(18, 26)).unwrap();
    assert_eq!(
        e.view
            .rooms
            .iter()
            .filter(|r| r.kind != sim_core::RoomZoneKind::Unmapped)
            .count(),
        17
    );
    assert_eq!(e.plan.doors.len(), 16);
    e.tool = Tool::Erase;
    assert!(e.click(cell(18, 26)).is_err());
}

#[test]
fn surveyed_furniture_blocks_walking_and_can_be_moved_independently_of_equipment() {
    let mut editor = MapEditor::builtin();
    let orig = editor.plan.clone();
    let world = World::new(orig.clone()).unwrap();
    let r = world.view();
    assert_eq!(
        r.rooms.iter().map(|r| r.furnishings.len()).sum::<usize>(),
        83
    );
    assert_eq!(
        r.stations
            .iter()
            .filter(|s| s.archetype == EquipmentArchetype::ChromatographyColumn)
            .count(),
        3
    );
    let chair = cell(26, 34);
    let dest = cell(27, 35);
    assert!(!world.can_reach(orig.worker.pos, chair));
    assert!(world.can_reach(orig.worker.pos, dest));
    assert_eq!(
        r.room_at(cell(6, 4)).unwrap().kind,
        sim_core::RoomZoneKind::Unmapped
    );
    editor.select(Some(chair));
    editor.tool = Tool::Move;
    assert!(editor.click(cell(15, 42)).is_err());
    assert_eq!(editor.plan, orig);
    editor.click(dest).unwrap();
    let moved = World::new(editor.plan.clone()).unwrap();
    assert!(moved.can_reach(orig.worker.pos, chair));
    assert!(!moved.can_reach(orig.worker.pos, dest));
    assert_eq!(moved.view().stations, r.stations);
    editor.undo();
    assert_eq!(editor.plan, orig);
}

#[test]
fn place_rename_export_import_remove_and_reject_invalid_document() {
    let mut e = MapEditor::builtin();
    e.kind = EquipmentArchetype::Balance;
    e.tool = Tool::Place;
    e.click(cell(14, 39)).unwrap();
    e.name = "天平 B".into();
    e.rename().unwrap();
    let json = serde_json::to_string(&e.plan).unwrap();
    let mut opened = MapEditor::builtin();
    opened.import(&json).unwrap();
    assert_eq!(opened.plan, e.plan);
    assert!(opened.import("{}").is_err());
    assert_eq!(opened.plan, e.plan);
    opened.tool = Tool::Erase;
    opened.click(cell(14, 39)).unwrap();
    assert_eq!(opened.plan, MapEditor::builtin().plan);
}
