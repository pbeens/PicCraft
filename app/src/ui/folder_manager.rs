use crate::model::{folder_keys_equal, normalize_folder_key, WatchMode, WatchedFolder};
use crate::scanner::EXCLUDED_DIR_NAMES;
use crate::theme::palette;
use egui::{Color32, Context, Rounding, Vec2};
use std::path::PathBuf;

pub enum FolderManagerAction {
    AddFolders(Vec<PathBuf>, WatchMode),
    SetMode(usize, WatchMode),
    Remove(usize),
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
    pub feedback_msg: Option<String>,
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
            .default_size(Vec2::new(640.0, 480.0))
            .min_size(Vec2::new(520.0, 360.0))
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
                        crate::platform::keys("Choose which folders PicCraft watches and indexes. You can select multiple folders at once (Ctrl/Shift-click in Browse). Removing a folder never deletes files on disk."),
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
                                        ));
                                        self.path_input.clear();
                                        if invalid.is_empty() {
                                            self.feedback_msg = Some(format!(
                                                "Added {} folder{} and started scanning.",
                                                count,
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
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Watched Folders ({})",
                            watched_folders.len()
                        ))
                        .strong()
                        .size(13.0),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Rescan All Now").clicked() {
                            actions.push(FolderManagerAction::RescanNow);
                        }
                    });
                });
                ui.add_space(4.0);

                // The watch list takes all remaining window height (minus room for the
                // Excluded Folders block and footer), so resizing the window resizes the list.
                let has_excluded = watched_folders.iter().any(|w| !w.excluded.is_empty());
                let reserved = if has_excluded { 240.0 } else { 100.0 };
                let list_height = (ui.available_height() - reserved).max(120.0);
                egui::ScrollArea::vertical()
                    .id_salt("folder_mgr_list")
                    .min_scrolled_height(list_height)
                    .max_height(list_height)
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
                            for (idx, wf) in watched_folders.iter().enumerate() {
                                egui::Frame::none()
                                    .fill(if idx % 2 == 0 {
                                        Color32::WHITE
                                    } else {
                                        palette::ALIST_BG
                                    })
                                    .inner_margin(egui::Margin::symmetric(8.0, 6.0))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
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

                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(wf.path.display().to_string())
                                                        .size(12.5),
                                                )
                                                .truncate(),
                                            );

                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui.button("Remove").clicked() {
                                                        actions.push(FolderManagerAction::Remove(idx));
                                                    }

                                                    let mut mode = wf.mode;
                                                    egui::ComboBox::from_id_salt(format!(
                                                        "wf_mode_{}",
                                                        idx
                                                    ))
                                                    .selected_text(mode.label())
                                                    .width(105.0)
                                                    .show_ui(ui, |ui| {
                                                        if ui
                                                            .selectable_value(
                                                                &mut mode,
                                                                WatchMode::ScanAlways,
                                                                "Scan Always",
                                                            )
                                                            .clicked()
                                                        {
                                                            actions.push(
                                                                FolderManagerAction::SetMode(
                                                                    idx,
                                                                    WatchMode::ScanAlways,
                                                                ),
                                                            );
                                                        }
                                                        if ui
                                                            .selectable_value(
                                                                &mut mode,
                                                                WatchMode::ScanOnce,
                                                                "Scan Once",
                                                            )
                                                            .clicked()
                                                        {
                                                            actions.push(
                                                                FolderManagerAction::SetMode(
                                                                    idx,
                                                                    WatchMode::ScanOnce,
                                                                ),
                                                            );
                                                        }
                                                    });
                                                },
                                            );
                                        });
                                    });
                            }
                        }
                    });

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

                ui.add_space(8.0);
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

                ui.add_space(6.0);
                ui.label(egui::RichText::new("Folders PicCraft skips automatically").strong().size(12.0));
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
                        "Also skipped: application bundles (*.app) unless you turn that on above, and build or cache folders marked with a CACHEDIR.TAG file. Folders you exclude yourself are listed above under Excluded Folders and Photos.",
                    )
                    .size(11.0)
                    .color(palette::TEXT_MUTED),
                );
                    });
            });

        self.new_folder_mode = Some(selected_mode);
        self.open = open;
        actions
    }
}
