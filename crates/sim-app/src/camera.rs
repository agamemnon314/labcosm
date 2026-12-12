use eframe::egui::{self, Key, Pos2, Rect, Vec2};
use sim_core::{FootprintSize, GridPos, RoomRect};

/// Camera projection & interactive pan/zoom controller inspired by `Verse.CameraDriver`.
#[derive(Clone, Debug)]
pub struct MapCamera {
    pub(crate) diagnostics: bool,
    pub pan_cells: Vec2,
    pub zoom: f32,
    target_pan_cells: Option<Vec2>,
    fitted_cell: Option<f32>,
    pub(crate) pan_tool: bool,
    drag: Option<(egui::PointerButton, Pos2)>,
}

impl Default for MapCamera {
    fn default() -> Self {
        Self {
            diagnostics: false,
            pan_cells: Vec2::ZERO,
            zoom: 1.0_f32,
            target_pan_cells: None,
            fitted_cell: None,
            pan_tool: false,
            drag: None,
        }
    }
}

#[derive(Copy, Clone, Debug)]
pub struct CameraProjection {
    pub(crate) diagnostics: bool,
    pub board_origin: Pos2,
    pub cell_px: f32,
    pub room: RoomRect,
}

impl CameraProjection {
    #[must_use]
    pub fn cell_rect(&self, gx: i32, gy: i32) -> Rect {
        Rect::from_min_size(
            Pos2::new(
                self.board_origin.x + gx as f32 * self.cell_px,
                self.board_origin.y + gy as f32 * self.cell_px,
            ),
            Vec2::splat(self.cell_px),
        )
    }

    #[must_use]
    pub fn footprint_rect(&self, pos: GridPos, size: FootprintSize) -> Rect {
        let w = i32::from(size.width.max(1));
        let h = i32::from(size.height.max(1));
        let min = self.cell_rect(pos.x, pos.y).min;
        let max = self.cell_rect(pos.x + w - 1, pos.y + h - 1).max;
        Rect::from_min_max(min, max)
    }

    #[must_use]
    pub fn world_to_screen(&self, cell_pos: Vec2) -> Pos2 {
        Pos2::new(
            self.board_origin.x + cell_pos.x * self.cell_px,
            self.board_origin.y + cell_pos.y * self.cell_px,
        )
    }

    #[must_use]
    pub fn screen_to_world(&self, screen_pos: Pos2) -> Vec2 {
        Vec2::new(
            (screen_pos.x - self.board_origin.x) / self.cell_px,
            (screen_pos.y - self.board_origin.y) / self.cell_px,
        )
    }

    #[must_use]
    pub fn screen_to_grid(&self, screen_pos: Pos2) -> Option<GridPos> {
        let w = self.screen_to_world(screen_pos);
        let gx = w.x.floor() as i32;
        let gy = w.y.floor() as i32;
        let gp = GridPos { x: gx, y: gy };
        if self.room.contains(gp) {
            Some(gp)
        } else {
            None
        }
    }
}

impl MapCamera {
    pub const MIN_ZOOM: f32 = 0.45_f32;
    pub const MAX_ZOOM: f32 = 3.50_f32;

    pub fn reset(&mut self) {
        self.zoom = 1.0_f32;
        self.target_pan_cells = Some(Vec2::ZERO);
    }

    pub fn reset_instant(&mut self) {
        self.zoom = 1.0_f32;
        self.pan_cells = Vec2::ZERO;
        self.target_pan_cells = None;
    }

    pub fn focus_world_pos(&mut self, world_pos: Vec2, room: RoomRect) {
        let center = Vec2::new(room.width as f32 * 0.5, room.height as f32 * 0.5);
        self.target_pan_cells = Some(world_pos - center);
    }

    pub fn focus_grid_pos(&mut self, pos: GridPos, room: RoomRect) {
        self.focus_world_pos(Vec2::new(pos.x as f32 + 0.5, pos.y as f32 + 0.5), room);
    }

    pub fn fit_next_frame(&mut self) {
        self.fitted_cell = None;
        self.reset_instant();
    }

    pub(crate) fn world_viewport(screen: Rect) -> Rect {
        Rect::from_min_max(
            screen.min + Vec2::new(12.0, 116.0),
            screen.max - Vec2::new(12.0, 103.0),
        )
    }

    pub(crate) fn fit_if_needed(&mut self, rect: Rect, room: RoomRect) {
        self.fitted_cell
            .get_or_insert_with(|| Self::fit_size(rect, room));
    }

    fn fit_size(rect: Rect, room: RoomRect) -> f32 {
        (rect.width() / (room.width as f32 + 2.2))
            .min(rect.height() / (room.height as f32 + 2.2))
            .clamp(0.01, 92.0)
    }

    #[must_use]
    pub fn safe_viewport_rect(screen: Rect, _drawer_open: bool) -> Rect {
        Self::world_viewport(screen)
    }

    #[must_use]
    pub fn projection(
        &self,
        screen_rect: Rect,
        room: RoomRect,
        drawer_open: bool,
    ) -> CameraProjection {
        self.projection_in(Self::safe_viewport_rect(screen_rect, drawer_open), room)
    }

    #[must_use]
    pub fn projection_in(&self, viewport: Rect, room: RoomRect) -> CameraProjection {
        // Include 1-cell architectural exterior wall ring (+2 tiles horizontally & vertically)
        let base_cell = self
            .fitted_cell
            .unwrap_or_else(|| Self::fit_size(viewport, room));
        let cell_px = (base_cell * self.zoom).clamp((base_cell * Self::MIN_ZOOM).min(12.0), 168.0);

        let room_center_px = Vec2::new(
            room.width as f32 * 0.5 * cell_px,
            room.height as f32 * 0.5 * cell_px,
        );
        let board_origin = viewport.center() - room_center_px - self.pan_cells * cell_px;

        CameraProjection {
            diagnostics: self.diagnostics,
            board_origin,
            cell_px,
            room,
        }
    }

    pub fn update(
        &mut self,
        ctx: &egui::Context,
        screen_rect: Rect,
        room: RoomRect,
        drawer_open: bool,
        pointer_over_hud: bool,
        dt: f32,
    ) -> bool {
        self.update_in(
            ctx,
            Self::safe_viewport_rect(screen_rect, drawer_open),
            room,
            pointer_over_hud,
            false,
            dt,
        )
    }

    pub(crate) fn update_in(
        &mut self,
        ctx: &egui::Context,
        viewport: Rect,
        room: RoomRect,
        pointer_over_hud: bool,
        primary_drag: bool,
        dt: f32,
    ) -> bool {
        let mut animating = false;

        if let Some(target) = self.target_pan_cells {
            let k = 1.0_f32 - (-12.0_f32 * dt).exp();
            self.pan_cells += (target - self.pan_cells) * k;
            if (target - self.pan_cells).length() < 0.01_f32 {
                self.pan_cells = target;
                self.target_pan_cells = None;
            } else {
                animating = true;
            }
        }

        if !ctx.wants_keyboard_input()
            && !ctx.memory(|m| m.any_popup_open())
            && ctx.input(|i| i.focused)
        {
            let mut key_dir = Vec2::ZERO;
            ctx.input(|i| {
                if i.key_down(Key::W) || i.key_down(Key::ArrowUp) {
                    key_dir.y -= 1.0_f32;
                }
                if i.key_down(Key::S) || i.key_down(Key::ArrowDown) {
                    key_dir.y += 1.0_f32;
                }
                if i.key_down(Key::A) || i.key_down(Key::ArrowLeft) {
                    key_dir.x -= 1.0_f32;
                }
                if i.key_down(Key::D) || i.key_down(Key::ArrowRight) {
                    key_dir.x += 1.0_f32;
                }
                if i.key_pressed(Key::Home) {
                    self.fit_next_frame();
                }
            });
            if key_dir != Vec2::ZERO {
                self.target_pan_cells = None;
                self.pan_cells += key_dir.normalized() * (5.5_f32 / self.zoom) * dt.max(0.016_f32);
                animating = true;
            }
        }

        let pre_proj = self.projection_in(viewport, room);
        let delta = self.pan_delta(ctx, viewport, pointer_over_hud, primary_drag);
        if delta != Vec2::ZERO {
            self.target_pan_cells = None;
            self.pan_cells -= delta / pre_proj.cell_px;
            animating = true;
        }
        if !pointer_over_hud {
            let (scroll_y, pointer_pos) =
                ctx.input(|i| (i.smooth_scroll_delta.y, i.pointer.hover_pos()));
            // Zoom-to-mouse compensation matching `Verse.CameraDriver.RootSize`
            if scroll_y.abs() > 0.1_f32 {
                let factor = (1.0_f32 + scroll_y * 0.0014_f32).clamp(0.8_f32, 1.25_f32);
                let next_zoom = (self.zoom * factor).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
                if (next_zoom - self.zoom).abs() > 1e-4_f32 {
                    if let Some(cursor) = pointer_pos {
                        let world_before = pre_proj.screen_to_world(cursor);
                        self.zoom = next_zoom;
                        let post_proj = self.projection_in(viewport, room);
                        let world_after = post_proj.screen_to_world(cursor);
                        self.pan_cells += world_before - world_after;
                    } else {
                        self.zoom = next_zoom;
                    }
                    self.target_pan_cells = None;
                }
            }
        }

        let max_pan_x = room.width as f32 * 0.85_f32;
        let max_pan_y = room.height as f32 * 0.85_f32;
        self.pan_cells.x = self.pan_cells.x.clamp(-max_pan_x, max_pan_x);
        self.pan_cells.y = self.pan_cells.y.clamp(-max_pan_y, max_pan_y);

        animating
    }
    pub(crate) fn cancel_drag(&mut self) {
        self.drag = None;
    }

    /// Process press, motion and release in order, including gestures delivered in one frame.
    fn pan_delta(
        &mut self,
        ctx: &egui::Context,
        viewport: Rect,
        over_hud: bool,
        primary: bool,
    ) -> Vec2 {
        ctx.input(|input| {
            if !input.focused {
                self.drag = None;
                return Vec2::ZERO;
            }
            let mut delta = Vec2::ZERO;
            for event in &input.events {
                match *event {
                    egui::Event::PointerButton {
                        pos,
                        button,
                        pressed: true,
                        ..
                    } if !over_hud
                        && viewport.contains(pos)
                        && (button == egui::PointerButton::Middle
                            || primary && button == egui::PointerButton::Primary) =>
                    {
                        self.drag = Some((button, pos));
                    }
                    egui::Event::PointerMoved(pos) => {
                        if let Some((_, last)) = &mut self.drag {
                            delta += pos - *last;
                            *last = pos;
                        }
                    }
                    egui::Event::PointerButton {
                        pos,
                        button,
                        pressed: false,
                        ..
                    } => {
                        if let Some((held, last)) = self.drag
                            && held == button
                        {
                            delta += pos - last;
                            self.drag = None;
                        }
                    }
                    egui::Event::PointerGone | egui::Event::WindowFocused(false) => {
                        self.drag = None
                    }
                    _ => {}
                }
            }
            delta
        })
    }
}
