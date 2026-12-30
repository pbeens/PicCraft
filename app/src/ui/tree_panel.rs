use crate::model::{
    canonical_folder_key, canonical_key_is_within, folder_keys_equal, normalize_folder_key,
    FlatFolderEntry, FolderNode, SearchFolderVisibility, TreeViewMode, WatchMode, WatchedFolder,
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
    /// Indices of the matching photos, used to count matches in each album.
    pub matched: HashSet<usize>,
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
    SetSearchFolderVisibility(SearchFolderVisibility),
    CollapseAllSubfolders,
    ExpandAllSubfolders,
    CollapseFolderSubtree(String),
    // Folder right-click actions
    RequestNewFolder(String),
    RequestNewSubfolder(String),
    RequestRenameFolder(String),
    RequestDeleteFolder(String),
    DropPhotosOnFolder(String),
    // Albums
    SelectAlbum(String),
    NewAlbum,
    NewSmartAlbum,
    SyncSmartAlbum(String),
    /// Make a collage or web page of an album.
    CreateFromAlbum(String, crate::ui::library_view::Creation),
    EditSmartAlbum(String),
    TogglePinAlbum(String),
    RenameAlbum(String),
    DeleteAlbum(String),
    DropPhotosOnAlbum(String),
    OpenFolderInFileManager(String),
    OpenFolderInTerminal(String),
    CopyFolderPath(String),
    /// Save the picture on the clipboard in this folder.
    PastePicture(String),
    OpenFolderOsProperties(String),
    RefreshFolderThumbnails(String),
    /// Restore the Sample Gallery's tags, ratings, flags, captions and rotation to how they ship.
    RestoreSampleGallery,
    RescanFolder(String),
    ScanForRaw(String),
    StopIncludingRaw(String),
    ReviewRawPairs(String),
    SetFolderWatchMode(String, WatchMode),
    /// Hide (`true`) or show a watched root folder.
    SetFolderHidden(String, bool),
    AddFolderToWatchList(String),
    RequestRemoveFromWatchList(String),
    ExcludeFolderFromWatchList(String),
    SidebarLayoutChanged,
    CollapseSidebar,
}

/// The scroll requests below are shared, so tests that draw the folder list take turns.
#[cfg(test)]
pub static ONE_WINDOW: std::sync::Mutex<()> = std::sync::Mutex::new(());

static SCROLL_TO_SELECTED_FOLDER: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Asks the folder list to scroll the selected folder into view the next time its row is drawn
/// (used when the app selects a folder on the user's behalf, for example from Failed Files, and when
/// a photo in the selected folder is clicked).
pub fn request_scroll_to_selected_folder() {
    SCROLL_TO_SELECTED_FOLDER.store(true, std::sync::atomic::Ordering::Relaxed);
}

static SCROLL_TO_SELECTED_TAG: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Asks the tag list to scroll the selected tag into view the next time its row is drawn (used
/// when a tag is clicked in the photo list).
pub fn request_scroll_to_selected_tag() {
    SCROLL_TO_SELECTED_TAG.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Whether a folder's RAW files are listed, and which folder that was chosen on.
#[derive(Debug, PartialEq, Eq)]
pub enum RawInclusion {
    Off,
    /// Chosen on this folder, or on folders inside it.
    On,
    /// Chosen on this folder above it, so it can only be stopped there.
    FromParent(String),
}

pub fn raw_inclusion(folder_key: &str, raw_folders: &[String]) -> RawInclusion {
    let within = crate::model::folder_key_is_within;
    if let Some(parent) = raw_folders.iter()
        .find(|raw| within(folder_key, raw) && !within(raw, folder_key))
    {
        return RawInclusion::FromParent(parent.clone());
    }
    if raw_folders.iter().any(|raw| within(raw, folder_key)) { RawInclusion::On } else { RawInclusion::Off }
}

/// Tells the folder menus which folders were scanned for RAW.
pub fn set_raw_folders(ctx: &egui::Context, raw_folders: Vec<String>) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("raw_scan_folders"), std::sync::Arc::new(raw_folders)));
}

pub const REVIEW_HINT: &str = "Compare each RAW with its JPEG and delete the RAWs you don't need. Includes subfolders.";
pub const NO_PAIRS_HINT: &str = "No RAW/JPEG pairs are listed here. If the folder has RAW files, choose Scan for RAW first.";

fn open_menu_id() -> egui::Id { egui::Id::new("open_folder_menu") }
fn without_raw_id() -> egui::Id { egui::Id::new("folder_without_raw") }

/// The folder whose menu was drawn since the last call.
pub fn take_open_folder_menu(ctx: &egui::Context) -> Option<String> {
    ctx.data_mut(|d| d.remove_temp(open_menu_id()))
}

/// Names the folder known to hold no RAW files, so that its menu can grey out Scan for RAW.
pub fn set_folder_without_raw(ctx: &egui::Context, folder: Option<String>) {
    ctx.data_mut(|d| d.insert_temp(without_raw_id(), folder));
}

fn with_pairs_id() -> egui::Id { egui::Id::new("folder_with_raw_pairs") }

/// Names the folder known to list RAW/JPEG pairs, so that its menu can offer to review them.
pub fn set_folder_with_pairs(ctx: &egui::Context, folder: Option<String>) {
    ctx.data_mut(|d| d.insert_temp(with_pairs_id(), folder));
}

static FOCUS_FOLDER: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static SCROLL_TO_FOCUS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Marks the folder that holds the photo the user just clicked (while a different folder or All
/// Photos is shown). The folder list outlines it and scrolls it into view after each click.
/// `None` clears it.
pub fn set_focus_folder(canon_key: Option<String>) {
    if let Ok(mut f) = FOCUS_FOLDER.lock() {
        SCROLL_TO_FOCUS.store(canon_key.is_some(), std::sync::atomic::Ordering::Relaxed);
        *f = canon_key;
    }
}

/// Marks a row without selecting it.
fn paint_row_outline(rect: Rect, ui: &Ui) {
    ui.painter().rect_filled(
        rect,
        Rounding::ZERO,
        Color32::from_rgba_unmultiplied(0x25, 0x64, 0x8B, 38),
    );
    ui.painter().rect_stroke(
        rect.shrink(1.0),
        Rounding::same(2.0),
        Stroke::new(1.5_f32, palette::ALIST_SELECTED),
    );
}

/// Centres a row in the list, unless all of it is already showing.
fn scroll_row_into_view(resp: &egui::Response, ui: &Ui) {
    let shown = ui.clip_rect().y_range();
    if resp.rect.top() < shown.min || resp.rect.bottom() > shown.max {
        resp.scroll_to_me(Some(egui::Align::Center));
    }
}

/// Outlines the focused folder row and, after a click, scrolls it into view.
fn paint_focus_if_needed(canon_key: &str, is_selected: bool, resp: &egui::Response, ui: &Ui) {
    if is_selected {
        return;
    }
    let is_focus = FOCUS_FOLDER
        .lock()
        .map(|f| f.as_deref() == Some(canon_key))
        .unwrap_or(false);
    if !is_focus {
        return;
    }
    paint_row_outline(resp.rect, ui);
    if SCROLL_TO_FOCUS.swap(false, std::sync::atomic::Ordering::Relaxed) {
        scroll_row_into_view(resp, ui);
    }
}

fn scroll_if_requested(is_selected: bool, resp: &egui::Response, ui: &Ui) {
    if is_selected && SCROLL_TO_SELECTED_FOLDER.swap(false, std::sync::atomic::Ordering::Relaxed) {
        scroll_row_into_view(resp, ui);
    }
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
    /// Match counts for the Marks filter when there is no search. Changes the numbers only; which
    /// folders are listed stays the same.
    pub marks_counts: Option<&'a FolderSearchCounts>,
    pub active_watch_count: usize,
    pub tags: &'a [TagSummary],
    pub selected_tag_key: &'a Option<String>,
    /// List tags A to Z rather than most used first.
    pub tags_alphabetical: &'a mut bool,
    pub albums: &'a [crate::albums::AlbumSummary],
    /// Matching photos per album id while a search or the Marks filter is on.
    pub album_matches: Option<&'a HashMap<String, usize>>,
    /// Saved height of the Albums list (0 = fit its content).
    pub albums_height: &'a mut f32,
    pub selected_album_id: &'a Option<String>,
    pub folders_expanded: &'a mut bool,
    pub tags_expanded: &'a mut bool,
    pub watch_list_expanded: &'a mut bool,
    pub tags_height: &'a mut f32,
    pub watch_list_height: &'a mut f32,
    /// Quick filter text for the Watch List panel (session only).
    pub watch_filter: &'a mut String,
    pub renaming_tag_key: &'a mut Option<String>,
    pub rename_tag_buf: &'a mut String,
    pub is_dragging_photos: bool,
    pub newly_created_keys: &'a HashSet<String>,
    pub show_empty_folders_in_search: &'a mut bool,
    pub search_folder_visibility: SearchFolderVisibility,
}

/// Draws "Popular" and "A-Z" towards the right of the Tags header, whose top-left corner is
/// `header_min`. Returns true when the order changes.
fn draw_tag_sort_choice(ui: &mut Ui, header_min: Pos2, header_width: f32, alphabetical: &mut bool) -> bool {
    /// Room kept at the right for the tag count and the minimize button, plus a clear gap.
    const RIGHT_ROOM: f32 = 72.0;
    const SPACING: f32 = 4.0;
    let font = egui::FontId::proportional(11.0);
    let choices = [
        (false, "Popular", "Most used tags first"),
        (true, "A-Z", "Alphabetical"),
    ];
    let widths = choices.map(|(_, label, _)| {
        ui.painter()
            .layout_no_wrap(label.to_string(), font.clone(), palette::TEXT_MUTED)
            .size()
            .x
            + 8.0
    });
    let mut changed = false;
    // Never further left than the end of the "TAGS" title.
    let mut left = (header_min.x + header_width - RIGHT_ROOM - widths[0] - SPACING - widths[1])
        .max(header_min.x + 56.0);
    for ((value, label, hover), width) in choices.into_iter().zip(widths) {
        let rect = Rect::from_min_size(Pos2::new(left, header_min.y + 3.0), Vec2::new(width, 17.0));
        // Added after the header, so a click here sorts instead of minimizing the section.
        let resp = ui
            .interact(rect, ui.id().with(("tag_sort", label)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(hover);
        let chosen = *alphabetical == value;
        if chosen {
            ui.painter()
                .rect_filled(rect, Rounding::same(3.0), palette::ALIST_SELECTED);
        }
        let colour = if chosen {
            Color32::WHITE
        } else if resp.hovered() {
            palette::ALIST_SELECTED
        } else {
            palette::TEXT_MUTED
        };
        ui.painter()
            .text(rect.center(), egui::Align2::CENTER_CENTER, label, font.clone(), colour);
        if resp.clicked() && !chosen {
            *alphabetical = value;
            changed = true;
        }
        left = rect.right() + SPACING;
    }
    changed
}

/// Typing jumps around the sidebar tag list while it was the last thing clicked.
#[derive(Debug, Clone, Default)]
struct TagTyping {
    active: bool,
    /// Letters typed in quick succession, in lower case.
    typed: String,
    last_typed_at: f64,
    /// Canonical key of the tag jumped to, which is outlined.
    current: Option<String>,
}

/// A pause longer than this starts a new word.
const TAG_TYPING_PAUSE_SECS: f64 = 1.0;

fn tag_typing_id() -> egui::Id {
    egui::Id::new("sidebar_tag_typing")
}

/// True while letters and digits belong to the tag list, so they must not rate or flag photos.
pub fn tag_list_takes_typing(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<TagTyping>(tag_typing_id()))
        .is_some_and(|t| t.active)
}

/// Gives letters and digits back to the photo shortcuts.
pub fn stop_tag_list_typing(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<TagTyping>(tag_typing_id()));
}

impl TagTyping {
    /// Adds a typed character and returns the index of the tag to jump to. `names` are the tags in
    /// display order, in lower case; `from` is the outlined or selected tag.
    fn type_char(&mut self, ch: &str, now: f64, names: &[String], from: Option<usize>) -> Option<usize> {
        if now - self.last_typed_at > TAG_TYPING_PAUSE_SECS {
            self.typed.clear();
        }
        self.last_typed_at = now;
        let ch = ch.to_lowercase();
        self.typed.push_str(&ch);

        let first = |prefix: &str| names.iter().position(|n| n.starts_with(prefix));
        if self.typed != ch {
            // More of the same word. Stay on the current tag if it still fits.
            if let Some(i) = from.filter(|&i| names[i].starts_with(&self.typed)) {
                return Some(i);
            }
            if let Some(i) = first(&self.typed) {
                return Some(i);
            }
            if self.typed.replace(&ch, "").is_empty() {
                // The same letter again: step to the next match, as below.
                self.typed = ch.clone();
            } else {
                return None;
            }
        }
        // One letter: the first match, or the next one when already on a match.
        match from.filter(|&i| names[i].starts_with(&ch)) {
            Some(i) => (1..=names.len())
                .map(|step| (i + step) % names.len())
                .find(|&j| names[j].starts_with(&ch)),
            None => first(&ch),
        }
    }
}

/// Applies this frame's typing to the tag list. Returns the state and the key to scroll to, if any.
fn tag_list_typing(
    ui: &Ui,
    tags: &[&TagSummary],
    selected_key: Option<&str>,
) -> (TagTyping, Option<String>) {
    let mut typing: TagTyping = ui
        .ctx()
        .data(|d| d.get_temp(tag_typing_id()))
        .unwrap_or_default();
    if !typing.active || ui.ctx().wants_keyboard_input() {
        return (typing, None);
    }
    let (typed, now) = ui.input(|i| {
        let typed: Vec<String> = i
            .events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Text(t) if !i.modifiers.command && !i.modifiers.alt => Some(t.clone()),
                _ => None,
            })
            .filter(|t| !t.trim().is_empty() || !typing.typed.is_empty())
            .collect();
        (typed, i.time)
    });
    if typed.is_empty() {
        return (typing, None);
    }
    let names: Vec<String> = tags.iter().map(|t| t.display_name.to_lowercase()).collect();
    let mut jump = None;
    for ch in typed {
        let from = typing
            .current
            .as_deref()
            .or(selected_key)
            .and_then(|k| tags.iter().position(|t| t.canonical_key == k));
        if let Some(i) = typing.type_char(&ch, now, &names, from) {
            typing.current = Some(tags[i].canonical_key.clone());
            jump = typing.current.clone();
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(tag_typing_id(), typing.clone()));
    (typing, jump)
}

/// The tag list takes typing after a click in it, until something else is clicked.
fn update_tag_list_active(ui: &Ui, list_rect: Rect) {
    let Some(pos) = ui.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten())
    else {
        return;
    };
    if list_rect.contains(pos) && ui.ctx().layer_id_at(pos) == Some(ui.layer_id()) {
        let typing = TagTyping { active: true, ..Default::default() };
        ui.ctx().data_mut(|d| d.insert_temp(tag_typing_id(), typing));
    } else {
        stop_tag_list_typing(ui.ctx());
    }
}

/// The tags in display order. They arrive most used first.
fn sorted_tags(tags: &[TagSummary], alphabetical: bool) -> Vec<&TagSummary> {
    let mut sorted: Vec<&TagSummary> = tags.iter().collect();
    if alphabetical {
        sorted.sort_by_cached_key(|tag| tag.display_name.to_lowercase());
    }
    sorted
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
            .min_size(Vec2::new(44.0, 21.0));
            if ui.add(btn).on_hover_text(tip).clicked() {
                action = Some(TreeAction::SetTreeMode(mode));
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(6.0);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(20.0, 20.0), Sense::click());
            let color = if resp.hovered() { palette::ALIST_SELECTED } else { palette::ALAYOUT_TITLE_TEXT };
            if resp.hovered() { ui.painter().rect_filled(rect, Rounding::same(3.0), palette::ALIST_HOVER_SOFT); }
            crate::ui::right_panel::chevrons(ui.painter(), rect.center(), crate::ui::right_panel::Side::Left, 3.5, color);
            if resp.on_hover_text("Collapse the sidebar to the left edge").clicked() {
                action = Some(TreeAction::CollapseSidebar);
            }
            if state.tree_mode != TreeViewMode::FlatFolderView && !state.roots.is_empty() {
                // Expand all subfolders button (compact double-down chevron)
                let (exp_rect, exp_resp) =
                    ui.allocate_exact_size(Vec2::new(20.0, 20.0), Sense::click());
                {
                    let p = ui.painter();
                    if exp_resp.hovered() {
                        p.rect_filled(exp_rect, Rounding::same(3.0), palette::ALIST_HOVER_SOFT);
                    }
                    let col = if exp_resp.hovered() {
                        palette::ALIST_SELECTED
                    } else {
                        palette::ALAYOUT_TITLE_TEXT
                    };
                    let c = exp_rect.center();
                    for dy in [-3.0_f32, 2.0_f32] {
                        p.line_segment(
                            [Pos2::new(c.x - 4.0, c.y + dy - 1.5), Pos2::new(c.x, c.y + dy + 2.0)],
                            Stroke::new(1.5_f32, col),
                        );
                        p.line_segment(
                            [Pos2::new(c.x, c.y + dy + 2.0), Pos2::new(c.x + 4.0, c.y + dy - 1.5)],
                            Stroke::new(1.5_f32, col),
                        );
                    }
                }
                if exp_resp
                    .on_hover_text("Expand all subfolders")
                    .clicked()
                {
                    action = Some(TreeAction::ExpandAllSubfolders);
                }

                // Collapse all subfolders button (compact double-up chevron)
                let (col_rect, col_resp) =
                    ui.allocate_exact_size(Vec2::new(20.0, 20.0), Sense::click());
                {
                    let p = ui.painter();
                    if col_resp.hovered() {
                        p.rect_filled(col_rect, Rounding::same(3.0), palette::ALIST_HOVER_SOFT);
                    }
                    let col = if col_resp.hovered() {
                        palette::ALIST_SELECTED
                    } else {
                        palette::ALAYOUT_TITLE_TEXT
                    };
                    let c = col_rect.center();
                    for dy in [-2.0_f32, 3.0_f32] {
                        p.line_segment(
                            [Pos2::new(c.x - 4.0, c.y + dy + 1.5), Pos2::new(c.x, c.y + dy - 2.0)],
                            Stroke::new(1.5_f32, col),
                        );
                        p.line_segment(
                            [Pos2::new(c.x, c.y + dy - 2.0), Pos2::new(c.x + 4.0, c.y + dy + 1.5)],
                            Stroke::new(1.5_f32, col),
                        );
                    }
                }
                if col_resp
                    .on_hover_text("Collapse all subfolders")
                    .clicked()
                {
                    action = Some(TreeAction::CollapseAllSubfolders);
                }
            }
        });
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
    // ALBUMS section: a header plus a short list of its own (not resizable), carved out of the space
    // shared by the other sections.
    let albums_open_id = egui::Id::new("sidebar_albums_open");
    let albums_open: bool = ui.ctx().data_mut(|d| *d.get_persisted_mut_or(albums_open_id, true));
    const MIN_ALBUMS_H: f32 = 44.0;
    let albums_rows = (state.albums.len() + 1).min(5) as f32;
    let albums_auto_h = albums_rows * metrics::ALIST_ROW_HEIGHT + 6.0;
    let albums_full_h = (state.albums.len() + 1) as f32 * metrics::ALIST_ROW_HEIGHT + 6.0;
    let albums_list_h = if *state.albums_height > 0.0 {
        state.albums_height.clamp(MIN_ALBUMS_H, ui.available_height().max(MIN_ALBUMS_H) * 0.6)
    } else {
        albums_auto_h
    };
    // Splitter (8px) above the header plus the header itself.
    let albums_chrome = 8.0 + 23.0 + if albums_open { albums_list_h } else { 0.0 };
    let fixed_chrome = 69.0 + 16.0 + 14.0 + watch_footer_chrome + albums_chrome;
    let min_needed = (if folders_open { MIN_FOLDERS_H } else { 0.0 })
        + (if tags_open { MIN_TAGS_H } else { 0.0 })
        + (if watch_open { MIN_WATCH_H } else { 0.0 });
    let sidebar_h = ui.available_height();
    let distributable = (sidebar_h - fixed_chrome).max(min_needed);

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
        .or(state.marks_counts)
        .map(|sc| sc.total_matches)
        .unwrap_or(state.total_photo_count);
    let search_active = state.search_counts.is_some();
    let counting = search_active || state.marks_counts.is_some();
    let effective_visibility = if *state.show_empty_folders_in_search {
        SearchFolderVisibility::ShowAllFolders
    } else {
        state.search_folder_visibility
    };
    let selected_canon = state
        .selected_folder_key
        .as_deref()
        .map(canonical_folder_key);

    // Category header: Folders (minimizable with underscore icon)
    if draw_minimizable_category_header(ui, "FOLDERS", header_count, *state.folders_expanded)
    {
        *state.folders_expanded = !*state.folders_expanded;
        if *state.folders_expanded {
            // The others may have grown while it was closed.
            *state.tags_height = state.tags_height.min(sidebar_h / 4.0);
            *state.watch_list_height = state.watch_list_height.min(sidebar_h / 4.0);
        }
        action = Some(TreeAction::SidebarLayoutChanged);
    }

    // Compact search-mode folder visibility bar showing the active Folder Tree Visibility mode
    // (clickable to cycle) plus temporary Show Folder Targets override for drag/drop management.
    let target_bar_h = if *state.folders_expanded && search_active {
        24.0
    } else {
        0.0
    };
    if *state.folders_expanded && search_active {
        egui::Frame::none()
            .fill(if state.is_dragging_photos {
                Color32::from_rgb(0xDC, 0xEB, 0xF5)
            } else {
                Color32::from_rgb(0xEC, 0xEA, 0xE3)
            })
            .inner_margin(egui::Margin::symmetric(6.0, 2.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if state.is_dragging_photos {
                        ui.label(
                            egui::RichText::new("Drop mode: this folder and its subfolders")
                                .size(10.5)
                                .strong()
                                .color(palette::ALIST_SELECTED),
                        );
                    } else {
                        let vis = state.search_folder_visibility;
                        let pill_active = vis != SearchFolderVisibility::MatchingFoldersOnly;
                        let mode_btn = ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(format!("Tree: {}", vis.short_label()))
                                        .size(10.0)
                                        .color(if pill_active {
                                            Color32::WHITE
                                        } else {
                                            palette::TEXT_PRIMARY
                                        }),
                                )
                                .fill(if pill_active {
                                    palette::ALIST_SELECTED
                                } else {
                                    Color32::from_rgb(0xE2, 0xDF, 0xD7)
                                })
                                .rounding(Rounding::same(3.0)),
                            )
                            .on_hover_text(format!(
                                "Folder Tree Visibility: {}\n{}\nClick to switch mode (or configure in Search Options)",
                                vis.label(),
                                vis.tooltip()
                            ));
                        if mode_btn.clicked() {
                            *state.show_empty_folders_in_search = false;
                            action = Some(TreeAction::SetSearchFolderVisibility(vis.next()));
                        }

                        if vis == SearchFolderVisibility::MatchingFoldersOnly {
                            let cb = ui.checkbox(
                                state.show_empty_folders_in_search,
                                egui::RichText::new("Targets")
                                    .size(10.0)
                                    .color(palette::TEXT_PRIMARY),
                            );
                            cb.on_hover_text(
                                "Temporarily show empty and zero-match folders as targets while searching",
                            );
                        }
                    }
                });
            });
    }

    // Scrollable Folder Tree / Flat Folder List
    if *state.folders_expanded {
        let scroll_folders_h = (folders_h - target_bar_h).max(56.0);
        egui::ScrollArea::vertical()
            .id_salt("folder_tree_scroll")
            .min_scrolled_height(scroll_folders_h)
            .max_height(scroll_folders_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // "All Photos" top entry
                let all_selected = state.selected_folder_key.is_none() && state.selected_album_id.is_none();
                let all_count_label = format_folder_count_label(
                    header_count,
                    state.total_photo_count,
                    counting,
                );
                if draw_tree_row(
                    ui,
                    0,
                    "All Photos",
                    Some(if counting {
                        "Show all matching photos across every watched folder (matching / total)"
                    } else {
                        "Show photos from every watched folder"
                    }),
                    header_count,
                    &all_count_label,
                    None,
                    all_selected,
                    false,
                    false,
                    None,
                    counting,
                    false,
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
                                selected_canon.as_deref(),
                                state.expanded_keys,
                                state.search_counts,
                                state.marks_counts,
                                state.newly_created_keys,
                                effective_visibility,
                                state.is_dragging_photos,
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
                                        egui::RichText::new("No folders match your search. Switch Folder Tree Visibility to \"Show all folders\" to browse every folder.")
                                            .size(11.0)
                                            .color(palette::TEXT_MUTED),
                                    );
                                });
                        }
                    }
                    TreeViewMode::FlatFolderView => {
                        let mut rendered_any = false;
                        for entry in state.flat_folders {
                            let ck = canonical_folder_key(&entry.key);
                            let display_count = match state.search_counts.or(state.marks_counts) {
                                Some(sc) => *sc.direct_by_canon.get(&ck).unwrap_or(&0),
                                None => entry.photo_count,
                            };
                            let is_selected = selected_canon.as_deref() == Some(ck.as_str());
                            let is_in_selected_subtree = selected_canon
                                .as_deref()
                                .map(|sc_key| canonical_key_is_within(&ck, sc_key))
                                .unwrap_or(false);
                            let is_new = state.newly_created_keys.contains(&ck);
                            if !flat_folder_visible_in_search(
                                display_count,
                                search_active,
                                is_selected,
                                is_in_selected_subtree,
                                is_new,
                                effective_visibility,
                                state.is_dragging_photos,
                            ) {
                                continue;
                            }
                            rendered_any = true;
                            let count_label = format_folder_count_label(
                                display_count,
                                entry.photo_count,
                                counting,
                            );
                            let status_badge = folder_status_badge(
                                entry.photo_count,
                                is_new,
                                search_active,
                                is_selected,
                            );
                            let tip = match (entry.watch_mode, counting) {
                                (Some(mode), true) => format!(
                                    "{} ({})\n{} matching of {} total photo{}",
                                    entry.full_path_display,
                                    mode.label(),
                                    display_count,
                                    entry.photo_count,
                                    if entry.photo_count == 1 { "" } else { "s" }
                                ),
                                (Some(mode), false) => {
                                    format!("{} ({})", entry.full_path_display, mode.label())
                                }
                                (None, true) => format!(
                                    "{}\n{} matching of {} total photo{}",
                                    entry.full_path_display,
                                    display_count,
                                    entry.photo_count,
                                    if entry.photo_count == 1 { "" } else { "s" }
                                ),
                                (None, false) => entry.full_path_display.clone(),
                            };
                            let (clicked, _, resp) = draw_tree_row(
                                ui,
                                0,
                                &entry.name,
                                Some(&tip),
                                display_count,
                                &count_label,
                                status_badge,
                                is_selected,
                                false,
                                false,
                                entry.watch_mode,
                                counting,
                                state.is_dragging_photos,
                            );
                            scroll_if_requested(is_selected, &resp, ui);
                            paint_focus_if_needed(&ck, is_selected, &resp, ui);
                            if state.is_dragging_photos
                                && resp.rect.contains(
                                    ui.input(|i| i.pointer.hover_pos())
                                        .unwrap_or(Pos2::new(-10000.0, -10000.0)),
                                )
                                && ui.input(|i| i.pointer.any_released())
                            {
                                action = Some(TreeAction::DropPhotosOnFolder(entry.key.clone()));
                            } else if clicked {
                                action = Some(TreeAction::SelectFolder(entry.key.clone()));
                            }
                            attach_folder_context_menu(
                                &resp,
                                &entry.key,
                                entry.watch_mode,
                                false,
                                false,
                                &mut action,
                            );
                        }
                        if search_active && !rendered_any {
                            egui::Frame::none()
                                .inner_margin(egui::Margin::symmetric(12.0, 6.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new("No folders match your search. Enable \"Show Folder Targets\" above to view empty or zero-match folders.")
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
    let header_min = ui.cursor().min;
    let header_width = ui.available_width();
    if draw_minimizable_category_header(ui, "TAGS", state.tags.len(), *state.tags_expanded) {
        *state.tags_expanded = !*state.tags_expanded;
        if *state.tags_expanded { ask_to_fit(ui, "sidebar_tags"); }
        action = Some(TreeAction::SidebarLayoutChanged);
    }
    // The sort choice sits on the header itself, so it takes no room from the list.
    if *state.tags_expanded && draw_tag_sort_choice(ui, header_min, header_width, state.tags_alphabetical) {
        action = Some(TreeAction::SidebarLayoutChanged);
    }

    if *state.tags_expanded {
        let tags = sorted_tags(state.tags, *state.tags_alphabetical);
        let (typing, jump_to) = tag_list_typing(ui, &tags, state.selected_tag_key.as_deref());
        let list = egui::ScrollArea::vertical()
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
                                } else if state.marks_counts.is_some() {
                                    "No tags on photos matching the Ratings & Flags filter."
                                } else {
                                    "No tags yet. Open Tags or Photo Properties to add keywords."
                                })
                                .size(11.0)
                                .color(palette::TEXT_MUTED),
                            );
                        });
                } else {
                    for tag in tags {
                        let is_selected = state
                            .selected_tag_key
                            .as_deref()
                            .map(|keys| {
                                keys.split(crate::search_engine::TAG_FILTER_SEPARATOR)
                                    .any(|key| key == tag.canonical_key)
                            })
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
                            "#",
                            &tag.display_name,
                            &format!("({})", tag.photo_count),
                            is_selected,
                        );
                        if !is_selected && typing.current.as_deref() == Some(tag.canonical_key.as_str()) {
                            paint_row_outline(resp.rect, ui);
                        }
                        if is_selected && SCROLL_TO_SELECTED_TAG.swap(false, std::sync::atomic::Ordering::Relaxed) {
                            scroll_row_into_view(&resp, ui);
                        }
                        if jump_to.as_deref() == Some(tag.canonical_key.as_str()) {
                            resp.scroll_to_me(Some(egui::Align::TOP));
                        }
                        if resp.clicked() {
                            // The app toggles this one tag, preserving any other active tags.
                            action = Some(TreeAction::SelectTag(Some(tag.canonical_key.clone())));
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
                                action = Some(TreeAction::SelectTag(Some(tag.canonical_key.clone())));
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
        update_tag_list_active(ui, list.inner_rect);
        if tags_open && take_fit(ui, "sidebar_tags") {
            *state.tags_height = opened_height(list.content_size.y, tags_h, folders_open.then_some(folders_h), sidebar_h);
            action = action.or(Some(TreeAction::SidebarLayoutChanged));
        }
    }

    // Draggable splitter above the ALBUMS section: drag up for more albums, down for fewer.
    let (albums_drag_y, albums_drag_stopped) = draw_vertical_splitter(
        ui,
        "sidebar_albums_splitter",
        "Drag up or down to resize Albums (double-click to fit)",
    );
    if albums_drag_y.abs() > 0.0 && albums_open {
        let base = if *state.albums_height > 0.0 { *state.albums_height } else { albums_list_h };
        *state.albums_height = (base - albums_drag_y).clamp(MIN_ALBUMS_H, albums_full_h.max(MIN_ALBUMS_H) + 200.0);
    }
    if albums_drag_stopped {
        action = Some(TreeAction::SidebarLayoutChanged);
    }

    // ALBUMS section
    if draw_minimizable_category_header(ui, "ALBUMS", state.albums.len(), albums_open) {
        ui.ctx().data_mut(|d| d.insert_persisted(albums_open_id, !albums_open));
        if !albums_open { ask_to_fit(ui, "sidebar_albums"); }
    }
    if albums_open {
        let list = egui::ScrollArea::vertical()
            .id_salt("sidebar_albums_scroll")
            .min_scrolled_height(albums_list_h)
            .max_height(albums_list_h)
            // Keep the dragged height even when the albums don't fill it, so the Watch List stays put.
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::none()
                    .inner_margin(egui::Margin::symmetric(8.0, 2.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui
                                .small_button("+ New Album...")
                                .on_hover_text("Group photos from any folder without moving them")
                                .clicked()
                            {
                                action = Some(TreeAction::NewAlbum);
                            }
                            if ui
                                .small_button("New Smart...")
                                .on_hover_text("Save a rule that automatically finds matching photos")
                                .clicked()
                            {
                                action = Some(TreeAction::NewSmartAlbum);
                            }
                        });
                    });
                for album in state.albums {
                    let is_selected = state.selected_album_id.as_deref() == Some(album.id.as_str());
                    let matches = state
                        .album_matches
                        .map(|m| m.get(&album.id).copied().unwrap_or(0));
                    let count_label = format_folder_count_label(
                        matches.unwrap_or(album.count),
                        album.count,
                        matches.is_some(),
                    );
                    let resp = draw_tag_row(ui, if album.smart { "★" } else { "\u{2022}" }, &album.name, &count_label, is_selected);
                    let hovering_drop = state.is_dragging_photos
                        && resp.rect.contains(
                            ui.input(|i| i.pointer.hover_pos())
                                .unwrap_or(Pos2::new(-10000.0, -10000.0)),
                        );
                    if hovering_drop {
                        ui.painter().rect_stroke(
                            resp.rect.shrink(1.0),
                            Rounding::same(2.0),
                            Stroke::new(2.0_f32, palette::THUMB_SEL_OUTER),
                        );
                        if ui.input(|i| i.pointer.any_released()) {
                            action = Some(TreeAction::DropPhotosOnAlbum(album.id.clone()));
                        }
                    } else if resp.clicked() {
                        action = Some(TreeAction::SelectAlbum(album.id.clone()));
                    }
                    resp.context_menu(|ui| {
                        if album.smart {
                            if ui.button("Edit Smart Album...").clicked() {
                                action = Some(TreeAction::EditSmartAlbum(album.id.clone()));
                                ui.close_menu();
                            }
                            if ui.button("Sync Export Folder Now").clicked() {
                                action = Some(TreeAction::SyncSmartAlbum(album.id.clone()));
                                ui.close_menu();
                            }
                            ui.separator();
                        }
                        if !album.smart {
                            if ui
                                .button(if album.pinned {
                                    "Remove from Add to Albums panel"
                                } else {
                                    "Show in Add to Albums panel"
                                })
                                .on_hover_text("The Inspector on the right gets a one-click button for this album")
                                .clicked()
                            {
                                action = Some(TreeAction::TogglePinAlbum(album.id.clone()));
                                ui.close_menu();
                            }
                        }
                        if let Some(what) = crate::ui::library_view::create_menu(ui, album.count) {
                            action = Some(TreeAction::CreateFromAlbum(album.id.clone(), what));
                        }
                        ui.separator();
                        if ui.button("Rename Album...").clicked() {
                            action = Some(TreeAction::RenameAlbum(album.id.clone()));
                            ui.close_menu();
                        }
                        if ui.button("Delete Album").clicked() {
                            action = Some(TreeAction::DeleteAlbum(album.id.clone()));
                            ui.close_menu();
                        }
                    });
                }
            });
        if take_fit(ui, "sidebar_albums") {
            *state.albums_height = opened_height(list.content_size.y, albums_list_h, folders_open.then_some(folders_h), sidebar_h);
            action = action.or(Some(TreeAction::SidebarLayoutChanged));
        }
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
        if *state.watch_list_expanded { ask_to_fit(ui, "sidebar_watch"); }
        action = Some(TreeAction::SidebarLayoutChanged);
    }

    if *state.watch_list_expanded {
        ui.add_space(2.0);
        ui.vertical(|ui| {
        ui.set_width(ui.available_width());
        // Quick filter, for long Watch Lists (for example type "1975").
        let show_filter = state.watched_folders.len() > 1;
        if show_filter {
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.add(
                    egui::TextEdit::singleline(state.watch_filter)
                        .hint_text("Filter watched folders...")
                        .desired_width((ui.available_width() - 30.0).max(60.0)),
                );
                if !state.watch_filter.is_empty() && ui.small_button("x").on_hover_text("Clear filter").clicked() {
                    state.watch_filter.clear();
                }
            });
        }
        let list_h = if show_filter { (watch_h - 24.0).max(40.0) } else { watch_h };
        let filter_text = state.watch_filter.clone();
        let list = egui::ScrollArea::vertical()
            .id_salt("watch_list_mini_scroll")
            .min_scrolled_height(list_h)
            .max_height(list_h)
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
                    let mut shown = 0usize;
                    for wf in state
                        .watched_folders
                        .iter()
                        .filter(|w| crate::model::watched_folder_matches_filter(w, &filter_text))
                    {
                        shown += 1;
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
                            let mut text = egui::RichText::new(short).size(12.0);
                            text = if wf.hidden {
                                text.italics().color(palette::TEXT_MUTED)
                            } else {
                                text.color(palette::TEXT_PRIMARY)
                            };
                            let status = if wf.hidden {
                                format!("{}, Hidden", wf.mode.label())
                            } else {
                                wf.mode.label().to_string()
                            };
                            let hover = if wf.hidden {
                                format!(
                                    "{} ({})\nHidden: still scanned and thumbnailed, but not shown in the folder list, grid, or search.\nRight-click and untick Watch List > Hide to show it.",
                                    wf.path.display(),
                                    status
                                )
                            } else {
                                format!(
                                    "{} ({})\nRight-click for folder actions",
                                    wf.path.display(),
                                    status
                                )
                            };
                            let resp = ui
                                .add(egui::Label::new(text).truncate().sense(Sense::click()))
                                .on_hover_text(hover);
                            if wf.hidden {
                                ui.label(
                                    egui::RichText::new("hidden")
                                        .size(10.5)
                                        .color(palette::TEXT_MUTED),
                                );
                            }
                            let wf_key = normalize_folder_key(&wf.path);
                            // A hidden folder has nothing to browse, so clicking does not select it.
                            if resp.clicked() && !wf.hidden {
                                action = Some(TreeAction::SelectFolder(wf_key.clone()));
                            }
                            attach_folder_context_menu(
                                &resp,
                                &wf_key,
                                Some(wf.mode),
                                wf.hidden,
                                true,
                                &mut action,
                            );
                        });
                    }
                    if shown == 0 {
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new("No watched folders match the filter.")
                                    .size(11.5)
                                    .italics()
                                    .color(palette::TEXT_MUTED),
                            );
                        });
                    }
                }
            });
        if watch_open && take_fit(ui, "sidebar_watch") {
            let content = list.content_size.y + watch_h - list_h;
            *state.watch_list_height = opened_height(content, watch_h, folders_open.then_some(folders_h), sidebar_h);
            action = action.take().or(Some(TreeAction::SidebarLayoutChanged));
        }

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
                .on_hover_text(crate::platform::keys("Select one or more folders to watch (Ctrl/Shift-click)"))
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

/// Asks for a section that is being opened to be made as tall as what is in it. That is only known
/// once it has been drawn, when `take_fit` answers.
pub(crate) fn ask_to_fit(ui: &Ui, section: &str) {
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(("fit_section", section)), true));
}

pub(crate) fn take_fit(ui: &Ui, section: &str) -> bool {
    let asked = ui.ctx().data_mut(|d| d.remove_temp::<bool>(egui::Id::new(("fit_section", section)))).is_some();
    if asked { ui.ctx().request_repaint(); }
    asked
}

/// The height for a sidebar section that was just opened: all of it, if that leaves the folders a
/// third of the sidebar. `folders` is their height now, if they are open.
fn opened_height(content: f32, own: f32, folders: Option<f32>, sidebar: f32) -> f32 {
    const A_FEW_ROWS: f32 = 100.0;
    let room = folders.map_or(sidebar, |f| f + own - sidebar / 3.0);
    content.min(room.max(A_FEW_ROWS))
}

pub(crate) fn draw_vertical_splitter(ui: &mut Ui, id_salt: &str, tooltip: &str) -> (f32, bool) {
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
    let badge = count.to_string();
    draw_minimizable_section_header(ui, title, Some(&badge), expanded)
}

/// Shared minimizable section header used by both the left sidebar and right inspector panel.
pub(crate) fn draw_minimizable_section_header(
    ui: &mut Ui,
    title: &str,
    badge: Option<&str>,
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
    if title == crate::ui::map_pane::NO_GPS_TITLE {
        // Nothing to open.
    } else if expanded {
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

    // Optional badge/count neatly positioned just to the left of the minimize/restore icon
    if let Some(badge_txt) = badge {
        painter.text(
            Pos2::new(icon_rect.left() - 6.0, cy),
            egui::Align2::RIGHT_CENTER,
            badge_txt,
            egui::FontId::proportional(11.0),
            palette::TEXT_MUTED,
        );
    }

    let mut tip = if expanded {
        format!("Click to minimize {}", title)
    } else {
        format!("Click to restore {}", title)
    };
    if title == crate::ui::map_pane::NO_GPS_TITLE { tip = crate::ui::map_pane::NO_GPS.into(); }
    if title == "ADD TO ALBUMS" {
        tip.push_str(
            "\n\nTo put an album in this panel, right-click it in the Albums list on the left and choose \"Show in Add to Albums panel\".",
        );
    }
    if title == "RECOMMENDED TAGS" {
        tip.push_str(
            "\n\nHow these are chosen: PicCraft looks at your own tagging and suggests tags that often appear on the same photos as the tags on the selected photo(s), with a boost for tags used in the current folder. It all happens on your computer.",
        );
    }
    resp.on_hover_text(tip).clicked()
}

fn draw_tag_row(
    ui: &mut Ui,
    glyph: &str,
    label: &str,
    count_text: &str,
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
        glyph,
        egui::FontId::proportional(12.0),
        if selected {
            Color32::WHITE
        } else {
            palette::ALIST_SELECTED
        },
    );

    let count_galley = painter.layout_no_wrap(
        count_text.to_owned(),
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

    response.on_hover_text("Click to filter by tag • Right-click to rename or delete\nAfter clicking, type a letter to jump to tags that start with it")
}

/// Formats a folder's count badge clearly distinguishing matching-search photos from total photos.
/// - Normal view: `"(total)"`
/// - Search active & empty folder (`total == 0`): `"(0)"`
/// - Search active & partial/zero match (`match_count != total`): `"(match/total)"`
/// - Search active & all photos match (`match_count == total`): `"(match)"`
pub fn format_folder_count_label(
    match_count: usize,
    total_count: usize,
    search_active: bool,
) -> String {
    if !search_active {
        format!("({})", total_count)
    } else if total_count == 0 {
        "(0)".to_string()
    } else if match_count == total_count {
        format!("({})", match_count)
    } else {
        format!("({}/{})", match_count, total_count)
    }
}

/// Optional status pill (`"New"` or `"Empty"`) for empty or newly created folders.
fn folder_status_badge(
    total_count: usize,
    is_newly_created: bool,
    search_active: bool,
    is_selected: bool,
) -> Option<(&'static str, Color32)> {
    if is_newly_created && total_count == 0 {
        Some(("New", Color32::from_rgb(0x2E, 0x7D, 0x47)))
    } else if total_count == 0 && (search_active || is_selected) {
        Some(("Empty", Color32::from_rgb(0x7A, 0x6E, 0x5D)))
    } else {
        None
    }
}

/// Returns whether a flat-view folder entry should be visible during search
/// according to the active `SearchFolderVisibility` mode.
pub fn flat_folder_visible_in_search(
    display_count: usize,
    search_active: bool,
    is_selected: bool,
    is_in_selected_subtree: bool,
    is_newly_created: bool,
    visibility: SearchFolderVisibility,
    is_valid_drop_target: bool,
) -> bool {
    if !search_active {
        return true;
    }
    // While photos are being dragged during a search, keep the folder you are working in and its
    // subfolders visible as drop targets (instead of revealing the whole library, which scrolls the
    // tree away). Choose "All folders" in the Tree switch to see every possible destination.
    let visibility = if is_valid_drop_target && visibility == SearchFolderVisibility::MatchingFoldersOnly {
        SearchFolderVisibility::ShowSelectedAndDescendants
    } else {
        visibility
    };
    match visibility {
        SearchFolderVisibility::ShowAllFolders => true,
        SearchFolderVisibility::MatchingFoldersOnly => {
            display_count > 0 || is_selected || is_newly_created
        }
        SearchFolderVisibility::ShowSelectedAndDescendants => {
            display_count > 0 || is_selected || is_in_selected_subtree || is_newly_created
        }
    }
}

/// Recursively determines whether a folder tree node should be visible during an active search
/// under the selected `SearchFolderVisibility` mode.
/// - `ShowAllFolders`: displays every folder in the tree.
/// - `MatchingFoldersOnly`: displays folders with matches, plus selected/newly created folders,
///   drag-and-drop targets, and any ancestor of a visible descendant.
/// - `ShowSelectedAndDescendants`: displays the selected folder and its complete subtree (including
///   empty and zero-match subfolders), plus matching/newly created folders and drag targets.
pub fn folder_node_visible_in_search(
    node: &FolderNode,
    search_counts: Option<&FolderSearchCounts>,
    selected_canon: Option<&str>,
    newly_created_keys: &HashSet<String>,
    visibility: SearchFolderVisibility,
    is_dragging_photos: bool,
) -> bool {
    let Some(sc) = search_counts else {
        return true;
    };
    // While photos are being dragged, the selected folder's subfolders stay visible as drop
    // targets; the rest of the library stays as it was so the tree does not jump (see
    // `flat_folder_visible_in_search`).
    let visibility = if is_dragging_photos && visibility == SearchFolderVisibility::MatchingFoldersOnly {
        SearchFolderVisibility::ShowSelectedAndDescendants
    } else {
        visibility
    };
    if visibility == SearchFolderVisibility::ShowAllFolders {
        return true;
    }
    let canon_key = canonical_folder_key(&node.key);
    if *sc.subtree_by_canon.get(&canon_key).unwrap_or(&0) > 0 {
        return true;
    }
    if selected_canon == Some(canon_key.as_str()) {
        return true;
    }
    if visibility == SearchFolderVisibility::ShowSelectedAndDescendants {
        if let Some(sel) = selected_canon {
            if canonical_key_is_within(&canon_key, sel) {
                return true;
            }
        }
    }
    if newly_created_keys.contains(&canon_key) {
        return true;
    }
    node.children.iter().any(|child| {
        folder_node_visible_in_search(
            child,
            search_counts,
            selected_canon,
            newly_created_keys,
            visibility,
            is_dragging_photos,
        )
    })
}

#[allow(clippy::too_many_arguments)]
fn render_folder_node(
    ui: &mut Ui,
    node: &FolderNode,
    depth: usize,
    selected_key: &Option<String>,
    selected_canon: Option<&str>,
    expanded_keys: &mut HashSet<String>,
    search_counts: Option<&FolderSearchCounts>,
    marks_counts: Option<&FolderSearchCounts>,
    newly_created_keys: &HashSet<String>,
    visibility: SearchFolderVisibility,
    is_dragging_photos: bool,
    action: &mut Option<TreeAction>,
) -> bool {
    let canon_key = canonical_folder_key(&node.key);
    let search_active = search_counts.is_some();
    if !folder_node_visible_in_search(
        node,
        search_counts,
        selected_canon,
        newly_created_keys,
        visibility,
        is_dragging_photos,
    ) {
        return false;
    }
    let counting = search_active || marks_counts.is_some();
    let display_count = match search_counts.or(marks_counts) {
        Some(sc) => *sc.subtree_by_canon.get(&canon_key).unwrap_or(&0),
        None => node.total_photo_count,
    };

    let has_visible_children = node.children.iter().any(|c| {
        folder_node_visible_in_search(
            c,
            search_counts,
            selected_canon,
            newly_created_keys,
            visibility,
            is_dragging_photos,
        )
    });
    let is_expanded = expanded_keys.contains(&canon_key);
    let is_selected = selected_key
        .as_deref()
        .map(|k| folder_keys_equal(k, &node.key))
        .unwrap_or(false);
    let is_new = newly_created_keys.contains(&canon_key);
    let count_label = format_folder_count_label(display_count, node.total_photo_count, counting);
    let status_badge = folder_status_badge(node.total_photo_count, is_new, search_active, is_selected);

    let tip = match (node.watch_mode, counting) {
        (Some(mode), true) => format!(
            "{} ({})\n{} matching of {} total photo{}",
            node.full_path_display,
            mode.label(),
            display_count,
            node.total_photo_count,
            if node.total_photo_count == 1 { "" } else { "s" }
        ),
        (Some(mode), false) => format!("{} ({})", node.full_path_display, mode.label()),
        (None, true) => format!(
            "{}\n{} matching of {} total photo{}",
            node.full_path_display,
            display_count,
            node.total_photo_count,
            if node.total_photo_count == 1 { "" } else { "s" }
        ),
        (None, false) => node.full_path_display.clone(),
    };

    let drop_enabled = is_dragging_photos;
    let (row_clicked, toggle_clicked, resp) = draw_tree_row(
        ui,
        depth,
        &node.name,
        Some(&tip),
        display_count,
        &count_label,
        status_badge,
        is_selected,
        has_visible_children,
        is_expanded,
        node.watch_mode,
        counting,
        drop_enabled,
    );

    scroll_if_requested(is_selected, &resp, ui);
    paint_focus_if_needed(&canon_key, is_selected, &resp, ui);
    if drop_enabled
        && resp.rect.contains(
            ui.input(|i| i.pointer.hover_pos())
                .unwrap_or(Pos2::new(-10000.0, -10000.0)),
        )
        && ui.input(|i| i.pointer.any_released())
    {
        *action = Some(TreeAction::DropPhotosOnFolder(node.key.clone()));
    } else if toggle_clicked && has_visible_children {
        if is_expanded {
            expanded_keys.remove(&canon_key);
        } else {
            expanded_keys.insert(canon_key);
        }
        *action = Some(TreeAction::SidebarLayoutChanged);
    } else if row_clicked {
        *action = Some(TreeAction::SelectFolder(node.key.clone()));
    }
    attach_folder_context_menu(
        &resp,
        &node.key,
        node.watch_mode,
        false,
        has_visible_children,
        action,
    );

    if has_visible_children && is_expanded {
        for child in &node.children {
            render_folder_node(
                ui,
                child,
                depth + 1,
                selected_key,
                selected_canon,
                expanded_keys,
                search_counts,
                marks_counts,
                newly_created_keys,
                visibility,
                is_dragging_photos,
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
    hidden: bool,
    has_children: bool,
    action: &mut Option<TreeAction>,
) {
    let key = folder_key.to_string();
    response.context_menu(|ui| {
        ui.set_min_width(205.0);
        if ui.button("New Folder...").clicked() {
            *action = Some(TreeAction::RequestNewFolder(key.clone()));
            ui.close_menu();
        }
        if ui.button("New Subfolder...").clicked() {
            *action = Some(TreeAction::RequestNewSubfolder(key.clone()));
            ui.close_menu();
        }
        if ui.button("Rename Folder...").clicked() {
            *action = Some(TreeAction::RequestRenameFolder(key.clone()));
            ui.close_menu();
        }
        let delete = egui::RichText::new("Delete Folder...").color(Color32::from_rgb(0xA6, 0x3A, 0x33));
        if ui
            .button(delete)
            .on_hover_text(format!("Move this folder and everything in it to the {}.", platform::trash_name()))
            .clicked()
        {
            *action = Some(TreeAction::RequestDeleteFolder(key.clone()));
            ui.close_menu();
        }

        ui.separator();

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
        if ui.button("Paste Picture")
            .on_hover_text("Save the picture you copied in this folder, named with the date and time. Photos become JPEG files, and screenshots and drawings PNG.")
            .clicked()
        {
            *action = Some(TreeAction::PastePicture(key.clone()));
            ui.close_menu();
        }

        ui.separator();

        if has_children && ui.button("Collapse Subfolders").clicked() {
            *action = Some(TreeAction::CollapseFolderSubtree(key.clone()));
            ui.close_menu();
        }
        if ui.button("Collapse All Subfolders").clicked() {
            *action = Some(TreeAction::CollapseAllSubfolders);
            ui.close_menu();
        }
        if ui.button("Expand All Subfolders").clicked() {
            *action = Some(TreeAction::ExpandAllSubfolders);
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
        ui.data_mut(|d| d.insert_temp(open_menu_id(), key.clone()));
        let without_raw: Option<String> = ui.data(|d| d.get_temp(without_raw_id())).flatten();
        if ui.add_enabled(without_raw.as_ref() != Some(&key), egui::Button::new("Scan for RAW"))
            .on_hover_text("Add the camera RAW files in this folder and its subfolders. Like a Lightroom import, this takes time, and a large folder can take a long time.")
            .on_disabled_hover_text("There are no RAW files in this folder or its subfolders.")
            .clicked()
        {
            *action = Some(TreeAction::ScanForRaw(key.clone()));
            ui.close_menu();
        }
        let raw_folders: std::sync::Arc<Vec<String>> = ui
            .data(|d| d.get_temp(egui::Id::new("raw_scan_folders")))
            .unwrap_or_default();
        let inclusion = raw_inclusion(&key, &raw_folders);
        if inclusion != RawInclusion::Off {
            let button = ui
                .add_enabled(inclusion == RawInclusion::On, egui::Button::new("Stop Including RAW"))
                .on_hover_text("Take the RAW files in this folder and its subfolders out of PicCraft. The files and their tags and ratings are kept. Scan for RAW brings them back.");
            let button = match &inclusion {
                RawInclusion::FromParent(parent) => button.on_disabled_hover_text(format!(
                    "RAW files are included here because of {parent}. Right-click that folder to stop."
                )),
                _ => button,
            };
            if button.clicked() {
                *action = Some(TreeAction::StopIncludingRaw(key.clone()));
                ui.close_menu();
            }
        }
        let with_pairs: Option<String> = ui.data(|d| d.get_temp(with_pairs_id())).flatten();
        if ui.add_enabled(with_pairs.as_ref() == Some(&key), egui::Button::new("Review RAW/JPEG Pairs..."))
            .on_hover_text(REVIEW_HINT)
            .on_disabled_hover_text(NO_PAIRS_HINT)
            .clicked()
        {
            *action = Some(TreeAction::ReviewRawPairs(key.clone()));
            ui.close_menu();
        }
        if let Some(props_lbl) = platform::os_properties_label() {
            if ui.button(props_lbl).clicked() {
                *action = Some(TreeAction::OpenFolderOsProperties(key.clone()));
                ui.close_menu();
            }
        }

        ui.separator();

        if crate::sample_gallery::is_gallery_folder(&key) {
            if ui
                .button("Reset Sample Gallery")
                .on_hover_text("Put the sample folder back the way it shipped. Your own photos are not affected.")
                .clicked()
            {
                *action = Some(TreeAction::RestoreSampleGallery);
                ui.close_menu();
            }
            ui.separator();
        }

        match watch_mode {
            Some(mode) => {
                ui.menu_button("Watch List", |ui| {
                    ui.set_min_width(190.0);
                    for m in [WatchMode::ScanAlways, WatchMode::ScanOnce] {
                        if ui.radio(mode == m, m.label()).clicked() {
                            if mode != m {
                                *action = Some(TreeAction::SetFolderWatchMode(key.clone(), m));
                            }
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    let mut hide_checked = hidden;
                    if ui
                        .checkbox(&mut hide_checked, "Hide")
                        .on_hover_text(
                            "Keep scanning this folder and preparing its thumbnails, but leave it out of the folder list, grid, and search. Untick to show it again.",
                        )
                        .clicked()
                    {
                        *action = Some(TreeAction::SetFolderHidden(key.clone(), !hidden));
                        ui.close_menu();
                    }
                    ui.separator();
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
                });
            }
            None => {
                if ui.button("Add to Watch List (Scan Always)").clicked() {
                    *action = Some(TreeAction::AddFolderToWatchList(key.clone()));
                    ui.close_menu();
                }
                if ui
                    .button(
                        egui::RichText::new("Exclude from Watch List")
                            .color(Color32::from_rgb(0xA6, 0x3A, 0x33)),
                    )
                    .on_hover_text(
                        "Stop scanning and showing this folder (and its subfolders) while keeping the rest of its watched parent. Restore it any time in Folder Manager.",
                    )
                    .clicked()
                {
                    *action = Some(TreeAction::ExcludeFolderFromWatchList(key.clone()));
                    ui.close_menu();
                }
            }
        }
    });
}

/// Horizontal indent for a folder row at `depth`. Uses the normal per-level indent until the
/// nesting would squeeze the folder name out of the row, then shrinks each level's step so the
/// name stays visible however deep the folder is (there is no horizontal scrolling).
fn tree_indent_px(depth: usize, row_width: f32) -> f32 {
    // Room reserved for the disclosure arrow, folder icon, count, and a readable part of the name.
    const RESERVED: f32 = 8.0 + 15.0 + 18.0 + 40.0 + 90.0;
    let max_indent = (row_width - RESERVED).max(24.0);
    let natural = depth as f32 * metrics::ALIST_INDENT;
    if natural <= max_indent || depth == 0 {
        return natural;
    }
    let step = (max_indent / depth as f32).clamp(2.5, metrics::ALIST_INDENT);
    (depth as f32 * step).min(max_indent)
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
    count_text: &str,
    status_badge: Option<(&str, Color32)>,
    selected: bool,
    has_children: bool,
    expanded: bool,
    watch_mode: Option<WatchMode>,
    search_active: bool,
    drop_target_active: bool,
) -> (bool, bool, egui::Response) {
    let width = ui.available_width();
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(width, metrics::ALIST_ROW_HEIGHT), Sense::click());
    if let Some(tip) = tooltip {
        response = response.on_hover_text(tip);
    }

    let drop_hovered = drop_target_active
        && ui
            .input(|i| i.pointer.hover_pos())
            .map(|p| rect.contains(p))
            .unwrap_or(false);

    let painter = ui.painter();
    if drop_hovered {
        painter.rect_filled(
            rect,
            Rounding::same(2.0),
            Color32::from_rgba_unmultiplied(0x25, 0x64, 0x8B, 52),
        );
        painter.rect_stroke(
            rect.shrink(1.0),
            Rounding::same(2.0),
            Stroke::new(2.0_f32, palette::THUMB_SEL_OUTER),
        );
    } else if selected {
        painter.rect_filled(rect, Rounding::ZERO, palette::ALIST_SELECTED);
    } else if response.hovered() {
        painter.rect_filled(rect, Rounding::ZERO, palette::ALIST_HOVER_SOFT);
    }

    let indent_x = rect.left() + 8.0 + tree_indent_px(depth, width);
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
    let count_galley = painter.layout_no_wrap(
        count_text.to_string(),
        egui::FontId::proportional(11.0),
        count_color,
    );
    let count_x = rect.right() - 8.0 - count_galley.size().x;
    painter.galley(
        Pos2::new(count_x, cy - count_galley.size().y * 0.5),
        count_galley,
        count_color,
    );

    // Optional "New" or "Empty" pill immediately to the left of the count
    let mut right_limit = count_x;
    if let Some((badge_txt, badge_bg)) = status_badge {
        let fg = if selected {
            palette::ALIST_SELECTED
        } else {
            Color32::WHITE
        };
        let bg = if selected { Color32::WHITE } else { badge_bg };
        let b_galley =
            painter.layout_no_wrap(badge_txt.to_string(), egui::FontId::proportional(9.5), fg);
        let bw = b_galley.size().x + 8.0;
        let bh = 14.0;
        let bx = right_limit - 5.0 - bw;
        let b_rect = Rect::from_min_size(Pos2::new(bx, cy - bh * 0.5), Vec2::new(bw, bh));
        painter.rect_filled(b_rect, Rounding::same(6.0), bg);
        painter.galley(
            Pos2::new(bx + 4.0, cy - b_galley.size().y * 0.5),
            b_galley,
            fg,
        );
        right_limit = bx;
    }

    // Folder label (clipped cleanly before any badge and count)
    let label_x = icon_x + 17.0;
    let max_label_w = (right_limit - label_x - 6.0).max(20.0);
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
    fn typing_jumps_to_tags_by_first_letters() {
        let names: Vec<String> = ["1959", "1960", "1965", "autumn", "banff", "beach", "boats", "city"]
            .map(String::from)
            .to_vec();
        let mut t = TagTyping::default();
        // From 1959, B goes to the first B tag; B again steps through them and back round.
        assert_eq!(t.type_char("b", 10.0, &names, Some(0)), Some(4));
        assert_eq!(t.type_char("B", 10.3, &names, Some(4)), Some(5));
        assert_eq!(t.type_char("b", 20.0, &names, Some(5)), Some(6));
        assert_eq!(t.type_char("b", 30.0, &names, Some(6)), Some(4));
        // Several letters typed quickly narrow it down.
        assert_eq!(t.type_char("b", 40.0, &names, Some(0)), Some(4));
        assert_eq!(t.type_char("e", 40.2, &names, Some(4)), Some(5));
        assert_eq!(t.type_char("1", 50.0, &names, Some(5)), Some(0));
        assert_eq!(t.type_char("9", 50.2, &names, Some(0)), Some(0));
        assert_eq!(t.type_char("6", 50.4, &names, Some(0)), Some(1));
        // After a pause it is a new word, and no match leaves the list alone.
        assert_eq!(t.type_char("c", 60.0, &names, Some(1)), Some(7));
        assert_eq!(t.type_char("z", 70.0, &names, Some(7)), None);
    }

    /// Drives the whole sidebar: click a tag, press B, then click elsewhere.
    #[test]
    fn tag_list_takes_letters_only_after_it_is_clicked() {
        let tags: Vec<TagSummary> = (0..100)
            .map(|i| format!("19{i:02}"))
            .chain(["Banff".into(), "Beach".into()])
            .chain((0..40).map(|i| format!("City {i:02}")))
            .map(|name| TagSummary {
                canonical_key: name.to_lowercase(),
                display_name: name,
                photo_count: 1,
                is_embedded_only: false,
            })
            .collect();
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let mut frame = |events: Vec<egui::Event>| {
            time += 0.1;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 300.0))),
                time: Some(time),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::SidePanel::left("s").exact_width(250.0).show(ctx, |ui| {
                    let sorted = sorted_tags(&tags, true);
                    let (typing, jump) = tag_list_typing(ui, &sorted, Some("1959"));
                    let list = egui::ScrollArea::vertical().show(ui, |ui| {
                        for tag in sorted {
                            let resp = draw_tag_row(ui, "#", &tag.display_name, "(1)", false);
                            if jump.as_deref() == Some(tag.canonical_key.as_str()) {
                                resp.scroll_to_me(Some(egui::Align::TOP));
                            }
                        }
                    });
                    update_tag_list_active(ui, list.inner_rect);
                    ctx.data_mut(|d| {
                        d.insert_temp(egui::Id::new("test_out"), (typing.current, list.state.offset.y))
                    });
                });
                egui::CentralPanel::default().show(ctx, |_| {});
            });
            ctx.data(|d| d.get_temp::<(Option<String>, f32)>(egui::Id::new("test_out")).unwrap())
        };
        let click = |x: f32| {
            [true, false].map(|pressed| egui::Event::PointerButton {
                pos: Pos2::new(x, 100.0),
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            })
        };
        let letter = || vec![egui::Event::Text("b".into())];

        frame(vec![]);
        assert_eq!(frame(letter()).0, None, "typing must do nothing before the list is clicked");
        assert!(!tag_list_takes_typing(&ctx));

        frame(click(100.0).to_vec());
        assert!(tag_list_takes_typing(&ctx));
        assert_eq!(frame(letter()).0.as_deref(), Some("banff"));
        let mut offset = 0.0;
        for _ in 0..20 {
            offset = frame(vec![]).1;
        }
        assert!(offset > 1500.0, "not scrolled to the B tags: {offset}");

        // Clicking a photo hands the letters back to the rating and flag shortcuts.
        frame(click(600.0).to_vec());
        assert!(!tag_list_takes_typing(&ctx));
        assert_eq!(frame(letter()).0, None);
    }

    #[test]
    fn tags_sort_by_use_or_name() {
        let tag = |name: &str, photo_count| TagSummary {
            canonical_key: name.to_lowercase(),
            display_name: name.to_string(),
            photo_count,
            is_embedded_only: false,
        };
        let tags = [tag("water", 3), tag("City", 2), tag("autumn", 1)];
        let names = |alphabetical| -> Vec<&str> {
            sorted_tags(&tags, alphabetical)
                .iter()
                .map(|t| t.display_name.as_str())
                .collect()
        };
        assert_eq!(names(false), ["water", "City", "autumn"]);
        assert_eq!(names(true), ["autumn", "City", "water"]);
    }

    /// Clicking a photo brings its folder into view, also when that folder is already the selected
    /// or outlined one but has been scrolled away.
    #[test]
    fn clicked_photo_folder_scrolls_into_view_every_time() {
        let children: Vec<FolderNode> = (0..200)
            .map(|i| FolderNode {
                key: format!(r"D:\Pictures\{i:03}"),
                name: format!("{i:03}"),
                full_path_display: String::new(),
                direct_photo_count: 1,
                total_photo_count: 1,
                watch_mode: None,
                children: vec![],
            })
            .collect();
        let ctx = egui::Context::default();
        let _turn = super::ONE_WINDOW.lock().unwrap_or_else(|e| e.into_inner());
        // Draws the list, optionally scrolled to `start`, and returns where it ends up.
        let draw = |selected: Option<String>, start: Option<f32>| -> f32 {
            let mut offset = 0.0;
            for frame in 0..60 {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 400.0))),
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let mut area = egui::ScrollArea::vertical();
                        if let (0, Some(y)) = (frame, start) {
                            area = area.vertical_scroll_offset(y);
                        }
                        let out = area.show(ui, |ui| {
                            for node in &children {
                                render_folder_node(
                                    ui,
                                    node,
                                    0,
                                    &selected,
                                    None,
                                    &mut HashSet::new(),
                                    None,
                                    None,
                                    &HashSet::new(),
                                    SearchFolderVisibility::ShowAllFolders,
                                    false,
                                    &mut None,
                                );
                            }
                        });
                        offset = out.state.offset.y;
                    });
                });
            }
            offset
        };
        let folder = r"D:\Pictures\150".to_string();

        // Another folder or All Photos is shown: the photo's folder is outlined and centred.
        set_focus_folder(Some(canonical_folder_key(&folder)));
        let centred = draw(None, Some(0.0));
        assert!(centred > 1000.0, "not scrolled to the folder: {centred}");
        // Clicking again while it is in view leaves the list where the user put it.
        set_focus_folder(Some(canonical_folder_key(&folder)));
        assert_eq!(draw(None, Some(centred + 40.0)), centred + 40.0);
        // Scrolled away, then another photo from the same folder is clicked.
        set_focus_folder(Some(canonical_folder_key(&folder)));
        assert_eq!(draw(None, Some(0.0)), centred);

        // The photo is in the selected folder, which is out of sight.
        set_focus_folder(None);
        assert_eq!(draw(Some(folder.clone()), Some(0.0)), 0.0);
        request_scroll_to_selected_folder();
        assert_eq!(draw(Some(folder), None), centred);
    }

    #[test]
    fn raw_can_only_be_stopped_on_the_folder_it_was_chosen_on_or_above() {
        let raw = [r"D:\P\2025\12".to_string(), r"D:\P\2025\12\Trip".into(), r"D:\P\2024".into()];
        let state = |key: &str| raw_inclusion(key, &raw);
        assert_eq!(state(r"D:\P\2025\12"), RawInclusion::On);
        assert_eq!(state(r"D:\P\2025"), RawInclusion::On);
        assert_eq!(state(r"D:\P\2025\12\Trip"), RawInclusion::FromParent(raw[0].clone()));
        assert_eq!(state(r"D:\P\2025\12\Other"), RawInclusion::FromParent(raw[0].clone()));
        assert_eq!(state(r"D:\P\2025\11"), RawInclusion::Off);
        assert_eq!(state(r"D:\P\2025\123"), RawInclusion::Off);
    }

    #[test]
    fn zero_count_folders_are_suppressed_only_during_active_search() {
        use SearchFolderVisibility::*;
        // When no search is active, even 0-photo folders stay visible (e.g. empty watched roots).
        assert!(flat_folder_visible_in_search(0, false, false, false, false, MatchingFoldersOnly, false));
        assert!(flat_folder_visible_in_search(5, false, false, false, false, MatchingFoldersOnly, false));

        // MatchingFoldersOnly: zero-match folders suppressed unless selected, newly created, or drag target.
        assert!(!flat_folder_visible_in_search(0, true, false, false, false, MatchingFoldersOnly, false));
        assert!(flat_folder_visible_in_search(1, true, false, false, false, MatchingFoldersOnly, false));
        assert!(flat_folder_visible_in_search(0, true, true, false, false, MatchingFoldersOnly, false));
        assert!(flat_folder_visible_in_search(0, true, false, false, true, MatchingFoldersOnly, false));
        // Dragging keeps the selected folder's subtree as drop targets but does not reveal everything.
        assert!(flat_folder_visible_in_search(0, true, false, true, false, MatchingFoldersOnly, true));
        assert!(!flat_folder_visible_in_search(0, true, false, false, false, MatchingFoldersOnly, true));

        // ShowAllFolders: every folder visible even with 0 matches.
        assert!(flat_folder_visible_in_search(0, true, false, false, false, ShowAllFolders, false));

        // ShowSelectedAndDescendants: selected folder and its descendants visible even with 0 matches;
        // unrelated zero-match folders remain suppressed.
        assert!(flat_folder_visible_in_search(0, true, false, true, false, ShowSelectedAndDescendants, false));
        assert!(!flat_folder_visible_in_search(0, true, false, false, false, ShowSelectedAndDescendants, false));
    }

    #[test]
    fn folder_count_label_distinguishes_matching_from_total() {
        assert_eq!(format_folder_count_label(10, 10, false), "(10)");
        assert_eq!(format_folder_count_label(0, 0, true), "(0)");
        assert_eq!(format_folder_count_label(3, 12, true), "(3/12)");
        assert_eq!(format_folder_count_label(0, 12, true), "(0/12)");
        assert_eq!(format_folder_count_label(12, 12, true), "(12)");
    }
}

#[cfg(test)]
mod indent_tests {
    use super::tree_indent_px;
    use crate::theme::metrics;

    #[test]
    fn deep_folders_keep_their_names_inside_the_row() {
        let w = 240.0;
        assert_eq!(tree_indent_px(0, w), 0.0);
        assert_eq!(tree_indent_px(2, w), 2.0 * metrics::ALIST_INDENT);
        let mut prev = 0.0;
        for d in 1..40 {
            let x = tree_indent_px(d, w);
            assert!(x <= w - 100.0, "depth {d} indent {x} leaves no room for the name");
            assert!(x >= prev, "indent should never shrink as depth grows");
            prev = x;
        }
    }
}
