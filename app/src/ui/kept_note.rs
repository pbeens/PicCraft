//! A small message after leaving a photo that was edited but isn't written to, such as a RAW.

use crate::theme::palette;
use egui::{Align2, RichText, Vec2};

pub const KEPT_IN: &str = "are kept in PicCraft.";
pub const EXPORT: &str = "Export...";
pub const NEVER: &str = "Don't show this again";
/// How long it stays, in seconds. It waits while the pointer is on it.
pub const STAYS: f64 = 10.0;

pub struct KeptNote {
    pub key: String,
    pub name: String,
    /// When it goes. Set when it is first drawn.
    until: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Export,
    Never,
    Gone,
}

impl KeptNote {
    pub fn new(key: String, name: String) -> Self {
        Self { key, name, until: None }
    }

    /// Draws it `above` the bottom of the window.
    pub fn show(&mut self, ctx: &egui::Context, above: f32) -> Option<Answer> {
        let now = ctx.input(|i| i.time);
        let mut answer = None;
        let area = egui::Area::new(egui::Id::new("kept_note"))
            .order(egui::Order::Middle)
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -above))
            .show(ctx, |ui| {
                crate::theme::window_frame(ui.style()).inner_margin(12.0).show(ui, |ui| {
                    ui.set_width(440.0);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.add(egui::Label::new(RichText::new(format!("Your edits to {} {KEPT_IN}", self.name)).strong()).wrap());
                    ui.add(egui::Label::new(RichText::new("The file itself isn't changed. To use the edited photo elsewhere, export it.").color(palette::TEXT_MUTED)).wrap());
                    ui.horizontal(|ui| {
                        if ui.button(EXPORT).clicked() { answer = Some(Answer::Export); }
                        if ui.button(NEVER).clicked() { answer = Some(Answer::Never); }
                    });
                });
            });
        let over = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|at| area.response.rect.contains(at));
        let until = *self.until.get_or_insert(now + STAYS);
        if over { self.until = Some(until.max(now + 2.0)); }
        else if now >= until { return answer.or(Some(Answer::Gone)); }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((until - now).clamp(0.05, STAYS)));
        answer
    }
}
