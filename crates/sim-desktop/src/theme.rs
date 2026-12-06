use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, Margin, Rounding, Stroke,
};

pub const SLATE_BG: Color32 = Color32::from_rgb(21, 26, 32);
pub const SLATE_PANEL: Color32 = Color32::from_rgb(24, 30, 38);
pub const SLATE_HEADER: Color32 = Color32::from_rgb(33, 40, 49);
pub const SLATE_INPUT: Color32 = Color32::from_rgb(14, 19, 24);
pub const SLATE_BORDER: Color32 = Color32::from_rgb(56, 67, 79);
pub const SLATE_BORDER_LIGHT: Color32 = Color32::from_rgb(82, 95, 110);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(230, 236, 242);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(148, 163, 184);

pub const AMBER: Color32 = Color32::from_rgb(217, 155, 38);
pub const AMBER_BRIGHT: Color32 = Color32::from_rgb(244, 200, 105);
pub const AMBER_DARK_BG: Color32 = Color32::from_rgb(60, 48, 24);

pub const OK_GREEN: Color32 = Color32::from_rgb(74, 222, 128);
pub const OK_GREEN_BG: Color32 = Color32::from_rgb(20, 50, 32);
pub const WARN_YELLOW: Color32 = Color32::from_rgb(251, 191, 36);
pub const WARN_YELLOW_BG: Color32 = Color32::from_rgb(56, 38, 12);
pub const DANGER_RED: Color32 = Color32::from_rgb(248, 113, 113);
pub const DANGER_RED_BG: Color32 = Color32::from_rgb(72, 24, 24);
pub const INFO_BLUE: Color32 = Color32::from_rgb(56, 189, 248);

pub fn configure_fonts_and_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidate_paths = [
        r"C:\Windows\Fonts\Deng.ttf",
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\simhei.ttf",
    ];
    for path in candidate_paths {
        if let Ok(bytes) = std::fs::read(path) {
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
            break;
        }
    }
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style.spacing.window_margin = Margin::same(0.0);

    let mut vis = egui::Visuals::dark();
    vis.panel_fill = SLATE_BG;
    vis.window_fill = Color32::from_rgba_premultiplied(21, 26, 32, 244);
    vis.extreme_bg_color = SLATE_INPUT;
    vis.faint_bg_color = SLATE_PANEL;
    vis.window_stroke = Stroke::new(1.0_f32, SLATE_BORDER);
    vis.window_rounding = Rounding::same(2.0);
    vis.menu_rounding = Rounding::same(1.0);
    vis.override_text_color = Some(TEXT_PRIMARY);

    vis.widgets.noninteractive.bg_fill = SLATE_PANEL;
    vis.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, SLATE_BORDER);
    vis.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    vis.widgets.noninteractive.rounding = Rounding::same(1.0);

    vis.widgets.inactive.bg_fill = Color32::from_rgb(28, 35, 43);
    vis.widgets.inactive.weak_bg_fill = Color32::from_rgb(25, 31, 38);
    vis.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, SLATE_BORDER);
    vis.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    vis.widgets.inactive.rounding = Rounding::same(1.0);

    vis.widgets.hovered.bg_fill = Color32::from_rgb(38, 46, 56);
    vis.widgets.hovered.weak_bg_fill = Color32::from_rgb(38, 46, 56);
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

pub fn rw_window_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(Color32::from_rgba_unmultiplied(19, 24, 30, 242))
        .stroke(Stroke::new(1.0_f32, SLATE_BORDER_LIGHT))
        .rounding(Rounding::same(2.0))
        .inner_margin(Margin::same(0.0))
}

pub fn rw_card_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(Color32::from_rgb(22, 28, 35))
        .stroke(Stroke::new(1.0_f32, SLATE_BORDER))
        .rounding(Rounding::same(1.0))
        .inner_margin(Margin::same(8.0))
}

pub fn rw_titlebar(ui: &mut egui::Ui, title: &str, right_chip: Option<(&str, Color32)>) {
    let w = ui.available_width().max(80.0);
    let (bar_rect, _) = ui.allocate_exact_size(egui::vec2(w, 26.0), egui::Sense::hover());
    ui.painter().rect_filled(bar_rect, 0.0, SLATE_HEADER);
    ui.painter().line_segment(
        [
            egui::pos2(bar_rect.left(), bar_rect.bottom()),
            egui::pos2(bar_rect.right(), bar_rect.bottom()),
        ],
        Stroke::new(1.0_f32, SLATE_BORDER),
    );
    ui.allocate_new_ui(
        egui::UiBuilder::new().max_rect(bar_rect.shrink2(egui::vec2(8.0, 2.0))),
        |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .strong()
                        .size(12.5)
                        .color(AMBER_BRIGHT),
                );
                if let Some((chip_txt, chip_col)) = right_chip {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(chip_txt).size(11.0).color(chip_col));
                    });
                }
            });
        },
    );
}

pub fn rw_chip(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32, border: Color32) {
    egui::Frame::none()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(1.0))
        .inner_margin(Margin::symmetric(6.0, 2.0))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).size(11.0).color(fg));
        });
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
        Color32::from_rgb(25, 31, 38)
    })
    .stroke(Stroke::new(
        1.0_f32,
        if active { AMBER_BRIGHT } else { SLATE_BORDER },
    ));
    ui.add(btn)
}

pub fn primary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let btn = egui::Button::new(
        egui::RichText::new(text)
            .strong()
            .size(12.0)
            .color(Color32::from_rgb(254, 243, 199)),
    )
    .fill(Color32::from_rgb(92, 68, 24))
    .stroke(Stroke::new(1.0_f32, AMBER_BRIGHT));
    ui.add(btn)
}

pub fn danger_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let btn = egui::Button::new(
        egui::RichText::new(text)
            .size(11.5)
            .color(Color32::from_rgb(254, 202, 202)),
    )
    .fill(DANGER_RED_BG)
    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(158, 53, 53)));
    ui.add(btn)
}
