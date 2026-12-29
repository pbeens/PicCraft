//! A button that shows a colour and opens a picker for any other.

use egui::color_picker::{color_picker_color32, Alpha};
use egui::style::NumericColorSpace;
use egui::{Color32, Key, Rounding, Sense, Stroke, TextStyle, Ui, Vec2};

/// What the button at the top left of the picker says when pointed at.
fn numbers_hint(now: NumericColorSpace) -> &'static str {
    match now {
        NumericColorSpace::GammaByte => "U8: each color from 0 to 255, as in most photo programs and on the web.\nClick to change to F, from 0 to 1.",
        NumericColorSpace::Linear => "F: each color from 0 to 1, measured as amounts of light.\nClick to change to U8, from 0 to 255.",
    }
}

/// Returns whether to pick the colour from the photo, which `from_photo` offers.
pub fn color_button(ui: &mut Ui, color: &mut [u8; 3], from_photo: bool) -> bool {
    let id = ui.auto_id_with("color_popup");
    let mut pick = false;
    let (rect, button) = ui.allocate_exact_size(Vec2::new(40.0, 20.0), Sense::click());
    let edge = Color32::from_gray(if button.hovered() { 0x50 } else { 0x90 });
    ui.painter().rect(rect.shrink(1.0), Rounding::same(3.0), Color32::from_rgb(color[0], color[1], color[2]), Stroke::new(1.0_f32, edge));
    let button = button.on_hover_text(if from_photo { "Choose any color, or pick one from the photo" } else { "Choose any color" });
    if button.clicked() { ui.memory_mut(|m| m.toggle_popup(id)); }
    if !ui.memory(|m| m.is_popup_open(id)) { return false; }

    let area = egui::Area::new(id).kind(egui::UiKind::Picker).order(egui::Order::Foreground).fixed_pos(button.rect.max).show(ui.ctx(), |ui| {
        ui.spacing_mut().slider_width = 275.0;
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            if from_photo {
                pick = ui.button("Pick from the Photo").on_hover_text("Then click the color you want on the photo").clicked();
            }
            let corner = ui.cursor().min;
            let mut now = Color32::from_rgb(color[0], color[1], color[2]);
            if color_picker_color32(ui, &mut now, Alpha::Opaque) { *color = [now.r(), now.g(), now.b()]; }

            // The picker's own U8/F button doesn't say what a click does, so this one lies over it.
            let space = ui.ctx().style().visuals.numeric_color_space;
            let words = ui.painter().layout_no_wrap(space.to_string(), TextStyle::Button.resolve(ui.style()), Color32::BLACK).size();
            let size = (words + 2.0 * ui.spacing().button_padding).max(Vec2::new(0.0, ui.spacing().interact_size.y));
            let over = ui.interact(egui::Rect::from_min_size(corner, size), id.with("numbers"), Sense::click());
            if over.on_hover_text(numbers_hint(space)).clicked() {
                let other = if space == NumericColorSpace::Linear { NumericColorSpace::GammaByte } else { NumericColorSpace::Linear };
                ui.ctx().all_styles_mut(|s| s.visuals.numeric_color_space = other);
            }
        });
    }).response;
    let away = !button.clicked() && (ui.input(|i| i.key_pressed(Key::Escape)) || area.clicked_elsewhere());
    if pick || away { ui.memory_mut(|m| m.close_popup()); }
    pick
}
