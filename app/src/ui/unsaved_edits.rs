//! Asks what to do with edits that aren't saved, when the person goes to another photo, closes the
//! Edit panel or closes PicCraft.

use crate::theme::palette;
use egui::{Align2, Color32, Key, RichText, Vec2};

pub enum Answer {
    Save,
    DontSave,
    Cancel,
}

pub struct Question<'a> {
    pub name: &'a str,
    pub saving: bool,
    pub can_save: bool,
    /// The photo can be gone back to.
    pub can_cancel: bool,
    /// Why the last try failed.
    pub problem: Option<&'a str>,
    /// Another program changed the photo while it was being edited.
    pub changed: bool,
    /// Nothing is being left, so the edits can simply stay open.
    pub staying: bool,
}

impl Question<'_> {
    pub fn show(&self, ctx: &egui::Context) -> Option<Answer> {
        let mut answer = None;
        crate::ui::collage::dim_behind(ctx, "unsaved_edits_behind");
        egui::Window::new("unsaved_edits")
            .title_bar(false)
            .frame(crate::theme::window_frame(&ctx.style()))
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_width(400.0);
                let title = if self.saving { "Saving" } else if self.changed { "Replace the Changed Photo?" } else { "Save Your Edits?" };
                crate::theme::question_title_bar(ui, title);
                crate::theme::window_body(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    if self.saving {
                        ui.horizontal(|ui| { ui.spinner(); ui.label(format!("Saving {}...", self.name)); });
                        return;
                    }
                    if self.changed {
                        ui.label(format!("Another program changed {} while you were editing it. If you replace it, that version is kept in the hidden .PicCraft folder.", self.name));
                    } else {
                        if let Some(problem) = self.problem { ui.label(RichText::new(problem).color(Color32::from_rgb(0xB0, 0x20, 0x20))); }
                        ui.label(format!("Your edits to {} are not saved.", self.name));
                        if !self.can_save { ui.label("A newer version of PicCraft edited this photo, so this one can't save it."); }
                    }
                    ui.horizontal(|ui| {
                        let words = RichText::new(if self.changed { "Replace" } else { "Save" }).color(Color32::WHITE);
                        let button = |text: egui::WidgetText| egui::Button::new(text).min_size(Vec2::new(92.0, 28.0));
                        if ui.add_enabled(self.can_save, button(words.into()).fill(palette::ALIST_SELECTED)).clicked() { answer = Some(Answer::Save); }
                        if !self.staying && ui.add(button("Don't Save".into())).clicked() { answer = Some(Answer::DontSave); }
                        if self.can_cancel && ui.add(button("Cancel".into())).clicked() { answer = Some(Answer::Cancel); }
                    });
                });
            });
        if self.saving { return None; }
        if self.can_cancel && ctx.input(|i| i.key_pressed(Key::Escape)) { return Some(Answer::Cancel); }
        if self.can_save && !self.changed && ctx.input(|i| i.key_pressed(Key::Enter)) { return Some(Answer::Save); }
        answer
    }
}
