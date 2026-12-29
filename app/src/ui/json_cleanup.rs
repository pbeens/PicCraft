//! Tools > Clean Up .piccraft.json Files: removes the entries for photos that are no longer in
//! their folder, and the file itself when nothing is left in it. It looks first, shows what it
//! found, and changes nothing until asked.
//!
//! A `.piccraft.json` can also be a copy kept as a backup, or belong to photos moved by another
//! program. Where a photo of the same name is elsewhere in the library, the folder starts
//! unticked.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;

use eframe::egui::{self, Color32, Rounding, Vec2};
use serde_json::Value;

use crate::tags::{CURRENT_SIDECAR_VERSION, SIDECAR_FILENAME};
use crate::theme::palette;

/// One `.piccraft.json` with entries for photos that are gone.
pub struct Stale {
    pub folder: PathBuf,
    pub names: Vec<String>,
    /// How many of them have a photo of the same name somewhere else in the library, and one of
    /// those folders.
    pub elsewhere: Option<(usize, PathBuf)>,
    /// Ticked for removal.
    pub selected: bool,
}

/// Where the library has photos of each file name, the names in lower case.
pub type LibraryNames = HashMap<String, PathBuf>;

/// How far a search has got, in parts of the watched folders.
#[derive(Default)]
pub struct Progress {
    done: AtomicUsize,
    total: AtomicUsize,
}

/// The entries in `folder`'s file whose photo is gone. `None` when there is nothing to remove,
/// or the file can't be read or was written by a newer PicCraft, which leaves it alone.
fn stale_in(folder: &Path) -> Option<(Value, Vec<String>)> {
    let text = fs::read_to_string(folder.join(SIDECAR_FILENAME)).ok()?;
    let json: Value = serde_json::from_str(&text).ok()?;
    let version = json.get("version").and_then(Value::as_u64).unwrap_or(0);
    if version > u64::from(CURRENT_SIDECAR_VERSION) {
        return None;
    }
    let names: Vec<String> = json
        .get("photos")?
        .as_object()?
        .iter()
        // Only a photo known to be gone: a file that can't be checked is kept. A virtual version
        // has no file of its own, and goes when its photo has gone.
        .filter(|(name, entry)| {
            let file = entry.get(crate::versions::ENTRY_FIELD).and_then(Value::as_str).unwrap_or(name);
            matches!(folder.join(file).try_exists(), Ok(false))
        })
        .map(|(name, _)| name.clone())
        .collect();
    (!names.is_empty()).then_some((json, names))
}

/// The `.piccraft.json` files to look for, in parts that can be counted: each watched folder's
/// own file, and each of its subfolders with everything under it.
fn parts(roots: &[PathBuf]) -> Vec<(PathBuf, usize)> {
    let mut parts = Vec::new();
    for root in roots {
        parts.push((root.clone(), 1));
        let Ok(children) = fs::read_dir(root) else {
            continue;
        };
        parts.extend(
            children
                .flatten()
                .filter(|c| c.file_type().is_ok_and(|t| t.is_dir()))
                .map(|c| (c.path(), usize::MAX)),
        );
    }
    parts
}

/// Looks through every folder under `roots`.
pub fn find(roots: &[PathBuf], library: &LibraryNames, progress: &Progress) -> Vec<Stale> {
    let parts = parts(roots);
    progress.total.store(parts.len(), Ordering::Relaxed);
    let mut found = Vec::new();
    for (start, depth) in parts {
        for entry in walkdir::WalkDir::new(start).max_depth(depth).into_iter().flatten() {
            if !entry.file_type().is_file() || entry.file_name() != SIDECAR_FILENAME {
                continue;
            }
            let Some(folder) = entry.path().parent().map(Path::to_path_buf) else {
                continue;
            };
            let Some((_, names)) = stale_in(&folder) else {
                continue;
            };
            let mut others = names
                .iter()
                .filter_map(|name| library.get(&name.to_lowercase()))
                .filter(|other| **other != folder);
            let elsewhere = others.next().map(|first| (1 + others.count(), first.clone()));
            let selected = elsewhere.is_none();
            found.push(Stale { folder, names, elsewhere, selected });
        }
        progress.done.fetch_add(1, Ordering::Relaxed);
    }
    // Watched folders can sit inside one another.
    found.sort_by(|a, b| a.folder.cmp(&b.folder));
    found.dedup_by(|a, b| a.folder == b.folder);
    found
}

/// Removes those entries, checking each file again first. The file as it was goes to the Trash /
/// Recycle Bin, so it can be got back. Returns how many entries went, how many files were left
/// with nothing to keep, and the first thing that went wrong.
pub fn remove(found: &[Stale]) -> (usize, usize, Option<String>) {
    remove_with(found, |path| {
        let moved = crate::platform::move_files_to_trash(&[path.to_path_buf()], |_| {});
        moved.into_iter().collect()
    })
}

fn remove_with(
    found: &[Stale],
    discard: impl Fn(&Path) -> Result<(), String>,
) -> (usize, usize, Option<String>) {
    let (mut entries, mut files, mut problem) = (0, 0, None);
    for stale in found.iter().filter(|s| s.selected) {
        let Some((mut json, names)) = stale_in(&stale.folder) else {
            continue;
        };
        let Some(object) = json.as_object_mut() else {
            continue;
        };
        if let Some(photos) = object.get_mut("photos").and_then(Value::as_object_mut) {
            for name in &names {
                photos.remove(name);
            }
        }
        // Delete the file only when nothing but the version number and empty parts remain.
        let empty = object.iter().all(|(key, value)| {
            key == "version" || value.as_object().is_some_and(serde_json::Map::is_empty)
        });
        let path = stale.folder.join(SIDECAR_FILENAME);
        // Prepare the new text first, so that nothing is moved unless it can be replaced.
        let result = (|| {
            let text = serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?;
            discard(&path)?;
            if empty {
                return Ok(());
            }
            craft_atomic::atomic_write(&path, text.as_bytes()).map_err(|e| e.to_string())
        })();
        match result {
            Ok(()) => {
                entries += names.len();
                files += usize::from(empty);
            }
            Err(error) => {
                problem.get_or_insert(format!("{}: {error}", path.display()));
            }
        }
    }
    (entries, files, problem)
}

enum State {
    Looking(Receiver<Vec<Stale>>),
    Found(Vec<Stale>),
    Done(String),
}

pub struct JsonCleanup {
    state: State,
    progress: Arc<Progress>,
}

pub enum Outcome {
    Open,
    Closed,
    /// Files in these folders changed; what was read from them must be read again.
    Cleaned(Vec<PathBuf>),
}

impl JsonCleanup {
    pub fn open(roots: Vec<PathBuf>, library: LibraryNames, ctx: &egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let progress = Arc::new(Progress::default());
        let shared = Arc::clone(&progress);
        thread::spawn(move || {
            let _ = tx.send(find(&roots, &library, &shared));
            ctx.request_repaint();
        });
        Self { state: State::Looking(rx), progress }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome {
        if let State::Looking(rx) = &self.state {
            if let Ok(found) = rx.try_recv() {
                self.state = State::Found(found);
            }
        }
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut go = false;
        egui::Window::new("json_cleanup")
            .title_bar(false)
            .frame(crate::theme::window_frame(&ctx.style()))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                close |= crate::theme::window_title_bar(ui, "Clean Up .piccraft.json Files");
                crate::theme::window_body(ui, |ui| {
                    ui.set_width(480.0);
                    match &mut self.state {
                        State::Looking(_) => {
                            let done = self.progress.done.load(Ordering::Relaxed);
                            let total = self.progress.total.load(Ordering::Relaxed);
                            ui.label("Looking through your watched folders...");
                            ui.add_space(6.0);
                            let share = done as f32 / total.max(1) as f32;
                            ui.add(egui::ProgressBar::new(share).text(format!("{done} of {total} folders")));
                            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                        }
                        State::Found(found) if found.is_empty() => {
                            ui.label("Nothing to clean up: every entry has its photo.");
                        }
                        State::Found(found) => show_found(ui, found),
                        State::Done(message) => {
                            ui.label(message.as_str());
                        }
                    }
                    ui.add_space(10.0);
                    let row = Vec2::new(ui.available_width(), 24.0);
                    let right_to_left = egui::Layout::right_to_left(egui::Align::Center);
                    ui.allocate_ui_with_layout(row, right_to_left, |ui| {
                        if let State::Found(found) = &self.state {
                            if found.is_empty() {
                                close |= ui.button("Close").clicked();
                                return;
                            }
                            let ticked: usize =
                                found.iter().filter(|s| s.selected).map(|s| s.names.len()).sum();
                            let text = format!("Remove {ticked} Entries");
                            let button = egui::Button::new(egui::RichText::new(text).color(Color32::WHITE))
                                .fill(palette::ALIST_SELECTED)
                                .rounding(Rounding::same(4.0));
                            go = ui.add_enabled(ticked > 0, button).clicked();
                            close |= ui.button("Cancel").clicked();
                        } else {
                            close |= ui.button("Close").clicked();
                        }
                    });
                });
            });
        if go {
            if let State::Found(found) = &self.state {
                let (entries, files, problem) = remove(found);
                let folders = found.iter().filter(|s| s.selected).map(|s| s.folder.clone()).collect();
                let mut message = format!(
                    "Removed {entries} entries; {files} files had nothing left. The files as they were are in the {}.",
                    crate::platform::trash_name()
                );
                if let Some(problem) = problem {
                    message.push_str(&format!(" Some files could not be changed: {problem}"));
                }
                self.state = State::Done(message);
                return Outcome::Cleaned(folders);
            }
        }
        if close {
            Outcome::Closed
        } else {
            Outcome::Open
        }
    }
}

fn show_found(ui: &mut egui::Ui, found: &mut [Stale]) {
    let entries: usize = found.iter().map(|s| s.names.len()).sum();
    ui.label(format!(
        "{entries} entries in {} folders are for photos that aren't in that folder. Tick the folders to clean up.",
        found.len()
    ));
    if found.iter().any(|s| s.elsewhere.is_some()) {
        ui.label(
            "Folders left unticked have photos of the same name elsewhere. They may be backup copies, or photos moved by another program.",
        );
    }
    ui.add_space(6.0);
    let muted = |text: String| egui::RichText::new(text).size(11.5).color(palette::TEXT_MUTED);
    egui::ScrollArea::vertical().max_height(240.0).auto_shrink([false, true]).show(ui, |ui| {
        for stale in found {
            let folder = stale.folder.display().to_string();
            ui.checkbox(&mut stale.selected, egui::RichText::new(folder).strong());
            if let Some((count, other)) = &stale.elsewhere {
                ui.label(muted(format!(
                    "    {count} of {} are also in another folder, such as {}",
                    stale.names.len(),
                    other.display()
                )));
            }
            egui::CollapsingHeader::new(muted(format!("{} entries", stale.names.len())))
                .id_salt(&stale.folder)
                .show(ui, |ui| {
                    for name in &stale.names {
                        ui.label(name);
                    }
                });
        }
    });
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(
            "Their tags, ratings and captions are removed. Each file as it was goes to the Trash or Recycle Bin, in case you need it back.",
        )
        .size(11.5)
        .color(palette::TEXT_MUTED),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tests delete outright, to keep the real Recycle Bin clean.
    fn delete(path: &Path) -> Result<(), String> {
        fs::remove_file(path).map_err(|e| e.to_string())
    }

    #[test]
    fn removes_only_entries_without_a_photo_and_deletes_an_emptied_file() {
        let root = std::env::temp_dir().join(format!("piccraft_cleanup_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (kept, gone) = (root.join("kept"), root.join("gone"));
        fs::create_dir_all(&kept).unwrap();
        fs::create_dir_all(&gone).unwrap();
        fs::write(kept.join("here.jpg"), "x").unwrap();
        fs::write(
            kept.join(SIDECAR_FILENAME),
            r#"{"version":1,"photos":{"here.jpg":{"rating":3},"deleted.jpg":{"rating":1}}}"#,
        )
        .unwrap();
        fs::write(gone.join(SIDECAR_FILENAME), r#"{"version":1,"photos":{"a.jpg":{"rating":3}}}"#)
            .unwrap();

        // a.jpg is somewhere else, as when the file is a backup copy: not ticked, so kept.
        let library: LibraryNames = [("a.jpg".to_string(), root.join("other"))].into();
        let mut found = find(std::slice::from_ref(&root), &library, &Progress::default());
        assert_eq!(found.len(), 2);
        let ticked: Vec<bool> = found.iter().map(|s| s.selected).collect();
        assert_eq!(ticked, [false, true]);
        assert_eq!(remove_with(&found, delete), (1, 0, None));
        assert!(gone.join(SIDECAR_FILENAME).is_file(), "unticked is left alone");
        found[0].selected = true;
        found.truncate(1);
        assert_eq!(remove_with(&found, delete), (1, 1, None));
        assert!(!gone.join(SIDECAR_FILENAME).exists());
        let text = fs::read_to_string(kept.join(SIDECAR_FILENAME)).unwrap();
        assert!(text.contains("here.jpg") && !text.contains("deleted.jpg"), "{text}");
        assert!(find(std::slice::from_ref(&root), &library, &Progress::default()).is_empty());
        let _ = fs::remove_dir_all(root);
    }
}
