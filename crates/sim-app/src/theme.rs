use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, Margin, Rounding, Stroke,
};

pub const SLATE_BG: Color32 = Color32::from_rgb(20, 24, 28);
pub const SLATE_PANEL: Color32 = Color32::from_rgb(22, 28, 36);
pub const SLATE_PANEL_TRANSLUCENT: Color32 = Color32::from_rgba_premultiplied(32, 36, 40, 246);
pub const SLATE_HEADER: Color32 = Color32::from_rgb(48, 54, 60);
pub const SLATE_INPUT: Color32 = Color32::from_rgb(13, 18, 23);
pub const SLATE_BORDER: Color32 = Color32::from_rgb(78, 85, 91);
pub const SLATE_BORDER_LIGHT: Color32 = Color32::from_rgb(92, 107, 125);

pub const GIZMO_BG: Color32 = Color32::from_rgb(26, 33, 42);
pub const GIZMO_HOVER: Color32 = Color32::from_rgb(41, 51, 64);
pub const GIZMO_DISABLED: Color32 = Color32::from_rgb(20, 24, 30);
pub const NAMEPLATE_BG: Color32 = Color32::from_rgba_premultiplied(9, 12, 16, 208);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(232, 238, 245);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(148, 163, 184);

pub const AMBER: Color32 = Color32::from_rgb(217, 155, 38);
pub const AMBER_BRIGHT: Color32 = Color32::from_rgb(246, 206, 114);
pub const AMBER_DARK_BG: Color32 = Color32::from_rgb(62, 48, 22);

pub const OK_GREEN: Color32 = Color32::from_rgb(74, 222, 128);
pub const OK_GREEN_BG: Color32 = Color32::from_rgb(18, 52, 34);
pub const WARN_YELLOW: Color32 = Color32::from_rgb(251, 191, 36);
pub const WARN_YELLOW_BG: Color32 = Color32::from_rgb(56, 38, 12);
pub const DANGER_RED: Color32 = Color32::from_rgb(248, 113, 113);
pub const DANGER_RED_BG: Color32 = Color32::from_rgb(74, 24, 26);
pub const INFO_BLUE: Color32 = Color32::from_rgb(56, 189, 248);

pub const AUTO_CYAN: Color32 = Color32::from_rgb(56, 210, 248);
pub const WORK_EMERALD: Color32 = Color32::from_rgb(52, 211, 153);
pub const W1_TEAL: Color32 = Color32::from_rgb(45, 196, 212);
pub const W2_CORAL: Color32 = Color32::from_rgb(251, 146, 60);
pub const PAUSE_BORDER_RED: Color32 = Color32::from_rgba_premultiplied(126, 42, 36, 150);

// Cleanroom Lab Tile & 2.5D Wall Palette
pub const FLOOR_STERILE_A: Color32 = Color32::from_rgb(74, 86, 100);
pub const FLOOR_STERILE_B: Color32 = Color32::from_rgb(68, 80, 94);
pub const FLOOR_GROUT: Color32 = Color32::from_rgb(46, 56, 68);
pub const WALL_TOP: Color32 = Color32::from_rgb(143, 144, 138);
pub const WALL_CORE: Color32 = Color32::from_rgb(88, 89, 89);
pub const WALL_FACE: Color32 = Color32::from_rgb(40, 40, 46);
pub const WALL_OUTLINE: Color32 = Color32::from_rgb(24, 31, 40);

pub fn configure_fonts_and_style(ctx: &egui::Context, font_bytes: Option<Vec<u8>>) {
    let mut fonts = FontDefinitions::default();
    if let Some(bytes) = font_bytes.or_else(crate::platform::load_cjk_font_bytes) {
        fonts
            .font_data
            .insert("cjk_ui".to_owned(), FontData::from_owned(bytes));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "cjk_ui".to_owned());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "cjk_ui".to_owned());
    }
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style.spacing.window_margin = Margin::same(0.0);

    let mut vis = egui::Visuals::dark();
    vis.panel_fill = SLATE_BG;
    vis.window_fill = SLATE_PANEL_TRANSLUCENT;
    vis.extreme_bg_color = SLATE_INPUT;
    vis.faint_bg_color = SLATE_PANEL;
    vis.window_stroke = Stroke::new(1.0_f32, SLATE_BORDER_LIGHT);
    vis.window_rounding = Rounding::ZERO;
    vis.menu_rounding = Rounding::same(2.0);
    vis.override_text_color = Some(TEXT_PRIMARY);

    vis.widgets.noninteractive.bg_fill = SLATE_PANEL;
    vis.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, SLATE_BORDER);
    vis.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    vis.widgets.noninteractive.rounding = Rounding::same(1.0);

    vis.widgets.inactive.bg_fill = Color32::from_rgb(28, 35, 44);
    vis.widgets.inactive.weak_bg_fill = Color32::from_rgb(53, 61, 67);
    vis.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, SLATE_BORDER);
    vis.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    vis.widgets.inactive.rounding = Rounding::same(1.0);

    vis.widgets.hovered.bg_fill = Color32::from_rgb(73, 83, 90);
    vis.widgets.hovered.weak_bg_fill = Color32::from_rgb(38, 47, 58);
    vis.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, AMBER);
    vis.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, AMBER_BRIGHT);
    vis.widgets.hovered.rounding = Rounding::same(1.0);

    vis.widgets.active.bg_fill = AMBER_DARK_BG;
    vis.widgets.active.weak_bg_fill = AMBER_DARK_BG;
    vis.widgets.active.bg_stroke = Stroke::new(1.0_f32, AMBER_BRIGHT);
    vis.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(253, 230, 138));
    vis.widgets.active.rounding = Rounding::same(1.0);

    vis.selection.bg_fill = AMBER_DARK_BG;
    vis.selection.stroke = Stroke::new(1.0_f32, AMBER_BRIGHT);

    style.visuals = vis;
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style.clone());
    ctx.set_style(style);
}

pub fn seg_button(ui: &mut egui::Ui, text: &str, active: bool) -> egui::Response {
    let btn = egui::Button::new(egui::RichText::new(text).size(11.5).color(if active {
        AMBER_BRIGHT
    } else {
        TEXT_PRIMARY
    }))
    .fill(if active {
        AMBER_DARK_BG
    } else {
        Color32::from_rgb(26, 33, 41)
    })
    .stroke(Stroke::new(
        1.0_f32,
        if active { AMBER_BRIGHT } else { SLATE_BORDER },
    ));
    ui.add(btn)
}

pub fn danger_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let btn = egui::Button::new(
        egui::RichText::new(text)
            .size(11.0)
            .color(Color32::from_rgb(254, 202, 202)),
    )
    .fill(DANGER_RED_BG)
    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(158, 53, 53)));
    ui.add(btn)
}

/// The launch screen uses an original orbital motif. No world or session is started here.
pub(crate) fn draw_title_field(p: &egui::Painter, r: egui::Rect) {
    use egui::{Vec2, vec2};
    let c = r.lerp_inside(vec2(0.304, 0.51));
    let unit = r.height().min(r.width() * 0.66);
    let mut seed = 743_u32;
    let mut random = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.
    };
    let steel = Color32::from_rgb(79, 108, 117);
    let ink = Color32::from_rgb(13, 22, 28);
    p.rect_filled(r, 0., ink);
    for _ in 0..490 {
        let pt = r.lerp_inside(vec2(random(), random()));
        p.circle_filled(
            pt,
            0.4 + random() * 1.05,
            Color32::from_white_alpha((random() * 130.) as u8 + 24),
        );
    }
    for (radius, tint) in [
        (0.48, Color32::from_rgb(35, 54, 62)),
        (0.42, steel),
        (0.404, steel),
    ] {
        p.circle_stroke(c, unit * radius, (1., tint));
    }
    for i in 0..120 {
        let dir = Vec2::angled(std::f32::consts::TAU * i as f32 / 120.);
        let long = i % 10 == 0;
        p.line_segment(
            [
                c + dir * unit * 0.42,
                c + dir * unit * if long { 0.443 } else { 0.426 },
            ],
            (1., if long { AMBER_BRIGHT } else { steel }),
        );
    }
    let scale = unit * 0.366;
    p.circle(
        c,
        scale,
        Color32::from_rgb(27, 56, 65),
        (2., Color32::from_rgb(153, 188, 185)),
    );
    for band in 0..54 {
        let mut path = Vec::new();
        for j in 0..=168 {
            let a = std::f32::consts::TAU * j as f32 / 168.;
            let phase = band as f32 * 0.062;
            let wave = (a * 3. + phase).sin() * 0.07 + (a * 7. - phase).cos() * 0.024;
            let radius = 0.87 - band as f32 * 0.011 + wave;
            path.push(c + Vec2::angled(a) * scale * radius);
        }
        let color = if band % 6 == 0 {
            Color32::from_rgb(104, 162, 158)
        } else {
            Color32::from_rgb(55, 99, 106)
        };
        p.add(egui::Shape::line(path, Stroke::new(1.0_f32, color)));
    }
    for (i, angle) in [0.35, 1.4, 2.45].into_iter().enumerate() {
        let axis = Vec2::angled(angle);
        let ortho = vec2(-axis.y, axis.x);
        let point = |a: f32| c + (axis * a.cos() + ortho * (0.39 * a.sin())) * scale * 0.62;
        let orbit = (0..=96)
            .map(|j| point(std::f32::consts::TAU * j as f32 / 96.))
            .collect();
        p.add(egui::Shape::line(
            orbit,
            Stroke::new(1.6_f32, Color32::from_rgb(189, 211, 200)),
        ));
        p.circle(point(i as f32 * 2.2), unit * 0.009, AMBER_BRIGHT, (2., ink));
    }
    p.circle(c, unit * 0.039, Color32::from_rgb(222, 167, 94), (4., ink));
    p.circle_stroke(c, unit * 0.052, (1.5, AMBER_BRIGHT));
    p.text(
        r.left_bottom() + vec2(19., -15.),
        egui::Align2::LEFT_BOTTOM,
        concat!("LABCOSM   /   ", env!("CARGO_PKG_VERSION")),
        egui::FontId::monospace(13.),
        TEXT_MUTED,
    );
}
