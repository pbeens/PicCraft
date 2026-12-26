use egui::{Color32, FontFamily, FontId, Rounding, Stroke, Style, TextStyle, Visuals};

/// UI constants sourced directly from Picasa 3's `runtime/constants.ui`
/// where available, with neutral light-desktop defaults for unmeasured widgets.
pub mod palette {
    use egui::Color32;

    // Album / Folder List (`constants.ui`: alist_*)
    pub const ALIST_BG: Color32 = Color32::from_rgb(0xF3, 0xF3, 0xF3); // 0xFFF3F3F3
    pub const ALIST_HOVER: Color32 = Color32::from_rgb(0x83, 0xA7, 0xBD); // 0xFF83A7BD
    pub const ALIST_HOVER_SOFT: Color32 = Color32::from_rgb(0xE5, 0xE2, 0xDA); // 0xFFE5E2DA
    pub const ALIST_SELECTED: Color32 = Color32::from_rgb(0x25, 0x64, 0x8B); // 0xFF25648B
    pub const ALIST_CATEGORY_BG: Color32 = Color32::from_rgb(0xED, 0xEA, 0xE4); // 0xFFEDEAE4
    pub const ALIST_DOT: Color32 = Color32::from_rgb(0xBE, 0xBE, 0xBE); // 0xFFBEBEBE
    #[allow(dead_code)]
    pub const ALIST_STICKY: Color32 = Color32::from_rgb(0xEA, 0xE7, 0xDC); // 0xFFEAE7DC

    // Folder / Album Header Bar (`constants.ui`: alabel_*)
    pub const ALABEL_FOLDER_BG: Color32 = Color32::from_rgb(0xE2, 0xE2, 0xE2); // #E2E2E2
    #[allow(dead_code)]
    pub const ALABEL_HOVER_BG: Color32 = Color32::from_rgb(0xF2, 0xF2, 0xF2); // #F2F2F2

    // Album Layout (`constants.ui`: alayout_*)
    pub const ALAYOUT_TITLE_TEXT: Color32 = Color32::from_rgb(0x63, 0x4B, 0x45); // #634B45
    pub const LIBRARY_CANVAS_BG: Color32 = Color32::from_rgb(0xF7, 0xF7, 0xF7);

    // Selected Thumbnail Outline (`constants.ui`: thumbsel_color1 / color2)
    pub const THUMB_SEL_OUTER: Color32 = Color32::from_rgb(0x00, 0x9E, 0xFF); // #009EFF
    pub const THUMB_SEL_INNER: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF); // #FFFFFF

    // Photo Viewer Canvas & Chrome
    pub const VIEWER_CANVAS_BG: Color32 = Color32::from_rgb(0x30, 0x32, 0x36);
    pub const VIEWER_BAR_BG: Color32 = Color32::from_rgb(0x26, 0x28, 0x2C);
    pub const FILMSTRIP_BG: Color32 = Color32::from_rgb(0x22, 0x24, 0x28);

    // Text & Borders
    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0x22, 0x22, 0x22);
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x62, 0x62, 0x62);
    pub const BORDER_LIGHT: Color32 = Color32::from_rgb(0xD0, 0xCE, 0xC8);
    pub const TOOLBAR_BG: Color32 = Color32::from_rgb(0xEA, 0xE8, 0xE3);
    pub const BADGE_WATCH_ACTIVE: Color32 = Color32::from_rgb(0x2D, 0x7A, 0x52);
    pub const BADGE_WATCH_ONCE: Color32 = Color32::from_rgb(0x7A, 0x6A, 0x3A);
}

pub mod metrics {
    pub const ALIST_ROW_HEIGHT: f32 = 22.0; // constants.ui: alist_height=22
    pub const ALIST_FONT_SIZE: f32 = 13.5; // constants.ui: alist_fontsize_win=14
    pub const ALIST_INDENT: f32 = 17.0; // constants.ui: alist_indent=17
    pub const ALAYOUT_GUTTER: f32 = 24.0; // constants.ui: alayout_gutter=24
    pub const ALAYOUT_THUMB_GUTTER_X: f32 = 12.0; // constants.ui: alayout_thumbGutterX=12
    pub const ALAYOUT_THUMB_GUTTER_Y: f32 = 22.0; // constants.ui: alayout_thumbGutterY=22
    pub const ALAYOUT_TITLE_SIZE: f32 = 19.0; // constants.ui: alayout_titleSize=20
    pub const SIDEBAR_DEFAULT_WIDTH: f32 = 250.0;
    pub const SIDEBAR_MIN_WIDTH: f32 = 190.0;
    pub const SIDEBAR_MAX_WIDTH: f32 = 420.0;
    pub const THUMB_BASE_PX: f32 = 72.0; // Base width at s=0.0; 4:1 range (72..288 px) via 2^(2*s) from 0x005D1E20
    pub const THUMB_SLIDER_DEFAULT: f32 = 0.57; // ~158 px default

    /// Slider maximum. Picasa's curve stops at `s = 1.0` (288 px); PicCraft extends the same
    /// curve to 1.5 (576 px) for large monitors, so saved slider positions keep their size.
    pub const THUMB_SLIDER_MAX: f32 = 1.5;

    /// Picasa 3 exponential thumbnail scale curve (`0x005D1E20` & `0x005D1CD0`):
    /// `thumb_scale = pow(2.0, 2.0 * s) * 256.0` (1x..4x base size for s in 0..=1), extended
    /// to 8x at `THUMB_SLIDER_MAX`.
    pub fn thumb_size_from_slider(s: f32) -> f32 {
        let clamped = s.clamp(0.0, THUMB_SLIDER_MAX);
        THUMB_BASE_PX * 2.0_f32.powf(2.0 * clamped)
    }
}

pub fn apply_piccraft_style(ctx: &egui::Context) {
    let mut style = Style::default();
    let mut visuals = Visuals::light();

    visuals.panel_fill = palette::LIBRARY_CANVAS_BG;
    visuals.window_fill = Color32::from_rgb(0xF8, 0xF7, 0xF4);
    visuals.extreme_bg_color = Color32::WHITE;
    visuals.faint_bg_color = palette::ALIST_BG;
    visuals.selection.bg_fill = palette::ALIST_SELECTED;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.window_rounding = Rounding::same(6.0);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, palette::BORDER_LIGHT);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, palette::TEXT_PRIMARY);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(0xEC, 0xEA, 0xE5);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(0xEC, 0xEA, 0xE5);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, palette::BORDER_LIGHT);
    visuals.widgets.inactive.rounding = Rounding::same(4.0);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0xDF, 0xE7, 0xED);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0xDF, 0xE7, 0xED);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, palette::ALIST_HOVER);
    visuals.widgets.hovered.rounding = Rounding::same(4.0);
    visuals.widgets.active.bg_fill = palette::ALIST_SELECTED;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.rounding = Rounding::same(4.0);

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    // Keep scroll bars clear of a panel's resize line. A thin bar inside the line's grab area takes
    // the mouse from it, widens, loses it again, and so on: the bar flashes and the line can't be
    // grabbed.
    style.spacing.scroll.bar_outer_margin = style.interaction.resize_grab_radius_side + 1.0;
    style.text_styles.insert(
        TextStyle::Body,
        FontId::new(13.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(13.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(17.0, FontFamily::Proportional),
    );

    ctx.set_style(style);
}

/// Draws the coloured title bar used by PicCraft pop-ups and dialogs, with a "Done" button on the
/// right. Returns true when Done was clicked. Call it first inside a frame with no inner margin.
pub fn window_title_bar(ui: &mut egui::Ui, title: &str) -> bool {
    title_bar(ui, title, true)
}

/// The same without "Done", for a question that has to be answered with its own buttons.
pub fn question_title_bar(ui: &mut egui::Ui, title: &str) {
    title_bar(ui, title, false);
}

fn title_bar(ui: &mut egui::Ui, title: &str, done: bool) -> bool {
    let mut closed = false;
    egui::Frame::none()
        .fill(palette::ALIST_SELECTED)
        .rounding(egui::Rounding { nw: 5.0, ne: 5.0, sw: 0.0, se: 0.0 })
        .inner_margin(egui::Margin::symmetric(10.0, 5.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .size(12.5)
                        .strong()
                        .color(egui::Color32::WHITE),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if done && ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Done").size(11.5).color(egui::Color32::WHITE),
                            )
                            .fill(egui::Color32::from_white_alpha(28))
                            .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_white_alpha(120))),
                        )
                        .clicked()
                    {
                        closed = true;
                    }
                });
            });
        });
    closed
}

/// Frame for PicCraft pop-ups and dialogs that draw their own title bar (see `window_title_bar`).
pub fn window_frame(style: &egui::Style) -> egui::Frame {
    egui::Frame::popup(style)
        .fill(egui::Color32::from_rgb(0xFA, 0xF9, 0xF6))
        .stroke(egui::Stroke::new(1.0_f32, palette::ALIST_SELECTED))
        .rounding(egui::Rounding::same(5.0))
        .inner_margin(egui::Margin::ZERO)
}

/// Pads the body of a pop-up that uses `window_title_bar`.
pub fn window_body<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::none()
        .inner_margin(egui::Margin::same(10.0))
        .show(ui, add)
        .inner
}
