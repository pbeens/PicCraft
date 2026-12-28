//! The "Change Cache Location" window (Tools → Cache Maintenance).

use crate::cache_location;
use crate::theme::{window_body, window_frame, window_title_bar};
use egui::{Context, Vec2};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;

/// A move running off the UI thread.
pub struct MoveWork {
    pub rx: Receiver<Result<u64, String>>,
    pub done: Arc<AtomicU64>,
    pub total: Arc<AtomicU64>,
}

#[derive(Default)]
pub struct CacheLocationDialog {
    /// The folder the cache will use, once one is chosen. `None` with `use_default` off means
    /// nothing is chosen yet.
    pub target: Option<PathBuf>,
    pub use_default: bool,
    pub move_existing: bool,
    pub error: Option<String>,
    pub work: Option<MoveWork>,
}

impl CacheLocationDialog {
    pub fn new() -> Self {
        Self {
            move_existing: true,
            ..Self::default()
        }
    }

    /// The location the dialog currently asks for, if any.
    pub fn wanted(&self, default_dir: Option<&Path>) -> Option<PathBuf> {
        if self.use_default {
            default_dir.map(Path::to_path_buf)
        } else {
            self.target.clone()
        }
    }
}

pub enum Action {
    None,
    Close,
    Apply,
}

pub fn show(
    ctx: &Context,
    state: &mut CacheLocationDialog,
    current: Option<&Path>,
    default_dir: Option<&Path>,
) -> Action {
    let mut action = Action::None;
    let mut open = true;
    egui::Window::new("Change Cache Location")
        .title_bar(false)
        .frame(window_frame(&ctx.style()))
        .collapsible(false)
        .resizable(false)
        .default_width(520.0)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            if window_title_bar(ui, "Change Cache Location") && state.work.is_none() {
                open = false;
            }
            window_body(ui, |ui| {
                ui.label(
                    "The cache holds the small thumbnails and previews PicCraft makes so photos \
                     appear quickly. It can be large, so you may want it on a bigger drive.",
                );
                ui.add_space(6.0);
                let cur = current
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "(none)".into());
                ui.label(format!("Now: {cur}"));
                if let Some(work) = &state.work {
                    let total = work.total.load(Ordering::Acquire).max(1);
                    let done = work.done.load(Ordering::Acquire);
                    ui.add_space(8.0);
                    ui.add(
                        egui::ProgressBar::new(done as f32 / total as f32)
                            .text(format!("Moving the cache… {} of {} MB", done >> 20, total >> 20)),
                    );
                    ui.label("Please wait. The old cache is removed only after everything is copied.");
                    return;
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Choose Folder…").clicked() {
                        if let Some(picked) = crate::freeze_log::while_waiting(|| {
                            crate::file_dialog::new()
                                .set_title("Choose where PicCraft keeps its cache")
                                .pick_folder()
                        })
                        {
                            state.target = Some(cache_location::target_for_pick(&picked));
                            state.use_default = false;
                            state.error = None;
                        }
                    }
                    if ui
                        .add_enabled(default_dir.is_some(), egui::Button::new("Use the Default Location"))
                        .clicked()
                    {
                        state.use_default = true;
                        state.target = None;
                        state.error = None;
                    }
                });
                if let Some(want) = state.wanted(default_dir) {
                    ui.label(format!(
                        "New: {}{}",
                        want.display(),
                        if state.use_default { "  (default)" } else { "" }
                    ));
                }
                ui.add_space(4.0);
                ui.checkbox(&mut state.move_existing, "Move the existing cache to the new location");
                ui.label(
                    egui::RichText::new(if state.move_existing {
                        "Nothing needs to be rebuilt. The old files are removed after they are copied."
                    } else {
                        "The old files stay where they are, and PicCraft rebuilds the cache as you browse."
                    })
                    .size(11.5)
                    .color(crate::theme::palette::TEXT_MUTED),
                );
                if let Some(err) = &state.error {
                    ui.add_space(4.0);
                    ui.colored_label(egui::Color32::from_rgb(0xC0, 0x45, 0x3A), err);
                }
                ui.add_space(8.0);
                let width = ui.available_width();
                ui.allocate_ui_with_layout(Vec2::new(width, 26.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        open = false;
                    }
                    let ready = state.wanted(default_dir).is_some();
                    if ui.add_enabled(ready, egui::Button::new("Apply")).clicked() {
                        action = Action::Apply;
                    }
                });
            });
        });
    if !open {
        action = Action::Close;
    }
    action
}
