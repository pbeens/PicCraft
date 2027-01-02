//! Asks what to do with a NEF after PicCraft made a DNG of it.

use crate::model::{ConvertedNef, PhotoItem};
use crate::theme::palette;
use egui::{Align2, Color32, Key, RichText, Vec2};

pub const TITLE: &str = "Keep the NEF?";
pub const ALWAYS: &str = "Do this every time, without asking";

pub struct NefAfter {
    pub nef: PhotoItem,
    pub dng: String,
    pub choice: ConvertedNef,
    pub always: bool,
    /// Virtual versions of the NEF, which can't be shown without it.
    pub versions: usize,
}

pub enum Answer {
    /// Do what was chosen.
    Done,
    /// The window was closed: nothing happens to the NEF, and nothing is remembered.
    Closed,
}

impl NefAfter {
    pub fn show(&mut self, ctx: &egui::Context) -> Option<Answer> {
        let mut answer = None;
        crate::ui::collage::dim_behind(ctx, "nef_after_behind");
        egui::Window::new("nef_after")
            .title_bar(false)
            .frame(crate::theme::window_frame(&ctx.style()))
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_width(430.0);
                crate::theme::question_title_bar(ui, TITLE);
                crate::theme::window_body(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.label(format!("You are now working on {}. What should happen to {}?", self.dng, self.nef.filename));
                    for choice in ConvertedNef::ALL {
                        ui.radio_value(&mut self.choice, choice, choice.label());
                    }
                    let note = |ui: &mut egui::Ui, text: String| { ui.add(egui::Label::new(RichText::new(text).size(11.5).color(palette::TEXT_MUTED)).wrap()); };
                    note(ui, match self.choice {
                        ConvertedNef::Keep => "Both files stay in PicCraft, as separate photos.".into(),
                        ConvertedNef::PicCraftFolder => "It leaves PicCraft's list, but stays on your drive in the hidden .PicCraft folder beside the photo. This saves no space.".into(),
                        ConvertedNef::Trash => format!("This frees {:.1} MB once the {} is emptied.", self.nef.file_size as f64 / 1e6, crate::platform::trash_name()),
                    });
                    if self.versions > 0 && self.choice != ConvertedNef::Keep {
                        ui.label(RichText::new(format!("{} of this NEF will no longer be listed.", if self.versions == 1 { "The virtual version".to_string() } else { format!("The {} virtual versions", self.versions) })).color(Color32::from_rgb(0xB0, 0x20, 0x20)));
                    }
                    ui.checkbox(&mut self.always, ALWAYS).on_hover_text("You can change this in Tools > RAW Settings");
                    let button = egui::Button::new(RichText::new("OK").color(Color32::WHITE)).min_size(Vec2::new(92.0, 28.0)).fill(palette::ALIST_SELECTED);
                    if ui.add(button).clicked() { answer = Some(Answer::Done); }
                });
            });
        if ctx.input(|i| i.key_pressed(Key::Escape)) { return Some(Answer::Closed); }
        if ctx.input(|i| i.key_pressed(Key::Enter)) { return Some(Answer::Done); }
        answer
    }
}
