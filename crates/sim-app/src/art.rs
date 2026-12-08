use crate::camera::CameraProjection;
use crate::theme::{
    AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, INFO_BLUE, NAMEPLATE_BG, OK_GREEN, SLATE_BORDER,
    SLATE_INPUT, TEXT_PRIMARY, W1_TEAL, W2_CORAL, WALL_CORE, WALL_FACE, WALL_OUTLINE, WALL_TOP,
    WARN_YELLOW, WORK_EMERALD,
};
use crate::tween::{MoteKind, Rot4, SelectedTarget, VisualStateTracker, cell_center};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::{
    GridPos, ReagentLedgerView, SampleLocation, StationView, StorageSlotView, TaskBlockReason,
    WorkerId, WorkerView, WorldView,
};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GizmoIcon {
    ManualCheck,
    AutonomousCheck,
    SampleProcess,
    RestockReagent,
    SaveSnapshot,
    LoadSnapshot,
    CancelTask,
    StepOne,
    StepFive,
    ResetScene,
}

#[derive(Copy, Clone, Debug)]
struct WorkerPalette {
    trim: Color32,
    coat: Color32,
    hair: Color32,
    skin: Color32,
    accent_glow: Color32,
}

fn palette_for(worker_id: WorkerId) -> WorkerPalette {
    match (worker_id.0.saturating_sub(1)) % 4 {
        0 => WorkerPalette {
            trim: Color32::from_rgb(22, 146, 174),
            coat: Color32::from_rgb(241, 247, 252),
            hair: Color32::from_rgb(42, 48, 60),
            skin: Color32::from_rgb(235, 196, 166),
            accent_glow: W1_TEAL,
        },
        1 => WorkerPalette {
            trim: Color32::from_rgb(228, 108, 40),
            coat: Color32::from_rgb(248, 241, 232),
            hair: Color32::from_rgb(138, 62, 34),
            skin: Color32::from_rgb(238, 198, 168),
            accent_glow: W2_CORAL,
        },
        2 => WorkerPalette {
            trim: Color32::from_rgb(38, 168, 112),
            coat: Color32::from_rgb(238, 248, 243),
            hair: Color32::from_rgb(64, 44, 34),
            skin: Color32::from_rgb(232, 194, 164),
            accent_glow: WORK_EMERALD,
        },
        _ => WorkerPalette {
            trim: Color32::from_rgb(124, 92, 218),
            coat: Color32::from_rgb(243, 240, 252),
            hair: Color32::from_rgb(52, 48, 72),
            skin: Color32::from_rgb(236, 198, 170),
            accent_glow: Color32::from_rgb(167, 139, 250),
        },
    }
}

struct WallMask {
    w: i32,
    h: i32,
    stride: usize,
    cells: Vec<bool>,
}

impl WallMask {
    fn from_view(view: &WorldView) -> Self {
        let w = view.room.width as i32;
        let h = view.room.height as i32;
        let stride = (w + 2).max(0) as usize;
        let rows = (h + 2).max(0) as usize;
        let mut cells = vec![false; stride * rows];
        for gy in -1..=h {
            for gx in -1..=w {
                if (gx == -1 || gx == w || gy == -1 || gy == h) && !(gy == h && gx == 1) {
                    cells[(gy + 1) as usize * stride + (gx + 1) as usize] = true;
                }
            }
        }
        for obs in &view.obstacles {
            if obs.x >= 0 && obs.x < w && obs.y >= 0 && obs.y < h {
                cells[(obs.y + 1) as usize * stride + (obs.x + 1) as usize] = true;
            }
        }
        Self {
            w,
            h,
            stride,
            cells,
        }
    }

    #[inline]
    fn is_wall(&self, gx: i32, gy: i32) -> bool {
        if gx < -1 || gx > self.w || gy < -1 || gy > self.h {
            return false;
        }
        self.cells[(gy + 1) as usize * self.stride + (gx + 1) as usize]
    }
}

/// Renders the entire 2.5D laboratory floor, linked walls, equipment, directional researchers,
/// floating `GenDraw::FillableBar` overlays, `Fleck` motes, and selection brackets.
#[allow(clippy::too_many_arguments)]
pub fn draw_world(
    painter: &egui::Painter,
    view: &WorldView,
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    hover_cell: Option<GridPos>,
    selected: SelectedTarget,
    now_secs: f64,
    subtick_alpha: f32,
) {
    let w = view.room.width as i32;
    let h = view.room.height as i32;
    let cell = proj.cell_px;
    let wall_mask = WallMask::from_view(view);

    // 1. Exterior foundation halo outside the room perimeter
    let outer_rect = Rect::from_min_max(proj.cell_rect(-1, -1).min, proj.cell_rect(w, h).max);
    painter.rect_filled(
        outer_rect.expand(4.0_f32),
        Rounding::same(6.0),
        Color32::from_rgba_unmultiplied(8, 12, 18, 160),
    );

    // 2. Sterile cleanroom floor tiles
    let station_px = proj.world_to_screen(cell_center(view.station.footprint_pos));
    for y in 0..h {
        for x in 0..w {
            let r = proj.cell_rect(x, y);
            let checker = (x + y) % 2 == 0;
            // Subtle warm cleanroom lighting near the central bench
            let dist =
                ((r.center() - station_px).length() / (cell * 4.8_f32)).clamp(0.0_f32, 1.0_f32);
            let light_boost = ((1.0_f32 - dist) * 14.0_f32) as i16;
            let base = if checker {
                (174, 184, 194)
            } else {
                (165, 175, 186)
            };
            let fill = Color32::from_rgb(
                (base.0 + light_boost).clamp(0, 255) as u8,
                (base.1 + light_boost).clamp(0, 255) as u8,
                (base.2 + light_boost).clamp(0, 255) as u8,
            );
            painter.rect_filled(r, 0.0, fill);
            // Tile bevel highlight on top & left edges
            painter.line_segment(
                [r.left_top(), r.right_top()],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(235, 242, 248, 65)),
            );
            painter.line_segment(
                [r.left_top(), r.left_bottom()],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(235, 242, 248, 52)),
            );
            // Tile grout bottom & right
            painter.line_segment(
                [r.left_bottom(), r.right_bottom()],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(92, 104, 118, 95)),
            );
            painter.line_segment(
                [r.right_top(), r.right_bottom()],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(92, 104, 118, 95)),
            );
            // Corner micro-studs on high zoom
            if cell >= 52.0_f32 {
                let stud = Color32::from_rgba_unmultiplied(112, 126, 140, 110);
                painter.circle_filled(r.left_top() + Vec2::splat(4.0_f32), 1.0_f32, stud);
                painter.circle_filled(r.right_bottom() - Vec2::splat(4.0_f32), 1.0_f32, stud);
            }
            if cell >= 56.0_f32 {
                painter.text(
                    r.left_top() + Vec2::new(4.0_f32, 3.0_f32),
                    egui::Align2::LEFT_TOP,
                    format!("{x},{y}"),
                    FontId::monospace(9.0),
                    Color32::from_rgba_unmultiplied(64, 78, 92, 85),
                );
            }
        }
    }

    // 3. Soft wall & bench ambient occlusion shadows cast south/east onto floor
    for gy in -1..=h {
        for gx in -1..=w {
            if wall_mask.is_wall(gx, gy) {
                let r = proj.cell_rect(gx, gy);
                if gy + 1 >= 0 && gy + 1 < h && gx >= 0 && gx < w && !wall_mask.is_wall(gx, gy + 1)
                {
                    let s_shadow = Rect::from_min_max(
                        Pos2::new(r.left(), r.bottom()),
                        Pos2::new(r.right(), r.bottom() + cell * 0.24_f32),
                    );
                    painter.rect_filled(
                        s_shadow,
                        0.0,
                        Color32::from_rgba_unmultiplied(12, 18, 26, 72),
                    );
                }
                if gx + 1 >= 0 && gx + 1 < w && gy >= 0 && gy < h && !wall_mask.is_wall(gx + 1, gy)
                {
                    let e_shadow = Rect::from_min_max(
                        Pos2::new(r.right(), r.top() + cell * 0.12_f32),
                        Pos2::new(r.right() + cell * 0.16_f32, r.bottom()),
                    );
                    painter.rect_filled(
                        e_shadow,
                        0.0,
                        Color32::from_rgba_unmultiplied(12, 18, 26, 48),
                    );
                }
            }
        }
    }

    // Hovered tile highlight (`TargetSquare` crisp soft border)
    if let Some(hc) = hover_cell {
        let hr = proj.cell_rect(hc.x, hc.y).shrink(2.0_f32);
        painter.rect_filled(
            hr,
            Rounding::same(3.0),
            Color32::from_rgba_unmultiplied(255, 255, 255, 26),
        );
        painter.rect_stroke(
            hr,
            Rounding::same(3.0),
            Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(246, 206, 114, 150)),
        );
    }

    // 4. Connected 2.5D architectural walls (`Graphic_Linked` 4-bit cardinal NESW mask)
    for gy in -1..=h {
        for gx in -1..=w {
            if wall_mask.is_wall(gx, gy) {
                let link_n = wall_mask.is_wall(gx, gy - 1);
                let link_e = wall_mask.is_wall(gx + 1, gy);
                let link_s = wall_mask.is_wall(gx, gy + 1);
                let link_w = wall_mask.is_wall(gx - 1, gy);
                let is_interior = gx >= 0 && gx < w && gy >= 0 && gy < h;
                draw_linked_wall_tile(
                    painter,
                    proj.cell_rect(gx, gy),
                    link_n,
                    link_e,
                    link_s,
                    link_w,
                    is_interior,
                );
            }
        }
    }

    // Cleanroom airlock sliding door at south-west doorway (1, h)
    draw_airlock_door(painter, proj.cell_rect(1, h), now_secs);

    // 5. Operator InteractionCell cleanroom mat & ergonomic swivel stool for each station
    for st in &view.stations {
        draw_interaction_mat_and_stool(
            painter,
            proj.cell_rect(st.interaction_pos.x, st.interaction_pos.y),
            st.footprint_pos,
            st.interaction_pos,
        );
    }

    // 5b. Storage Rack Slots (`S8+`) and Reagent Supply Cabinet (`S9+`)
    for slot in &view.storage_slots {
        draw_storage_slot(painter, proj, view, slot);
    }
    if let Some(reagent) = &view.reagent {
        draw_reagent_cabinet(painter, proj, reagent);
    }

    // 5c. Subtle floor flow chevrons connecting Station A -> Station B in S10 pipelines
    if view.stations.len() >= 2 {
        let a_px = proj.world_to_screen(cell_center(view.stations[0].footprint_pos));
        let b_px = proj.world_to_screen(cell_center(view.stations[1].footprint_pos));
        let mid = a_px + (b_px - a_px) * 0.5_f32;
        painter.line_segment(
            [
                a_px + (b_px - a_px) * 0.25_f32,
                b_px - (b_px - a_px) * 0.25_f32,
            ],
            Stroke::new(2.0_f32, INFO_BLUE.gamma_multiply(0.32_f32)),
        );
        draw_path_chevron(
            painter,
            mid - (b_px - a_px).normalized() * 8.0_f32,
            mid + (b_px - a_px).normalized() * 8.0_f32,
            AUTO_CYAN.gamma_multiply(0.65_f32),
        );
    }

    // 6. Planned paths for moving workers (starting smoothly from tweened_pos)
    for w_view in &view.workers {
        if w_view.moving && !w_view.path_remaining.is_empty() {
            let color = palette_for(w_view.id).accent_glow;
            let start = visuals
                .pawn(w_view.id)
                .map_or_else(|| cell_center(w_view.pos), |p| p.tweened_pos);
            let mut prev_px = proj.world_to_screen(start);
            for step in &w_view.path_remaining {
                let next_px = proj.world_to_screen(cell_center(*step));
                painter.line_segment(
                    [prev_px, next_px],
                    Stroke::new(6.0_f32, color.gamma_multiply(0.22_f32)),
                );
                painter.line_segment([prev_px, next_px], Stroke::new(2.5_f32, color));
                draw_path_chevron(painter, prev_px, next_px, color);
                prev_px = next_px;
            }
            // Pulsing destination reticle at interaction center
            let pulse = ((now_secs * 4.5).sin() as f32 * 0.5_f32 + 0.5_f32) * 3.0_f32;
            painter.circle_stroke(
                prev_px,
                cell * 0.16_f32 + pulse,
                Stroke::new(1.8_f32, color.gamma_multiply(0.85_f32)),
            );
            painter.circle_filled(prev_px, 3.8_f32, color);
        }
    }

    // 7. 2.5D Diagnostic / Processing Stations (`view.stations`)
    for station in &view.stations {
        let station_cell_rect = proj.cell_rect(station.footprint_pos.x, station.footprint_pos.y);
        draw_diagnostic_station(
            painter,
            station_cell_rect,
            view,
            station,
            now_secs,
            subtick_alpha,
        );
    }

    // 8. Directional Layered Researchers (`PawnRenderer` + `GenMapUI::DrawPawnLabel`)
    for w_view in &view.workers {
        let pv = visuals.pawn(w_view.id);
        let tweened = pv.map_or_else(|| cell_center(w_view.pos), |p| p.tweened_pos);
        let facing = pv.map_or(Rot4::South, |p| p.facing);
        let walk_phase = pv.map_or(0.0_f32, |p| p.walk_phase);
        let work_phase = pv.map_or(0.0_f32, |p| p.work_phase);
        let is_waiting = view.wait_queue.iter().any(|r| r.worker_id == w_view.id);

        let screen_center = proj.world_to_screen(tweened);
        draw_researcher_pawn(
            painter,
            screen_center,
            cell,
            w_view,
            facing,
            walk_phase,
            work_phase,
            is_waiting,
            now_secs,
        );
    }

    // 9. Ambient & Event `Fleck` Motes
    draw_motes(painter, visuals, proj, now_secs);

    // 10. Animated 4-corner RimWorld `SelectionDrawer` brackets
    let sel_jump = visuals.selection_jump(now_secs);
    match selected {
        SelectedTarget::Station(sid) => {
            if let Some(st) = view
                .stations
                .iter()
                .find(|s| s.id == sid)
                .or(Some(&view.station))
            {
                let st_rect = proj.cell_rect(st.footprint_pos.x, st.footprint_pos.y);
                draw_selection_brackets(
                    painter,
                    st_rect.shrink(cell * 0.04_f32),
                    AMBER_BRIGHT,
                    sel_jump,
                    now_secs,
                );
            }
        }
        SelectedTarget::Worker(wid) => {
            if let Some(w_view) = view.workers.iter().find(|w| w.id == wid) {
                let tweened = visuals
                    .pawn(w_view.id)
                    .map_or_else(|| cell_center(w_view.pos), |p| p.tweened_pos);
                let center_px = proj.world_to_screen(tweened);
                let sel_rect = Rect::from_center_size(center_px, Vec2::splat(cell * 0.78_f32));
                draw_selection_brackets(painter, sel_rect, AMBER_BRIGHT, sel_jump, now_secs);
            }
        }
    }
}

fn draw_linked_wall_tile(
    painter: &egui::Painter,
    cell_rect: Rect,
    link_n: bool,
    link_e: bool,
    link_s: bool,
    link_w: bool,
    is_interior: bool,
) {
    // Full-cell connected structural core matching `Verse.Graphic_Linked` 1x1 cell connectivity
    let core_rect = cell_rect;
    painter.rect_filled(core_rect, 0.0, WALL_CORE);

    // Exposed south front elevation facade for 2.5D height depth
    if !link_s {
        let face_h = (cell_rect.height() * 0.24_f32).max(6.0_f32);
        let face_rect = Rect::from_min_max(
            Pos2::new(core_rect.left(), core_rect.bottom() - face_h),
            core_rect.right_bottom(),
        );
        painter.rect_filled(face_rect, 0.0, WALL_FACE);
        painter.line_segment(
            [
                Pos2::new(face_rect.left(), face_rect.top()),
                Pos2::new(face_rect.right(), face_rect.top()),
            ],
            Stroke::new(1.2_f32, WALL_OUTLINE),
        );
        // Subtle metallic baseboard highlight
        painter.line_segment(
            [
                Pos2::new(face_rect.left() + 2.0_f32, face_rect.bottom() - 2.0_f32),
                Pos2::new(face_rect.right() - 2.0_f32, face_rect.bottom() - 2.0_f32),
            ],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(150, 170, 190, 60)),
        );
    }

    // Chamfered top cap surface (inset proportionally on unlinked edges so corners join seamlessly)
    let cap_inset = (cell_rect.width() * 0.08_f32).clamp(1.0_f32, 3.5_f32);
    let south_reserve = if link_s {
        0.0_f32
    } else {
        (cell_rect.height() * 0.24_f32).max(6.0_f32)
    };
    let cap_rect = Rect::from_min_max(
        Pos2::new(
            if link_w {
                core_rect.left()
            } else {
                core_rect.left() + cap_inset
            },
            if link_n {
                core_rect.top()
            } else {
                core_rect.top() + cap_inset
            },
        ),
        Pos2::new(
            if link_e {
                core_rect.right()
            } else {
                core_rect.right() - cap_inset
            },
            (core_rect.bottom() - south_reserve).max(core_rect.top() + 6.0_f32),
        ),
    );
    let top_tint = if is_interior {
        Color32::from_rgb(116, 130, 146)
    } else {
        WALL_TOP
    };
    painter.rect_filled(cap_rect, 0.0, top_tint);

    // Top specular ridge on unlinked north edge
    if !link_n {
        painter.line_segment(
            [cap_rect.left_top(), cap_rect.right_top()],
            Stroke::new(1.4_f32, Color32::from_rgba_unmultiplied(210, 224, 238, 120)),
        );
    }

    // Clean crisp architectural outline only on unlinked edges (no seams between connected tiles!)
    let border_stroke = Stroke::new(1.6_f32, WALL_OUTLINE);
    if !link_n {
        painter.line_segment([core_rect.left_top(), core_rect.right_top()], border_stroke);
    }
    if !link_s {
        painter.line_segment(
            [core_rect.left_bottom(), core_rect.right_bottom()],
            border_stroke,
        );
    }
    if !link_w {
        painter.line_segment(
            [core_rect.left_top(), core_rect.left_bottom()],
            border_stroke,
        );
    }
    if !link_e {
        painter.line_segment(
            [core_rect.right_top(), core_rect.right_bottom()],
            border_stroke,
        );
    }
}

fn draw_airlock_door(painter: &egui::Painter, cell_rect: Rect, now_secs: f64) {
    let frame_rect = cell_rect.shrink2(Vec2::new(0.0_f32, cell_rect.height() * 0.08_f32));
    painter.rect_filled(
        frame_rect,
        Rounding::same(2.0),
        Color32::from_rgb(44, 54, 66),
    );
    painter.rect_stroke(
        frame_rect,
        Rounding::same(2.0),
        Stroke::new(1.6_f32, WALL_OUTLINE),
    );

    // Split cleanroom automatic sliding panels
    let gap = 1.5_f32;
    let mid_x = frame_rect.center().x;
    let left_leaf = Rect::from_min_max(
        frame_rect.left_top() + Vec2::new(3.0_f32, 3.0_f32),
        Pos2::new(mid_x - gap * 0.5_f32, frame_rect.bottom() - 3.0_f32),
    );
    let right_leaf = Rect::from_min_max(
        Pos2::new(mid_x + gap * 0.5_f32, frame_rect.top() + 3.0_f32),
        frame_rect.right_bottom() - Vec2::new(3.0_f32, 3.0_f32),
    );
    painter.rect_filled(
        left_leaf,
        Rounding::same(1.5),
        Color32::from_rgb(86, 102, 118),
    );
    painter.rect_filled(
        right_leaf,
        Rounding::same(1.5),
        Color32::from_rgb(86, 102, 118),
    );

    // Reinforced observation glass slits
    let glass = Color32::from_rgb(38, 128, 152);
    painter.rect_filled(left_leaf.shrink2(Vec2::new(4.0_f32, 7.0_f32)), 1.0, glass);
    painter.rect_filled(right_leaf.shrink2(Vec2::new(4.0_f32, 7.0_f32)), 1.0, glass);

    // Status LED pulse
    let blink = ((now_secs * 2.2).sin() as f32 * 0.5_f32 + 0.5_f32) * 0.5_f32 + 0.5_f32;
    painter.circle_filled(
        Pos2::new(frame_rect.right() - 5.0_f32, frame_rect.top() + 5.0_f32),
        2.3_f32,
        WORK_EMERALD.gamma_multiply(blink),
    );
}

fn draw_interaction_mat_and_stool(
    painter: &egui::Painter,
    cell_rect: Rect,
    footprint: GridPos,
    interaction: GridPos,
) {
    let dir = Rot4::from_delta(footprint.x - interaction.x, footprint.y - interaction.y)
        .unwrap_or(Rot4::North)
        .as_unit_vec();
    let mat = cell_rect.shrink(cell_rect.width() * 0.10_f32);

    // Anti-fatigue dark cleanroom floor mat
    painter.rect_filled(
        mat,
        Rounding::same(5.0),
        Color32::from_rgba_unmultiplied(32, 42, 54, 178),
    );
    painter.rect_stroke(
        mat,
        Rounding::same(5.0),
        Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 130)),
    );

    // Technical corner brackets on mat
    let corner_len = (mat.width() * 0.16_f32).max(5.0_f32);
    let c_stroke = Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(125, 211, 252, 160));
    painter.line_segment(
        [mat.left_top(), mat.left_top() + Vec2::new(corner_len, 0.0)],
        c_stroke,
    );
    painter.line_segment(
        [mat.left_top(), mat.left_top() + Vec2::new(0.0, corner_len)],
        c_stroke,
    );
    painter.line_segment(
        [
            mat.right_top(),
            mat.right_top() - Vec2::new(corner_len, 0.0),
        ],
        c_stroke,
    );
    painter.line_segment(
        [
            mat.right_top(),
            mat.right_top() + Vec2::new(0.0, corner_len),
        ],
        c_stroke,
    );
    painter.line_segment(
        [
            mat.left_bottom(),
            mat.left_bottom() + Vec2::new(corner_len, 0.0),
        ],
        c_stroke,
    );
    painter.line_segment(
        [
            mat.left_bottom(),
            mat.left_bottom() - Vec2::new(0.0, corner_len),
        ],
        c_stroke,
    );
    painter.line_segment(
        [
            mat.right_bottom(),
            mat.right_bottom() - Vec2::new(corner_len, 0.0),
        ],
        c_stroke,
    );
    painter.line_segment(
        [
            mat.right_bottom(),
            mat.right_bottom() - Vec2::new(0.0, corner_len),
        ],
        c_stroke,
    );

    // Subtle directional chevron pointing toward the station bench (`GenDraw::InteractionCellMaterial` analog)
    let tip = mat.center() + dir * (mat.height() * 0.34_f32);
    let perp = Vec2::new(-dir.y, dir.x);
    let arm = mat.width() * 0.12_f32;
    let chev_stroke = Stroke::new(1.8_f32, Color32::from_rgba_unmultiplied(96, 198, 248, 180));
    painter.line_segment([tip, tip - dir * arm + perp * arm], chev_stroke);
    painter.line_segment([tip, tip - dir * arm - perp * arm], chev_stroke);

    // Ergonomic tucked lab stool slightly offset behind worker position
    let stool_center = cell_rect.center() - dir * (cell_rect.width() * 0.22_f32);
    let stool_r = cell_rect.width() * 0.13_f32;
    painter.circle_filled(
        stool_center + Vec2::new(2.0_f32, 2.5_f32),
        stool_r,
        Color32::from_rgba_unmultiplied(10, 14, 20, 75),
    );
    painter.circle_filled(stool_center, stool_r, Color32::from_rgb(48, 60, 74));
    painter.circle_stroke(
        stool_center,
        stool_r,
        Stroke::new(1.2_f32, Color32::from_rgb(138, 154, 170)),
    );
    painter.circle_filled(
        stool_center - dir * (stool_r * 0.3_f32),
        stool_r * 0.45_f32,
        Color32::from_rgb(70, 86, 102),
    );
}

fn draw_path_chevron(painter: &egui::Painter, from: Pos2, to: Pos2, color: Color32) {
    let delta = to - from;
    let len = delta.length();
    if len < 14.0_f32 {
        return;
    }
    let dir = delta / len;
    let perp = Vec2::new(-dir.y, dir.x);
    let mid = from + delta * 0.55_f32;
    let wing = 4.5_f32;
    let stroke = Stroke::new(
        2.0_f32,
        Color32::from_rgb(248, 250, 252).gamma_multiply(0.85_f32),
    );
    painter.line_segment(
        [mid + dir * 2.5_f32, mid - dir * 3.0_f32 + perp * wing],
        stroke,
    );
    painter.line_segment(
        [mid + dir * 2.5_f32, mid - dir * 3.0_f32 - perp * wing],
        stroke,
    );
    let _ = color;
}

fn draw_storage_slot(
    painter: &egui::Painter,
    proj: &CameraProjection,
    view: &WorldView,
    slot: &StorageSlotView,
) {
    let cell_r = proj.cell_rect(slot.pos.x, slot.pos.y);
    let cell = cell_r.width();
    let rack = cell_r.shrink(cell * 0.12_f32);

    // Floor interaction target ring
    let inter_c = proj
        .cell_rect(slot.interaction_pos.x, slot.interaction_pos.y)
        .center();
    painter.circle_stroke(
        inter_c,
        cell * 0.14_f32,
        Stroke::new(1.1_f32, INFO_BLUE.gamma_multiply(0.38_f32)),
    );

    // Shadow & brushed steel rack chassis
    painter.rect_filled(
        rack.translate(Vec2::new(cell * 0.04_f32, cell * 0.06_f32)),
        Rounding::same(4.0),
        Color32::from_rgba_unmultiplied(8, 12, 18, 85),
    );
    painter.rect_filled(rack, Rounding::same(4.0), Color32::from_rgb(42, 52, 64));
    painter.rect_stroke(
        rack,
        Rounding::same(4.0),
        Stroke::new(1.4_f32, Color32::from_rgb(106, 126, 146)),
    );
    // Cryo bay recess
    let bay = rack.shrink(cell * 0.10_f32);
    painter.rect_filled(bay, Rounding::same(3.0), Color32::from_rgb(20, 29, 40));

    // Draw sample vial if physically in this slot right now
    if let Some(sample_id) = slot.occupant {
        let tube =
            Rect::from_center_size(bay.center(), Vec2::new(cell * 0.18_f32, cell * 0.34_f32));
        painter.rect_filled(tube, Rounding::same(3.0), Color32::from_rgb(56, 200, 232));
        painter.rect_filled(
            Rect::from_min_max(
                tube.left_top(),
                Pos2::new(tube.right(), tube.top() + cell * 0.08_f32),
            ),
            Rounding::same(2.0),
            AMBER_BRIGHT,
        );
        painter.rect_stroke(
            tube,
            Rounding::same(3.0),
            Stroke::new(1.0_f32, WALL_OUTLINE),
        );
        let lbl_pos = Pos2::new(rack.center().x, rack.top() - 8.5_f32);
        let lbl_bg = Rect::from_center_size(lbl_pos, Vec2::new(cell * 0.62_f32, 13.0_f32));
        painter.rect_filled(lbl_bg, Rounding::same(2.0), NAMEPLATE_BG);
        painter.text(
            lbl_pos,
            egui::Align2::CENTER_CENTER,
            format!("{sample_id}"),
            FontId::proportional(9.0),
            AMBER_BRIGHT,
        );
    } else {
        let lbl_pos = Pos2::new(rack.center().x, rack.top() - 8.5_f32);
        let lbl_bg = Rect::from_center_size(lbl_pos, Vec2::new(cell * 0.72_f32, 13.0_f32));
        painter.rect_filled(lbl_bg, Rounding::same(2.0), NAMEPLATE_BG);
        painter.text(
            lbl_pos,
            egui::Align2::CENTER_CENTER,
            format!("空 {}", slot.id),
            FontId::proportional(8.5),
            TEXT_PRIMARY,
        );
    }
    let _ = view;
}

fn draw_reagent_cabinet(
    painter: &egui::Painter,
    proj: &CameraProjection,
    reagent: &ReagentLedgerView,
) {
    let cell_r = proj.cell_rect(reagent.stock_pos.x, reagent.stock_pos.y);
    let cell = cell_r.width();
    let cab = cell_r.shrink(cell * 0.09_f32);
    let depleted = reagent.reservable == 0;

    // Interaction floor tag
    let inter_c = proj
        .cell_rect(reagent.interaction_pos.x, reagent.interaction_pos.y)
        .center();
    painter.circle_stroke(
        inter_c,
        cell * 0.15_f32,
        Stroke::new(1.2_f32, WORK_EMERALD.gamma_multiply(0.42_f32)),
    );

    // Shadow & medical reagent cabinet
    painter.rect_filled(
        cab.translate(Vec2::new(cell * 0.04_f32, cell * 0.06_f32)),
        Rounding::same(4.0),
        Color32::from_rgba_unmultiplied(8, 12, 18, 90),
    );
    painter.rect_filled(cab, Rounding::same(4.0), Color32::from_rgb(32, 48, 56));
    painter.rect_stroke(
        cab,
        Rounding::same(4.0),
        Stroke::new(1.6_f32, if depleted { DANGER_RED } else { WORK_EMERALD }),
    );

    let shelf = cab.shrink(cell * 0.10_f32);
    painter.rect_filled(shelf, Rounding::same(2.5), Color32::from_rgb(15, 25, 32));

    // Individual reagent bottles visible in stock (up to 6 drawn slots)
    let shown = reagent.in_stock.min(6) as usize;
    for i in 0..shown {
        let col_idx = (i % 3) as f32;
        let row_idx = (i / 3) as f32;
        let bx = shelf.left() + shelf.width() * (0.24_f32 + col_idx * 0.26_f32);
        let by = shelf.top() + shelf.height() * (0.34_f32 + row_idx * 0.36_f32);
        let bottle = Rect::from_center_size(
            Pos2::new(bx, by),
            Vec2::new(cell * 0.11_f32, cell * 0.18_f32),
        );
        let reserved = (i as u32) < reagent.reserved_in_stock;
        painter.rect_filled(
            bottle,
            Rounding::same(2.0),
            if reserved { WARN_YELLOW } else { WORK_EMERALD },
        );
        painter.rect_stroke(
            bottle,
            Rounding::same(2.0),
            Stroke::new(0.8_f32, WALL_OUTLINE),
        );
    }
    if reagent.in_stock == 0 {
        painter.text(
            shelf.center(),
            egui::Align2::CENTER_CENTER,
            "缺料",
            FontId::proportional(9.5),
            DANGER_RED,
        );
    }

    let badge_rect = Rect::from_center_size(
        Pos2::new(cab.center().x, cab.top() - 8.5_f32),
        Vec2::new(cell * 0.94_f32, 13.0_f32),
    );
    painter.rect_filled(badge_rect, Rounding::same(2.0), NAMEPLATE_BG);
    painter.text(
        badge_rect.center(),
        egui::Align2::CENTER_CENTER,
        format!("试剂 {}/{}", reagent.in_stock, reagent.total_received),
        FontId::proportional(8.8),
        if depleted { DANGER_RED } else { OK_GREEN },
    );
}

fn draw_diagnostic_station(
    painter: &egui::Painter,
    cell_rect: Rect,
    view: &WorldView,
    station: &StationView,
    now_secs: f64,
    subtick_alpha: f32,
) {
    let cell = cell_rect.width();
    let bench = cell_rect.shrink(cell * 0.06_f32);
    let auto = station.autonomous.as_ref();
    let occ = station.occupied_by;
    let human_active_worker = occ.and_then(|o| {
        view.workers
            .iter()
            .find(|w| w.id == o.worker_id && w.busy && !w.moving)
    });
    let reserved_en_route = occ.is_some() && human_active_worker.is_none();
    let has_output = station.output_sample.is_some();
    let output_blocked = view.task_blocks.iter().any(|b| {
        matches!(
            b.reason,
            TaskBlockReason::StationOutputBlocked { station_id, .. } if station_id == station.id
        )
    });
    let inside_sample = view.samples.iter().find(|s| {
        matches!(
            s.location,
            SampleLocation::InsideStation { station_id } if station_id == station.id
        )
    });

    // Soft cast shadow onto floor
    painter.rect_filled(
        bench.translate(Vec2::new(cell * 0.05_f32, cell * 0.08_f32)),
        Rounding::same(6.0),
        Color32::from_rgba_unmultiplied(8, 12, 18, 95),
    );

    // 2.5D steel bench base & front apron (Station B shifts slightly toward amber/violet spectrometer finish)
    let is_station_b = station.id.0 >= 2;
    let (accent, chassis_fill) = if output_blocked {
        (DANGER_RED, Color32::from_rgb(66, 38, 42))
    } else if has_output {
        (WARN_YELLOW, Color32::from_rgb(60, 56, 40))
    } else if auto.is_some() {
        (AUTO_CYAN, Color32::from_rgb(36, 56, 78))
    } else if human_active_worker.is_some() {
        (WORK_EMERALD, Color32::from_rgb(42, 62, 74))
    } else if reserved_en_route {
        (WARN_YELLOW, Color32::from_rgb(56, 64, 74))
    } else if is_station_b {
        (
            Color32::from_rgb(168, 152, 224),
            Color32::from_rgb(54, 52, 76),
        )
    } else {
        (
            Color32::from_rgb(138, 154, 170),
            Color32::from_rgb(52, 63, 76),
        )
    };

    painter.rect_filled(bench, Rounding::same(5.0), Color32::from_rgb(34, 42, 52));
    let deck = Rect::from_min_max(
        bench.left_top(),
        Pos2::new(bench.right(), bench.bottom() - cell * 0.13_f32),
    );
    painter.rect_filled(deck, Rounding::same(4.0), chassis_fill);
    painter.rect_stroke(
        bench,
        Rounding::same(5.0),
        Stroke::new(1.8_f32, WALL_OUTLINE),
    );
    painter.rect_stroke(
        deck.shrink(1.0_f32),
        Rounding::same(3.0),
        Stroke::new(1.0_f32, accent.gamma_multiply(0.65_f32)),
    );

    // Front cabinet vent louvers
    let vent_y = deck.bottom() + cell * 0.05_f32;
    for i in 0..4 {
        let vx = bench.left() + cell * 0.14_f32 + i as f32 * (cell * 0.16_f32);
        painter.line_segment(
            [
                Pos2::new(vx, vent_y),
                Pos2::new(vx + cell * 0.09_f32, vent_y),
            ],
            Stroke::new(1.4_f32, Color32::from_rgb(20, 26, 34)),
        );
    }

    // Left Bay: 3-Vial Optical Sample Carousel
    let carousel_center = Pos2::new(deck.left() + deck.width() * 0.25_f32, deck.center().y);
    let carousel_r = (deck.width() * 0.18_f32).max(8.0_f32);
    painter.circle_filled(carousel_center, carousel_r, Color32::from_rgb(22, 30, 40));
    painter.circle_stroke(
        carousel_center,
        carousel_r,
        Stroke::new(1.2_f32, Color32::from_rgb(92, 110, 128)),
    );
    let rot_offset = if auto.is_some() {
        (now_secs * 2.2) as f32
    } else if human_active_worker.is_some() {
        (now_secs * 1.1) as f32
    } else {
        0.0_f32
    };
    let vial_colors = [AUTO_CYAN, WORK_EMERALD, AMBER_BRIGHT];
    for (idx, vc) in vial_colors.iter().enumerate() {
        let ang = rot_offset + idx as f32 * (std::f32::consts::TAU / 3.0_f32);
        let vp = carousel_center + Vec2::new(ang.cos(), ang.sin()) * (carousel_r * 0.48_f32);
        painter.circle_filled(vp, (carousel_r * 0.24_f32).max(2.2_f32), *vc);
    }
    if auto.is_some() || human_active_worker.is_some() {
        let arm_ang = -rot_offset * 1.6_f32;
        painter.line_segment(
            [
                carousel_center,
                carousel_center + Vec2::new(arm_ang.cos(), arm_ang.sin()) * (carousel_r * 0.85_f32),
            ],
            Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(240, 253, 255, 190)),
        );
    }

    // Right Bay: Telemetry Oscilloscope CRT Screen
    let screen = Rect::from_min_max(
        Pos2::new(
            deck.left() + deck.width() * 0.47_f32,
            deck.top() + cell * 0.09_f32,
        ),
        Pos2::new(
            deck.right() - cell * 0.08_f32,
            deck.bottom() - cell * 0.10_f32,
        ),
    );
    painter.rect_filled(screen, Rounding::same(3.0), Color32::from_rgb(10, 20, 30));
    painter.rect_stroke(
        screen,
        Rounding::same(3.0),
        Stroke::new(1.0_f32, accent.gamma_multiply(0.8_f32)),
    );

    // Subtle CRT grid lines
    painter.line_segment(
        [
            Pos2::new(screen.left() + 2.0_f32, screen.center().y),
            Pos2::new(screen.right() - 2.0_f32, screen.center().y),
        ],
        Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 36)),
    );

    // Animated oscilloscope waveform
    let steps = 14usize;
    let mut wave_pts = Vec::with_capacity(steps);
    let inner_s = screen.shrink(3.0_f32);
    for i in 0..steps {
        let u = i as f32 / (steps - 1) as f32;
        let x = inner_s.left() + u * inner_s.width();
        let amp = if auto.is_some() {
            inner_s.height() * 0.34_f32
        } else if human_active_worker.is_some() {
            inner_s.height() * 0.25_f32
        } else {
            inner_s.height() * 0.08_f32
        };
        let speed = if auto.is_some() { 7.5 } else { 4.2 };
        let y_off = (u * 11.0_f32 - (now_secs * speed) as f32).sin() * amp;
        wave_pts.push(Pos2::new(x, inner_s.center().y + y_off));
    }
    let trace_col = if auto.is_some() {
        AUTO_CYAN
    } else if human_active_worker.is_some() {
        WORK_EMERALD
    } else {
        Color32::from_rgba_unmultiplied(94, 130, 152, 160)
    };
    for pair in wave_pts.windows(2) {
        painter.line_segment([pair[0], pair[1]], Stroke::new(1.5_f32, trace_col));
    }
    if auto.is_some() {
        // Scanning laser cursor on CRT screen
        let sweep_u = ((now_secs * 0.85) as f32).fract();
        let sweep_x = inner_s.left() + sweep_u * inner_s.width();
        painter.line_segment(
            [
                Pos2::new(sweep_x, inner_s.top()),
                Pos2::new(sweep_x, inner_s.bottom()),
            ],
            Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(186, 230, 253, 180)),
        );
    }

    // Status beacon LED top-right of deck
    let beacon_pulse = if auto.is_some() || human_active_worker.is_some() {
        ((now_secs * 5.0).sin() as f32 * 0.25_f32 + 0.75_f32).clamp(0.4_f32, 1.0_f32)
    } else {
        0.7_f32
    };
    let beacon_pos = Pos2::new(deck.right() - 6.0_f32, deck.top() + 5.0_f32);
    painter.circle_filled(
        beacon_pos,
        4.5_f32,
        accent.gamma_multiply(0.28_f32 * beacon_pulse),
    );
    painter.circle_filled(beacon_pos, 2.3_f32, accent.gamma_multiply(beacon_pulse));

    // Nameplate pill cleanly positioned just above the bench (`GenMapUI::DrawThingLabel`)
    let label_center = Pos2::new(bench.center().x, bench.top() - 12.0_f32);
    let label_bg = Rect::from_center_size(label_center, Vec2::new(cell * 1.18_f32, 14.0_f32));
    painter.rect_filled(label_bg, Rounding::same(2.0), NAMEPLATE_BG);
    painter.rect_stroke(
        label_bg,
        Rounding::same(2.0),
        Stroke::new(0.8_f32, SLATE_BORDER),
    );
    painter.text(
        label_center,
        egui::Align2::CENTER_CENTER,
        &station.name,
        FontId::proportional(9.5),
        TEXT_PRIMARY,
    );

    // Physical sample inside chamber / awaiting output tray indicator (`S8+` / `S10`)
    if inside_sample.is_some() {
        let dot = Pos2::new(
            bench.left() + cell * 0.16_f32,
            bench.top() + cell * 0.16_f32,
        );
        painter.circle_filled(dot, cell * 0.07_f32, AUTO_CYAN);
        painter.circle_stroke(dot, cell * 0.07_f32, Stroke::new(1.0_f32, TEXT_PRIMARY));
    }
    if let Some(out_id) = station.output_sample {
        let tray = Rect::from_center_size(
            Pos2::new(
                bench.right() - cell * 0.14_f32,
                bench.bottom() - cell * 0.24_f32,
            ),
            Vec2::new(cell * 0.20_f32, cell * 0.28_f32),
        );
        painter.rect_filled(
            tray,
            Rounding::same(3.0),
            if output_blocked {
                DANGER_RED
            } else {
                WARN_YELLOW
            },
        );
        painter.rect_stroke(
            tray,
            Rounding::same(3.0),
            Stroke::new(1.1_f32, WALL_OUTLINE),
        );
        if auto.is_none() && human_active_worker.is_none() {
            let tag = Rect::from_center_size(
                Pos2::new(bench.center().x, bench.bottom() + 9.0_f32),
                Vec2::new(bench.width() * 0.96_f32, 14.0_f32),
            );
            painter.rect_filled(
                tag,
                Rounding::same(2.0),
                if output_blocked {
                    Color32::from_rgb(76, 24, 28)
                } else {
                    Color32::from_rgb(56, 38, 12)
                },
            );
            painter.rect_stroke(
                tag,
                Rounding::same(2.0),
                Stroke::new(
                    1.0_f32,
                    if output_blocked {
                        DANGER_RED
                    } else {
                        WARN_YELLOW
                    },
                ),
            );
            painter.text(
                tag.center(),
                egui::Align2::CENTER_CENTER,
                if output_blocked {
                    format!("阻塞 {out_id}")
                } else {
                    format!("待取 {out_id}")
                },
                FontId::proportional(9.2),
                AMBER_BRIGHT,
            );
        }
    }

    // Floating RimWorld `GenDraw::DrawFillableBar` + live status pill along bottom apron
    if let Some(auto_proc) = auto {
        let total = auto_proc.total_auto_ticks.max(1) as f32;
        let alpha_add = if view.paused || view.now_tick <= auto_proc.auto_start_tick {
            0.0_f32
        } else {
            subtick_alpha
        };
        let ratio = ((auto_proc.ticks_spent as f32 + alpha_add) / total).clamp(0.0_f32, 1.0_f32);
        draw_world_fillable_bar(
            painter,
            Rect::from_center_size(
                Pos2::new(bench.center().x, bench.bottom() + 9.0_f32),
                Vec2::new(bench.width() * 0.96_f32, 14.0_f32),
            ),
            ratio,
            AUTO_CYAN,
            &format!(
                "自动 {}/{}",
                auto_proc.ticks_spent, auto_proc.total_auto_ticks
            ),
        );
    } else if let Some(w) = human_active_worker
        && w.total_duration > 0
    {
        let total = w.total_duration as f32;
        let alpha_add = if view.paused { 0.0_f32 } else { subtick_alpha };
        let ratio = ((w.ticks_spent as f32 + alpha_add) / total).clamp(0.0_f32, 1.0_f32);
        draw_world_fillable_bar(
            painter,
            Rect::from_center_size(
                Pos2::new(bench.center().x, bench.bottom() + 9.0_f32),
                Vec2::new(bench.width() * 0.96_f32, 14.0_f32),
            ),
            ratio,
            WORK_EMERALD,
            &format!("人工 {}/{}", w.ticks_spent, w.total_duration),
        );
    } else if reserved_en_route && let Some(occ_rec) = occ {
        let badge_rect = Rect::from_center_size(
            Pos2::new(bench.center().x, bench.bottom() + 9.0_f32),
            Vec2::new(bench.width() * 0.92_f32, 14.0_f32),
        );
        painter.rect_filled(
            badge_rect,
            Rounding::same(2.0),
            Color32::from_rgb(56, 38, 12),
        );
        painter.rect_stroke(
            badge_rect,
            Rounding::same(2.0),
            Stroke::new(1.0_f32, WARN_YELLOW),
        );
        painter.text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("已预约 · {}", occ_rec.worker_id),
            FontId::proportional(9.5),
            AMBER_BRIGHT,
        );
    }
}

fn draw_world_fillable_bar(
    painter: &egui::Painter,
    rect: Rect,
    ratio: f32,
    fill_col: Color32,
    text: &str,
) {
    painter.rect_filled(rect, Rounding::same(2.0), NAMEPLATE_BG);
    let inner = rect.shrink(1.5_f32);
    painter.rect_filled(inner, Rounding::same(1.0), SLATE_INPUT);
    if ratio > 0.01_f32 {
        let fg = Rect::from_min_size(
            inner.min,
            Vec2::new((inner.width() * ratio).max(3.0_f32), inner.height()),
        );
        painter.rect_filled(fg, Rounding::same(1.0), fill_col.gamma_multiply(0.85_f32));
    }
    painter.rect_stroke(
        rect,
        Rounding::same(2.0),
        Stroke::new(1.0_f32, SLATE_BORDER),
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        FontId::proportional(9.5),
        Color32::WHITE,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_researcher_pawn(
    painter: &egui::Painter,
    center: Pos2,
    cell: f32,
    worker: &WorkerView,
    facing: Rot4,
    walk_phase: f32,
    work_phase: f32,
    is_waiting: bool,
    now_secs: f64,
) {
    let pal = palette_for(worker.id);
    let bob = if worker.moving {
        walk_phase.sin().abs() * (cell * 0.035_f32)
    } else if worker.busy {
        (work_phase.sin() * 0.5_f32 + 0.5_f32) * (cell * 0.015_f32)
    } else {
        // Subtle calm idle breathing
        ((now_secs * 2.0 + worker.id.0 as f64).sin() as f32 * 0.5_f32 + 0.5_f32) * (cell * 0.01_f32)
    };
    let pos = Pos2::new(center.x, center.y - bob);
    let scale = (cell / 72.0_f32).clamp(0.55_f32, 2.0_f32);
    let outline = Color32::from_rgb(24, 31, 40);

    // 1. Soft elliptical ground shadow (`PawnRenderer::DrawShadowInternal`)
    let shadow_w = cell * (0.28_f32 - (bob / cell) * 0.3_f32);
    let shadow_h = cell * 0.13_f32;
    painter.rect_filled(
        Rect::from_center_size(
            Pos2::new(center.x, center.y + cell * 0.25_f32),
            Vec2::new(shadow_w * 2.0_f32, shadow_h * 2.0_f32),
        ),
        Rounding::same(shadow_h),
        Color32::from_rgba_unmultiplied(10, 14, 22, 92),
    );

    // 2. Boots / legs stride cue when walking
    let stride = if worker.moving {
        walk_phase.sin() * 4.5_f32 * scale
    } else {
        0.0_f32
    };
    let boot_col = Color32::from_rgb(36, 44, 54);
    painter.circle_filled(
        Pos2::new(pos.x - 5.5_f32 * scale, pos.y + 15.0_f32 * scale + stride),
        3.8_f32 * scale,
        boot_col,
    );
    painter.circle_filled(
        Pos2::new(pos.x + 5.5_f32 * scale, pos.y + 15.0_f32 * scale - stride),
        3.8_f32 * scale,
        boot_col,
    );

    let side_view = matches!(facing, Rot4::East | Rot4::West);

    // 2.5. Subtle lab-coat sleeves/arms at sides when idle or walking
    if !worker.busy || worker.moving {
        let arm_swing = if worker.moving {
            walk_phase.sin() * 3.0_f32 * scale
        } else {
            0.0_f32
        };
        let arm_col = pal.coat;
        let arm_x = if side_view { 9.5_f32 } else { 14.5_f32 };
        painter.circle_filled(
            Pos2::new(pos.x - arm_x * scale, pos.y + 6.5_f32 * scale - arm_swing),
            3.6_f32 * scale,
            arm_col,
        );
        painter.circle_stroke(
            Pos2::new(pos.x - arm_x * scale, pos.y + 6.5_f32 * scale - arm_swing),
            3.6_f32 * scale,
            Stroke::new(1.2_f32, outline),
        );
        painter.circle_filled(
            Pos2::new(pos.x + arm_x * scale, pos.y + 6.5_f32 * scale + arm_swing),
            3.6_f32 * scale,
            arm_col,
        );
        painter.circle_stroke(
            Pos2::new(pos.x + arm_x * scale, pos.y + 6.5_f32 * scale + arm_swing),
            3.6_f32 * scale,
            Stroke::new(1.2_f32, outline),
        );
    }

    // 3. Torso / White Cleanroom Lab Coat
    let body_w = if side_view { 21.0_f32 } else { 27.0_f32 } * scale;
    let body_h = 22.0_f32 * scale;
    let body_rect = Rect::from_center_size(
        Pos2::new(pos.x, pos.y + 5.5_f32 * scale),
        Vec2::new(body_w, body_h),
    );
    let rounding = Rounding::same(9.0_f32 * scale);
    painter.rect_filled(body_rect, rounding, pal.coat);
    painter.rect_stroke(body_rect, rounding, Stroke::new(1.6_f32, outline));

    // Shoulder / collar trim distinguishing W1 teal vs W2 coral
    let collar_rect = Rect::from_min_max(
        Pos2::new(
            body_rect.left() + 2.0_f32 * scale,
            body_rect.top() + 1.0_f32 * scale,
        ),
        Pos2::new(
            body_rect.right() - 2.0_f32 * scale,
            body_rect.top() + 7.5_f32 * scale,
        ),
    );
    painter.rect_filled(collar_rect, Rounding::same(4.0_f32 * scale), pal.trim);

    match facing {
        Rot4::South => {
            // Front coat opening line & chest pocket badge
            painter.line_segment(
                [
                    Pos2::new(body_rect.center().x, collar_rect.bottom()),
                    Pos2::new(body_rect.center().x, body_rect.bottom() - 2.0_f32 * scale),
                ],
                Stroke::new(1.1_f32, Color32::from_rgb(160, 174, 188)),
            );
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(
                        body_rect.left() + 5.0_f32 * scale,
                        body_rect.top() + 9.5_f32 * scale,
                    ),
                    Vec2::new(5.5_f32 * scale, 3.5_f32 * scale),
                ),
                1.0,
                pal.trim,
            );
        }
        Rot4::North => {
            // Back seam + subtle hood/shoulder fold when facing bench
            painter.line_segment(
                [
                    Pos2::new(body_rect.center().x, collar_rect.bottom()),
                    Pos2::new(body_rect.center().x, body_rect.bottom() - 3.0_f32 * scale),
                ],
                Stroke::new(1.0_f32, Color32::from_rgb(186, 198, 210)),
            );
        }
        Rot4::East | Rot4::West => {
            let edge_x = if facing == Rot4::East {
                body_rect.right() - 4.0_f32 * scale
            } else {
                body_rect.left() + 4.0_f32 * scale
            };
            painter.line_segment(
                [
                    Pos2::new(edge_x, collar_rect.bottom()),
                    Pos2::new(edge_x, body_rect.bottom() - 3.0_f32 * scale),
                ],
                Stroke::new(1.2_f32, pal.trim),
            );
        }
    }

    // 4. Active work probe & physically carried Sample / Reagent vials (`S8–S10`)
    if worker.busy && !worker.moving {
        let reach = facing.as_unit_vec() * (13.0_f32 * scale);
        let sway = Vec2::new(-facing.as_unit_vec().y, facing.as_unit_vec().x)
            * (work_phase.sin() * 2.8_f32 * scale);
        let hand_pos = Pos2::new(pos.x, pos.y + 3.0_f32 * scale) + reach + sway;
        painter.circle_filled(hand_pos, 3.2_f32 * scale, pal.skin);
        painter.circle_stroke(hand_pos, 3.2_f32 * scale, Stroke::new(1.0_f32, outline));
        let probe = hand_pos + facing.as_unit_vec() * (3.5_f32 * scale);
        painter.circle_filled(probe, 2.2_f32 * scale, WORK_EMERALD);
    }
    if worker.carried_sample.is_some() {
        let carry_r = Rect::from_center_size(
            Pos2::new(pos.x + 12.0_f32 * scale, pos.y + 4.0_f32 * scale),
            Vec2::new(5.5_f32 * scale, 11.0_f32 * scale),
        );
        painter.rect_filled(carry_r, Rounding::same(2.0_f32), AUTO_CYAN);
        painter.rect_filled(
            Rect::from_min_max(
                carry_r.left_top(),
                Pos2::new(carry_r.right(), carry_r.top() + 3.0_f32 * scale),
            ),
            Rounding::same(1.5_f32),
            AMBER_BRIGHT,
        );
        painter.rect_stroke(
            carry_r,
            Rounding::same(2.0_f32),
            Stroke::new(1.1_f32, outline),
        );
    }
    if worker.carried_reagent > 0 {
        let r_r = Rect::from_center_size(
            Pos2::new(pos.x - 12.0_f32 * scale, pos.y + 4.5_f32 * scale),
            Vec2::new(6.0_f32 * scale, 9.0_f32 * scale),
        );
        painter.rect_filled(r_r, Rounding::same(2.0_f32), WORK_EMERALD);
        painter.rect_stroke(r_r, Rounding::same(2.0_f32), Stroke::new(1.1_f32, outline));
    }

    // 5. Head & Directional Hair/Face (`PawnRenderer` layered head)
    let head_center = Pos2::new(pos.x, pos.y - 9.0_f32 * scale);
    let head_r = 10.2_f32 * scale;
    painter.circle_filled(head_center, head_r, pal.skin);
    painter.circle_stroke(head_center, head_r, Stroke::new(1.6_f32, outline));

    match facing {
        Rot4::South => {
            // Top hair cap framing forehead
            let hair_cap = Rect::from_min_max(
                Pos2::new(
                    head_center.x - head_r * 0.96_f32,
                    head_center.y - head_r * 1.06_f32,
                ),
                Pos2::new(
                    head_center.x + head_r * 0.96_f32,
                    head_center.y - head_r * 0.10_f32,
                ),
            );
            painter.rect_filled(hair_cap, Rounding::same(6.0_f32 * scale), pal.hair);
            // Eyes
            let eye_col = Color32::from_rgb(24, 30, 38);
            painter.circle_filled(
                Pos2::new(
                    head_center.x - 3.3_f32 * scale,
                    head_center.y + 1.8_f32 * scale,
                ),
                1.4_f32 * scale,
                eye_col,
            );
            painter.circle_filled(
                Pos2::new(
                    head_center.x + 3.3_f32 * scale,
                    head_center.y + 1.8_f32 * scale,
                ),
                1.4_f32 * scale,
                eye_col,
            );
            if worker.id.0 == 1 {
                // Cleanroom lab glasses on W1
                let gl_stroke = Stroke::new(1.0_f32, Color32::from_rgb(64, 82, 102));
                painter.rect_stroke(
                    Rect::from_center_size(
                        Pos2::new(
                            head_center.x - 3.4_f32 * scale,
                            head_center.y + 1.8_f32 * scale,
                        ),
                        Vec2::new(4.6_f32 * scale, 3.4_f32 * scale),
                    ),
                    1.0,
                    gl_stroke,
                );
                painter.rect_stroke(
                    Rect::from_center_size(
                        Pos2::new(
                            head_center.x + 3.4_f32 * scale,
                            head_center.y + 1.8_f32 * scale,
                        ),
                        Vec2::new(4.6_f32 * scale, 3.4_f32 * scale),
                    ),
                    1.0,
                    gl_stroke,
                );
            }
        }
        Rot4::North => {
            // Facing north toward workstation: full hair crown fills back of head!
            painter.circle_filled(head_center, head_r * 0.96_f32, pal.hair);
            painter.circle_stroke(head_center, head_r, Stroke::new(1.6_f32, outline));
        }
        Rot4::East | Rot4::West => {
            let dir_sign = if facing == Rot4::East {
                1.0_f32
            } else {
                -1.0_f32
            };
            // Back/top hair volume opposite facing direction
            painter.circle_filled(
                Pos2::new(
                    head_center.x - dir_sign * 2.2_f32 * scale,
                    head_center.y - 1.5_f32 * scale,
                ),
                head_r * 0.84_f32,
                pal.hair,
            );
            painter.circle_filled(
                Pos2::new(
                    head_center.x + dir_sign * 3.0_f32 * scale,
                    head_center.y + 1.8_f32 * scale,
                ),
                head_r * 0.56_f32,
                pal.skin,
            );
            let eye_pos = Pos2::new(
                head_center.x + dir_sign * 4.4_f32 * scale,
                head_center.y + 1.4_f32 * scale,
            );
            painter.circle_filled(eye_pos, 1.4_f32 * scale, Color32::from_rgb(24, 30, 38));
            if worker.id.0 == 1 {
                painter.rect_stroke(
                    Rect::from_center_size(eye_pos, Vec2::new(4.2_f32 * scale, 3.2_f32 * scale)),
                    1.0,
                    Stroke::new(1.0_f32, Color32::from_rgb(64, 82, 102)),
                );
            }
            painter.circle_stroke(head_center, head_r, Stroke::new(1.5_f32, outline));
        }
    }

    // 6. Waiting queue badge if waiting in FIFO (`OverlayDrawer::QuestionMark` analog)
    if is_waiting {
        let pulse = ((now_secs * 4.0).sin() as f32 * 0.5_f32 + 0.5_f32) * 2.2_f32;
        let badge_pos = Pos2::new(pos.x + 15.5_f32 * scale, pos.y - 10.5_f32 * scale - pulse);
        painter.circle_filled(badge_pos, 7.0_f32 * scale, WARN_YELLOW_BG_SOLID);
        painter.circle_stroke(
            badge_pos,
            7.0_f32 * scale,
            Stroke::new(1.2_f32, WARN_YELLOW),
        );
        painter.text(
            badge_pos,
            egui::Align2::CENTER_CENTER,
            "等",
            FontId::proportional(8.5_f32 * scale),
            AMBER_BRIGHT,
        );
    }

    // 7. RimWorld `GenMapUI::DrawPawnLabel` translucent nameplate below pawn
    let status_bar_col = if worker.moving {
        pal.accent_glow
    } else if worker.busy {
        WORK_EMERALD
    } else if is_waiting {
        WARN_YELLOW
    } else {
        Color32::from_rgb(132, 148, 166)
    };
    let label = format!("{} {}", worker.id, worker.name);
    let label_pos = Pos2::new(center.x, center.y + cell * 0.38_f32);
    let label_rect = Rect::from_center_size(
        label_pos,
        Vec2::new((cell * 1.02_f32).max(58.0_f32), 15.0_f32),
    );
    painter.rect_filled(label_rect, Rounding::same(2.0), NAMEPLATE_BG);
    painter.line_segment(
        [
            Pos2::new(label_rect.left() + 2.0_f32, label_rect.bottom() - 1.5_f32),
            Pos2::new(label_rect.right() - 2.0_f32, label_rect.bottom() - 1.5_f32),
        ],
        Stroke::new(1.8_f32, status_bar_col),
    );
    painter.text(
        Pos2::new(label_rect.center().x, label_rect.center().y - 1.0_f32),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(9.5),
        TEXT_PRIMARY,
    );
}

const WARN_YELLOW_BG_SOLID: Color32 = Color32::from_rgb(56, 38, 12);

fn draw_motes(
    painter: &egui::Painter,
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    now_secs: f64,
) {
    let cell = proj.cell_px;
    for m in &visuals.motes {
        let age = (now_secs - m.born_secs).max(0.0);
        let t = (age / m.ttl_secs).clamp(0.0, 1.0) as f32;
        let alpha = (1.0_f32 - t).clamp(0.0_f32, 1.0_f32);
        let p = proj.world_to_screen(m.pos);
        match &m.kind {
            MoteKind::WorkSpark => {
                painter.circle_filled(
                    p,
                    2.5_f32 * alpha + 1.0_f32,
                    WORK_EMERALD.gamma_multiply(alpha),
                );
            }
            MoteKind::AutoTelemetry => {
                let r = 3.2_f32 * (0.6_f32 + 0.4_f32 * alpha);
                painter.circle_filled(p, r + 2.5_f32, AUTO_CYAN.gamma_multiply(alpha * 0.25_f32));
                painter.circle_filled(p, r, AUTO_CYAN.gamma_multiply(alpha * 0.9_f32));
            }
            MoteKind::AutoTakeoverRing => {
                let r = cell * (0.28_f32 + 0.55_f32 * t);
                painter.circle_stroke(p, r, Stroke::new(2.2_f32, AUTO_CYAN.gamma_multiply(alpha)));
            }
            MoteKind::TaskCancelRipple => {
                let r = cell * (0.25_f32 + 0.50_f32 * t);
                painter.circle_stroke(p, r, Stroke::new(2.2_f32, DANGER_RED.gamma_multiply(alpha)));
            }
            MoteKind::TaskCompleteBadge { text } => {
                let pill = Rect::from_center_size(p, Vec2::new(56.0_f32, 16.0_f32));
                painter.rect_filled(
                    pill,
                    Rounding::same(3.0),
                    Color32::from_rgba_unmultiplied(16, 48, 32, (220.0_f32 * alpha) as u8),
                );
                painter.rect_stroke(
                    pill,
                    Rounding::same(3.0),
                    Stroke::new(1.0_f32, OK_GREEN.gamma_multiply(alpha)),
                );
                painter.text(
                    pill.center(),
                    egui::Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(10.0),
                    OK_GREEN.gamma_multiply(alpha),
                );
            }
        }
    }
}

/// RimWorld `SelectionDrawer` 4-corner L-brackets with click jump (`SelJumpDuration`) & pulse.
pub fn draw_selection_brackets(
    painter: &egui::Painter,
    rect: Rect,
    color: Color32,
    jump_factor: f32,
    now_secs: f64,
) {
    let pulse = ((now_secs * 4.2).sin() as f32) * 1.5_f32;
    let expand = jump_factor * 9.0_f32 + pulse;
    let r = rect.expand(expand);
    let arm = (r.width().min(r.height()) * 0.24_f32).clamp(6.0_f32, 15.0_f32);

    // Subtle dark drop line for readability against bright sterile tiles
    let shadow = Stroke::new(3.6_f32, Color32::from_rgba_unmultiplied(8, 12, 18, 155));
    let stroke = Stroke::new(2.2_f32, color);

    let corners = [
        (r.left_top(), Vec2::new(arm, 0.0), Vec2::new(0.0, arm)),
        (r.right_top(), Vec2::new(-arm, 0.0), Vec2::new(0.0, arm)),
        (r.left_bottom(), Vec2::new(arm, 0.0), Vec2::new(0.0, -arm)),
        (r.right_bottom(), Vec2::new(-arm, 0.0), Vec2::new(0.0, -arm)),
    ];
    for (c, dx, dy) in corners {
        painter.line_segment([c, c + dx], shadow);
        painter.line_segment([c, c + dy], shadow);
        painter.line_segment([c, c + dx], stroke);
        painter.line_segment([c, c + dy], stroke);
    }
}

/// Renders a stylized researcher portrait bust inside `ColonistBar` or `InspectPane`.
pub fn draw_researcher_portrait(
    painter: &egui::Painter,
    rect: Rect,
    worker_id: WorkerId,
    is_working: bool,
) {
    let pal = palette_for(worker_id);
    let outline = Color32::from_rgb(20, 26, 34);
    let s = (rect.width().min(rect.height()) / 44.0_f32).clamp(0.55_f32, 1.5_f32);
    let c = rect.center() + Vec2::new(0.0_f32, 2.0_f32 * s);

    // Shoulders
    let torso = Rect::from_center_size(
        Pos2::new(c.x, c.y + 11.5_f32 * s),
        Vec2::new(28.0_f32 * s, 16.0_f32 * s),
    );
    painter.rect_filled(torso, Rounding::same(8.0_f32 * s), pal.coat);
    painter.rect_stroke(
        torso,
        Rounding::same(8.0_f32 * s),
        Stroke::new(1.3_f32, outline),
    );
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(torso.left() + 3.0_f32 * s, torso.top() + 1.0_f32 * s),
            Pos2::new(torso.right() - 3.0_f32 * s, torso.top() + 6.5_f32 * s),
        ),
        Rounding::same(3.0_f32 * s),
        pal.trim,
    );

    // Head + hair + eyes
    let head_c = Pos2::new(c.x, c.y - 3.5_f32 * s);
    let hr = 9.5_f32 * s;
    painter.circle_filled(head_c, hr, pal.skin);
    painter.circle_stroke(head_c, hr, Stroke::new(1.3_f32, outline));
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(head_c.x - hr * 0.96_f32, head_c.y - hr * 1.04_f32),
            Pos2::new(head_c.x + hr * 0.96_f32, head_c.y - hr * 0.12_f32),
        ),
        Rounding::same(5.0_f32 * s),
        pal.hair,
    );
    let eye = Color32::from_rgb(24, 30, 38);
    painter.circle_filled(
        Pos2::new(head_c.x - 3.1_f32 * s, head_c.y + 1.8_f32 * s),
        1.3_f32 * s,
        eye,
    );
    painter.circle_filled(
        Pos2::new(head_c.x + 3.1_f32 * s, head_c.y + 1.8_f32 * s),
        1.3_f32 * s,
        eye,
    );
    if is_working {
        painter.circle_filled(
            Pos2::new(c.x + 11.0_f32 * s, c.y + 6.0_f32 * s),
            3.0_f32 * s,
            WORK_EMERALD,
        );
    }
}

/// Renders a miniature diagnostic analyzer icon for the top bar & InspectPane.
pub fn draw_station_portrait(
    painter: &egui::Painter,
    rect: Rect,
    auto_running: bool,
    occupied: bool,
) {
    let accent = if auto_running {
        AUTO_CYAN
    } else if occupied {
        WORK_EMERALD
    } else {
        INFO_BLUE
    };
    let box_r = rect.shrink(rect.width() * 0.14_f32);
    painter.rect_filled(box_r, Rounding::same(4.0), Color32::from_rgb(38, 50, 64));
    painter.rect_stroke(box_r, Rounding::same(4.0), Stroke::new(1.4_f32, accent));

    let scr = Rect::from_min_max(
        Pos2::new(
            box_r.left() + box_r.width() * 0.44_f32,
            box_r.top() + 5.0_f32,
        ),
        Pos2::new(box_r.right() - 4.0_f32, box_r.bottom() - 6.0_f32),
    );
    painter.rect_filled(scr, Rounding::same(2.0), Color32::from_rgb(10, 20, 30));
    painter.line_segment(
        [
            Pos2::new(scr.left() + 2.0_f32, scr.center().y),
            Pos2::new(scr.center().x - 1.0_f32, scr.top() + 4.0_f32),
        ],
        Stroke::new(1.4_f32, accent),
    );
    painter.line_segment(
        [
            Pos2::new(scr.center().x - 1.0_f32, scr.top() + 4.0_f32),
            Pos2::new(scr.right() - 2.0_f32, scr.bottom() - 4.0_f32),
        ],
        Stroke::new(1.4_f32, accent),
    );
    painter.circle_filled(
        Pos2::new(box_r.left() + box_r.width() * 0.24_f32, box_r.center().y),
        4.5_f32,
        accent.gamma_multiply(0.85_f32),
    );
}

/// Renders custom procedural vector icons inside RimWorld-style `Command_Action` gizmos.
pub fn draw_gizmo_icon(painter: &egui::Painter, rect: Rect, icon: GizmoIcon, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.36_f32;
    let stroke = Stroke::new(2.0_f32, color);

    match icon {
        GizmoIcon::ManualCheck => {
            // Clipboard + bold checkmark
            let board = Rect::from_center_size(c, Vec2::new(r * 1.45_f32, r * 1.75_f32));
            painter.rect_stroke(board, Rounding::same(2.5), stroke);
            let clip = Rect::from_center_size(
                Pos2::new(c.x, board.top()),
                Vec2::new(r * 0.72_f32, r * 0.34_f32),
            );
            painter.rect_filled(clip, Rounding::same(1.5), color);
            let p1 = Pos2::new(c.x - r * 0.36_f32, c.y + r * 0.05_f32);
            let p2 = Pos2::new(c.x - r * 0.06_f32, c.y + r * 0.38_f32);
            let p3 = Pos2::new(c.x + r * 0.42_f32, c.y - r * 0.24_f32);
            painter.line_segment([p1, p2], Stroke::new(2.4_f32, WORK_EMERALD));
            painter.line_segment([p2, p3], Stroke::new(2.4_f32, WORK_EMERALD));
        }
        GizmoIcon::AutonomousCheck => {
            // Microchip + glowing cyan waveform
            let chip = Rect::from_center_size(c, Vec2::splat(r * 1.35_f32));
            painter.rect_stroke(chip, Rounding::same(2.5), Stroke::new(2.0_f32, AUTO_CYAN));
            for off in [-0.45_f32, 0.0_f32, 0.45_f32] {
                let d = r * off;
                painter.line_segment(
                    [
                        Pos2::new(chip.left() - 4.0_f32, c.y + d),
                        Pos2::new(chip.left(), c.y + d),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        Pos2::new(chip.right(), c.y + d),
                        Pos2::new(chip.right() + 4.0_f32, c.y + d),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        Pos2::new(c.x + d, chip.top() - 4.0_f32),
                        Pos2::new(c.x + d, chip.top()),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        Pos2::new(c.x + d, chip.bottom()),
                        Pos2::new(c.x + d, chip.bottom() + 4.0_f32),
                    ],
                    stroke,
                );
            }
            painter.line_segment(
                [
                    Pos2::new(c.x - r * 0.42_f32, c.y),
                    Pos2::new(c.x - r * 0.14_f32, c.y - r * 0.32_f32),
                ],
                Stroke::new(2.0_f32, AUTO_CYAN),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - r * 0.14_f32, c.y - r * 0.32_f32),
                    Pos2::new(c.x + r * 0.16_f32, c.y + r * 0.32_f32),
                ],
                Stroke::new(2.0_f32, AUTO_CYAN),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + r * 0.16_f32, c.y + r * 0.32_f32),
                    Pos2::new(c.x + r * 0.42_f32, c.y),
                ],
                Stroke::new(2.0_f32, AUTO_CYAN),
            );
        }
        GizmoIcon::SampleProcess => {
            // Test tube + transfer arrow
            let tube = Rect::from_center_size(
                Pos2::new(c.x - r * 0.28_f32, c.y),
                Vec2::new(r * 0.56_f32, r * 1.48_f32),
            );
            painter.rect_stroke(tube, Rounding::same(3.0), Stroke::new(1.9_f32, AUTO_CYAN));
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(tube.left() + 2.0, c.y),
                    Pos2::new(tube.right() - 2.0, tube.bottom() - 2.0),
                ),
                Rounding::same(1.5),
                AMBER_BRIGHT,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + r * 0.16_f32, c.y),
                    Pos2::new(c.x + r * 0.72_f32, c.y),
                ],
                Stroke::new(2.0_f32, color),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + r * 0.45_f32, c.y - r * 0.28_f32),
                    Pos2::new(c.x + r * 0.72_f32, c.y),
                ],
                Stroke::new(2.0_f32, color),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + r * 0.45_f32, c.y + r * 0.28_f32),
                    Pos2::new(c.x + r * 0.72_f32, c.y),
                ],
                Stroke::new(2.0_f32, color),
            );
        }
        GizmoIcon::RestockReagent => {
            // Emerald vial + plus sign
            let bottle = Rect::from_center_size(c, Vec2::new(r * 1.15_f32, r * 1.38_f32));
            painter.rect_stroke(
                bottle,
                Rounding::same(3.0),
                Stroke::new(1.9_f32, WORK_EMERALD),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - r * 0.34_f32, c.y),
                    Pos2::new(c.x + r * 0.34_f32, c.y),
                ],
                Stroke::new(2.2_f32, WORK_EMERALD),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y - r * 0.34_f32),
                    Pos2::new(c.x, c.y + r * 0.34_f32),
                ],
                Stroke::new(2.2_f32, WORK_EMERALD),
            );
        }
        GizmoIcon::SaveSnapshot => {
            // Snapshot vault box + down arrow
            let box_r = Rect::from_center_size(c, Vec2::splat(r * 1.48_f32));
            painter.rect_stroke(box_r, Rounding::same(2.5), Stroke::new(1.9_f32, INFO_BLUE));
            painter.rect_filled(
                Rect::from_center_size(
                    Pos2::new(c.x, box_r.top() + r * 0.30_f32),
                    Vec2::new(r * 0.85_f32, r * 0.34_f32),
                ),
                1.0,
                AMBER_BRIGHT,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y - r * 0.05_f32),
                    Pos2::new(c.x, c.y + r * 0.48_f32),
                ],
                Stroke::new(2.1_f32, color),
            );
        }
        GizmoIcon::LoadSnapshot => {
            // Snapshot vault box + upward restore chevron
            let box_r = Rect::from_center_size(c, Vec2::splat(r * 1.48_f32));
            painter.rect_stroke(
                box_r,
                Rounding::same(2.5),
                Stroke::new(1.9_f32, AMBER_BRIGHT),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y + r * 0.42_f32),
                    Pos2::new(c.x, c.y - r * 0.35_f32),
                ],
                Stroke::new(2.1_f32, color),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - r * 0.30_f32, c.y - r * 0.08_f32),
                    Pos2::new(c.x, c.y - r * 0.38_f32),
                ],
                Stroke::new(2.1_f32, AMBER_BRIGHT),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + r * 0.30_f32, c.y - r * 0.08_f32),
                    Pos2::new(c.x, c.y - r * 0.38_f32),
                ],
                Stroke::new(2.1_f32, AMBER_BRIGHT),
            );
        }
        GizmoIcon::CancelTask => {
            painter.circle_stroke(c, r * 0.92_f32, Stroke::new(2.1_f32, DANGER_RED));
            let d = r * 0.46_f32;
            painter.line_segment(
                [Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)],
                Stroke::new(2.4_f32, DANGER_RED),
            );
            painter.line_segment(
                [Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)],
                Stroke::new(2.4_f32, DANGER_RED),
            );
        }
        GizmoIcon::StepOne => {
            // Single play triangle + vertical step bar
            let p1 = Pos2::new(c.x - r * 0.55_f32, c.y - r * 0.62_f32);
            let p2 = Pos2::new(c.x + r * 0.25_f32, c.y);
            let p3 = Pos2::new(c.x - r * 0.55_f32, c.y + r * 0.62_f32);
            painter.add(egui::Shape::convex_polygon(
                vec![p1, p2, p3],
                color,
                Stroke::NONE,
            ));
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(c.x + r * 0.36_f32, c.y - r * 0.60_f32),
                    Pos2::new(c.x + r * 0.62_f32, c.y + r * 0.60_f32),
                ),
                1.0,
                AMBER_BRIGHT,
            );
        }
        GizmoIcon::StepFive => {
            // Double fast-forward chevrons
            for shift in [-r * 0.38_f32, r * 0.18_f32] {
                let p1 = Pos2::new(c.x + shift - r * 0.30_f32, c.y - r * 0.56_f32);
                let p2 = Pos2::new(c.x + shift + r * 0.32_f32, c.y);
                let p3 = Pos2::new(c.x + shift - r * 0.30_f32, c.y + r * 0.56_f32);
                painter.add(egui::Shape::convex_polygon(
                    vec![p1, p2, p3],
                    color,
                    Stroke::NONE,
                ));
            }
        }
        GizmoIcon::ResetScene => {
            // Circular arc with arrowhead
            let segs = 12usize;
            let rad = r * 0.85_f32;
            let mut pts = Vec::with_capacity(segs + 1);
            for i in 0..=segs {
                let a = -0.3_f32 + (i as f32 / segs as f32) * (std::f32::consts::TAU * 0.78_f32);
                pts.push(Pos2::new(c.x + a.cos() * rad, c.y + a.sin() * rad));
            }
            for w in pts.windows(2) {
                painter.line_segment([w[0], w[1]], stroke);
            }
            if let Some(&tip) = pts.first() {
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        tip + Vec2::new(-1.0_f32, 6.0_f32),
                        tip + Vec2::new(-7.0_f32, -2.0_f32),
                        tip + Vec2::new(4.0_f32, -3.0_f32),
                    ],
                    AMBER_BRIGHT,
                    Stroke::NONE,
                ));
            }
        }
    }
}

#[must_use]
pub fn hit_test_entity(
    view: &WorldView,
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    click_pos: Pos2,
) -> Option<SelectedTarget> {
    let radius = proj.cell_px * 0.38_f32;
    for w_view in &view.workers {
        let pos_cells = visuals
            .pawn(w_view.id)
            .map_or_else(|| cell_center(w_view.pos), |p| p.tweened_pos);
        if proj.world_to_screen(pos_cells).distance(click_pos) <= radius {
            return Some(SelectedTarget::Worker(w_view.id));
        }
    }
    for st in &view.stations {
        let station_rect = proj.cell_rect(st.footprint_pos.x, st.footprint_pos.y);
        if station_rect.contains(click_pos) {
            return Some(SelectedTarget::Station(st.id));
        }
    }
    None
}

#[must_use]
pub fn hover_cell_summary(view: &WorldView, cell: GridPos) -> String {
    let mut parts = vec![format!("({}, {}) 无菌洁净地砖", cell.x, cell.y)];
    if view.obstacles.contains(&cell) {
        parts[0] = format!("({}, {}) 洁净隔断墙体 (不可通行)", cell.x, cell.y);
    }
    for st in &view.stations {
        if cell == st.footprint_pos {
            parts.push(format!("{} [不可通行]", st.name));
        } else if cell == st.interaction_pos {
            parts.push(format!("{} 操作位", st.name));
        }
    }
    for slot in &view.storage_slots {
        if cell == slot.pos {
            parts.push(format!("{} ({})", slot.name, slot.id));
        } else if cell == slot.interaction_pos {
            parts.push(format!("{} 取放位", slot.name));
        }
    }
    if let Some(r) = &view.reagent
        && (cell == r.stock_pos || cell == r.interaction_pos)
    {
        parts.push(format!("{} ({}/{})", r.name, r.in_stock, r.total_received));
    }
    for w in &view.workers {
        if w.pos == cell {
            let state = if w.moving {
                "行走中"
            } else if w.busy {
                "操作中"
            } else {
                "空闲"
            };
            parts.push(format!("{} {} ({state})", w.id, w.name));
        }
    }
    parts.join(" · ")
}
