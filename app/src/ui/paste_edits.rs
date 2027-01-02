//! The Paste Edits window: which panels to paste, and how far it is.

use crate::copy_edits::{Change, Copied, Panel, Pasted};
use crate::photo_edit::Edits;
use crate::saved_edits::Saved;
use crate::theme::palette;
use egui::{Align2, Color32, Key, RichText, Vec2};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;

pub struct PasteEdits {
    /// The photos to change.
    pub keys: Vec<String>,
    /// How many of them have edits of their own.
    pub edited: usize,
    /// The photo is open in the Edit panel, which takes the edits.
    pub in_panel: bool,
    /// Some photos are written to, so they still have to be saved.
    pub any_files: bool,
    what: What,
    pub run: Option<Run>,
}

enum What {
    Paste { copied: Copied, used: Vec<(Panel, String)>, ticked: Vec<bool> },
    Undo(Vec<Pasted>),
}

/// Photos being changed on their own thread.
pub struct Run {
    pub rx: Receiver<Changed>,
    pub cancel: Arc<AtomicBool>,
    pub undoing: bool,
    pub done: usize,
    pub pasted: Vec<Pasted>,
    pub same: usize,
    /// Name and reason.
    pub failed: Vec<(String, String)>,
    /// PicCraft was asked to close. It waits for the photo being saved.
    pub quit: bool,
}

pub struct Changed {
    pub photo: crate::model::PhotoItem,
    pub rotation: u8,
    pub result: Result<Option<(Saved, Edits)>, String>,
}

impl PasteEdits {
    pub fn paste(copied: Copied, keys: Vec<String>, edited: usize, any_raw: bool, any_files: bool) -> Self {
        let used = copied.used(any_raw);
        // A crop often suits only the photo it was made for.
        let ticked = used.iter().map(|(panel, _)| *panel != Panel::Shape).collect();
        Self { keys, edited, in_panel: false, any_files, what: What::Paste { copied, used, ticked }, run: None }
    }

    pub fn undo(pasted: Vec<Pasted>) -> Self {
        Self { keys: pasted.iter().map(|p| p.key.clone()).collect(), edited: 0, in_panel: false, any_files: false, what: What::Undo(pasted), run: None }
    }

    /// What to do with each photo.
    pub fn change(&self) -> Change {
        match &self.what {
            What::Paste { copied, used, ticked } => Change::Paste(copied.clone(), used.iter().zip(ticked).filter(|(_, on)| **on).map(|((panel, _), _)| *panel).collect()),
            What::Undo(pasted) => Change::Undo(pasted.clone()),
        }
    }

    /// Returns `true` to start and `false` to close.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<bool> {
        let mut answer = None;
        crate::ui::collage::dim_behind(ctx, "paste_edits_behind");
        let total = self.keys.len();
        egui::Window::new("paste_edits")
            .title_bar(false)
            .frame(crate::theme::window_frame(&ctx.style()))
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_width(440.0);
                if let Some(run) = &self.run {
                    crate::theme::question_title_bar(ui, if run.undoing { "Undo Paste Edits" } else { "Paste Edits" });
                    crate::theme::window_body(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        ui.label(format!("Changing photo {} of {total}", (run.done + 1).min(total)));
                        ui.add(egui::ProgressBar::new(run.done as f32 / total.max(1) as f32).show_percentage());
                        if run.cancel.load(Ordering::Relaxed) {
                            ui.label("Stopping after this photo...");
                        } else if ui.button("Stop").on_hover_text("Photos already changed stay that way.").clicked() {
                            run.cancel.store(true, Ordering::Relaxed);
                        }
                    });
                    return;
                }
                let What::Paste { copied, used, ticked } = &mut self.what else { return };
                crate::theme::question_title_bar(ui, "Paste Edits");
                crate::theme::window_body(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 7.0;
                    let onto = if total == 1 { "1 photo".into() } else { format!("{total} photos") };
                    ui.label(format!("Paste the edits of {} onto {onto}:", copied.name));
                    for ((panel, done), on) in used.iter().zip(ticked.iter_mut()) {
                        ui.checkbox(on, RichText::new(panel.label()).strong());
                        ui.indent(panel.label(), |ui| ui.add(egui::Label::new(RichText::new(done).size(12.0).color(palette::TEXT_MUTED)).wrap()));
                    }
                    let any = ticked.contains(&true);
                    if self.edited > 0 {
                        let who = match (total, self.edited) {
                            (1, _) => "This photo already has edits".to_string(),
                            (_, 1) => format!("1 of the {total} photos already has edits"),
                            (_, n) => format!("{n} of the {total} photos already have edits"),
                        };
                        ui.label(format!("{who}. The panels you tick replace the same panels there. Everything else stays."));
                    }
                    let note = match (self.in_panel, self.any_files) {
                        (true, true) => "The edits go into the Edit panel. Click Save there to keep them.",
                        (true, false) => "The edits go into the Edit panel. Undo there takes them off again.",
                        (false, true) => "JPEG and PNG photos are saved with the new edits, and their originals are kept. The files of all others, such as RAWs, are never changed. File > Undo Paste Edits takes the edits off again.",
                        (false, false) => "The files themselves are not changed. File > Undo Paste Edits takes the edits off again.",
                    };
                    ui.label(RichText::new(note).size(11.5).color(palette::TEXT_MUTED));
                    ui.horizontal(|ui| {
                        let button = |text: RichText| egui::Button::new(text).min_size(Vec2::new(92.0, 28.0));
                        let paste = button(RichText::new("Paste").color(Color32::WHITE)).fill(palette::ALIST_SELECTED);
                        if ui.add_enabled(any, paste).on_disabled_hover_text("Tick what to paste first.").clicked() { answer = Some(true); }
                        if ui.add(button("Cancel".into())).clicked() { answer = Some(false); }
                    });
                    if any && ui.input(|i| i.key_pressed(Key::Enter)) { answer = Some(true); }
                    if ui.input(|i| i.key_pressed(Key::Escape)) { answer = Some(false); }
                });
            });
        answer
    }
}

impl Run {
    /// For the status bar.
    pub fn summary(&self, total: usize) -> String {
        let count = |n: usize| if n == 1 { "1 photo".to_string() } else { format!("{n} photos") };
        let n = self.pasted.len();
        let mut out = if self.undoing { format!("Took the pasted edits off {}.", count(n)) } else { format!("Pasted edits onto {}.", count(n)) };
        if self.same > 0 { out.push_str(&format!(" {} already looked that way.", count(self.same))); }
        if let Some((name, reason)) = self.failed.first() {
            out.push_str(&format!(" {} not changed ({name}: {reason}).", count(self.failed.len())));
        }
        let left = total.saturating_sub(self.done);
        if left > 0 { out.push_str(&format!(" Stopped with {} left.", count(left))); }
        out
    }
}
