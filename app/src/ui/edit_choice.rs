//! Asks which file of a RAW/JPEG pair to edit.

use crate::theme::palette;
use egui::{Align2, Color32, Key, RichText, Vec2};

pub struct EditChoice {
    /// The JPEG, which stands for the pair.
    pub key: String,
    pub jpeg: String,
    pub raw: String,
    /// The RAW is the one on screen.
    pub raw_shown: bool,
}

pub enum Chosen {
    Jpeg,
    Raw,
    Neither,
}

impl EditChoice {
    pub fn show(&self, ctx: &egui::Context) -> Option<Chosen> {
        let mut answer = None;
        crate::ui::collage::dim_behind(ctx, "edit_choice_behind");
        egui::Window::new("edit_choice")
            .title_bar(false)
            .frame(crate::theme::window_frame(&ctx.style()))
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_width(360.0);
                if crate::theme::window_title_bar(ui, "Edit the JPEG or the RAW?") { answer = Some(Chosen::Neither); }
                crate::theme::window_body(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 7.0;
                    for (chosen, label, name, raw) in [(Chosen::Jpeg, "Edit the JPEG  (J)", &self.jpeg, false), (Chosen::Raw, "Edit the RAW  (R)", &self.raw, true)] {
                        let shown = self.raw_shown == raw;
                        let text = RichText::new(label);
                        let button = if shown { egui::Button::new(text.color(Color32::WHITE)).fill(palette::ALIST_SELECTED) } else { egui::Button::new(text) };
                        ui.horizontal(|ui| {
                            if ui.add(button.min_size(Vec2::new(140.0, 28.0))).clicked() { answer = Some(chosen); }
                            ui.add(egui::Label::new(name).truncate());
                        });
                    }
                    ui.label(RichText::new("Enter takes the one on screen, in blue. An edited copy of a RAW is exported as a JPEG.").size(11.5).color(palette::TEXT_MUTED));
                });
            });
        let key = |k: Key| ctx.input(|i| i.key_pressed(k));
        if key(Key::Escape) { return Some(Chosen::Neither); }
        if key(Key::J) { return Some(Chosen::Jpeg); }
        if key(Key::R) { return Some(Chosen::Raw); }
        if key(Key::Enter) { return Some(if self.raw_shown { Chosen::Raw } else { Chosen::Jpeg }); }
        answer
    }
}
