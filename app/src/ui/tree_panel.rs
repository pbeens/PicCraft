use crate::model::{
    canonical_folder_key, folder_keys_equal, normalize_folder_key, FlatFolderEntry, FolderNode,
    TreeViewMode, WatchMode, WatchedFolder,
};
use crate::platform;
use crate::tags::TagSummary;
use crate::theme::{metrics, palette};
use egui::{Color32, Pos2, Rect, Rounding, Sense, Stroke, Ui, Vec2};
use std::collections::{HashMap, HashSet};

/// Per-folder search match counts used to update the sidebar folder tree during an active search.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderSearchCounts {
    pub total_matches: usize,
    /// Direct match count per canonical folder key (used in Flat Folder View).
    pub direct_by_canon: HashMap<String, usize>,
    /// Recursive subtree match count per canonical folder key (used in Tree & Simplified views).
    pub subtree_by_canon: HashMap<String, usize>,
}

pub enum TreeAction {
    SelectAll,
    SelectFolder(String),
    SelectTag(Option<String>),
    RenameTag { old_key: String, new_name: String },
    DeleteTag(String),
    OpenFolderManager,
    QuickAddFolder,
    RescanAll,
    SetTreeMode(TreeViewMode),
    // Folder right-click actions
    OpenFolderInFileManager(String),
    OpenFolderInTerminal(String),
    CopyFolderPath(String),
    OpenFolderOsProperties(String),
    RefreshFolderThumbnails(String),
    RescanFolder(String),
    SetFolderWatchMode(String, WatchMode),
    AddFolderToWatchList(String),
    RequestRemoveFromWatchList(String),
    SidebarLayoutChanged,
}

pub struct TreePanelState<'a> {
    pub tree_mode: TreeViewMode,
    pub roots: &'a [FolderNode],
    pub flat_folders: &'a [FlatFolderEntry],
    pub watched_folders: &'a [WatchedFolder],
    pub selected_folder_key: &'a Option<String>,
    pub expanded_keys: &'a mut HashSet<String>,
    pub total_photo_count: usize,
    /// When `Some`, overrides displayed folder & All Photos counts with active search match counts.
    pub search_counts: Option<&'a FolderSearchCounts>,
    pub active_watch_count: usize,
    pub tags: &'a [TagSummary],
    pub selected_tag_key: &'a Option<String>,
    pub folders_expanded: &'a mut bool,
    pub tags_expanded: &'a mut bool,
    pub watch_list_expanded: &'a mut bool,
    pub tags_height: &'a mut f32,
    pub watch_list_height: &'a mut f32,
    pub renaming_tag_key: &'a mut Option<String>,
    pub rename_tag_buf: &'a mut String,
}

pub fn show_tree_panel(ui: &mut Ui, state: &mut TreePanelState<'_>) -> Option<TreeAction> {
    let mut action: Option<TreeAction> = None;

    ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);

    // Compact Tree / Flat mode selector header
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        let modes = [
            (
                TreeViewMode::TreeView,
                "Tree",
                "Group watched folders under their shared parent folders",
            ),
            (
                TreeViewMode::FlatFolderView,
                "Flat",
                "List every individual photo folder flat with no nesting",
            ),
            (
                TreeViewMode::SimplifiedTreeView,
                "Simple",
                "Show each watched folder directly at the top level (hiding shared parent paths) while keeping subfolders nested",
            ),
        ];
        for (mode, label, tip) in modes {
            let selected = state.tree_mode == mode;
            let btn = egui::Button::new(
                egui::RichText::new(label)
                    .size(11.5)
                    .color(if selected {
                        Color32::WHITE
                    } else {
                        palette::TEXT_PRIMARY
                    }),
            )
            .fill(if selected {
                palette::ALIST_SELECTED
            } else {
                palette::ALIST_CATEGORY_BG
            })
            .rounding(Rounding::same(3.0))
            .min_size(Vec2::new(50.0, 21.0));
            if ui.add(btn).on_hover_text(tip).clicked() {
                action = Some(TreeAction::SetTreeMode(mode));
            }
        }
    });
    ui.add_space(6.0);

    // Compute balanced vertical heights for FOLDERS, TAGS, and WATCH LIST with
    // minimize/restore toggles on every section plus draggable vertical splitters.
    const MIN_FOLDERS_H: f32 = 80.0;
    const MIN_TAGS_H: f32 = 44.0;
    const MIN_WATCH_H: f32 = 44.0;

    let folders_open = *state.folders_expanded;
    let tags_open = *state.tags_expanded;
    let watch_open = *state.watch_list_expanded;

    let watch_footer_chrome = if watch_open {
        if state.active_watch_count > 0 {
            52.0
        } else {
            36.0
        }
    } else {
        0.0
    };
    // 3 section headers (3 * 23px) + 2 splitters (2 * 8px) + spacing (~14px) + watch footer
    let fixed_chrome = 69.0 + 16.0 + 14.0 + watch_footer_chrome;
    let min_needed = (if folders_open { MIN_FOLDERS_H } else { 0.0 })
        + (if tags_open { MIN_TAGS_H } else { 0.0 })
        + (if watch_open { MIN_WATCH_H } else { 0.0 });
    let distributable = (ui.available_height() - fixed_chrome).max(min_needed);

    let (folders_h, tags_h, watch_h, max_tags_h, max_watch_h) = match (folders_open, tags_open, watch_open) {
        (true, true, true) => {
            let max_w = (distributable - MIN_FOLDERS_H - MIN_TAGS_H).max(MIN_WATCH_H);
            let w = state.watch_list_height.clamp(MIN_WATCH_H, max_w);
            let max_t = (distributable - MIN_FOLDERS_H - w).max(MIN_TAGS_H);
            let t = state.tags_height.clamp(MIN_TAGS_H, max_t);
            let f = (distributable - w - t).max(MIN_FOLDERS_H);
            (f, t, w, max_t, max_w)
        }
        (true, true, false) => {
            let max_t = (distributable - MIN_FOLDERS_H).max(MIN_TAGS_H);
            let t = state.tags_height.clamp(MIN_TAGS_H, max_t);
            let f = (distributable - t).max(MIN_FOLDERS_H);
            (f, t, 0.0, max_t, (distributable - MIN_FOLDERS_H).max(MIN_WATCH_H))
        }
        (true, false, true) => {
            let max_w = (distributable - MIN_FOLDERS_H).max(MIN_WATCH_H);
            let w = state.watch_list_height.clamp(MIN_WATCH_H, max_w);
            let f = (distributable - w).max(MIN_FOLDERS_H);
            (f, 0.0, w, (distributable - MIN_FOLDERS_H).max(MIN_TAGS_H), max_w)
        }
        (true, false, false) => {
            let f = distributable.max(MIN_FOLDERS_H);
            (
                f,
                0.0,
                0.0,
                (distributable - MIN_FOLDERS_H).max(MIN_TAGS_H),
                (distributable - MIN_FOLDERS_H).max(MIN_WATCH_H),
            )
        }
        (false, true, true) => {
            let max_w = (distributable - MIN_TAGS_H).max(MIN_WATCH_H);
            let w = state.watch_list_height.clamp(MIN_WATCH_H, max_w);
            let t = (distributable - w).max(MIN_TAGS_H);
            (0.0, t, w, distributable.max(MIN_TAGS_H), max_w)
        }
        (false, true, false) => {
            let t = distributable.max(MIN_TAGS_H);
            (0.0, t, 0.0, t, distributable.max(MIN_WATCH_H))
        }
        (false, false, true) => {
            let w = distributable.max(MIN_WATCH_H);
            (0.0, 0.0, w, distributable.max(MIN_TAGS_H), w)
        }
        (false, false, false) => (0.0, 0.0, 0.0, MIN_TAGS_H, MIN_WATCH_H),
    };

    let header_count = state
        .search_counts
        .map(|sc| sc.total_matches)
        .unwrap_or(state.total_photo_count);
    let search_active = state.search_counts.is_some();

    // Category header: Folders (minimizable with underscore icon)
    if draw_minimizable_category_header(ui, "FOLDERS", header_count, *state.folders_expanded)
    {
        *state.folders_expanded = !*state.folders_expanded;
        action = Some(TreeAction::SidebarLayoutChanged);
    }

    // Scrollable Folder Tree / Flat Folder List
    if *state.folders_expanded {
        egui::ScrollArea::vertical()
            .id_salt("folder_tree_scroll")
            .min_scrolled_height(folders_h)
            .max_height(folders_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // "All Photos" top entry
                let all_selected = state.selected_folder_key.is_none();
                if draw_tree_row(
                    ui,
                    0,
                    "All Photos",
                    Some(if search_active {
                        "Show all matching photos across every watched folder"
                    } else {
                        "Show photos from every watched folder"
                    }),
                    header_count,
                    all_selected,
                    false,
                    false,
                    None,
                    false,
                    search_active,
                )
                .0
                {
                    action = Some(TreeAction::SelectAll);
                }

                match state.tree_mode {
                    TreeViewMode::TreeView | TreeViewMode::SimplifiedTreeView => {
                        let mut rendered_any = false;
                        for root in state.roots {
                            if render_folder_node(
                                ui,
                                root,
                                0,
                                state.selected_folder_key,
                                state.expanded_keys,
                                state.search_counts,
                                &mut action,
                            ) {
                                rendered_any = true;
                            }
                        }
                        if search_active && !rendered_any {
                            egui::Frame::none()
                                .inner_margin(egui::Margin::symmetric(12.0, 6.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new("No folders match your search.")
                                            .size(11.0)
                                            .color(palette::TEXT_MUTED),
                                    );
                                });
                        }
                    }
                    TreeViewMode::FlatFolderView => {
                        let mut rendered_any = false;
                        for entry in state.flat_folders {
                            let display_count = match state.search_counts {
                                Some(sc) => {
                                    let ck = canonical_folder_key(&entry.key);
                                    *sc.direct_by_canon.get(&ck).unwrap_or(&0)
                                }
                                None => entry.photo_count,
                            };
                            if !folder_visible_for_search(display_count, search_active) {
                                continue;
                            }
                            rendered_any = true;
                            let is_selected = state
                                .selected_folder_key
                                .as_deref()
                                .map(|k| folder_keys_equal(k, &entry.key))
                                .unwrap_or(false);
                            let tip = match entry.watch_mode {
                                Some(mode) => format!("{} ({})", entry.full_path_display, mode.label()),
                                None => entry.full_path_display.clone(),
                            };
                            let (clicked, _, resp) = draw_tree_row(
                                ui,
                                0,
                                &entry.name,
                                Some(&tip),
                                display_count,
                                is_selected,
                                false,
                                false,
                                entry.watch_mode,
                                entry.is_sample,
                                search_active,
                            );
                            if clicked {
                                action = Some(TreeAction::SelectFolder(entry.key.clone()));
                            }
                            attach_folder_context_menu(
                                &resp,
                                &entry.key,
                                entry.watch_mode,
                                entry.is_sample,
                                &mut action,
                            );
                        }
                        if search_active && !rendered_any {
                            egui::Frame::none()
                                .inner_margin(egui::Margin::symmetric(12.0, 6.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new("No folders match your search.")
                                            .size(11.0)
                                            .color(palette::TEXT_MUTED),
                                    );
                                });
                        }
                    }
                }
            });
    }

    // Draggable vertical splitter above TAGS section
    let (tags_drag_y, tags_drag_stopped) =
        draw_vertical_splitter(ui, "sidebar_tags_splitter", "Drag up or down to resize Tags");
    if tags_drag_y.abs() > 0.0 {
        if !*state.tags_expanded && tags_drag_y < -2.0 {
            *state.tags_expanded = true;
            *state.tags_height = MIN_TAGS_H;
        }
        if *state.tags_expanded {
            *state.tags_height = (*state.tags_height - tags_drag_y).clamp(MIN_TAGS_H, max_tags_h);
        }
    }
    if tags_drag_stopped {
        action = Some(TreeAction::SidebarLayoutChanged);
    }

    // Collapsible/minimizable Tag Browser section
    if draw_minimizable_category_header(ui, "TAGS", state.tags.len(), *state.tags_expanded) {
        *state.tags_expanded = !*state.tags_expanded;
        action = Some(TreeAction::SidebarLayoutChanged);
    }

    if *state.tags_expanded {
        egui::ScrollArea::vertical()
            .id_salt("sidebar_tags_scroll")
            .min_scrolled_height(tags_h)
            .max_height(tags_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if state.tags.is_empty() {
                    egui::Frame::none()
                        .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(if search_active {
                                    "No tags in matching search results."
                                } else {
                                    "No tags yet. Open Tags or Photo Properties to add keywords."
                                })
                                .size(11.0)
                                .color(palette::TEXT_MUTED),
                            );
                        });
                } else {
                    for tag in state.tags {
                        let is_selected = state
                            .selected_tag_key
                            .as_deref()
                            .map(|k| k == tag.canonical_key)
                            .unwrap_or(false);

                        if state.renaming_tag_key.as_deref() == Some(tag.canonical_key.as_str()) {
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                let resp = ui.add(
                                    egui::TextEdit::singleline(state.rename_tag_buf)
                                        .id(egui::Id::new("sidebar_tag_rename_input"))
                                        .desired_width((ui.available_width() - 56.0).max(70.0)),
                                );
                                let enter = resp.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                let esc = (resp.has_focus() || resp.lost_focus())
                                    && ui.input(|i| i.key_pressed(egui::Key::Escape));
                                if enter || ui.small_button("OK").clicked() {
                                    let new_name = state.rename_tag_buf.trim().to_string();
                                    if !new_name.is_empty() {
                                        action = Some(TreeAction::RenameTag {
                                            old_key: tag.canonical_key.clone(),
                                            new_name,
                                        });
                                    }
                                    *state.renaming_tag_key = None;
                                    state.rename_tag_buf.clear();
                                } else if esc {
                                    *state.renaming_tag_key = None;
                                    state.rename_tag_buf.clear();
                                }
                            });
                            continue;
                        }

                        let resp = draw_tag_row(
                            ui,
                            &tag.display_name,
                            tag.photo_count,
                            is_selected,
                        );
                        if resp.clicked() {
                            if is_selected {
                                action = Some(TreeAction::SelectTag(None));
                            } else {
                                action = Some(TreeAction::SelectTag(Some(tag.canonical_key.clone())));
                            }
                        }
                        resp.context_menu(|ui| {
                            if ui
                                .button(if is_selected {
                                    "Clear Tag Filter"
                                } else {
                                    "Filter by Tag"
                                })
                                .clicked()
                            {
                                action = Some(TreeAction::SelectTag(if is_selected {
                                    None
                                } else {
                                    Some(tag.canonical_key.clone())
                                }));
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Rename Tag...").clicked() {
                                *state.renaming_tag_key = Some(tag.canonical_key.clone());
                                *state.rename_tag_buf = tag.display_name.clone();
                                ui.close_menu();
                            }
                            if ui.button("Delete Tag from Library").clicked() {
                                action = Some(TreeAction::DeleteTag(tag.canonical_key.clone()));
                                ui.close_menu();
                            }
                        });
                    }
                }
            });
    }

    // Draggable vertical splitter above WATCH LIST section
    let (watch_drag_y, watch_drag_stopped) = draw_vertical_splitter(
        ui,
        "sidebar_watch_list_splitter",
        "Drag up or down to resize Watch List",
    );
    if watch_drag_y.abs() > 0.0 {
        if !*state.watch_list_expanded && watch_drag_y < -2.0 {
            *state.watch_list_expanded = true;
            *state.watch_list_height = MIN_WATCH_H;
        }
        if *state.watch_list_expanded {
            *state.watch_list_height =
                (*state.watch_list_height - watch_drag_y).clamp(MIN_WATCH_H, max_watch_h);
        }
    }
    if watch_drag_stopped {
        action = Some(TreeAction::SidebarLayoutChanged);
    }

    // Bottom Watch List Panel (minimizable with underscore icon)
    if draw_minimizable_category_header(
        ui,
        "WATCH LIST",
        state.watched_folders.len(),
        *state.watch_list_expanded,
    ) {
        *state.watch_list_expanded = !*state.watch_list_expanded;
        action = Some(TreeAction::SidebarLayoutChanged);
    }

    if *state.watch_list_expanded {
        ui.add_space(2.0);
        ui.vertical(|ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::vertical()
            .id_salt("watch_list_mini_scroll")
            .min_scrolled_height(watch_h)
            .max_height(watch_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if state.watched_folders.is_empty() {
                    egui::Frame::none()
                        .inner_margin(egui::Margin::symmetric(8.0, 2.0))
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(
                                        "No folders watched yet. Add a folder to index your photos.",
                                    )
                                    .size(11.5)
                                    .color(palette::TEXT_MUTED),
                                )
                                .wrap(),
                            );
                        });
                } else {
                    for wf in state.watched_folders {
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            let dot_col = match wf.mode {
                                WatchMode::ScanAlways => palette::BADGE_WATCH_ACTIVE,
                                WatchMode::ScanOnce => palette::BADGE_WATCH_ONCE,
                            };
                            let (dot_rect, _) =
                                ui.allocate_exact_size(Vec2::new(8.0, 14.0), Sense::hover());
                            ui.painter().circle_filled(dot_rect.center(), 3.5, dot_col);

                            let short = wf
                                .path
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| wf.path.to_string_lossy().to_string());
                            let resp = ui
                                .add(
                                    egui::Label::new(
                                        egui::RichText::new(short)
                                            .size(12.0)
                                            .color(palette::TEXT_PRIMARY),
                                    )
                                    .truncate()
                                    .sense(Sense::click()),
                                )
                                .on_hover_text(format!(
                                    "{} ({})\nRight-click for folder actions",
                                    wf.path.display(),
                                    wf.mode.label()
                                ));
                            let wf_key = normalize_folder_key(&wf.path);
                            if resp.clicked() {
                                action = Some(TreeAction::SelectFolder(wf_key.clone()));
                            }
                            attach_folder_context_menu(
                                &resp,
                                &wf_key,
                                Some(wf.mode),
                                false,
                                &mut action,
                            );
                        });
                    }
                }
            });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            let add_btn = egui::Button::new(
                egui::RichText::new("+ Add Folders")
                    .size(12.0)
                    .color(Color32::WHITE),
            )
            .fill(palette::ALIST_SELECTED)
            .rounding(Rounding::same(4.0));
            if ui
                .add(add_btn)
                .on_hover_text("Select one or more folders to watch (Ctrl/Shift-click)")
                .clicked()
            {
                action = Some(TreeAction::QuickAddFolder);
            }

            if ui
                .add(
                    egui::Button::new(egui::RichText::new("Manage...").size(12.0))
                        .rounding(Rounding::same(4.0)),
                )
                .clicked()
            {
                action = Some(TreeAction::OpenFolderManager);
            }

            if ui
                .add(
                    egui::Button::new(egui::RichText::new("Scan").size(12.0))
                        .rounding(Rounding::same(4.0)),
                )
                .on_hover_text("Rescan watched folders")
                .clicked()
            {
                action = Some(TreeAction::RescanAll);
            }
        });

        if state.active_watch_count > 0 {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(format!(
                        "Live watching {} folder{}",
                        state.active_watch_count,
                        if state.active_watch_count == 1 { "" } else { "s" }
                    ))
                    .size(11.0)
                    .color(palette::BADGE_WATCH_ACTIVE),
                );
            });
        }
        });
    }

    action
}

fn draw_vertical_splitter(ui: &mut Ui, id_salt: &str, tooltip: &str) -> (f32, bool) {
    let width = ui.available_width();
    let (_, rect) = ui.allocate_space(Vec2::new(width, 8.0));
    let resp = ui.interact(rect, ui.make_persistent_id(id_salt), Sense::drag());
    let active = resp.hovered() || resp.dragged();
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }

    let painter = ui.painter();
    let cy = rect.center().y;
    let line_col = if active {
        palette::ALIST_SELECTED
    } else {
        palette::BORDER_LIGHT
    };
    painter.line_segment(
        [Pos2::new(rect.left(), cy), Pos2::new(rect.right(), cy)],
        Stroke::new(if active { 1.5_f32 } else { 1.0_f32 }, line_col),
    );
    // Subtle centered grip pill so the resize handle is immediately discoverable
    let grip = Rect::from_center_size(Pos2::new(rect.center().x, cy), Vec2::new(28.0, 3.0));
    painter.rect_filled(
        grip,
        Rounding::same(1.5),
        if active {
            palette::ALIST_SELECTED
        } else {
            Color32::from_rgb(0xC2, 0xBE, 0xB6)
        },
    );

    let drag_y = if resp.dragged() {
        resp.drag_delta().y
    } else {
        0.0
    };
    let stopped = resp.drag_stopped();
    let _ = resp.on_hover_text(tooltip);
    (drag_y, stopped)
}

/// Draws a sidebar section header with item count and a crisp minimize (`_`) / restore (`+`)
/// icon button on the right edge so any section (Folders, Tags, Watch List) can be flattened
/// completely with one click without dragging.
fn draw_minimizable_category_header(
    ui: &mut Ui,
    title: &str,
    count: usize,
    expanded: bool,
) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 23.0), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        Rounding::ZERO,
        if resp.hovered() {
            palette::ALIST_HOVER_SOFT
        } else {
            palette::ALIST_CATEGORY_BG
        },
    );
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0_f32, palette::ALIST_DOT),
    );

    let cy = rect.center().y;
    let tri_x = rect.left() + 8.0;
    let tri_col = palette::ALAYOUT_TITLE_TEXT;
    if expanded {
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(tri_x, cy - 2.0),
                Pos2::new(tri_x + 7.0, cy - 2.0),
                Pos2::new(tri_x + 3.5, cy + 3.0),
            ],
            tri_col,
            Stroke::NONE,
        ));
    } else {
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(tri_x + 1.0, cy - 3.5),
                Pos2::new(tri_x + 6.5, cy),
                Pos2::new(tri_x + 1.0, cy + 3.5),
            ],
            tri_col,
            Stroke::NONE,
        ));
    }

    painter.text(
        Pos2::new(rect.left() + 19.0, cy),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(11.0),
        palette::ALAYOUT_TITLE_TEXT,
    );

    // Minimize (`_`) / Restore (`+`) vector icon button on the far right
    let icon_rect = Rect::from_center_size(Pos2::new(rect.right() - 13.0, cy), Vec2::new(15.0, 15.0));
    let pointer_on_icon = resp
        .hover_pos()
        .map(|p| icon_rect.contains(p))
        .unwrap_or(false);
    if pointer_on_icon {
        painter.rect_filled(
            icon_rect,
            Rounding::same(2.5),
            Color32::from_rgb(0xD8, 0xD3, 0xC9),
        );
    }
    let icon_col = if pointer_on_icon {
        palette::ALIST_SELECTED
    } else {
        palette::ALAYOUT_TITLE_TEXT
    };
    if expanded {
        // Classic horizontal underscore minimize bar (`_`)
        let y = icon_rect.bottom() - 4.0;
        painter.line_segment(
            [Pos2::new(icon_rect.left() + 3.0, y), Pos2::new(icon_rect.right() - 3.0, y)],
            Stroke::new(1.8_f32, icon_col),
        );
    } else {
        // Restore/expand vector plus (`+`)
        let c = icon_rect.center();
        painter.line_segment(
            [Pos2::new(c.x - 4.0, c.y), Pos2::new(c.x + 4.0, c.y)],
            Stroke::new(1.6_f32, icon_col),
        );
        painter.line_segment(
            [Pos2::new(c.x, c.y - 4.0), Pos2::new(c.x, c.y + 4.0)],
            Stroke::new(1.6_f32, icon_col),
        );
    }

    // Item count neatly positioned just to the left of the minimize/restore icon
    painter.text(
        Pos2::new(icon_rect.left() - 6.0, cy),
        egui::Align2::RIGHT_CENTER,
        format!("{}", count),
        egui::FontId::proportional(11.0),
        palette::TEXT_MUTED,
    );

    let tip = if expanded {
        format!("Click to minimize {}", title)
    } else {
        format!("Click to restore {}", title)
    };
    resp.on_hover_text(tip).clicked()
}

fn draw_tag_row(
    ui: &mut Ui,
    label: &str,
    count: usize,
    selected: bool,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, metrics::ALIST_ROW_HEIGHT), Sense::click());
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, Rounding::ZERO, palette::ALIST_SELECTED);
    } else if response.hovered() {
        painter.rect_filled(rect, Rounding::ZERO, palette::ALIST_HOVER_SOFT);
    }

    let cy = rect.center().y;
    let text_color = if selected {
        Color32::WHITE
    } else {
        palette::TEXT_PRIMARY
    };
    let muted_color = if selected {
        Color32::from_rgb(0xD8, 0xE8, 0xF2)
    } else {
        palette::TEXT_MUTED
    };

    // Crisp vector tag badge glyph
    let badge_x = rect.left() + 10.0;
    painter.text(
        Pos2::new(badge_x, cy),
        egui::Align2::LEFT_CENTER,
        "#",
        egui::FontId::proportional(12.0),
        if selected {
            Color32::WHITE
        } else {
            palette::ALIST_SELECTED
        },
    );

    let count_text = format!("({})", count);
    let count_galley = painter.layout_no_wrap(
        count_text,
        egui::FontId::proportional(11.0),
        muted_color,
    );
    let count_x = rect.right() - 8.0 - count_galley.size().x;
    painter.galley(
        Pos2::new(count_x, cy - count_galley.size().y * 0.5),
        count_galley,
        muted_color,
    );

    let label_x = badge_x + 12.0;
    let max_label_w = (count_x - label_x - 6.0).max(20.0);
    let clip = Rect::from_min_max(
        Pos2::new(label_x, rect.top()),
        Pos2::new(label_x + max_label_w, rect.bottom()),
    );
    painter.with_clip_rect(clip).text(
        Pos2::new(label_x, cy),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(metrics::ALIST_FONT_SIZE),
        text_color,
    );

    response.on_hover_text("Click to filter by tag • Right-click to rename or delete")
}

/// Returns whether a folder with `display_count` should be shown in the sidebar.
/// During an active search, zero-match folders are suppressed so only matching folders appear.
fn folder_visible_for_search(display_count: usize, search_active: bool) -> bool {
    !search_active || display_count > 0
}

fn render_folder_node(
    ui: &mut Ui,
    node: &FolderNode,
    depth: usize,
    selected_key: &Option<String>,
    expanded_keys: &mut HashSet<String>,
    search_counts: Option<&FolderSearchCounts>,
    action: &mut Option<TreeAction>,
) -> bool {
    let canon_key = canonical_folder_key(&node.key);
    let search_active = search_counts.is_some();
    let display_count = match search_counts {
        Some(sc) => *sc.subtree_by_canon.get(&canon_key).unwrap_or(&0),
        None => node.total_photo_count,
    };
    if !folder_visible_for_search(display_count, search_active) {
        return false;
    }

    let has_visible_children = match search_counts {
        Some(sc) => node.children.iter().any(|c| {
            let ck = canonical_folder_key(&c.key);
            *sc.subtree_by_canon.get(&ck).unwrap_or(&0) > 0
        }),
        None => !node.children.is_empty(),
    };
    let is_expanded = expanded_keys.contains(&canon_key);
    let is_selected = selected_key
        .as_deref()
        .map(|k| folder_keys_equal(k, &node.key))
        .unwrap_or(false);

    let tip = match node.watch_mode {
        Some(mode) => format!("{} ({})", node.full_path_display, mode.label()),
        None => node.full_path_display.clone(),
    };

    let (row_clicked, toggle_clicked, resp) = draw_tree_row(
        ui,
        depth,
        &node.name,
        Some(&tip),
        display_count,
        is_selected,
        has_visible_children,
        is_expanded,
        node.watch_mode,
        node.is_sample,
        search_active,
    );

    if toggle_clicked && has_visible_children {
        if is_expanded {
            expanded_keys.remove(&canon_key);
        } else {
            expanded_keys.insert(canon_key);
        }
    } else if row_clicked {
        *action = Some(TreeAction::SelectFolder(node.key.clone()));
    }
    attach_folder_context_menu(
        &resp,
        &node.key,
        node.watch_mode,
        node.is_sample,
        action,
    );

    if has_visible_children && is_expanded {
        for child in &node.children {
            render_folder_node(
                ui,
                child,
                depth + 1,
                selected_key,
                expanded_keys,
                search_counts,
                action,
            );
        }
    }
    true
}

fn attach_folder_context_menu(
    response: &egui::Response,
    folder_key: &str,
    watch_mode: Option<WatchMode>,
    is_sample: bool,
    action: &mut Option<TreeAction>,
) {
    let key = folder_key.to_string();
    response.context_menu(|ui| {
        ui.set_min_width(205.0);
        if is_sample {
            ui.label(
                egui::RichText::new("Built-in Sample Gallery")
                    .size(11.0)
                    .color(palette::TEXT_MUTED),
            );
            ui.separator();
            if ui.button("Refresh Thumbnails").clicked() {
                *action = Some(TreeAction::RefreshFolderThumbnails(key.clone()));
                ui.close_menu();
            }
            return;
        }

        if ui.button(platform::open_folder_label()).clicked() {
            *action = Some(TreeAction::OpenFolderInFileManager(key.clone()));
            ui.close_menu();
        }
        if ui.button(platform::open_terminal_label()).clicked() {
            *action = Some(TreeAction::OpenFolderInTerminal(key.clone()));
            ui.close_menu();
        }
        if ui.button("Copy Folder Path").clicked() {
            *action = Some(TreeAction::CopyFolderPath(key.clone()));
            ui.close_menu();
        }

        ui.separator();

        if ui.button("Refresh Thumbnails").clicked() {
            *action = Some(TreeAction::RefreshFolderThumbnails(key.clone()));
            ui.close_menu();
        }
        if ui.button("Rescan Folder").clicked() {
            *action = Some(TreeAction::RescanFolder(key.clone()));
            ui.close_menu();
        }
        if let Some(props_lbl) = platform::os_properties_label() {
            if ui.button(props_lbl).clicked() {
                *action = Some(TreeAction::OpenFolderOsProperties(key.clone()));
                ui.close_menu();
            }
        }

        ui.separator();

        match watch_mode {
            Some(mode) => {
                let next_mode = match mode {
                    WatchMode::ScanAlways => WatchMode::ScanOnce,
                    WatchMode::ScanOnce => WatchMode::ScanAlways,
                };
                if ui
                    .button(format!("Switch to {}", next_mode.label()))
                    .clicked()
                {
                    *action = Some(TreeAction::SetFolderWatchMode(key.clone(), next_mode));
                    ui.close_menu();
                }
                if ui
                    .button(
                        egui::RichText::new("Remove from Watch List...")
                            .color(Color32::from_rgb(0xA6, 0x3A, 0x33)),
                    )
                    .clicked()
                {
                    *action = Some(TreeAction::RequestRemoveFromWatchList(key.clone()));
                    ui.close_menu();
                }
            }
            None => {
                if ui.button("Add to Watch List (Scan Always)").clicked() {
                    *action = Some(TreeAction::AddFolderToWatchList(key.clone()));
                    ui.close_menu();
                }
            }
        }
    });
}

/// Draws a single folder row following `constants.ui`:
/// - Row height = 22px (`alist_height`)
/// - Indent = 17px per level (`alist_indent`)
/// - Selected = `#25648B` (`alist_selcolor_win`)
/// - Hover = `#E5E2DA` / `#83A7BD`
/// Returns `(row_clicked, disclose_toggle_clicked, response)`.
#[allow(clippy::too_many_arguments)]
fn draw_tree_row(
    ui: &mut Ui,
    depth: usize,
    label: &str,
    tooltip: Option<&str>,
    count: usize,
    selected: bool,
    has_children: bool,
    expanded: bool,
    watch_mode: Option<WatchMode>,
    is_sample: bool,
    search_active: bool,
) -> (bool, bool, egui::Response) {
    let width = ui.available_width();
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(width, metrics::ALIST_ROW_HEIGHT), Sense::click());
    if let Some(tip) = tooltip {
        response = response.on_hover_text(tip);
    }

    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, Rounding::ZERO, palette::ALIST_SELECTED);
    } else if response.hovered() {
        painter.rect_filled(rect, Rounding::ZERO, palette::ALIST_HOVER_SOFT);
    }

    let indent_x = rect.left() + 8.0 + (depth as f32 * metrics::ALIST_INDENT);
    let cy = rect.center().y;
    let text_color = if selected {
        Color32::WHITE
    } else if search_active && count == 0 {
        palette::TEXT_MUTED
    } else {
        palette::TEXT_PRIMARY
    };
    let count_color = if selected {
        Color32::from_rgb(0xD8, 0xE8, 0xF2)
    } else if search_active && count > 0 {
        palette::ALIST_SELECTED
    } else {
        palette::TEXT_MUTED
    };

    // Disclosure triangle hit area
    let toggle_rect = Rect::from_center_size(Pos2::new(indent_x + 5.0, cy), Vec2::new(14.0, 18.0));
    if has_children {
        let tri_color = if selected {
            Color32::WHITE
        } else {
            Color32::from_rgb(0x55, 0x55, 0x55)
        };
        if expanded {
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(indent_x + 2.0, cy - 2.5),
                    Pos2::new(indent_x + 9.0, cy - 2.5),
                    Pos2::new(indent_x + 5.5, cy + 3.0),
                ],
                tri_color,
                Stroke::NONE,
            ));
        } else {
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(indent_x + 3.0, cy - 4.0),
                    Pos2::new(indent_x + 8.5, cy),
                    Pos2::new(indent_x + 3.0, cy + 4.0),
                ],
                tri_color,
                Stroke::NONE,
            ));
        }
    }

    // Minimal crisp folder icon (vector rectangle + tab)
    let icon_x = indent_x + 15.0;
    let folder_col = if selected {
        Color32::from_rgb(0xE8, 0xD8, 0x9A)
    } else if is_sample {
        Color32::from_rgb(0x74, 0x9C, 0xB8)
    } else {
        Color32::from_rgb(0xD2, 0xAF, 0x56)
    };
    let tab = Rect::from_min_size(Pos2::new(icon_x, cy - 5.5), Vec2::new(6.0, 2.5));
    let body = Rect::from_min_size(Pos2::new(icon_x, cy - 3.5), Vec2::new(12.0, 9.0));
    painter.rect_filled(tab, Rounding::same(1.0), folder_col);
    painter.rect_filled(body, Rounding::same(1.5), folder_col);

    // Small watch status indicator dot on watched root folders
    if let Some(mode) = watch_mode {
        let badge_col = match mode {
            WatchMode::ScanAlways => palette::BADGE_WATCH_ACTIVE,
            WatchMode::ScanOnce => palette::BADGE_WATCH_ONCE,
        };
        painter.circle_filled(Pos2::new(icon_x + 11.5, cy + 4.5), 2.8, badge_col);
    }

    // Count on right
    let count_text = format!("({})", count);
    let count_galley = painter.layout_no_wrap(
        count_text,
        egui::FontId::proportional(11.0),
        count_color,
    );
    let count_x = rect.right() - 8.0 - count_galley.size().x;
    painter.galley(
        Pos2::new(count_x, cy - count_galley.size().y * 0.5),
        count_galley,
        count_color,
    );

    // Folder label (clipped cleanly before the count)
    let label_x = icon_x + 17.0;
    let max_label_w = (count_x - label_x - 6.0).max(20.0);
    let clip = Rect::from_min_max(
        Pos2::new(label_x, rect.top()),
        Pos2::new(label_x + max_label_w, rect.bottom()),
    );
    painter.with_clip_rect(clip).text(
        Pos2::new(label_x, cy),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(metrics::ALIST_FONT_SIZE),
        text_color,
    );

    let mut toggle_clicked = false;
    let mut row_clicked = false;
    if response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            if has_children && toggle_rect.contains(pos) {
                toggle_clicked = true;
            } else {
                row_clicked = true;
            }
        } else {
            row_clicked = true;
        }
    }
    if response.double_clicked() && has_children {
        toggle_clicked = true;
    }

    (row_clicked, toggle_clicked, response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_count_folders_are_suppressed_only_during_active_search() {
        // When no search is active, even 0-photo folders stay visible (e.g. empty watched roots).
        assert!(folder_visible_for_search(0, false));
        assert!(folder_visible_for_search(5, false));

        // During an active search, zero-match folders are suppressed while >0 folders remain visible.
        assert!(!folder_visible_for_search(0, true));
        assert!(folder_visible_for_search(1, true));
        assert!(folder_visible_for_search(42, true));
    }
}
