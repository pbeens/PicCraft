use crate::model::{
    canonical_folder_key, folder_keys_equal, normalize_folder_key, WatchMode, WatchedFolder,
};
use crate::scanner::EXCLUDED_DIR_NAMES;
use crate::theme::palette;
use egui::{Color32, Context, Rounding, Vec2};
use std::collections::HashSet;
use std::path::PathBuf;

pub enum FolderManagerAction {
    /// (folders, scan mode, add hidden)
    AddFolders(Vec<PathBuf>, WatchMode, bool),
    /// Watched-root indices to switch to a scan mode.
    SetMode(Vec<usize>, WatchMode),
    /// Watched-root indices to hide (`true`) or show (`false`).
    SetHidden(Vec<usize>, bool),
    /// Watched-root indices to remove from the Watch List (files on disk are untouched).
    Remove(Vec<usize>),
    /// (watched root index, index within that root's exclusions)
    RestoreExcluded(usize, usize),
    ToggleSampleGallery(bool),
    SetScanInsideApps(bool),
    RescanNow,
}

#[derive(Default)]
pub struct FolderManagerDialog {
    pub open: bool,
    pub path_input: String,
    pub pending_paths: Vec<PathBuf>,
    pub new_folder_mode: Option<WatchMode>,
    /// Add new folders hidden: scanned and thumbnailed, but not shown until made visible.
    pub add_hidden: bool,
    pub feedback_msg: Option<String>,
    /// Selected watched folders (canonical keys), for changing several at once.
    selected: HashSet<String>,
    /// Position (among the rows the filter shows) of the last plain or Ctrl/Cmd click, for
    /// Shift-click ranges.
    select_anchor: Option<usize>,
    /// Quick filter for the watched-folder list (matches any part of the path).
    filter: String,
    last_filter: String,
}

/// Applies a click on watched-folder row `idx` to `selected`, following the usual list rules:
/// plain click selects only that row, Ctrl/Cmd toggles it, Shift selects the range from the
/// anchor (added to the selection when Ctrl/Cmd is also held).
fn apply_row_click(
    selected: &mut HashSet<String>,
    anchor: &mut Option<usize>,
    keys: &[String],
    idx: usize,
    command: bool,
    shift: bool,
) {
    let Some(key) = keys.get(idx) else {
        return;
    };
    if shift {
        let from = anchor.unwrap_or(idx).min(keys.len().saturating_sub(1));
        let (lo, hi) = if from <= idx { (from, idx) } else { (idx, from) };
        if !command {
            selected.clear();
        }
        for k in &keys[lo..=hi] {
            selected.insert(k.clone());
        }
        if anchor.is_none() {
            *anchor = Some(idx);
        }
    } else if command {
        if !selected.remove(key) {
            selected.insert(key.clone());
        }
        *anchor = Some(idx);
    } else {
        selected.clear();
        selected.insert(key.clone());
        *anchor = Some(idx);
    }
}

impl FolderManagerDialog {
    fn queue_pending_path(&mut self, path: PathBuf) {
        let norm = normalize_folder_key(&path);
        if norm.is_empty() {
            return;
        }
        let already = self
            .pending_paths
            .iter()
            .any(|p| folder_keys_equal(&normalize_folder_key(p), &norm));
        if !already {
            self.pending_paths.push(path);
        }
    }

    pub fn show(
        &mut self,
        ctx: &Context,
        watched_folders: &[WatchedFolder],
        show_sample_gallery: bool,
        scan_inside_apps: bool,
    ) -> Vec<FolderManagerAction> {
        let mut actions = Vec::new();
        if !self.open {
            return actions;
        }

        let mut selected_mode = self.new_folder_mode.unwrap_or(WatchMode::ScanAlways);
        let mut open = self.open;
        // Never taller than the screen: a long Watch List scrolls inside the window instead.
        let screen = ctx.screen_rect().size();
        let max_h = (screen.y - 40.0).max(300.0);
        let default_h = 640.0_f32.min(max_h);

        egui::Window::new("Folder Manager — Watch List")
            .title_bar(false)
            .frame(
                egui::Frame::popup(&ctx.style())
                    .fill(Color32::from_rgb(0xFA, 0xF9, 0xF6))
                    .stroke(egui::Stroke::new(1.0_f32, palette::ALIST_SELECTED))
                    .rounding(Rounding::same(5.0))
                    .inner_margin(egui::Margin::ZERO),
            )
            .collapsible(false)
            .resizable(true)
            .default_size(Vec2::new(760.0, default_h))
            .min_size(Vec2::new(560.0, 300.0_f32.min(max_h)))
            .max_height(max_h)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                if crate::theme::window_title_bar(ui, "Folder Manager — Watch List") {
                    open = false;
                }
                egui::Frame::none()
                    .inner_margin(egui::Margin::same(10.0))
                    .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(
                        crate::platform::keys("Choose which folders PicCraft watches and indexes. You can select multiple folders at once (Ctrl/Shift-click in Browse). Removing a folder never deletes files on disk. Hidden folders are still scanned and keep their thumbnails, so showing them again is instant."),
                    )
                    .size(12.5)
                    .color(palette::TEXT_MUTED),
                );
                ui.add_space(8.0);

                // Add Folders Bar
                egui::Frame::group(ui.style())
                    .fill(Color32::from_rgb(0xF3, 0xF2, 0xEE))
                    .inner_margin(egui::Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new("Add Folders to Watch List")
                                .strong()
                                .size(13.0)
                                .color(palette::ALAYOUT_TITLE_TEXT),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            let edit = egui::TextEdit::singleline(&mut self.path_input)
                                .hint_text("Enter folder path(s) separated by ';' or click Browse...")
                                .desired_width(350.0);
                            ui.add(edit);

                            if ui
                                .button("Browse...")
                                .on_hover_text(crate::platform::keys("Select one or more folders (Ctrl/Shift-click)"))
                                .clicked()
                            {
                                if let Some(picked) = rfd::FileDialog::new()
                                    .set_title("Select Photo Folders to Watch")
                                    .pick_folders()
                                {
                                    let count = picked.len();
                                    for folder in picked {
                                        self.queue_pending_path(folder);
                                    }
                                    self.feedback_msg = Some(format!(
                                        "{} folder{} ready to add.",
                                        self.pending_paths.len(),
                                        if self.pending_paths.len() == 1 && count == 1 {
                                            ""
                                        } else {
                                            "s"
                                        }
                                    ));
                                }
                            }

                            egui::ComboBox::from_id_salt("new_watch_mode_combo")
                                .selected_text(selected_mode.label())
                                .width(105.0)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut selected_mode,
                                        WatchMode::ScanAlways,
                                        "Scan Always",
                                    );
                                    ui.selectable_value(
                                        &mut selected_mode,
                                        WatchMode::ScanOnce,
                                        "Scan Once",
                                    );
                                });

                            ui.checkbox(&mut self.add_hidden, "Hidden").on_hover_text(
                                "Add the folder hidden: PicCraft scans it and prepares its thumbnails, but it stays out of the folder list, grid, and search until you show it.",
                            );
                        });

                        // Staged multi-select folder list (from Browse...)
                        if !self.pending_paths.is_empty() {
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Selected to add ({}):",
                                        self.pending_paths.len()
                                    ))
                                    .size(11.5)
                                    .color(palette::TEXT_MUTED),
                                );
                                if ui.small_button("Clear").clicked() {
                                    self.pending_paths.clear();
                                    self.feedback_msg = None;
                                }
                            });
                            let mut remove_pending_idx: Option<usize> = None;
                            egui::ScrollArea::vertical()
                                .id_salt("folder_mgr_pending_scroll")
                                .max_height(78.0)
                                .show(ui, |ui| {
                                    for (i, p) in self.pending_paths.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            if ui.small_button("X").clicked() {
                                                remove_pending_idx = Some(i);
                                            }
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(p.display().to_string())
                                                        .size(12.0),
                                                )
                                                .truncate(),
                                            );
                                        });
                                    }
                                });
                            if let Some(idx) = remove_pending_idx {
                                self.pending_paths.remove(idx);
                            }
                        }

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let add_label = if self.pending_paths.len() > 1 {
                                format!("+ Add {} Folders to Watch List", self.pending_paths.len())
                            } else {
                                "+ Add to Watch List".to_string()
                            };
                            let add_btn = egui::Button::new(
                                egui::RichText::new(add_label).color(Color32::WHITE),
                            )
                            .fill(palette::ALIST_SELECTED)
                            .rounding(Rounding::same(4.0));

                            if ui.add(add_btn).clicked() {
                                let mut candidates: Vec<PathBuf> =
                                    std::mem::take(&mut self.pending_paths);

                                for part in self.path_input.split([';', '\n']) {
                                    let trimmed = part.trim().trim_matches('"');
                                    if !trimmed.is_empty() {
                                        let pb = PathBuf::from(trimmed);
                                        let norm = normalize_folder_key(&pb);
                                        if !candidates.iter().any(|c| {
                                            folder_keys_equal(&normalize_folder_key(c), &norm)
                                        }) {
                                            candidates.push(pb);
                                        }
                                    }
                                }

                                if candidates.is_empty() {
                                    self.feedback_msg = Some(
                                        "Please choose or enter at least one folder path first."
                                            .into(),
                                    );
                                } else {
                                    let mut valid = Vec::new();
                                    let mut invalid = Vec::new();
                                    for pb in candidates {
                                        if pb.exists() && pb.is_dir() {
                                            valid.push(pb);
                                        } else {
                                            invalid.push(pb);
                                        }
                                    }

                                    if !valid.is_empty() {
                                        let count = valid.len();
                                        actions.push(FolderManagerAction::AddFolders(
                                            valid,
                                            selected_mode,
                                            self.add_hidden,
                                        ));
                                        self.path_input.clear();
                                        if invalid.is_empty() {
                                            self.feedback_msg = Some(format!(
                                                "Added {} {}folder{} and started scanning.",
                                                count,
                                                if self.add_hidden { "hidden " } else { "" },
                                                if count == 1 { "" } else { "s" }
                                            ));
                                        } else {
                                            self.feedback_msg = Some(format!(
                                                "Added {} folder{}, skipped {} missing path{}.",
                                                count,
                                                if count == 1 { "" } else { "s" },
                                                invalid.len(),
                                                if invalid.len() == 1 { "" } else { "s" }
                                            ));
                                        }
                                    } else {
                                        self.feedback_msg = Some(format!(
                                            "Folder does not exist: {}",
                                            invalid[0].display()
                                        ));
                                    }
                                }
                            }

                            if let Some(msg) = &self.feedback_msg {
                                ui.label(
                                    egui::RichText::new(msg)
                                        .size(12.0)
                                        .color(palette::ALIST_SELECTED),
                                );
                            }
                        });
                    });

                ui.add_space(10.0);

                // Current Watched Folders List
                let row_keys: Vec<String> = watched_folders
                    .iter()
                    .map(|wf| canonical_folder_key(&normalize_folder_key(&wf.path)))
                    .collect();
                // Forget selections for folders that are no longer on the list.
                self.selected.retain(|k| row_keys.contains(k));
                if self.filter != self.last_filter {
                    // Shift-click ranges are measured in the filtered list, so start afresh.
                    self.select_anchor = None;
                    self.last_filter = self.filter.clone();
                }
                let visible_rows: Vec<usize> = watched_folders
                    .iter()
                    .enumerate()
                    .filter(|(_, wf)| crate::model::watched_folder_matches_filter(wf, &self.filter))
                    .map(|(i, _)| i)
                    .collect();
                let visible_keys: Vec<String> =
                    visible_rows.iter().map(|&i| row_keys[i].clone()).collect();
                if self.select_anchor.is_some_and(|a| a >= visible_keys.len()) {
                    self.select_anchor = None;
                }
                let hidden_count = watched_folders.iter().filter(|w| w.hidden).count();

                ui.horizontal(|ui| {
                    let mut heading = format!("Watched Folders ({})", watched_folders.len());
                    if hidden_count > 0 {
                        heading.push_str(&format!(", {} hidden", hidden_count));
                    }
                    ui.label(egui::RichText::new(heading).strong().size(13.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Rescan All Now").clicked() {
                            actions.push(FolderManagerAction::RescanNow);
                        }
                        if !visible_keys.is_empty() {
                            let all_selected =
                                visible_keys.iter().all(|k| self.selected.contains(k));
                            let label = match (all_selected, self.filter.trim().is_empty()) {
                                (true, true) => "Select None",
                                (true, false) => "Deselect Shown",
                                (false, true) => "Select All",
                                (false, false) => "Select Shown",
                            };
                            if ui.small_button(label).clicked() {
                                for k in &visible_keys {
                                    if all_selected {
                                        self.selected.remove(k);
                                    } else {
                                        self.selected.insert(k.clone());
                                    }
                                }
                                self.select_anchor = None;
                            }
                        }
                        if !self.filter.is_empty()
                            && ui.small_button("x").on_hover_text("Clear filter").clicked()
                        {
                            self.filter.clear();
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut self.filter)
                                .hint_text("Filter folders, e.g. 1975")
                                .desired_width(170.0),
                        );
                    });
                });

                // Bulk actions for the selected folders.
                let selected_indices: Vec<usize> = row_keys
                    .iter()
                    .enumerate()
                    .filter(|(_, k)| self.selected.contains(*k))
                    .map(|(i, _)| i)
                    .collect();
                if selected_indices.is_empty() {
                    ui.label(
                        egui::RichText::new(crate::platform::keys(
                            "Tip: click a folder to select it; Ctrl-click or Shift-click to select several and change them together.",
                        ))
                        .size(11.0)
                        .color(palette::TEXT_MUTED),
                    );
                } else {
                    egui::Frame::none()
                        .fill(Color32::from_rgb(0xE8, 0xEF, 0xF8))
                        .rounding(Rounding::same(4.0))
                        .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                let off_filter = selected_indices
                                    .iter()
                                    .filter(|i| !visible_rows.contains(i))
                                    .count();
                                let label = if off_filter > 0 {
                                    format!(
                                        "{} selected ({} not shown by the filter):",
                                        selected_indices.len(),
                                        off_filter
                                    )
                                } else {
                                    format!("{} selected:", selected_indices.len())
                                };
                                ui.label(egui::RichText::new(label).strong().size(12.0));
                                if ui.button("Scan Always").clicked() {
                                    actions.push(FolderManagerAction::SetMode(
                                        selected_indices.clone(),
                                        WatchMode::ScanAlways,
                                    ));
                                }
                                if ui.button("Scan Once").clicked() {
                                    actions.push(FolderManagerAction::SetMode(
                                        selected_indices.clone(),
                                        WatchMode::ScanOnce,
                                    ));
                                }
                                if ui
                                    .button("Hide")
                                    .on_hover_text("Keep scanning and preparing thumbnails, but leave these folders out of the folder list, grid, and search.")
                                    .clicked()
                                {
                                    actions.push(FolderManagerAction::SetHidden(
                                        selected_indices.clone(),
                                        true,
                                    ));
                                }
                                if ui.button("Show").clicked() {
                                    actions.push(FolderManagerAction::SetHidden(
                                        selected_indices.clone(),
                                        false,
                                    ));
                                }
                                if ui
                                    .button("Remove")
                                    .on_hover_text("Remove from the Watch List. Files on disk are not deleted.")
                                    .clicked()
                                {
                                    actions.push(FolderManagerAction::Remove(
                                        selected_indices.clone(),
                                    ));
                                    self.selected.clear();
                                    self.select_anchor = None;
                                }
                                if ui.small_button("Clear Selection").clicked() {
                                    self.selected.clear();
                                    self.select_anchor = None;
                                }
                            });
                        });
                }
                ui.add_space(4.0);

                // Footer (exclusions and options) is pinned to the bottom of the window so the
                // watched-folder list fills the space between and scrolls, however long it is.
                egui::TopBottomPanel::bottom("folder_mgr_footer")
                    .frame(egui::Frame::none())
                    .show_separator_line(false)
                    .show_inside(ui, |ui| {
                let total_excluded: usize = watched_folders.iter().map(|w| w.excluded.len()).sum();
                if total_excluded > 0 {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(format!("Excluded Folders and Photos ({})", total_excluded))
                            .strong()
                            .size(13.0),
                    );
                    ui.label(
                        egui::RichText::new(
                            "These folders and photos are skipped even though a parent folder is watched. Files on disk are untouched.",
                        )
                        .size(11.0)
                        .color(palette::TEXT_MUTED),
                    );
                    egui::ScrollArea::vertical()
                        .id_salt("folder_mgr_excluded")
                        .max_height(90.0)
                        .show(ui, |ui| {
                            for (root_idx, wf) in watched_folders.iter().enumerate() {
                                for (ex_idx, ex) in wf.excluded.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(ex.display().to_string())
                                                    .size(12.0),
                                            )
                                            .truncate(),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui.button("Restore").clicked() {
                                                    actions.push(
                                                        FolderManagerAction::RestoreExcluded(
                                                            root_idx, ex_idx,
                                                        ),
                                                    );
                                                }
                                            },
                                        );
                                    });
                                }
                            }
                        });
                }

                ui.add_space(6.0);
                ui.separator();

                // Sample gallery toggle & excluded folders note
                let mut sample_flag = show_sample_gallery;
                if ui
                    .checkbox(
                        &mut sample_flag,
                        "Show built-in Sample Gallery (demo photos)",
                    )
                    .changed()
                {
                    actions.push(FolderManagerAction::ToggleSampleGallery(sample_flag));
                }

                let mut apps_flag = scan_inside_apps;
                if ui
                    .checkbox(
                        &mut apps_flag,
                        "Scan inside application bundles (.app folders)",
                    )
                    .on_hover_text("Off by default. Apps contain thousands of their own icons and images, which are not your photos.")
                    .changed()
                {
                    actions.push(FolderManagerAction::SetScanInsideApps(apps_flag));
                }

                egui::CollapsingHeader::new(egui::RichText::new("Folders PicCraft skips automatically").strong().size(12.0))
                    .id_salt("folder_mgr_skips")
                    .default_open(false)
                    .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(
                        "To keep scans fast and avoid program files, these are never scanned, wherever they appear in a watched folder. If you want one scanned, rename the folder.",
                    )
                    .size(11.0)
                    .color(palette::TEXT_MUTED),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "By name: {}",
                        EXCLUDED_DIR_NAMES
                            .iter()
                            .filter(|n| !n.starts_with('$') && **n != "system volume information")
                            .copied()
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))
                    .size(11.0)
                    .color(palette::TEXT_MUTED),
                );
                ui.label(
                    egui::RichText::new(
                        "Also skipped: application bundles (*.app) unless you turn that on above, and build or cache folders marked with a CACHEDIR.TAG file. Folders you exclude yourself are listed under Excluded Folders and Photos.",
                    )
                    .size(11.0)
                    .color(palette::TEXT_MUTED),
                );
                    });
                    });

                let modifiers = ui.input(|i| i.modifiers);
                let mut row_click: Option<usize> = None;
                let mut row_toggle: Option<usize> = None;
                egui::ScrollArea::vertical()
                    .id_salt("folder_mgr_list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if watched_folders.is_empty() {
                            ui.add_space(16.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    egui::RichText::new(
                                        "No disk folders in your Watch List yet.",
                                    )
                                    .color(palette::TEXT_MUTED),
                                );
                            });
                        } else {
                            if visible_rows.is_empty() {
                                ui.add_space(12.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        egui::RichText::new("No watched folders match the filter.")
                                            .color(palette::TEXT_MUTED),
                                    );
                                });
                            }
                            for (pos, &idx) in visible_rows.iter().enumerate() {
                                let wf = &watched_folders[idx];
                                let is_selected = self.selected.contains(&row_keys[idx]);
                                let fill = if is_selected {
                                    Color32::from_rgb(0xD6, 0xE4, 0xF5)
                                } else if pos % 2 == 0 {
                                    Color32::WHITE
                                } else {
                                    palette::ALIST_BG
                                };
                                egui::Frame::none()
                                    .fill(fill)
                                    .inner_margin(egui::Margin::symmetric(8.0, 6.0))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let mut checked = is_selected;
                                            if ui.checkbox(&mut checked, "").changed() {
                                                row_toggle = Some(pos);
                                            }

                                            let exists = wf.path.exists();
                                            let dot_col = if !exists {
                                                Color32::from_rgb(0xC0, 0x45, 0x3A)
                                            } else if wf.mode == WatchMode::ScanAlways {
                                                palette::BADGE_WATCH_ACTIVE
                                            } else {
                                                palette::BADGE_WATCH_ONCE
                                            };
                                            let (r, _) = ui.allocate_exact_size(
                                                Vec2::new(10.0, 14.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().circle_filled(r.center(), 4.0, dot_col);

                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui.button("Remove").clicked() {
                                                        actions.push(FolderManagerAction::Remove(
                                                            vec![idx],
                                                        ));
                                                    }

                                                    let (hide_label, hide_tip) = if wf.hidden {
                                                        ("Show", "Show this folder in the folder list, grid, and search again.")
                                                    } else {
                                                        ("Hide", "Keep scanning and preparing thumbnails, but leave this folder out of the folder list, grid, and search.")
                                                    };
                                                    if ui
                                                        .button(hide_label)
                                                        .on_hover_text(hide_tip)
                                                        .clicked()
                                                    {
                                                        actions.push(FolderManagerAction::SetHidden(
                                                            vec![idx],
                                                            !wf.hidden,
                                                        ));
                                                    }

                                                    let mut mode = wf.mode;
                                                    egui::ComboBox::from_id_salt(format!(
                                                        "wf_mode_{}",
                                                        idx
                                                    ))
                                                    .selected_text(mode.label())
                                                    .width(105.0)
                                                    .show_ui(ui, |ui| {
                                                        for m in [WatchMode::ScanAlways, WatchMode::ScanOnce] {
                                                            if ui
                                                                .selectable_value(&mut mode, m, m.label())
                                                                .clicked()
                                                            {
                                                                actions.push(
                                                                    FolderManagerAction::SetMode(
                                                                        vec![idx],
                                                                        m,
                                                                    ),
                                                                );
                                                            }
                                                        }
                                                    });

                                                    // The path fills the space left of the controls.
                                                    ui.with_layout(
                                                        egui::Layout::left_to_right(egui::Align::Center),
                                                        |ui| {
                                                            let mut text = egui::RichText::new(
                                                                wf.path.display().to_string(),
                                                            )
                                                            .size(12.5);
                                                            if wf.hidden {
                                                                text = text
                                                                    .italics()
                                                                    .color(palette::TEXT_MUTED);
                                                            }
                                                            let resp = ui.add(
                                                                egui::Label::new(text)
                                                                    .truncate()
                                                                    .sense(egui::Sense::click()),
                                                            );
                                                            if resp.clicked() {
                                                                row_click = Some(pos);
                                                            }
                                                            if wf.hidden {
                                                                ui.label(
                                                                    egui::RichText::new("hidden")
                                                                        .size(10.5)
                                                                        .color(palette::TEXT_MUTED),
                                                                );
                                                            }
                                                        },
                                                    );
                                                },
                                            );
                                        });
                                    });
                            }
                        }
                    });
                if let Some(pos) = row_toggle {
                    apply_row_click(
                        &mut self.selected,
                        &mut self.select_anchor,
                        &visible_keys,
                        pos,
                        true,
                        modifiers.shift,
                    );
                } else if let Some(pos) = row_click {
                    apply_row_click(
                        &mut self.selected,
                        &mut self.select_anchor,
                        &visible_keys,
                        pos,
                        modifiers.command,
                        modifiers.shift,
                    );
                }

                    });
            });

        self.new_folder_mode = Some(selected_mode);
        self.open = open;
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::apply_row_click;
    use std::collections::HashSet;

    fn keys() -> Vec<String> {
        ["a", "b", "c", "d", "e"].iter().map(|s| s.to_string()).collect()
    }

    fn sorted(sel: &HashSet<String>) -> Vec<String> {
        let mut v: Vec<String> = sel.iter().cloned().collect();
        v.sort();
        v
    }

    #[test]
    fn plain_ctrl_and_shift_clicks_select_like_a_file_list() {
        let k = keys();
        let mut sel = HashSet::new();
        let mut anchor = None;
        apply_row_click(&mut sel, &mut anchor, &k, 1, false, false);
        assert_eq!(sorted(&sel), vec!["b"]);
        apply_row_click(&mut sel, &mut anchor, &k, 3, true, false);
        assert_eq!(sorted(&sel), vec!["b", "d"]);
        // Shift selects the range from the anchor (d) to c, replacing the selection.
        apply_row_click(&mut sel, &mut anchor, &k, 2, false, true);
        assert_eq!(sorted(&sel), vec!["c", "d"]);
        // Ctrl+Shift adds a range from the same anchor.
        apply_row_click(&mut sel, &mut anchor, &k, 4, true, true);
        assert_eq!(sorted(&sel), vec!["c", "d", "e"]);
        // Ctrl-click on a selected row deselects it.
        apply_row_click(&mut sel, &mut anchor, &k, 4, true, false);
        assert_eq!(sorted(&sel), vec!["c", "d"]);
        // A plain click selects only that row.
        apply_row_click(&mut sel, &mut anchor, &k, 0, false, false);
        assert_eq!(sorted(&sel), vec!["a"]);
    }
}
