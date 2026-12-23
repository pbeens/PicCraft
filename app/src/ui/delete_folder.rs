//! The window that asks before a folder goes to the Recycle Bin or Trash, and the work behind it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, Vec2};

use crate::model::{canonical_folder_key, canonical_key_is_within, normalize_folder_key};
use crate::platform;
use crate::theme::palette;

/// What is inside the folder, as far as it has been counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Contents {
    photos: usize,
    other_files: usize,
    folders: usize,
    total_bytes: u64,
    counted: bool,
}

impl Contents {
    fn size_text(bytes: u64) -> String {
        const KB: f64 = 1024.0;
        const MB: f64 = 1024.0 * KB;
        const GB: f64 = 1024.0 * MB;
        match bytes {
            0..=1023 => format!("{} bytes", bytes),
            b if (b as f64) < MB => format!("{:.1} KB ({} bytes)", b as f64 / KB, b),
            b if (b as f64) < GB => format!("{:.1} MB ({} bytes)", b as f64 / MB, b),
            b => format!("{:.2} GB ({} bytes)", b as f64 / GB, b),
        }
    }

    /// `3 photos, 1 other file and 2 subfolders`.
    fn describe(&self) -> String {
        let count = |n: usize, one: &str| match n {
            1 => format!("1 {one}"),
            n => format!("{n} {one}s"),
        };
        if *self == (Contents { counted: true, ..Default::default() }) {
            return "The folder is empty.".to_string();
        }
        let text = format!(
            "{}, {} and {}",
            count(self.photos, "photo"),
            count(self.other_files, "other file"),
            count(self.folders, "subfolder")
        );
        if self.counted {
            format!("Inside: {text}.")
        } else {
            format!("Counting what is inside: {text} so far...")
        }
    }
}

/// Counts what is in `root`, telling `report` now and then, until `stop` is set.
fn count_contents(root: &Path, stop: &AtomicBool, mut report: impl FnMut(Contents)) {
    let mut found = Contents::default();
    for (i, entry) in walkdir::WalkDir::new(root).min_depth(1).into_iter().flatten().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        if entry.file_type().is_dir() {
            found.folders += 1;
        } else {
            found.total_bytes = found.total_bytes.saturating_add(
                entry.metadata().map(|m| m.len()).unwrap_or(0),
            );
            if crate::scanner::is_supported_image(entry.path()) {
                found.photos += 1;
            } else if entry.file_name() != crate::tags::SIDECAR_FILENAME {
                found.other_files += 1;
            }
        }
        if i % 500 == 499 {
            report(found);
        }
    }
    found.counted = true;
    report(found);
}

/// Why `folder` must not be deleted, if it is one the computer or PicCraft needs.
fn refusal(folder: &Path) -> Option<String> {
    if folder.parent().is_none() || folder.file_name().is_none() {
        return Some("PicCraft can't delete a whole drive.".to_string());
    }
    if !folder.is_dir() {
        return Some("This folder is no longer there. To update the list, right-click the folder it was in and choose Rescan Folder.".to_string());
    }
    let mut needed: Vec<PathBuf> = Vec::new();
    if let Some(dirs) = directories::UserDirs::new() {
        needed.push(dirs.home_dir().to_path_buf());
        let standard = [
            dirs.picture_dir(),
            dirs.desktop_dir(),
            dirs.document_dir(),
            dirs.download_dir(),
            dirs.video_dir(),
            dirs.audio_dir(),
        ];
        needed.extend(standard.into_iter().flatten().map(Path::to_path_buf));
    }
    if let Some(dirs) = directories::ProjectDirs::from("com", "PicCraft", "PicCraft") {
        needed.extend([dirs.config_dir().to_path_buf(), dirs.cache_dir().to_path_buf()]);
    }
    needed.extend(std::env::var_os("SystemRoot").map(PathBuf::from));
    needed.extend(std::env::current_exe().ok());
    holds_any(folder, &needed)
        .then(|| "The computer or PicCraft needs this folder, so PicCraft won't delete it.".to_string())
}

/// Whether `folder` is one of `needed`, or has one of them somewhere inside it.
fn holds_any(folder: &Path, needed: &[PathBuf]) -> bool {
    let canon = |p: &Path| canonical_folder_key(&normalize_folder_key(p));
    let folder = canon(folder);
    needed.iter().any(|p| canonical_key_is_within(&canon(p), &folder))
}

enum Stage {
    /// The folder must not be deleted, for this reason.
    Refused(String),
    Asking,
    Deleting(Receiver<Result<(), String>>),
    Failed(String),
}

/// What the window wants done.
pub enum Outcome {
    /// Nothing yet.
    Waiting,
    /// "Move to the Recycle Bin" was clicked: call `start` when ready.
    Confirmed,
    /// The folder is gone from its place.
    Deleted,
    /// The window was closed.
    Closed,
}

pub struct DeleteFolder {
    pub path: PathBuf,
    /// Whether this folder, or one inside it, is in the Watch List.
    watched: bool,
    contents: Arc<Mutex<Contents>>,
    stop_counting: Arc<AtomicBool>,
    stage: Stage,
}

impl Drop for DeleteFolder {
    fn drop(&mut self) {
        self.stop_counting.store(true, Ordering::Relaxed);
    }
}

impl DeleteFolder {
    /// Opens the window and starts counting what is in the folder, or says why it can't be deleted.
    pub fn open(path: PathBuf, watched: bool, ctx: &egui::Context) -> Self {
        let contents = Arc::new(Mutex::new(Contents::default()));
        let stop_counting = Arc::new(AtomicBool::new(false));
        if let Some(reason) = refusal(&path) {
            return Self { path, watched, contents, stop_counting, stage: Stage::Refused(reason) };
        }
        let (shared, stop, root, repaint) =
            (Arc::clone(&contents), Arc::clone(&stop_counting), path.clone(), ctx.clone());
        std::thread::spawn(move || {
            count_contents(&root, &stop, |found| {
                if let Ok(mut c) = shared.lock() {
                    *c = found;
                }
                repaint.request_repaint();
            })
        });
        Self { path, watched, contents, stop_counting, stage: Stage::Asking }
    }

    pub fn is_deleting(&self) -> bool {
        matches!(self.stage, Stage::Deleting(_))
    }

    pub fn has_failed(&self) -> bool {
        matches!(self.stage, Stage::Failed(_))
    }

    /// Moves the folder to the Recycle Bin or Trash in the background.
    pub fn start(&mut self, ctx: &egui::Context) {
        self.stop_counting.store(true, Ordering::Relaxed);
        let (tx, rx) = std::sync::mpsc::channel();
        let (path, repaint) = (self.path.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(platform::move_folder_to_trash(&path));
            repaint.request_repaint();
        });
        self.stage = Stage::Deleting(rx);
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome {
        if let Stage::Deleting(rx) = &self.stage {
            match rx.try_recv() {
                Ok(Ok(())) => return Outcome::Deleted,
                Ok(Err(e)) => self.stage = Stage::Failed(e),
                Err(TryRecvError::Disconnected) => {
                    self.stage = Stage::Failed("The folder could not be moved.".to_string())
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        let bin = platform::trash_name();
        let name = self.path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let mut outcome = Outcome::Waiting;
        egui::Window::new("Delete Folder")
            .title_bar(false)
            .frame(crate::theme::window_frame(&ctx.style()))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                if crate::theme::window_title_bar(ui, "Delete Folder") && !self.is_deleting() {
                    outcome = Outcome::Closed;
                }
                crate::theme::window_body(ui, |ui| {
                    ui.set_width(430.0);
                    if let Stage::Refused(reason) = &self.stage {
                        ui.label(egui::RichText::new(self.path.display().to_string()).strong());
                        ui.add_space(4.0);
                        ui.label(reason);
                        ui.add_space(10.0);
                        if ui.button("Close").clicked() {
                            outcome = Outcome::Closed;
                        }
                        return;
                    }
                    let heading = format!("Move \u{201c}{name}\u{201d} and everything in it to the {bin}?");
                    ui.label(egui::RichText::new(heading).size(13.5).strong().color(palette::TEXT_PRIMARY));
                    ui.add_space(4.0);
                    let full = egui::RichText::new(self.path.display().to_string()).size(12.0);
                    ui.add(egui::Label::new(full.color(palette::TEXT_MUTED)).wrap());
                    ui.add_space(6.0);
                    let found = self.contents.lock().map(|c| *c).unwrap_or_default();
                    if !self.is_deleting() {
                        ui.label(found.describe());
                        ui.label(format!("Total size: {}.", Contents::size_text(found.total_bytes)));
                    }
                    if found.other_files > 0 {
                        ui.label("The other files go too, including any that PicCraft doesn't show.");
                    }
                    if self.watched {
                        ui.label("It will also be taken off the Watch List.");
                    }
                    ui.add_space(4.0);
                    ui.label(format!("You can restore the folder from the {bin} later."));
                    if let Stage::Failed(reason) = &self.stage {
                        ui.add_space(6.0);
                        ui.colored_label(Color32::from_rgb(0xA6, 0x3A, 0x33), reason);
                    }
                    ui.add_space(10.0);
                    if self.is_deleting() {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(format!("Moving the folder to the {bin}..."));
                        });
                        return;
                    }
                    ui.horizontal(|ui| {
                        let label = egui::RichText::new(format!("Move to {bin}")).color(Color32::WHITE);
                        if ui.add(egui::Button::new(label).fill(Color32::from_rgb(0xB8, 0x3D, 0x35))).clicked() {
                            outcome = Outcome::Confirmed;
                        }
                        if ui.button("Cancel").clicked() {
                            outcome = Outcome::Closed;
                        }
                    });
                });
            });
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("piccraft_{name}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn counts_photos_other_files_and_subfolders() {
        let root = temp("delete_count");
        std::fs::create_dir_all(root.join("Trip/Day 1")).unwrap();
        for file in ["a.jpg", "Trip/b.png", "Trip/Day 1/notes.txt", "Trip/.piccraft.json"] {
            std::fs::write(root.join(file), b"x").unwrap();
        }
        let mut last = Contents::default();
        count_contents(&root, &AtomicBool::new(false), |c| last = c);
        assert_eq!(last, Contents { photos: 2, other_files: 1, folders: 2, total_bytes: 4, counted: true });
        assert_eq!(last.describe(), "Inside: 2 photos, 1 other file and 2 subfolders.");
        assert_eq!(Contents::size_text(last.total_bytes), "4 bytes");

        let mut reports = 0;
        count_contents(&root, &AtomicBool::new(true), |_| reports += 1);
        assert_eq!(reports, 0, "closing the window stops the count");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn folders_the_computer_needs_are_refused() {
        let root = temp("delete_refuse");
        assert_eq!(refusal(&root), None, "an ordinary folder can go");
        assert!(refusal(&root.join("missing")).is_some());
        let drive = root.ancestors().last().unwrap();
        assert!(refusal(drive).is_some(), "a whole drive can't");
        let home = directories::UserDirs::new().unwrap().home_dir().to_path_buf();
        assert!(refusal(&home).is_some());
        assert!(refusal(home.parent().unwrap()).is_some(), "nor the folder holding the home folder");

        let needed = [root.join("Pictures")];
        assert!(holds_any(&root, &needed));
        assert!(holds_any(&root.join("Pictures"), &needed));
        assert!(!holds_any(&root.join("Pictures/2024"), &needed), "a folder inside Pictures can go");
        assert!(!holds_any(&root.join("Pict"), &needed), "a similar name is another folder");
        let _ = std::fs::remove_dir_all(&root);
    }
}
