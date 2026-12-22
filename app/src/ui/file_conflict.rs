//! Asks which to keep when PicCraft's caption, stars or flag and the file's were both changed.

use eframe::egui::{self, Color32, Rounding, Vec2};

use crate::file_meta::Value;
use crate::tags::PhotoFlag;
use crate::theme::palette;

pub struct FileConflict {
    pub key: String,
    pub name: String,
    pub piccraft: Value,
    pub file: Value,
}

pub enum ConflictAnswer {
    Waiting,
    KeepPicCraft,
    UseFile,
    Later,
}

fn shown(value: &Value) -> String {
    match value {
        Value::Caption(text) if text.is_empty() => "(removed)".to_string(),
        Value::Caption(text) => text.clone(),
        Value::Rating(0) => "No stars".to_string(),
        Value::Rating(1) => "1 star".to_string(),
        Value::Rating(n) => format!("{n} stars"),
        Value::Flag(PhotoFlag::None) => "Not flagged".to_string(),
        Value::Flag(PhotoFlag::Picked) => "Picked".to_string(),
        Value::Flag(PhotoFlag::Rejected) => "Rejected".to_string(),
    }
}

/// Shows the first of `waiting` questions. `always` holds the tick box.
pub fn show(
    ctx: &egui::Context,
    conflict: &FileConflict,
    waiting: usize,
    always: &mut bool,
) -> ConflictAnswer {
    let mut answer = ConflictAnswer::Waiting;
    egui::Window::new("file_conflict")
        .title_bar(false)
        .frame(crate::theme::window_frame(&ctx.style()))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            let (question, what) = match conflict.file {
                Value::Caption(_) => ("Which caption?", "caption"),
                Value::Rating(_) => ("Which star rating?", "star rating"),
                Value::Flag(_) => ("Pick or Reject?", "flag"),
            };
            let title = match waiting {
                1 => question.to_string(),
                n => format!("{question} ({n} to decide)"),
            };
            if crate::theme::window_title_bar(ui, &title) {
                answer = ConflictAnswer::Later;
            }
            crate::theme::window_body(ui, |ui| {
                ui.set_width(440.0);
                ui.label(format!(
                    "{} has one {what} in PicCraft and a different one saved by another program.",
                    conflict.name
                ));
                for (heading, value) in
                    [("In PicCraft", &conflict.piccraft), ("From the file", &conflict.file)]
                {
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(heading).size(11.5).color(palette::TEXT_MUTED));
                    egui::ScrollArea::vertical().id_salt(heading).max_height(80.0).show(ui, |ui| {
                        ui.label(shown(value));
                    });
                }
                ui.add_space(10.0);
                ui.checkbox(always, "Always do this for captions, stars and flags")
                    .on_hover_text("You can change this later under Tools > When Files Differ.");
                ui.add_space(6.0);
                let row = Vec2::new(ui.available_width(), 24.0);
                let right_to_left = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, right_to_left, |ui| {
                    let button = |text: &str| {
                        egui::Button::new(egui::RichText::new(text).color(Color32::WHITE))
                            .fill(palette::ALIST_SELECTED)
                            .rounding(Rounding::same(4.0))
                    };
                    if ui.add(button("Use the file's")).clicked() {
                        answer = ConflictAnswer::UseFile;
                    }
                    if ui.add(button("Keep PicCraft's")).clicked() {
                        answer = ConflictAnswer::KeepPicCraft;
                    }
                    if ui.button("Decide later").clicked() {
                        answer = ConflictAnswer::Later;
                    }
                });
            });
        });
    answer
}
