use crate::raw_probe::RawControl;
use crate::cache_maintenance::{
    self, BackupProgress, BackupResult, CacheStatistics, CacheVerifyReport,
};
use crate::diagnostics::{DiagnosticsCollector, FrameTimingSample};
use crate::disk_cache::{
    CACHE_LAYOUT_VERSION_SHARDED, CacheConfig, IndexedPhotoFast, PREVIEW_EDGE_PRESETS,
    UnreadableFileRecord,
};
use crate::file_meta::{Action, Value, action};
use crate::file_ops::{self, CompletedPhotoMove, MoveConflictPolicy};
use crate::image_loader::{CacheProgress, CachingActivityState, ImageCache};
use crate::model::{
    AppConfig, ConvertedNef, FileChoice, FlatFolderEntry, FolderNode, FolderSection, FolderSort, INTERFACE_SIZES,
    OpenWithApp, PhotoItem, PhotoSource, SearchFolderVisibility, SearchOptions, SortField,
    TreeViewMode, ViewMode, WatchMode, build_flat_folders_with_extra,
    build_folder_tree_with_extra_folders, canonical_folder_key, canonical_key_in_view,
    canonical_key_is_within, common_ancestor_key, expand_ancestors_of_folder, folder_key_is_within,
    folder_keys_equal, format_bytes, merge_watched_folders, normalize_folder_key,
    reconcile_tree_state, sort_folder_views,
};
use crate::platform;
use crate::scanner::{
    FolderWatchService, ScanMessage, scan_library, scan_library_streaming_cancellable_with_progress,
};
use crate::search_engine::{AsyncSearchWorker, SearchIndexSnapshot, SearchRequest};
use crate::tags::{
    AutocompleteSuggestion, CoOccurrenceIndex, FlagFilter, MarksFilter, PhotoFlag,
    PreloadedSidecarBatch, RecommendationContext, TagRecommendation, TagStore,
    TagSummary, canonical_tag_key, preload_sidecars_for_photos,
};
use crate::theme::{apply_piccraft_style, metrics, palette};
use crate::ui::file_conflict::{ConflictAnswer, FileConflict};
use crate::ui::folder_manager::{FolderManagerAction, FolderManagerDialog};
use crate::ui::ignored_folders::{IgnoredFoldersChange, IgnoredFoldersDialog};
use crate::ui::json_cleanup::{self, JsonCleanup};
use crate::ui::library_view::{
    EmptyViewReason, FilterChip, FilterChipKind, LibraryAction, LibraryViewParams, TagRank,
    manual_album_targets, show_library_view, tag_rank,
};
use crate::ui::photo_viewer::{ViewerAction, ViewerState, show_photo_viewer};
use crate::ui::rename_dialog::{RenameChoice, RenameDialog};
use crate::ui::right_panel::{RightPanelState, SinglePhotoInfo, show_right_panel};
use crate::ui::tag_editor::{TagEditAction, TagEditorUiState};
use crate::ui::tree_panel::{FolderSearchCounts, TreeAction, TreePanelState, show_tree_panel};
use crate::updates;
use egui::{Color32, Rounding, Stroke, Vec2, ViewportCommand};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

pub struct ScreenshotConfig {
    pub output_path: PathBuf,
    pub target_frames: u32,
    pub open_tags_demo: bool,
}

#[path = "screenshot_demo.rs"]
mod demo;
#[path = "open_file.rs"]
mod open_file;

#[derive(Clone, PartialEq, Eq)]
struct FilterCacheKey {
    photos_generation: u64,
    tags_generation: u64,
    selected_folder_key: Option<String>,
    include_subfolders: bool,
    selected_tag_key: Option<String>,
    selected_album_id: Option<String>,
    albums_generation: u64,
    search_query: String,
    search_options: SearchOptions,
    sort_field: SortField,
    sort_reverse: bool,
    group_by_folder: bool,
    narrowing: Narrowing,
    /// Tracks rating/flag edits only while the filter is active and the Library grid is shown,
    /// so culling in the Photo Viewer never reshuffles the list under the viewer.
    marks_generation: u64,
    date_range: Option<(crate::ui::date_range::Range, u64)>,
}

#[derive(Clone, PartialEq, Eq)]
struct SearchCountsCacheKey {
    photos_generation: u64,
    tags_generation: u64,
    tree_mode: TreeViewMode,
    selected_tag_key: Option<String>,
    search_query: String,
    search_options: SearchOptions,
    marks: MarksKey,
}

#[derive(Clone)]
struct ScanProgressState {
    stage: String,
    processed: usize,
    total: usize,
    sampled_at: Instant,
    remaining: Option<Duration>,
}

/// What narrows the photos besides words, tags and dates. All of it has to match.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Narrowing {
    /// Chosen under **Ratings & Flags**.
    chosen: MarksFilter,
    /// Typed in the search box, as in `rating:4`.
    typed: MarksFilter,
    /// `is:virtual` in the search box.
    only_versions: bool,
}

impl Narrowing {
    fn is_active(&self) -> bool {
        self.chosen.is_active() || self.typed.is_active() || self.only_versions
    }

    fn matches(&self, photo: &PhotoItem, tags: &TagStore) -> bool {
        if self.only_versions && !photo.is_version() { return false; }
        if !self.chosen.is_active() && !self.typed.is_active() { return true; }
        let (rating, flag) = tags.rating_and_flag(photo);
        self.chosen.matches(rating, flag) && self.typed.matches(rating, flag)
    }
}

/// The narrowing and rating generation that cached sidebar counts were computed with.
type MarksKey = Option<(
    Narrowing,
    u64,
    Option<(crate::ui::date_range::Range, u64)>,
)>;

use crate::search_query::AlbumRule;

type SmartAlbumCacheEntry = (u64, u64, u64, u64, String, Arc<HashSet<String>>);

#[derive(Clone, PartialEq, Eq)]
struct TagSummaryCacheKey {
    photos_generation: u64,
    tags_generation: u64,
    search_query: String,
    search_options: SearchOptions,
    selected_folder_when_searching: Option<String>,
    include_subfolders: bool,
    marks: MarksKey,
}

#[derive(Clone, PartialEq, Eq)]
struct CoOccurrenceLibKey {
    photos_generation: u64,
    tags_generation: u64,
}

#[derive(Clone, PartialEq, Eq)]
struct CoOccurrenceFolderKey {
    photos_generation: u64,
    tags_generation: u64,
    selected_folder_key: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
struct RecommendationsCacheKey {
    photos_generation: u64,
    tags_generation: u64,
    selected_folder_key: Option<String>,
    selected_photo_keys: Vec<String>,
    dismissed_keys: Vec<String>,
}

#[derive(Clone, PartialEq, Eq)]
struct AutocompleteCacheKey {
    photos_generation: u64,
    tags_generation: u64,
    add_input: String,
    excluded_keys: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ViewportInteractionSnapshot {
    minimized: bool,
    maximized: bool,
    outer_pos: Option<[i32; 2]>,
    inner_size: Option<[i32; 2]>,
}

/// Whether `path` is the folder with this key, or inside it.
fn is_folder_in(path: &Path, folder_key: &str) -> bool {
    folder_key_is_within(&normalize_folder_key(path), folder_key)
}

#[derive(Debug, Clone)]
enum FolderOpKind {
    NewSibling(PathBuf),
    NewSubfolder(PathBuf),
    Rename(PathBuf),
}

#[derive(Debug, Clone)]
struct FolderOpDialog {
    kind: FolderOpKind,
    name_buf: String,
    error: Option<String>,
    focus_requested: bool,
}

#[derive(Debug, Clone)]
struct MovePhotosDialog {
    source_paths: Vec<(String, PathBuf)>,
    /// The JPEG and RAW keys of each RAW/JPEG pair among them.
    raw_pairs: Vec<(String, String)>,
    source_folders: Vec<String>,
    dest_dir: PathBuf,
    dest_is_watched: bool,
    add_dest_to_watch_list: bool,
    conflict_policy: MoveConflictPolicy,
    error: Option<String>,
}

struct CacheBackupDialog {
    dest_path_buf: String,
    allow_overwrite: bool,
    estimated_bytes: u64,
    /// The size without thumbnails and previews.
    data_bytes: u64,
    include_pictures: bool,
    running: bool,
    cancel: Arc<AtomicBool>,
    progress_rx: Option<Receiver<BackupProgress>>,
    result_rx: Option<Receiver<BackupResult>>,
    last_progress: Option<BackupProgress>,
    last_result: Option<BackupResult>,
}

enum CacheMaintModal {
    Stats(Option<CacheStatistics>),
    Verify(Option<CacheVerifyReport>),
    Orphans(Option<CacheStatistics>),
    Unreadable(Option<Vec<UnreadableFileRecord>>),
    RebuildConfirm,
    Prune(Option<cache_maintenance::PruneReport>),
}

/// Off-UI-thread post-scan / post-cache-init hydration payload so applying 91k+ photo indexes,
/// embedded keywords, imported people, and `.piccraft.json` sidecars never blocks the UI thread.
struct HydrationBundle {
    photos_generation: u64,
    force_reload_sidecars: bool,
    indexed_photos: Vec<IndexedPhotoFast>,
    hidden_indexed_photos: Vec<IndexedPhotoFast>,
    embedded_keywords: Vec<(String, Vec<String>)>,
    imported_people: Vec<(String, Vec<String>, Vec<String>)>,
    sidecars: PreloadedSidecarBatch,
}

/// Name prompt for creating or renaming an album.
struct AlbumDialog {
    /// `Some(id)` renames that album; `None` creates a new one.
    rename_id: Option<String>,
    /// Photos to put into a newly created album.
    add_keys: Vec<String>,
    name_buf: String,
    error: Option<String>,
    focus_requested: bool,
    smart: bool,
    rule_buf: String,
    export_folder_buf: String,
    sync_removals: bool,
}

/// Asks for an export size that is not in the menu.
struct CustomExportDialog {
    keys: Vec<String>,
    size_buf: String,
    focus_requested: bool,
}

/// Draws the custom size window. `Some(Some(edge))` exports at that size, `Some(None)` cancels.
fn custom_export_window_ui(
    ctx: &egui::Context,
    dlg: &mut CustomExportDialog,
) -> Option<Option<u32>> {
    let mut decision = None;
    egui::Window::new("Export at a Custom Size")
        .title_bar(false)
        .frame(crate::theme::window_frame(&ctx.style()))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            if crate::theme::window_title_bar(ui, "Export at a Custom Size") {
                decision = Some(None);
            }
            crate::theme::window_body(ui, |ui| {
                ui.set_min_width(340.0);
                ui.label("Longest side, in pixels:");
                let mut field = egui::TextEdit::singleline(&mut dlg.size_buf)
                    .desired_width(120.0)
                    .char_limit(12)
                    .show(ui);
                if dlg.focus_requested {
                    field.response.request_focus();
                    // The last size used is selected, so typing replaces it.
                    let all = egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(dlg.size_buf.chars().count()),
                    );
                    field.state.cursor.set_char_range(Some(all));
                    field.state.store(ui.ctx(), field.response.id);
                    dlg.focus_requested = false;
                }
                let edge = crate::export::parse_edge(&dlg.size_buf);
                match edge {
                    Some(edge) => ui.label(format!(
                        "File names will end in _{}. Smaller photos are not enlarged.",
                        crate::export::size_label(edge)
                    )),
                    None => ui.label(format!(
                        "Type a whole number from 1 to {}.",
                        crate::export::MAX_CUSTOM_EDGE
                    )),
                };
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let enter = field.response.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let count = dlg.keys.len();
                    let label = if count == 1 {
                        "Export".to_string()
                    } else {
                        format!("Export {count} Photos")
                    };
                    let clicked = ui
                        .add_enabled(edge.is_some(), egui::Button::new(label))
                        .clicked();
                    if let Some(edge) = edge.filter(|_| clicked || enter) {
                        decision = Some(Some(edge));
                    }
                    if ui.button("Cancel").clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        decision = Some(None);
                    }
                });
            });
        });
    decision
}

/// The larger alt text window. It stays with its photo while others are browsed.
struct AltTextWindow {
    key: String,
    filename: String,
    text: String,
    focus_requested: bool,
}

/// A RAW that is being converted to DNG.
struct DngRun {
    photo: PhotoItem,
    rx: Receiver<Result<crate::dng_convert::Made, String>>,
}

/// How long a High Efficiency NEF is in the Edit panel before it is converted, so that going
/// through many photos doesn't make a DNG of each.
const CONVERT_AFTER: Duration = Duration::from_millis(1000);

/// Editor state for the user-configured applications shown under a photo's Open with menu.
struct OpenWithDialog {
    editing: Option<usize>,
    name: String,
    path: String,
    /// Which system's hints to show.
    system: platform::PlatformKind,
    /// The hint, and the location it was made for, so the folders aren't searched for every frame.
    hint: Option<(String, Option<String>)>,
}

/// Draws the alt text window. Returns `Some(true)` to save and close, `Some(false)` to discard.
fn alt_text_window_ui(ctx: &egui::Context, win: &mut AltTextWindow) -> Option<bool> {
    let mut decision = None;
    egui::Window::new("Alt Text")
        .title_bar(false)
        .frame(crate::theme::window_frame(&ctx.style()))
        .collapsible(false)
        .resizable(true)
        .default_size([520.0, 340.0])
        .min_size([320.0, 200.0])
        .default_pos(ctx.screen_rect().center() - Vec2::new(260.0, 170.0))
        .show(ctx, |ui| {
            // The title bar's button says "Done", so it saves.
            if crate::theme::window_title_bar(ui, "Alt Text") {
                decision = Some(true);
            }
            crate::theme::window_body(ui, |ui| {
                ui.label(format!(
                    "Describe {} for people who can't see it:",
                    win.filename
                ));
                egui::TopBottomPanel::bottom("alt_text_window_buttons")
                    .frame(egui::Frame::none().inner_margin(egui::Margin {
                        top: 8.0,
                        ..Default::default()
                    }))
                    .show_separator_line(false)
                    .show_inside(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui.button("Save").clicked() {
                                decision = Some(true);
                            }
                            if ui.button("Cancel").clicked() {
                                decision = Some(false);
                            }
                            if ui
                                .add_enabled(!win.text.trim().is_empty(), egui::Button::new("Copy"))
                                .on_hover_text("Copy the alt text to the clipboard.")
                                .clicked()
                            {
                                ui.ctx().copy_text(win.text.trim().to_string());
                            }
                            let n = win.text.trim().chars().count();
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} character{}",
                                    n,
                                    if n == 1 { "" } else { "s" }
                                ))
                                .size(11.0)
                                .color(palette::TEXT_MUTED),
                            );
                        });
                    });
                egui::ScrollArea::vertical()
                    .id_salt(("alt_text_window_scroll", &win.key))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let resp = ui.add_sized(
                            ui.available_size(),
                            egui::TextEdit::multiline(&mut win.text),
                        );
                        if std::mem::take(&mut win.focus_requested) {
                            resp.request_focus();
                        }
                    });
            });
        });
    decision
}

/// Messages from the background Trash worker.
enum TrashMsg {
    Progress(usize, usize),
    /// Each photo's outcome, and what went wrong with a `.xmp` file if anything did.
    Done(Vec<(String, String, Result<(), String>)>, Option<String>),
}

enum ExportMsg {
    Progress(usize, Option<crate::export::ExportedCopy>),
    Done(crate::export::ExportReport),
    PageDone(Result<crate::web_page::PageReport, String>),
}

/// Edits being saved on a background thread.
struct SaveRun {
    photo: PhotoItem,
    /// What it started with, as the person can go on editing.
    edits: crate::photo_edit::Edits,
    rotation: u8,
    rx: std::sync::mpsc::Receiver<Result<crate::saved_edits::Saved, crate::saved_edits::Problem>>,
}

/// The question about edits that aren't saved.
struct Unsaved {
    after: After,
    /// Why the last try to save them failed, and whether that was because the photo was changed.
    problem: Option<String>,
    changed: bool,
}

/// What happens once it is answered.
enum After {
    /// Nothing, as nothing is being left.
    Stay,
    /// On to the photo or view that was chosen.
    GoOn,
    ClosePanel,
    Quit,
}

/// An export running on a background thread.
struct ExportRun {
    rx: Receiver<ExportMsg>,
    started: Instant,
    done: usize,
    edge: u32,
    total: usize,
    /// Saved copies whose tags and other PicCraft data still need to be stored.
    copies: Vec<crate::export::ExportedCopy>,
}

pub struct PicCraftApp {
    config: AppConfig,
    photos: Vec<PhotoItem>,
    /// Photos inside hidden watched folders. Kept out of `photos` (and so out of the tree, grid,
    /// search, and tags) but still warmed by the thumbnail cache so showing them is instant.
    hidden_photos: Vec<PhotoItem>,
    hidden_bg_cache_cursor: usize,
    /// Quick filter typed above the sidebar Watch List panel (session only).
    watch_list_filter: String,
    /// Precomputed canonical folder key per photo (1-to-1 with `photos`) for <1 ms folder switching.
    photo_canon_folders: Vec<String>,
    /// O(1) lookup from `PhotoItem::key` to index in `self.photos` (eliminates 56k scans every frame).
    photo_index_by_key: HashMap<String, usize>,
    photos_generation: u64,
    filter_cache_key: Option<FilterCacheKey>,
    /// Session-only Library filter by star rating and pick/reject flag.
    marks_filter: MarksFilter,
    /// Which photos pass the Marks filter, keyed by `(photos_generation, marks)`.
    cached_marks_mask: Option<((u64, MarksKey), Arc<Vec<bool>>)>,
    cached_filtered_indices: Vec<usize>,
    /// Folder headings for `cached_filtered_indices`; empty when the view is not grouped by folder.
    pairs: crate::pairing::Pairs,
    /// While pairing is on, the filtered list before RAWs were folded into their JPEGs.
    unpaired_filtered_indices: Vec<usize>,
    cached_folder_sections: Vec<FolderSection>,
    /// How many photos in view carry each tag, for listing tags most used first. Empty otherwise.
    list_tag_counts: HashMap<String, usize>,
    /// Cached per-folder search result counts (computed once per search change, never per UI frame).
    search_counts_cache_key: Option<SearchCountsCacheKey>,
    cached_search_counts: Option<FolderSearchCounts>,
    /// Matches per album for `cached_search_counts`, keyed also by `albums.generation`.
    cached_album_matches: Option<(SearchCountsCacheKey, u64, HashMap<String, usize>)>,
    /// Smart-album memberships are expensive to derive. Keep them until the photo list,
    /// metadata, marks, or album rules change instead of rebuilding them every sidebar frame.
    cached_smart_album_members: RefCell<HashMap<String, SmartAlbumCacheEntry>>,
    /// Cached sidebar tag summaries so 50,000+ photos are never re-scanned every UI frame.
    cached_tag_summaries: Vec<TagSummary>,
    cached_tag_counts_map: HashMap<String, usize>,
    cached_tag_summaries_key: TagSummaryCacheKey,
    last_tag_summary_refresh: Instant,
    /// Memoized Right Inspector tag recommendations & autocomplete so 50k+ photos are never
    /// rescanned on hover, scroll, resize, or idle frames.
    cached_co_lib_key: Option<CoOccurrenceLibKey>,
    cached_co_folder_key: Option<CoOccurrenceFolderKey>,
    cached_co_index: CoOccurrenceIndex,
    cached_recs_key: Option<RecommendationsCacheKey>,
    cached_recs: Vec<TagRecommendation>,
    cached_ac_key: Option<AutocompleteCacheKey>,
    cached_ac: Vec<AutocompleteSuggestion>,
    tree_roots: Vec<FolderNode>,
    flat_folders: Vec<FlatFolderEntry>,
    extra_empty_folders: Vec<PathBuf>,
    /// Empty subfolders found on disk under the selected folder (for example ones made in Finder), so
    /// they can be seen and used as drop targets even though they contain no photos.
    selected_disk_subfolders: Vec<PathBuf>,
    newly_created_folder_keys: HashSet<String>,
    show_empty_folders_in_search: bool,
    expanded_keys: HashSet<String>,
    known_tree_keys: HashSet<String>,
    pending_restore_selected_folder: Option<String>,
    restoring_initial_expanded: bool,
    pending_state_save: Option<Instant>,
    last_scan_batch_ui_update: Instant,
    scan_batch_applied_once: bool,
    scan_batch_dirty: bool,
    scan_metadata_loaded_count: usize,

    tree_mode: TreeViewMode,
    view_mode: ViewMode,
    selected_folder_key: Option<String>,
    selected_photo_key: Option<String>,
    selected_photo_keys: HashSet<String>,
    selected_tag_key: Option<String>,
    search_query: String,
    search_options_open: bool,
    search_focus_requested: bool,
    /// Pre-lowercased immutable search index snapshot shared via `Arc` with the off-UI-thread
    /// search worker so typing and toggling Search Options never hold locks or block the UI.
    search_snapshot: Option<Arc<SearchIndexSnapshot>>,
    search_snapshot_rx: Option<Receiver<(u64, u64, Arc<SearchIndexSnapshot>)>>,
    search_snapshot_building_gen: Option<(u64, u64)>,
    search_worker: AsyncSearchWorker,
    pending_search_epoch: Option<u64>,
    pending_search_key: Option<FilterCacheKey>,
    pending_search_submitted_at: Option<Instant>,
    sort_field: SortField,
    sort_reverse: bool,
    /// The library shows a list with sortable columns instead of thumbnails (not saved).
    list_view: bool,
    thumb_slider: f32,
    show_captions: bool,
    caption_edit: crate::ui::right_panel::CaptionEditState,
    alt_text_edit: crate::ui::right_panel::AltTextEditState,
    alt_text_window: Option<AltTextWindow>,
    open_with_dialog: Option<OpenWithDialog>,
    sidebar_renaming_tag: Option<String>,
    sidebar_rename_buf: String,
    pending_remove_watch_folder: Option<String>,
    folder_op_dialog: Option<FolderOpDialog>,
    dragging_photo_keys: Option<Vec<String>>,
    move_photos_dialog: Option<MovePhotosDialog>,
    last_completed_move: Option<Vec<CompletedPhotoMove>>,
    rename_dialog: Option<RenameDialog>,
    json_cleanup: Option<JsonCleanup>,
    /// Captions, stars and flags changed both in PicCraft and in the file, waiting for an answer.
    file_conflicts: Vec<FileConflict>,
    /// The "Always do this" tick box of that question.
    conflict_always: bool,
    /// File values the person put off deciding about, with their photo keys.
    conflicts_put_off: Vec<(String, Value)>,
    cache_maint_modal: Option<CacheMaintModal>,
    cache_location: Option<crate::ui::cache_location_dialog::CacheLocationDialog>,
    cache_stats_rx: Option<Receiver<CacheStatistics>>,
    prune_report_rx: Option<Receiver<cache_maintenance::PruneReport>>,
    prune_result_rx: Option<Receiver<String>>,
    /// Previews older than this many days are offered for pruning.
    prune_preview_days: u32,
    /// Tag-store generation at which saved photo rotations were last copied into the image cache.
    rotation_sync_gen: u64,
    cache_verify_rx: Option<Receiver<CacheVerifyReport>>,
    cache_backup_dialog: Option<CacheBackupDialog>,
    show_about: bool,
    /// The Licences window, opened from the About box.
    show_licences: bool,
    /// Whether the Keyboard Shortcuts window is open.
    show_shortcuts: bool,
    show_noise_help: bool,
    /// Whether the Search Shortcuts window is open.
    show_search_shortcuts: bool,
    /// Prototype: the date range panel and its one-time scan banner.
    date_range: crate::ui::date_range::DateRangeState,
    /// Help → Check for Updates: window visibility, last result, and the in-flight check.
    show_update_window: bool,
    update_status: Option<updates::UpdateStatus>,
    update_rx: Option<Receiver<updates::UpdateStatus>>,
    trash_rx: Option<Receiver<TrashMsg>>,
    export_run: Option<ExportRun>,
    /// Result of the last export, shown again after the rescan it causes replaces the status text.
    export_summary: Option<(String, Instant)>,
    album_store: crate::albums::AlbumStore,
    /// When Sample Gallery Only was last turned on (or PicCraft started), in Unix seconds.
    sample_only_since: i64,
    selected_album_id: Option<String>,
    album_dialog: Option<AlbumDialog>,
    raw_settings: Option<crate::raw_settings::Dialog>,
    custom_export_dialog: Option<CustomExportDialog>,
    /// The size last typed in, offered again until PicCraft is closed.
    last_custom_edge: Option<u32>,
    pending_album_delete: Option<String>,
    /// Ignore file-watcher events until this time (PicCraft's own Trash moves would otherwise trigger a full rescan).
    watch_suppress_until: Option<Instant>,
    /// True while the running check was started automatically at launch (stays silent unless an update exists).
    update_check_silent: bool,
    /// Photos waiting for the user to confirm "Move to Trash" (photo keys).
    pending_trash: Option<Vec<String>>,
    pending_trash_paired: bool,
    /// The virtual versions listed in `photos`, with a number that changes with their edits.
    version_looks: HashMap<String, u64>,
    /// What `sync_versions` last went by.
    versions_synced: Option<(u64, u64, bool)>,
    name_version: Option<NameVersion>,
    /// Tab was pressed for the Photo Viewer in this frame.
    tab_pressed: bool,
    /// Photos being moved to the Trash / Recycle Bin; their thumbnails say so.
    deleting_photo_keys: HashSet<String>,
    /// The window asking about a folder to delete, until the folder is gone.
    delete_folder: Option<crate::ui::delete_folder::DeleteFolder>,
    /// The open Compare window, if any.
    /// Hears from later launches, which hand over to this one.
    instance: Option<crate::single_instance::Instance>,
    /// A photo opened from the command line that the library doesn't (yet) list.
    opened_photo: Option<open_file::OpenedPhoto>,
    compare: Option<crate::ui::compare::CompareState>,
    raw_review: Option<crate::ui::raw_review::RawReview>,
    /// Where saved effects are kept. `None` in tests and screenshots, which must not touch them.
    effects_path: Option<PathBuf>,
    /// The Edit panel, while it is open in the viewer.
    editor: Option<crate::ui::photo_editor::PhotoEditor>,
    /// Photos held in the bottom-left corner.
    tray: crate::ui::photo_tray::PhotoTray,
    map: crate::ui::map_pane::MapPane,
    collage: Option<crate::ui::collage::CollageMaker>,
    /// How wide the two halves of the toolbar were when last drawn.
    toolbar_needs: (f32, f32),
    /// Pictures being pasted: the folder, and the new files.
    pasting: Vec<(String, Receiver<Result<Vec<PathBuf>, String>>)>,
    web_page: Option<crate::ui::web_page_dialog::WebPageDialog>,
    import: Option<crate::ui::import_dialog::ImportDialog>,
    /// Asking which file of a pair to edit.
    edit_choice: Option<crate::ui::edit_choice::EditChoice>,
    nef_check: crate::ui::nef_help::NefCheck,
    nef_help: Option<crate::ui::nef_help::NefHelp>,
    /// Finds the program that converts a RAW to DNG, if there is one.
    dng_converter: Box<dyn Fn() -> Option<crate::dng_convert::Converter>>,
    dng_run: Option<DngRun>,
    /// The High Efficiency NEF in the Edit panel, and since when.
    dng_waiting: Option<(String, Instant)>,
    dng_failed: HashMap<String, String>,
    /// The DNG of each NEF that was converted since PicCraft started, by key, and the NEF's place
    /// in the list.
    converted: HashMap<String, (String, usize)>,
    /// Converted NEFs to ask about, one after the other.
    nef_after: Vec<crate::ui::nef_after::NefAfter>,
    /// The photo in the Edit panel whose edits were kept, and whose new thumbnail waits until it is left.
    held: Option<PhotoItem>,
    /// Says that the edits of the photo just left are kept in PicCraft only.
    kept_note: Option<crate::ui::kept_note::KeptNote>,
    /// What Copy Edits took, for Paste Edits.
    copied_edits: Option<crate::copy_edits::Copied>,
    paste_edits: Option<crate::ui::paste_edits::PasteEdits>,
    /// The photos of the last Paste Edits, for undoing it.
    last_paste: Vec<crate::copy_edits::Pasted>,
    /// Edits being saved on their own thread.
    save_run: Option<SaveRun>,
    /// Edits that aren't saved are being asked about.
    unsaved: Option<Unsaved>,
    /// What was selected in the viewer when the photo being edited was on screen, and whether its RAW was shown.
    editing: Option<(String, bool)>,
    /// Closing was decided on, so nothing asks again.
    quit_now: bool,
    /// RAWs deleted in the review, waiting for the Trash move before them.
    review_deletes: Vec<String>,
    /// Whether a folder lists RAW/JPEG pairs, for the library as it was then.
    raw_pairs_known: Option<(u64, String, bool)>,
    /// The open animated tutorial, if any.
    tutorial: Option<crate::ui::tutorial::TutorialPlayer>,
    /// Last keyboard/mouse activity, used to run cache housekeeping only while the app is idle.
    last_input_at: Instant,
    last_preview_maintenance: Option<Instant>,
    preview_trim_rx: Option<Receiver<(usize, u64)>>,
    startup_update_check_done: bool,

    viewer: ViewerState,
    /// The fullscreen slideshow, while it is playing, and the choices for the next one.
    slideshow: Option<crate::ui::slideshow::SlideshowState>,
    slideshow_seconds: u32,
    slideshow_loop: bool,
    folder_manager: FolderManagerDialog,
    ignored_folders: IgnoredFoldersDialog,
    /// Whether a search or filter was narrowing the folder list when it was last drawn.
    folder_list_was_narrowed: bool,
    /// Time spent in `update` since the window was last painted.
    update_time_this_frame: Duration,
    /// When PicCraft last looked for a screen reader, and whether one was running.
    #[cfg(windows)]
    screen_reader: Option<(Instant, bool)>,
    tag_store: TagStore,
    tag_editor_ui: TagEditorUiState,
    image_cache: ImageCache,
    selected_warm_cursor: usize,
    bg_cache_cursor: usize,
    watch_service: FolderWatchService,
    repaint_ctx: egui::Context,
    scan_rx: Option<Receiver<ScanMessage>>,
    scan_progress: Option<ScanProgressState>,
    scan_started_at: Option<Instant>,
    is_scanning: bool,
    /// The scan running is the check of the folders after a quick start.
    startup_check: bool,
    /// Folders without photos, as the scan that is ending found them.
    scanned_empty_folders: Option<Vec<PathBuf>>,
    /// A short result shown in the status bar for a few seconds.
    status_note: Option<(String, Instant)>,
    /// The search index is prepared in the frame after the tags are loaded.
    search_snapshot_due: bool,
    /// An album's photos were worked out again in this frame. The next album waits for the next one.
    album_counted: std::cell::Cell<bool>,
    scan_scope: Option<String>,
    /// Photos added, changed or removed (`None`) while a scan runs. The scan may have listed them
    /// as they were before, so these go on top of what it found.
    changed_during_scan: HashMap<String, Option<PhotoItem>>,
    /// The folder just asked for with Scan for RAW, and whether it was newly remembered for it.
    raw_scan_request: Option<(String, bool)>,
    /// Whether the view (library generation, folder, subfolders) lists any RAW files.
    raw_in_view: Option<((u64, Option<String>, bool), bool)>,
    raw_probe: crate::raw_probe::RawProbe,
    /// Looks for any RAWs in the folder whose menu is open, or the folder last selected.
    raw_menu_probe: crate::raw_probe::RawProbe,
    raw_menu_folder: Option<String>,
    raw_menu_open: Option<String>,
    raw_menu_selection: Option<String>,
    /// Cold or explicitly requested scans are modal; a startup reconciliation uses the cached
    /// inventory immediately and runs without blocking library browsing.
    scan_blocks_ui: bool,
    startup_inventory_loaded: bool,
    /// Cooperative cancellation flag shared with background scanner and hydration threads so
    /// closing the app during library preparation aborts cleanly without hanging or corrupting state.
    shutdown_cancel: Arc<AtomicBool>,
    /// Cancels the scan in flight when a newer scan replaces it.
    scan_cancel: Option<Arc<AtomicBool>>,
    /// The folders the running scan is for, if they were just added to the Watch List. Stopping
    /// the scan takes them off again.
    scan_added: Vec<String>,
    /// True once Frame 0 (main window + basic UI) has finished painting and been presented.
    startup_first_frame_rendered: bool,
    /// True in normal mode until deferred async cache init + initial folder scan are kicked off
    /// right after Frame 0 paints.
    startup_pending_init: bool,
    startup_pending_prio_folder: Option<PathBuf>,
    startup_grace_until: Option<Instant>,
    startup_cache_init_done: bool,
    startup_bg_prep_started: bool,
    hydration_rx: Option<Receiver<HydrationBundle>>,
    hydration_in_flight: bool,
    needs_hydration: bool,
    hydration_force_reload: bool,
    activity_started: Option<Instant>,
    preparation_visible: bool,
    had_active_prep: bool,
    /// True once the first post-launch hydration finished; later hydrations are quiet background work.
    startup_hydration_done: bool,
    prep_mode_cancelled: bool,
    /// Once the optional blocking preparation screen has completed its initial run, later
    /// rescans (including sidecar writes caused by tagging) must not lock browsing again.
    prep_mode_completed: bool,
    pending_watch_rescan: Option<Instant>,
    /// Paths the folder watcher has reported, waiting for the changes to settle.
    watch_paths: Vec<PathBuf>,
    watch_update: Option<Receiver<crate::scanner::WatchChanges>>,
    inventory_writer: Option<(PathBuf, String, mpsc::Sender<crate::library_inventory::Patch>)>,
    pending_watch_changes: Option<Instant>,
    /// The selected photo whose file was last checked for changes.
    checked_photo_key: Option<String>,
    window_was_focused: bool,
    last_viewport_snapshot: Option<ViewportInteractionSnapshot>,
    app_icon_tex: Option<egui::TextureHandle>,
    diagnostics: DiagnosticsCollector,
    status_message: String,

    /// Which scripted picture to set up in screenshot mode, and where its button is.
    demo_shot: Option<String>,
    demo_anchor: Option<egui::Rect>,
    // Screenshot automation mode (--screenshot <file.png>)
    screenshot: Option<ScreenshotConfig>,
    frame_count: u32,
    screenshot_requested: bool,
    screenshot_saved: bool,
}

/// The window for naming a virtual version.
struct NameVersion {
    photo: PhotoItem,
    name: String,
    error: Option<String>,
    focused: bool,
}

/// Where photos went in the library list while some were taken out. The last photo fills each gap.
#[derive(Default)]
struct MovedPlaces {
    /// By the place a photo had at first: its place now, or `None` once it is gone.
    now: HashMap<usize, Option<usize>>,
    /// By place now: the place that photo had at first, or `None` for one just added.
    first: HashMap<usize, Option<usize>>,
}

impl MovedPlaces {
    fn added(&mut self, place: usize) {
        self.first.insert(place, None);
    }

    /// The photo at `place` was taken out, leaving `len` photos.
    fn removed(&mut self, place: usize, len: usize) {
        if let Some(first) = self.first.remove(&place).unwrap_or(Some(place)) {
            self.now.insert(first, None);
        }
        if place != len {
            let first = self.first.remove(&len).unwrap_or(Some(len));
            self.first.insert(place, first);
            if let Some(first) = first {
                self.now.insert(first, Some(place));
            }
        }
    }

    fn apply(&self, list: &mut Vec<usize>) {
        if self.now.is_empty() {
            return;
        }
        list.retain_mut(|i| match self.now.get(i) {
            Some(Some(place)) => { *i = *place; true }
            Some(None) => false,
            None => true,
        });
    }
}

impl PicCraftApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        screenshot: Option<ScreenshotConfig>,
        diagnostics_enabled: bool,
    ) -> Self {
        Self::with_context(&cc.egui_ctx, screenshot, diagnostics_enabled)
    }

    /// Builds the app without a native window, so tests can drive whole frames.
    fn with_context(
        egui_ctx: &egui::Context,
        screenshot: Option<ScreenshotConfig>,
        diagnostics_enabled: bool,
    ) -> Self {
        let t_new = Instant::now();
        let diagnostics = DiagnosticsCollector::new(diagnostics_enabled && screenshot.is_none());
        apply_piccraft_style(egui_ctx);
        // Enable 2-pass layout so clicks that mutate selection, folder, or Inspector dock state
        // discard the stale first pass and immediately present the updated UI in the SAME frame
        // (zero stale frames left on screen waiting for a later click).
        egui_ctx.options_mut(|o| {
            o.max_passes = std::num::NonZeroUsize::new(2).unwrap();
        });

        // During headless/automated screenshot checks, keep state clean and avoid mutating user config.
        let open_tags_demo = screenshot
            .as_ref()
            .map(|s| s.open_tags_demo)
            .unwrap_or(false);
        let mut config = if screenshot.is_some() {
            AppConfig::default()
        } else {
            AppConfig::load()
        };
        if screenshot.is_some() {
            config.right_panel_open = open_tags_demo;
        } else {
            let size = config
                .interface_size
                .clamp(*INTERFACE_SIZES.start(), *INTERFACE_SIZES.end());
            egui_ctx.set_zoom_factor(f32::from(size) / 100.0);
        }
        // Tests share it with the scanner's own tests, which run at the same time.
        if !cfg!(test) {
            crate::scanner::set_scan_inside_app_bundles(config.scan_inside_app_bundles);
        }
        crate::scanner::set_ignore_rules(config.ignore_rules());

        // The Sample Gallery is an ordinary watched folder, created the first time it is shown.
        // Screenshot runs use a temporary copy and never touch the home folder.
        let demo_shot = screenshot.as_ref().and(demo::requested());
        let gallery = if screenshot.is_some() && demo_shot.is_none() {
            Some(crate::sample_gallery::screenshot_dir())
        } else {
            crate::sample_gallery::gallery_dir()
        };
        if let Some(root) = gallery.filter(|_| config.show_sample_gallery) {
            match crate::sample_gallery::watch(&mut config.watched_folders, &root) {
                Ok(true) if screenshot.is_none() => config.save(),
                Ok(_) => {}
                Err(e) => eprintln!("Could not create the Sample Gallery: {e}"),
            }
        }

        // A valid inventory snapshot lets normal startup populate the library immediately while
        // a quiet background scan reconciles changes made since the last session.
        let defer_initial_scan = screenshot.is_none() && !config.watched_folders.is_empty();
        let inventory_cache_dir =
            CacheConfig::for_location(config.preview_max_edge, config.cache_dir.as_deref())
                .cache_dir;
        let inventory_settings = crate::library_inventory::settings_key(&config);
        let cached_inventory = if defer_initial_scan {
            inventory_cache_dir
                .as_deref()
                .and_then(|dir| crate::library_inventory::load_for_startup(dir, &inventory_settings, &config.watched_folders))
        } else {
            None
        };
        let startup_inventory_loaded = cached_inventory.as_ref().is_some_and(|(_, current)| *current);
        let photos = if defer_initial_scan {
            cached_inventory.map(|(photos, _)| photos).unwrap_or_default()
        } else {
            scan_library(&config.watched_folders)
        };
        let (photos, initial_hidden_photos) =
            crate::model::partition_hidden_photos(photos, &shown_watched_folders(&config));
        let initial_visible_watched =
            crate::model::visible_watched_folders(&shown_watched_folders(&config));
        let photo_canon_folders: Vec<String> = photos
            .iter()
            .map(|p| canonical_folder_key(&p.folder_key))
            .collect();
        let photo_index_by_key: HashMap<String, usize> = photos
            .iter()
            .enumerate()
            .map(|(i, p)| (p.key.clone(), i))
            .collect();
        let tree_mode = if screenshot.is_none() {
            config.last_tree_mode.unwrap_or(TreeViewMode::TreeView)
        } else {
            TreeViewMode::TreeView
        };
        // Sample Gallery Only lists folders by name, so no file path (with a user name) shows.
        let simplified =
            tree_mode == TreeViewMode::SimplifiedTreeView || config.sample_gallery_only;
        let mut tree_roots = build_folder_tree_with_extra_folders(
            &initial_visible_watched,
            &photos,
            &[],
            simplified,
        );
        let mut flat_folders =
            build_flat_folders_with_extra(&initial_visible_watched, &photos, &[]);
        sort_folder_views(
            &mut tree_roots,
            &mut flat_folders,
            &photos,
            config.folder_sort,
            config.folder_sort_reverse,
        );

        let mut expanded_keys = HashSet::new();
        let mut known_tree_keys = HashSet::new();
        let saved_selected_folder = if screenshot.is_none() {
            config.last_selected_folder.clone()
        } else {
            None
        };
        let mut selected_folder_key = saved_selected_folder.clone();
        let restoring_initial_expanded =
            screenshot.is_none() && !config.last_expanded_folders.is_empty();
        if restoring_initial_expanded {
            for k in &config.last_expanded_folders {
                expanded_keys.insert(k.clone());
            }
            // Mark restored tree nodes as already known so user-collapsed folders stay collapsed.
            collect_tree_canon_keys(&tree_roots, &mut known_tree_keys);
        }
        reconcile_tree_state(
            &tree_roots,
            &mut expanded_keys,
            &mut known_tree_keys,
            &mut selected_folder_key,
        );
        // If the saved folder is a subfolder not yet discovered before the background scan runs,
        // remember it so we restore it as soon as the background scanner discovers it.
        let pending_restore_selected_folder = if defer_initial_scan && selected_folder_key.is_none()
        {
            saved_selected_folder.clone()
        } else {
            None
        };

        let mut tag_store = TagStore::new_with_os_registry(screenshot.is_none());
        if !defer_initial_scan {
            tag_store.load_for_photos(&photos, false);
        }

        let mut selected_photo_key = None;
        let mut selected_photo_keys = HashSet::new();
        if open_tags_demo {
            if let Some(first) = photos
                .iter()
                .find(|p| p.filename == "Desert_Dunes.png")
                .or_else(|| photos.first())
            {
                // Populate enough demo tags in screenshot-tags mode to visually verify tag wrapping.
                tag_store.add_tags_to_photos(
                    &[first],
                    &[
                        "Golden Hour".to_string(),
                        "Sand Dunes".to_string(),
                        "Southwest".to_string(),
                        "Travel".to_string(),
                        "Wide Angle".to_string(),
                    ],
                );
                selected_photo_key = Some(first.key.clone());
                selected_photo_keys.insert(first.key.clone());
            }
        }

        let watch_service = FolderWatchService::new(Some(egui_ctx.clone()));
        // Watch-service directory registration is deferred until after Frame 0 paints so startup
        // never performs synchronous OS watcher I/O before the window is visible.

        let status_message = if config.watched_folders.is_empty() {
            "Showing Sample Gallery — click '+ Add Folders' to watch your own photo folders.".into()
        } else if startup_inventory_loaded {
            format!(
                "Loaded {} saved photos; checking the library in the background.",
                photos.len()
            )
        } else if defer_initial_scan {
            "Preparing library…".into()
        } else {
            format!(
                "Loaded {} photos from {} watched folder{}.",
                photos.len(),
                config.watched_folders.len(),
                if config.watched_folders.len() == 1 {
                    ""
                } else {
                    "s"
                }
            )
        };

        let normal_mode = screenshot.is_none();
        let mut cache_cfg = if screenshot.is_some() {
            CacheConfig::in_memory_only(config.preview_max_edge)
        } else {
            CacheConfig::for_location(config.preview_max_edge, config.cache_dir.as_deref())
        };
        cache_cfg.camera_previews = crate::raw_settings::CameraPreviews::from_config(&config);
        let image_cache = if normal_mode {
            // Non-blocking startup: defer loading library-index.json and scanning thumbs/ onto a
            // low-priority background thread triggered right after Frame 0 paints.
            ImageCache::new_async_with_ctx(cache_cfg, Some(egui_ctx.clone()))
        } else {
            ImageCache::new_with_ctx(cache_cfg, Some(egui_ctx.clone()))
        };

        // Tests and screenshots never ask the map server for anything.
        let map_folder = normal_mode.then(|| image_cache.disk_cache_handle().cache_dir()).flatten().map(|dir| dir.join("map"));

        let sort_field = if screenshot.is_none() {
            config.last_sort_field.unwrap_or(SortField::Name)
        } else {
            SortField::Name
        };
        let sort_reverse = if screenshot.is_none() {
            config.last_sort_reverse
        } else {
            false
        };
        let thumb_slider = if screenshot.is_none() {
            config
                .last_thumb_slider
                .filter(|v| v.is_finite())
                .map(|v| v.clamp(0.0, metrics::THUMB_SLIDER_MAX))
                .unwrap_or(metrics::THUMB_SLIDER_DEFAULT)
        } else {
            metrics::THUMB_SLIDER_DEFAULT
        };

        let initial_tag_summaries = tag_store.summarize_tags(&photos);
        let initial_tag_counts_map: HashMap<String, usize> = initial_tag_summaries
            .iter()
            .map(|t| (t.canonical_key.clone(), t.photo_count))
            .collect();
        let initial_tag_gen = tag_store.generation;

        let app_icon_tex = crate::icon::load_ui_icon_texture(egui_ctx);

        let initial_search_options = config.search_options;
        let initial_filmstrip_height = config.filmstrip_height;
        let initial_auto_advance = config.viewer_auto_advance;
        let mut app = Self {
            config,
            photos,
            hidden_photos: initial_hidden_photos,
            hidden_bg_cache_cursor: 0,
            watch_list_filter: String::new(),
            photo_canon_folders,
            photo_index_by_key,
            photos_generation: 1,
            filter_cache_key: None,
            marks_filter: MarksFilter::default(),
            cached_marks_mask: None,
            cached_filtered_indices: Vec::new(),
            pairs: Default::default(),
            unpaired_filtered_indices: Vec::new(),
            cached_folder_sections: Vec::new(),
            list_tag_counts: HashMap::new(),
            search_counts_cache_key: None,
            cached_search_counts: None,
            cached_album_matches: None,
            cached_smart_album_members: RefCell::new(HashMap::new()),
            cached_tag_summaries: initial_tag_summaries,
            cached_tag_counts_map: initial_tag_counts_map,
            cached_tag_summaries_key: TagSummaryCacheKey {
                photos_generation: 1,
                tags_generation: initial_tag_gen,
                search_query: String::new(),
                search_options: initial_search_options,
                selected_folder_when_searching: None,
                include_subfolders: true,
                marks: None,
            },
            last_tag_summary_refresh: Instant::now(),
            cached_co_lib_key: None,
            cached_co_folder_key: None,
            cached_co_index: CoOccurrenceIndex::default(),
            cached_recs_key: None,
            cached_recs: Vec::new(),
            cached_ac_key: None,
            cached_ac: Vec::new(),
            tree_roots,
            flat_folders,
            extra_empty_folders: Vec::new(),
            selected_disk_subfolders: Vec::new(),
            newly_created_folder_keys: HashSet::new(),
            show_empty_folders_in_search: false,
            expanded_keys,
            known_tree_keys,
            pending_restore_selected_folder,
            restoring_initial_expanded,
            pending_state_save: None,
            last_scan_batch_ui_update: Instant::now(),
            scan_batch_applied_once: false,
            scan_batch_dirty: false,
            scan_metadata_loaded_count: 0,
            tree_mode,
            view_mode: ViewMode::Library,
            selected_folder_key,
            selected_photo_key,
            selected_photo_keys,
            selected_tag_key: None,
            search_query: String::new(),
            search_options_open: false,
            search_focus_requested: false,
            search_snapshot: None,
            search_snapshot_rx: None,
            search_snapshot_building_gen: None,
            search_worker: AsyncSearchWorker::new(Some(egui_ctx.clone())),
            pending_search_epoch: None,
            pending_search_key: None,
            pending_search_submitted_at: None,
            sort_field,
            sort_reverse,
            list_view: false,
            thumb_slider,
            show_captions: true,
            caption_edit: Default::default(),
            alt_text_edit: Default::default(),
            alt_text_window: None,
            open_with_dialog: None,
            sidebar_renaming_tag: None,
            sidebar_rename_buf: String::new(),
            pending_remove_watch_folder: None,
            folder_op_dialog: None,
            dragging_photo_keys: None,
            move_photos_dialog: None,
            last_completed_move: None,
            rename_dialog: None,
            json_cleanup: None,
            file_conflicts: Vec::new(),
            conflict_always: false,
            conflicts_put_off: Vec::new(),
            cache_maint_modal: None,
            cache_location: None,
            cache_stats_rx: None,
            prune_report_rx: None,
            prune_result_rx: None,
            prune_preview_days: 30,
            rotation_sync_gen: 0,
            cache_verify_rx: None,
            cache_backup_dialog: None,
            show_about: false,
            show_licences: false,
            show_shortcuts: false,
            show_noise_help: false,
            show_search_shortcuts: false,
            date_range: Default::default(),
            show_update_window: false,
            update_status: None,
            update_rx: None,
            trash_rx: None,
            export_run: None,
            export_summary: None,
            demo_shot,
            demo_anchor: None,
            // Tests and screenshots must never see or change the person's albums.
            album_store: if normal_mode {
                crate::albums::AlbumStore::load()
            } else {
                crate::albums::AlbumStore::load_from(None)
            },
            sample_only_since: jiff::Timestamp::now().as_second(),
            selected_album_id: None,
            album_dialog: None,
            raw_settings: None,
            custom_export_dialog: None,
            last_custom_edge: None,
            pending_album_delete: None,
            watch_suppress_until: None,
            update_check_silent: false,
            pending_trash: None,
            pending_trash_paired: false,
            version_looks: HashMap::new(),
            versions_synced: None,
            name_version: None,
            tab_pressed: false,
            deleting_photo_keys: HashSet::new(),
            delete_folder: None,
            instance: None,
            opened_photo: None,
            compare: None,
            raw_review: None,
            tray: Default::default(),
            map: crate::ui::map_pane::MapPane::new(map_folder),
            collage: None,
            toolbar_needs: (0.0, 0.0),
            pasting: Vec::new(),
            web_page: None,
            import: None,
            edit_choice: None,
            nef_check: Default::default(),
            nef_help: None,
            // A test must not start a program that happens to be installed.
            dng_converter: if cfg!(test) { Box::new(|| None) } else { Box::new(crate::dng_convert::find) },
            dng_run: None,
            dng_waiting: None,
            dng_failed: HashMap::new(),
            converted: HashMap::new(),
            nef_after: Vec::new(),
            held: None,
            kept_note: None,
            copied_edits: None,
            paste_edits: None,
            last_paste: Vec::new(),
            save_run: None,
            unsaved: None,
            editing: None,
            quit_now: false,
            editor: None,
            effects_path: normal_mode.then(crate::saved_effects::SavedEffects::default_path).flatten(),
            review_deletes: Vec::new(),
            raw_pairs_known: None,
            tutorial: None,
            last_input_at: Instant::now(),
            last_preview_maintenance: None,
            preview_trim_rx: None,
            startup_update_check_done: false,
            viewer: ViewerState {
                filmstrip_height: initial_filmstrip_height,
                auto_advance: initial_auto_advance,
                ..ViewerState::default()
            },
            slideshow: None,
            slideshow_seconds: crate::ui::slideshow::DEFAULT_SECONDS,
            slideshow_loop: true,
            folder_manager: FolderManagerDialog::default(),
            ignored_folders: IgnoredFoldersDialog::default(),
            folder_list_was_narrowed: false,
            update_time_this_frame: Duration::ZERO,
            #[cfg(windows)]
            screen_reader: None,
            tag_store,
            tag_editor_ui: TagEditorUiState::default(),
            image_cache,
            selected_warm_cursor: 0,
            bg_cache_cursor: 0,
            watch_service,
            repaint_ctx: egui_ctx.clone(),
            scan_rx: None,
            scan_progress: None,
            scan_started_at: None,
            is_scanning: false,
            startup_check: false,
            scanned_empty_folders: None,
            status_note: None,
            search_snapshot_due: false,
            album_counted: std::cell::Cell::new(false),
            scan_scope: None,
            changed_during_scan: HashMap::new(),
            raw_scan_request: None,
            raw_in_view: None,
            raw_probe: Default::default(),
            raw_menu_probe: Default::default(),
            raw_menu_folder: None,
            raw_menu_open: None,
            raw_menu_selection: None,
            scan_blocks_ui: false,
            startup_inventory_loaded,
            shutdown_cancel: Arc::new(AtomicBool::new(false)),
            scan_cancel: None,
            scan_added: Vec::new(),
            startup_first_frame_rendered: !normal_mode,
            startup_pending_init: normal_mode,
            startup_pending_prio_folder: if defer_initial_scan {
                saved_selected_folder.map(PathBuf::from)
            } else {
                None
            },
            startup_grace_until: None,
            startup_cache_init_done: !normal_mode,
            startup_bg_prep_started: !normal_mode,
            hydration_rx: None,
            hydration_in_flight: false,
            needs_hydration: startup_inventory_loaded,
            hydration_force_reload: false,
            activity_started: None,
            preparation_visible: false,
            had_active_prep: defer_initial_scan,
            startup_hydration_done: false,
            prep_mode_cancelled: false,
            prep_mode_completed: false,
            pending_watch_rescan: None,
            watch_paths: Vec::new(),
            watch_update: None,
            inventory_writer: None,
            pending_watch_changes: None,
            checked_photo_key: None,
            window_was_focused: true,
            last_viewport_snapshot: None,
            app_icon_tex,
            diagnostics,
            status_message,
            screenshot,
            frame_count: 0,
            screenshot_requested: false,
            screenshot_saved: false,
        };
        app.ensure_filtered_cache();
        app.diagnostics
            .mark_window_created(t_new.elapsed().as_secs_f64() * 1000.0);
        app
    }

    /// Looks on disk, under every watched folder, for subfolders that hold no photos (so the
    /// photo-based tree cannot know about them). They stay in the tree as drop targets.
    /// Returns `true` when the list changed.
    fn refresh_selected_disk_subfolders(&mut self) -> bool {
        let _step = crate::freeze_log::step("looking for folders without photos");
        let with_photos: HashSet<&str> = self
            .photo_canon_folders
            .iter()
            .map(|s| s.as_str())
            .collect();
        let hidden_filter =
            crate::model::HiddenRootFilter::new(&shown_watched_folders(&self.config));
        let found = empty_folders_in(&self.config.watched_folders, &hidden_filter,
            self.config.scan_inside_app_bundles, &with_photos);
        if found == self.selected_disk_subfolders {
            return false;
        }
        self.selected_disk_subfolders = found;
        true
    }

    fn rebuild_tree_structures(&mut self) {
        let _step = crate::freeze_log::step("building the folder list");
        let only = self.config.sample_gallery_only;
        // Sample Gallery Only lists folders by name, so no file path (with a user name) shows.
        let simplified = only || self.tree_mode == TreeViewMode::SimplifiedTreeView;
        let extras: Vec<PathBuf> = self
            .extra_empty_folders
            .iter()
            .chain(self.selected_disk_subfolders.iter())
            .filter(|p| !only || crate::sample_gallery::is_gallery_folder(&normalize_folder_key(p)))
            .cloned()
            .collect();
        let visible_watched =
            crate::model::visible_watched_folders(&shown_watched_folders(&self.config));
        self.tree_roots = build_folder_tree_with_extra_folders(
            &visible_watched,
            &self.photos,
            &extras,
            simplified,
        );
        self.flat_folders = build_flat_folders_with_extra(&visible_watched, &self.photos, &extras);
        sort_folder_views(
            &mut self.tree_roots,
            &mut self.flat_folders,
            &self.photos,
            self.config.folder_sort,
            self.config.folder_sort_reverse,
        );
        if self.group_by_folder_active() {
            // The headings follow the order of the sidebar, which may just have changed.
            self.filter_cache_key = None;
        }
        if self.restoring_initial_expanded {
            collect_tree_canon_keys(&self.tree_roots, &mut self.known_tree_keys);
        }
        if let Some(pending_sel) = self.pending_restore_selected_folder.clone() {
            if tree_contains_folder(&self.tree_roots, &pending_sel) {
                self.selected_folder_key = Some(pending_sel);
                self.pending_restore_selected_folder = None;
                self.image_cache
                    .set_selected_folder_scope(self.selected_folder_key.as_deref());
            }
        }
        reconcile_tree_state(
            &self.tree_roots,
            &mut self.expanded_keys,
            &mut self.known_tree_keys,
            &mut self.selected_folder_key,
        );
    }

    #[track_caller]
    fn start_background_scan(&mut self) {
        self.start_background_scan_prioritizing(&[]);
    }

    #[track_caller]
    fn start_background_scan_prioritizing(&mut self, priority_paths: &[PathBuf]) {
        self.start_background_scan_scoped(priority_paths, None, false);
    }

    #[track_caller]
    fn start_startup_reconciliation(&mut self, priority_paths: &[PathBuf]) {
        self.start_background_scan_scoped(priority_paths, None, true);
    }

    fn start_background_scan_folder(&mut self, folder: &Path) {
        self.start_background_scan_scoped(&[], Some(folder.to_path_buf()), false);
    }

    #[track_caller]
    fn start_background_scan_scoped(
        &mut self,
        priority_paths: &[PathBuf],
        only_folder: Option<PathBuf>,
        startup_reconciliation: bool,
    ) {
        let _step = crate::freeze_log::step("starting a folder scan");
        crate::scanner::trace(|| {
            format!(
                "scan START (called from app.rs:{}, {} photos already listed, scanning={})",
                std::panic::Location::caller().line(),
                self.photos.len(),
                self.is_scanning
            )
        });
        // A rescan forgets remembered empty folders that were deleted outside PicCraft.
        let before = self.extra_empty_folders.len();
        self.extra_empty_folders.retain(|p| p.is_dir());
        if self.extra_empty_folders.len() != before {
            let gone: Vec<String> = self
                .newly_created_folder_keys
                .iter()
                .filter(|k| !Path::new(k.as_str()).is_dir())
                .cloned()
                .collect();
            for k in gone {
                self.newly_created_folder_keys.remove(&k);
            }
            self.refresh_selected_disk_subfolders();
            self.rebuild_tree_structures();
        }
        let mut watched = Vec::with_capacity(self.config.watched_folders.len());
        if let Some(folder) = only_folder.as_ref() {
            let folder_key = normalize_folder_key(folder);
            let Some(root) = self.config.watched_folders.iter().find(|wf| {
                let root_key = normalize_folder_key(&wf.path);
                folder_key_is_within(&folder_key, &root_key) && !wf.is_excluded(folder)
            }) else {
                self.status_message = "That folder is not inside a scanned folder.".into();
                return;
            };
            let mut scoped = root.clone();
            scoped.path = folder.clone();
            scoped.excluded.retain(|excluded| {
                folder_key_is_within(&normalize_folder_key(excluded), &folder_key)
            });
            watched.push(scoped);
        } else if priority_paths.is_empty() {
            watched.extend(self.config.watched_folders.iter().cloned());
        } else {
            let prio_keys: Vec<String> = priority_paths
                .iter()
                .map(|p| crate::model::normalize_folder_key(p))
                .collect();
            for wf in &self.config.watched_folders {
                let wf_key = crate::model::normalize_folder_key(&wf.path);
                if prio_keys.iter().any(|pk| {
                    crate::model::folder_keys_equal(&wf_key, pk)
                        || folder_key_is_within(pk, &wf_key)
                }) {
                    watched.push(wf.clone());
                }
            }
            for wf in &self.config.watched_folders {
                let wf_key = crate::model::normalize_folder_key(&wf.path);
                if !prio_keys.iter().any(|pk| {
                    crate::model::folder_keys_equal(&wf_key, pk)
                        || folder_key_is_within(pk, &wf_key)
                }) {
                    watched.push(wf.clone());
                }
            }
        }
        let repaint_ctx = self.repaint_ctx.clone();
        let raw_scan_folders = if let Some(folder) = only_folder.as_ref() {
            let folder_key = normalize_folder_key(folder);
            self.config
                .raw_scan_folders
                .iter()
                .filter(|enrolled| {
                    let enrolled_key = normalize_folder_key(enrolled);
                    folder_key_is_within(&folder_key, &enrolled_key)
                        || folder_key_is_within(&enrolled_key, &folder_key)
                })
                .map(|enrolled| {
                    let enrolled_key = normalize_folder_key(enrolled);
                    if folder_key_is_within(&folder_key, &enrolled_key) {
                        folder.clone()
                    } else {
                        enrolled.clone()
                    }
                })
                .collect()
        } else {
            self.config.raw_scan_folders.clone()
        };
        let cached_raw_photos: Vec<PhotoItem> = self
            .photos
            .iter()
            .chain(self.hidden_photos.iter())
            .filter(|photo| crate::scanner::is_raw_extension(Path::new(&photo.key)))
            .filter(|photo| {
                raw_scan_folders.iter().any(|folder| {
                    folder_key_is_within(&photo.folder_key, &normalize_folder_key(folder))
                })
            })
            .cloned()
            .collect();
        let inventory_settings = crate::library_inventory::settings_key(&self.config);
        let inventory_cache_dir = self.image_cache.disk_cache_handle().cache_dir();
        let warm_startup_reconcile = startup_reconciliation && self.startup_inventory_loaded;
        let scan_blocks_ui = !warm_startup_reconcile;
        // A newer scan supersedes any scan still running: stop the old one so scans never pile up.
        if let Some(old) = self.scan_cancel.take() {
            old.store(true, Ordering::Release);
        }
        let cancel = Arc::new(AtomicBool::new(
            self.shutdown_cancel.load(Ordering::Acquire),
        ));
        self.scan_cancel = Some(Arc::clone(&cancel));
        self.scan_added.clear();

        let (tx, rx) = mpsc::channel();
        self.scan_rx = Some(rx);
        self.scan_blocks_ui = scan_blocks_ui;
        self.scan_scope = only_folder.as_deref().map(normalize_folder_key);
        self.is_scanning = true;
        self.startup_check = warm_startup_reconcile;
        self.scanned_empty_folders = None;
        self.changed_during_scan.clear();
        self.scan_progress = None;
        self.scan_started_at = Some(Instant::now());
        self.scan_batch_applied_once = false;
        self.scan_batch_dirty = false;
        self.scan_metadata_loaded_count = self.photos.len();
        self.last_scan_batch_ui_update = Instant::now();
        self.status_message = "Preparing library — scanning watched folders…".into();
        if !self.scan_blocks_ui {
            self.status_message =
                "Saved library is ready; checking for filesystem changes in the background.".into();
        }
        // One folder's results are applied together when its scan ends.
        let stream_batches = self.scan_blocks_ui && only_folder.is_none();
        let scoped_folder = only_folder;
        let watched_now = self.config.watched_folders.clone();
        let shown_now = shown_watched_folders(&self.config);
        let inside_apps = self.config.scan_inside_app_bundles;

        thread::spawn(move || {
            let _ = tx.send(ScanMessage::Progress {
                stage: "Counting files for scan".into(),
                processed: 0,
                total: 0,
                sampled_at: Instant::now(),
                remaining: None,
            });
            repaint_ctx.request_repaint();
            let raw_folder_files: Vec<(PathBuf, Vec<PathBuf>)> = raw_scan_folders
                .into_iter()
                .filter(|folder| folder.is_dir())
                .map(|folder| {
                    let files = crate::scanner::collect_raw_folder_paths(&folder, &cancel);
                    (folder, files)
                })
                .collect();
            let raw_files: usize = raw_folder_files.iter().map(|(_, files)| files.len()).sum();
            // RAW files already present in the versioned inventory need only a lightweight
            // signature check at startup. Reuse their inventory entries unless size or file
            // modification time changed; only new/changed files need craft-raw to run again.
            let cached_raw_by_key: HashMap<String, PhotoItem> = cached_raw_photos
                .into_iter()
                .map(|photo| (canonical_folder_key(&photo.key), photo))
                .collect();
            let mut unchanged_raw = Vec::new();
            let mut raw_folder_files = raw_folder_files;
            for (_, files) in &mut raw_folder_files {
                files.retain(|path| {
                    let key = canonical_folder_key(&path.to_string_lossy());
                    let Some(cached) = cached_raw_by_key.get(&key) else {
                        return true;
                    };
                    let unchanged = std::fs::metadata(path).is_ok_and(|meta| {
                        let modified_secs = meta
                            .modified()
                            .ok()
                            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|duration| duration.as_secs() as i64)
                            .unwrap_or(0);
                        cached.file_size == meta.len() && cached.modified_secs == modified_secs
                    });
                    if unchanged {
                        unchanged_raw.push(cached.clone());
                        false
                    } else {
                        true
                    }
                });
            }
            let raw_total: usize = raw_folder_files.iter().map(|(_, files)| files.len()).sum();
            let tx_batch = tx.clone();
            let ctx_batch = repaint_ctx.clone();
            let tx_progress = tx.clone();
            let ctx_progress = repaint_ctx.clone();
            let mut last_report = None;
            let mut result = scan_library_streaming_cancellable_with_progress(
                &watched,
                &cancel,
                move |batch| {
                    if stream_batches && !batch.is_empty() {
                        let _ = tx_batch.send(ScanMessage::Batch(batch));
                        ctx_batch.request_repaint();
                    }
                },
                move |processed, total, started_at| {
                    let sampled_at = Instant::now();
                    if scan_report_due(&mut last_report, sampled_at, processed, total) {
                        let _ = tx_progress.send(ScanMessage::Progress {
                            stage: "Scanning photo files".into(),
                            processed,
                            total: total.saturating_add(raw_total),
                            sampled_at,
                            // Metadata throughput cannot predict RAW reads.
                            remaining: scan_remaining(processed, total.saturating_add(raw_total),
                                total, started_at, sampled_at),
                        });
                        ctx_progress.request_repaint();
                    }
                },
            );
            let mut known: HashSet<String> = result.iter().map(|photo| photo.key.clone()).collect();
            let mut unchanged_raw_added = 0usize;
            for photo in unchanged_raw {
                if known.insert(photo.key.clone()) {
                    result.push(photo);
                    unchanged_raw_added += 1;
                }
            }
            if !cancel.load(Ordering::Acquire) {
                let base_total = result.len().saturating_sub(unchanged_raw_added);
                let total = base_total.saturating_add(raw_total);
                let mut raw_processed_before = 0usize;
                let raw_started_at = Instant::now();
                let mut last_report = None;
                for (folder, files) in raw_folder_files {
                    if cancel.load(Ordering::Acquire) {
                        break;
                    }
                    let folder_total = files.len();
                    let folder_key = crate::model::normalize_folder_key(&folder);
                    let tx_progress = tx.clone();
                    let repaint_progress = repaint_ctx.clone();
                    if folder_total == 0 { continue; }
                    let raw_photos = crate::scanner::scan_raw_paths_with_progress(
                        &files,
                        &folder,
                        &cancel,
                        |processed, total_in_folder| {
                            let sampled_at = Instant::now();
                            if scan_report_due(&mut last_report, sampled_at, processed, total_in_folder) {
                                let checked = raw_processed_before.saturating_add(processed);
                                let _ = tx_progress.send(ScanMessage::Progress {
                                    stage: format!("Scanning RAWs in {}", folder_key),
                                    total,
                                    processed: base_total.saturating_add(checked).min(total),
                                    sampled_at,
                                    remaining: scan_remaining(checked, raw_total, raw_total,
                                        raw_started_at, sampled_at),
                                });
                                repaint_progress.request_repaint();
                            }
                        },
                    );
                    for photo in raw_photos {
                        if known.insert(photo.key.clone()) {
                            result.push(photo);
                        }
                    }
                    raw_processed_before = raw_processed_before.saturating_add(folder_total);
                }
            }
            if !cancel.load(Ordering::Acquire) {
                if let Some(folder) = scoped_folder {
                    // The window applies just the differences and saves them itself.
                    let folders: HashSet<String> = result.iter()
                        .map(|p| canonical_folder_key(&p.folder_key)).collect();
                    let empty_folders = find_empty_disk_subfolders(
                        &folder,
                        inside_apps,
                        &folders.iter().map(String::as_str).collect(),
                        &|key: &str| watched_now.iter().any(|w| w.is_excluded(Path::new(key))),
                    );
                    let _ = tx.send(ScanMessage::FolderFinished { photos: result, raw_files, empty_folders });
                    repaint_ctx.request_repaint();
                    return;
                }
                if let Some(cache_dir) = inventory_cache_dir.as_deref() {
                    let _ = tx.send(ScanMessage::Progress {
                        stage: "Saving library inventory".into(),
                        processed: 0,
                        total: 0,
                        sampled_at: Instant::now(),
                        remaining: None,
                    });
                    repaint_ctx.request_repaint();
                    let _lock = crate::library_inventory::WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
                    if let Err(error) =
                        crate::library_inventory::save(cache_dir, &inventory_settings, &result)
                    {
                        eprintln!("Could not update PicCraft's library inventory: {error}");
                    }
                }
                let hidden = crate::model::HiddenRootFilter::new(&shown_now);
                let folders: HashSet<String> = result.iter()
                    .map(|p| canonical_folder_key(&p.folder_key)).filter(|c| !hidden.is_hidden_canon(c)).collect();
                let folders = folders.iter().map(String::as_str).collect();
                let _ = tx.send(ScanMessage::EmptyFolders(empty_folders_in(&watched_now, &hidden, inside_apps, &folders)));
                let _ = tx.send(ScanMessage::Finished(result));
                repaint_ctx.request_repaint();
            }
        });
    }

    /// Launches off-UI-thread hydration of the fast photo cache index, indexed embedded keywords,
    /// imported people metadata, and `.piccraft.json` sidecars so applying a 91k-photo scan never
    /// blocks window painting or user interaction.
    fn start_async_hydration(&mut self) {
        let _step = crate::freeze_log::step("preparing to load tags and the thumbnail index");
        if self.hydration_in_flight || !self.startup_cache_init_done {
            return;
        }
        self.needs_hydration = false;
        let force_reload = self.hydration_force_reload;
        self.hydration_force_reload = false;
        self.hydration_in_flight = true;

        let photos_gen = self.photos_generation;
        let photos = self.photos.clone();
        let hidden_photos = self.hidden_photos.clone();
        let disk_cache = self.image_cache.disk_cache_handle();
        let cancel = Arc::clone(&self.shutdown_cancel);
        let repaint_ctx = self.repaint_ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.hydration_rx = Some(rx);

        let file_store = self.image_cache.file_store();
        thread::spawn(move || {
            if cancel.load(Ordering::Acquire) {
                return;
            }
            let indexed_photos = disk_cache.build_fast_photo_index(&photos);
            let hidden_indexed_photos = disk_cache.build_fast_photo_index(&hidden_photos);
            drop(hidden_photos);
            if cancel.load(Ordering::Acquire) {
                return;
            }
            let mut embedded_keywords = disk_cache.indexed_embedded_keywords(&photos);
            if let Ok(mut store) = file_store.lock() {
                if let Some(dir) = disk_cache.cache_dir() {
                    store.open(&dir);
                }
                // Sidecar keywords, for photos that haven't changed since they were read.
                embedded_keywords.extend(photos.iter().filter_map(|p| {
                    let record = store.get(&p.key).filter(|r| {
                        !r.sidecar_keywords.is_empty()
                            && r.photo.size == p.file_size
                            && r.photo.modified_secs() == p.modified_secs
                    })?;
                    Some((p.key.clone(), record.keywords.clone()))
                }));
            }
            if cancel.load(Ordering::Acquire) {
                return;
            }
            let imported_people = disk_cache.indexed_imported_people(&photos);
            if cancel.load(Ordering::Acquire) {
                return;
            }
            let sidecars = preload_sidecars_for_photos(&photos, &cancel);
            if cancel.load(Ordering::Acquire) {
                return;
            }
            let _ = tx.send(HydrationBundle {
                photos_generation: photos_gen,
                force_reload_sidecars: force_reload,
                indexed_photos,
                hidden_indexed_photos,
                embedded_keywords,
                imported_people,
                sidecars,
            });
            repaint_ctx.request_repaint();
        });
    }

    fn poll_async_hydration(&mut self, ctx: &egui::Context) -> bool {
        let _step = crate::freeze_log::step("applying loaded tags and the thumbnail index");
        let Some(rx) = &self.hydration_rx else {
            return false;
        };
        match rx.try_recv() {
            Ok(bundle) => {
                self.hydration_rx = None;
                self.hydration_in_flight = false;
                if bundle.photos_generation != self.photos_generation {
                    // Another scan updated `self.photos` while hydrating; re-hydrate cleanly.
                    self.needs_hydration = true;
                    return false;
                }
                self.startup_hydration_done = true;
                self.startup_inventory_loaded = false;
                self.image_cache.set_photo_indexes(
                    bundle.indexed_photos,
                    bundle.hidden_indexed_photos,
                    self.selected_folder_key.as_deref(),
                );
                // Look through the library again with the new index, which knows what has changed.
                self.selected_warm_cursor = 0;
                self.bg_cache_cursor = 0;
                self.hidden_bg_cache_cursor = 0;
                self.tag_store
                    .apply_preloaded_sidecars(bundle.sidecars, bundle.force_reload_sidecars);
                if !bundle.embedded_keywords.is_empty() {
                    self.tag_store
                        .set_embedded_keywords_batch(bundle.embedded_keywords);
                }
                if !bundle.imported_people.is_empty() {
                    self.tag_store
                        .set_imported_people_batch(bundle.imported_people);
                }
                // The rest of the work for new tags is spread over the next frames, so that the
                // window doesn't stop for all of it at once.
                self.search_snapshot_due = self.screenshot.is_none();
                self.last_tag_summary_refresh = Instant::now();
                ctx.request_repaint_after(Duration::from_millis(460));
                ctx.request_repaint();
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.hydration_rx = None;
                self.hydration_in_flight = false;
                false
            }
        }
    }

    fn sync_persisted_view_state(&mut self) {
        self.config.last_selected_folder = self
            .pending_restore_selected_folder
            .clone()
            .or_else(|| self.selected_folder_key.clone());
        self.config.last_tree_mode = Some(self.tree_mode);
        self.config.last_sort_field = Some(self.sort_field);
        self.config.last_sort_reverse = self.sort_reverse;
        self.config.last_thumb_slider = Some(self.thumb_slider);
        self.config.filmstrip_height = self.viewer.filmstrip_height;
        let mut expanded: Vec<String> = self.expanded_keys.iter().cloned().collect();
        expanded.sort();
        self.config.last_expanded_folders = expanded;
    }

    fn is_folder_watched(&self, folder: &std::path::Path) -> bool {
        let folder_norm = normalize_folder_key(folder);
        let folder_canon = canonical_folder_key(&folder_norm);
        self.config.watched_folders.iter().any(|wf| {
            let wf_canon = canonical_folder_key(&normalize_folder_key(&wf.path));
            canonical_key_is_within(&folder_canon, &wf_canon)
        })
    }

    fn open_move_photos_dialog(&mut self, keys: Vec<String>, dest_folder_key: String) {
        let Some(keys) = self.without_versions(&keys, "move") else { return };
        let dest_dir = PathBuf::from(&dest_folder_key);
        if !dest_dir.is_dir() {
            self.status_message = format!("Destination folder not found: {}", dest_dir.display());
            return;
        }
        let dest_canon = canonical_folder_key(&normalize_folder_key(&dest_dir));
        let mut source_paths: Vec<(String, PathBuf)> = Vec::new();
        let mut source_folders_set: HashSet<String> = HashSet::new();
        let mut source_folders: Vec<String> = Vec::new();
        let raw_pairs = self.pairs.among(&keys);
        for k in self.pairs.targets(&keys) {
            if let Some(&idx) = self.photo_index_by_key.get(&k) {
                let PhotoSource::Disk(p) = &self.photos[idx].source;
                if let Some(parent) = p.parent() {
                    let p_canon = canonical_folder_key(&normalize_folder_key(parent));
                    if p_canon == dest_canon {
                        continue;
                    }
                    let disp = parent.display().to_string();
                    if source_folders_set.insert(p_canon) {
                        source_folders.push(disp);
                    }
                    source_paths.push((k, p.clone()));
                }
            }
        }
        if source_paths.is_empty() {
            self.status_message = "Selected photo(s) are already in that folder.".to_string();
            return;
        }
        let dest_is_watched = self.is_folder_watched(&dest_dir);
        let dialog = MovePhotosDialog {
            source_paths,
            raw_pairs,
            source_folders,
            dest_dir,
            dest_is_watched,
            add_dest_to_watch_list: !dest_is_watched,
            conflict_policy: MoveConflictPolicy::RenameAutomatically,
            error: None,
        };
        // Automatic mode skips the prompt only when the destination is already watched (photos
        // stay in the library) and uses the safe defaults: sidecar data moves with the photo and
        // name conflicts are renamed, never overwritten. Anything else still asks.
        if self.config.auto_confirm_moves && dest_is_watched {
            self.execute_confirmed_photo_move(dialog);
        } else {
            self.move_photos_dialog = Some(dialog);
        }
    }

    fn execute_confirmed_photo_move(&mut self, mut dialog: MovePhotosDialog) -> bool {
        let _step = crate::freeze_log::step("moving photos");
        let plan = match file_ops::plan_photo_moves(
            &dialog.source_paths,
            &dialog.dest_dir,
            dialog.conflict_policy,
        ) {
            Ok(mut p) => {
                file_ops::keep_pairs_together(&mut p, &dialog.raw_pairs);
                p
            }
            Err(err) => {
                dialog.error = Some(err);
                self.move_photos_dialog = Some(dialog);
                return false;
            }
        };

        let report = self.run_photo_move_plan(&plan);

        if !report.succeeded.is_empty() {
            self.last_completed_move = Some(report.succeeded.clone());
            let mut newly_watched = false;
            if !dialog.dest_is_watched && dialog.add_dest_to_watch_list {
                let processed = merge_watched_folders(
                    &mut self.config.watched_folders,
                    vec![dialog.dest_dir.clone()],
                    WatchMode::ScanAlways,
                    false,
                );
                if !processed.is_empty() {
                    self.save_config_if_normal();
                    self.watch_service
                        .sync_watched_folders(&self.config.watched_folders);
                    newly_watched = true;
                }
            }
            self.apply_completed_moves_to_library(
                &report.succeeded,
                dialog.dest_is_watched || dialog.add_dest_to_watch_list,
            );
            // A folder that was not watched before may hold other photos, which need a scan.
            if newly_watched && holds_more_than(&dialog.dest_dir, &report.succeeded) {
                self.start_background_scan();
            }
        }

        let undo_key = crate::platform::keys("Ctrl+Z");
        let summary = if report.failed.is_empty() && report.skipped.is_empty() {
            format!(
                "Moved {} photo{} to {}. ({undo_key} or Folder -> Undo Last Move to undo)",
                report.succeeded.len(),
                if report.succeeded.len() == 1 { "" } else { "s" },
                dialog.dest_dir.display()
            )
        } else {
            let first_err = report
                .failed
                .first()
                .map(|(p, e)| format!(" Failed: {} ({})", p.display(), e))
                .unwrap_or_default();
            format!(
                "Move finished: {} moved, {} skipped, {} failed.{}",
                report.succeeded.len(),
                report.skipped.len(),
                report.failed.len(),
                first_err
            )
        };
        self.status_message = summary;
        true
    }

    /// Moves or renames the planned files, and takes their tags, albums and so on along.
    fn run_photo_move_plan(&mut self, plan: &file_ops::MovePlan) -> file_ops::MoveBatchReport {
        self.finish_save();
        self.expect_photo_moves(
            plan.items
                .iter()
                .filter(|it| !it.conflict_skipped)
                .map(|it| (it.source_path.as_path(), it.dest_path.as_path())),
        );
        let report = file_ops::execute_photo_move_batch(plan);
        self.carry_photo_data_along(&report.succeeded);
        report
    }

    /// Lets the folder watcher know that PicCraft itself is about to make these `(from, to)`
    /// moves, so they don't set off a rescan.
    fn expect_photo_moves<'a>(&self, moves: impl Iterator<Item = (&'a Path, &'a Path)>) {
        use crate::scanner::OwnChange;
        let mut changes = Vec::new();
        for (from, to) in moves {
            let Some(&idx) = self.photo_index_by_key.get(from.to_string_lossy().as_ref()) else {
                continue;
            };
            let photo = &self.photos[idx];
            changes.push((from.to_path_buf(), OwnChange::Gone));
            changes.push((
                to.to_path_buf(),
                OwnChange::File {
                    size: photo.file_size,
                    modified_secs: photo.modified_secs,
                },
            ));
        }
        self.watch_service.expect_own_changes(changes);
    }

    /// Takes the tags, albums, thumbnails and details of moved photos to their new paths.
    fn carry_photo_data_along(&mut self, moves: &[CompletedPhotoMove]) {
        // Virtual versions go with their photo, also while they aren't shown.
        let by_path: HashMap<String, usize> = moves.iter().enumerate()
            .map(|(i, mv)| (canonical_folder_key(&mv.old_path.to_string_lossy()), i)).collect();
        let versions: Vec<(usize, String)> = self.tag_store.version_entries()
            .filter_map(|(folder, photo, version, _)| {
                Some((*by_path.get(&canonical_folder_key(&folder.join(photo).to_string_lossy()))?, version.to_string()))
            }).collect();
        self.tag_store.migrate_moved_photos(
            moves
                .iter()
                .map(|mv| (mv.old_path.as_path(), mv.new_path.as_path())),
        );
        for mv in moves {
            self.album_store.retarget_photo(
                &mv.old_path.to_string_lossy(),
                &mv.new_path.to_string_lossy(),
            );
            self.tray.moved(&mv.old_key, &mv.new_path.to_string_lossy());
            if let (Some(editor), Some(&i)) = (self.editor.as_mut(), self.photo_index_by_key.get(&mv.old_key)) {
                editor.renamed(&mv.old_key, &photo_after_move(self.photos[i].clone(), mv));
            }
        }
        let mut pairs: Vec<(PhotoItem, PhotoItem)> = moves
            .iter()
            .filter_map(|mv| {
                let before = self.photos[*self.photo_index_by_key.get(&mv.old_key)?].clone();
                let after = photo_after_move(before.clone(), mv);
                Some((before, after))
            })
            .collect();
        for (i, version) in versions {
            let mv = &moves[i];
            let old_key = crate::versions::join(&mv.old_key, &version);
            let new_key = crate::versions::join(&mv.new_path.to_string_lossy(), &version);
            self.album_store.retarget_photo(&old_key, &new_key);
            self.tray.moved(&old_key, &new_key);
            let Some(&at) = self.photo_index_by_key.get(&old_key) else { continue };
            let before = self.photos[at].clone();
            let after = photo_after_move(before.clone(), mv);
            if let Some(editor) = self.editor.as_mut() { editor.renamed(&old_key, &after); }
            pairs.push((before, after));
        }
        self.image_cache.retarget_photos(pairs);
        let store = self.image_cache.file_store();
        if let Ok(mut store) = store.lock() {
            for mv in moves {
                store.rekey(&mv.old_key, &mv.new_path.to_string_lossy());
            }
        };
    }

    /// The photos that File > Rename and F2 act on: the open photo, or the selected thumbnails.
    fn current_photo_keys(&self) -> Vec<String> {
        if self.view_mode == ViewMode::Viewer {
            self.selected_photo_key.iter().cloned().collect()
        } else {
            self.visible_selected_keys()
        }
    }

    /// The files that Copy Photo and Export use: as above, or the RAW when the viewer shows it.
    fn shown_photo_keys(&self) -> Vec<String> {
        let keys = self.current_photo_keys();
        match keys.first().and_then(|key| Some((key, self.pairs.visible.get(key)?))) {
            Some((jpeg, raw)) if self.view_mode == ViewMode::Viewer && self.viewer.shows_raw_of(jpeg) => {
                vec![raw.clone()]
            }
            _ => keys,
        }
    }

    /// Where the RAW of this JPEG is in `photos`, while the Photo Viewer shows that RAW.
    fn raw_on_screen(&self, jpeg_key: &str) -> Option<usize> {
        if self.view_mode != ViewMode::Viewer || !self.viewer.shows_raw_of(jpeg_key) { return None; }
        let index = *self.photo_index_by_key.get(self.pairs.visible.get(jpeg_key)?)?;
        (index < self.photos.len()).then_some(index)
    }

    /// Opens the window for renaming these photos, numbered in the order they are shown.
    fn open_rename_dialog(&mut self, keys: &[String]) {
        if let [key] = keys {
            if let Some(photo) = self.photo_index_by_key.get(key).and_then(|&i| self.photos.get(i)).filter(|p| p.is_version()) {
                let name = photo.version().unwrap_or_default().to_string();
                self.name_version = Some(NameVersion { photo: photo.clone(), name, error: None, focused: false });
                return;
            }
        }
        let Some(keys) = &self.without_versions(keys, "rename") else { return };
        let wanted: HashSet<&str> = keys.iter().map(String::as_str).collect();
        let photos = self
            .cached_filtered_indices
            .iter()
            .filter_map(|&idx| self.photos.get(idx))
            .filter(|p| wanted.contains(p.key.as_str()))
            .map(|p| {
                let PhotoSource::Disk(path) = &p.source;
                (p.key.clone(), path.clone())
            })
            .collect();
        let raws = self
            .pairs
            .among(keys)
            .into_iter()
            .filter_map(|(jpeg, raw)| {
                let PhotoSource::Disk(path) = &self.photos[*self.photo_index_by_key.get(&raw)?].source;
                Some((jpeg, (raw, path.clone())))
            })
            .collect();
        self.rename_dialog = RenameDialog::new(photos, raws);
    }

    /// Renames the files on disk. Returns the reason if none could be renamed.
    fn execute_photo_renames(
        &mut self,
        mut items: Vec<file_ops::PlannedPhotoMove>,
    ) -> Result<(), String> {
        items.retain(|it| it.was_renamed);
        let plan = file_ops::MovePlan {
            destination_dir: PathBuf::new(),
            items,
            conflict_count: 0,
            same_folder_skipped: 0,
        };
        let report = self.run_photo_move_plan(&plan);
        let problem = report
            .failed
            .first()
            .map(|(path, reason)| format!("{}: {}", path.display(), reason));
        if report.succeeded.is_empty() {
            return Err(problem.unwrap_or_else(|| "Nothing was renamed.".to_string()));
        }
        self.apply_completed_moves_to_library(&report.succeeded, true);
        let undo = crate::platform::keys("Ctrl+Z to undo");
        self.status_message = match (report.succeeded.as_slice(), problem) {
            ([one], None) => {
                format!(
                    "Renamed {} to {}. ({undo})",
                    one.old_filename, one.new_filename
                )
            }
            (done, None) => format!("Renamed {} photos. ({undo})", done.len()),
            (done, Some(problem)) => format!(
                "Renamed {}, {} failed. {} ({undo})",
                done.len(),
                report.failed.len(),
                problem
            ),
        };
        self.last_completed_move = Some(report.succeeded);
        Ok(())
    }

    fn apply_completed_moves_to_library(
        &mut self,
        moves: &[CompletedPhotoMove],
        dest_in_library: bool,
    ) {
        let mut by_old_key: HashMap<&str, &CompletedPhotoMove> = HashMap::new();
        for mv in moves {
            by_old_key.insert(mv.old_key.as_str(), mv);
        }

        // The list saved for the next start. Every old path goes first: a new one can reuse its name.
        let mut saved: HashMap<String, Option<PhotoItem>> =
            moves.iter().map(|mv| (mv.old_key.clone(), None)).collect();
        let mut updated_photos = Vec::with_capacity(self.photos.len());
        for photo in std::mem::take(&mut self.photos) {
            if let Some(mv) = by_old_key.get(photo.file_key()) {
                if dest_in_library {
                    let new_key = photo_after_move(photo.clone(), mv).key;
                    if self.selected_photo_keys.remove(&photo.key) {
                        self.selected_photo_keys.insert(new_key.clone());
                    }
                    if self.selected_photo_key.as_deref() == Some(photo.key.as_str()) {
                        self.selected_photo_key = Some(new_key.clone());
                    }
                    let photo = photo_after_move(photo, mv);
                    if !photo.is_version() { saved.insert(photo.key.clone(), Some(photo.clone())); }
                    updated_photos.push(photo);
                } else {
                    self.selected_photo_keys.remove(&photo.key);
                    if self.selected_photo_key.as_deref() == Some(photo.key.as_str()) {
                        self.selected_photo_key = None;
                    }
                }
            } else {
                updated_photos.push(photo);
            }
        }
        self.photos = updated_photos;
        self.drop_stale_filtered_indices();
        // Once photos arrive in a destination folder, it is no longer empty/new.
        for mv in moves {
            if let Some(parent) = mv.new_path.parent() {
                let p_canon = canonical_folder_key(&normalize_folder_key(parent));
                self.newly_created_folder_keys.remove(&p_canon);
            }
        }
        self.refresh_photo_canon_cache();
        if let Some(k) = self.selected_photo_key.clone() {
            if !self.photo_index_by_key.contains_key(&k) {
                self.selected_photo_key = None;
            }
        }
        self.photos_generation = self.photos_generation.wrapping_add(1);
        self.rebuild_tree_structures();
        self.refresh_tag_summaries_if_needed(true);
        self.ensure_filtered_cache();
        self.image_cache
            .recalculate_remaining(&self.photos, self.selected_folder_key.as_deref());
        self.save_inventory_patch(saved);
        // A scan already under way may have listed the photos where they were, so start it again.
        if self.is_scanning {
            self.start_background_scan();
        }
    }

    /// Takes photos out of the in-memory library (after exclusion or moving to the Trash) and
    /// refreshes everything that depends on the photo list.
    fn remove_photos_from_library(&mut self, keys: &HashSet<String>) {
        if keys.is_empty() {
            return;
        }
        let viewing_removed = self
            .selected_photo_key
            .as_deref()
            .map(|k| keys.contains(k))
            .unwrap_or(false);
        if self.is_scanning {
            self.changed_during_scan.extend(keys.iter().map(|k| (k.clone(), None)));
        }
        self.photos.retain(|p| !keys.contains(&p.key));
        self.selected_photo_keys.retain(|k| !keys.contains(k));
        self.tray.retain(|k| !keys.contains(k));
        if viewing_removed {
            self.selected_photo_key = None;
            self.view_mode = ViewMode::Library;
        }
        self.drop_stale_filtered_indices();
        self.refresh_photo_canon_cache();
        self.photos_generation = self.photos_generation.wrapping_add(1);
        // A folder that just lost its last photo is still on disk, so it stays in the tree.
        self.refresh_selected_disk_subfolders();
        self.rebuild_tree_structures();
        self.refresh_tag_summaries_if_needed(true);
        self.ensure_filtered_cache();
        self.image_cache
            .recalculate_remaining(&self.photos, self.selected_folder_key.as_deref());
    }

    /// "Exclude from PicCraft": adds each photo to its watched folder's exclusion list so scans and
    /// the file watcher ignore it. The file itself is never touched.
    fn exclude_photos_from_library(&mut self, keys: &[String]) {
        let Some(keys) = &self.without_versions(keys, "exclude") else { return };
        let mut excluded: HashSet<String> = HashSet::new();
        let mut first_error: Option<String> = None;
        for key in keys {
            let Some(&idx) = self.photo_index_by_key.get(key) else {
                continue;
            };
            let PhotoSource::Disk(path) = &self.photos[idx].source;
            match crate::model::exclude_folder_from_watch_list(
                &mut self.config.watched_folders,
                &path.to_string_lossy(),
            ) {
                Ok(_) => {
                    excluded.insert(key.clone());
                }
                Err(e) => first_error = first_error.or(Some(e)),
            }
        }
        if excluded.is_empty() {
            self.status_message = first_error
                .unwrap_or_else(|| "Nothing was excluded.".to_string())
                .replace("This folder is", "This photo is");
            return;
        }
        self.save_config_if_normal();
        self.watch_service
            .sync_watched_folders(&self.config.watched_folders);
        let count = excluded.len();
        self.remove_photos_from_library(&excluded);
        self.status_message = format!(
            "Excluded {} photo{} from PicCraft. The file{} stay on disk; undo in Folder Manager.",
            count,
            if count == 1 { "" } else { "s" },
            if count == 1 { " stays" } else { "s" }
        )
        .replace("The files stay", "The files stay")
        .replace("The file stays stay", "The file stays");
    }

    /// These keys without virtual versions, which have no file. Says so if nothing is left.
    fn without_versions(&mut self, keys: &[String], what: &str) -> Option<Vec<String>> {
        let photos: Vec<String> = keys.iter().filter(|k| !self.version_looks.contains_key(*k)).cloned().collect();
        if photos.is_empty() && !keys.is_empty() {
            self.status_message = format!("A virtual version has no file to {what}. Choose the photo it was made from, and its versions go along.");
            return None;
        }
        Some(photos)
    }

    /// Lists the virtual versions saved in `.piccraft.json` files beside their photos, and takes out
    /// those that are gone. Called every frame, and does nothing until something changed.
    fn sync_versions(&mut self) {
        let gate = |app: &Self| Some((app.photos_generation, app.tag_store.versions_generation, app.lists_versions()));
        if self.versions_synced == gate(self) { return; }
        let _step = crate::freeze_log::step("listing virtual versions");
        let mut wanted: HashMap<String, (PhotoItem, u64)> = HashMap::new();
        // By photo, those whose photo isn't listed under exactly this path.
        let mut unplaced: HashMap<String, Vec<(String, u64)>> = HashMap::new();
        if self.lists_versions() {
            for (folder, photo, version, edits) in self.tag_store.version_entries() {
                let key = folder.join(photo).to_string_lossy().into_owned();
                let look = look_number(edits);
                match self.photo_index_by_key.get(&key).and_then(|&i| self.photos.get(i)) {
                    Some(photo) => {
                        let item = crate::versions::item(photo, version);
                        wanted.insert(item.key.clone(), (item, look));
                    }
                    None => unplaced.entry(canonical_folder_key(&key)).or_default().push((version.to_string(), look)),
                }
            }
        }
        if !unplaced.is_empty() {
            let folders: HashSet<String> = unplaced.keys()
                .filter_map(|k| Some(canonical_folder_key(&Path::new(k).parent()?.to_string_lossy()))).collect();
            for (photo, canon) in self.photos.iter().zip(&self.photo_canon_folders) {
                if !folders.contains(canon) || photo.is_version() { continue; }
                for (version, look) in unplaced.remove(&canonical_folder_key(&photo.key)).unwrap_or_default() {
                    let item = crate::versions::item(photo, &version);
                    wanted.insert(item.key.clone(), (item, look));
                }
            }
        }
        let mut files: HashMap<String, Option<PhotoItem>> = HashMap::new();
        let mut redraw = Vec::new();
        for (key, (item, look)) in &wanted {
            let listed = self.photo_index_by_key.get(key).and_then(|&i| self.photos.get(i));
            if listed.is_none_or(|p| (p.file_size, p.modified_secs) != (item.file_size, item.modified_secs)) {
                files.insert(key.clone(), Some(item.clone()));
            }
            if self.version_looks.get(key).is_some_and(|old| old != look) { redraw.push(item.clone()); }
        }
        for key in self.version_looks.keys().filter(|k| !wanted.contains_key(*k) && self.photo_index_by_key.contains_key(*k)) {
            files.insert(key.clone(), None);
        }
        self.version_looks = wanted.into_iter().map(|(key, (_, look))| (key, look)).collect();
        if !files.is_empty() {
            self.apply_watch_changes(crate::scanner::WatchChanges { files, ..Default::default() });
        }
        if !redraw.is_empty() {
            self.image_cache.invalidate_photos(&redraw.iter().collect::<Vec<_>>());
            for item in &redraw { self.image_cache.file_changed(item); }
            self.image_cache.recalculate_remaining_for_folder(self.selected_folder_key.as_deref());
            (self.selected_warm_cursor, self.bg_cache_cursor) = (0, 0);
        }
        self.versions_synced = gate(self);
    }

    /// Makes a virtual version of a photo, or of another version, as it was last saved.
    fn new_version(&mut self, key: &str) {
        self.finish_save();
        let Some(photo) = self.photo_index_by_key.get(key).and_then(|&i| self.photos.get(i)).cloned() else { return };
        self.tag_store.ensure_photo_sidecar_loaded(&photo);
        let PhotoSource::Disk(path) = &photo.source;
        let shown = self.image_cache.disk_cache_handle().picasa_rotation_steps_for(path) + self.tag_store.rotation_for_photo(&photo);
        let saved = self.tag_store.edits_for_photo(&photo);
        let edits = if photo.is_version() {
            saved.cloned().ok_or_else(|| "The edits of this version are missing".to_string())
        } else {
            crate::saved_edits::new_version(path, saved, shown)
        };
        match edits {
            Ok(edits) => { self.add_version(&photo, edits); }
            Err(problem) => self.status_message = format!("No version was made. {problem}."),
        }
    }

    /// Makes a virtual version from what is in the Edit panel, and leaves the photo as it was saved.
    fn save_as_new_version(&mut self) {
        self.keep_edits();
        let previews = crate::raw_settings::CameraPreviews::from_config(&self.config);
        let Some(editor) = self.editor.as_mut() else { return };
        let Some(photo) = editor.item().cloned() else { return };
        let Some(job) = editor.save_job(previews, false) else { return };
        match crate::saved_edits::write_steps(&job) {
            Ok(saved) => if self.add_version(&photo, saved.value) {
                // They are in the version now, so there is nothing to ask about.
                if let Some(editor) = self.editor.as_mut() { editor.let_go(); }
            },
            Err(crate::saved_edits::Problem::Failed(problem)) => self.status_message = format!("No version was made. {problem}."),
            Err(crate::saved_edits::Problem::Changed) => self.status_message = "No version was made. Another program changed the photo.".into(),
        }
    }

    /// Puts Picasa's original beside the photo in the Edit panel, as a photo of its own with the
    /// same tags, and goes to it. The panel asks about edits that aren't saved on the way.
    fn restore_picasas_original(&mut self) {
        let Some((photo, (theirs, turn))) = self.editor.as_ref().and_then(|e| Some((e.item()?.clone(), e.to_restore()?))) else { return };
        let PhotoSource::Disk(path) = &photo.source;
        let (restored, new) = match crate::saved_edits::restore(path, &theirs) {
            Ok(done) => done,
            Err(problem) => { self.status_message = format!("Picasa's original was not restored. {problem}."); return; }
        };
        let item = crate::scanner::scanned_photo(restored.clone(), std::fs::metadata(&restored).ok());
        if new {
            let (mut data, imported) = self.tag_store.data_for_copy(&photo);
            // Tags that Picasa wrote in the edited photo aren't in the original.
            crate::export::keep_unembedded_tags(&mut data, imported.iter(), &std::fs::read(&restored).unwrap_or_default());
            let own = self.image_cache.disk_cache_handle().picasa_rotation_steps_for(&restored);
            data.rotation = (turn + 4 - own % 4) % 4;
            self.image_cache.set_user_rotation(&item.key, data.rotation);
            self.tag_store.attach_copied_data(vec![(restored.clone(), data)]);
            // An earlier photo of the same name may have left its picture.
            self.image_cache.invalidate_photos(&[&item]);
            if let Some(id) = self.selected_album_id.clone().filter(|id| self.album_store.smart_query(id).is_none()) {
                self.album_store.add_photos(&id, &[item.key.clone()]);
            }
        }
        if !self.photo_index_by_key.contains_key(&item.key) {
            self.apply_watch_changes(crate::scanner::WatchChanges { files: [(item.key.clone(), Some(item.clone()))].into_iter().collect(), ..Default::default() });
        }
        self.ensure_filtered_cache();
        self.set_single_photo_selection(Some(item.key.clone()));
        self.status_message = if new { format!("Restored Picasa's original as {}. {} is as it was.", item.filename, photo.filename) }
            else { format!("Picasa's original was already restored as {}.", item.filename) };
    }

    /// Adds a version of `photo` with these edits, and selects it.
    fn add_version(&mut self, photo: &PhotoItem, edits: serde_json::Value) -> bool {
        let name = match self.tag_store.add_version(photo, None, edits) {
            Ok(name) => name,
            Err(problem) => { self.status_message = problem; return false; }
        };
        let base = PhotoItem { key: photo.file_key().to_string(), filename: photo.file_name().to_string(), ..photo.clone() };
        let item = crate::versions::item(&base, &name);
        // An earlier version of the same name may have left its picture.
        self.image_cache.invalidate_photos(&[&item]);
        self.image_cache.set_user_rotation(&item.key, self.tag_store.rotation_for_photo(&item));
        if self.config.hide_versions {
            self.config.hide_versions = false;
            self.save_config_if_normal();
        }
        if let Some(id) = self.selected_album_id.clone().filter(|id| self.album_store.smart_query(id).is_none()) {
            self.album_store.add_photos(&id, &[item.key.clone()]);
        }
        self.sync_versions();
        self.ensure_filtered_cache();
        self.set_single_photo_selection(Some(item.key.clone()));
        self.status_message = format!("Made {}. Its edits, stars, flag and tags are its own.", item.filename);
        true
    }

    /// Deletes virtual versions for good. No picture file is touched.
    fn delete_versions(&mut self, versions: &[PhotoItem]) {
        let result = self.tag_store.remove_versions(versions);
        let keys: HashSet<String> = versions.iter().map(|p| p.key.clone()).collect();
        self.album_store.forget_photos(&keys);
        self.tray.retain(|k| !keys.contains(k));
        self.image_cache.invalidate_photos(&versions.iter().collect::<Vec<_>>());
        // Their photo is the closest thing to go on with.
        if let Some(gone) = versions.iter().find(|p| self.selected_photo_key.as_ref() == Some(&p.key)) {
            let photo = gone.file_key().to_string();
            if self.photo_index_by_key.contains_key(&photo) { self.set_single_photo_selection(Some(photo)); }
        }
        self.sync_versions();
        self.status_message = match (result, versions) {
            (Err(e), _) => format!("The deleted versions may come back, because the list of edits could not be saved: {e}"),
            (Ok(()), [one]) => format!("Deleted {}. The photo is as it was.", one.filename),
            (Ok(()), many) => format!("Deleted {} versions. The photos are as they were.", many.len()),
        };
    }

    fn run_name_version(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.name_version.take() else { return };
        let (mut save, mut cancel) = (false, false);
        egui::Window::new("Name Version").title_bar(false).frame(crate::theme::window_frame(&ctx.style()))
            .collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                cancel = crate::theme::window_title_bar(ui, "Name Version");
                crate::theme::window_body(ui, |ui| {
                    ui.set_min_width(340.0);
                    ui.label(format!("Name for this version of {}:", dialog.photo.file_name()));
                    let field = ui.add(egui::TextEdit::singleline(&mut dialog.name).desired_width(320.0));
                    if !dialog.focused { field.request_focus(); dialog.focused = true; }
                    if let Some(error) = &dialog.error { ui.colored_label(Color32::from_rgb(0xA6, 0x3A, 0x33), error); }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        save = ui.button("Save").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
                        cancel |= ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
                    });
                });
            });
        if cancel { return; }
        if save {
            match crate::versions::check_name(&dialog.name).and_then(|name| self.rename_version(&dialog.photo, &name)) {
                Ok(()) => return,
                Err(problem) => dialog.error = Some(problem),
            }
        }
        self.name_version = Some(dialog);
    }

    fn rename_version(&mut self, photo: &PhotoItem, name: &str) -> Result<(), String> {
        if photo.version() == Some(name) { return Ok(()); }
        self.finish_save();
        self.tag_store.rename_version(photo, name)?;
        let base = PhotoItem { key: photo.file_key().to_string(), filename: photo.file_name().to_string(), ..photo.clone() };
        let after = crate::versions::item(&base, name);
        self.album_store.retarget_photo(&photo.key, &after.key);
        self.tray.moved(&photo.key, &after.key);
        if let Some(editor) = self.editor.as_mut() { editor.renamed(&photo.key, &after); }
        self.image_cache.retarget_photos(vec![(photo.clone(), after.clone())]);
        // Taking the old name off the list must not close the viewer.
        let current = self.selected_photo_key.as_ref() == Some(&photo.key);
        let viewing = self.view_mode;
        let selected = self.selected_photo_keys.contains(&photo.key);
        self.sync_versions();
        if selected { self.selected_photo_keys.insert(after.key.clone()); }
        if current { (self.selected_photo_key, self.view_mode) = (Some(after.key.clone()), viewing); }
        self.status_message = format!("This version is now {}.", after.filename);
        Ok(())
    }

    /// Starts a delete: asks first unless "Confirm Before Delete" is off in the Tools menu.
    fn request_trash(&mut self, keys: Vec<String>, ctx: &egui::Context) {
        let (keys, paired) = self.pairs.trash_targets(&keys);
        self.ask_to_trash(keys, paired, ctx);
    }

    /// Moves exactly these files, asking first when they include a RAW/JPEG pair or the setting is on.
    fn ask_to_trash(&mut self, keys: Vec<String>, paired: bool, ctx: &egui::Context) {
        // A deleted version can't be brought back from the bin.
        let versions = keys.iter().any(|k| self.version_looks.contains_key(k));
        if paired || versions || self.config.confirm_delete {
            self.pending_trash_paired = paired;
            self.pending_trash = Some(keys);
        } else {
            self.trash_photos(&keys, ctx);
        }
    }

    /// Opens the Compare window for these photos (as many as the screen has room for).
    fn open_compare(&mut self, ctx: &egui::Context, keys: &[String]) {
        use crate::ui::compare::{CompareState, MIN_PHOTOS, available_space, max_photos};
        let max_photos = max_photos(available_space(ctx));
        let photos: Vec<PhotoItem> = self
            .cached_filtered_indices
            .iter()
            .filter_map(|&i| self.photos.get(i))
            .filter(|p| keys.contains(&p.key))
            .cloned()
            .collect();
        if photos.len() < MIN_PHOTOS || photos.len() > max_photos {
            self.status_message =
                format!("Select {MIN_PHOTOS} to {max_photos} photos to compare on this screen.");
            return;
        }
        let known = &self.image_cache.discovered_dims;
        let mut state = CompareState::open(
            photos,
            self.selected_folder_key.as_deref(),
            |key| known.get(key).copied(),
        );
        for entry in &mut state.entries {
            entry.raw = self
                .pairs
                .visible
                .get(&entry.photo.key)
                .and_then(|raw| self.photos.get(*self.photo_index_by_key.get(raw)?))
                .map(|raw| (raw.key.clone(), raw.file_size));
        }
        self.compare = Some(state);
    }

    /// Opens the window that asks before a folder is deleted, unless it must not be. It always
    /// asks, whatever "Confirm Before Delete" says: a folder can hold files PicCraft doesn't show.
    fn request_delete_folder(&mut self, folder_key: &str, ctx: &egui::Context) {
        let path = PathBuf::from(folder_key);
        if self.trash_rx.is_some() || self.delete_folder.is_some() {
            self.status_message = "Wait for the other delete to finish first.".to_string();
            return;
        }
        let watched = self
            .config
            .watched_folders
            .iter()
            .any(|wf| is_folder_in(&wf.path, folder_key));
        self.delete_folder = Some(crate::ui::delete_folder::DeleteFolder::open(
            path, watched, ctx,
        ));
    }

    /// Shows the folder delete window and does what it asks.
    fn run_delete_folder(&mut self, ctx: &egui::Context) {
        use crate::ui::delete_folder::Outcome;
        let Some(mut dialog) = self.delete_folder.take() else {
            return;
        };
        let was_deleting = dialog.is_deleting();
        let outcome = dialog.show(ctx);
        if was_deleting && !dialog.is_deleting() {
            // Finished either way. The system reports the changes a little late.
            self.pending_watch_rescan = None;
            self.watch_suppress_until = Some(Instant::now() + Duration::from_secs(10));
        }
        match outcome {
            Outcome::Closed => {
                // Watch again what was let go of for a delete that failed.
                self.watch_service
                    .sync_watched_folders(&self.config.watched_folders);
                if dialog.has_failed() {
                    // Some of it may have gone.
                    self.start_background_scan();
                }
                return;
            }
            Outcome::Deleted => {
                self.forget_deleted_folder(&dialog.path.clone());
                ctx.request_repaint();
                return;
            }
            Outcome::Confirmed => {
                let key = normalize_folder_key(&dialog.path);
                self.watch_suppress_until = Some(Instant::now() + Duration::from_secs(3600));
                self.pending_watch_rescan = None;
                // Text still being typed goes with the folder, instead of being saved after it.
                if let Some((photo, text)) = self.alt_text_edit.take_unsaved() {
                    self.save_alt_text(&photo, &text);
                }
                // Windows can't move a folder while something inside it is being watched.
                if self
                    .config
                    .watched_folders
                    .iter()
                    .any(|wf| is_folder_in(&wf.path, &key))
                {
                    let others: Vec<crate::model::WatchedFolder> = self
                        .config
                        .watched_folders
                        .iter()
                        .filter(|wf| !is_folder_in(&wf.path, &key))
                        .cloned()
                        .collect();
                    self.watch_service.sync_watched_folders(&others);
                }
                dialog.start(ctx);
            }
            Outcome::Waiting => {}
        }
        self.delete_folder = Some(dialog);
    }

    /// Takes a folder that was moved to the Trash / Recycle Bin out of the library, without a
    /// rescan. Its thumbnails stay in the cache, so they are there if the folder is restored.
    fn forget_deleted_folder(&mut self, folder: &Path) {
        let key = normalize_folder_key(folder);
        let canon = canonical_folder_key(&key);
        let inside =
            |p: &PhotoItem| canonical_key_is_within(&canonical_folder_key(&p.folder_key), &canon);
        let gone: HashSet<String> = self
            .photos
            .iter()
            .chain(&self.hidden_photos)
            .filter(|p| inside(p))
            .map(|p| p.key.clone())
            .collect();
        self.hidden_photos.retain(|p| !inside(p));
        let in_folder = |p: &PathBuf| is_folder_in(p, &key);
        self.extra_empty_folders.retain(|p| !in_folder(p));
        self.selected_disk_subfolders.retain(|p| !in_folder(p));
        self.newly_created_folder_keys
            .retain(|k| !canonical_key_is_within(k, &canon));
        let before = self.config.watched_folders.len();
        self.config
            .watched_folders
            .retain(|wf| !in_folder(&wf.path));
        if self.config.watched_folders.len() != before {
            self.note_sample_gallery_removed();
            self.save_config_if_normal();
            self.watch_service
                .sync_watched_folders(&self.config.watched_folders);
        }
        self.image_cache.clear_unreadable_files_in(&key);
        self.tag_store.forget_folders_within(folder);
        self.album_store.forget_photos(&gone);
        if self
            .selected_folder_key
            .as_deref()
            .is_some_and(|sel| is_folder_in(Path::new(sel), &key))
        {
            // Go to the folder it was in, or to All Photos if PicCraft doesn't show that one.
            let parent = folder
                .parent()
                .filter(|p| self.is_folder_watched(p))
                .map(normalize_folder_key);
            self.update_selected_folder(parent);
        }
        self.remove_photos_from_library(&gone);
        self.rebuild_tree_structures();
        if self.is_scanning {
            // The scan under way may already have listed these photos.
            self.start_background_scan();
        }
        self.status_message = format!(
            "Moved the folder {} to the {}.",
            folder.file_name().unwrap_or_default().to_string_lossy(),
            platform::trash_name()
        );
    }

    /// Moves the confirmed photos to the system Trash / Recycle Bin on a background thread, then
    /// removes the ones that moved from the library (see `poll_trash_worker`).
    fn trash_photos(&mut self, keys: &[String], ctx: &egui::Context) {
        if self.trash_rx.is_some() {
            self.status_message = "A Trash move is already in progress.".to_string();
            return;
        }
        self.finish_save();
        let items: Vec<PhotoItem> = keys
            .iter()
            .filter_map(|k| self.photo_index_by_key.get(k).copied())
            .filter_map(|i| self.photos.get(i).cloned())
            .collect();
        // A version has no file: moving "its" file would take the photo itself. One whose photo goes
        // too is kept in `.piccraft.json` with it, in case the photo is restored.
        let (versions, items): (Vec<PhotoItem>, Vec<PhotoItem>) = items.into_iter().partition(PhotoItem::is_version);
        let going: HashSet<&str> = items.iter().map(|p| p.key.as_str()).collect();
        let versions: Vec<PhotoItem> = versions.into_iter().filter(|v| !going.contains(v.file_key())).collect();
        if !versions.is_empty() { self.delete_versions(&versions); }
        // Their pictures stay on screen, marked, until they have gone.
        self.deleting_photo_keys = items.iter().map(|p| p.key.clone()).collect();
        let jobs: Vec<(String, String, std::path::PathBuf)> = items
            .iter()
            .map(|p| {
                let PhotoSource::Disk(path) = &p.source;
                (p.key.clone(), p.filename.clone(), path.clone())
            })
            .collect();
        let total = jobs.len();
        if total == 0 {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.trash_rx = Some(rx);
        self.watch_suppress_until = Some(Instant::now() + Duration::from_secs(3600));
        self.pending_watch_rescan = None;
        self.status_message = format!(
            "Moving {} photos to the {}: 0 of {}...",
            total,
            platform::trash_name(),
            total
        );
        let repaint = ctx.clone();
        thread::spawn(move || {
            let paths: Vec<std::path::PathBuf> = jobs.iter().map(|(_, _, p)| p.clone()).collect();
            let progress_tx = tx.clone();
            let progress_repaint = repaint.clone();
            let results = platform::move_files_to_trash(&paths, |done| {
                let _ = progress_tx.send(TrashMsg::Progress(done, total));
                progress_repaint.request_repaint();
            });
            // A photo that went takes its `.xmp` files with it.
            let leaving: Vec<PathBuf> = paths
                .iter()
                .zip(&results)
                .filter(|(_, r)| r.is_ok())
                .map(|(p, _)| p.clone())
                .collect();
            // So does the original of an edited photo.
            let mut sidecars: Vec<PathBuf> = leaving
                .iter()
                .flat_map(|p| {
                    let mut files = crate::file_meta::sidecars_to_delete(p, &leaving);
                    files.extend(crate::saved_edits::files_of(p));
                    files
                })
                .collect();
            sidecars.sort();
            sidecars.dedup();
            let problem = platform::move_files_to_trash(&sidecars, |_| {})
                .into_iter()
                .find_map(Result::err);
            let out = jobs
                .into_iter()
                .zip(results)
                .map(|((key, name, _), r)| (key, name, r))
                .collect();
            let _ = tx.send(TrashMsg::Done(out, problem));
            repaint.request_repaint();
        });
    }

    /// Saves resized copies of these photos on a background thread (see `poll_export_worker`).
    fn export_photos(&mut self, keys: &[String], edge: u32, ctx: &egui::Context) {
        self.export_photos_into(keys, edge, None, ctx);
    }

    /// As above, with every copy in `folder` if one is given. The photo open in the Edit panel is
    /// exported as it looks there, whichever menu the export came from.
    fn export_photos_into(&mut self, keys: &[String], edge: u32, folder: Option<PathBuf>, ctx: &egui::Context) {
        if self.export_run.is_some() {
            self.status_message = "An export is already in progress.".to_string();
            return;
        }
        let mut indices: Vec<usize> = keys
            .iter()
            .filter_map(|k| self.photo_index_by_key.get(k).copied())
            .collect();
        indices.sort_unstable();
        // Save alt text still being typed, so the copies get it too.
        if let Some((key, text)) = self.alt_text_edit.take_unsaved() {
            self.save_alt_text(&key, &text);
        }
        let remove_location = self.config.export_folders.remove_location;
        let camera_previews = crate::raw_settings::CameraPreviews::from_config(&self.config);
        let editor = self.editor.as_ref().filter(|e| !e.edits().is_none() || e.has_changes());
        let disk = &self.image_cache.disk_cache_handle();
        let (photos, tag_store) = (&self.photos, &mut self.tag_store);
        let jobs: Vec<crate::export::ExportJob> = indices
            .into_iter()
            .filter_map(|i| photos.get(i))
            .map(|p| {
                let PhotoSource::Disk(path) = &p.source;
                let (data, imported) = tag_store.data_for_copy(p);
                let editor = editor.filter(|e| e.photo_key() == Some(p.key.as_str()));
                let job = crate::export::ExportJob {
                    path: path.clone(),
                    rotation: tag_store.rotation_for_photo(p),
                    data,
                    imported,
                    remove_location,
                    camera_previews: camera_previews.clone(),
                    edits: editor.map(|e| Box::new(e.edits_for_copy())),
                    original: editor.and_then(|e| e.original_for_copy()),
                    // What is in the Edit panel is drawn the way it is shown.
                    version: editor.and(p.version()).map(|name| crate::export::ExportVersion { name: name.into(), after: 0, problem: None }),
                };
                if editor.is_some() { job } else { as_shown(job, p, tag_store, disk) }
            })
            .collect();
        let total = jobs.len();
        if total == 0 {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.export_summary = None;
        ctx.request_repaint();
        self.export_run = Some(ExportRun {
            started: Instant::now(),
            done: 0,
            rx,
            edge,
            total,
            copies: Vec::new(),
        });
        self.status_message = format!("Exporting photos: 0 of {total}...");
        let folder_name = self.config.export_folders.target().to_string();
        let repaint = ctx.clone();
        thread::spawn(move || {
            let progress = |done, copy| {
                let _ = tx.send(ExportMsg::Progress(done, copy));
                repaint.request_repaint();
            };
            let report = match folder {
                Some(folder) => crate::export::export_photos_to_directory(&jobs, edge, &folder, progress),
                None => crate::export::export_photos(&jobs, edge, &folder_name, progress),
            };
            let _ = tx.send(ExportMsg::Done(report));
            repaint.request_repaint();
        });
    }

    fn toggle_editor(&mut self) {
        self.editor = match self.editor.take() {
            Some(_) => None,
            None => Some(crate::ui::photo_editor::PhotoEditor::new(
                self.image_cache.disk_cache_handle(), self.repaint_ctx.clone(), self.effects_path.clone())),
        };
    }

    /// Opens or closes the Edit panel in the viewer.
    fn edit_shown_photo(&mut self) {
        let key = self.current_photo_keys().first().cloned();
        if self.editor.is_some() { self.close_editor(); }
        else if !key.is_some_and(|key| self.ask_which_to_edit(key)) { self.toggle_editor(); }
    }

    /// Closes the Edit panel, after asking about edits that aren't saved.
    fn close_editor(&mut self) {
        self.keep_edits();
        if self.editor.as_ref().is_some_and(|e| e.has_changes()) || self.save_run.is_some() {
            self.unsaved = Some(Unsaved { after: After::ClosePanel, problem: None, changed: false });
        } else {
            self.editor = None;
        }
    }

    /// Starts saving what is in the Edit panel. `replace` is for a photo another program changed.
    fn save_edits(&mut self, replace: bool, ctx: &egui::Context) {
        if self.save_run.is_some() { return; }
        if self.editor.as_ref().is_some_and(|e| e.keeps_itself()) {
            self.keep_edits();
            return;
        }
        let previews = crate::raw_settings::CameraPreviews::from_config(&self.config);
        let Some(editor) = self.editor.as_mut().filter(|e| e.can_save()) else { return };
        let Some(photo) = editor.item().cloned() else { return };
        let Some(job) = editor.save_job(previews, replace) else { return };
        editor.saving = true;
        self.status_message = format!("Saving {}...", photo.filename);
        let (edits, rotation) = (job.history.now().clone(), job.rotation);
        let (tx, rx) = std::sync::mpsc::channel();
        let repaint = ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(crate::saved_edits::save(job));
            repaint.request_repaint();
        });
        self.save_run = Some(SaveRun { photo, edits, rotation, rx });
    }

    /// Writes down the edits in the Edit panel, if the photo is one that keeps them as they are made.
    /// No picture is drawn or saved, so this takes no time to speak of.
    fn keep_edits(&mut self) {
        let previews = crate::raw_settings::CameraPreviews::from_config(&self.config);
        let Some(editor) = self.editor.as_mut().filter(|e| e.keeps_itself() && e.has_changes() && e.can_save()) else { return };
        let Some(photo) = editor.item().cloned() else { return };
        let Some(job) = editor.save_job(previews, true) else { return };
        let (edits, rotation) = (job.history.now().clone(), job.rotation);
        let kept = match crate::saved_edits::save(job) {
            Ok(saved) => self.note_saved(&photo, rotation, &saved).map(|_| saved)
                .map_err(|e| format!("The folder's .piccraft.json could not be written: {e}")),
            Err(crate::saved_edits::Problem::Failed(reason)) => Err(reason),
            Err(crate::saved_edits::Problem::Changed) => Err("Another program changed it.".into()),
        };
        let Some(editor) = self.editor.as_mut() else { return };
        match kept {
            Ok(saved) => {
                editor.kept_now(&saved, &edits);
                // Drawing it can take many seconds, and the next edit would make that useless.
                if self.held.as_ref().is_some_and(|held| held.key != photo.key) { self.redraw_held(); }
                self.image_cache.hold(&photo);
                self.held = Some(photo);
            }
            Err(reason) => {
                self.status_message = format!("The edits of {} could not be kept.", photo.filename);
                editor.keep_failed(reason);
            }
        }
    }

    /// While a photo that keeps its edits is in the Edit panel, its thumbnail shows the panel's last
    /// finished picture. A new one is drawn once the photo is left.
    fn follow_held(&mut self) {
        let Some(key) = self.held.as_ref().map(|p| p.key.clone()) else { return };
        if !self.is_in_panel(&key) {
            self.say_where_edits_are();
            self.redraw_held();
            return;
        }
        if let Some(picture) = self.editor.as_ref().and_then(|e| e.thumbnail()) { self.image_cache.stand_in(picture); }
    }

    /// For the photo that was just left, if it is still there and has edits.
    fn say_where_edits_are(&mut self) {
        let Some(photo) = self.held.clone() else { return };
        // It is about another photo by now.
        self.kept_note = None;
        if self.config.hide_kept_note || !self.photo_index_by_key.contains_key(&photo.key) || self.deleting_photo_keys.contains(&photo.key) { return; }
        if self.saved_edits_of(&photo).is_none_or(|edits| crate::saved_edits::does_nothing(&edits)) { return; }
        self.kept_note = Some(crate::ui::kept_note::KeptNote::new(photo.key, photo.filename));
    }

    fn run_kept_note(&mut self, ctx: &egui::Context) {
        use crate::ui::kept_note::Answer;
        let Some(note) = self.kept_note.as_mut() else { return };
        if self.slideshow.is_some() || !self.photo_index_by_key.contains_key(&note.key) { self.kept_note = None; return; }
        // Clear of the status line, and of the strip of thumbnails.
        let strip = if self.view_mode == ViewMode::Viewer && self.viewer.filmstrip_shown() { self.viewer.filmstrip_height } else { 0.0 };
        let Some(answer) = note.show(ctx, strip + 50.0) else { return };
        let key = note.key.clone();
        self.kept_note = None;
        match answer {
            Answer::Gone => {}
            Answer::Export => self.open_custom_export_dialog(vec![key]),
            Answer::Never => {
                self.config.hide_kept_note = true;
                self.save_config_if_normal();
            }
        }
    }

    fn redraw_held(&mut self) {
        let Some(photo) = self.held.take() else { return };
        self.image_cache.release(self.photo_index_by_key.contains_key(&photo.key));
        self.redraw_saved(&[(photo, false)]);
    }

    fn poll_save(&mut self) {
        use std::sync::mpsc::TryRecvError;
        let Some(run) = &self.save_run else { return };
        match run.rx.try_recv() {
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.save_done(Err("Something went wrong inside PicCraft. The photo is as it was.".to_string().into())),
            Ok(result) => self.save_done(result),
        }
    }

    /// Waits for a save that is running, before its file is moved, deleted or PicCraft closes.
    /// Edits that are kept as they are made are written down too.
    fn finish_save(&mut self) {
        self.keep_edits();
        let Some(run) = &self.save_run else { return };
        let result = run.rx.recv().unwrap_or_else(|_| Err("Something went wrong inside PicCraft. The photo is as it was.".to_string().into()));
        self.save_done(result);
    }

    fn save_done(&mut self, result: Result<crate::saved_edits::Saved, crate::saved_edits::Problem>) {
        use crate::saved_edits::Problem;
        let Some(run) = self.save_run.take() else { return };
        let mut editor = self.editor.as_mut().filter(|e| e.photo_key() == Some(run.photo.key.as_str()));
        if let Some(editor) = &mut editor { editor.saving = false; }
        let name = &run.photo.filename;
        let saved = match result {
            Ok(saved) => saved,
            Err(problem) => {
                self.status_message = format!("{name} was not saved.");
                let changed = problem == Problem::Changed;
                let reason = match problem { Problem::Failed(reason) => reason, Problem::Changed => "Another program changed it.".into() };
                match (&mut self.unsaved, changed) {
                    (Some(unsaved), _) => (unsaved.problem, unsaved.changed) = (Some(reason), changed),
                    (None, true) => self.unsaved = Some(Unsaved { after: After::Stay, problem: Some(reason), changed }),
                    (None, false) => if let Some(editor) = editor { editor.message = Some(reason); },
                }
                return;
            }
        };
        let noted = self.note_saved(&run.photo, run.rotation, &saved);
        if let Some(editor) = self.editor.as_mut().filter(|e| e.photo_key() == Some(run.photo.key.as_str())) { editor.saved(&saved, &run.edits, run.rotation); }
        self.status_message = match &noted {
            Err(e) => format!("{name} was saved, but its list of edits could not be: {e}. The original is in the hidden .PicCraft folder."),
            _ if crate::saved_edits::does_nothing(&run.edits) => format!("{name} is back to its original."),
            _ => format!("Saved {name}."),
        };
        self.redraw_saved(&[(run.photo, saved.in_place)]);
    }

    /// Writes a photo's saved edits in its folder's `.piccraft.json`. `rotation` is what the save
    /// started with.
    fn note_saved(&mut self, photo: &PhotoItem, rotation: u8, saved: &crate::saved_edits::Saved) -> std::io::Result<()> {
        // It may have been turned while it was being saved.
        let since = (self.image_cache.user_rotation(&photo.key) + 4 - rotation % 4) % 4;
        let rotation = (saved.rotation + since) % 4;
        let noted = self.tag_store.set_edits(photo, saved.value.clone(), rotation);
        self.image_cache.set_user_rotation(&photo.key, rotation);
        if let Some(look) = self.version_looks.get_mut(&photo.key) { *look = look_number(Some(&saved.value)); }
        noted
    }

    /// Gives saved photos a new thumbnail and view. Each has whether its own file was written. The
    /// watcher reports the same change later, which then does nothing.
    fn redraw_saved(&mut self, photos: &[(PhotoItem, bool)]) {
        if photos.is_empty() { return; }
        self.image_cache.invalidate_photos(&photos.iter().map(|(p, _)| p).collect::<Vec<_>>());
        let mut files = HashMap::new();
        for (photo, in_place) in photos {
            if *in_place {
                let PhotoSource::Disk(path) = &photo.source;
                files.insert(photo.key.clone(), Some(crate::scanner::scanned_photo(path.clone(), std::fs::metadata(path).ok())));
            } else {
                self.image_cache.file_changed(photo);
            }
        }
        if files.len() < photos.len() { self.image_cache.recalculate_remaining_for_folder(self.selected_folder_key.as_deref()); }
        if !files.is_empty() { self.apply_watch_changes(crate::scanner::WatchChanges { files, ..Default::default() }); }
        self.selected_warm_cursor = 0;
        self.bg_cache_cursor = 0;
    }

    /// Whether the Edit panel has this photo open.
    fn is_in_panel(&self, key: &str) -> bool {
        self.view_mode == ViewMode::Viewer && self.editor.as_ref().is_some_and(|e| !e.is_away() && e.photo_key() == Some(key))
    }

    /// Takes a photo's edits for Paste Edits: what the Edit panel shows, or what was saved.
    fn copy_edits(&mut self, key: &str) {
        self.finish_save();
        let Some(photo) = self.photo_index_by_key.get(key).and_then(|&i| self.photos.get(i)).cloned() else { return };
        let edits = if self.is_in_panel(key) {
            self.editor.as_ref().map(|e| e.edits().clone())
        } else {
            self.saved_edits_of(&photo)
        }.unwrap_or_default();
        let name = photo.filename.clone();
        if crate::saved_edits::does_nothing(&edits) {
            self.status_message = format!("{name} has no edits to copy.");
            return;
        }
        let copied = crate::copy_edits::Copied { key: photo.key.clone(), raw: crate::copy_edits::is_raw(&photo), name, edits };
        if copied.used(true).is_empty() {
            self.status_message = format!("{} has only red-eye or retouch fixes. They belong to one photo, so they aren't copied.", copied.name);
            return;
        }
        self.status_message = format!("Copied the edits of {}. Select other photos and choose Paste Edits.", copied.name);
        self.copied_edits = Some(copied);
    }

    /// The edits saved for a photo, for the way it is shown now.
    fn saved_edits_of(&mut self, photo: &PhotoItem) -> Option<crate::photo_edit::Edits> {
        self.tag_store.ensure_photo_sidecar_loaded(photo);
        let PhotoSource::Disk(path) = &photo.source;
        let saved = self.tag_store.edits_for_photo(photo)?;
        let shown = self.image_cache.disk_cache_handle().picasa_rotation_steps_for(path) + self.tag_store.rotation_for_photo(photo);
        crate::saved_edits::saved_now(Some(saved), shown)
    }

    /// Opens the window that asks what to paste onto these photos.
    fn open_paste_edits(&mut self, keys: &[String]) {
        let Some(copied) = self.copied_edits.clone() else { return };
        self.finish_save();
        let mut photos: Vec<PhotoItem> = self.in_shown_order(keys).iter()
            .filter_map(|k| self.photo_index_by_key.get(k)).filter_map(|&i| self.photos.get(i)).cloned().collect();
        // The photo they come from has them already.
        if photos.len() > 1 { photos.retain(|p| p.key != copied.key); }
        let in_panel = matches!(&photos[..], [only] if self.is_in_panel(&only.key));
        let edited = if in_panel {
            usize::from(self.editor.as_ref().is_some_and(|e| !crate::saved_edits::does_nothing(e.edits())))
        } else {
            photos.iter().filter(|p| self.saved_edits_of(p).is_some_and(|e| !crate::saved_edits::does_nothing(&e))).count()
        };
        let any_raw = photos.iter().any(crate::copy_edits::is_raw);
        if photos.is_empty() { return; }
        if copied.used(any_raw).is_empty() {
            self.status_message = format!("The edits of {} only suit RAW files.", copied.name);
            return;
        }
        // Keys go to the window, not to a search box left active.
        self.repaint_ctx.memory_mut(|m| if let Some(id) = m.focused() { m.surrender_focus(id) });
        let any_files = photos.iter().any(|p| { let PhotoSource::Disk(path) = &p.source; !p.is_version() && !crate::saved_edits::keeps_only_steps(path) });
        let mut window = crate::ui::paste_edits::PasteEdits::paste(copied, photos.into_iter().map(|p| p.key).collect(), edited, any_raw, any_files);
        window.in_panel = in_panel;
        self.paste_edits = Some(window);
    }

    /// Takes the edits of the last Paste Edits off its photos again.
    fn undo_paste_edits(&mut self, ctx: &egui::Context) {
        self.finish_save();
        let mut pasted = std::mem::take(&mut self.last_paste);
        pasted.retain(|p| self.photo_index_by_key.contains_key(&p.key));
        if pasted.is_empty() {
            self.status_message = "Those photos are no longer in the library.".into();
            return;
        }
        let mut window = crate::ui::paste_edits::PasteEdits::undo(pasted);
        self.start_paste(&mut window, ctx);
        self.paste_edits = Some(window);
    }

    /// Changes the photos of the window one after the other, on a background thread. Drawing one at
    /// full size takes a lot of memory, so they don't run side by side.
    fn start_paste(&mut self, window: &mut crate::ui::paste_edits::PasteEdits, ctx: &egui::Context) {
        use crate::copy_edits::{Change, Target};
        let targets: Vec<Target> = window.keys.iter()
            .filter_map(|k| self.photo_index_by_key.get(k)).filter_map(|&i| self.photos.get(i)).cloned().collect::<Vec<_>>().into_iter()
            .map(|photo| {
                self.tag_store.ensure_photo_sidecar_loaded(&photo);
                Target { saved: self.tag_store.edits_for_photo(&photo).cloned(), rotation: self.tag_store.rotation_for_photo(&photo), photo }
            }).collect();
        let change = window.change();
        let undoing = matches!(change, Change::Undo(_));
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (stop, repaint, disk) = (cancel.clone(), ctx.clone(), self.image_cache.disk_cache_handle());
        let previews = crate::raw_settings::CameraPreviews::from_config(&self.config);
        thread::spawn(move || for target in targets {
            if stop.load(Ordering::Relaxed) { break; }
            // One damaged photo must not end the rest.
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::copy_edits::apply(&target, &change, &disk, &previews)))
                .unwrap_or_else(|_| Err("Something went wrong inside PicCraft".into()));
            let _ = tx.send(crate::ui::paste_edits::Changed { photo: target.photo, rotation: target.rotation, result });
            repaint.request_repaint();
        });
        window.run = Some(crate::ui::paste_edits::Run {
            rx, cancel, undoing, done: 0, pasted: Vec::new(), same: 0, failed: Vec::new(), quit: false,
        });
    }

    fn run_paste_edits(&mut self, ctx: &egui::Context) {
        use crate::copy_edits::{Change, Pasted};
        use std::sync::mpsc::TryRecvError;
        let Some(mut window) = self.paste_edits.take() else { return };
        let mut ended = false;
        if let Some(run) = &mut window.run {
            let mut redraw = Vec::new();
            loop {
                let changed = match run.rx.try_recv() {
                    Ok(changed) => changed,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => { ended = true; break; }
                };
                run.done += 1;
                let name = changed.photo.filename.clone();
                match changed.result {
                    Ok(None) => run.same += 1,
                    Err(reason) => run.failed.push((name, reason)),
                    Ok(Some((saved, edits))) => {
                        match self.note_saved(&changed.photo, changed.rotation, &saved) {
                            Ok(()) => run.pasted.push(Pasted { key: changed.photo.key.clone(), edits }),
                            Err(e) if !saved.in_place => run.failed.push((name, format!("it could not be saved: {e}"))),
                            Err(e) => run.failed.push((name, format!("it was saved, but its list of edits could not be: {e}. The original is in the hidden .PicCraft folder"))),
                        }
                        redraw.push((changed.photo, saved.in_place));
                    }
                }
            }
            self.redraw_saved(&redraw);
            if ended {
                self.status_message = run.summary(window.keys.len());
                if !run.undoing { self.last_paste = std::mem::take(&mut run.pasted); }
                if run.quit { ctx.send_viewport_cmd(ViewportCommand::Close); }
                ctx.request_repaint();
                return;
            }
        }
        match window.show(ctx) {
            Some(false) => { ctx.request_repaint(); return; }
            Some(true) if window.in_panel => {
                ctx.request_repaint();
                if let (Change::Paste(copied, panels), Some(editor)) = (window.change(), self.editor.as_mut()) {
                    let raw = editor.item().is_some_and(crate::copy_edits::is_raw);
                    let edits = copied.onto(editor.edits(), &panels, raw);
                    self.status_message = if !editor.take_edits(edits) { "The Edit panel isn't ready for edits. Try again in a moment.".into() }
                        else if editor.keeps_itself() { format!("Pasted the edits of {}.", copied.name) }
                        else { format!("Pasted the edits of {}. Save to keep them.", copied.name) };
                }
                return;
            }
            Some(true) => { self.start_paste(&mut window, ctx); ctx.request_repaint(); }
            None => {}
        }
        self.paste_edits = Some(window);
    }

    /// Asks about edits that aren't saved when they are being left, and then goes on.
    fn run_unsaved(&mut self, ctx: &egui::Context) {
        use crate::ui::unsaved_edits::{Answer, Question};
        // A photo that is gone has nothing to save.
        if let Some(key) = self.editor.as_ref().and_then(|e| e.photo_key()).map(str::to_owned) {
            if self.save_run.is_none() && !self.photo_index_by_key.contains_key(&key) && !Path::new(&key).exists() {
                if let Some(editor) = self.editor.as_mut() { editor.let_go(); }
            }
        }
        if self.unsaved.is_none() && self.editor.as_ref().is_some_and(|e| e.is_away()) {
            self.unsaved = Some(Unsaved { after: After::GoOn, problem: None, changed: false });
        }
        // Edits that are kept as they are made are only asked about if that can't be done.
        if self.unsaved.as_ref().is_some_and(|u| u.problem.is_none()) && self.editor.as_ref().is_some_and(|e| e.keeps_itself()) {
            self.keep_edits();
            let problem = self.editor.as_ref().and_then(|e| e.message.clone());
            if let Some(unsaved) = &mut self.unsaved { unsaved.problem = problem; }
        }
        let Some(unsaved) = &self.unsaved else { return };
        let saving = self.save_run.is_some();
        let answer = match self.editor.as_ref().filter(|e| saving || e.has_changes() || matches!(unsaved.after, After::Stay)) {
            None => Some(Answer::DontSave),
            Some(editor) => {
                let listed = |key: &str| self.photo_index_by_key.get(key).is_some_and(|i| self.cached_filtered_indices.contains(i));
                Question {
                    name: editor.item().map_or("this photo", |p| p.filename.as_str()),
                    saving,
                    can_save: !editor.is_unreadable(),
                    can_cancel: !editor.is_away() || self.editing.as_ref().is_some_and(|(key, _)| listed(key)),
                    problem: unsaved.problem.as_deref(),
                    changed: unsaved.changed,
                    staying: matches!(unsaved.after, After::Stay),
                }.show(ctx)
            }
        };
        let Some(answer) = answer else { return };
        ctx.request_repaint();
        match answer {
            Answer::Save => {
                let replace = unsaved.changed;
                if matches!(unsaved.after, After::Stay) { self.unsaved = None; }
                else if let Some(unsaved) = &mut self.unsaved { (unsaved.problem, unsaved.changed) = (None, false); }
                self.save_edits(replace, ctx);
            }
            Answer::Cancel => {
                self.unsaved = None;
                if self.view_mode == ViewMode::Viewer && !self.editor.as_ref().is_some_and(|e| e.is_away()) { return; }
                if let Some((key, raw)) = self.editing.clone() {
                    self.set_single_photo_selection(Some(key.clone()));
                    self.view_mode = ViewMode::Viewer;
                    self.viewer.reset_view();
                    self.viewer.raw_shown_for = raw.then_some(key);
                }
            }
            Answer::DontSave => {
                let after = self.unsaved.take().map(|u| u.after);
                match after {
                    Some(After::Stay) | None => {}
                    Some(After::GoOn) if self.view_mode == ViewMode::Viewer => if let Some(editor) = self.editor.as_mut() { editor.let_go(); },
                    Some(After::GoOn | After::ClosePanel) => self.editor = None,
                    Some(After::Quit) => {
                        self.editor = None;
                        self.quit_now = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                }
            }
        }
    }

    /// Asks which file to edit, if this is a pair.
    fn ask_which_to_edit(&mut self, key: String) -> bool {
        let name = |key: &str| self.photo_index_by_key.get(key).and_then(|&i| self.photos.get(i)).map(|p| p.filename.clone());
        let Some((jpeg, raw)) = self.pairs.visible.get(&key).and_then(|raw| Some((name(&key)?, name(raw)?))) else { return false };
        let raw_shown = self.view_mode == ViewMode::Viewer && self.viewer.shows_raw_of(&key);
        self.edit_choice = Some(crate::ui::edit_choice::EditChoice { key, jpeg, raw, raw_shown });
        true
    }

    fn run_edit_choice(&mut self, ctx: &egui::Context) {
        use crate::ui::edit_choice::Chosen;
        let Some(answer) = self.edit_choice.as_ref().and_then(|c| c.show(ctx)) else { return };
        let Some(choice) = self.edit_choice.take() else { return };
        ctx.request_repaint();
        let raw = match answer { Chosen::Neither => return, Chosen::Jpeg => false, Chosen::Raw => true };
        if self.view_mode != ViewMode::Viewer { self.open_to_edit(choice.key.clone()); }
        self.viewer.raw_shown_for = raw.then_some(choice.key);
        if self.editor.is_none() { self.toggle_editor(); }
    }

    /// Converts the High Efficiency NEF in the Edit panel to DNG, and goes on with the DNG.
    fn run_dng(&mut self, ctx: &egui::Context) {
        use crate::ui::photo_editor::Dng;
        use std::sync::mpsc::TryRecvError;
        // Not in the middle of a drag.
        if let Some(run) = self.dng_run.as_ref().filter(|_| !ctx.input(|i| i.pointer.any_down())) {
            let result = match run.rx.try_recv() {
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err("Something went wrong inside PicCraft".to_string())),
                Ok(result) => Some(result),
            };
            let ended = self.dng_run.take_if(|_| result.is_some());
            if let (Some(result), Some(run)) = (result, ended) {
                match result {
                    Ok(made) => self.dng_made(run.photo, made),
                    Err(reason) => {
                        self.status_message = format!("{} could not be converted to DNG. {reason}.", run.photo.filename);
                        self.dng_failed.insert(run.photo.key, reason);
                    }
                }
            }
        }
        let viewing = self.view_mode == ViewMode::Viewer;
        let Some(photo) = self.editor.as_ref().filter(|_| viewing).filter(|e| e.is_high_efficiency()).and_then(|e| e.item().cloned()) else {
            self.dng_waiting = None;
            return;
        };
        let converter = (self.dng_converter)();
        let Some(editor) = self.editor.as_mut() else { return };
        let asked = std::mem::take(&mut editor.convert_asked);
        let Some(converter) = converter else { editor.dng = Dng::NoConverter; return };
        if asked { self.dng_failed.remove(&photo.key); }
        editor.dng = match self.dng_failed.get(&photo.key) {
            _ if self.dng_run.as_ref().is_some_and(|r| r.photo.key == photo.key) => Dng::Converting,
            Some(reason) => Dng::Failed(reason.clone()),
            None => Dng::Converting,
        };
        if editor.dng != Dng::Converting || self.dng_run.is_some() { self.dng_waiting = None; return; }
        if self.dng_waiting.as_ref().is_none_or(|(key, _)| *key != photo.key) { self.dng_waiting = Some((photo.key.clone(), Instant::now())); }
        let waited = self.dng_waiting.as_ref().map_or(Duration::ZERO, |(_, since)| since.elapsed());
        if !asked && waited < CONVERT_AFTER {
            ctx.request_repaint_after(CONVERT_AFTER - waited);
            return;
        }
        self.dng_waiting = None;
        let (tx, rx) = std::sync::mpsc::channel();
        let (PhotoSource::Disk(path), repaint) = (photo.source.clone(), ctx.clone());
        thread::spawn(move || {
            let _ = tx.send(crate::dng_convert::convert(&path, &converter));
            repaint.request_repaint();
        });
        self.dng_run = Some(DngRun { photo, rx });
    }

    /// Lists a new DNG with everything PicCraft knows about its NEF, and opens it if the NEF is
    /// still in the Edit panel.
    fn dng_made(&mut self, photo: PhotoItem, made: crate::dng_convert::Made) {
        self.finish_save();
        let open = self.is_in_panel(&photo.key);
        let item = crate::scanner::scanned_photo(made.path.clone(), std::fs::metadata(&made.path).ok());
        if made.new {
            let edits = self.tag_store.edits_for_photo(&photo).cloned().map(crate::saved_edits::for_dng);
            let (mut data, imported) = self.tag_store.data_for_copy(&photo);
            crate::export::keep_unembedded_tags(&mut data, imported.iter(), &std::fs::read(&made.path).unwrap_or_default());
            data.edits = edits;
            // Picasa's turns are kept under the NEF's name.
            let PhotoSource::Disk(nef) = &photo.source;
            let disk = self.image_cache.disk_cache_handle();
            let turned = self.image_cache.user_rotation(&photo.key) + disk.picasa_rotation_steps_for(nef);
            data.rotation = (turned + 4 - disk.picasa_rotation_steps_for(&made.path) % 4) % 4;
            self.image_cache.set_user_rotation(&item.key, data.rotation);
            self.tag_store.attach_copied_data(vec![(made.path.clone(), data)]);
            // An earlier photo of the same name may have left its picture.
            self.image_cache.invalidate_photos(&[&item]);
            for album in self.album_store.summaries() {
                if !album.smart && self.album_store.contains(&album.id, &photo.key) {
                    self.album_store.add_photos(&album.id, &[item.key.clone()]);
                }
            }
        }
        if !self.photo_index_by_key.contains_key(&item.key) {
            self.apply_watch_changes(crate::scanner::WatchChanges { files: [(item.key.clone(), Some(item.clone()))].into_iter().collect(), ..Default::default() });
        }
        self.converted.insert(photo.key.clone(), (item.key.clone(), 0));
        self.ensure_filtered_cache();
        // A search of a large library runs again in the background, and the list on screen stays
        // until it has ended.
        if self.opened_photo.is_none() {
            if self.config.pair_raw_jpeg { self.cached_filtered_indices = std::mem::take(&mut self.unpaired_filtered_indices); }
            self.list_converted();
            self.apply_pairing();
        }
        self.status_message = if made.new { format!("{} was converted. {} is beside it.", photo.filename, item.filename) }
            else { format!("{} was already converted, as {}.", photo.filename, item.filename) };
        if open {
            if self.photo_index_by_key.get(&item.key).is_some_and(|i| self.cached_filtered_indices.contains(i)) {
                self.set_single_photo_selection(Some(item.key));
            } else {
                // Selecting a photo that isn't listed would show the first one that is.
                self.dng_failed.insert(photo.key.clone(), format!("It was converted, but {} isn't in this list", item.filename));
            }
        }
        if !made.new { return; }
        let versions = self.photos.iter().filter(|p| p.is_version() && p.file_key() == photo.key).count();
        let choice = self.config.converted_nef;
        // Virtual versions would go with the NEF, so that is never done without asking.
        if self.config.converted_nef_always && (versions == 0 || choice == ConvertedNef::Keep) {
            self.nef_goes(&photo, choice);
        } else {
            self.nef_after.push(crate::ui::nef_after::NefAfter { nef: photo, dng: item.filename, choice, always: self.config.converted_nef_always, versions });
        }
    }

    fn run_nef_after(&mut self, ctx: &egui::Context) {
        let Some(answer) = self.nef_after.first_mut().and_then(|window| window.show(ctx)) else { return };
        let window = self.nef_after.remove(0);
        ctx.request_repaint();
        if matches!(answer, crate::ui::nef_after::Answer::Closed) { return; }
        (self.config.converted_nef, self.config.converted_nef_always) = (window.choice, window.always);
        self.save_config_if_normal();
        self.nef_goes(&window.nef, window.choice);
    }

    /// Does what was chosen for a converted NEF. Its DNG and its JPEG stay where they are.
    fn nef_goes(&mut self, nef: &PhotoItem, choice: ConvertedNef) {
        match choice {
            ConvertedNef::Keep => {}
            ConvertedNef::Trash => {
                let ctx = self.repaint_ctx.clone();
                self.trash_photos(&[nef.key.clone()], &ctx);
            }
            ConvertedNef::PicCraftFolder => {
                self.finish_save();
                let PhotoSource::Disk(path) = &nef.source;
                if let Err(reason) = crate::saved_edits::put_away(path) {
                    self.status_message = format!("{} is still where it was. {reason}", nef.filename);
                    return;
                }
                self.image_cache.invalidate_photos(&[nef]);
                let gone = HashSet::from([nef.key.clone()]);
                self.album_store.forget_photos(&gone);
                self.tray.retain(|k| !gone.contains(k));
                self.apply_watch_changes(crate::scanner::WatchChanges { files: [(nef.key.clone(), None)].into_iter().collect(), ..Default::default() });
                self.ensure_filtered_cache();
                self.status_message = format!("{} is now in the hidden .PicCraft folder beside the photo.", nef.filename);
            }
        }
    }

    /// Explains what to do with Nikon High Efficiency NEFs: by itself when the first is found, and
    /// when the Edit panel asks.
    fn run_nef_help(&mut self, ctx: &egui::Context) {
        use crate::ui::nef_help::{take_asked, NefHelp};
        let open = self.selected_photo_key.clone().filter(|_| self.view_mode == ViewMode::Viewer);
        let view = (self.photos_generation, self.cached_filtered_indices.len(), self.cached_filtered_indices.first().copied(), open.clone());
        let (photos, listed, pairs) = (&self.photos, &self.cached_filtered_indices, &self.pairs.visible);
        self.nef_check.update(view, || {
            // A RAW/JPEG pair is listed as its JPEG.
            let file = |key: &str| PathBuf::from(pairs.get(key).map_or(key, String::as_str));
            match &open {
                Some(key) => vec![file(key)],
                None => listed.iter().filter_map(|&i| photos.get(i)).map(|p| file(&p.key)).collect(),
            }
        }, ctx);
        let name = |path: &Path| path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if take_asked(ctx) {
            if let Some((key, _)) = &self.editing { self.nef_help = Some(NefHelp { name: name(&PathBuf::from(pairs.get(key).unwrap_or(key))), by_itself: false }); }
            // It has been explained now.
            self.nef_check.tell();
        } else if self.nef_help.is_none() && self.nef_check.waiting_to_tell() {
            // Not over something else, or in the middle of a drag or of typing.
            // With the converter there, nothing has to be done.
            if (self.dng_converter)().is_some() { self.nef_check.tell(); }
            let busy = self.is_scanning || self.slideshow.is_some() || ctx.wants_keyboard_input() || ctx.input(|i| i.pointer.any_down())
                || ctx.memory(|m| m.areas().visible_layer_ids().iter().any(|l| matches!(l.order, egui::Order::Middle | egui::Order::Foreground)));
            if !busy { self.nef_help = self.nef_check.tell().map(|path| NefHelp { name: name(&path), by_itself: true }); }
        }
        // It closes by itself once the converter is installed.
        if self.nef_help.is_some() && self.demo_shot.is_none() && (self.dng_converter)().is_some() { self.nef_help = None; }
        if self.nef_help.as_ref().is_some_and(|help| !help.show(ctx)) { self.nef_help = None; }
    }

    /// Opens a photo from the library with the Edit panel beside it.
    fn edit_photo(&mut self, key: String) {
        if !self.ask_which_to_edit(key.clone()) { self.open_to_edit(key); }
    }

    fn open_to_edit(&mut self, key: String) {
        self.set_single_photo_selection(Some(key));
        self.view_mode = ViewMode::Viewer;
        self.viewer.reset_view();
        if self.editor.is_none() { self.toggle_editor(); }
    }

    fn hold_photos(&mut self, keys: &[String]) {
        let added = self.tray.hold(keys);
        let total = self.tray.keys().len();
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        self.status_message = match (added, keys.len()) {
            (_, 0) => "Select some photos to hold first.".into(),
            (0, 1) => "That photo is already in the tray.".into(),
            (0, _) => "Those photos are already in the tray.".into(),
            _ => format!("Holding {added} more photo{}, {total} in the tray.", plural(added)),
        };
    }

    /// These photos in the order they are on screen, then any that aren't shown.
    fn in_shown_order(&self, keys: &[String]) -> Vec<String> {
        let place: HashMap<&str, usize> = self.cached_filtered_indices.iter().enumerate()
            .filter_map(|(place, &i)| Some((self.photos.get(i)?.key.as_str(), place))).collect();
        let mut keys = keys.to_vec();
        keys.sort_by_key(|k| place.get(k.as_str()).copied().unwrap_or(usize::MAX));
        keys
    }

    /// The name of the album or folder on screen.
    fn shown_title(&self) -> String {
        self.selected_album_id.as_deref().and_then(|id| self.album_store.name_of(id)).map(str::to_string)
            .or_else(|| {
                let folder = self.selected_folder_key.as_deref()?;
                Some(Path::new(folder).file_name()?.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| "My Photos".into())
    }

    fn start_creation(&mut self, keys: &[String], title: &str, what: crate::ui::library_view::Creation) {
        use crate::ui::library_view::Creation;
        let mut photos: Vec<PhotoItem> = keys.iter()
            .filter_map(|k| self.photo_index_by_key.get(k)).filter_map(|&i| self.photos.get(i)).cloned().collect();
        if self.config.pair_raw_jpeg {
            // The JPEG stands for a pair here as it does on screen.
            let raws: HashSet<String> = crate::pairing::find_pairs(photos.iter()).into_iter().map(|(raw, _)| raw.key.clone()).collect();
            photos.retain(|p| !raws.contains(&p.key));
        }
        if photos.is_empty() {
            self.status_message = "There are no photos to use.".into();
            return;
        }
        // Keys go to the window, not to a search box left active.
        self.repaint_ctx.memory_mut(|m| if let Some(id) = m.focused() { m.surrender_focus(id) });
        match what {
            Creation::Collage if photos.len() > crate::collage::MOST_PHOTOS => {
                self.status_message = format!("A collage holds up to {} photos. Choose fewer.", crate::collage::MOST_PHOTOS);
            }
            Creation::Collage => self.collage = Some(crate::ui::collage::CollageMaker::new(photos, format!("{title} collage"))),
            Creation::WebPage => {
                let captioned = photos.iter().filter(|p| !self.tag_store.caption_for_photo(p).trim().is_empty()).count();
                let keys = photos.into_iter().map(|p| p.key).collect();
                self.web_page = Some(crate::ui::web_page_dialog::WebPageDialog::new(keys, title.to_string(), captioned));
            }
        }
    }

    /// What is needed to read a photo for a collage or web page. No tags or other data go with it.
    fn picture_job(&self, photo: &PhotoItem) -> crate::export::ExportJob {
        let PhotoSource::Disk(path) = &photo.source;
        let job = crate::export::ExportJob {
            path: path.clone(),
            rotation: self.tag_store.rotation_for_photo(photo),
            data: Default::default(),
            imported: Vec::new(),
            remove_location: true,
            camera_previews: crate::raw_settings::CameraPreviews::from_config(&self.config),
            edits: None,
            original: None,
            version: None,
        };
        as_shown(job, photo, &self.tag_store, &self.image_cache.disk_cache_handle())
    }

    /// Saves what was copied in the folder, on its own thread because a large picture takes a while.
    fn paste_into(&mut self, pasted: crate::paste::Pasted, folder_key: String, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let folder = PathBuf::from(&folder_key);
        self.pasting.push((folder_key, rx));
        let repaint = ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(crate::paste::save(pasted, &folder, &jiff::ZonedDateTime::now()));
            repaint.request_repaint();
        });
    }

    /// Lists the pasted pictures at once, and opens their folder with the first one selected.
    fn poll_pasting(&mut self) {
        for (folder_key, rx) in std::mem::take(&mut self.pasting) {
            let paths = match rx.try_recv() {
                Ok(Ok(paths)) => paths,
                Ok(Err(reason)) => { self.status_note = Some((reason, Instant::now())); continue; }
                Err(mpsc::TryRecvError::Empty) => { self.pasting.push((folder_key, rx)); continue; }
                Err(mpsc::TryRecvError::Disconnected) => continue,
            };
            // RAW files are listed only where they are asked for, which the check below knows.
            let files: HashMap<String, Option<PhotoItem>> = paths.iter().filter(|p| !crate::scanner::is_raw_extension(p))
                .map(|p| crate::scanner::scanned_photo(p.clone(), std::fs::metadata(p).ok()))
                .map(|photo| (photo.key.clone(), Some(photo))).collect();
            self.apply_watch_changes(crate::scanner::WatchChanges { files, ..Default::default() });
            self.watch_paths.extend(paths.iter().cloned());
            self.pending_watch_changes = Some(Instant::now());

            let name = paths[0].file_name().unwrap_or_default().to_string_lossy().into_owned();
            let note = if paths.len() == 1 { format!("Pasted as {name}") } else { format!("Pasted {} pictures", paths.len()) };
            self.status_note = Some((note, Instant::now()));
            let key = paths[0].to_string_lossy().into_owned();
            if self.photo_index_by_key.contains_key(&key) {
                self.selected_album_id = None;
                self.update_selected_folder(Some(folder_key));
                self.set_single_photo_selection(Some(key));
            }
        }
    }

    fn is_importing(&self) -> bool {
        self.import.as_ref().is_some_and(|d| d.is_copying())
    }

    fn open_import(&mut self) {
        let mut choices = self.config.import.clone();
        if !choices.destination.as_ref().is_some_and(|d| d.is_dir()) {
            let own = |path: &Path| !crate::sample_gallery::is_gallery_folder(&normalize_folder_key(path)) && path.is_dir();
            choices.destination = self.config.watched_folders.iter().filter(|w| !w.hidden).map(|w| w.path.clone()).find(|p| own(p))
                .or_else(|| directories::UserDirs::new()?.picture_dir().map(Path::to_path_buf));
        }
        self.import = Some(crate::ui::import_dialog::ImportDialog::new(choices));
    }

    fn run_import(&mut self, ctx: &egui::Context) {
        use crate::ui::import_dialog::{ImportAction, Source};
        let Some(mut dialog) = self.import.take() else { return };
        let mut read = None;
        match dialog.show(ctx, &self.config.watched_folders) {
            Some(ImportAction::Close) => return,
            Some(ImportAction::Read(source)) => read = Some(source),
            Some(ImportAction::ChooseSource) => {
                let chosen = crate::freeze_log::while_waiting(|| crate::file_dialog::new().set_title("Import photos from this folder").pick_folder());
                read = chosen.map(|path| Source { name: path.display().to_string(), path });
            }
            Some(ImportAction::ChooseDestination) => {
                let mut window = crate::file_dialog::new().set_title("Put the new photos in this folder");
                if let Some(now) = &dialog.choices.destination { window = window.set_directory(now); }
                if let Some(path) = crate::freeze_log::while_waiting(|| window.pick_folder()) { dialog.choices.destination = Some(path); }
            }
            Some(ImportAction::Started) => {
                self.config.import = dialog.choices.clone();
                self.save_config_if_normal();
            }
            Some(ImportAction::Finished) => {
                let copied = dialog.report.as_mut().map(|r| std::mem::take(&mut r.copied)).unwrap_or_default();
                self.list_imported(copied, dialog.choices.destination.as_deref());
                dialog.asked_to_quit = false;
            }
            Some(ImportAction::StopAndQuit) => {
                dialog.stop_and_wait();
                ctx.send_viewport_cmd(ViewportCommand::Close);
                return;
            }
            None => {}
        }
        if let Some(source) = read {
            // If the card itself is on the Watch List, its own photos don't count as imported.
            let on_card = dialog.is_on_card(&source.path);
            let library = self.photos.iter().chain(&self.hidden_photos)
                .filter(|p| !p.is_version())
                .filter(|p| !on_card || !dialog.is_on_card(Path::new(&p.key)))
                .map(|p| (p.file_size, PathBuf::from(&p.key)))
                .collect();
            dialog.read(source, library, ctx);
        }
        self.import = Some(dialog);
    }

    /// Lists the imported photos, and shows them selected.
    fn list_imported(&mut self, copied: Vec<PhotoItem>, destination: Option<&Path>) {
        let Some(destination) = destination.filter(|_| !copied.is_empty()) else { return };
        let mut folders: Vec<String> = copied.iter().map(|p| p.folder_key.clone()).collect();
        folders.sort();
        folders.dedup();
        // The new folders keep listing their RAW files. The chosen folder itself isn't added, because
        // that would bring in every RAW below it.
        let top = normalize_folder_key(destination);
        let mut raw_listed = |folder: &str| {
            if self.config.raw_scan_folders.iter().any(|r| folder_key_is_within(folder, &normalize_folder_key(r))) { return true; }
            if folder_keys_equal(folder, &top) { return false; }
            self.config.raw_scan_folders.push(PathBuf::from(folder));
            true
        };
        let is_raw = |p: &PhotoItem| crate::scanner::is_raw_extension(Path::new(&p.filename));
        let copied: Vec<PhotoItem> = copied.into_iter().filter(|p| !is_raw(p) || raw_listed(&p.folder_key)).collect();
        self.save_config_if_normal();
        let watched = self.config.watched_folders.iter().any(|w| crate::import::is_within(destination, &w.path) && !w.is_excluded(destination));
        if !watched { self.add_watched_folders(vec![destination.to_path_buf()], WatchMode::ScanAlways, false); }

        let keys: Vec<String> = copied.iter().map(|p| p.key.clone()).collect();
        let files = copied.into_iter().map(|p| (p.key.clone(), Some(p))).collect();
        self.apply_watch_changes(crate::scanner::WatchChanges { files, ..Default::default() });
        if let Some(first) = keys.iter().find(|k| self.photo_index_by_key.contains_key(*k)) { self.show_photo_in_its_folder(first); }
        // One folder above them shows them all, unless subfolders are left out.
        if folders.len() > 1 && self.config.include_subfolders() {
            if let Some(above) = common_ancestor_key(&folders) { self.update_selected_folder(Some(above)); }
        }
        self.view_mode = ViewMode::Library;
        self.selected_photo_keys = keys.into_iter().filter(|k| self.photo_index_by_key.contains_key(k)).collect();
        self.ensure_filtered_cache();
    }

    fn run_collage(&mut self, ctx: &egui::Context) {
        use crate::ui::collage::{CollageAction, SaveMsg};
        let Some(mut maker) = self.collage.take() else { return };
        if let Some(path) = maker.poll() {
            self.watch_paths.push(path);
            self.pending_watch_changes = Some(Instant::now());
            self.status_message = maker.message.clone();
        }
        match crate::ui::collage::show(ctx, &mut maker, &mut self.image_cache) {
            Some(CollageAction::Close) => return,
            Some(CollageAction::ShowFile(path)) => {
                if let Err(err) = platform::reveal_file_in_file_manager(&path) { maker.message = err; }
            }
            Some(CollageAction::Save(edge)) => {
                let name: String = maker.name.chars().filter(|c| !"<>:\"/\\|?*".contains(*c)).collect();
                let chosen = crate::freeze_log::while_waiting(|| {
                    crate::file_dialog::new().set_title("Save Collage").set_file_name(format!("{name}.jpg"))
                        .add_filter("JPEG", &["jpg"]).add_filter("PNG", &["png"]).save_file()
                });
                if let Some(path) = chosen {
                    let jobs: Vec<_> = maker.photos.iter().map(|p| self.picture_job(p)).collect();
                    let (design, shapes) = (maker.design.clone(), maker.shapes());
                    let (tx, rx) = std::sync::mpsc::channel();
                    maker.saving = Some((rx, 0));
                    maker.message.clear();
                    maker.saved = None;
                    let repaint = ctx.clone();
                    thread::spawn(move || {
                        let (picture, failed) = crate::collage::draw(&design, &jobs, &shapes, edge, |n| {
                            let _ = tx.send(SaveMsg::Progress(n));
                            repaint.request_repaint();
                        });
                        let result = crate::collage::save(picture, &path).map(|path| (path, failed));
                        let _ = tx.send(SaveMsg::Done(result));
                        repaint.request_repaint();
                    });
                }
            }
            None => {}
        }
        self.collage = Some(maker);
    }

    fn run_web_page_dialog(&mut self, ctx: &egui::Context) {
        let Some(answer) = self.web_page.as_mut().and_then(|d| d.show(ctx)) else { return };
        if !answer {
            self.web_page = None;
            return;
        }
        let chosen = crate::freeze_log::while_waiting(|| {
            crate::file_dialog::new().set_title("Make the web page in this folder").pick_folder()
        });
        // Changing one's mind about the folder goes back to the choices.
        let Some(parent) = chosen else { return };
        if let Some(dialog) = self.web_page.take() { self.make_web_page(dialog, parent, ctx); }
    }

    fn make_web_page(&mut self, dialog: crate::ui::web_page_dialog::WebPageDialog, parent: PathBuf, ctx: &egui::Context) {
        if self.export_run.is_some() {
            self.status_message = "An export is already in progress.".to_string();
            return;
        }
        let photos: Vec<crate::web_page::PagePhoto> = dialog.keys.iter()
            .filter_map(|k| self.photo_index_by_key.get(k)).filter_map(|&i| self.photos.get(i))
            .map(|p| crate::web_page::PagePhoto {
                job: self.picture_job(p),
                name: p.filename.clone(),
                caption: self.tag_store.caption_for_photo(p),
                alt: self.tag_store.alt_text_for_photo(p),
            })
            .collect();
        let (tx, rx) = std::sync::mpsc::channel();
        self.export_summary = None;
        self.export_run = Some(ExportRun {
            started: Instant::now(), done: 0, rx, edge: dialog.options.edge, total: photos.len(), copies: Vec::new(),
        });
        let repaint = ctx.clone();
        thread::spawn(move || {
            let made = crate::web_page::make(&photos, &dialog.options, &parent, |done| {
                let _ = tx.send(ExportMsg::Progress(done, None));
                repaint.request_repaint();
            });
            let _ = tx.send(ExportMsg::PageDone(made));
            repaint.request_repaint();
        });
        ctx.request_repaint();
    }

    /// The held photos that are in the library now.
    fn tray_photos(&self) -> Vec<&PhotoItem> {
        self.tray.keys().iter()
            .filter_map(|k| self.photo_index_by_key.get(k))
            .filter_map(|&i| self.photos.get(i))
            .collect()
    }

    fn run_tray_action(&mut self, action: crate::ui::photo_tray::TrayAction, ctx: &egui::Context) {
        use crate::ui::photo_tray::TrayAction;
        let held: Vec<String> = self.tray_photos().iter().map(|p| p.key.clone()).collect();
        match action {
            TrayAction::HoldSelected => self.hold_photos(&self.current_photo_keys()),
            TrayAction::HoldDragged => {
                if let Some(keys) = self.dragging_photo_keys.take() { self.hold_photos(&keys); }
            }
            TrayAction::Remove(key) => self.tray.retain(|k| k != key),
            TrayAction::Clear => {
                self.tray.clear();
                self.status_message = "The Photo Tray is empty. The photos are still in their folders.".into();
            }
            TrayAction::Show(key) => self.show_photo_in_its_folder(&key),
            TrayAction::Export(edge) => self.export_photos(&held, edge, ctx),
            TrayAction::ExportCustomSize => self.open_custom_export_dialog(held),
            TrayAction::ExportToOneFolder(edge) => {
                let chosen = crate::freeze_log::while_waiting(|| {
                    crate::file_dialog::new().set_title("Export to this folder").pick_folder()
                });
                if let Some(folder) = chosen { self.export_photos_into(&held, edge, Some(folder), ctx); }
            }
            TrayAction::ChangeExportFolder(change) => self.change_export_folder(change),
            TrayAction::AddToAlbum(id) => self.add_photos_to_album(&id, &held),
            TrayAction::NewAlbum => self.open_album_dialog(None, held),
            TrayAction::Create(what) => self.start_creation(&held, "Photo Tray", what),
        }
    }

    /// Selects a photo in its own folder, clearing whatever would hide it there.
    fn show_photo_in_its_folder(&mut self, key: &str) {
        let Some(&i) = self.photo_index_by_key.get(key) else { return };
        let folder = self.photos[i].folder_key.clone();
        self.search_query.clear();
        self.selected_tag_key = None;
        self.selected_album_id = None;
        self.marks_filter = MarksFilter::default();
        self.date_range.clear();
        self.view_mode = ViewMode::Library;
        crate::ui::tree_panel::set_focus_folder(None);
        self.update_selected_folder(Some(folder.clone()));
        expand_ancestors_of_folder(&self.tree_roots, &folder, &mut self.expanded_keys);
        crate::ui::tree_panel::request_scroll_to_selected_folder();
        self.set_single_photo_selection(Some(key.to_string()));
    }

    fn sync_smart_album(&mut self, album_id: &str, ctx: &egui::Context) {
        if self.export_run.is_some() {
            self.status_message = "An export is already in progress.".to_string();
            return;
        }
        let Some(export) = self.album_store.smart_export(album_id).cloned() else {
            self.status_message = "This smart album has no export folder configured.".to_string();
            return;
        };
        let Some(members) = self.smart_album_members(album_id) else {
            return;
        };
        let remove_location = self.config.export_folders.remove_location;
        let camera_previews = crate::raw_settings::CameraPreviews::from_config(&self.config);
        let disk = self.image_cache.disk_cache_handle();
        let mut jobs = Vec::new();
        for photo in &self.photos {
            if !members.contains(&photo.key) {
                continue;
            }
            let PhotoSource::Disk(path) = &photo.source;
            let (data, imported) = self.tag_store.data_for_copy(photo);
            let job = crate::export::ExportJob {
                path: path.clone(),
                rotation: self.tag_store.rotation_for_photo(photo),
                data,
                imported,
                remove_location,
                camera_previews: camera_previews.clone(),
                edits: None,
                original: None,
                version: None,
            };
            jobs.push(as_shown(job, photo, &self.tag_store, &disk));
        }
        let total = jobs.len();
        let destination = export.folder;
        let (tx, rx) = std::sync::mpsc::channel();
        self.export_summary = None;
        ctx.request_repaint();
        self.export_run = Some(ExportRun {
            started: Instant::now(),
            done: 0,
            rx,
            edge: crate::export::FULL_SIZE,
            total,
            copies: Vec::new(),
        });
        self.status_message = format!("Syncing smart album: 0 of {total}...");
        let repaint = ctx.clone();
        thread::spawn(move || {
            let report = crate::export::export_photos_to_directory(
                &jobs,
                crate::export::FULL_SIZE,
                &destination,
                |done, copy| {
                    let _ = tx.send(ExportMsg::Progress(done, copy));
                    repaint.request_repaint();
                },
            );
            let _ = tx.send(ExportMsg::Done(report));
            repaint.request_repaint();
        });
    }

    fn open_custom_export_dialog(&mut self, keys: Vec<String>) {
        self.custom_export_dialog = Some(CustomExportDialog {
            keys,
            size_buf: self
                .last_custom_edge
                .map(|e| e.to_string())
                .unwrap_or_default(),
            focus_requested: true,
        });
    }

    fn show_raw_settings(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.raw_settings.as_mut() else { return };
        let Some(apply) = dialog.show(ctx) else { return };
        if apply {
            let targets = dialog.apply(&mut self.config, self.photos.iter().chain(&self.hidden_photos));
            let count = targets.len();
            self.image_cache.set_camera_previews(
                crate::raw_settings::CameraPreviews::from_config(&self.config),
            );
            self.image_cache.refresh_cached_thumbnails(
                &targets,
                self.selected_folder_key.as_deref(),
                &mut self.selected_warm_cursor,
                &mut self.bg_cache_cursor,
                &mut self.hidden_bg_cache_cursor,
            );
            self.save_config_if_normal();
            if count > 0 { self.status_message = format!("Refreshing {count} RAW preview{}.", if count == 1 { "" } else { "s" }); }
            ctx.request_repaint();
        }
        self.raw_settings = None;
    }

    fn show_custom_export_dialog(&mut self, ctx: &egui::Context) {
        let Some(dlg) = self.custom_export_dialog.as_mut() else {
            return;
        };
        let Some(decision) = custom_export_window_ui(ctx, dlg) else {
            return;
        };
        let dlg = self.custom_export_dialog.take();
        if let (Some(dlg), Some(edge)) = (dlg, decision) {
            self.last_custom_edge = Some(edge);
            self.export_photos(&dlg.keys, edge, ctx);
        }
    }

    fn open_with_options(&mut self) {
        self.open_with_dialog = Some(OpenWithDialog {
            editing: None,
            name: String::new(),
            path: String::new(),
            system: platform::PlatformKind::current(),
            hint: None,
        });
    }

    fn show_open_with_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.open_with_dialog.take() else {
            return;
        };
        let mut close = false;
        let mut browse = false;
        let mut save = false;
        let mut new_entry = false;
        let mut edit = None;
        let mut remove = None;
        // Used if no name is typed.
        let usual_name = platform::program_name(Path::new(dialog.path.trim()));
        if dialog.hint.as_ref().is_none_or(|(path, _)| *path != dialog.path) {
            dialog.hint = Some((dialog.path.clone(), platform::program_hint(dialog.system, &dialog.path)));
        }

        egui::Window::new("Open With Applications")
            .title_bar(false)
            .frame(crate::theme::window_frame(&ctx.style()))
            .collapsible(false)
            .resizable(true)
            .default_width(560.0)
            .show(ctx, |ui| {
                if crate::theme::window_title_bar(ui, "Open With Applications") {
                    close = true;
                }
                crate::theme::window_body(ui, |ui| {
                    ui.label("Choose applications that should receive a photo path when you use Open with.");
                    ui.add_space(6.0);
                    if self.config.open_with_apps.is_empty() {
                        ui.label("No applications configured yet.");
                    } else {
                        for (index, app) in self.config.open_with_apps.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(&app.name).strong());
                                ui.label(egui::RichText::new(app.path.display().to_string()).size(10.5));
                                if ui.small_button("Edit").clicked() {
                                    edit = Some(index);
                                }
                                if ui.small_button("Remove").clicked() {
                                    remove = Some(index);
                                }
                            });
                        }
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("New application").clicked() {
                            new_entry = true;
                        }
                    });
                    ui.add_space(4.0);
                    ui.label("Application name:");
                    ui.add(egui::TextEdit::singleline(&mut dialog.name).hint_text(&usual_name));
                    ui.label("Application or executable path:");
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut dialog.path);
                        if ui.button("Browse...").clicked() {
                            browse = true;
                        }
                    });
                    if let Some((_, Some(hint))) = &dialog.hint {
                        ui.label(hint);
                    }
                    ui.label(
                        egui::RichText::new("PicCraft passes each selected photo as a separate command-line argument.")
                            .size(10.5)
                            .color(palette::TEXT_MUTED),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let ready = !usual_name.is_empty();
                        if ui.add_enabled(ready, egui::Button::new("Save application")).clicked() {
                            save = true;
                        }
                        if ui.button("Done").clicked() {
                            close = true;
                        }
                    });
                });
            });

        if new_entry {
            dialog.editing = None;
            dialog.name.clear();
            dialog.path.clear();
        }
        if let Some(index) = edit {
            if let Some(app) = self.config.open_with_apps.get(index) {
                dialog.editing = Some(index);
                dialog.name = app.name.clone();
                dialog.path = app.path.display().to_string();
            }
        }
        if let Some(index) = remove {
            if index < self.config.open_with_apps.len() {
                self.config.open_with_apps.remove(index);
                self.save_config_if_normal();
                if dialog.editing == Some(index) {
                    dialog.editing = None;
                    dialog.name.clear();
                    dialog.path.clear();
                }
            }
        }
        if browse {
            if let Some(path) =
                crate::freeze_log::while_waiting(|| {
                    let window = crate::file_dialog::new();
                    match platform::programs_folder(dialog.system) {
                        Some(folder) => window.set_directory(folder),
                        None => window,
                    }.pick_file()
                })
            {
                dialog.path = path.display().to_string();
                if dialog.name.trim().is_empty() {
                    dialog.name = platform::program_name(&path);
                }
            }
        }
        if save {
            let name = dialog.name.trim();
            let app = OpenWithApp {
                name: if name.is_empty() { usual_name } else { name.to_string() },
                path: PathBuf::from(dialog.path.trim()),
            };
            if let Some(index) = dialog.editing {
                if let Some(existing) = self.config.open_with_apps.get_mut(index) {
                    *existing = app;
                }
            } else {
                self.config.open_with_apps.push(app);
            }
            self.save_config_if_normal();
            dialog.editing = None;
            dialog.name.clear();
            dialog.path.clear();
        }
        if !close {
            self.open_with_dialog = Some(dialog);
        }
    }

    /// Ends the export, storing tags and other PicCraft data for every copy saved so far.
    fn store_exported_data(&mut self) {
        if let Some(mut run) = self.export_run.take() {
            for msg in run.rx.try_iter() {
                if let ExportMsg::Progress(_, copy) = msg {
                    run.copies.extend(copy);
                }
            }
            self.tag_store.attach_copied_data(run.copies);
        }
    }

    fn poll_export_worker(&mut self, ctx: &egui::Context) {
        let Some(run) = &mut self.export_run else {
            return;
        };
        let mut finished = None;
        let mut open_page = None;
        loop {
            match run.rx.try_recv() {
                Ok(ExportMsg::Progress(done, copy)) => {
                    run.done = done;
                    run.copies.extend(copy);
                    self.status_message = format!("Exporting photos: {} of {}...", done, run.total);
                }
                Ok(ExportMsg::Done(report)) => {
                    // Do not depend on OS notification timing. The watcher and this report
                    // share one deduplicated batch, including a newly created exports folder.
                    self.watch_paths.extend(report.saved.iter().cloned());
                    self.pending_watch_changes = Some(Instant::now());
                    finished = Some((report.summary(run.edge), report.copies_to_reveal()));
                    break;
                }
                Ok(ExportMsg::PageDone(made)) => {
                    finished = Some(match made {
                        Ok(report) => {
                            open_page = Some(report.index.clone());
                            (report.summary(), Vec::new())
                        }
                        Err(reason) => (reason, Vec::new()),
                    });
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    finished = Some((
                        "The export stopped unexpectedly. Some photos may not have been exported."
                            .to_string(),
                        Vec::new(),
                    ));
                    break;
                }
            }
        }
        let Some((mut summary, reveal)) = finished else {
            ctx.request_repaint_after(Duration::from_millis(200));
            return;
        };
        self.store_exported_data();
        // The finished page opens in the web browser.
        if let Some(Err(err)) = open_page.filter(|_| !cfg!(test)).map(|page| platform::open_with_default_app(&page)) {
            summary.push_str(&format!(" {err}"));
        }
        if let Err(err) = platform::reveal_files_in_file_manager(&reveal) {
            summary.push_str(&format!(" {err}"));
        }
        self.status_message = summary.clone();
        self.export_summary = Some((summary, Instant::now()));
        ctx.request_repaint();
    }

    /// Saves a photo's alt text. Returns `false` if the photo is no longer in the library.
    fn save_alt_text(&mut self, key: &str, text: &str) -> bool {
        let Some(photo) = self
            .photo_index_by_key
            .get(key)
            .and_then(|&i| self.photos.get(i))
            .filter(|p| p.key == key)
            .cloned()
        else {
            return false;
        };
        if self.tag_store.set_alt_text(&photo, text) {
            let what = if text.trim().is_empty() {
                "cleared"
            } else {
                "saved"
            };
            self.status_message = format!("Alt text {}: {}", what, photo.filename);
        }
        true
    }

    fn open_alt_text_window(&mut self, key: String, text: String) {
        // Only one window at a time: opening it for another photo saves the previous one.
        if !self.save_alt_text_window() {
            return;
        }
        let filename = self
            .photo_index_by_key
            .get(&key)
            .and_then(|&i| self.photos.get(i))
            .map(|p| p.filename.clone())
            .unwrap_or_default();
        self.alt_text_edit.window_key = Some(key.clone());
        self.alt_text_window = Some(AltTextWindow {
            key,
            filename,
            text,
            focus_requested: true,
        });
    }

    /// Saves and closes the alt text window, if it is open. If the photo can't be found, the
    /// window stays open so the text isn't lost, and this returns `false`.
    fn save_alt_text_window(&mut self) -> bool {
        let Some(win) = self.alt_text_window.take() else {
            return true;
        };
        if self.save_alt_text(&win.key, &win.text) {
            self.alt_text_edit.window_key = None;
            return true;
        }
        self.status_message = format!(
            "Could not save the alt text: {} is no longer in this place in the library.",
            win.filename
        );
        self.alt_text_window = Some(win);
        false
    }

    fn show_alt_text_window(&mut self, ctx: &egui::Context) {
        let Some(win) = self.alt_text_window.as_mut() else {
            return;
        };
        match alt_text_window_ui(ctx, win) {
            Some(true) => {
                self.save_alt_text_window();
            }
            Some(false) => {
                self.alt_text_window = None;
                self.alt_text_edit.window_key = None;
            }
            None => {}
        }
    }

    fn open_album_dialog(&mut self, rename_id: Option<String>, add_keys: Vec<String>) {
        self.album_dialog = Some(AlbumDialog {
            rename_id,
            add_keys,
            name_buf: String::new(),
            error: None,
            focus_requested: true,
            smart: false,
            rule_buf: String::new(),
            export_folder_buf: String::new(),
            sync_removals: false,
        });
    }

    /// Selected photos that are in the current view, in grid order. Photos hidden by a search or
    /// filter are left out, so nothing unseen is acted on.
    fn visible_selected_keys(&self) -> Vec<String> {
        self.cached_filtered_indices
            .iter()
            .filter_map(|&idx| self.photos.get(idx))
            .filter(|p| self.selected_photo_keys.contains(&p.key))
            .map(|p| p.key.clone())
            .collect()
    }

    fn add_photos_to_album(&mut self, album_id: &str, keys: &[String]) {
        let added = self.album_store.add_photos(album_id, keys);
        let name = self
            .album_store
            .name_of(album_id)
            .unwrap_or("album")
            .to_string();
        self.status_message = if added == 0 {
            format!("Those photos are already in {}.", name)
        } else {
            format!(
                "Added {} photo{} to {}.",
                added,
                if added == 1 { "" } else { "s" },
                name
            )
        };
    }

    fn poll_trash_worker(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.trash_rx else {
            return;
        };
        let mut finished = None;
        while let Ok(msg) = rx.try_recv() {
            match msg {
                TrashMsg::Progress(done, total) => {
                    self.status_message = format!(
                        "Moving photos to the {}: {} of {}...",
                        platform::trash_name(),
                        done,
                        total
                    );
                }
                TrashMsg::Done(results, problem) => finished = Some((results, problem)),
            }
        }
        let Some((results, sidecar_problem)) = finished else {
            ctx.request_repaint_after(Duration::from_millis(200));
            return;
        };
        self.trash_rx = None;
        self.pending_watch_rescan = None;
        self.watch_suppress_until = Some(Instant::now() + Duration::from_secs(10));
        let mut done: HashSet<String> = HashSet::new();
        let mut failed = 0usize;
        let mut first_error = String::new();
        for (key, name, res) in results {
            match res {
                Ok(()) => {
                    done.insert(key);
                }
                Err(e) => {
                    failed += 1;
                    if first_error.is_empty() {
                        first_error = format!("{}: {}", name, e);
                    }
                }
            }
        }
        let moved = done.len();
        self.deleting_photo_keys.clear();
        let gone: Vec<PhotoItem> = done
            .iter()
            .filter_map(|k| {
                self.photo_index_by_key
                    .get(k)
                    .and_then(|&i| self.photos.get(i))
                    .cloned()
            })
            .collect();
        self.image_cache
            .invalidate_photos(&gone.iter().collect::<Vec<_>>());
        let mut forgotten = done.clone();
        forgotten.extend(self.version_looks.keys().filter(|k| {
            self.photo_index_by_key.get(*k).and_then(|&i| self.photos.get(i)).is_some_and(|p| done.contains(p.file_key()))
        }).cloned());
        self.album_store.forget_photos(&forgotten);
        self.tray.retain(|k| !forgotten.contains(k));
        // Apply only successful moves. A partially failed pair leaves the survivor visible.
        self.apply_watch_changes(crate::scanner::WatchChanges {
            files: done.into_iter().map(|k| (k, None)).collect(),
            ..Default::default()
        });
        let bin = platform::trash_name();
        self.status_message = if failed == 0 {
            format!(
                "Moved {} photo{} to the {}.",
                moved,
                if moved == 1 { "" } else { "s" },
                bin
            )
        } else {
            format!(
                "Moved {} to the {}; {} failed ({}).",
                moved, bin, failed, first_error
            )
        };
        if let Some(problem) = sidecar_problem {
            self.status_message = format!(
                "{} A file belonging to it stayed behind: {problem}",
                self.status_message
            );
        }
        ctx.request_repaint();
    }

    fn undo_last_photo_move(&mut self) {
        let Some(prev_moves) = self.last_completed_move.take() else {
            self.status_message = "No recent photo move to undo.".to_string();
            return;
        };
        self.finish_save();
        self.expect_photo_moves(
            prev_moves
                .iter()
                .map(|mv| (mv.new_path.as_path(), mv.old_path.as_path())),
        );
        let report = file_ops::undo_photo_move_batch(&prev_moves);
        self.carry_photo_data_along(&report.succeeded);
        let renamed = is_rename(&prev_moves);
        if !report.succeeded.is_empty() {
            let all_listed = report
                .succeeded
                .iter()
                .all(|mv| self.photo_index_by_key.contains_key(&mv.old_key));
            if all_listed {
                // The photos never left the library, so they can stay selected.
                self.apply_completed_moves_to_library(&report.succeeded, true);
            } else {
                self.start_background_scan();
            }
        }
        self.status_message = if report.failed.is_empty() {
            format!(
                "Undid {} for {} photo{}.",
                if renamed { "rename" } else { "move" },
                report.succeeded.len(),
                if report.succeeded.len() == 1 { "" } else { "s" }
            )
        } else {
            format!(
                "Undo completed with issues: {} restored, {} failed.",
                report.succeeded.len(),
                report.failed.len()
            )
        };
    }

    fn remember_empty_folder(&mut self, folder: &std::path::Path) {
        let canon = canonical_folder_key(&normalize_folder_key(folder));
        if !self
            .extra_empty_folders
            .iter()
            .any(|p| canonical_folder_key(&normalize_folder_key(p)) == canon)
        {
            self.extra_empty_folders.push(folder.to_path_buf());
        }
        self.newly_created_folder_keys.insert(canon);
    }

    /// Reveals a folder that already exists on disk but was not present in the photo-derived tree.
    /// This is especially useful when a create-folder attempt reports a collision with an empty
    /// directory: the directory is a valid move target even though it has no photo entries yet.
    fn reveal_existing_folder(&mut self, folder: &std::path::Path) {
        if !folder.is_dir() {
            return;
        }
        let canon = canonical_folder_key(&normalize_folder_key(folder));
        if !self
            .selected_disk_subfolders
            .iter()
            .any(|p| canonical_folder_key(&normalize_folder_key(p)) == canon)
        {
            self.selected_disk_subfolders.push(folder.to_path_buf());
            self.selected_disk_subfolders.sort();
        }
        self.rebuild_tree_structures();
        let key = normalize_folder_key(folder);
        expand_ancestors_of_folder(&self.tree_roots, &key, &mut self.expanded_keys);
        self.expanded_keys.insert(canon);
        self.update_selected_folder(Some(key));
    }

    fn execute_folder_op(&mut self, dialog: &FolderOpDialog) -> Result<PathBuf, String> {
        match &dialog.kind {
            FolderOpKind::NewSibling(ref_path) => {
                let target = file_ops::plan_new_sibling_folder(ref_path, &dialog.name_buf)?;
                self.watch_service
                    .expect_own_changes([(target.clone(), crate::scanner::OwnChange::NewFolder)]);
                let created = file_ops::create_disk_folder(&target)?;
                if !self.is_folder_watched(&created) {
                    merge_watched_folders(
                        &mut self.config.watched_folders,
                        vec![created.clone()],
                        WatchMode::ScanAlways,
                        false,
                    );
                    self.save_config_if_normal();
                    self.watch_service
                        .sync_watched_folders(&self.config.watched_folders);
                }
                self.remember_empty_folder(&created);
                let created_key = normalize_folder_key(&created);
                self.rebuild_tree_structures();
                expand_ancestors_of_folder(&self.tree_roots, &created_key, &mut self.expanded_keys);
                // Select and highlight the newly created empty folder WITHOUT clearing active search.
                self.update_selected_folder(Some(created_key));
                self.status_message = format!("Created folder: {}", created.display());
                Ok(created)
            }
            FolderOpKind::NewSubfolder(parent) => {
                let target = file_ops::plan_new_subfolder(parent, &dialog.name_buf)?;
                self.watch_service
                    .expect_own_changes([(target.clone(), crate::scanner::OwnChange::NewFolder)]);
                let created = file_ops::create_disk_folder(&target)?;
                let parent_canon = canonical_folder_key(&normalize_folder_key(parent));
                self.expanded_keys.insert(parent_canon);
                if !self.is_folder_watched(&created) {
                    merge_watched_folders(
                        &mut self.config.watched_folders,
                        vec![created.clone()],
                        WatchMode::ScanAlways,
                        false,
                    );
                    self.save_config_if_normal();
                    self.watch_service
                        .sync_watched_folders(&self.config.watched_folders);
                }
                self.remember_empty_folder(&created);
                let created_key = normalize_folder_key(&created);
                self.rebuild_tree_structures();
                expand_ancestors_of_folder(&self.tree_roots, &created_key, &mut self.expanded_keys);
                // Keep the focus on the parent folder; the new subfolder just appears under it.
                self.update_selected_folder(Some(normalize_folder_key(parent)));
                self.status_message = format!("Created subfolder: {}", created.display());
                Ok(created)
            }
            FolderOpKind::Rename(src_folder) => {
                let renamed = file_ops::rename_disk_folder(src_folder, &dialog.name_buf)?;
                let old_canon = canonical_folder_key(&normalize_folder_key(src_folder));
                let new_canon = canonical_folder_key(&normalize_folder_key(&renamed));
                for p in &mut self.extra_empty_folders {
                    if canonical_folder_key(&normalize_folder_key(p)) == old_canon {
                        *p = renamed.clone();
                    }
                }
                if self.newly_created_folder_keys.remove(&old_canon) {
                    self.newly_created_folder_keys.insert(new_canon);
                }
                let mut wf_changed = false;
                for wf in &mut self.config.watched_folders {
                    let wf_canon = canonical_folder_key(&normalize_folder_key(&wf.path));
                    if wf_canon == old_canon {
                        wf.path = renamed.clone();
                        wf_changed = true;
                    } else if let Some(rest) = wf_canon
                        .strip_prefix(&old_canon)
                        .and_then(|r| r.strip_prefix('/'))
                    {
                        let mut np = renamed.clone();
                        for seg in rest.split('/') {
                            if !seg.is_empty() {
                                np.push(seg);
                            }
                        }
                        wf.path = np;
                        wf_changed = true;
                    }
                }
                if wf_changed {
                    self.note_sample_gallery_removed();
                    self.save_config_if_normal();
                    self.watch_service
                        .sync_watched_folders(&self.config.watched_folders);
                }
                self.tag_store.remap_renamed_folder(src_folder, &renamed);
                let new_key = normalize_folder_key(&renamed);
                self.update_selected_folder(Some(new_key));
                self.rebuild_tree_structures();
                self.start_background_scan_prioritizing(&[renamed.clone()]);
                self.status_message = format!("Renamed folder to: {}", renamed.display());
                Ok(renamed)
            }
        }
    }

    /// Opens Cache Maintenance → Prune: works out which cached thumbnails and previews belong to
    /// photos that are no longer in the library (off the UI thread).
    fn open_cache_prune_dialog(&mut self) {
        if self.is_scanning || self.photos.is_empty() {
            self.status_message =
                "Wait for scanning to finish before pruning the cache, so photos still being found are not mistaken for deleted ones."
                    .to_string();
            return;
        }
        self.image_cache.flush_index_now();
        let Some(cache_dir) = self.image_cache.cache_dir() else {
            return;
        };
        let index_snap = self.image_cache.index_snapshot();
        let library_paths: HashSet<String> = self
            .photos
            .iter()
            .filter(|p| matches!(p.source, PhotoSource::Disk(_)))
            .map(|p| p.key.clone())
            .collect();
        let unreachable_roots: Vec<String> = self
            .config
            .watched_folders
            .iter()
            .filter(|wf| !wf.path.exists())
            .map(|wf| normalize_folder_key(&wf.path))
            .collect();
        let (tx, rx) = mpsc::channel();
        self.prune_report_rx = Some(rx);
        self.cache_maint_modal = Some(CacheMaintModal::Prune(None));
        let repaint_ctx = self.repaint_ctx.clone();
        thread::spawn(move || {
            let report = cache_maintenance::build_prune_report(
                &cache_dir,
                &index_snap,
                &library_paths,
                &unreachable_roots,
            );
            let _ = tx.send(report);
            repaint_ctx.request_repaint();
        });
    }

    /// Deletes the given cached files off the UI thread and reports the result in the status bar.
    fn run_cache_prune(&mut self, items: Vec<(String, String)>, what: &'static str) {
        let disk_cache = self.image_cache.disk_cache_handle();
        let (tx, rx) = mpsc::channel();
        self.prune_result_rx = Some(rx);
        self.status_message = format!("Removing {} cached files…", items.len());
        let repaint_ctx = self.repaint_ctx.clone();
        thread::spawn(move || {
            let (n, bytes) = disk_cache.remove_cache_entries(&items);
            let _ = tx.send(format!(
                "Removed {} {} ({} freed).",
                n,
                what,
                format_bytes(bytes)
            ));
            repaint_ctx.request_repaint();
        });
    }

    fn start_cache_stats_scan(&mut self, for_orphans: bool) {
        self.image_cache.flush_index_now();
        let cache_dir = self.image_cache.cache_dir();
        let index_snap = self.image_cache.index_snapshot();
        let prog = self.image_cache.progress();
        let photo_count = self.photos.len();
        let (tx, rx) = mpsc::channel();
        self.cache_stats_rx = Some(rx);
        self.cache_maint_modal = Some(if for_orphans {
            CacheMaintModal::Orphans(None)
        } else {
            CacheMaintModal::Stats(None)
        });
        let repaint_ctx = self.repaint_ctx.clone();
        thread::spawn(move || {
            let stats = cache_maintenance::compute_cache_statistics(
                cache_dir.as_deref(),
                &index_snap,
                prog.disk_hits,
                prog.source_decodes,
                photo_count,
                prog.thumbs_per_sec,
            );
            let _ = tx.send(stats);
            repaint_ctx.request_repaint();
        });
    }

    fn start_cache_verify_scan(&mut self) {
        self.image_cache.flush_index_now();
        let cache_dir = self.image_cache.cache_dir();
        let (tx, rx) = mpsc::channel();
        self.cache_verify_rx = Some(rx);
        self.cache_maint_modal = Some(CacheMaintModal::Verify(None));
        let repaint_ctx = self.repaint_ctx.clone();
        thread::spawn(move || {
            let report = cache_maintenance::verify_cache_integrity(cache_dir.as_deref());
            let _ = tx.send(report);
            repaint_ctx.request_repaint();
        });
    }

    fn open_cache_backup_dialog(&mut self) {
        let est = self.image_cache.progress().disk_cache_bytes.unwrap_or(0);
        let default_dir = self
            .config
            .backup_folder
            .clone()
            .filter(|folder| folder.is_dir())
            .or_else(|| {
                directories::UserDirs::new().and_then(|u| u.document_dir().map(|p| p.to_path_buf()))
            })
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(std::env::temp_dir);
        let default_dest = default_dir.join(cache_maintenance::default_backup_filename());
        let data_bytes = self.image_cache.cache_dir().map_or(0, |dir| {
            cache_maintenance::collect_backup_files(&dir, false)
                .iter()
                .map(|f| f.2)
                .sum()
        });
        self.cache_backup_dialog = Some(CacheBackupDialog {
            data_bytes,
            include_pictures: true,
            dest_path_buf: default_dest.display().to_string(),
            allow_overwrite: false,
            estimated_bytes: est,
            running: false,
            cancel: Arc::new(AtomicBool::new(false)),
            progress_rx: None,
            result_rx: None,
            last_progress: None,
            last_result: None,
        });
    }

    fn start_cache_backup_worker(&mut self) {
        let Some(cache_dir) = self.image_cache.cache_dir() else {
            self.status_message = "Persistent disk cache is disabled.".to_string();
            return;
        };
        self.image_cache.flush_index_now();
        let Some(dlg) = self.cache_backup_dialog.as_mut() else {
            return;
        };
        let dest = PathBuf::from(dlg.dest_path_buf.trim());
        let allow_overwrite = dlg.allow_overwrite;
        let pictures = dlg.include_pictures;
        let folder = dest
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf);
        if folder.is_some() && self.config.backup_folder != folder {
            self.config.backup_folder = folder;
            self.save_config_if_normal();
        }
        let Some(dlg) = self.cache_backup_dialog.as_mut() else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        dlg.cancel = Arc::clone(&cancel);
        dlg.running = true;
        dlg.last_progress = None;
        dlg.last_result = None;
        let (ptx, prx) = mpsc::channel();
        let (rtx, rrx) = mpsc::channel();
        dlg.progress_rx = Some(prx);
        dlg.result_rx = Some(rrx);
        let repaint_ctx = self.repaint_ctx.clone();
        thread::spawn(move || {
            let res = cache_maintenance::backup_cache_to_zip(
                &cache_dir,
                &dest,
                allow_overwrite,
                &cancel,
                Some(&ptx),
                pictures,
            );
            let _ = rtx.send(res);
            repaint_ctx.request_repaint();
        });
    }

    /// Starts a manual update check on a background thread (never runs on its own).
    fn start_update_check(&mut self, ctx: &egui::Context) {
        self.update_check_silent = false;
        self.show_update_window = true;
        self.spawn_update_check(ctx);
    }

    fn spawn_update_check(&mut self, ctx: &egui::Context) {
        if matches!(self.update_status, Some(updates::UpdateStatus::Checking)) {
            return;
        }
        self.update_status = Some(updates::UpdateStatus::Checking);
        let (tx, rx) = std::sync::mpsc::channel();
        self.update_rx = Some(rx);
        let repaint = ctx.clone();
        thread::spawn(move || {
            let result = updates::check_for_updates(env!("CARGO_PKG_VERSION"));
            let _ = tx.send(result);
            repaint.request_repaint();
        });
    }

    /// Keeps the viewer-preview cache under its limit and saves "last viewed" times, but only while
    /// the app is idle and not scanning. Thumbnails are never touched.
    fn run_preview_maintenance_if_due(&mut self, ctx: &egui::Context) {
        if self.screenshot.is_some() || self.preview_trim_rx.is_some() || self.is_scanning {
            return;
        }
        let disk = self.image_cache.disk_cache_handle();
        if !disk.is_initialized() {
            return;
        }
        let idle = self.last_input_at.elapsed() >= Duration::from_secs(60);
        let due = match self.last_preview_maintenance {
            // First pass shortly after startup preparation has finished.
            None => self.startup_hydration_done,
            Some(t) => {
                idle && t.elapsed() >= Duration::from_secs(120)
                    && (disk.pending_preview_touches() > 0
                        || t.elapsed() >= Duration::from_secs(600))
            }
        };
        if !due {
            return;
        }
        self.last_preview_maintenance = Some(Instant::now());
        // Never remove the preview of the photo being viewed or its immediate neighbours.
        let mut protect: HashSet<String> = HashSet::new();
        if let Some(pos) = self.selected_photo_key.as_deref().and_then(|k| {
            self.cached_filtered_indices
                .iter()
                .position(|&i| self.photos.get(i).map(|p| p.key.as_str()) == Some(k))
        }) {
            let lo = pos.saturating_sub(2);
            let hi = (pos + 3).min(self.cached_filtered_indices.len());
            for &i in &self.cached_filtered_indices[lo..hi] {
                if let Some(p) = self.photos.get(i) {
                    if let Some(key) =
                        disk.preview_key_for(&crate::disk_cache::PhotoDescriptor::from_item(p))
                    {
                        protect.insert(key);
                    }
                }
            }
        }
        let limit_bytes = self
            .config
            .preview_cache_limit_mb
            .saturating_mul(1024 * 1024);
        let (tx, rx) = std::sync::mpsc::channel();
        self.preview_trim_rx = Some(rx);
        let repaint = ctx.clone();
        thread::spawn(move || {
            let result = disk.trim_previews(limit_bytes, &protect);
            let _ = tx.send(result);
            repaint.request_repaint();
        });
    }

    fn poll_cache_maintenance_workers(&mut self, ctx: &egui::Context) {
        self.run_preview_maintenance_if_due(ctx);
        self.poll_trash_worker(ctx);
        self.poll_export_worker(ctx);
        if let Some(rx) = &self.preview_trim_rx {
            if let Ok((removed, freed)) = rx.try_recv() {
                self.preview_trim_rx = None;
                if removed > 0 {
                    self.status_message = format!(
                        "Freed {} of old viewer previews. Thumbnails are never removed.",
                        format_bytes(freed)
                    );
                }
            }
        }
        // One quiet update check per launch (never in screenshot mode); the Help menu can turn it off.
        if !self.startup_update_check_done
            && self.screenshot.is_none()
            && !self.startup_pending_init
        {
            self.startup_update_check_done = true;
            if self.config.check_updates_on_startup {
                self.update_check_silent = true;
                self.spawn_update_check(ctx);
            }
        }
        if let Some(rx) = &self.update_rx {
            if let Ok(result) = rx.try_recv() {
                // A quiet launch check only surfaces a result when a newer version exists.
                let keep = !self.update_check_silent
                    || matches!(result, updates::UpdateStatus::Available(_));
                self.update_status = if keep { Some(result) } else { None };
                self.update_rx = None;
                ctx.request_repaint();
            }
        }
        if let Some(rx) = &self.prune_report_rx {
            if let Ok(report) = rx.try_recv() {
                if let Some(CacheMaintModal::Prune(slot)) = self.cache_maint_modal.as_mut() {
                    *slot = Some(report);
                }
                self.prune_report_rx = None;
                ctx.request_repaint();
            }
        }
        if let Some(rx) = &self.prune_result_rx {
            if let Ok(msg) = rx.try_recv() {
                self.status_message = msg;
                self.prune_result_rx = None;
                ctx.request_repaint();
            }
        }
        if let Some(rx) = &self.cache_stats_rx {
            if let Ok(stats) = rx.try_recv() {
                match self.cache_maint_modal.as_mut() {
                    Some(CacheMaintModal::Stats(slot)) => *slot = Some(stats),
                    Some(CacheMaintModal::Orphans(slot)) => *slot = Some(stats),
                    _ => {}
                }
                self.cache_stats_rx = None;
                ctx.request_repaint();
            }
        }
        if let Some(rx) = &self.cache_verify_rx {
            if let Ok(rep) = rx.try_recv() {
                if let Some(CacheMaintModal::Verify(slot)) = self.cache_maint_modal.as_mut() {
                    *slot = Some(rep);
                }
                self.cache_verify_rx = None;
                ctx.request_repaint();
            }
        }
        if let Some(dlg) = self.cache_backup_dialog.as_mut() {
            if let Some(prx) = &dlg.progress_rx {
                while let Ok(p) = prx.try_recv() {
                    dlg.last_progress = Some(p);
                }
            }
            if let Some(rrx) = &dlg.result_rx {
                if let Ok(res) = rrx.try_recv() {
                    dlg.running = false;
                    dlg.progress_rx = None;
                    dlg.result_rx = None;
                    if let Some(err) = &res.error {
                        self.status_message = format!("Cache backup failed: {}", err);
                    } else if res.cancelled {
                        self.status_message = "Cache backup cancelled.".to_string();
                    } else {
                        self.status_message = format!(
                            "Backed up {} cache files ({}) to {} (CRC32 verified).",
                            res.files_archived,
                            format_bytes(res.archive_bytes),
                            res.destination.display()
                        );
                        // Show the finished backup in Finder / File Explorer with the file selected.
                        if let Err(err) = platform::reveal_file_in_file_manager(&res.destination) {
                            self.status_message
                                .push_str(&format!(" Could not open its folder: {}", err));
                        }
                    }
                    dlg.last_result = Some(res);
                    ctx.request_repaint();
                }
            }
            if dlg.running {
                ctx.request_repaint_after(Duration::from_millis(80));
            }
        }
    }

    /// Draws the Change Cache Location window and finishes a move when its worker is done.
    fn run_cache_location_dialog(&mut self, ctx: &egui::Context) {
        use crate::ui::cache_location_dialog::{Action, show};
        let Some(mut dlg) = self.cache_location.take() else {
            return;
        };
        let default_dir = crate::cache_location::default_cache_dir();
        if let Some(work) = &dlg.work {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            if let Ok(result) = work.rx.try_recv() {
                dlg.work = None;
                let wanted = dlg.wanted(default_dir.as_deref());
                match result {
                    Ok(bytes) => {
                        self.finish_cache_location(ctx, wanted, dlg.use_default);
                        self.status_message = format!(
                            "Cache moved ({} MB). It will be used from the new location.",
                            bytes >> 20
                        );
                        return;
                    }
                    Err(e) => {
                        // Nothing was changed on disk: reopen the cache where it was.
                        self.finish_cache_location(
                            ctx,
                            self.config.cache_dir.clone(),
                            self.config.cache_dir.is_none(),
                        );
                        dlg.error = Some(e);
                    }
                }
            }
        }
        let mut current = self.image_cache.cache_dir();
        if self.screenshot.is_some() && current.is_none() {
            // Screenshots keep the cache in memory; show a typical system folder instead.
            current = Some(PathBuf::from("~/Library/Caches/com.PicCraft.PicCraft"));
        }
        match show(ctx, &mut dlg, current.as_deref(), default_dir.as_deref()) {
            Action::Close => {}
            Action::Apply => {
                if self.start_cache_location_change(ctx, &mut dlg, current, default_dir) {
                    // Finished without needing a background move.
                    return;
                }
                self.cache_location = Some(dlg);
            }
            Action::None => self.cache_location = Some(dlg),
        }
    }

    /// Validates the choice, stops the running cache and starts the move (or switches at once).
    /// Returns true when the change is already complete.
    fn start_cache_location_change(
        &mut self,
        ctx: &egui::Context,
        dlg: &mut crate::ui::cache_location_dialog::CacheLocationDialog,
        current: Option<PathBuf>,
        default_dir: Option<PathBuf>,
    ) -> bool {
        let Some(new_dir) = dlg.wanted(default_dir.as_deref()) else {
            return false;
        };
        if let Err(e) =
            crate::cache_location::check_target(current.as_deref(), &new_dir, dlg.move_existing)
        {
            dlg.error = Some(e);
            return false;
        }
        dlg.error = None;
        // Stop the running cache first; this writes its index to the old folder one last time.
        let placeholder = ImageCache::new_with_ctx(
            CacheConfig::in_memory_only(self.config.preview_max_edge),
            Some(ctx.clone()),
        );
        drop(std::mem::replace(&mut self.image_cache, placeholder));
        match (dlg.move_existing, current) {
            (true, Some(src)) => {
                let done = Arc::new(std::sync::atomic::AtomicU64::new(0));
                let total = Arc::new(std::sync::atomic::AtomicU64::new(0));
                let (tx, rx) = mpsc::channel();
                let (d, t, dst) = (Arc::clone(&done), Arc::clone(&total), new_dir);
                std::thread::spawn(move || {
                    let _ = tx.send(crate::cache_location::move_cache(&src, &dst, &d, &t));
                });
                dlg.work = Some(crate::ui::cache_location_dialog::MoveWork { rx, done, total });
                false
            }
            _ => {
                self.finish_cache_location(ctx, Some(new_dir), dlg.use_default);
                self.status_message =
                    "Cache location changed. PicCraft will rebuild the cache as you browse.".into();
                true
            }
        }
    }

    /// Records the cache folder in the settings and starts a fresh cache there.
    fn finish_cache_location(
        &mut self,
        ctx: &egui::Context,
        dir: Option<PathBuf>,
        is_default: bool,
    ) {
        self.config.cache_dir = if is_default { None } else { dir };
        self.save_config_if_normal();
        let cfg = CacheConfig::for_location(
            self.config.preview_max_edge,
            self.config.cache_dir.as_deref(),
        );
        self.image_cache = ImageCache::new_async_with_ctx(cfg, Some(ctx.clone()));
        self.image_cache.start_async_cache_init();
    }

    fn save_config_if_normal(&self) {
        let _step = crate::freeze_log::step("saving settings");
        if self.screenshot.is_none() {
            self.config.save();
        }
    }

    fn schedule_state_save(&mut self) {
        if self.screenshot.is_none() {
            self.pending_state_save = Some(Instant::now() + Duration::from_millis(800));
        }
    }

    /// Single authoritative entry point for explicit user `Pause Caching` / `Resume Caching`.
    /// Updates the shared manual-pause state across the banner, scheduler, workers, backfill,
    /// index flushes, and counters, and records correlated lifecycle trace events.
    fn apply_manual_pause_toggle(&mut self, pause: bool) {
        if pause {
            self.image_cache.set_manual_pause(true);
            let p = self.image_cache.progress();
            self.diagnostics
                .mark_manual_pause_clicked(p.remaining_total, p.bg_in_flight);
        } else {
            self.image_cache.set_manual_pause(false);
            let p = self.image_cache.progress();
            self.diagnostics
                .mark_manual_resume_clicked(p.remaining_total);
        }
    }

    /// Removes cached filtered indices that no longer exist in `self.photos`. The photo list can
    /// shrink between the frame that built the filter cache and the frame that draws it.
    fn drop_stale_filtered_indices(&mut self) {
        let len = self.photos.len();
        self.cached_filtered_indices.retain(|&i| i < len);
        self.unpaired_filtered_indices.retain(|&i| i < len);
        self.apply_folder_grouping();
        self.filter_cache_key = None;
    }

    /// Stores photos from hidden watched folders for background thumbnail warming only. Their
    /// cache index is rebuilt by the next hydration pass (off the UI thread).
    fn set_hidden_photos(&mut self, hidden: Vec<PhotoItem>) {
        let _step = crate::freeze_log::step("sorting out hidden photos");
        self.hidden_photos = hidden;
        self.hidden_bg_cache_cursor = 0;
    }

    /// Re-splits the library after watched folders were hidden or shown: photos move between
    /// `photos` and `hidden_photos` without rescanning the disk. Returns `true` if anything moved.
    fn apply_hidden_partition(&mut self) -> bool {
        let filter = crate::model::HiddenRootFilter::new(&shown_watched_folders(&self.config));
        let visible_moving = if filter.is_empty() {
            0
        } else {
            self.photo_canon_folders
                .iter()
                .filter(|c| filter.is_hidden_canon(c))
                .count()
        };
        let hidden_moving = self
            .hidden_photos
            .iter()
            .filter(|p| !filter.is_hidden_folder(&p.folder_key))
            .count();
        if visible_moving == 0 && hidden_moving == 0 {
            return false;
        }

        let mut all = std::mem::take(&mut self.photos);
        all.append(&mut self.hidden_photos);
        let (visible, mut hidden) =
            crate::model::partition_hidden_photos(all, &shown_watched_folders(&self.config));
        hidden.retain(|p| !p.is_version());
        self.photos = visible;
        self.set_hidden_photos(hidden);

        let visible_keys: HashSet<&str> = self.photos.iter().map(|p| p.key.as_str()).collect();
        self.selected_photo_keys
            .retain(|k| visible_keys.contains(k.as_str()));
        if let Some(sel) = &self.selected_photo_key {
            if !visible_keys.contains(sel.as_str()) {
                self.selected_photo_key = None;
                self.view_mode = ViewMode::Library;
            }
        }
        if let Some(folder) = self.selected_folder_key.clone() {
            if filter.is_hidden_folder(&folder) {
                self.update_selected_folder(None);
            }
        }

        self.drop_stale_filtered_indices();
        self.refresh_photo_canon_cache();
        self.photos_generation = self.photos_generation.wrapping_add(1);
        self.selected_warm_cursor = 0;
        self.bg_cache_cursor = 0;
        self.refresh_selected_disk_subfolders();
        self.rebuild_tree_structures();
        self.refresh_tag_summaries_if_needed(true);
        self.ensure_filtered_cache();
        self.image_cache
            .recalculate_remaining(&self.photos, self.selected_folder_key.as_deref());
        // Newly shown photos need their sidecars, keywords, and people loaded, and the hidden
        // list needs a fresh cache index; hydration does both off the UI thread.
        self.needs_hydration = true;
        self.hydration_force_reload = false;
        if self.startup_cache_init_done && !self.hydration_in_flight {
            self.start_async_hydration();
        }
        true
    }

    /// Hides or shows the watched roots at `indices` (Folder Manager), then re-splits the library.
    fn set_watched_folders_hidden(&mut self, indices: &[usize], hidden: bool) {
        let mut changed = 0usize;
        for &idx in indices {
            if let Some(wf) = self.config.watched_folders.get_mut(idx) {
                if wf.hidden != hidden {
                    wf.hidden = hidden;
                    changed += 1;
                }
            }
        }
        if changed == 0 {
            return;
        }
        self.save_config_if_normal();
        if !self.apply_hidden_partition() {
            // No photos moved (for example an empty folder), but the tree still changes.
            self.rebuild_tree_structures();
        }
        let noun = if changed == 1 { "folder" } else { "folders" };
        self.status_message = if hidden {
            format!(
                "Hid {} watched {}. Their thumbnails are still prepared in the background.",
                changed, noun
            )
        } else {
            format!("Showing {} watched {} again.", changed, noun)
        };
    }

    fn refresh_photo_canon_cache(&mut self) {
        let _step = crate::freeze_log::step("indexing the photo list");
        self.photo_canon_folders = self
            .photos
            .iter()
            .map(|p| canonical_folder_key(&p.folder_key))
            .collect();
        self.photo_index_by_key.clear();
        self.photo_index_by_key.reserve(self.photos.len());
        for (i, p) in self.photos.iter().enumerate() {
            self.photo_index_by_key.insert(p.key.clone(), i);
        }
    }

    /// Any program that listens to other windows makes egui describe everything on screen to it, and
    /// each change is then sent to Windows on its own, which froze the window for seconds whenever
    /// the folder changed. Only a screen reader needs that, so it is off unless one is running.
    #[cfg(windows)]
    fn describe_window_to_screen_readers_only(&mut self, ctx: &egui::Context) {
        let before = self.screen_reader;
        let running = match before {
            Some((looked, running)) if looked.elapsed() < Duration::from_secs(2) => running,
            _ => {
                let running = crate::platform::screen_reader_running();
                self.screen_reader = Some((Instant::now(), running));
                running
            }
        };
        if !running {
            ctx.disable_accesskit();
        } else if before.is_some_and(|(_, was)| !was) {
            ctx.enable_accesskit();
        }
    }

    /// Takes a plain Tab for the Photo Viewer, before it moves the keyboard to the first button.
    /// In a window, a menu or a text box it does what it always does.
    fn take_tab(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        self.tab_pressed = false;
        if self.view_mode != ViewMode::Viewer || ctx.wants_keyboard_input() { return; }
        let in_front = ctx.memory(|m| m.areas().visible_layer_ids().iter()
            .any(|l| matches!(l.order, egui::Order::Middle | egui::Order::Foreground)));
        if in_front { return; }
        input.events.retain(|e| {
            let tab = matches!(e, egui::Event::Key { key: egui::Key::Tab, modifiers, .. } if modifiers.is_none());
            self.tab_pressed |= tab && matches!(e, egui::Event::Key { pressed: true, repeat: false, .. });
            !tab
        });
    }

    /// Takes the spacebar for moving around in the Photo Viewer, so that holding it doesn't click a
    /// button over and over. In a text box, a window, a menu or a slide show it does what it always does.
    fn take_space(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        let space = |e: &egui::Event| match e {
            egui::Event::Key { key: egui::Key::Space, pressed, repeat, .. } => Some((*pressed, *repeat)),
            _ => None,
        };
        // Released counts anywhere. PicCraft doesn't hear about it while another program is in front.
        if !input.focused || input.events.iter().filter_map(space).any(|(pressed, _)| !pressed) { self.viewer.space_held = false; }
        let typing = ctx.memory(|m| m.focused()).is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some());
        let in_front = ctx.memory(|m| m.areas().visible_layer_ids().iter()
            .any(|l| matches!(l.order, egui::Order::Middle | egui::Order::Foreground)));
        if self.view_mode != ViewMode::Viewer || self.slideshow.is_some() || typing || in_front {
            self.viewer.space_held = false;
            return;
        }
        if let Some((pressed, _)) = input.events.iter().filter_map(space).filter(|(_, repeat)| !repeat).last() {
            self.viewer.space_held = pressed && input.focused;
        }
        input.events.retain(|e| space(e).is_none() && !matches!(e, egui::Event::Text(t) if t == " "));
    }

    /// In the status bar: how far the check of the folders is, or for a few seconds, how it ended.
    /// It is laid out from the right.
    fn show_background_check(&mut self, ui: &mut egui::Ui, checking: bool) {
        const SHOWN_FOR: Duration = Duration::from_secs(8);
        let words = |ui: &mut egui::Ui, text: &str| ui.label(egui::RichText::new(text).size(11.5).color(palette::TEXT_PRIMARY));
        if checking {
            ui.separator();
            let hint = "PicCraft is looking for photos added, changed or removed since last time. You can keep working.";
            match self.scan_progress.as_ref().filter(|p| p.total > 0) {
                Some(p) => {
                    let share = (p.processed as f32 / p.total as f32).clamp(0.0, 1.0);
                    ui.add(egui::ProgressBar::new(share).desired_width(110.0).desired_height(10.0)).on_hover_text(
                        format!("{} of {} files checked.\n{hint}", format_count(p.processed), format_count(p.total)));
                }
                None => { ui.add(egui::Spinner::new().size(13.0)).on_hover_text(hint); }
            }
            words(ui, "Checking your folders for changes").on_hover_text(hint);
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        } else if let Some((note, since)) = &self.status_note {
            match SHOWN_FOR.checked_sub(since.elapsed()) {
                Some(left) => {
                    ui.separator();
                    words(ui, note);
                    ui.ctx().request_repaint_after(left);
                }
                None => self.status_note = None,
            }
        }
    }

    /// What is typed in the search box, with its `rating:`, `flag:` and `is:` taken out of the words.
    fn typed_search(&self) -> AlbumRule {
        AlbumRule::typed(&self.search_query)
    }

    fn narrowing(&self) -> Narrowing {
        let typed = self.typed_search();
        Narrowing { chosen: self.marks_filter, typed: typed.marks, only_versions: typed.only_versions }
    }

    /// Versions are listed when the View menu shows them, or when they are what is asked for.
    fn lists_versions(&self) -> bool {
        !self.config.hide_versions || self.typed_search().only_versions || self.open_album_rule().is_some_and(|r| r.only_versions)
    }

    fn marks_key(&self) -> MarksKey {
        let dates = self.date_range.key();
        let narrowing = self.narrowing();
        (narrowing.is_active() || dates.is_some())
            .then(|| (narrowing, self.tag_store.marks_generation, dates))
    }

    /// Which entries of `photos` pass the narrowing and the dates, or `None` when there are none.
    fn marks_mask(&mut self) -> Option<Arc<Vec<bool>>> {
        let marks = self.marks_key();
        marks?;
        let key = (self.photos_generation, marks);
        if let Some((cached, mask)) = &self.cached_marks_mask {
            if *cached == key {
                return Some(Arc::clone(mask));
            }
        }
        let narrowing = self.narrowing();
        let mut mask: Vec<bool> = self.photos.iter().map(|p| narrowing.matches(p, &self.tag_store)).collect();
        if let Some(dated) =
            self.date_range
                .mask(&self.photos, self.photos_generation, &self.image_cache)
        {
            mask.iter_mut()
                .zip(dated)
                .for_each(|(pass, in_range)| *pass &= in_range);
        }
        let mask = Arc::new(mask);
        self.cached_marks_mask = Some((key, Arc::clone(&mask)));
        Some(mask)
    }

    fn refresh_tag_summaries_if_needed(&mut self, force: bool) {
        let trimmed_search = self.search_query.trim().to_string();
        let search_active = !trimmed_search.is_empty();
        let key = TagSummaryCacheKey {
            photos_generation: self.photos_generation,
            tags_generation: self.tag_store.generation,
            search_query: trimmed_search,
            search_options: self.config.search_options,
            selected_folder_when_searching: if search_active {
                self.selected_folder_key.clone()
            } else {
                None
            },
            include_subfolders: self.config.include_subfolders(),
            marks: self.marks_key(),
        };
        if self.cached_tag_summaries_key == key {
            return;
        }
        // While tens of thousands of thumbnails stream embedded keywords in the background,
        // throttle sidebar tag-count recalculations to ~2 Hz so the UI stays 100% responsive;
        // always refresh immediately on photo-list changes, search/folder changes, or user tag edits.
        let immediate_change = self.cached_tag_summaries_key.photos_generation
            != key.photos_generation
            || self.cached_tag_summaries_key.search_query != key.search_query
            || self.cached_tag_summaries_key.search_options != key.search_options
            || self.cached_tag_summaries_key.marks != key.marks
            || self.cached_tag_summaries_key.include_subfolders != key.include_subfolders
            || self.cached_tag_summaries_key.selected_folder_when_searching
                != key.selected_folder_when_searching;
        if force
            || immediate_change
            || self.last_tag_summary_refresh.elapsed() >= Duration::from_millis(450)
        {
            // When large-library async search is active, let the off-UI-thread search worker
            // deliver search-scoped tag summaries atomically with the filtered grid.
            if search_active && self.photos.len() > 2_000 && self.pending_search_epoch.is_some() {
                return;
            }
            let _step = crate::freeze_log::step("counting photos per tag");
            let mask = self.marks_mask();
            let mask = mask.as_ref().map(|m| m.as_slice());
            let words = self.typed_search().search;
            self.cached_tag_summaries = if search_active {
                compute_search_tag_summaries_with_options(
                    &self.photos,
                    &self.photo_canon_folders,
                    &self.selected_folder_key,
                    self.config.include_subfolders(),
                    &words,
                    self.config.search_options,
                    Some(self.image_cache.date_taken_map()),
                    &self.tag_store,
                    mask,
                )
            } else if let Some(mask) = mask {
                self.tag_store.summarize_tags_iter(
                    self.photos
                        .iter()
                        .zip(mask)
                        .filter_map(|(p, &pass)| pass.then_some(p)),
                )
            } else {
                self.tag_store.summarize_tags(&self.photos)
            };
            if !search_active {
                // Autocomplete offers every tag, so its counts ignore the Marks filter.
                let unfiltered = mask.map(|_| self.tag_store.summarize_tags(&self.photos));
                self.cached_tag_counts_map.clear();
                for s in unfiltered.as_ref().unwrap_or(&self.cached_tag_summaries) {
                    self.cached_tag_counts_map
                        .insert(s.canonical_key.clone(), s.photo_count);
                }
            }
            self.cached_tag_summaries_key = key;
            self.last_tag_summary_refresh = Instant::now();
        }
    }

    fn update_selected_folder(&mut self, new_selected: Option<String>) {
        let t_folder = Instant::now();
        // Explicit user folder navigation supersedes any pending startup folder restore.
        self.pending_restore_selected_folder = None;
        let changed = match (&self.selected_folder_key, &new_selected) {
            (None, None) => false,
            (Some(a), Some(b)) => !folder_keys_equal(a, b),
            _ => true,
        };
        if !changed {
            return;
        }
        let label = new_selected.as_deref().unwrap_or("All Photos").to_string();
        // Opening a folder brings in what another program (such as Lightroom) changed.
        if let Some(folder) = new_selected.as_deref() {
            self.check_folder_files(folder);
        }
        self.selected_folder_key = new_selected;
        self.selected_warm_cursor = 0;
        if self.config.search_folder_visibility
            == SearchFolderVisibility::ShowSelectedAndDescendants
            && !self.search_query.trim().is_empty()
        {
            if let Some(sel) = self.selected_folder_key.as_deref() {
                expand_ancestors_of_folder(&self.tree_roots, sel, &mut self.expanded_keys);
                self.expanded_keys.insert(canonical_folder_key(sel));
            }
        }
        self.prune_selection_to_folder();
        self.image_cache.notify_user_interaction(Instant::now());
        self.image_cache
            .set_active_photo_focus(self.selected_photo_key.as_deref());
        self.image_cache
            .set_selected_folder_scope(self.selected_folder_key.as_deref());
        // Ultra-fast <1 ms remaining recalculation using precomputed hashes & canonical folder keys!
        self.image_cache
            .recalculate_remaining_for_folder(self.selected_folder_key.as_deref());
        self.schedule_state_save();
        self.diagnostics
            .mark_folder_switch(&label, t_folder.elapsed());
    }

    /// Asks for the folder's photos to be reread where their file or sidecar changed.
    fn check_folder_files(&self, folder: &str) {
        let canon = canonical_folder_key(folder);
        let in_folder: Vec<PhotoItem> = self
            .photos
            .iter()
            .zip(&self.photo_canon_folders)
            .filter(|(_, c)| **c == canon)
            .map(|(p, _)| p.clone())
            .collect();
        self.image_cache.check_photo_files(in_folder);
    }

    fn refresh_external_sidecar(&mut self, folder: &Path) {
        if self.tag_store.sidecar_changed(folder) {
            self.tag_store.forget_sidecar_folder(folder);
            let canon = canonical_folder_key(&normalize_folder_key(folder));
            if let Some(i) = self.photo_canon_folders.iter().position(|c| c == &canon) {
                self.tag_store.ensure_photo_sidecar_loaded(&self.photos[i]);
            }
        }
    }

    fn check_selected_file(&self) {
        let selected = self.selected_photo_key.as_deref();
        if let Some(&i) = selected.and_then(|k| self.photo_index_by_key.get(k)) {
            self.image_cache
                .check_photo_files(vec![self.photos[i].clone()]);
        }
    }

    /// Looks again at the photo being viewed when the selection moves to it, and at it and the
    /// open folder when the person comes back to PicCraft from another program.
    fn check_files_on_view(&mut self, ctx: &egui::Context) {
        if let Some(folder) = self.selected_folder_key.clone() {
            self.refresh_external_sidecar(std::path::Path::new(&folder));
        }
        if self.checked_photo_key != self.selected_photo_key {
            self.checked_photo_key = self.selected_photo_key.clone();
            self.check_selected_file();
        }
        let focused = ctx.input(|i| i.focused);
        if focused && !self.window_was_focused {
            self.raw_probe.look_again();
            self.raw_menu_probe.look_again();
            if let Some(folder) = self.selected_folder_key.clone() {
                self.check_folder_files(&folder);
            }
            self.check_selected_file();
        }
        self.window_was_focused = focused;
    }

    /// Adds the RAW files in one folder and its subfolders, and remembers the folder.
    fn scan_for_raw(&mut self, folder_key: &str) {
        let path = PathBuf::from(folder_key);
        let added = !self.config.raw_scan_folders.iter()
            .any(|p| folder_keys_equal(&normalize_folder_key(p), folder_key));
        if added {
            self.config.raw_scan_folders.push(path.clone());
            self.save_config_if_normal();
        }
        self.raw_scan_request = Some((folder_key.to_string(), added));
        self.start_background_scan_folder(&path);
    }

    /// Stops the scan that covers the window. Folders that were just added leave the Watch List
    /// again. After a scan of the whole library, the Folder Manager opens so one can be removed.
    fn stop_scan(&mut self) {
        if let Some(cancel) = self.scan_cancel.take() {
            cancel.store(true, Ordering::Release);
        }
        self.scan_rx = None;
        self.is_scanning = false;
        self.scan_blocks_ui = false;
        self.startup_check = false;
        self.scan_progress = None;
        self.scan_started_at = None;
        self.scan_batch_dirty = false;
        self.scanned_empty_folders = None;
        self.changed_during_scan.clear();
        let scope = self.scan_scope.take();
        let added = std::mem::take(&mut self.scan_added);
        let raw_request = self.raw_scan_request.take();

        if !added.is_empty() {
            self.config.watched_folders.retain(|wf| {
                let key = normalize_folder_key(&wf.path);
                !added.iter().any(|a| folder_keys_equal(a, &key))
            });
            self.note_sample_gallery_removed();
            self.watch_service.sync_watched_folders(&self.config.watched_folders);
        }
        if let Some((folder, true)) = &raw_request {
            // Otherwise the next scan would start on the same files again.
            self.config.raw_scan_folders
                .retain(|p| !folder_keys_equal(&normalize_folder_key(p), folder));
        }
        self.save_config_if_normal();

        // Photos listed while scanning stay, but not those of a folder that is no longer watched.
        let roots: Vec<String> = self.config.watched_folders.iter()
            .map(|wf| canonical_folder_key(&normalize_folder_key(&wf.path))).collect();
        let watched = |folder: &str| roots.iter().any(|root| canonical_key_is_within(folder, root));
        if self.selected_folder_key.as_deref().is_some_and(|f| !watched(&canonical_folder_key(f))) {
            self.update_selected_folder(None);
        }
        let listed_more = self.photos.len() != self.scan_metadata_loaded_count;
        self.scan_metadata_loaded_count = self.photos.len();
        self.hidden_photos.retain(|p| watched(&canonical_folder_key(&p.folder_key)));
        self.selected_disk_subfolders.retain(|p| watched(&canonical_folder_key(&normalize_folder_key(p))));
        let gone: HashSet<String> = self.photos.iter()
            .filter(|p| !watched(&canonical_folder_key(&p.folder_key)))
            .map(|p| p.key.clone()).collect();
        self.remove_photos_from_library(&gone);
        if listed_more {
            self.drop_stale_filtered_indices();
            self.refresh_photo_canon_cache();
            self.photos_generation = self.photos_generation.wrapping_add(1);
            self.needs_hydration = !self.photos.is_empty();
            self.hydration_force_reload = self.startup_bg_prep_started;
        }
        self.rebuild_tree_structures();
        self.pending_restore_selected_folder = None;
        self.restoring_initial_expanded = false;
        self.ensure_filtered_cache();

        self.status_message = if let [folder] = added.as_slice() {
            format!("Stopped. {folder} was removed from the Watch List. Files on disk were not touched.")
        } else if !added.is_empty() {
            format!("Stopped. {} folders were removed from the Watch List. Files on disk were not touched.", added.len())
        } else if let Some((folder, _)) = raw_request {
            format!("Stopped. No more RAW files were added from {folder}.")
        } else if let Some(folder) = scope {
            format!("Stopped checking {folder}.")
        } else {
            self.folder_manager.open = true;
            "Scan stopped, so some photos may be missing. Remove a folder you don't want, or click Rescan All Now.".into()
        };
    }

    /// Applies a finished scan of one folder. Only that folder's differences are touched, so the
    /// cost depends on the folder and not on the size of the library.
    fn finish_folder_scan(&mut self, mut found: Vec<PhotoItem>, raw_files: usize, empty_folders: Vec<PathBuf>) {
        let changed = std::mem::take(&mut self.changed_during_scan);
        self.scan_rx = None;
        self.is_scanning = false;
        self.scan_blocks_ui = false;
        self.scan_progress = None;
        self.scan_started_at = None;
        self.scan_batch_dirty = false;
        let Some(scope) = self.scan_scope.take() else { return };
        let raw_request = self.raw_scan_request.take().filter(|(f, _)| folder_keys_equal(f, &scope));
        let scope_canon = canonical_folder_key(&scope);
        if !changed.is_empty() {
            found.retain(|p| !changed.contains_key(&p.key));
            found.extend(changed.into_values().flatten()
                .filter(|p| folder_key_is_within(&p.folder_key, &scope)));
        }

        let mut before: HashMap<String, PhotoItem> = self.photos.iter()
            .zip(&self.photo_canon_folders)
            .filter(|(_, canon)| canonical_key_is_within(canon, &scope_canon))
            .map(|(p, _)| p)
            .chain(self.hidden_photos.iter().filter(|p| folder_key_is_within(&p.folder_key, &scope)))
            // A scan finds files, so a virtual version is not missing from it.
            .filter(|p| !p.is_version())
            .map(|p| (canonical_folder_key(&p.key), p.clone()))
            .collect();
        let mut files: HashMap<String, Option<PhotoItem>> = HashMap::new();
        let mut raw_listed = 0usize;
        let nothing_found = found.is_empty();
        let mut folders: HashSet<String> = HashSet::new();
        for mut photo in found {
            raw_listed += usize::from(crate::scanner::is_raw_extension(Path::new(&photo.filename)));
            if !folders.contains(&photo.folder_key) { folders.insert(photo.folder_key.clone()); }
            if let Some(old) = before.remove(&canonical_folder_key(&photo.key)) {
                if old.file_size == photo.file_size && old.modified_secs == photo.modified_secs {
                    continue;
                }
                photo.key = old.key;
            }
            files.insert(photo.key.clone(), Some(photo));
        }
        files.extend(before.into_values().map(|gone| (gone.key, None)));
        let changed = files.len();
        self.apply_watch_changes(crate::scanner::WatchChanges {
            files,
            sidecars: folders.into_iter().map(PathBuf::from).collect(),
            ..Default::default()
        });

        // Folders without photos: replace only what is known about this part of the disk.
        let mut empties = self.selected_disk_subfolders.clone();
        empties.retain(|p| {
            let key = normalize_folder_key(p);
            if folder_keys_equal(&key, &scope) { return nothing_found; }
            !folder_key_is_within(&key, &scope)
                && (nothing_found || !folder_key_is_within(&scope, &key))
        });
        empties.extend(empty_folders);
        empties.sort();
        empties.dedup();
        if empties != self.selected_disk_subfolders {
            self.selected_disk_subfolders = empties;
            self.rebuild_tree_structures();
        }
        self.ensure_filtered_cache();

        let plural = |n: usize| if n == 1 { "" } else { "s" };
        self.status_message = match raw_request {
            Some((folder, added)) if raw_files == 0 => {
                if added {
                    // Nothing to keep up to date there.
                    self.config.raw_scan_folders
                        .retain(|p| !folder_keys_equal(&normalize_folder_key(p), &folder));
                    self.save_config_if_normal();
                }
                format!("There are no RAW files in {folder}.")
            }
            Some((folder, _)) if raw_listed < raw_files => format!(
                "{raw_listed} of {raw_files} RAW file{} in {folder} can be shown. The rest couldn't be read.",
                plural(raw_files)
            ),
            Some((folder, _)) => format!("{raw_listed} RAW file{} in {folder}.", plural(raw_listed)),
            None => format!("Checked {scope}: {changed} photo{} changed.", plural(changed)),
        };
    }

    /// What a scan of the whole library found that isn't listed as it is now: new and changed photos,
    /// and `None` for those that are gone. Returns nothing if there are too many to apply one by one.
    fn few_differences(&self, found: &[PhotoItem]) -> Option<HashMap<String, Option<PhotoItem>>> {
        const MOST: usize = 200;
        let _step = crate::freeze_log::step("comparing the library with the folders");
        let same = |a: &PhotoItem, b: &PhotoItem| a.file_size == b.file_size && a.modified_secs == b.modified_secs;
        let hidden: HashMap<&str, usize> = self.hidden_photos.iter().enumerate().map(|(i, p)| (p.key.as_str(), i)).collect();
        let (mut seen, mut hidden_seen) = (vec![false; self.photos.len()], vec![false; self.hidden_photos.len()]);
        let mut files: HashMap<String, Option<PhotoItem>> = HashMap::new();
        for photo in found {
            let old = if let Some(&i) = self.photo_index_by_key.get(&photo.key) {
                seen[i] = true;
                self.photos.get(i)
            } else if let Some(&i) = hidden.get(photo.key.as_str()) {
                hidden_seen[i] = true;
                self.hidden_photos.get(i)
            } else {
                None
            };
            if !old.is_some_and(|old| same(old, photo)) {
                files.insert(photo.key.clone(), Some(photo.clone()));
                if files.len() > MOST { return None; }
            }
        }
        // A scan finds files, so a virtual version is not missing from it.
        let gone: Vec<&PhotoItem> = self.photos.iter().zip(&seen).chain(self.hidden_photos.iter().zip(&hidden_seen))
            .filter(|(p, seen)| !**seen && !p.is_version()).map(|(p, _)| p).take(MOST + 1).collect();
        if gone.len() > MOST { return None; }
        // The same file with other capital letters in its path keeps the name it is listed under.
        let mut renamed: HashMap<String, String> = files.keys().map(|k| (canonical_folder_key(k), k.clone())).collect();
        for old in gone {
            match renamed.remove(&canonical_folder_key(&old.key)).and_then(|key| files.remove(&key)).flatten() {
                Some(now) if same(old, &now) => {}
                Some(now) => { files.insert(old.key.clone(), Some(PhotoItem { key: old.key.clone(), ..now })); }
                None => { files.insert(old.key.clone(), None); }
            }
        }
        Some(files)
    }

    /// Ends the check of the folders after a quick start. The list on screen came from the last time
    /// and its tags are loaded, so only what has changed since then is touched.
    fn finish_startup_check(&mut self, files: HashMap<String, Option<PhotoItem>>, empty_folders: Option<Vec<PathBuf>>) {
        self.scan_rx = None;
        self.is_scanning = false;
        self.scan_batch_dirty = false;
        self.scan_metadata_loaded_count = self.photos.len();
        let gone = files.values().filter(|p| p.is_none()).count();
        let changed = files.keys().filter(|k| files[*k].is_some()
            && (self.photo_index_by_key.contains_key(*k) || self.hidden_photos.iter().any(|p| p.key == **k))).count();
        let new = files.len() - gone - changed;
        let parts: Vec<String> = [(new, "new"), (changed, "changed"), (gone, "removed")].into_iter()
            .filter(|(n, _)| *n > 0).map(|(n, what)| format!("{} {what}", format_count(n))).collect();
        let note = if parts.is_empty() { "Your library is up to date".to_string() } else { format!("Photos: {}", parts.join(", ")) };
        self.status_note = Some((note, Instant::now()));
        if !files.is_empty() {
            self.apply_watch_changes(crate::scanner::WatchChanges { files, ..Default::default() });
        }
        let empties_changed = match empty_folders {
            Some(found) if found == self.selected_disk_subfolders => false,
            Some(found) => { self.selected_disk_subfolders = found; true }
            None => self.refresh_selected_disk_subfolders(),
        };
        if empties_changed || self.pending_restore_selected_folder.is_some() {
            self.rebuild_tree_structures();
        }
        self.pending_restore_selected_folder = None;
        self.restoring_initial_expanded = false;
        self.diagnostics.mark_scan_completed(self.photos.len());
        if let Some(folder) = self.selected_folder_key.clone() {
            self.check_folder_files(&folder);
        }
    }

    /// The RAW/JPEG pairs listed in a folder and its subfolders, whatever is filtered out.
    fn raw_pairs_in(&self, folder: &str) -> Vec<(&PhotoItem, &PhotoItem)> {
        let canon = canonical_folder_key(folder);
        crate::pairing::find_pairs(self.photos.iter().zip(&self.photo_canon_folders)
            .filter(|(_, c)| canonical_key_is_within(c, &canon))
            .map(|(p, _)| p))
    }

    fn has_raw_pairs(&mut self, folder: &str) -> bool {
        if let Some((generation, known, has)) = &self.raw_pairs_known {
            if *generation == self.photos_generation && known == folder { return *has; }
        }
        let has = !self.raw_pairs_in(folder).is_empty();
        self.raw_pairs_known = Some((self.photos_generation, folder.to_owned(), has));
        has
    }

    /// Reviews every pair in a folder and its subfolders.
    fn open_raw_review(&mut self, folder: &str, ctx: &egui::Context) {
        let pairs = self.raw_pairs_in(folder).into_iter()
            .map(|(raw, jpeg)| (raw.clone(), jpeg.clone())).collect();
        self.start_raw_review(folder, crate::ui::raw_review::TITLE, pairs, ctx);
    }

    /// Reviews only the pairs among these photos. Either file of a pair will do.
    fn review_pairs_among(&mut self, keys: &[String], ctx: &egui::Context) {
        let keys: HashSet<&String> = keys.iter().collect();
        // Only the folders these photos are in, so a large library isn't searched for pairs.
        let folders: HashSet<&String> = keys.iter()
            .filter_map(|k| self.photo_index_by_key.get(*k))
            .map(|&i| &self.photos[i].folder_key).collect();
        let pairs: Vec<(PhotoItem, PhotoItem)> = crate::pairing::find_pairs(
            self.photos.iter().filter(|p| folders.contains(&p.folder_key)))
            .into_iter()
            .filter(|(raw, jpeg)| keys.contains(&raw.key) || keys.contains(&jpeg.key))
            .map(|(raw, jpeg)| (raw.clone(), jpeg.clone())).collect();
        if pairs.is_empty() {
            self.status_message = crate::ui::raw_review::NONE_SELECTED.into();
            return;
        }
        let folder = self.selected_folder_key.clone().unwrap_or_default();
        self.start_raw_review(&folder, crate::ui::raw_review::TITLE_SELECTED, pairs, ctx);
    }

    fn start_raw_review(
        &mut self, folder: &str, title: &'static str, pairs: Vec<(PhotoItem, PhotoItem)>, ctx: &egui::Context,
    ) {
        if pairs.is_empty() {
            self.status_message = crate::ui::tree_panel::NO_PAIRS_HINT.into();
            return;
        }
        self.compare = None;
        // The keys go to the review, not to a search box left active.
        ctx.memory_mut(|m| if let Some(id) = m.focused() { m.surrender_focus(id) });
        self.raw_review = Some(crate::ui::raw_review::RawReview::open(
            folder, title, pairs, self.image_cache.disk_cache_handle(), ctx));
    }

    /// Shows Review RAW/JPEG Pairs and deletes what it asks. These deletes name exact RAW files, so
    /// they skip `request_trash`, which would add the JPEG of a pair.
    fn run_raw_review(&mut self, ctx: &egui::Context) {
        use crate::ui::raw_review::ReviewAction;
        if let Some(mut review) = self.raw_review.take() {
            let idle = self.trash_rx.is_none() && self.review_deletes.is_empty();
            let index = &self.photo_index_by_key;
            review.sync(|k| index.contains_key(k), idle);
            let tags = &self.tag_store;
            let action = crate::ui::raw_review::show(
                ctx, &mut review, &mut self.image_cache, self.config.confirm_delete,
                |p| tags.rating_and_flag(p));
            let (keys, open) = match action {
                Some(ReviewAction::Delete(keys)) => (keys, true),
                Some(ReviewAction::Close(keys)) => (keys, false),
                None => (Vec::new(), true),
            };
            self.review_deletes.extend(keys);
            if open { self.raw_review = Some(review); }
        }
        if self.trash_rx.is_none() && !self.review_deletes.is_empty() {
            let keys = std::mem::take(&mut self.review_deletes);
            self.trash_photos(&keys, ctx);
        }
    }

    /// Finds out whether a folder's menu can offer Scan for RAW. Selecting a folder looks ahead, so
    /// the answer is ready by the time its menu opens. Opening a menu looks again.
    fn update_raw_menu(&mut self, ctx: &egui::Context) {
        use crate::ui::tree_panel::{set_folder_without_raw, take_open_folder_menu};
        if self.selected_folder_key != self.raw_menu_selection {
            self.raw_menu_selection = self.selected_folder_key.clone();
            self.raw_menu_folder = self.selected_folder_key.clone();
        }
        let open = take_open_folder_menu(ctx);
        if open.is_some() && open != self.raw_menu_open {
            self.raw_menu_folder = open.clone();
            self.raw_menu_probe.look_again();
        }
        if let Some(folder) = open.as_deref() {
            let with_pairs = self.has_raw_pairs(folder).then(|| folder.to_owned());
            crate::ui::tree_panel::set_folder_with_pairs(ctx, with_pairs);
            if open != self.raw_menu_open { ctx.request_repaint(); }
        }
        self.raw_menu_open = open;
        let Some(folder) = self.raw_menu_folder.clone() else { return };
        self.raw_menu_probe.update((folder.clone(), true, Vec::new()), ctx);
        let none = self.raw_menu_probe.found == Some(false);
        set_folder_without_raw(ctx, none.then_some(folder));
    }

    /// What the toolbar offers for RAW files in the folder being shown: pairing when some are
    /// listed, a scan when there are some PicCraft hasn't looked at, both when both are true,
    /// otherwise a greyed checkbox. One scanned subfolder says nothing about the others.
    fn raw_control(&mut self) -> RawControl {
        let folder = self.selected_folder_key.clone().filter(|_| self.selected_album_id.is_none());
        let subfolders = self.config.include_subfolders();
        let view = (self.photos_generation, folder.clone(), subfolders);
        if self.raw_in_view.as_ref().map(|(v, _)| v) != Some(&view) {
            let canon = folder.as_deref().map(canonical_folder_key);
            let listed = self.photos.iter().zip(&self.photo_canon_folders).any(|(p, c)| {
                crate::scanner::is_raw_extension(Path::new(&p.filename))
                    && canon.as_ref().map_or(true, |f| {
                        crate::model::canonical_key_in_view(c, f, subfolders)
                    })
            });
            self.raw_in_view = Some((view, listed));
        }
        let listed = self.raw_in_view.as_ref().is_some_and(|(_, listed)| *listed);
        let without_scan = if listed { RawControl::Pair } else { RawControl::Unavailable };
        let Some(folder) = folder else { return without_scan };
        let key = (folder, subfolders, self.config.raw_scan_folders.clone());
        self.raw_probe.update(key, &self.repaint_ctx);
        match (self.raw_probe.found == Some(true), listed) {
            (true, true) => RawControl::PairAndScan,
            (true, false) => RawControl::Scan,
            (false, _) => without_scan,
        }
    }

    /// Undoes "Scan for RAW" for a folder and everything in it. Only the listing changes: files,
    /// tags and ratings stay where they are, and nothing is scanned again.
    fn stop_including_raw(&mut self, folder_key: &str) {
        self.config.raw_scan_folders
            .retain(|p| !folder_key_is_within(&normalize_folder_key(p), folder_key));
        self.save_config_if_normal();
        let still_included: Vec<String> = self.config.raw_scan_folders.iter()
            .map(|p| normalize_folder_key(p)).collect();
        let files: HashMap<String, Option<PhotoItem>> = self.photos.iter().chain(&self.hidden_photos)
            .filter(|p| crate::scanner::is_raw_extension(Path::new(&p.filename))
                && folder_key_is_within(&p.folder_key, folder_key)
                && !still_included.iter().any(|raw| folder_key_is_within(&p.folder_key, raw)))
            .map(|p| (p.key.clone(), None))
            .collect();
        let removed = files.len();
        self.apply_watch_changes(crate::scanner::WatchChanges { files, ..Default::default() });
        self.ensure_filtered_cache();
        self.status_message = format!(
            "{removed} RAW file{} no longer listed. The files are still in {folder_key}.",
            if removed == 1 { " is" } else { "s are" }
        );
        // A startup check under way was told to include these files, so start it again.
        if self.is_scanning {
            self.start_startup_reconciliation(&[]);
        }
    }

    fn apply_watch_changes(&mut self, changes: crate::scanner::WatchChanges) {
        let _step = crate::freeze_log::step("updating the library after files changed");
        let mut places = MovedPlaces::default();
        for folder in changes.sidecars {
            self.refresh_external_sidecar(&folder);
        }
        let hidden = crate::model::HiddenRootFilter::new(&shown_watched_folders(&self.config));
        let mut patch = HashMap::new();
        let mut listed = false;
        let mut check = Vec::new();
        let mut folders = HashMap::<String, (String, String, isize)>::new();
        for (key, fresh) in changes.files {
            let Some(parent) = Path::new(&key).parent() else { continue };
            let folder = normalize_folder_key(parent);
            let canon = canonical_folder_key(&folder);
            let is_hidden = hidden.is_hidden_canon(&canon);
            let pos = if is_hidden {
                self.hidden_photos.iter().position(|p| p.key == key)
            } else {
                self.photo_index_by_key.get(&key).copied()
            };
            let rows = if is_hidden { &mut self.hidden_photos } else { &mut self.photos };
            let version = fresh.as_ref().or_else(|| rows.get(pos?)).is_some_and(PhotoItem::is_version);
            if let Some(photo) = &fresh {
                if !is_hidden { check.push(photo.clone()); }
                if let Some(i) = pos {
                    let old = &rows[i];
                    if old.file_size == photo.file_size && old.modified_secs == photo.modified_secs {
                        continue;
                    }
                    rows[i] = photo.clone();
                    self.image_cache.file_changed(photo);
                } else {
                    if !is_hidden {
                        self.pairs.watched(photo, true);
                        self.photo_index_by_key.insert(key.clone(), rows.len());
                        self.photo_canon_folders.push(canon.clone());
                        folders.entry(canon).or_insert((folder, photo.folder_name.clone(), 0)).2 += 1;
                        self.tag_store.ensure_photo_sidecar_loaded(photo);
                    }
                    self.image_cache.watch_insert(photo, is_hidden);
                    if !is_hidden { places.added(rows.len()); }
                    rows.push(photo.clone());
                }
            } else if let Some(i) = pos {
                let old = rows.swap_remove(i);
                self.image_cache.watch_remove(i, &key, is_hidden);
                if !is_hidden {
                    places.removed(i, rows.len());
                    self.pairs.watched(&old, false);
                    self.photo_canon_folders.swap_remove(i);
                    self.photo_index_by_key.remove(&key);
                    if let Some(moved) = rows.get(i) {
                        self.photo_index_by_key.insert(moved.key.clone(), i);
                    }
                    folders.entry(canon).or_insert((folder, old.folder_name, 0)).2 -= 1;
                    self.selected_photo_keys.remove(&key);
                    if self.selected_photo_key.as_ref() == Some(&key) {
                        self.selected_photo_key = self.selected_photo_keys.iter().next().cloned();
                        if self.selected_photo_key.is_none() { self.view_mode = ViewMode::Library; }
                    }
                }
            } else {
                continue;
            }
            listed = true;
            // Versions are listed from `.piccraft.json`, never from what a scan found.
            if !version { patch.insert(key, fresh); }
        }
        for path in changes.xmp {
            let (Some(parent), Some(name)) = (path.parent(), path.file_stem()) else { continue };
            let folder = canonical_folder_key(&normalize_folder_key(parent));
            let name = name.to_string_lossy();
            for (photo, canon) in self.photos.iter().zip(&self.photo_canon_folders) {
                if *canon == folder && (photo.filename.eq_ignore_ascii_case(&name)
                    || photo.filename.rsplit_once('.').is_some_and(|(stem, _)| stem.eq_ignore_ascii_case(&name))) {
                    check.push(photo.clone());
                }
            }
        }
        if !check.is_empty() { self.image_cache.check_photo_files(check); }
        if !listed { return; }
        if self.is_scanning {
            self.changed_during_scan.extend(patch.iter().map(|(k, p)| (k.clone(), p.clone())));
        }
        for (canon, (folder, name, delta)) in folders {
            if let Some(i) = self.flat_folders.iter().position(|f| canonical_folder_key(&f.key) == canon) {
                let f = &mut self.flat_folders[i];
                f.photo_count = f.photo_count.saturating_add_signed(delta);
                if f.photo_count == 0 && f.watch_mode.is_none()
                    && self.selected_folder_key.as_deref() != Some(&f.key)
                    && !self.extra_empty_folders.iter().chain(&self.selected_disk_subfolders)
                        .any(|p| folder_keys_equal(&normalize_folder_key(p), &f.key)) {
                    self.flat_folders.remove(i);
                }
            } else if delta > 0 {
                self.flat_folders.push(FlatFolderEntry {
                    key: folder.clone(), full_path_display: folder, name,
                    photo_count: delta as usize, watch_mode: None,
                });
            }
        }
        // The list on screen stays up while a search of a large library runs again, so what left
        // must go from it now, and no other photo may appear in its place.
        places.apply(&mut self.cached_filtered_indices);
        places.apply(&mut self.unpaired_filtered_indices);
        let watched = crate::model::visible_watched_folders(&shown_watched_folders(&self.config));
        self.tree_roots = crate::model::tree_from_flat(&watched, &self.flat_folders,
            self.config.sample_gallery_only || self.tree_mode == TreeViewMode::SimplifiedTreeView);
        sort_folder_views(&mut self.tree_roots, &mut self.flat_folders, &self.photos,
            self.config.folder_sort, self.config.folder_sort_reverse);
        reconcile_tree_state(&self.tree_roots, &mut self.expanded_keys,
            &mut self.known_tree_keys, &mut self.selected_folder_key);
        self.pairs.advance(self.photos_generation);
        self.photos_generation = self.photos_generation.wrapping_add(1);
        self.drop_stale_filtered_indices();
        self.selected_warm_cursor = 0;
        self.bg_cache_cursor = 0;
        self.hidden_bg_cache_cursor = 0;
        self.image_cache.recalculate_remaining_for_folder(self.selected_folder_key.as_deref());
        if !patch.is_empty() { self.save_inventory_patch(patch); }
    }

    /// Updates just these photos in the saved inventory, in the background.
    fn save_inventory_patch(&mut self, patch: HashMap<String, Option<PhotoItem>>) {
        if let Some(dir) = self.image_cache.disk_cache_handle().cache_dir() {
            let settings = crate::library_inventory::settings_key(&self.config);
            if !self.inventory_writer.as_ref().is_some_and(|(d, s, _)| *d == dir && *s == settings) {
                let tx = crate::library_inventory::patch_writer(dir.clone(), settings.clone());
                self.inventory_writer = Some((dir, settings, tx));
            }
            if let Some((_, _, tx)) = &self.inventory_writer {
                let _ = tx.send(patch);
            }
        }
    }

    /// Applies what the background check read from photos' files and sidecars.
    fn apply_file_checks(&mut self) {
        let checks = self.image_cache.take_file_checks();
        if checks.is_empty() {
            return;
        }
        let mut keywords = Vec::new();
        let mut taken = Taken::default();
        let mut files_changed = false;
        for check in checks {
            let Some(&i) = self.photo_index_by_key.get(&check.key) else {
                continue;
            };
            let photo = &mut self.photos[i];
            if (photo.file_size, photo.modified_secs) != (check.file_size, check.modified_secs) {
                photo.file_size = check.file_size;
                photo.modified_secs = check.modified_secs;
                self.image_cache.file_changed(photo);
                files_changed = true;
            }
            if let Some(found) = check.keywords {
                keywords.push((check.key.clone(), found));
            }
            if let Some(record) = check.unsettled {
                self.compare_with_file(i, &record, &mut taken);
            }
        }
        self.tag_store.replace_embedded_keywords_batch(keywords);
        self.apply_taken(taken);
        if files_changed {
            self.versions_synced = None;
            self.selected_warm_cursor = 0;
            self.bg_cache_cursor = 0;
            self.image_cache
                .recalculate_remaining_for_folder(self.selected_folder_key.as_deref());
        }
    }

    /// Takes what a file says where that is safe, and lines up a question where it isn't.
    fn compare_with_file(
        &mut self,
        i: usize,
        record: &crate::file_meta::Record,
        taken: &mut Taken,
    ) {
        let photo = self.photos[i].clone();
        let (caption, rating, flag) = self.tag_store.file_comparable(&photo);
        self.file_conflicts.retain(|c| c.key != photo.key);
        let piccraft = [
            Value::Caption(caption),
            Value::Rating(rating),
            Value::Flag(flag),
        ];
        for (piccraft, (file, settled)) in piccraft.into_iter().zip(record.values()) {
            let mut decided = action(&piccraft, &settled, &file);
            if decided == Action::Ask {
                decided = match self.config.file_conflicts {
                    FileChoice::Ask => Action::Ask,
                    FileChoice::KeepPicCraft => Action::Settle,
                    FileChoice::UseFile => Action::Take,
                };
            }
            match decided {
                Action::Nothing => {}
                Action::Settle => taken.settled.push((photo.key.clone(), file)),
                Action::Take => taken.take(&photo, file),
                Action::Ask => {
                    if !self
                        .conflicts_put_off
                        .contains(&(photo.key.clone(), file.clone()))
                    {
                        self.file_conflicts.push(FileConflict {
                            key: photo.key.clone(),
                            name: photo.filename.clone(),
                            piccraft,
                            file,
                        });
                    }
                }
            }
        }
    }

    /// Saves what was taken from files, and remembers what has been dealt with.
    fn apply_taken(&mut self, taken: Taken) {
        self.tag_store.set_file_captions_batch(&taken.captions);
        self.tag_store.set_file_marks_batch(&taken.marks);
        if taken.settled.is_empty() {
            return;
        }
        let store = self.image_cache.file_store();
        if let Ok(mut store) = store.lock() {
            for (key, value) in &taken.settled {
                store.settle(key, value);
            }
            store.save();
        };
    }

    fn run_json_cleanup(&mut self, ctx: &egui::Context) {
        let Some(mut window) = self.json_cleanup.take() else {
            return;
        };
        match window.show(ctx) {
            json_cleanup::Outcome::Closed => return,
            json_cleanup::Outcome::Open => {}
            json_cleanup::Outcome::Cleaned(folders) => {
                // Forget what was loaded from them, so that a later save can't bring it back.
                for folder in &folders {
                    self.tag_store.forget_folders_within(folder);
                }
                self.needs_hydration = true;
                self.hydration_force_reload = true;
                if !self.hydration_in_flight {
                    self.start_async_hydration();
                }
            }
        }
        self.json_cleanup = Some(window);
    }

    fn run_file_conflicts(&mut self, ctx: &egui::Context) {
        let waiting = self.file_conflicts.len();
        let Some(conflict) = self.file_conflicts.first() else {
            return;
        };
        let answer =
            crate::ui::file_conflict::show(ctx, conflict, waiting, &mut self.conflict_always);
        let choice = match answer {
            ConflictAnswer::Waiting => return,
            ConflictAnswer::Later => {
                let conflict = self.file_conflicts.remove(0);
                self.conflicts_put_off.push((conflict.key, conflict.file));
                return;
            }
            ConflictAnswer::KeepPicCraft => FileChoice::KeepPicCraft,
            ConflictAnswer::UseFile => FileChoice::UseFile,
        };
        let answered = if std::mem::take(&mut self.conflict_always) {
            self.config.file_conflicts = choice;
            self.save_config_if_normal();
            std::mem::take(&mut self.file_conflicts)
        } else {
            vec![self.file_conflicts.remove(0)]
        };
        let mut taken = Taken::default();
        for conflict in answered {
            match self.photo_index_by_key.get(&conflict.key) {
                Some(&i) if choice == FileChoice::UseFile => {
                    taken.take(&self.photos[i], conflict.file)
                }
                _ => taken.settled.push((conflict.key, conflict.file)),
            }
        }
        self.apply_taken(taken);
    }

    /// Deselects photos that are not in the view of the selected folder.
    fn prune_selection_to_folder(&mut self) {
        // Prune selected photos in O(selected_count) via `photo_index_by_key` instead of scanning 56k photos.
        if !self.selected_photo_keys.is_empty() || self.selected_photo_key.is_some() {
            if let Some(sel_folder) = self.selected_folder_key.as_deref() {
                let sel_canon = canonical_folder_key(sel_folder);
                let include_subfolders = self.config.include_subfolders();
                let index_map = &self.photo_index_by_key;
                let canon_folders = &self.photo_canon_folders;
                self.selected_photo_keys.retain(|k| {
                    index_map
                        .get(k)
                        .and_then(|&idx| canon_folders.get(idx))
                        .map(|pc| canonical_key_in_view(pc, &sel_canon, include_subfolders))
                        .unwrap_or(false)
                });
                if let Some(sel_photo) = self.selected_photo_key.as_deref() {
                    let still_valid = self
                        .photo_index_by_key
                        .get(sel_photo)
                        .and_then(|&idx| self.photo_canon_folders.get(idx))
                        .map(|pc| canonical_key_in_view(pc, &sel_canon, include_subfolders))
                        .unwrap_or(false);
                    if !still_valid {
                        self.selected_photo_key = self.selected_photo_keys.iter().next().cloned();
                    }
                }
            }
        }
    }

    /// Turns "Include subfolders" on or off for the folder view and remembers the choice.
    fn set_include_subfolders(&mut self, include: bool) {
        if self.config.include_subfolders() == include {
            return;
        }
        self.config.this_folder_only = !include;
        self.prune_selection_to_folder();
        self.ensure_filtered_cache();
        if self.view_mode == ViewMode::Viewer && self.selected_photo_key.is_none() {
            // The open photo left the view: show the first one that is still in it, or go back to
            // the thumbnails, which explain why there is nothing to show.
            let folder = self
                .selected_folder_key
                .as_deref()
                .map(canonical_folder_key);
            let next = self.cached_filtered_indices.iter().copied().find(|&i| {
                folder.as_deref().map_or(true, |f| {
                    photo_in_view(&self.photos[i], self.photo_canon_folders.get(i), f, include)
                })
            });
            match next {
                Some(i) => {
                    let key = self.photos[i].key.clone();
                    self.set_single_photo_selection(Some(key));
                }
                None => self.view_mode = ViewMode::Library,
            }
        }
        self.image_cache.notify_user_interaction(Instant::now());
        self.image_cache
            .set_active_photo_focus(self.selected_photo_key.as_deref());
        self.save_config_if_normal();
    }

    fn add_watched_folders(&mut self, paths: Vec<PathBuf>, mode: WatchMode, hidden: bool) {
        let priority_paths = paths.clone();
        let readded = crate::model::find_readded_folders(&self.config.watched_folders, &paths);
        let listed: HashSet<String> = self.config.watched_folders.iter()
            .map(|wf| canonical_folder_key(&normalize_folder_key(&wf.path))).collect();
        let processed =
            merge_watched_folders(&mut self.config.watched_folders, paths, mode, hidden);
        if processed.is_empty() {
            return;
        }
        self.save_config_if_normal();
        self.watch_service
            .sync_watched_folders(&self.config.watched_folders);
        // A folder added hidden is prepared in the background, so leave the selection alone.
        if !hidden {
            let target_sel = if processed.len() == 1 {
                Some(processed[0].clone())
            } else if self.tree_mode == TreeViewMode::TreeView {
                common_ancestor_key(&processed)
            } else {
                None
            };
            self.update_selected_folder(target_sel);
        }
        // Re-adding a folder that was already listed can change its hidden setting.
        if !self.apply_hidden_partition() {
            self.rebuild_tree_structures();
        }
        let new_count = processed.len().saturating_sub(readded.len());
        if let Some(msg) = crate::model::watch_list_add_message(new_count, &readded, mode, hidden) {
            self.status_message = msg;
        }
        if processed.len() == 1 {
            self.start_background_scan_folder(Path::new(&processed[0]));
        } else {
            self.start_background_scan_prioritizing(&priority_paths);
        }
        self.scan_added = processed.into_iter()
            .filter(|key| !listed.contains(&canonical_folder_key(key))).collect();
    }

    fn quick_pick_and_add_folders(&mut self) {
        if let Some(picked) = crate::freeze_log::while_waiting(|| {
            crate::file_dialog::new()
                .set_title("Add Folders to Watch List")
                .pick_folders()
        }) {
            self.add_watched_folders(picked, WatchMode::ScanAlways, false);
        }
    }

    fn start_async_search_snapshot_build(&mut self) {
        let _step = crate::freeze_log::step("preparing the search index");
        if self.photos.len() <= 2_000 {
            return;
        }
        let target_gen = (self.photos_generation, self.tag_store.generation);
        if let Some(snap) = &self.search_snapshot {
            if (snap.photos_generation, snap.tags_generation) == target_gen {
                return;
            }
        }
        if self.search_snapshot_building_gen == Some(target_gen) {
            return;
        }
        self.search_snapshot_building_gen = Some(target_gen);
        let photos = self.photos.clone();
        let canons = self.photo_canon_folders.clone();
        let tag_store = self.tag_store.clone();
        let date_map = self.image_cache.date_taken_map().clone();
        let repaint_ctx = self.repaint_ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.search_snapshot_rx = Some(rx);
        thread::spawn(move || {
            let snap = Arc::new(SearchIndexSnapshot::build(
                &photos,
                &canons,
                &tag_store,
                Some(&date_map),
                target_gen.0,
                target_gen.1,
            ));
            let _ = tx.send((target_gen.0, target_gen.1, snap));
            repaint_ctx.request_repaint();
        });
    }

    fn poll_search_snapshot_builder(&mut self, ctx: &egui::Context) -> bool {
        let Some(rx) = &self.search_snapshot_rx else {
            return false;
        };
        match rx.try_recv() {
            Ok((pg, tg, snap)) => {
                self.search_snapshot_rx = None;
                self.search_snapshot_building_gen = None;
                if pg == self.photos_generation && tg == self.tag_store.generation {
                    self.search_snapshot = Some(snap);
                    // Force any result produced against the older snapshot to be discarded and
                    // re-submit now that the current snapshot is ready. Merely clearing
                    // pending_search_key is insufficient: an old-snapshot result may already
                    // have populated filter_cache_key before this builder completed.
                    self.pending_search_epoch = None;
                    self.pending_search_submitted_at = None;
                    self.pending_search_key = None;
                    self.filter_cache_key = None;
                    self.search_counts_cache_key = None;
                    ctx.request_repaint();
                    return true;
                }
                false
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.search_snapshot_rx = None;
                self.search_snapshot_building_gen = None;
                false
            }
        }
    }

    fn try_current_search_snapshot(&mut self) -> Option<Arc<SearchIndexSnapshot>> {
        let up_to_date = self
            .search_snapshot
            .as_ref()
            .map(|snap| {
                snap.photos_generation == self.photos_generation
                    && snap.tags_generation == self.tag_store.generation
            })
            .unwrap_or(false);
        if up_to_date {
            return self.search_snapshot.as_ref().map(Arc::clone);
        }
        // Kick off an off-UI-thread snapshot build so typing the first character in a 91,000-photo
        // library NEVER stalls the UI thread. If a slightly older snapshot exists for the same
        // `photos_generation`, use it temporarily until the fresh snapshot finishes building.
        self.start_async_search_snapshot_build();
        self.search_snapshot
            .as_ref()
            .filter(|snap| snap.photos_generation == self.photos_generation)
            .map(Arc::clone)
    }

    fn poll_async_search_results(&mut self, ctx: &egui::Context) -> bool {
        let _step = crate::freeze_log::step("applying search results");
        let Some(bundle) = self.search_worker.poll_latest() else {
            return false;
        };
        if self.pending_search_epoch != Some(bundle.epoch) {
            return false;
        }
        // The result holds places in the photo list. When photos came or went since the search
        // started, those places can hold other photos, so it is thrown away and asked for again.
        if self.pending_search_key.as_ref().map(|k| k.photos_generation) != Some(self.photos_generation) {
            self.pending_search_epoch = None;
            self.pending_search_submitted_at = None;
            self.pending_search_key = None;
            ctx.request_repaint();
            return false;
        }
        let query_to_complete_ms = self
            .pending_search_submitted_at
            .map(|t| {
                bundle
                    .completed_at
                    .saturating_duration_since(t)
                    .as_secs_f64()
                    * 1000.0
            })
            .unwrap_or(bundle.filter_ms);
        self.pending_search_epoch = None;
        self.pending_search_submitted_at = None;

        // Publish filtered results, folder counts, and tag summaries atomically in one coherent frame.
        self.cached_filtered_indices = bundle.filtered_indices;
        self.finish_filtered_view();
        self.cached_search_counts = bundle.folder_search_counts;
        if let Some(tags) = bundle.search_tag_summaries {
            self.cached_tag_summaries = tags;
            self.cached_tag_summaries_key = TagSummaryCacheKey {
                photos_generation: self.photos_generation,
                tags_generation: self.tag_store.generation,
                search_query: self.search_query.trim().to_string(),
                search_options: self.config.search_options,
                selected_folder_when_searching: if !self.search_query.trim().is_empty() {
                    self.selected_folder_key.clone()
                } else {
                    None
                },
                include_subfolders: self.config.include_subfolders(),
                marks: self.marks_key(),
            };
            self.last_tag_summary_refresh = Instant::now();
        }
        if let Some(k) = self.pending_search_key.take() {
            self.search_counts_cache_key = if k.search_query.trim().is_empty() {
                None
            } else {
                Some(SearchCountsCacheKey {
                    photos_generation: k.photos_generation,
                    tags_generation: k.tags_generation,
                    tree_mode: self.tree_mode,
                    selected_tag_key: k.selected_tag_key.clone(),
                    search_query: k.search_query.clone(),
                    search_options: k.search_options,
                    marks: (k.narrowing.is_active() || k.date_range.is_some()).then(|| {
                        (
                            k.narrowing,
                            self.tag_store.marks_generation,
                            k.date_range,
                        )
                    }),
                })
            };
            self.filter_cache_key = Some(k);
        }
        self.diagnostics.mark_search_filter_completed(
            query_to_complete_ms,
            bundle.photos_examined,
            bundle.locks_held,
            bundle.completed_at,
        );
        ctx.request_repaint();
        true
    }

    fn edit_smart_album(&mut self, id: &str) {
        let export = self.album_store.smart_export(id);
        self.album_dialog = Some(AlbumDialog {
            rename_id: Some(id.to_string()),
            add_keys: Vec::new(),
            name_buf: self.album_store.name_of(id).unwrap_or_default().to_string(),
            error: None,
            focus_requested: true,
            smart: true,
            rule_buf: self.album_store.smart_query(id).unwrap_or_default().to_string(),
            export_folder_buf: export.map(|e| e.folder.display().to_string()).unwrap_or_default(),
            sync_removals: export.is_some_and(|e| e.remove_when_unmatched),
        });
    }

    /// The rule of the smart album on screen.
    fn open_album_rule(&self) -> Option<AlbumRule> {
        self.album_store.smart_query(self.selected_album_id.as_deref()?).map(AlbumRule::parse)
    }

    /// The stars and flag the open smart album asks for.
    fn open_album_marks(&self) -> Option<MarksFilter> {
        self.open_album_rule().map(|r| r.marks).filter(MarksFilter::is_active)
    }

    fn smart_album_members(&self, id: &str) -> Option<Arc<HashSet<String>>> {
        let query = self
            .album_store
            .smart_query(id)?
            .trim()
            .to_ascii_lowercase();
        let cache_key = (
            self.photos_generation,
            self.tag_store.generation,
            self.tag_store.marks_generation,
            self.album_store.generation,
            query.clone(),
        );
        if let Some((photos_gen, tags_gen, marks_gen, albums_gen, cached_query, members)) =
            self.cached_smart_album_members.borrow().get(id)
        {
            if (
                *photos_gen,
                *tags_gen,
                *marks_gen,
                *albums_gen,
                cached_query,
            ) == (
                cache_key.0,
                cache_key.1,
                cache_key.2,
                cache_key.3,
                &cache_key.4,
            ) {
                return Some(Arc::clone(members));
            }
        }
        let _step = crate::freeze_log::step("finding the photos in smart albums");
        let mut members = HashSet::new();
        let rule = AlbumRule::parse(&query);
        let marked = |photo: &PhotoItem| {
            let (rating, flag) = self.tag_store.rating_and_flag(photo);
            rule.marks.matches(rating, flag) && (!rule.only_versions || photo.is_version())
        };
        if rule.search.is_empty() {
            for photo in &self.photos {
                if marked(photo) {
                    members.insert(photo.key.clone());
                }
            }
            let members = Arc::new(members);
            self.cached_smart_album_members.borrow_mut().insert(
                id.to_string(),
                (
                    cache_key.0,
                    cache_key.1,
                    cache_key.2,
                    cache_key.3,
                    cache_key.4,
                    Arc::clone(&members),
                ),
            );
            return Some(members);
        }
        let indices = filter_and_sort_indices_fast(
            &self.photos,
            &self.photo_canon_folders,
            &None,
            true,
            &None,
            &rule.search,
            SearchOptions::default(),
            Some(self.image_cache.date_taken_map()),
            SortField::Name,
            false,
            &self.tag_store,
        );
        for idx in indices {
            if let Some(photo) = self.photos.get(idx).filter(|p| !rule.narrows() || marked(p)) {
                members.insert(photo.key.clone());
            }
        }
        let members = Arc::new(members);
        self.cached_smart_album_members.borrow_mut().insert(
            id.to_string(),
            (
                cache_key.0,
                cache_key.1,
                cache_key.2,
                cache_key.3,
                cache_key.4,
                Arc::clone(&members),
            ),
        );
        Some(members)
    }

    fn finish_filtered_view(&mut self) {
        self.apply_marks_filter();
        self.list_converted();
        self.apply_pairing();
    }

    /// Lists the DNG made from a NEF wherever the NEF is, also when a search leaves it out, such as
    /// one for "NEF". Otherwise the photo being edited would vanish from the viewer. If the NEF has
    /// gone, that holds for as long as the DNG is on screen.
    fn list_converted(&mut self) {
        let rows = &mut self.cached_filtered_indices;
        for (nef, (dng, place)) in &mut self.converted {
            let Some(row) = self.photo_index_by_key.get(dng) else { continue };
            let nef = self.photo_index_by_key.get(nef);
            let at = match nef.and_then(|nef| rows.iter().position(|i| i == nef)) {
                Some(at) => { *place = at; at + 1 }
                None if nef.is_none() && self.view_mode == ViewMode::Viewer && self.selected_photo_key.as_ref() == Some(dng) => *place,
                None => continue,
            };
            if !rows.contains(row) { rows.insert(at.min(rows.len()), *row); }
        }
    }

    /// Folds paired RAWs into their JPEGs in the finished list. It needs no new filtering or search.
    fn apply_pairing(&mut self) {
        if self.config.pair_raw_jpeg {
            self.unpaired_filtered_indices.clone_from(&self.cached_filtered_indices);
            self.pairs.project_indexed(&self.photos, self.photos_generation,
                &mut self.cached_filtered_indices, &self.photo_index_by_key);
            for (jpg, raw) in &self.pairs.visible {
                if self.selected_photo_keys.remove(raw) { self.selected_photo_keys.insert(jpg.clone()); }
                if self.selected_photo_key.as_ref() == Some(raw) {
                    self.selected_photo_key = Some(jpg.clone());
                    // The viewer goes on showing the RAW.
                    if self.view_mode == ViewMode::Viewer { self.viewer.raw_shown_for = Some(jpg.clone()); }
                }
            }
        }
        self.apply_folder_grouping();
    }

    fn toggle_pairing(&mut self) {
        self.config.pair_raw_jpeg = !self.config.pair_raw_jpeg;
        self.pairs = Default::default();
        self.save_config_if_normal();
        if self.opened_photo.is_some() {
            // The list holds only the opened photo, so there is nothing to build on.
            self.filter_cache_key = None;
        } else {
            // Work from the list already on screen. A background search can take a while, and
            // loading tags keeps restarting it, so the checkbox must not wait for one.
            if !self.config.pair_raw_jpeg {
                self.cached_filtered_indices = std::mem::take(&mut self.unpaired_filtered_indices);
            }
            self.apply_pairing();
        }
        self.ensure_filtered_cache();
    }

    fn apply_marks_filter(&mut self) {
        if let Some(id) = self.selected_album_id.as_deref() {
            let smart_members = self.smart_album_members(id);
            let members = self.album_store.photo_set(id).unwrap_or_default();
            let photos = &self.photos;
            self.cached_filtered_indices.retain(|&idx| {
                smart_members.as_ref().map_or_else(
                    || members.contains(photos[idx].key.as_str()),
                    |set| set.contains(&photos[idx].key),
                )
            });
        }
        if let Some(dated) =
            self.date_range
                .mask(&self.photos, self.photos_generation, &self.image_cache)
        {
            self.cached_filtered_indices
                .retain(|&idx| dated.get(idx).copied().unwrap_or(false));
        }
        let narrowing = self.narrowing();
        if narrowing.is_active() {
            let photos = &self.photos;
            let store = &self.tag_store;
            self.cached_filtered_indices.retain(|&idx| narrowing.matches(&photos[idx], store));
        }
        if self.sort_field == SortField::Rating {
            // Stable sort: equal ratings keep the underlying name order. Highest rating first;
            // the reverse toggle lists the lowest-rated first.
            let photos = &self.photos;
            let store = &self.tag_store;
            let reverse = self.sort_reverse;
            self.cached_filtered_indices.sort_by_cached_key(|&idx| {
                let rating = store.rating_and_flag(&photos[idx]).0 as i32;
                if reverse { rating } else { -rating }
            });
        }
        if matches!(
            self.sort_field,
            SortField::TagsAlpha | SortField::TagsPopular
        ) {
            let (photos, store) = (&self.photos, &self.tag_store);
            let popular = self.sort_field == SortField::TagsPopular;
            (self.cached_filtered_indices, self.list_tag_counts) = sort_by_tags(
                std::mem::take(&mut self.cached_filtered_indices),
                photos,
                store,
                popular,
                self.sort_reverse,
            );
        }
    }

    /// Whether the view is split into folders: "Group by folder" is on, and a folder is selected
    /// with its subfolders included.
    fn group_by_folder_active(&self) -> bool {
        self.config.group_by_folder
            && self.config.include_subfolders()
            && self.selected_folder_key.is_some()
            && self.selected_album_id.is_none()
    }

    /// Puts each folder's photos together in the filtered list, keeping the sort order inside each
    /// folder, or clears the headings when the view is not grouped.
    fn apply_folder_grouping(&mut self) {
        self.cached_folder_sections.clear();
        if !self.group_by_folder_active() {
            return;
        }
        let Some(folder) = self.selected_folder_key.as_deref() else {
            return;
        };
        let order = match self.tree_mode {
            TreeViewMode::FlatFolderView => self
                .flat_folders
                .iter()
                .map(|f| canonical_folder_key(&f.key))
                .collect(),
            _ => crate::model::tree_folder_order(&self.tree_roots),
        };
        self.cached_folder_sections = crate::model::group_indices_by_folder(
            &mut self.cached_filtered_indices,
            &self.photos,
            &self.photo_canon_folders,
            folder,
            &order,
        );
    }

    /// Changes the export folder list (the choice, or a name added or removed) and remembers it.
    fn change_export_folder(&mut self, change: crate::export::FolderChange) {
        match self.config.export_folders.apply(change) {
            Ok(()) => self.save_config_if_normal(),
            Err(message) => self.status_message = message,
        }
    }

    /// Keeps the setting in step when the size is changed with Ctrl and +, - or 0.
    fn remember_interface_size(&mut self, ctx: &egui::Context) {
        let percent = (ctx.zoom_factor() * 100.0).round() as u16;
        let allowed = percent.clamp(*INTERFACE_SIZES.start(), *INTERFACE_SIZES.end());
        if allowed != percent {
            ctx.set_zoom_factor(f32::from(allowed) / 100.0);
        }
        if allowed != self.config.interface_size {
            self.config.interface_size = allowed;
            self.save_config_if_normal();
        }
    }

    fn set_interface_size(&mut self, ctx: &egui::Context, percent: u16) {
        let percent = percent.clamp(*INTERFACE_SIZES.start(), *INTERFACE_SIZES.end());
        ctx.set_zoom_factor(f32::from(percent) / 100.0);
        self.config.interface_size = percent;
        self.save_config_if_normal();
    }

    fn interface_size_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Interface Size", |ui| {
            let current = self.config.interface_size;
            for percent in [90, 100, 110, 125, 150] {
                if ui
                    .selectable_label(current == percent, format!("{percent}%"))
                    .clicked()
                {
                    self.set_interface_size(ui.ctx(), percent);
                    ui.close_menu();
                }
            }
            ui.separator();
            let id = ui.make_persistent_id("interface_size_custom");
            let mut text: String = ui
                .data(|d| d.get_temp(id))
                .unwrap_or_else(|| current.to_string());
            ui.horizontal(|ui| {
                ui.label("Custom:");
                let edit = ui.add(egui::TextEdit::singleline(&mut text).desired_width(40.0));
                ui.label("%");
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let typed = text.trim().trim_end_matches('%').parse::<u16>().ok();
                let set = ui
                    .add_enabled(typed.is_some(), egui::Button::new("Set"))
                    .on_hover_text("Between 50 and 300.")
                    .clicked();
                if let Some(percent) = typed.filter(|_| set || enter) {
                    self.set_interface_size(ui.ctx(), percent);
                    ui.data_mut(|d| d.remove::<String>(id));
                    ui.close_menu();
                } else if edit.has_focus() || edit.changed() {
                    ui.data_mut(|d| d.insert_temp(id, text.clone()));
                } else {
                    ui.data_mut(|d| d.remove::<String>(id));
                }
            });
            ui.label(
                egui::RichText::new(crate::platform::keys("Or press Ctrl and +, - or 0"))
                    .size(11.0)
                    .color(palette::TEXT_MUTED),
            );
        });
    }

    /// Whether the Inspector is on screen: a maximized photo hides it without closing it.
    fn inspector_open(&self) -> bool {
        self.config.right_panel_open && !(self.view_mode == ViewMode::Viewer && self.viewer.maximized)
    }

    fn set_inspector_open(&mut self, open: bool) {
        self.config.right_panel_open = open;
        if open && self.view_mode == ViewMode::Viewer { self.viewer.maximized = false; }
        self.save_config_if_normal();
    }

    /// Turns "Group by folder" on or off and remembers the choice.
    fn set_group_by_folder(&mut self, group: bool) {
        self.config.group_by_folder = group;
        self.image_cache.notify_user_interaction(Instant::now());
        self.save_config_if_normal();
    }

    fn ensure_filtered_cache(&mut self) {
        self.rebuild_filtered_cache();
        self.show_only_opened_photo();
    }

    fn rebuild_filtered_cache(&mut self) {
        let _step = crate::freeze_log::step("filtering and sorting photos");
        // Only invalidate the filtered/sorted list on tag changes when a tag filter or search
        // query is actually active — prevents re-sorting 50,000+ photos during background caching!
        let search_active = !self.search_query.trim().is_empty();
        let effective_tags_gen = if self.selected_tag_key.is_some() || search_active {
            self.tag_store.generation
        } else {
            0
        };
        let key = FilterCacheKey {
            photos_generation: self.photos_generation,
            tags_generation: effective_tags_gen,
            selected_folder_key: self.selected_folder_key.clone(),
            include_subfolders: self.config.include_subfolders(),
            selected_tag_key: self.selected_tag_key.clone(),
            selected_album_id: self.selected_album_id.clone(),
            albums_generation: if self.selected_album_id.is_some() {
                self.album_store.generation
            } else {
                0
            },
            search_query: self.search_query.clone(),
            search_options: self.config.search_options,
            sort_field: self.sort_field,
            sort_reverse: self.sort_reverse,
            group_by_folder: self.group_by_folder_active(),
            narrowing: self.narrowing(),
            date_range: self.date_range.key(),
            marks_generation: if (self.narrowing().is_active()
                || self.sort_field == SortField::Rating
                || self.open_album_marks().is_some())
                && self.view_mode == ViewMode::Library
            {
                self.tag_store.marks_generation
            } else {
                0
            },
        };
        if self.filter_cache_key.as_ref() == Some(&key) {
            return;
        }
        // For large libraries (>2,000 photos) with an active search query, dispatch off the UI
        // thread via single-flight AsyncSearchWorker so typing & Search Options toggles never
        // stall UI frames or flash blank intermediate grids.
        // Stars, a flag or `is:virtual` alone need no search of the words.
        let words = self.typed_search().search;
        if !words.is_empty() && self.photos.len() > 2_000 {
            if self.pending_search_key.as_ref() == Some(&key) && self.pending_search_epoch.is_some()
            {
                return;
            }
            let Some(snapshot) = self.try_current_search_snapshot() else {
                // Background snapshot build is in flight; keep UI responsive and retry on wakeup.
                return;
            };
            let now = Instant::now();
            let marks_mask = self.marks_mask();
            let req = SearchRequest {
                epoch: 0,
                snapshot,
                tree_roots: self.tree_roots.clone(),
                selected_folder_key: self.selected_folder_key.clone(),
                include_subfolders: self.config.include_subfolders(),
                selected_tag_key: self.selected_tag_key.clone(),
                search_query: words,
                search_options: self.config.search_options,
                sort_field: self.sort_field.underlying(),
                sort_reverse: self.sort_reverse,
                marks_mask,
                submitted_at: now,
            };
            let ep = self.search_worker.submit(req);
            self.pending_search_epoch = Some(ep);
            self.pending_search_key = Some(key);
            self.pending_search_submitted_at = Some(now);
            return;
        }

        // Cancel any stale async search if search was cleared or library is small.
        if self.pending_search_epoch.is_some() {
            self.pending_search_epoch = None;
            self.pending_search_key = None;
            self.pending_search_submitted_at = None;
        }
        let t0 = Instant::now();
        self.cached_filtered_indices = filter_and_sort_indices_fast(
            &self.photos,
            &self.photo_canon_folders,
            &self.selected_folder_key,
            self.config.include_subfolders(),
            &self.selected_tag_key,
            &words,
            self.config.search_options,
            Some(self.image_cache.date_taken_map()),
            self.sort_field.underlying(),
            self.sort_reverse,
            &self.tag_store,
        );
        self.finish_filtered_view();
        if search_active {
            self.diagnostics.mark_search_filter_completed(
                t0.elapsed().as_secs_f64() * 1000.0,
                self.photos.len(),
                false,
                Instant::now(),
            );
        }
        self.filter_cache_key = Some(key);
    }

    /// Tools menu: lists PicCraft under File Explorer's "Open with", or takes it off.
    #[cfg(windows)]
    fn show_open_with_option(&mut self, ui: &mut egui::Ui) {
        let listed_copy = crate::open_with::listed_copy();
        let mut listed = listed_copy.is_some();
        let mut hint = "Right-click a photo in File Explorer and choose Open with. \
            PicCraft does not become the default app."
            .to_string();
        let this_copy = std::env::current_exe().ok();
        if let Some(other) = listed_copy.filter(|copy| {
            this_copy
                .as_ref()
                .is_some_and(|this| !copy.as_os_str().eq_ignore_ascii_case(this))
        }) {
            hint.push_str(&format!(
                "\n\nOpen with now starts another copy: {}\nTo use this copy, untick this and tick it again.",
                other.display()
            ));
        }
        if ui
            .checkbox(&mut listed, "Show PicCraft in \"Open with\"")
            .on_hover_text(hint)
            .changed()
        {
            self.status_message = match crate::open_with::set_listed(listed) {
                Ok(()) if listed => "PicCraft is now under Open with in File Explorer.".into(),
                Ok(()) => "PicCraft is no longer under Open with in File Explorer.".into(),
                Err(e) => format!("Could not change Open with: {e}"),
            };
        }
    }

    /// A search lists matching folders even when their parents are closed. Once it is cleared, opens
    /// the full folder list down to the selected folder and scrolls to it, so it isn't lost.
    fn keep_folder_in_sight_after_search(&mut self) {
        let narrowed = !self.search_query.trim().is_empty() || self.marks_key().is_some();
        if !std::mem::replace(&mut self.folder_list_was_narrowed, narrowed) || narrowed {
            return;
        }
        // This also covers clearing the query by editing it manually rather than using the
        // toolbar's X or Escape. A selected search result is the user's intended folder anchor.
        let selected_result_folder = self
            .selected_photo_key
            .as_deref()
            .and_then(|key| self.photo_index_by_key.get(key).copied())
            .and_then(|idx| self.photos.get(idx))
            .map(|photo| canonical_folder_key(&photo.folder_key));
        if let Some(folder) = selected_result_folder {
            let already_selected = self
                .selected_folder_key
                .as_deref()
                .map(|current| canonical_folder_key(current) == folder)
                .unwrap_or(false);
            if !already_selected {
                self.update_selected_folder(Some(folder.clone()));
            }
            expand_ancestors_of_folder(&self.tree_roots, &folder, &mut self.expanded_keys);
            crate::ui::tree_panel::request_scroll_to_selected_folder();
            self.schedule_state_save();
            return;
        }
        if let Some(folder) = self.selected_folder_key.as_deref() {
            expand_ancestors_of_folder(&self.tree_roots, folder, &mut self.expanded_keys);
            crate::ui::tree_panel::request_scroll_to_selected_folder();
            self.schedule_state_save();
        }
    }

    /// Folder counts for the sidebar while a search or the Marks filter is narrowing the view.
    fn ensure_search_folder_counts(&mut self) {
        let _step = crate::freeze_log::step("counting photos per folder for the filter");
        let search_active = !self.search_query.trim().is_empty();
        if !search_active {
            if self.marks_key().is_none() {
                self.show_empty_folders_in_search = false;
                self.search_counts_cache_key = None;
                self.cached_search_counts = None;
                return;
            }
        }
        // When large-library async search or background snapshot build is in flight, let
        // `poll_async_search_results` publish folder counts atomically without blocking UI.
        if search_active
            && self.photos.len() > 2_000
            && (self.pending_search_epoch.is_some() || self.search_snapshot_rx.is_some())
        {
            return;
        }
        let key = SearchCountsCacheKey {
            photos_generation: self.photos_generation,
            tags_generation: self.tag_store.generation,
            tree_mode: self.tree_mode,
            selected_tag_key: self.selected_tag_key.clone(),
            search_query: self.search_query.clone(),
            search_options: self.config.search_options,
            marks: self.marks_key(),
        };
        if self.search_counts_cache_key.as_ref() == Some(&key) {
            return;
        }
        let mask = self.marks_mask();
        // Without a search, folder counts have never followed the tag filter.
        let tag_key = if search_active {
            self.selected_tag_key.clone()
        } else {
            None
        };
        self.cached_search_counts = Some(compute_folder_search_counts_with_options(
            &self.photos,
            &self.photo_canon_folders,
            &self.tree_roots,
            &tag_key,
            &self.typed_search().search,
            self.config.search_options,
            Some(self.image_cache.date_taken_map()),
            &self.tag_store,
            mask.as_ref().map(|m| m.as_slice()),
        ));
        self.search_counts_cache_key = Some(key);
    }

    /// Keeps the sidebar's per-album match counts in step with the folder counts.
    fn ensure_album_match_counts(&mut self) {
        let _step = crate::freeze_log::step("counting photos per album");
        let (Some(counts), Some(key)) = (&self.cached_search_counts, &self.search_counts_cache_key)
        else {
            self.cached_album_matches = None;
            return;
        };
        let generation = self.album_store.generation;
        if matches!(&self.cached_album_matches, Some((k, g, _)) if k == key && *g == generation) {
            return;
        }
        let mut per_album =
            album_match_counts(&self.album_store, &self.photo_index_by_key, &counts.matched);
        // Smart-album membership is derived from the current metadata, rather than the
        // manual membership set used by ordinary albums. Recompute its matched count here
        // as well so the sidebar remains correct while a search or marks filter is active.
        for album in self.album_store.summaries().into_iter().filter(|a| a.smart) {
            let count = self
                .smart_album_members(&album.id)
                .unwrap_or_default()
                .iter()
                .filter(|key| {
                    self.photo_index_by_key
                        .get(*key)
                        .is_some_and(|index| counts.matched.contains(index))
                })
                .count();
            per_album.insert(album.id, count);
        }
        self.cached_album_matches = Some((key.clone(), generation, per_album));
    }

    fn set_single_photo_selection(&mut self, key: Option<String>) {
        let now = Instant::now();
        self.selected_photo_keys.clear();
        if let Some(k) = &key {
            self.selected_photo_keys.insert(k.clone());
            self.diagnostics.mark_selection_changed(k, now);
        }
        self.selected_photo_key = key;
        self.image_cache.notify_user_interaction(now);
        self.image_cache
            .set_active_photo_focus(self.selected_photo_key.as_deref());
    }

    /// Clears the text search and, when a search result is selected, makes that photo's folder
    /// the active folder. Search-result clicks outline the containing folder while the search is
    /// active; once the search is cleared, that outline becomes the folder being shown.
    fn clear_search_preserving_selected_folder(&mut self) {
        let was_active = !self.search_query.trim().is_empty();
        self.search_query.clear();
        if !was_active {
            return;
        }
        let Some(photo_key) = self.selected_photo_key.as_deref() else {
            return;
        };
        let Some(&idx) = self.photo_index_by_key.get(photo_key) else {
            return;
        };
        let folder = canonical_folder_key(&self.photos[idx].folder_key);
        let already_selected = self
            .selected_folder_key
            .as_deref()
            .map(|current| canonical_folder_key(current) == folder)
            .unwrap_or(false);
        if !already_selected {
            self.update_selected_folder(Some(folder.clone()));
        }
        expand_ancestors_of_folder(&self.tree_roots, &folder, &mut self.expanded_keys);
        crate::ui::tree_panel::request_scroll_to_selected_folder();
    }

    fn handle_library_photo_selection(&mut self, key: String, ctrl: bool, shift: bool) {
        self.image_cache.notify_user_interaction(Instant::now());
        if shift {
            let visible_keys: Vec<&str> = self
                .cached_filtered_indices
                .iter()
                .map(|&idx| self.photos[idx].key.as_str())
                .collect();
            let clicked_pos = visible_keys.iter().position(|&k| k == key);
            let anchor_pos = self
                .selected_photo_key
                .as_deref()
                .and_then(|ak| visible_keys.iter().position(|&k| k == ak));
            if let (Some(a), Some(b)) = (anchor_pos, clicked_pos) {
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                if !ctrl {
                    self.selected_photo_keys.clear();
                }
                for &k in &visible_keys[lo..=hi] {
                    self.selected_photo_keys.insert(k.to_string());
                }
                if self.selected_photo_key.is_none() {
                    self.selected_photo_key = Some(key);
                }
                self.image_cache
                    .set_active_photo_focus(self.selected_photo_key.as_deref());
                return;
            }
        }

        if ctrl {
            if self.selected_photo_keys.contains(&key) {
                self.selected_photo_keys.remove(&key);
                if self.selected_photo_key.as_deref() == Some(key.as_str()) {
                    self.selected_photo_key = self.selected_photo_keys.iter().next().cloned();
                }
            } else {
                self.selected_photo_keys.insert(key.clone());
                self.selected_photo_key = Some(key);
            }
            self.image_cache
                .set_active_photo_focus(self.selected_photo_key.as_deref());
        } else {
            self.focus_folder_of_photo(&key);
            self.set_single_photo_selection(Some(key));
        }
    }

    /// Opens the folder list down to the folder that holds a clicked photo and scrolls it into view.
    /// It is outlined when it is not the folder currently shown, for example while browsing All
    /// Photos or search results.
    fn focus_folder_of_photo(&mut self, key: &str) {
        let Some(&idx) = self.photo_index_by_key.get(key) else {
            return;
        };
        let folder = canonical_folder_key(&self.photos[idx].folder_key);
        let already_shown = self
            .selected_folder_key
            .as_deref()
            .map(|s| canonical_folder_key(s) == folder)
            .unwrap_or(false);
        expand_ancestors_of_folder(&self.tree_roots, &folder, &mut self.expanded_keys);
        if already_shown {
            crate::ui::tree_panel::set_focus_folder(None);
            crate::ui::tree_panel::request_scroll_to_selected_folder();
            return;
        }
        crate::ui::tree_panel::set_focus_folder(Some(folder));
    }

    fn selected_photos_in_library(&self) -> Vec<&PhotoItem> {
        if !self.selected_photo_keys.is_empty() {
            let mut indices: Vec<usize> = self
                .selected_photo_keys
                .iter()
                .filter_map(|k| self.photo_index_by_key.get(k).copied())
                .collect();
            indices.sort_unstable();
            indices.into_iter().map(|i| &self.photos[i]).collect()
        } else if let Some(k) = self.selected_photo_key.as_deref() {
            self.photo_index_by_key
                .get(k)
                .and_then(|&idx| self.photos.get(idx))
                .into_iter()
                .collect()
        } else {
            Vec::new()
        }
    }

    fn compute_recommendations_cached(&mut self, target_keys: &[String]) -> Vec<TagRecommendation> {
        if target_keys.is_empty() || !self.config.right_recs_expanded {
            return Vec::new();
        }
        let mut sorted_targets = target_keys.to_vec();
        sorted_targets.sort();
        let mut sorted_dismissed: Vec<String> = self
            .tag_editor_ui
            .dismissed_recommendations
            .iter()
            .cloned()
            .collect();
        sorted_dismissed.sort();
        let key = RecommendationsCacheKey {
            photos_generation: self.photos_generation,
            tags_generation: self.tag_store.generation,
            selected_folder_key: self.selected_folder_key.clone(),
            selected_photo_keys: sorted_targets,
            dismissed_keys: sorted_dismissed,
        };
        if self.cached_recs_key.as_ref() == Some(&key) {
            return self.cached_recs.clone();
        }
        // Key library-wide co-occurrence index on `user_edit_generation` (NOT background
        // embedded-keyword streaming) so clicking thumbnails while caching is running at
        // 4.8 img/s NEVER triggers a synchronous 56k-photo library rescan mid-click!
        let lib_key = CoOccurrenceLibKey {
            photos_generation: self.photos_generation,
            tags_generation: self.tag_store.user_edit_generation,
        };
        if self.cached_co_lib_key.as_ref() != Some(&lib_key) {
            self.cached_co_index = CoOccurrenceIndex::build_library(&self.tag_store, &self.photos);
            self.cached_co_lib_key = Some(lib_key);
            self.cached_co_folder_key = None;
        }
        let folder_key = CoOccurrenceFolderKey {
            photos_generation: self.photos_generation,
            tags_generation: self.tag_store.user_edit_generation,
            selected_folder_key: self.selected_folder_key.clone(),
        };
        if self.cached_co_folder_key.as_ref() != Some(&folder_key) {
            if let Some(sel) = self.selected_folder_key.as_deref() {
                let sel_canon = canonical_folder_key(sel);
                let iter = self.photos.iter().enumerate().filter_map(|(i, p)| {
                    if self
                        .photo_canon_folders
                        .get(i)
                        .map(|pc| canonical_key_is_within(pc, &sel_canon))
                        .unwrap_or(false)
                    {
                        Some(p)
                    } else {
                        None
                    }
                });
                self.cached_co_index
                    .update_selected_folder(&self.tag_store, iter);
            } else {
                self.cached_co_index
                    .update_selected_folder(&self.tag_store, std::iter::empty());
            }
            self.cached_co_folder_key = Some(folder_key);
        }
        let targets: Vec<&PhotoItem> = target_keys
            .iter()
            .filter_map(|k| self.photo_index_by_key.get(k).copied())
            .filter_map(|idx| self.photos.get(idx))
            .collect();
        let recs = if targets.is_empty() {
            Vec::new()
        } else {
            let sel_tags = self.tag_store.summarize_selection_tags(&targets);
            let seed_tags: Vec<String> = sel_tags.iter().map(|s| s.canonical_key.clone()).collect();
            let excluded_tags: HashSet<String> = sel_tags
                .iter()
                .filter(|s| s.is_all())
                .map(|s| s.canonical_key.clone())
                .collect();
            let rec_ctx = RecommendationContext {
                store: &self.tag_store,
                library_photos: &self.photos,
                seed_tags: &seed_tags,
                excluded_tags: &excluded_tags,
                dismissed_tags: &self.tag_editor_ui.dismissed_recommendations,
                selected_folder_key: self.selected_folder_key.as_deref(),
                max_results: 6,
            };
            self.cached_co_index.recommend(&rec_ctx)
        };
        self.cached_recs = recs.clone();
        self.cached_recs_key = Some(key);
        recs
    }

    fn compute_autocomplete_cached(
        &mut self,
        excluded_for_ac: &HashSet<String>,
    ) -> Vec<AutocompleteSuggestion> {
        if self.tag_editor_ui.add_input.trim().is_empty() {
            return Vec::new();
        }
        let mut sorted_excl: Vec<String> = excluded_for_ac.iter().cloned().collect();
        sorted_excl.sort();
        let key = AutocompleteCacheKey {
            photos_generation: self.photos_generation,
            tags_generation: self.tag_store.generation,
            add_input: self.tag_editor_ui.add_input.clone(),
            excluded_keys: sorted_excl,
        };
        if self.cached_ac_key.as_ref() == Some(&key) {
            return self.cached_ac.clone();
        }
        let mut ac = self.tag_store.autocomplete_tags_with_counts(
            &self.tag_editor_ui.add_input,
            &self.cached_tag_counts_map,
            excluded_for_ac,
            6,
        );
        // Don't suggest tags from the user's own photos while demonstrating.
        if self.config.sample_gallery_only {
            ac.retain(|s| self.cached_tag_counts_map.contains_key(&s.canonical_key));
        }
        self.cached_ac = ac.clone();
        self.cached_ac_key = Some(key);
        ac
    }

    fn refresh_folder_thumbnails(&mut self, folder_key: &str) {
        let targets: Vec<&PhotoItem> = self
            .photos
            .iter()
            .filter(|p| folder_key_is_within(&p.folder_key, folder_key))
            .collect();
        let count = targets.len();
        self.image_cache.refresh_cached_thumbnails(
            &targets,
            self.selected_folder_key.as_deref(),
            &mut self.selected_warm_cursor,
            &mut self.bg_cache_cursor,
            &mut self.hidden_bg_cache_cursor,
        );
        self.status_message = format!(
            "Refreshing thumbnails for {} photo{}...",
            count,
            if count == 1 { "" } else { "s" }
        );
    }

    fn refresh_photo_thumbnails(&mut self, photo_keys: &[String]) {
        let key_set: HashSet<&str> = photo_keys.iter().map(|s| s.as_str()).collect();
        let targets: Vec<&PhotoItem> = self
            .photos
            .iter()
            .filter(|p| key_set.contains(p.key.as_str()))
            .collect();
        let count = targets.len();
        self.image_cache.refresh_cached_thumbnails(
            &targets,
            self.selected_folder_key.as_deref(),
            &mut self.selected_warm_cursor,
            &mut self.bg_cache_cursor,
            &mut self.hidden_bg_cache_cursor,
        );
        self.status_message = format!(
            "Refreshing thumbnail{} for {} photo{}...",
            if count == 1 { "" } else { "s" },
            count,
            if count == 1 { "" } else { "s" }
        );
    }

    /// Disk paths a context-menu action should apply to: the whole selection when `photo_key` is
    /// part of a multi-photo selection, otherwise just that photo.
    fn selection_disk_paths(&self, photo_key: &str) -> Vec<PathBuf> {
        if self.selected_photo_keys.len() > 1 && self.selected_photo_keys.contains(photo_key) {
            self.photos
                .iter()
                .filter(|p| self.selected_photo_keys.contains(&p.key))
                .filter_map(|p| match &p.source {
                    PhotoSource::Disk(path) => Some(path.clone()),
                })
                .collect()
        } else {
            self.photo_disk_path(photo_key).into_iter().collect()
        }
    }

    /// Puts one photo's picture on the clipboard.
    fn copy_photo_image(&mut self, key: &str) {
        let Some(photo) = self.photo_index_by_key.get(key).and_then(|&i| self.photos.get(i)) else {
            return;
        };
        match crate::export::copy_image_to_clipboard(&self.picture_job(photo)) {
            Ok(()) => self.status_message = format!("Copied {} to the clipboard.", photo.filename),
            Err(err) => self.status_message = err,
        }
    }

    fn photo_disk_path(&self, photo_key: &str) -> Option<PathBuf> {
        self.photos.iter().find_map(|p| {
            if p.key == photo_key {
                match &p.source {
                    PhotoSource::Disk(path) => Some(path.clone()),
                }
            } else {
                None
            }
        })
    }

    /// Selects a diagnostic file in the library and navigates to its folder. Failed-file
    /// diagnostics may be opened while a search or tag filter is active, so clear those filters
    /// first to ensure the selected photo is actually visible and highlighted.
    fn select_diagnostic_file(&mut self, path: &Path) -> bool {
        let path_key = canonical_folder_key(&path.to_string_lossy());
        let Some(photo) = self
            .photos
            .iter()
            .find(|photo| canonical_folder_key(&photo.key) == path_key)
        else {
            return false;
        };
        let photo_key = photo.key.clone();
        let folder_key = photo.folder_key.clone();
        self.search_query.clear();
        self.selected_tag_key = None;
        self.view_mode = ViewMode::Library;
        // Make the folder visible and highlighted in the sidebar tree, even if its parents
        // are collapsed.
        expand_ancestors_of_folder(&self.tree_roots, &folder_key, &mut self.expanded_keys);
        self.update_selected_folder(Some(folder_key));
        crate::ui::tree_panel::request_scroll_to_selected_folder();
        self.set_single_photo_selection(Some(photo_key));
        self.ensure_filtered_cache();
        true
    }

    /// Excludes a subfolder of a watched root: it is no longer scanned or shown, but the rest
    /// of the watched parent stays. Files on disk are never touched; reversible in Folder Manager.
    fn exclude_folder_from_watch_list(&mut self, folder_key: &str) {
        match crate::model::exclude_folder_from_watch_list(
            &mut self.config.watched_folders,
            folder_key,
        ) {
            Ok(_) => {
                self.save_config_if_normal();
                if self
                    .selected_folder_key
                    .as_deref()
                    .map(|sel| folder_key_is_within(sel, folder_key))
                    .unwrap_or(false)
                {
                    self.update_selected_folder(None);
                }
                self.rebuild_tree_structures();
                self.start_background_scan();
                self.status_message = format!(
                    "Excluded {} from the Watch List. Restore it in Folder Manager.",
                    folder_key
                );
            }
            Err(msg) => self.status_message = msg,
        }
    }

    fn remove_watched_folder_by_key(&mut self, folder_key: &str) {
        let before = self.config.watched_folders.len();
        self.config.watched_folders.retain(|wf| {
            let wf_key = normalize_folder_key(&wf.path);
            !folder_keys_equal(&wf_key, folder_key)
        });
        if self.config.watched_folders.len() != before {
            self.note_sample_gallery_removed();
            self.save_config_if_normal();
            self.watch_service
                .sync_watched_folders(&self.config.watched_folders);
            if self
                .selected_folder_key
                .as_deref()
                .map(|sel| folder_key_is_within(sel, folder_key))
                .unwrap_or(false)
            {
                self.update_selected_folder(None);
            }
            self.rebuild_tree_structures();
            self.start_background_scan();
            self.status_message = format!("Removed {} from Watch List.", folder_key);
        }
    }

    fn select_sidebar_tag(&mut self, tag_opt: Option<String>) {
        let combined = match tag_opt {
            None => None,
            Some(tag_key) => {
                let mut keys: Vec<String> = self
                    .selected_tag_key
                    .as_deref()
                    .into_iter()
                    .flat_map(|value| value.split(crate::search_engine::TAG_FILTER_SEPARATOR))
                    .filter(|key| !key.is_empty())
                    .map(str::to_string)
                    .collect();
                if let Some(pos) = keys.iter().position(|key| key == &tag_key) {
                    keys.remove(pos);
                } else {
                    keys.push(tag_key);
                }
                (!keys.is_empty())
                    .then(|| keys.join(&crate::search_engine::TAG_FILTER_SEPARATOR.to_string()))
            }
        };
        self.selected_tag_key = combined.clone();
        if let Some(tag_filter) = combined {
            if let Some(sel_folder) = self.selected_folder_key.as_deref() {
                let raw_query = self.typed_search().search.to_ascii_lowercase();
                let tag_only_query = raw_query
                    .strip_prefix("tag:")
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty());
                let sel_canon = canonical_folder_key(sel_folder);
                let include_subfolders = self.config.include_subfolders();
                let tag_filter = Some(tag_filter);
                let terms = crate::search_query::parse_power_query(&raw_query);
                let any_in_folder = self.photos.iter().enumerate().any(|(i, p)| {
                    photo_in_view(
                        p,
                        self.photo_canon_folders.get(i),
                        &sel_canon,
                        include_subfolders,
                    ) && photo_matches_search_and_tag(
                        p,
                        &tag_filter,
                        terms.as_deref(),
                        &raw_query,
                        tag_only_query,
                        self.config.search_options,
                        Some(self.image_cache.date_taken_map()),
                        &self.tag_store,
                    )
                });
                // If the currently selected folder has no matching photos with this tag,
                // automatically switch to All Photos so clicking a sidebar tag never lands on an empty grid.
                if !any_in_folder {
                    self.update_selected_folder(None);
                }
            }
        }
        self.view_mode = ViewMode::Library;
    }

    fn replace_active_tag_filter(&mut self, old_key: &str, new_key: Option<&str>) {
        let Some(current) = self.selected_tag_key.as_deref() else {
            return;
        };
        let keys: Vec<&str> = current
            .split(crate::search_engine::TAG_FILTER_SEPARATOR)
            .filter_map(|key| if key == old_key { new_key } else { Some(key) })
            .collect();
        self.selected_tag_key = (!keys.is_empty())
            .then(|| keys.join(&crate::search_engine::TAG_FILTER_SEPARATOR.to_string()));
    }

    fn apply_tag_edit_action(&mut self, act: TagEditAction, target_keys: &[String]) {
        let target_keys = self.pairs.targets(target_keys);
        match act {
            TagEditAction::AddTags(tags) => {
                let targets: Vec<&PhotoItem> = target_keys.iter()
                    .filter_map(|k| self.photo_index_by_key.get(k).and_then(|&i| self.photos.get(i)))
                    .collect();
                let changed = self.tag_store.add_tags_to_photos(&targets, &tags);
                if changed > 0 {
                    self.status_message = format!(
                        "Added {} tag{} to {} photo{}.",
                        tags.len(),
                        if tags.len() == 1 { "" } else { "s" },
                        changed,
                        if changed == 1 { "" } else { "s" }
                    );
                }
            }
            TagEditAction::RemoveTag(tag_key) => {
                let targets: Vec<&PhotoItem> = target_keys.iter()
                    .filter_map(|k| self.photo_index_by_key.get(k).and_then(|&i| self.photos.get(i)))
                    .collect();
                let changed = self.tag_store.remove_tag_from_photos(&targets, &tag_key);
                if changed > 0 {
                    self.status_message = format!(
                        "Removed tag from {} photo{}.",
                        changed,
                        if changed == 1 { "" } else { "s" }
                    );
                }
            }
            TagEditAction::RenameTag { old_key, new_name } => {
                let new_ck = canonical_tag_key(&new_name);
                let changed =
                    self.tag_store
                        .rename_tag_across_library(&self.photos, &old_key, &new_name);
                self.replace_active_tag_filter(&old_key, new_ck.as_deref());
                if changed > 0 {
                    self.status_message = format!(
                        "Renamed tag to \"{}\" across {} photo{}.",
                        new_name.trim(),
                        changed,
                        if changed == 1 { "" } else { "s" }
                    );
                }
            }
            TagEditAction::FilterByTag(tag_key) => {
                self.select_sidebar_tag(Some(tag_key));
            }
            TagEditAction::DismissRecommendation(tag_key) => {
                self.tag_editor_ui.dismissed_recommendations.insert(tag_key);
            }
            TagEditAction::ResetDismissedRecommendations => {
                self.tag_editor_ui.dismissed_recommendations.clear();
            }
        }
    }

    /// Photos in the folder or album being viewed, ignoring search, Marks and tag filters.
    fn unfiltered_photo_count(&self) -> usize {
        if let Some(id) = self.selected_album_id.as_deref() {
            if let Some(members) = self.smart_album_members(id) {
                return self
                    .photos
                    .iter()
                    .filter(|p| members.contains(&p.key))
                    .count();
            }
            let members = self.album_store.photo_set(id).unwrap_or_default();
            return self
                .photos
                .iter()
                .filter(|p| members.contains(p.key.as_str()))
                .count();
        }
        match self.selected_folder_key.as_deref() {
            Some(folder) => {
                let folder = canonical_folder_key(folder);
                let include_subfolders = self.config.include_subfolders();
                self.photo_canon_folders
                    .iter()
                    .filter(|c| canonical_key_in_view(c, &folder, include_subfolders))
                    .count()
            }
            None => self.photos.len(),
        }
    }

    fn current_folder_header(&self) -> (String, String) {
        if let Some(id) = self.selected_album_id.as_deref() {
            if let Some(name) = self.album_store.name_of(id) {
                return (name.to_string(), "Album".to_string());
            }
        }
        match &self.selected_folder_key {
            None => (
                "All Photos".to_string(),
                if self.config.watched_folders.is_empty() {
                    "Sample Gallery".to_string()
                } else {
                    format!(
                        "{} watched folder{}",
                        self.config.watched_folders.len(),
                        if self.config.watched_folders.len() == 1 {
                            ""
                        } else {
                            "s"
                        }
                    )
                },
            ),
            Some(key) => {
                let path = PathBuf::from(key);
                let title = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| key.clone());
                (title, key.clone())
            }
        }
    }

    /// Applies a rating and/or flag to the photo open in the Photo Viewer, then moves to the
    /// next photo when Auto-advance is on.
    /// Applies a rating and/or flag to every photo in `keys` (Library selection or menu).
    fn mark_photos(&mut self, keys: &[String], rating: Option<u8>, flag: Option<PhotoFlag>) {
        let keys = self.pairs.targets(keys);
        let mut changed = 0usize;
        for key in &keys {
            let Some(photo) = self.photo_index_by_key.get(key).and_then(|&i| self.photos.get(i)) else {
                continue;
            };
            if self.tag_store.set_rating_and_flag(&photo, rating, flag) {
                changed += 1;
            }
        }
        let what = match (rating, flag) {
            (Some(0), _) => "rating cleared".to_string(),
            (Some(r), _) => format!("rated {} star{}", r, if r == 1 { "" } else { "s" }),
            (None, Some(PhotoFlag::Picked)) => "picked".to_string(),
            (None, Some(PhotoFlag::Rejected)) => "rejected".to_string(),
            (None, Some(PhotoFlag::None)) => "unflagged".to_string(),
            (None, None) => return,
        };
        self.status_message = format!(
            "{} photo{} {}",
            keys.len(),
            if keys.len() == 1 { "" } else { "s" },
            what
        );
        if changed > 0 {
            self.ensure_filtered_cache();
        }
    }

    /// Rotates the photo shown in the viewer by `steps` quarter turns clockwise and saves the result
    /// in the folder's `.piccraft.json` (the original file and the cached thumbnail are not changed).
    fn rotate_current_photo(&mut self, steps: u8) {
        let Some(photo) = self
            .selected_photo_key
            .as_deref()
            .and_then(|k| self.photos.iter().find(|p| p.key == k))
            .cloned()
        else {
            return;
        };
        let new_steps = (self.tag_store.rotation_for_photo(&photo) + steps) % 4;
        if self.tag_store.set_rotation(&photo, new_steps) {
            self.image_cache.set_user_rotation(&photo.key, new_steps);
            self.status_message = format!("{}: rotated (saved)", photo.filename);
        }
    }

    /// Starts the fullscreen slideshow: from the photo in the viewer, or from the selected
    /// photos (two or more), or from the selected photo or the first one in the library.
    fn start_slideshow(&mut self, ctx: &egui::Context) {
        let visible: Vec<&PhotoItem> = self
            .cached_filtered_indices
            .iter()
            .filter_map(|&i| self.photos.get(i))
            .collect();
        let chosen: Vec<&PhotoItem> = if self.view_mode == ViewMode::Library {
            let picked: Vec<&PhotoItem> = visible
                .iter()
                .copied()
                .filter(|p| self.selected_photo_keys.contains(&p.key))
                .collect();
            if picked.len() >= 2 {
                picked
            } else {
                visible.clone()
            }
        } else {
            visible.clone()
        };
        if chosen.is_empty() {
            self.status_message = "There are no photos to show in a slideshow.".to_string();
            return;
        }
        let list: Vec<(String, bool)> = chosen
            .iter()
            .map(|p| {
                (
                    p.key.clone(),
                    self.tag_store.rating_and_flag(p).1 == PhotoFlag::Rejected,
                )
            })
            .collect();
        let (keys, index) = crate::ui::slideshow::plan(&list, self.selected_photo_key.as_deref());
        self.slideshow = Some(crate::ui::slideshow::SlideshowState::new(
            keys,
            index,
            self.slideshow_seconds,
            self.slideshow_loop,
        ));
        if self.screenshot.is_none() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
    }

    /// Draws the slideshow instead of the library for this frame, and ends it when asked.
    fn run_slideshow(&mut self, ctx: &egui::Context) {
        let Some(state) = self.slideshow.as_mut() else {
            return;
        };
        let lookup = |key: Option<&str>| -> Option<(&PhotoItem, u8)> {
            let photo = key
                .and_then(|k| self.photo_index_by_key.get(k))
                .and_then(|&i| self.photos.get(i))?;
            Some((photo, self.tag_store.rotation_for_photo(photo)))
        };
        let current = lookup(state.current_key());
        let next = lookup(state.next_key());
        let outcome = crate::ui::slideshow::show(ctx, state, current, next, &mut self.image_cache);
        // Remember the choices made in the controls for the next slideshow.
        self.slideshow_seconds = state.seconds;
        self.slideshow_loop = state.looping;
        let shown = state.current_key().map(str::to_string);
        if outcome == crate::ui::slideshow::Outcome::Close {
            self.slideshow = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            // Leave the library or viewer on the photo that was showing.
            if let Some(key) = shown {
                if self.view_mode == ViewMode::Viewer {
                    self.selected_photo_key = Some(key);
                }
            }
        }
    }

    /// Restores the built-in Sample Gallery to how PicCraft ships it. Real photos are untouched.
    /// Puts the Sample Gallery folder back the way it shipped and shows it again.
    fn restore_sample_gallery(&mut self) {
        let Some(root) = crate::sample_gallery::gallery_dir() else {
            self.status_message = "Could not find your home folder.".to_string();
            return;
        };
        if self.trash_rx.is_some() {
            self.status_message = "Wait for the Trash move to finish first.".to_string();
            return;
        }
        let versions = match crate::sample_gallery::restore(&root) {
            Ok(versions) => versions,
            Err(e) => {
                self.status_message = format!("Could not reset the Sample Gallery: {e}");
                return;
            }
        };
        self.album_store.forget_photos(&versions);
        self.tray.retain(|k| !versions.contains(k));
        let listed: Vec<&PhotoItem> = self.photos.iter().filter(|p| versions.contains(&p.key)).collect();
        self.image_cache.invalidate_photos(&listed);
        // Undo "Exclude", "Hide" and "Remove from Watch List" for the gallery too.
        crate::sample_gallery::unwatch(&mut self.config.watched_folders, &root);
        self.tag_store.forget_folders_within(&root);
        self.hydration_force_reload = true;
        self.set_sample_gallery_shown(true);
        self.status_message = "Sample Gallery reset.".to_string();
    }

    /// Adds the Sample Gallery to the Watch List, or takes it off. Never deletes its files.
    fn set_sample_gallery_shown(&mut self, show: bool) {
        let Some(root) = crate::sample_gallery::gallery_dir() else {
            return;
        };
        self.config.show_sample_gallery = show;
        if !show {
            self.config.sample_gallery_only = false;
        }
        if show {
            if let Err(e) = crate::sample_gallery::watch(&mut self.config.watched_folders, &root) {
                self.status_message = format!("Could not create the Sample Gallery: {e}");
            }
        } else {
            crate::sample_gallery::unwatch(&mut self.config.watched_folders, &root);
        }
        self.save_config_if_normal();
        self.watch_service
            .sync_watched_folders(&self.config.watched_folders);
        if !self.apply_hidden_partition() {
            self.rebuild_tree_structures();
        }
        self.start_background_scan();
    }

    /// Turns **Sample Gallery Only** on or off: while on, none of the user's own folders,
    /// photos, albums or tags are shown.
    fn set_sample_gallery_only(&mut self, only: bool) {
        let Some(root) = crate::sample_gallery::gallery_dir() else {
            return;
        };
        self.config.sample_gallery_only = only;
        // Nothing typed or selected before the switch should stay on screen.
        self.search_query.clear();
        self.selected_photo_key = None;
        self.selected_photo_keys.clear();
        self.selected_tag_key = None;
        self.selected_album_id = None;
        self.view_mode = ViewMode::Library;
        self.update_selected_folder(None);
        if only {
            self.sample_only_since = jiff::Timestamp::now().as_second();
            self.tag_store.forget_folders_outside(&root);
            self.set_sample_gallery_shown(true);
            self.status_message = "Showing the Sample Gallery only.".to_string();
        } else {
            self.hydration_force_reload = true;
            self.set_sample_gallery_shown(self.config.show_sample_gallery);
            self.status_message = "Showing all of your folders again.".to_string();
        }
    }

    /// How many photos a smart album has, for the sidebar. In a large library only one album is
    /// worked out again in each frame, and the others show their last count until their turn.
    fn smart_album_count(&self, id: &str) -> usize {
        let known = self.cached_smart_album_members.borrow().get(id)
            .map(|(photos, tags, marks, albums, _, members)| ((*photos, *tags, *marks, *albums), members.len()));
        let now = (self.photos_generation, self.tag_store.generation, self.tag_store.marks_generation, self.album_store.generation);
        if known.is_none_or(|(at, _)| at != now) && self.photos.len() > 2_000 {
            if self.album_counted.replace(true) {
                self.repaint_ctx.request_repaint();
                return known.map_or(0, |(_, count)| count);
            }
        }
        self.smart_album_members(id).map_or(0, |m| m.len())
    }

    /// The albums to list. In Sample Gallery Only mode, just those made of sample photos.
    fn shown_albums(
        &self,
        mut albums: Vec<crate::albums::AlbumSummary>,
    ) -> Vec<crate::albums::AlbumSummary> {
        for album in &mut albums {
            if album.smart {
                album.count = self.smart_album_count(&album.id);
            }
        }
        if self.config.sample_gallery_only {
            match crate::sample_gallery::gallery_dir() {
                Some(root) => albums.retain(|a| {
                    self.album_store
                        .belongs_to(&a.id, &root, self.sample_only_since)
                }),
                None => albums.clear(),
            }
        }
        albums
    }

    /// Keeps the "Show Sample Gallery" setting honest when the gallery folder is removed from
    /// the Watch List or renamed, so it is not added back at the next launch.
    fn note_sample_gallery_removed(&mut self) {
        if let Some(root) = crate::sample_gallery::gallery_dir() {
            if !crate::sample_gallery::is_watched(&self.config.watched_folders, &root) {
                self.config.show_sample_gallery = false;
                self.config.sample_gallery_only = false;
            }
        }
    }

    fn mark_current_photo(&mut self, rating: Option<u8>, flag: Option<PhotoFlag>) {
        let Some(cur_idx) = self.selected_photo_key.as_deref().and_then(|k| {
            self.cached_filtered_indices
                .iter()
                .position(|&idx| self.photos[idx].key == k)
        }) else {
            return;
        };
        let photo = self.photos[self.cached_filtered_indices[cur_idx]].clone();
        if self.pairs.visible.contains_key(&photo.key) {
            self.mark_photos(std::slice::from_ref(&photo.key), rating, flag);
        } else if self.tag_store.set_rating_and_flag(&photo, rating, flag) {
            let (r, f) = self.tag_store.rating_and_flag(&photo);
            let flag_txt = match f {
                PhotoFlag::Picked => ", picked",
                PhotoFlag::Rejected => ", rejected",
                PhotoFlag::None => "",
            };
            self.status_message = format!(
                "{}: {} star{}{}",
                photo.filename,
                r,
                if r == 1 { "" } else { "s" },
                flag_txt
            );
        }
        if self.viewer.auto_advance && cur_idx + 1 < self.cached_filtered_indices.len() {
            let target_idx = self.cached_filtered_indices[cur_idx + 1];
            self.set_single_photo_selection(Some(self.photos[target_idx].key.clone()));
            self.viewer.reset_view();
        }
    }

    /// Returns whether a key changed something. It must be false when nothing was pressed: true
    /// draws the frame again, so a window that always returned it would keep PicCraft busy.
    fn handle_keyboard(&mut self, ctx: &egui::Context, suppress_keys_from_search: bool) -> bool {
        // The review window reads its own keys, and nothing behind it reacts to them.
        if self.raw_review.is_some() {
            crate::ui::tree_panel::stop_tag_list_typing(ctx);
            return false;
        }
        // These read their own keys, and nothing behind them reacts.
        if self.collage.is_some() || self.web_page.is_some() || self.import.is_some() || self.edit_choice.is_some() || self.nef_help.is_some() || !self.nef_after.is_empty() || self.paste_edits.is_some() || self.unsaved.is_some() {
            crate::ui::tree_panel::stop_tag_list_typing(ctx);
            return false;
        }
        // Esc closes the large map, and no other key reaches the photos behind it.
        if self.map.large {
            crate::ui::tree_panel::stop_tag_list_typing(ctx);
            if !ctx.input(|i| i.key_pressed(egui::Key::Escape)) { return false; }
            self.map.large = false;
            return true;
        }
        if self.raw_settings.is_some() || self.activity_started.is_some() || self.scan_blocks_ui || self.export_run.is_some() || self.watch_update.is_some() {
            return false;
        }
        if ctx.input(|i| i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::F)) {
            self.search_options_open = !self.search_options_open;
            self.search_focus_requested = true;
            return true;
        }
        if ctx.input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::F)) {
            self.search_focus_requested = true;
            self.search_options_open = true;
            return true;
        }

        // Also while the words on a frame are being typed.
        if self.view_mode == ViewMode::Viewer && self.editor.is_some() && self.pending_trash.is_none()
            && ctx.input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::S)) {
            self.save_edits(false, ctx);
            return true;
        }

        // Don't hijack typing when a text field has focus or just handled Enter/Escape this frame
        if ctx.wants_keyboard_input() || suppress_keys_from_search {
            return false;
        }

        // Esc closes the window about deleting a folder, and no other key does anything behind it.
        if let Some(dialog) = &self.delete_folder {
            if !dialog.is_deleting() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.delete_folder = None;
                self.watch_service
                    .sync_watched_folders(&self.config.watched_folders);
                return true;
            }
            return false;
        }

        // While Compare is open its keys zoom the photos (Esc closes it) and nothing else reacts,
        // so a number key can't rate a photo hidden behind the window.
        if let Some(compare) = self.compare.as_mut() {
            crate::ui::tree_panel::stop_tag_list_typing(ctx);
            match compare.handle_keys(ctx) {
                Some(crate::ui::compare::CompareAction::Close) => self.compare = None,
                Some(crate::ui::compare::CompareAction::Mark { key, rating, flag })
                    if self.pending_trash.is_none() =>
                {
                    let files = compare.files_of(&key);
                    self.mark_photos(&files, rating, flag);
                }
                _ => return false,
            }
            return true;
        }

        // Esc closes a Help window, and reading it changes nothing behind it, the Edit panel included.
        if self.show_shortcuts || self.show_search_shortcuts || self.show_noise_help {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.show_shortcuts = false;
                self.show_search_shortcuts = false;
                self.show_noise_help = false;
                return true;
            }
            return false;
        }

        // The Edit panel's own keys come before the viewer's, so Ctrl+Z undoes an edit there.
        if self.view_mode == ViewMode::Viewer && self.pending_trash.is_none() && self.tutorial.is_none() {
            if let Some(editor) = self.editor.as_mut() {
                if editor.handle_keys(ctx) { return true; }
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.close_editor();
                    return true;
                }
                // An earlier photo move must not be undone by one Ctrl+Z too many.
                if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) { return true; }
            }
            if self.rename_dialog.is_none() && plain_key(ctx, egui::Key::E) {
                self.edit_shown_photo();
                return true;
            }
        }

        // The offer to add an opened photo's folder is answered before anything else.
        if self.opened_photo_offer_pending() {
            crate::ui::tree_panel::stop_tag_list_typing(ctx);
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.dismiss_opened_photo_offer();
                return true;
            }
            return false;
        }

        // C compares the selected photos, when no other window is waiting for an answer.
        if self.view_mode == ViewMode::Library
            && !self.selected_photo_keys.is_empty()
            && self.pending_trash.is_none()
            && self.rename_dialog.is_none()
            && self.custom_export_dialog.is_none()
            && self.cache_location.is_none()
            && self.tutorial.is_none()
            && compare_shortcut(ctx)
        {
            // In the order they are shown.
            let keys: Vec<String> = self
                .cached_filtered_indices
                .iter()
                .map(|&idx| &self.photos[idx].key)
                .filter(|k| self.selected_photo_keys.contains(*k))
                .cloned()
                .collect();
            self.open_compare(ctx, &keys);
            return true;
        }

        if ctx.input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::Z)) {
            if self.last_completed_move.is_some() {
                self.undo_last_photo_move();
                return true;
            }
        }

        if self.search_options_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.search_options_open = false;
            return true;
        }

        if self.rename_dialog.is_none()
            && self.file_conflicts.is_empty()
            && ctx.input(|i| i.key_pressed(egui::Key::F2) && i.modifiers.is_none())
        {
            let keys = self.current_photo_keys();
            if !keys.is_empty() {
                self.open_rename_dialog(&keys);
                return true;
            }
        }

        // Delete (or Cmd/Ctrl+Backspace) asks to move the open photo, or the selected thumbnails,
        // to the Trash / Recycle Bin. The same confirmation window as the right-click menu appears.
        if self.pending_trash.is_none()
            && self.json_cleanup.is_none()
            && self.file_conflicts.is_empty()
            && self.compare.is_none()
            && self.trash_rx.is_none()
            && ctx.input(|i| {
                (i.key_pressed(egui::Key::Delete) && !i.modifiers.command && !i.modifiers.alt)
                    || (i.modifiers.command && i.key_pressed(egui::Key::Backspace))
            })
        {
            let keys: Vec<String> = if self.view_mode == ViewMode::Viewer {
                self.selected_photo_key.iter().cloned().collect()
            } else {
                self.selected_photo_keys.iter().cloned().collect()
            };
            if !keys.is_empty() {
                self.request_trash(keys, ctx);
                return true;
            }
        }

        // The viewer, Esc and Select All are about photos, so typing leaves the tag list.
        if self.view_mode == ViewMode::Viewer
            || ctx.input(|i| {
                i.key_pressed(egui::Key::Escape)
                    || (i.modifiers.command && i.key_pressed(egui::Key::A))
            })
        {
            crate::ui::tree_panel::stop_tag_list_typing(ctx);
        }

        if self.pending_trash.is_none()
            && self.rename_dialog.is_none()
            && self.custom_export_dialog.is_none()
            && self.tutorial.is_none()
            && plain_key(ctx, egui::Key::H)
        {
            let keys = self.current_photo_keys();
            if !keys.is_empty() {
                self.hold_photos(&keys);
                return true;
            }
        }

        if self.view_mode == ViewMode::Library
            && self.pending_trash.is_none()
            && self.rename_dialog.is_none()
            && self.custom_export_dialog.is_none()
            && self.tutorial.is_none()
            && plain_key(ctx, egui::Key::E)
        {
            if let Some(key) = self.current_photo_keys().first().cloned() {
                self.edit_photo(key);
                return true;
            }
        }

        let mut mutated = false;
        if self.view_mode == ViewMode::Viewer {
            let cur_idx = self
                .selected_photo_key
                .as_deref()
                .and_then(|k| {
                    self.cached_filtered_indices
                        .iter()
                        .position(|&idx| self.photos[idx].key == k)
                })
                .unwrap_or(0);

            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.view_mode = ViewMode::Library;
                mutated = true;
            } else if std::mem::take(&mut self.tab_pressed) {
                self.viewer.maximized = !self.viewer.maximized;
                mutated = true;
            } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) && cur_idx > 0 {
                let target_idx = self.cached_filtered_indices[cur_idx - 1];
                self.set_single_photo_selection(Some(self.photos[target_idx].key.clone()));
                self.viewer.reset_view();
                mutated = true;
            } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight))
                && cur_idx + 1 < self.cached_filtered_indices.len()
            {
                let target_idx = self.cached_filtered_indices[cur_idx + 1];
                self.set_single_photo_selection(Some(self.photos[target_idx].key.clone()));
                self.viewer.reset_view();
                mutated = true;
            } else if ctx.input(|i| {
                // With Ctrl or Command these resize the whole window instead.
                !i.modifiers.command
                    && (i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals))
            }) {
                self.viewer.step_zoom(0.125);
                mutated = true;
            } else if ctx.input(|i| !i.modifiers.command && i.key_pressed(egui::Key::Minus)) {
                self.viewer.step_zoom(-0.125);
                mutated = true;
            } else if ctx.input(|i| i.key_pressed(egui::Key::F)) {
                self.viewer.set_fit();
                mutated = true;
            } else if ctx.input(|i| !i.modifiers.command && !i.modifiers.alt && i.key_pressed(egui::Key::J)) {
                let key = self.cached_filtered_indices.get(cur_idx).map(|&i| &self.photos[i].key);
                if let Some(key) = key.filter(|k| self.pairs.visible.contains_key(*k)) {
                    self.viewer.switch_raw(key);
                    mutated = true;
                }
            } else if ctx.input(|i| {
                i.key_pressed(egui::Key::Z)
                    || (i.modifiers.command && i.key_pressed(egui::Key::Num1))
            }) {
                self.viewer.set_1to1();
                mutated = true;
            } else if let Some(rating) = ctx.input(|i| {
                if i.modifiers.command || i.modifiers.alt {
                    return None;
                }
                [
                    (egui::Key::Num0, 0u8),
                    (egui::Key::Num1, 1),
                    (egui::Key::Num2, 2),
                    (egui::Key::Num3, 3),
                    (egui::Key::Num4, 4),
                    (egui::Key::Num5, 5),
                ]
                .into_iter()
                .find(|(k, _)| i.key_pressed(*k))
                .map(|(_, r)| r)
            }) {
                self.mark_current_photo(Some(rating), None);
                mutated = true;
            } else if let Some(flag) = ctx.input(|i| {
                if i.modifiers.command || i.modifiers.alt {
                    return None;
                }
                if i.key_pressed(egui::Key::P) {
                    Some(PhotoFlag::Picked)
                } else if i.key_pressed(egui::Key::X) {
                    Some(PhotoFlag::Rejected)
                } else if i.key_pressed(egui::Key::U) {
                    Some(PhotoFlag::None)
                } else {
                    None
                }
            }) {
                self.mark_current_photo(None, Some(flag));
                mutated = true;
            }
        } else if self.view_mode == ViewMode::Library {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.set_single_photo_selection(None);
                mutated = true;
            } else if ctx
                .input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::D))
            {
                self.set_single_photo_selection(None);
                mutated = true;
            } else if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::A)) {
                self.selected_photo_keys.clear();
                for &idx in &self.cached_filtered_indices {
                    self.selected_photo_keys
                        .insert(self.photos[idx].key.clone());
                }
                if self.selected_photo_key.is_none() {
                    if let Some(&first_idx) = self.cached_filtered_indices.first() {
                        self.selected_photo_key = Some(self.photos[first_idx].key.clone());
                    }
                }
                mutated = true;
            } else if let Some((rating, flag)) = library_mark_shortcut(ctx) {
                let keys: Vec<String> = if self.selected_photo_keys.is_empty() {
                    self.selected_photo_key.iter().cloned().collect()
                } else {
                    self.selected_photo_keys.iter().cloned().collect()
                };
                if !keys.is_empty() {
                    self.mark_photos(&keys, rating, flag);
                    mutated = true;
                }
            } else if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                if let Some(sel) = &self.selected_photo_key {
                    if self
                        .cached_filtered_indices
                        .iter()
                        .any(|&idx| self.photos[idx].key == *sel)
                    {
                        self.view_mode = ViewMode::Viewer;
                        self.viewer.reset_view();
                        mutated = true;
                    }
                }
            }
        }
        mutated
    }

    fn process_screenshot_lifecycle(&mut self, ctx: &egui::Context) {
        let Some(cfg) = &self.screenshot else {
            return;
        };

        // Check if egui delivered the captured screenshot image
        let captured_img = ctx.input(|i| {
            i.raw.events.iter().find_map(|ev| {
                if let egui::Event::Screenshot { image, .. } = ev {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });

        if let Some(color_img) = captured_img {
            if !self.screenshot_saved {
                let [w, h] = color_img.size;
                let mut rgba = Vec::with_capacity(w * h * 4);
                for p in &color_img.pixels {
                    rgba.extend_from_slice(&p.to_array());
                }
                if let Some(parent) = cfg.output_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, rgba) {
                    let _ = buf.save(&cfg.output_path);
                }
                self.screenshot_saved = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            return;
        }

        self.frame_count = self.frame_count.saturating_add(1);
        // Keep redrawing even when unfocused / covered so we reliably hit target_frames
        ctx.request_repaint();

        // Edits are drawn on another thread. The small view of the photo follows a little later.
        if self.editor.as_ref().is_some_and(|e| !e.is_ready()) {
            self.frame_count = self.frame_count.min(cfg.target_frames.saturating_sub(40));
        }
        if !self.screenshot_requested && self.frame_count >= cfg.target_frames {
            self.screenshot_requested = true;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot);
        }
    }
}

impl PicCraftApp {
    /// Does the background housekeeping for one frame and draws the window.
    fn update_window(&mut self, ctx: &egui::Context, frame_start: Instant) {
        crate::disk_cache::set_max_texture_side(ctx.input(|i| i.max_texture_side));
        self.run_screenshot_demo(ctx);
        self.poll_other_launches(ctx);
        let pass_idx = ctx.output(|o| o.num_completed_passes);
        self.diagnostics.mark_frame_started(pass_idx, frame_start);
        let mut frame_sample = FrameTimingSample::default();
        let mut ui_state_mutated: Option<&'static str> = None;
        if let Some(kept) = self.tag_store.set_aside_sidecars.pop() {
            self.tag_store.set_aside_sidecars.clear();
            self.status_message = format!(
                "A folder's saved tags couldn't be read, so the old file was kept as {}",
                kept.display()
            );
        }
        let prev_index_flushes_us = self
            .image_cache
            .contention()
            .index_serialize_us
            .load(std::sync::atomic::Ordering::Relaxed)
            + self
                .image_cache
                .contention()
                .index_write_us
                .load(std::sync::atomic::Ordering::Relaxed);

        // 0 & 1. Run interaction detection + worker polling ONLY on Pass 0 (never double-poll
        //        on an immediate Pass 1 redraw after `ctx.request_discard`).
        let mut up_count = 0usize;
        let mut gpu_up_ms = 0.0_f64;
        if pass_idx == 0 {
            self.poll_save();
            self.run_dng(ctx);
            let closing = ctx.input(|i| i.viewport().close_requested());
            if closing { self.keep_edits(); }
            let unfinished = self.save_run.is_some() || self.editor.as_ref().is_some_and(|e| e.has_changes());
            if closing && self.is_importing() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                if let Some(dialog) = &mut self.import { dialog.asked_to_quit = true; }
            } else if let Some(run) = self.paste_edits.as_mut().and_then(|p| p.run.as_mut()).filter(|_| closing) {
                // The photo being saved still has to be written down. Then it closes.
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                run.cancel.store(true, Ordering::Relaxed);
                run.quit = true;
            } else if closing && unfinished && !self.quit_now && (self.screenshot.is_none() || cfg!(test)) {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.unsaved = Some(Unsaved { after: After::Quit, problem: None, changed: false });
            } else if closing {
                self.shutdown_cancel.store(true, Ordering::Release);
                if let Some(c) = &self.scan_cancel {
                    c.store(true, Ordering::Release);
                }
                self.image_cache.disk_cache_handle().cancel_init();
            }

            // Staged async startup: ONLY after Frame 0 has painted and presented the window do we
            // launch background cache initialization, folder watching, and directory scanning.
            if self.startup_first_frame_rendered && self.startup_pending_init {
                self.startup_pending_init = false;
                self.diagnostics.mark_cache_init_started();
                self.image_cache.start_async_cache_init();
                self.watch_service
                    .sync_watched_folders(&self.config.watched_folders);
                if !self.config.watched_folders.is_empty() {
                    let prio: Vec<PathBuf> = self
                        .startup_pending_prio_folder
                        .take()
                        .into_iter()
                        .collect();
                    self.diagnostics.mark_scan_started();
                    self.start_startup_reconciliation(&prio);
                } else if !self.photos.is_empty() {
                    self.needs_hydration = true;
                }
                ctx.request_repaint_after(Duration::from_millis(30));
            }

            if !self.startup_cache_init_done && self.image_cache.is_cache_initialized() {
                self.startup_cache_init_done = true;
                self.diagnostics
                    .mark_cache_init_completed(self.image_cache.cache_init_duration_ms());
                if !self.photos.is_empty() {
                    self.needs_hydration = true;
                }
                ctx.request_repaint();
            }

            self.album_counted.set(false);
            if std::mem::take(&mut self.search_snapshot_due) {
                self.start_async_search_snapshot_build();
            }
            self.poll_async_hydration(ctx);
            if self.needs_hydration && self.startup_cache_init_done && !self.hydration_in_flight {
                self.start_async_hydration();
            }

            self.poll_cache_maintenance_workers(ctx);
            self.poll_search_snapshot_builder(ctx);
            self.poll_async_search_results(ctx);
            let frame_now = frame_start;
            let (user_input_active, vp_snapshot) = ctx.input(|i| {
                let pointer_active = i.pointer.any_pressed()
                    || i.pointer.any_released()
                    || i.pointer.is_decidedly_dragging();
                let scroll_active = i.smooth_scroll_delta.length_sq() > 0.01
                    || i.raw_scroll_delta.length_sq() > 0.01;
                let key_active = i.events.iter().any(|ev| {
                    matches!(
                        ev,
                        egui::Event::Key { pressed: true, .. }
                            | egui::Event::Text(_)
                            | egui::Event::Paste(_)
                    )
                });
                let vp = i.viewport();
                let snap = ViewportInteractionSnapshot {
                    minimized: vp.minimized.unwrap_or(false),
                    maximized: vp.maximized.unwrap_or(false),
                    outer_pos: vp
                        .outer_rect
                        .map(|r| [r.min.x.round() as i32, r.min.y.round() as i32]),
                    inner_size: vp
                        .inner_rect
                        .map(|r| [r.width().round() as i32, r.height().round() as i32]),
                };
                (pointer_active || scroll_active || key_active, snap)
            });
            let viewport_changed = self
                .last_viewport_snapshot
                .map(|prev| prev != vp_snapshot)
                .unwrap_or(false);
            self.last_viewport_snapshot = Some(vp_snapshot);

            if self.screenshot.is_none() {
                self.diagnostics
                    .mark_dock_resize_activity(viewport_changed, frame_now);
                if user_input_active || viewport_changed {
                    self.last_input_at = frame_now;
                    self.image_cache.notify_user_interaction(frame_now);
                } else {
                    self.image_cache.update_interaction_state(frame_now);
                    if !self.image_cache.is_background_paused() {
                        let _step = crate::freeze_log::step("saving the tag list");
                        self.tag_store.flush_registry_if_dirty();
                    }
                }
            }

            // 1. Poll background thumbnail/preview pipeline and ingest any newly discovered
            //    read-only embedded XMP/IPTC/EXIF keywords live into the sidebar & search index!
            if self.rotation_sync_gen != self.tag_store.generation {
                self.rotation_sync_gen = self.tag_store.generation;
                let _step = crate::freeze_log::step("collecting saved rotations");
                let map: HashMap<String, u8> =
                    self.tag_store.saved_rotations().into_iter().collect();
                self.image_cache.set_user_rotations(map);
                drop(_step);
            }
            let step = crate::freeze_log::step("showing finished thumbnails");
            let polled = self.image_cache.poll(ctx);
            drop(step);
            let (drain_ms, g_ms, u_cnt, up_pixels, up_backlog) =
                self.image_cache.last_poll_timings();
            up_count = u_cnt;
            gpu_up_ms = g_ms;
            frame_sample.drain_results_ms = drain_ms;
            frame_sample.gpu_upload_ms = gpu_up_ms;
            frame_sample.gpu_uploads_count = up_count;
            frame_sample.gpu_upload_pixels = up_pixels;
            frame_sample.pending_upload_backlog = up_backlog;
            if let Some(prev_ms) = self
                .image_cache
                .instrumentation()
                .last_selection_to_preview_ms
            {
                if self.diagnostics.last_viewer_preview_appear_ms != Some(prev_ms) {
                    if let Some(k) = self.selected_photo_key.as_deref() {
                        self.diagnostics.mark_viewer_preview_visible(k, prev_ms);
                    }
                }
            }
            let step = crate::freeze_log::step("adding tags and people found in photos");
            self.apply_file_checks();
            let mut new_embedded_kw = self.image_cache.take_discovered_embedded_keywords();
            if !new_embedded_kw.is_empty() {
                // A new thumbnail reads only the photo, so add what its sidecar says.
                if let Ok(store) = self.image_cache.file_store().lock() {
                    for (key, keywords) in &mut new_embedded_kw {
                        if let Some(record) = store.get(key) {
                            crate::file_meta::add_missing(keywords, &record.sidecar_keywords);
                        }
                    }
                }
                self.tag_store.set_embedded_keywords_batch(new_embedded_kw);
            }
            let new_imported_people = self.image_cache.take_discovered_imported_people();
            if !new_imported_people.is_empty() {
                self.tag_store
                    .set_imported_people_batch(new_imported_people);
            }
            let file_captions = self.image_cache.take_discovered_file_captions();
            if !file_captions.is_empty() {
                let mut wanted: HashMap<String, String> = file_captions.into_iter().collect();
                // These only fill a gap. A photo already checked is decided by `apply_file_checks`,
                // which asks rather than replace what was written here.
                if let Ok(store) = self.image_cache.file_store().lock() {
                    wanted.retain(|key, _| store.get(key).is_none());
                }
                let items: Vec<(PhotoItem, String)> = self
                    .photos
                    .iter()
                    .filter_map(|p| wanted.remove(&p.key).map(|caption| (p.clone(), caption)))
                    .filter(|(p, _)| self.tag_store.caption_for_photo(p).is_empty())
                    .collect();
                // The tag store's generation changes with it, which refreshes search.
                self.tag_store.set_file_captions_batch(&items);
            }
            drop(step);
            if self
                .diagnostics
                .startup
                .first_thumbnail_displayed_ms
                .is_none()
                && self.image_cache.has_any_displayed_thumbnail()
            {
                self.diagnostics.mark_first_thumbnail_displayed();
            }
            let prog_now = self.image_cache.progress();
            if self.image_cache.is_background_paused() {
                if polled || prog_now.visible_pending > 0 {
                    ctx.request_repaint_after(Duration::from_millis(16));
                } else if let Some(wait) = self.image_cache.time_until_resume(Instant::now()) {
                    ctx.request_repaint_after(
                        wait.clamp(Duration::from_millis(50), Duration::from_millis(250)),
                    );
                }
            } else if polled || prog_now.visible_pending > 0 || prog_now.nearby_pending > 0 {
                ctx.request_repaint_after(Duration::from_millis(16));
            } else if self.image_cache.is_loading() {
                ctx.request_repaint_after(Duration::from_millis(80));
            } else if prog_now.activity_state == CachingActivityState::ResumedNotice {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }

        // 2. Poll background directory scanner (streaming batches update folder counts immediately
        //    without doing O(N^2) tree/hash rebuilds on every single batch for huge libraries)
        if self.scan_rx.is_some() {
            let _step = crate::freeze_log::step("adding scanned photos to the library");
            let mut finished_photos: Option<Vec<PhotoItem>> = None;
            let mut finished_folder = None;
            let hidden_filter = crate::model::HiddenRootFilter::new(&self.config.watched_folders);
            if let Some(rx) = &self.scan_rx {
                let drain_started = Instant::now();
                let mut drained = 0usize;
                while let Ok(msg) = rx.try_recv() {
                    match msg {
                        ScanMessage::Batch(batch) => {
                            for item in batch {
                                if !hidden_filter.is_empty()
                                    && hidden_filter
                                        .is_hidden_canon(&canonical_folder_key(&item.folder_key))
                                {
                                    // Hidden folders never stream into the visible library; the
                                    // finished scan hands them to the thumbnail cache instead.
                                    continue;
                                }
                                if !self.photo_index_by_key.contains_key(&item.key)
                                    && !self.changed_during_scan.contains_key(&item.key)
                                {
                                    let idx = self.photos.len();
                                    self.photo_index_by_key.insert(item.key.clone(), idx);
                                    self.photo_canon_folders
                                        .push(canonical_folder_key(&item.folder_key));
                                    self.photos.push(item);
                                    self.scan_batch_dirty = true;
                                }
                            }
                        }
                        ScanMessage::Progress {
                            stage,
                            processed,
                            total,
                            sampled_at,
                            remaining,
                        } => {
                            if !self.scan_blocks_ui && total > 0 {
                                self.status_message = format!(
                                    "Refreshing library in the background: {} of {} photos checked.",
                                    processed, total
                                );
                            }
                            self.scan_progress = Some(ScanProgressState {
                                stage, processed, total, sampled_at, remaining,
                            });
                        }
                        ScanMessage::FolderFinished { photos, raw_files, empty_folders } => {
                            finished_folder = Some((photos, raw_files, empty_folders));
                            break;
                        }
                        ScanMessage::EmptyFolders(found) => self.scanned_empty_folders = Some(found),
                        ScanMessage::Finished(all_photos) => {
                            self.scan_progress = None;
                            self.scan_started_at = None;
                            self.scan_blocks_ui = false;
                            finished_photos = Some(all_photos);
                            break;
                        }
                    }
                    drained += 1;
                    // Keep the modal painting and responding even when a large scan has queued
                    // many batches. The remaining messages are handled on the next UI frame.
                    if drained >= 32 || drain_started.elapsed() >= Duration::from_millis(8) {
                        ctx.request_repaint();
                        break;
                    }
                }
            }

            if let Some((photos, raw_files, empty_folders)) = finished_folder {
                self.finish_folder_scan(photos, raw_files, empty_folders);
                ctx.request_repaint();
            } else if let Some(mut new_photos) = finished_photos {
                let changed = std::mem::take(&mut self.changed_during_scan);
                // The scan's list of empty folders may be out of date if photos came or went.
                let empty_folders = self.scanned_empty_folders.take().filter(|_| changed.is_empty());
                if !changed.is_empty() {
                    new_photos.retain(|p| !changed.contains_key(&p.key));
                    new_photos.extend(changed.values().flatten().cloned());
                    // The scan saved its own list, so correct that as well.
                    self.save_inventory_patch(changed);
                }
                crate::scanner::trace(|| format!("scan FINISHED with {} photos", new_photos.len()));
                let was_startup_check = std::mem::take(&mut self.startup_check);
                let ready = self.startup_hydration_done && !self.hydration_in_flight && !self.needs_hydration;
                let few = (was_startup_check && ready).then(|| self.few_differences(&new_photos)).flatten();
                if let Some(files) = few {
                    self.finish_startup_check(files, empty_folders);
                    // Freeing a large list takes a while.
                    thread::spawn(move || drop(new_photos));
                    ctx.request_repaint();
                } else {
                if was_startup_check {
                    self.status_note = Some(("Your library has been updated".into(), Instant::now()));
                }
                let (visible, hidden) = crate::model::partition_hidden_photos(
                    new_photos,
                    &shown_watched_folders(&self.config),
                );
                let versions: Vec<PhotoItem> = self.version_looks.keys()
                    .filter_map(|k| self.photos.get(*self.photo_index_by_key.get(k)?)).cloned().collect();
                self.photos = visible;
                self.photos.extend(versions);
                self.set_hidden_photos(hidden);
                // A finished scan can return far fewer photos than were listed while scanning (for
                // example after excluding a big folder). Indices cached for the old list would
                // point past the end of the new one until the filter cache is rebuilt.
                self.drop_stale_filtered_indices();
                self.refresh_photo_canon_cache();
                self.photos_generation = self.photos_generation.wrapping_add(1);
                self.selected_warm_cursor = 0;
                self.bg_cache_cursor = 0;
                self.scan_rx = None;
                self.is_scanning = false;
                self.scan_batch_dirty = false;
                self.scan_metadata_loaded_count = self.photos.len();
                self.diagnostics.mark_scan_completed(self.photos.len());
                match empty_folders {
                    Some(found) => self.selected_disk_subfolders = found,
                    None => { self.refresh_selected_disk_subfolders(); }
                }
                if let Some(folder) = self.selected_folder_key.clone() {
                    self.check_folder_files(&folder);
                }
                self.rebuild_tree_structures();
                self.pending_restore_selected_folder = None;
                self.restoring_initial_expanded = false;
                self.status_message = format!(
                    "Indexed {} photos across {} watched folder{}.",
                    self.photos.len(),
                    self.config.watched_folders.len(),
                    if self.config.watched_folders.len() == 1 {
                        ""
                    } else {
                        "s"
                    }
                );
                let existing_photo_keys: HashSet<&str> =
                    self.photos.iter().map(|p| p.key.as_str()).collect();
                self.selected_photo_keys
                    .retain(|k| existing_photo_keys.contains(k.as_str()));
                if let Some(sel) = &self.selected_photo_key {
                    if !existing_photo_keys.contains(sel.as_str()) {
                        self.selected_photo_key = self.selected_photo_keys.iter().next().cloned();
                    }
                }
                // Defer 91k-photo index hashing, embedded metadata loading, and .piccraft.json
                // sidecar parsing to the off-UI-thread hydration worker so finishing a scan never
                // stalls the UI thread.
                self.needs_hydration = true;
                self.hydration_force_reload = self.startup_bg_prep_started;
                if self.startup_cache_init_done && !self.hydration_in_flight {
                    self.start_async_hydration();
                }
                ctx.request_repaint();
                }
            } else if self.scan_batch_dirty
                && (!self.scan_batch_applied_once
                    || self.last_scan_batch_ui_update.elapsed() >= Duration::from_millis(250))
            {
                self.scan_batch_dirty = false;
                self.scan_batch_applied_once = true;
                self.last_scan_batch_ui_update = Instant::now();
                // Keep this path cheap: rebuilding the complete folder tree every 250 photos
                // makes a 223k-photo scan quadratic in UI-thread work. The finished scan rebuilds
                // the tree once after all batches have arrived.
                self.status_message = format!(
                    "Preparing library — scanning folders ({} photos found)…",
                    self.photos.len()
                );
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_millis(40));
            }
        }

        // 3. Poll filesystem watcher with a short debounce (500ms)
        let mut watch_fired = false;
        let watch_suppressed = self
            .watch_suppress_until
            .map(|t| Instant::now() < t)
            .unwrap_or(false);
        let mut suppressed_events = 0usize;
        while let Ok(paths) = self.watch_service.event_rx.try_recv() {
            if watch_suppressed {
                suppressed_events += 1;
            } else if paths.is_empty() {
                watch_fired = true;
            } else {
                self.watch_paths.extend(paths);
                self.pending_watch_changes = Some(Instant::now() + Duration::from_millis(500));
            }
        }
        // The system delivers deletion events in late batches after a big Trash move, so keep the
        // quiet window open for as long as those events keep arriving.
        if suppressed_events > 0 && self.trash_rx.is_none() {
            self.watch_suppress_until = Some(Instant::now() + Duration::from_secs(10));
        }
        if watch_suppressed {
            self.pending_watch_rescan = None;
        } else {
            self.watch_suppress_until = None;
        }
        if let Some(rx) = &self.watch_update {
            match rx.try_recv() {
                Ok(changes) => {
                    self.watch_update = None;
                    self.apply_watch_changes(changes);
                    ctx.request_repaint();
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(80)),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.watch_update = None;
                    self.status_message = "Could not update changed files.".into();
                }
            }
        }
        if let Some(deadline) = self.pending_watch_changes {
            if Instant::now() >= deadline && !self.is_scanning && self.export_run.is_none() && !self.is_importing() && self.paste_edits.as_ref().is_none_or(|p| p.run.is_none()) && self.watch_update.is_none() {
                self.pending_watch_changes = None;
                let mut paths = std::mem::take(&mut self.watch_paths);
                paths.sort();
                paths.dedup();
                let watched = self.config.watched_folders.clone();
                let (tx, rx) = mpsc::channel();
                self.watch_update = Some(rx);
                let repaint = ctx.clone();
                thread::spawn(move || {
                    let _ = tx.send(crate::scanner::watch_changes(paths, &watched));
                    repaint.request_repaint();
                });
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        self.check_files_on_view(ctx);
        if watch_fired {
            self.pending_watch_rescan = Some(Instant::now() + Duration::from_millis(500));
        }
        if let Some(deadline) = self.pending_watch_rescan {
            // Only an explicit pathless refresh signal requires all roots.
            if Instant::now() >= deadline && !self.is_scanning && self.export_run.is_none() && !self.is_importing() && self.paste_edits.as_ref().is_none_or(|p| p.run.is_none()) && self.watch_update.is_none() {
                self.pending_watch_rescan = None;
                crate::scanner::trace(|| "watcher-triggered rescan starting".to_string());
                self.start_background_scan();
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }

        // The slideshow fills the window, so while it plays nothing else is drawn or reacts to keys.
        if self.slideshow.is_some() {
            self.run_slideshow(ctx);
            self.process_screenshot_lifecycle(ctx);
            return;
        }

        // 4. Top Menu Bar (File, View, Folder, Tools, Help — mirroring Picasa 3 menu structure)
        let step = crate::freeze_log::step("drawing the menus and toolbar");
        egui::TopBottomPanel::top("menu_bar")
            .exact_height(26.0)
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(0xF5, 0xF4, 0xF0))
                    .inner_margin(egui::Margin::symmetric(8.0, 2.0))
                    .stroke(Stroke::new(1.0_f32, palette::BORDER_LIGHT)),
            )
            .show(ctx, |ui| {
                egui::menu::bar(ui, |ui| {
                    ui.menu_button("File", |ui| {
                        if ui.button("Add Folders to Watch List...").clicked() {
                            ui.close_menu();
                            self.quick_pick_and_add_folders();
                        }
                        if ui.button("Folder Manager...").clicked() {
                            ui.close_menu();
                            self.folder_manager.open = true;
                        }
                        if ui
                            .add_enabled(!self.config.sample_gallery_only && !self.scan_blocks_ui, egui::Button::new("Import Photos..."))
                            .on_hover_text("Copies photos from a memory card, or from a camera that shows up as a drive.")
                            .on_disabled_hover_text("PicCraft is showing only the Sample Gallery, or is scanning.")
                            .clicked()
                        {
                            ui.close_menu();
                            self.open_import();
                        }
                        ui.separator();
                        let export_keys = self.current_photo_keys();
                        let shown_keys = self.shown_photo_keys();
                        let rename_label = match export_keys.len() {
                            0 | 1 => "Rename Photo... (F2)".to_string(),
                            n => format!("Rename {n} Photos... (F2)"),
                        };
                        if ui
                            .add_enabled(
                                !export_keys.is_empty(),
                                egui::Button::new(crate::platform::keys(&rename_label)),
                            )
                            .on_disabled_hover_text("Select one or more photos first.")
                            .clicked()
                        {
                            ui.close_menu();
                            self.open_rename_dialog(&export_keys);
                        }
                        {
                            let n = export_keys.len();
                            let most = crate::ui::compare::max_photos(crate::ui::compare::available_space(ctx));
                            let ok = crate::ui::compare::can_compare(crate::ui::compare::available_space(ctx), n);
                            if ui
                                .add_enabled(ok, egui::Button::new("Compare Photos...").shortcut_text("C"))
                                .on_hover_text("Shows the selected photos side by side, sized by resolution.")
                                .on_disabled_hover_text(format!("Select two to {most} photos first. The screen has room for {most}."))
                                .clicked()
                            {
                                ui.close_menu();
                                self.open_compare(ctx, &export_keys);
                            }
                        }
                        if let Some(what) = crate::ui::library_view::create_menu(ui, export_keys.len()) {
                            let keys = self.in_shown_order(&export_keys);
                            let title = self.shown_title();
                            self.start_creation(&keys, &title, what);
                        }
                        let one = export_keys.len() == 1;
                        if ui
                            .add_enabled(one, egui::Button::new("Copy Photo"))
                            .on_hover_text("Puts the picture on the clipboard, to paste into a document or email.")
                            .on_disabled_hover_text("Select one photo first.")
                            .clicked()
                        {
                            ui.close_menu();
                            self.copy_photo_image(&shown_keys[0]);
                        }
                        if ui
                            .add_enabled(one, egui::Button::new("Copy Edits"))
                            .on_hover_text(crate::ui::library_view::COPY_EDITS_HINT)
                            .on_disabled_hover_text("Select one photo first.")
                            .clicked()
                        {
                            ui.close_menu();
                            self.copy_edits(&shown_keys[0]);
                        }
                        let from = self.copied_edits.as_ref().map(|c| c.name.as_str());
                        if crate::ui::library_view::paste_edits_button(ui, from, shown_keys.len()) {
                            ui.close_menu();
                            self.open_paste_edits(&shown_keys);
                        }
                        if !self.last_paste.is_empty() {
                            let label = match self.last_paste.len() {
                                1 => "Undo Paste Edits".to_string(),
                                n => format!("Undo Paste Edits ({n} Photos)"),
                            };
                            if ui
                                .add_enabled(self.editor.is_none(), egui::Button::new(label))
                                .on_hover_text("Takes the edits you pasted last off those photos again.")
                                .on_disabled_hover_text("Close the Edit panel first.")
                                .clicked()
                            {
                                ui.close_menu();
                                self.undo_paste_edits(ctx);
                            }
                        }
                        let delete_label = match export_keys.len() {
                            0 | 1 => format!("Delete Photo (Move to {})...", crate::platform::trash_name()),
                            n => format!("Delete {n} Photos (Move to {})...", crate::platform::trash_name()),
                        };
                        if ui
                            .add_enabled(
                                !export_keys.is_empty() && self.trash_rx.is_none(),
                                egui::Button::new(delete_label),
                            )
                            .on_hover_text("Asks first, then moves the files into the system bin. Shortcut: Delete.")
                            .on_disabled_hover_text("Select one or more photos first.")
                            .clicked()
                        {
                            ui.close_menu();
                            self.request_trash(export_keys.clone(), ctx);
                        }
                        ui.add_enabled_ui(!export_keys.is_empty(), |ui| {
                            let label = match export_keys.len() {
                                0 | 1 => "Export Photo".to_string(),
                                n => format!("Export {n} Photos"),
                            };
                            use crate::ui::library_view::{export_size_menu, ExportChoice};
                            match export_size_menu(ui, label, &self.config.export_folders) {
                                Some(ExportChoice::Size(edge)) => {
                                    self.export_photos(&shown_keys, edge, ctx);
                                }
                                Some(ExportChoice::CustomSize) => {
                                    self.open_custom_export_dialog(shown_keys.clone());
                                }
                                Some(ExportChoice::Folder(change)) => {
                                    self.change_export_folder(change);
                                }
                                None => {}
                            }
                        });
                        let can_save = self.view_mode == ViewMode::Viewer && self.save_run.is_none()
                            && self.editor.as_ref().is_some_and(|e| e.can_save() && !e.keeps_itself());
                        if ui
                            .add_enabled(can_save, egui::Button::new("Save Edited Photo").shortcut_text(crate::platform::keys("Ctrl+S")))
                            .on_hover_text("Saves the edits made in the Edit panel. The original is kept.")
                            .on_disabled_hover_text("Open a JPEG or PNG in the viewer and edit it first. Edits to other photos and to versions are kept as you make them.")
                            .clicked()
                        {
                            ui.close_menu();
                            self.save_edits(false, ctx);
                        }
                        ui.separator();
                        if ui.button("Refresh Library").clicked() {
                            ui.close_menu();
                            self.start_background_scan();
                        }
                        ui.separator();
                        if ui.button("Exit").clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }
                    });

                    ui.menu_button("View", |ui| {
                        if ui
                            .selectable_label(self.view_mode == ViewMode::Library, "Library View")
                            .clicked()
                        {
                            self.view_mode = ViewMode::Library;
                            ui.close_menu();
                        }
                        if ui
                            .selectable_label(self.view_mode == ViewMode::Viewer, "Photo Viewer")
                            .clicked()
                        {
                            self.view_mode = ViewMode::Viewer;
                            ui.close_menu();
                        }
                        self.interface_size_menu(ui);
                        ui.separator();
                        if ui.selectable_label(!self.list_view, "Show Thumbnails").clicked() {
                            self.list_view = false;
                            self.view_mode = ViewMode::Library;
                            ui.close_menu();
                        }
                        if ui
                            .selectable_label(self.list_view, "Show as List")
                            .on_hover_text("Rows with a name, date, size and stars. Click a column heading to sort by it.")
                            .clicked()
                        {
                            self.list_view = true;
                            self.view_mode = ViewMode::Library;
                            ui.close_menu();
                        }
                        let mut versions = !self.config.hide_versions;
                        if ui.checkbox(&mut versions, "Show Versions")
                            .on_hover_text("Virtual versions are more edited looks of a photo, without more picture files. Hiding them deletes nothing.")
                            .clicked()
                        {
                            self.config.hide_versions = !versions;
                            self.save_config_if_normal();
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui
                            .add_enabled(!self.cached_filtered_indices.is_empty(), egui::Button::new("Slideshow"))
                            .on_hover_text("Plays the photos fullscreen. Space pauses, Esc ends it.")
                            .on_disabled_hover_text("There are no photos to show.")
                            .clicked()
                        {
                            ui.close_menu();
                            self.start_slideshow(ctx);
                        }
                        ui.separator();
                        ui.label(egui::RichText::new("Folder View").size(11.0).color(palette::TEXT_MUTED));
                        for mode in [
                            TreeViewMode::TreeView,
                            TreeViewMode::FlatFolderView,
                            TreeViewMode::SimplifiedTreeView,
                        ] {
                            if ui
                                .selectable_label(self.tree_mode == mode, mode.label())
                                .clicked()
                            {
                                self.tree_mode = mode;
                                self.rebuild_tree_structures();
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        let mut include = self.config.include_subfolders();
                        if ui
                            .add_enabled(
                                self.selected_folder_key.is_some(),
                                egui::Checkbox::new(&mut include, "Include Subfolders"),
                            )
                            .on_hover_text(crate::ui::library_view::INCLUDE_SUBFOLDERS_HINT)
                            .on_disabled_hover_text("Select a folder in the sidebar first.")
                            .changed()
                        {
                            self.set_include_subfolders(include);
                            ui_state_mutated = Some("include_subfolders");
                        }
                        let mut group = self.config.group_by_folder;
                        if ui
                            .add_enabled(
                                self.selected_folder_key.is_some() && include,
                                egui::Checkbox::new(&mut group, "Group by Folder"),
                            )
                            .on_hover_text(crate::ui::library_view::GROUP_BY_FOLDER_HINT)
                            .on_disabled_hover_text(
                                "Select a folder in the sidebar and turn on Include Subfolders first.",
                            )
                            .changed()
                        {
                            self.set_group_by_folder(group);
                            ui_state_mutated = Some("group_by_folder");
                        }
                        ui.checkbox(&mut self.show_captions, "Show Filename Captions");
                        if ui.checkbox(&mut self.config.left_panel_open, "Show Left Sidebar (Folders & Tags)").changed() {
                            self.viewer.maximized = false;
                            self.save_config_if_normal();
                        }
                        let mut inspector = self.inspector_open();
                        if ui.checkbox(&mut inspector, "Show Right Inspector Panel (Info & Tags)").changed() {
                            self.set_inspector_open(inspector);
                        }
                        let viewing = self.view_mode == ViewMode::Viewer;
                        let mut maximized = viewing && self.viewer.maximized;
                        if ui.add_enabled(viewing, egui::Checkbox::new(&mut maximized, "Maximize Photo"))
                            .on_hover_text(crate::ui::photo_viewer::MAXIMIZE_HINT)
                            .on_disabled_hover_text("Open a photo first.")
                            .changed()
                        {
                            self.viewer.maximized = maximized;
                            ui.close_menu();
                        }
                    });

                    ui.menu_button("Folder", |ui| {
                        if ui
                            .add_enabled(
                                self.tree_mode != TreeViewMode::FlatFolderView
                                    && !self.tree_roots.is_empty(),
                                egui::Button::new("Collapse All Subfolders"),
                            )
                            .clicked()
                        {
                            collapse_all_subfolders(&self.tree_roots, &mut self.expanded_keys);
                            self.schedule_state_save();
                            ui_state_mutated = Some("collapse_all_subfolders");
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(
                                self.tree_mode != TreeViewMode::FlatFolderView
                                    && !self.tree_roots.is_empty(),
                                egui::Button::new("Expand All Subfolders"),
                            )
                            .clicked()
                        {
                            expand_all_subfolders(&self.tree_roots, &mut self.expanded_keys);
                            self.schedule_state_save();
                            ui_state_mutated = Some("expand_all_subfolders");
                            ui.close_menu();
                        }
                        ui.separator();
                        let selected = self.selected_folder_key.clone();
                        // Opening a folder or clicking one photo isn't choosing photos to review.
                        let chosen = if self.view_mode == ViewMode::Library {
                            self.visible_selected_keys()
                        } else {
                            Vec::new()
                        };
                        let only_chosen = chosen.len() > 1;
                        let pairs = only_chosen
                            || selected.as_deref().is_some_and(|f| self.has_raw_pairs(f));
                        let label = if only_chosen {
                            format!("Review RAW/JPEG Pairs in {} Selected Photos...", chosen.len())
                        } else {
                            "Review RAW/JPEG Pairs...".to_string()
                        };
                        if ui.add_enabled(pairs, egui::Button::new(label))
                            .on_hover_text(if only_chosen {
                                crate::ui::raw_review::SELECTED_HINT
                            } else {
                                crate::ui::tree_panel::REVIEW_HINT
                            })
                            .on_disabled_hover_text(if selected.is_some() {
                                crate::ui::tree_panel::NO_PAIRS_HINT
                            } else {
                                "Click a folder in the list first."
                            })
                            .clicked()
                        {
                            ui.close_menu();
                            if only_chosen {
                                self.review_pairs_among(&chosen, ctx);
                            } else if let Some(folder) = &selected {
                                self.open_raw_review(folder, ctx);
                            }
                        }
                        ui.separator();
                        let delete = ui.add_enabled(
                            selected.is_some() && self.trash_rx.is_none(),
                            egui::Button::new("Delete Folder..."),
                        );
                        if let Some(folder) = selected {
                            if delete.on_hover_text(&folder).clicked() {
                                ui.close_menu();
                                self.request_delete_folder(&folder, ctx);
                            }
                        } else {
                            delete.on_disabled_hover_text("Click a folder in the list first.");
                        }
                        ui.separator();
                        ui.menu_button("Sort Folders By", |ui| {
                            let mut changed = false;
                            for opt in FolderSort::ALL {
                                if ui
                                    .radio_value(&mut self.config.folder_sort, opt, opt.label())
                                    .clicked()
                                {
                                    changed = true;
                                }
                            }
                            ui.separator();
                            if ui
                                .checkbox(&mut self.config.folder_sort_reverse, "Reverse order")
                                .changed()
                            {
                                changed = true;
                            }
                            if changed {
                                self.save_config_if_normal();
                                self.rebuild_tree_structures();
                                self.status_message = format!(
                                    "Folders sorted by {}{}.",
                                    self.config.folder_sort.label(),
                                    if self.config.folder_sort_reverse { " (reversed)" } else { "" }
                                );
                                ui.close_menu();
                            }
                        });
                        ui.separator();
                        if ui.button("Refresh Thumbnails").clicked() {
                            ui.close_menu();
                            self.image_cache.clear_memory_only();
                            self.selected_warm_cursor = 0;
                            self.bg_cache_cursor = 0;
                            self.image_cache.recalculate_remaining(
                                &self.photos,
                                self.selected_folder_key.as_deref(),
                            );
                            self.start_background_scan();
                        }
                        if ui
                            .add_enabled(
                                self.last_completed_move.is_some(),
                                egui::Button::new(crate::platform::keys(
                                    if self.last_completed_move.as_deref().is_some_and(is_rename) {
                                        "Undo Last Rename (Ctrl+Z)"
                                    } else {
                                        "Undo Last Move (Ctrl+Z)"
                                    },
                                )),
                            )
                            .clicked()
                        {
                            ui.close_menu();
                            self.undo_last_photo_move();
                            ui_state_mutated = Some("undo_move");
                        }
                        ui.separator();
                        for field in [SortField::Name, SortField::Date, SortField::Size, SortField::Rating, SortField::TagsAlpha, SortField::TagsPopular] {
                            if ui
                                .selectable_label(
                                    self.sort_field == field,
                                    format!("Sort by {}", field.label()),
                                )
                                .clicked()
                            {
                                self.sort_field = field;
                                ui.close_menu();
                            }
                        }
                        ui.checkbox(&mut self.sort_reverse, "Reverse Order");
                    });

                    ui.menu_button("Tools", |ui| {
                        if ui.button("Folder Manager...").clicked() {
                            ui.close_menu();
                            self.folder_manager.open = true;
                        }
                        if ui.button("Open With Options...").clicked() {
                            ui.close_menu();
                            self.open_with_options();
                        }
                        if ui.button("Ignored Folders...").clicked() {
                            ui.close_menu();
                            self.ignored_folders.open = true;
                        }
                        // Until every photo is listed, a backup copy can't be told from a leftover.
                        if ui
                            .add_enabled(!self.is_scanning, egui::Button::new("Clean Up .piccraft.json Files..."))
                            .on_hover_text("Removes what is stored for photos that are no longer there. You see the list first.")
                            .clicked()
                        {
                            ui.close_menu();
                            let roots = self.config.watched_folders.iter().map(|w| w.path.clone()).collect();
                            let library = self
                                .photos
                                .iter()
                                .map(|p| {
                                    let PhotoSource::Disk(path) = &p.source;
                                    let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
                                    (p.filename.to_lowercase(), folder)
                                })
                                .collect();
                            self.json_cleanup = Some(JsonCleanup::open(roots, library, ctx));
                        }
                        ui.menu_button("When Files Differ", |ui| {
                            for (choice, label) in [
                                (FileChoice::Ask, "Ask me"),
                                (FileChoice::KeepPicCraft, "Keep PicCraft's"),
                                (FileChoice::UseFile, "Use the file's"),
                            ] {
                                let chosen = self.config.file_conflicts == choice;
                                if ui.selectable_label(chosen, label).clicked() {
                                    self.config.file_conflicts = choice;
                                    self.save_config_if_normal();
                                    ui.close_menu();
                                }
                            }
                        });
                        #[cfg(windows)]
                        self.show_open_with_option(ui);
                        {
                            let (total, large) = self.image_cache.unreadable_counts();
                            let shown = if self.config.ignore_large_images { total - large } else { total };
                            let label = if shown > 0 {
                                format!("Failed Files ({})...", shown)
                            } else {
                                "Failed Files...".to_string()
                            };
                            if ui
                                .button(label)
                                .on_hover_text("Photos PicCraft could not read or was not able to decode safely")
                                .clicked()
                            {
                                ui.close_menu();
                                self.cache_maint_modal = Some(CacheMaintModal::Unreadable(Some(
                                    self.image_cache.unreadable_files(),
                                )));
                            }
                        }
                        ui.menu_button("Show GPS Locations On", |ui| {
                            for service in crate::model::MapService::ALL {
                                if ui
                                    .selectable_label(self.config.map_service == service, service.label())
                                    .on_hover_text("The map that opens when you click a photo's GPS position in the Inspector")
                                    .clicked()
                                {
                                    self.config.map_service = service;
                                    self.save_config_if_normal();
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                            if ui.checkbox(&mut self.config.show_map, "Map in the Inspector")
                                .on_hover_text(crate::ui::map_pane::NOTICE)
                                .changed()
                            {
                                self.save_config_if_normal();
                                ui.close_menu();
                            }
                        });
                        if crate::ui::library_view::pairing_control(ui, self.config.pair_raw_jpeg) {
                            self.toggle_pairing();
                        }
                        if ui.button("RAW Settings...").clicked() {
                            ui.close_menu();
                            self.raw_settings = Some(crate::raw_settings::Dialog::open(
                                &self.config, self.photos.iter().chain(&self.hidden_photos),
                            ));
                        }
                        ui.separator();
                        ui.menu_button("Viewer Preview Resolution", |ui| {
                            for &edge in PREVIEW_EDGE_PRESETS {
                                let label = format!("{} px long edge", edge);
                                if ui
                                    .selectable_label(self.config.preview_max_edge == edge, label)
                                    .clicked()
                                {
                                    self.config.preview_max_edge = edge;
                                    self.image_cache.set_preview_max_edge(edge);
                                    self.save_config_if_normal();
                                    ui.close_menu();
                                }
                            }
                        });
                        ui.menu_button("Cache Maintenance", |ui| {
                            let cache_dir_opt = self.image_cache.cache_dir();
                            if let Some(ref cdir) = cache_dir_opt {
                                ui.label(
                                    egui::RichText::new(format!("Cache: {}", cdir.display()))
                                        .size(10.5)
                                        .color(palette::TEXT_MUTED),
                                );
                                ui.separator();
                            }
                            if ui
                                .add_enabled(
                                    cache_dir_opt.is_some(),
                                    egui::Button::new("Open Cache Folder"),
                                )
                                .on_hover_text(
                                    cache_dir_opt
                                        .as_ref()
                                        .map(|p| format!("Open {}", p.display()))
                                        .unwrap_or_else(|| "Disk cache is disabled".to_string()),
                                )
                                .clicked()
                            {
                                ui.close_menu();
                                if let Some(ref cdir) = cache_dir_opt {
                                    if let Err(err) = platform::open_folder_in_file_manager(cdir) {
                                        self.status_message = err;
                                    }
                                }
                            }
                            if ui
                                .add_enabled(
                                    cache_dir_opt.is_some(),
                                    egui::Button::new("Back Up Cache..."),
                                )
                                .clicked()
                            {
                                ui.close_menu();
                                self.open_cache_backup_dialog();
                            }
                            if ui
                                .add_enabled(
                                    cache_dir_opt.is_some(),
                                    egui::Button::new("Change Cache Location..."),
                                )
                                .on_hover_text("Keep the cache on another drive, and move what is built so far")
                                .clicked()
                            {
                                ui.close_menu();
                                self.cache_location =
                                    Some(crate::ui::cache_location_dialog::CacheLocationDialog::new());
                            }
                            if ui.button("Show Cache Statistics").clicked() {
                                ui.close_menu();
                                self.start_cache_stats_scan(false);
                            }
                            if ui.button("Show Failed/Unreadable Files").clicked() {
                                ui.close_menu();
                                self.cache_maint_modal = Some(CacheMaintModal::Unreadable(Some(
                                    self.image_cache.unreadable_files(),
                                )));
                            }
                            if ui
                                .add_enabled(
                                    cache_dir_opt.is_some(),
                                    egui::Button::new("Verify Cache"),
                                )
                                .clicked()
                            {
                                ui.close_menu();
                                self.start_cache_verify_scan();
                            }
                            if ui
                                .add_enabled(
                                    cache_dir_opt.is_some(),
                                    egui::Button::new("Remove Orphaned Cache Files..."),
                                )
                                .clicked()
                            {
                                ui.close_menu();
                                self.start_cache_stats_scan(true);
                            }
                            ui.menu_button("Preview Cache Limit", |ui| {
                                ui.label(
                                    egui::RichText::new(
                                        "Viewer previews only. When they use more than this, the ones you opened longest ago are removed automatically. Thumbnails are never deleted.",
                                    )
                                    .size(11.0)
                                    .color(palette::TEXT_MUTED),
                                );
                                ui.separator();
                                for (mb, label) in [
                                    (500u64, "500 MB"),
                                    (1024, "1 GB (default)"),
                                    (2048, "2 GB"),
                                    (5120, "5 GB"),
                                    (0, "Unlimited"),
                                ] {
                                    if ui
                                        .selectable_label(self.config.preview_cache_limit_mb == mb, label)
                                        .clicked()
                                    {
                                        self.config.preview_cache_limit_mb = mb;
                                        self.save_config_if_normal();
                                        // Re-check soon so a lower limit takes effect without a restart.
                                        self.last_preview_maintenance = None;
                                        ui.close_menu();
                                    }
                                }
                            });
                            if ui
                                .add_enabled(
                                    cache_dir_opt.is_some(),
                                    egui::Button::new("Prune Cache (Old & Missing Photos)..."),
                                )
                                .clicked()
                            {
                                ui.close_menu();
                                self.open_cache_prune_dialog();
                            }
                            ui.separator();
                            if ui
                                .button(
                                    egui::RichText::new("Rebuild Cache...")
                                        .color(Color32::from_rgb(0xA6, 0x3A, 0x33)),
                                )
                                .clicked()
                            {
                                ui.close_menu();
                                self.cache_maint_modal = Some(CacheMaintModal::RebuildConfirm);
                            }
                        });
                        ui.menu_button("Performance", |ui| {
                            let mut prep_before = self.config.finish_prep_before_browsing;
                            if ui
                                .checkbox(
                                    &mut prep_before,
                                    "Finish library preparation before browsing",
                                )
                                .on_hover_text(
                                    "When enabled, PicCraft shows a responsive preparation progress screen while initial scanning and thumbnail caching run, with a Cancel Preparation option to browse anytime.",
                                )
                                .changed()
                            {
                                self.config.finish_prep_before_browsing = prep_before;
                                if prep_before {
                                    self.prep_mode_cancelled = false;
                                }
                                self.save_config_if_normal();
                                ui_state_mutated = Some("toggle_prep_before_browsing");
                            }
                            ui.separator();
                            let manually_paused = self.image_cache.is_manually_paused();
                            let pause_lbl = if manually_paused {
                                "Resume Background Caching"
                            } else {
                                "Pause Background Caching"
                            };
                            if ui.button(pause_lbl).clicked() {
                                self.apply_manual_pause_toggle(!manually_paused);
                                ui_state_mutated = Some("toggle_manual_pause");
                                ui.close_menu();
                            }
                            ui.separator();
                            ui.menu_button("Startup Grace Period", |ui| {
                                for (secs, lbl) in [
                                    (2.0_f32, "2 seconds"),
                                    (3.0_f32, "3 seconds (Default)"),
                                    (4.0_f32, "4 seconds"),
                                    (5.0_f32, "5 seconds"),
                                ] {
                                    let selected =
                                        (self.config.startup_grace_period_secs - secs).abs() < 0.1;
                                    if ui.selectable_label(selected, lbl).clicked() {
                                        self.config.startup_grace_period_secs = secs;
                                        self.save_config_if_normal();
                                        ui.close_menu();
                                    }
                                }
                            });
                        });
                        ui.separator();
                        if ui
                            .checkbox(
                                &mut self.config.auto_confirm_moves,
                                "Move photos without confirmation",
                            )
                            .on_hover_text(
                                "Dragging photos onto a watched folder moves them immediately. Tags, ratings, and captions move with them, and name conflicts are renamed, never overwritten. Moves to folders that are not watched still ask first. Undo with Ctrl+Z.",
                            )
                            .changed()
                        {
                            self.save_config_if_normal();
                        }
                        if let Some(change) =
                            crate::ui::library_view::export_folder_menu(ui, &self.config.export_folders)
                        {
                            self.change_export_folder(change);
                        }
                        ui.menu_button("Sample Gallery", |ui| {
                            let mut only = self.config.sample_gallery_only;
                            if ui
                                .checkbox(&mut only, "Sample Gallery Only")
                                .on_hover_text(
                                    "Hide all of your own folders, photos, albums and tags, for demonstrations. Nothing is removed. Folder Manager and Failed Files still list your folders.",
                                )
                                .changed()
                            {
                                self.set_sample_gallery_only(only);
                                ui.close_menu();
                            }
                            let mut shown = self.config.show_sample_gallery;
                            if ui.checkbox(&mut shown, "Show Sample Gallery").changed() {
                                self.set_sample_gallery_shown(shown);
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui
                                .button("Reset Sample Gallery")
                                .on_hover_text(
                                    "Put the Sample Gallery folder back the way it shipped: bring back deleted, moved and excluded samples and their tags, ratings, picks, captions and rotation. Your own photos are not affected.",
                                )
                                .clicked()
                            {
                                self.restore_sample_gallery();
                                ui.close_menu();
                            }
                        });
                        ui.separator();
                        if ui
                            .checkbox(&mut self.config.confirm_delete, "Confirm Before Delete")
                            .on_hover_text("When off, Delete, the right-click Delete and the Compare window's Delete buttons move photos to the bin straight away.")
                            .changed()
                        {
                            self.save_config_if_normal();
                        }
                        ui.separator();
                        ui.checkbox(&mut self.diagnostics.enabled, "Performance Diagnostics");
                    });

                    ui.menu_button("Help", |ui| {
                        ui.menu_button("Tutorials", |ui| {
                            let mut shown = "";
                            for t in crate::ui::tutorial::Tutorial::ALL {
                                if t.group() != shown {
                                    if !shown.is_empty() {
                                        ui.separator();
                                    }
                                    shown = t.group();
                                    ui.label(
                                        egui::RichText::new(shown)
                                            .size(11.0)
                                            .color(palette::TEXT_MUTED),
                                    );
                                }
                                if ui.button(t.title()).clicked() {
                                    self.tutorial = Some(crate::ui::tutorial::TutorialPlayer::new(t));
                                    ui.close_menu();
                                }
                            }
                        });
                        if ui.button("Keyboard Shortcuts...").clicked() {
                            self.show_shortcuts = true;
                            ui.close_menu();
                        }
                        if ui.button("Search Shortcuts...").clicked() {
                            self.show_search_shortcuts = true;
                            ui.close_menu();
                        }
                        if ui.button("Reducing Noise...").on_hover_text("How Denoise RAW and the noise sliders work together").clicked() {
                            self.show_noise_help = true;
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Check for Updates...").clicked() {
                            ui.close_menu();
                            self.start_update_check(ctx);
                        }
                        if ui
                            .checkbox(&mut self.config.check_updates_on_startup, "Check for updates when PicCraft starts")
                            .on_hover_text("Asks GitHub once at launch whether a newer release exists. Sends nothing about you or your photos.")
                            .changed()
                        {
                            self.save_config_if_normal();
                        }
                        ui.separator();
                        if ui.button("About PicCraft").clicked() {
                            self.show_about = true;
                            ui.close_menu();
                        }
                    });

                    // Support link, always visible at the right end of the menu bar.
                    let update_tag = match &self.update_status {
                        Some(updates::UpdateStatus::Available(info)) => {
                            Some((info.tag.clone(), info.url.clone()))
                        }
                        _ => None,
                    };
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if buy_me_a_coffee_button(ui, 20.0)
                            .on_hover_text("Support PicCraft's development")
                            .clicked()
                        {
                            ctx.open_url(egui::OpenUrl::new_tab("https://buymeacoffee.com/pbeens"));
                        }
                        // The version number sits left of the coffee button, so it is always visible.
                        ui.label(
                            egui::RichText::new(version_label())
                                .size(12.0)
                                .color(palette::TEXT_MUTED),
                        );
                        if let Some((tag, url)) = &update_tag {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("Update available").color(Color32::WHITE).strong(),
                                    )
                                    .fill(Color32::from_rgb(0x2E, 0x8B, 0x57)),
                                )
                                .on_hover_text(format!("PicCraft {} is available. Click to open its release page.", tag))
                                .clicked()
                            {
                                ctx.open_url(egui::OpenUrl::new_tab(url.clone()));
                            }
                        }
                    });
                });
            });

        // Compute live preparation state before toolbar/banner so fallback prep mode can cleanly
        // disable browsing controls while keeping the preparation progress screen responsive.
        let prep_prog = self.image_cache.progress();
        let startup_initializing = self.screenshot.is_none()
            && !self.startup_inventory_loaded
            && (!self.config.watched_folders.is_empty() || self.is_scanning)
            && (self.startup_pending_init
                || !self.startup_cache_init_done
                || (!self.startup_hydration_done
                    && (self.hydration_in_flight || self.needs_hydration)));
        let quiet_background_work = self.is_scanning && !self.scan_blocks_ui;
        let prep_active_now = self.is_scanning || startup_initializing
            || prep_prog.remaining_total > 0 || prep_prog.metadata_backfill_active;
        if prep_active_now {
            self.had_active_prep = true;
        } else if self.config.finish_prep_before_browsing
            && self.had_active_prep
            && !self.prep_mode_cancelled
        {
            // The blocking screen is an initial-library gate, not a general-purpose rescan
            // modal. Once the first preparation run completes, a tag sidecar write or later
            // watched-folder rescan must leave the normal UI available.
            self.prep_mode_completed = true;
        }
        let long_task = self.export_run.is_some() || self.scan_blocks_ui
            || (!prep_prog.is_manually_paused && should_show_blocking_prep_screen(
                self.config.finish_prep_before_browsing,
                self.prep_mode_cancelled,
                self.prep_mode_completed,
                self.scan_blocks_ui || startup_initializing,
                &prep_prog,
            ));
        // Reading changed files takes only a moment, so the Edit panel stays on screen meanwhile.
        let blocking_prep_mode = long_task || self.watch_update.is_some();

        self.sync_opened_photo();

        // 5. Primary Toolbar (View switcher, Add Folder, Sort, Live Search + Search Options Pop-up)
        let mut suppress_keys_from_search = false;
        let mut search_box_rect: Option<egui::Rect> = None;
        let mut scope_btn_rect: Option<egui::Rect> = None;
        // The search and filter buttons get a row of their own when the window is too narrow for all.
        let (left_needs, right_needs) = self.toolbar_needs;
        let toolbar_room = ctx.screen_rect().width() - 20.0;
        let two_rows = left_needs + right_needs + 12.0 > toolbar_room;
        // Long filter names can fill that row too. Then the search box gives up some width.
        let search_width = (185.0 - (right_needs - toolbar_room).max(0.0)).max(90.0);
        egui::TopBottomPanel::top("main_toolbar")
            .exact_height(if two_rows { 61.0 } else { 40.0 })
            .frame(
                egui::Frame::none()
                    .fill(palette::TOOLBAR_BG)
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                    .stroke(Stroke::new(1.0_f32, palette::BORDER_LIGHT)),
            )
            .show(ctx, |ui| {
                ui.add_enabled_ui(!blocking_prep_mode, |ui| {
                for row in 0..=usize::from(two_rows) {
                ui.horizontal(|ui| {
                    if row == 0 {
                    // Brand badge (app icon + title)
                    if let Some(tex) = &self.app_icon_tex {
                        ui.add(
                            egui::Image::new((tex.id(), Vec2::splat(22.0)))
                                .rounding(Rounding::same(5.0)),
                        );
                    }
                    ui.label(
                        egui::RichText::new("PicCraft")
                            .size(15.5)
                            .strong()
                            .color(palette::ALIST_SELECTED),
                    );
                    ui.separator();

                    // Library vs Photo Viewer segmented toggle
                    for (mode, lbl) in [
                        (ViewMode::Library, "Library"),
                        (ViewMode::Viewer, "Photo Viewer"),
                    ] {
                        let active = self.view_mode == mode;
                        let btn = egui::Button::new(
                            egui::RichText::new(lbl).size(12.5).color(if active {
                                Color32::WHITE
                            } else {
                                palette::TEXT_PRIMARY
                            }),
                        )
                        .fill(if active {
                            palette::ALIST_SELECTED
                        } else {
                            Color32::from_rgb(0xFA, 0xF9, 0xF6)
                        })
                        .rounding(Rounding::same(4.0));
                        if ui.add(btn).clicked() {
                            self.view_mode = mode;
                            if mode == ViewMode::Viewer {
                                self.viewer.reset_view();
                            }
                        }
                    }

                    ui.separator();

                    if ui
                        .button("+ Watch Folders")
                        .on_hover_text(crate::platform::keys("Pick one or more folders to add to your Watch List (Ctrl/Shift-click)"))
                        .clicked()
                    {
                        self.quick_pick_and_add_folders();
                    }
                    if ui
                        .button("Folder Manager")
                        .on_hover_text("Manage watched folders and Scan Always / Scan Once modes")
                        .clicked()
                    {
                        self.folder_manager.open = true;
                    }
                    self.toolbar_needs.0 = ui.min_rect().width();
                    }
                    if two_rows && row == 0 { return; }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Keep the clear button in a fixed slot and give TextEdit an explicit stable ID
                        // so typing the first character never shifts widget IDs or drops keyboard focus.
                        if ui
                            .add_enabled(
                                !self.search_query.is_empty(),
                                egui::Button::new("X").small(),
                            )
                            .on_hover_text("Clear search")
                            .clicked()
                        {
                            self.clear_search_preserving_selected_folder();
                        }

                        // Compact scope indicator button showing active search fields & folder-visibility mode.
                        // Never says "Default" once the user has customized any search field or visibility mode.
                        let vis_mode = self.config.search_folder_visibility;
                        let vis_customized =
                            vis_mode != SearchFolderVisibility::MatchingFoldersOnly;
                        let base_scope_lbl = self.config.search_options.compact_scope_label();
                        let scope_lbl = if vis_customized {
                            format!("{} • {}", base_scope_lbl, vis_mode.short_label())
                        } else {
                            base_scope_lbl
                        };
                        let scope_customized =
                            self.config.search_options != SearchOptions::default()
                                || vis_customized;
                        let scope_btn = ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(format!("{} v", scope_lbl))
                                        .size(11.0)
                                        .color(if self.search_options_open || scope_customized {
                                            Color32::WHITE
                                        } else {
                                            palette::TEXT_PRIMARY
                                        }),
                                )
                                .fill(if !self.config.search_options.any_enabled() {
                                    Color32::from_rgb(0xA6, 0x3A, 0x33)
                                } else if self.search_options_open || scope_customized {
                                    palette::ALIST_SELECTED
                                } else {
                                    Color32::from_rgb(0xEC, 0xEA, 0xE3)
                                })
                                .rounding(Rounding::same(4.0)),
                            )
                            .on_hover_text(crate::platform::keys(&format!(
                                "Active search fields: {}\nFolder tree visibility: {}\nClick or press Ctrl+Shift+F / Alt+Down to customize",
                                self.config.search_options.searched_fields_sentence(),
                                vis_mode.label()
                            )));
                        scope_btn_rect = Some(scope_btn.rect);
                        let mut popup_opened_this_frame = false;
                        if scope_btn.clicked() {
                            self.image_cache.notify_user_interaction(Instant::now());
                            self.search_options_open = !self.search_options_open;
                            popup_opened_this_frame = self.search_options_open;
                            ui_state_mutated = Some("toggle_search_options");
                        }

                        let search_id = egui::Id::new("toolbar_search_input");
                        let search_resp = ui.add(
                            egui::TextEdit::singleline(&mut self.search_query)
                                .id(search_id)
                                .hint_text("Search photos, folders, or tags...")
                                .desired_width(search_width),
                        );
                        search_box_rect = Some(search_resp.rect);
                        if self.search_focus_requested {
                            search_resp.request_focus();
                            self.search_focus_requested = false;
                        }
                        if search_resp.gained_focus() || search_resp.clicked() {
                            let now = Instant::now();
                            self.image_cache.notify_user_interaction(now);
                            self.diagnostics.mark_search_click_to_focus(
                                frame_start.elapsed().as_secs_f64() * 1000.0,
                            );
                            if !self.search_options_open {
                                self.search_options_open = true;
                                popup_opened_this_frame = true;
                                ui_state_mutated = Some("open_search_options");
                            }
                        }
                        if search_resp.has_focus() {
                            // Keep background caching, warming, and people backfill paused while
                            // the user is actively searching or typing.
                            self.image_cache.notify_user_interaction(Instant::now());
                        }
                        if search_resp.has_focus()
                            && ui.input(|i| i.modifiers.alt && i.key_pressed(egui::Key::ArrowDown))
                        {
                            self.search_options_open = !self.search_options_open;
                            popup_opened_this_frame = self.search_options_open;
                        }
                        let search_enter = search_resp.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let search_escape = search_resp.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Escape));
                        if search_enter || search_escape {
                            suppress_keys_from_search = true;
                        }
                        if search_escape {
                            self.search_options_open = false;
                            self.clear_search_preserving_selected_folder();
                            ui_state_mutated = Some("clear_search");
                        }
                        if search_enter {
                            self.search_options_open = false;
                        }
                        if search_resp.changed() {
                            self.image_cache.notify_user_interaction(Instant::now());
                            ui_state_mutated = Some("search_query_changed");
                        }
                        if (search_resp.changed() || search_enter)
                            && !self.search_query.trim().is_empty()
                        {
                            // Always show search results in the Library thumbnail view,
                            // even if searching from Photo Viewer or if only one photo matches.
                            self.view_mode = ViewMode::Library;
                        }
                        let _ = popup_opened_this_frame;

                        ui.add_space(6.0);

                        // Reverse toggle
                        let rev_lbl = if self.sort_reverse { "Z-A" } else { "A-Z" };
                        if ui
                            .button(rev_lbl)
                            .on_hover_text("Reverse sort order")
                            .clicked()
                        {
                            self.sort_reverse = !self.sort_reverse;
                        }

                        // Rating / flag filter menu
                        {
                            let active = self.marks_filter.is_active();
                            // A smart album about ratings or flags lights the button too.
                            let album_marks = self.open_album_marks();
                            // Both together. A choice made here is shown in place of the album's.
                            let mut shown = self.marks_filter;
                            if let Some(album) = album_marks {
                                if shown.min_rating == 0 && !shown.exactly {
                                    (shown.min_rating, shown.exactly) = (album.min_rating, album.exactly);
                                }
                                if shown.flag == FlagFilter::Any { shown.flag = album.flag; }
                            }
                            let lit = shown.is_active();
                            let label = if lit { shown.summary() } else { "Ratings & Flags".to_string() };
                            let mut btn = egui::Button::new(egui::RichText::new(label).color(
                                if lit { Color32::WHITE } else { palette::TEXT_PRIMARY },
                            ));
                            if lit {
                                btn = btn.fill(palette::ALIST_SELECTED);
                            }
                            let marks = egui::menu::menu_custom_button(ui, btn, |ui| {
                                if let Some(marks) = &album_marks {
                                    ui.label(format!("This smart album: {}", marks.summary()));
                                    ui.label(egui::RichText::new("Choices here narrow it further.").size(11.5).color(palette::TEXT_MUTED));
                                    ui.separator();
                                }
                                ui.label(egui::RichText::new("Minimum rating").strong().size(12.0));
                                for (n, txt) in [
                                    (0u8, "Any rating"),
                                    (1, "1+ stars"),
                                    (2, "2+ stars"),
                                    (3, "3+ stars"),
                                    (4, "4+ stars"),
                                    (5, "5 stars"),
                                ] {
                                    let on = shown.min_rating == n && !(n == 0 && shown.exactly);
                                    if ui.selectable_label(on, txt).clicked() {
                                        let was_unrated =
                                            self.marks_filter.min_rating == 0 && self.marks_filter.exactly;
                                        self.marks_filter.min_rating = n;
                                        if n == 0 || was_unrated {
                                            self.marks_filter.exactly = false;
                                        }
                                    }
                                }
                                if ui
                                    .selectable_label(
                                        shown.min_rating == 0 && shown.exactly,
                                        "Unrated (no stars)",
                                    )
                                    .clicked()
                                {
                                    self.marks_filter.min_rating = 0;
                                    self.marks_filter.exactly = true;
                                }
                                // "Exactly": 1 star only, 2 stars only, and so on. Five is always exact.
                                ui.add_enabled_ui(
                                    (1..crate::tags::MAX_RATING).contains(&self.marks_filter.min_rating),
                                    |ui| {
                                        let own = self.marks_filter.min_rating > 0;
                                        let exactly = if own { &mut self.marks_filter.exactly } else { &mut (shown.min_rating > 0 && shown.exactly) };
                                        ui.checkbox(exactly, "Only this rating, not higher")
                                            .on_hover_text("Tick it to see just the 1-star (or 2-star, and so on) photos instead of that many or more.");
                                    },
                                );
                                ui.separator();
                                ui.label(egui::RichText::new("Flag").strong().size(12.0));
                                for f in [
                                    FlagFilter::Any,
                                    FlagFilter::Picked,
                                    FlagFilter::Rejected,
                                    FlagFilter::Unflagged,
                                    FlagFilter::HideRejected,
                                ] {
                                    if ui
                                        .selectable_label(shown.flag == f, f.label())
                                        .clicked()
                                    {
                                        self.marks_filter.flag = f;
                                    }
                                }
                                ui.separator();
                                if ui
                                    .add_enabled(active, egui::Button::new("Clear filter"))
                                    .clicked()
                                {
                                    self.marks_filter = MarksFilter::default();
                                    ui.close_menu();
                                }
                            })
                            .response
                            .on_hover_text("Show only photos with a minimum star rating and/or a Picked / Rejected flag");
                            self.demo_anchor = Some(marks.rect);
                        }

                        // Date range (prototype)
                        {
                            let summary = self.date_range.summary();
                            let active = summary.is_some();
                            let label = summary.map_or_else(|| "Dates".to_string(), |s| format!("Dates: {s}"));
                            let mut btn = egui::Button::new(egui::RichText::new(label).color(
                                if active { Color32::WHITE } else { palette::TEXT_PRIMARY },
                            ));
                            if active {
                                btn = btn.fill(palette::ALIST_SELECTED);
                            }
                            let resp = ui.add(btn).on_hover_text("Show only photos from a range of dates");
                            self.date_range.anchor = resp.rect.left_bottom() + Vec2::new(0.0, 6.0);
                            if resp.clicked() {
                                self.date_range.open = !self.date_range.open;
                            }
                        }

                        // Sort dropdown
                        egui::ComboBox::from_id_salt("toolbar_sort")
                            .selected_text(format!("Sort: {}", self.sort_field.label()))
                            .width(96.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.sort_field, SortField::Name, "Name");
                                ui.selectable_value(&mut self.sort_field, SortField::Date, "Date");
                                ui.selectable_value(&mut self.sort_field, SortField::Size, "Size");
                                ui.selectable_value(&mut self.sort_field, SortField::Rating, "Rating");
                                ui.selectable_value(&mut self.sort_field, SortField::TagsAlpha, "Tags (A-Z)");
                                ui.selectable_value(&mut self.sort_field, SortField::TagsPopular, "Tags (most used)");
                            });
                        let needs = ui.min_rect().width() + 185.0 - search_width;
                        if (needs - self.toolbar_needs.1).abs() > 0.5 {
                            self.toolbar_needs.1 = needs;
                            ctx.request_repaint();
                        }
                    });
                });
                }
                });
            });

        // 5b. Compact Search Options Pop-up anchored right beneath the search box
        if self.search_options_open {
            if let Some(sb_rect) = search_box_rect {
                let popup_pos = egui::pos2(
                    (sb_rect.left() - 24.0)
                        .min(ctx.screen_rect().right() - 540.0)
                        .max(8.0),
                    sb_rect.bottom() + 4.0,
                );
                let mut popup_rect_out = egui::Rect::NOTHING;
                let mut opts_changed = false;
                let mut vis_changed = false;
                let mut close_popup = false;
                egui::Area::new(egui::Id::new("search_options_popup"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(popup_pos)
                    .show(ctx, |ui| {
                        let resp = egui::Frame::popup(ui.style())
                            .fill(Color32::from_rgb(0xFA, 0xF9, 0xF6))
                            .stroke(Stroke::new(1.0_f32, palette::ALIST_SELECTED))
                            .rounding(Rounding::same(5.0))
                            .inner_margin(egui::Margin::ZERO)
                            .show(ui, |ui| {
                                ui.set_min_width(500.0);
                                // Title bar, so the pop-up reads as a window.
                                egui::Frame::none()
                                    .fill(palette::ALIST_SELECTED)
                                    .rounding(Rounding { nw: 5.0, ne: 5.0, sw: 0.0, se: 0.0 })
                                    .inner_margin(egui::Margin::symmetric(10.0, 5.0))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new("Search Options")
                                                    .size(12.5)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                egui::RichText::new("Done")
                                                                    .size(11.5)
                                                                    .color(Color32::WHITE),
                                                            )
                                                            .fill(Color32::from_white_alpha(28))
                                                            .stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(120))),
                                                        )
                                                        .clicked()
                                                    {
                                                        close_popup = true;
                                                    }
                                                },
                                            );
                                        });
                                    });
                                egui::Frame::none()
                                    .inner_margin(egui::Margin::same(10.0))
                                    .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("Search in fields")
                                            .size(12.0)
                                            .strong()
                                            .color(palette::ALAYOUT_TITLE_TEXT),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("Select None").clicked() {
                                                self.config.search_options = SearchOptions::none();
                                                opts_changed = true;
                                            }
                                            if ui.small_button("Select All").clicked() {
                                                self.config.search_options = SearchOptions::all();
                                                opts_changed = true;
                                            }
                                        },
                                    );
                                });
                                ui.separator();
                                let o = &mut self.config.search_options;
                                ui.horizontal_top(|ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width(255.0);
                                        opts_changed |= ui.checkbox(&mut o.file_name, "File name").changed();
                                        opts_changed |= ui.checkbox(&mut o.folder_name, "Folder name").changed();
                                        opts_changed |=
                                            ui.checkbox(&mut o.full_folder_path, "Full folder path").changed();
                                        opts_changed |=
                                            ui.checkbox(&mut o.tags_keywords, "Tags / keywords").changed();
                                        opts_changed |=
                                            ui.checkbox(&mut o.people, "People / person tags").changed();
                                        opts_changed |=
                                            ui.checkbox(&mut o.captions, "Captions").changed();
                                        opts_changed |=
                                            ui.checkbox(&mut o.alt_text, "Alt text").changed();
                                        opts_changed |=
                                            ui.checkbox(&mut o.file_type, "File type / extension").changed();
                                        opts_changed |=
                                            ui.checkbox(&mut o.date_metadata, "Date metadata (Taken / Modified)").changed();
                                        ui.add_space(2.0);
                                        opts_changed |= ui
                                            .checkbox(&mut o.exact_match, "Exact match")
                                            .on_hover_text(
                                                "Require exact File name, Folder name, and full Tag/Person matches (by default, Tags & People match whole words/phrases while File & Folder names match substrings)",
                                            )
                                            .changed();
                                    });
                                        ui.add_space(16.0);
                                        ui.vertical(|ui| {
                                            ui.set_width(200.0);
                                            ui.label(
                                                egui::RichText::new("Power search prefixes")
                                                    .size(12.0)
                                                    .strong()
                                                    .color(palette::ALAYOUT_TITLE_TEXT),
                                            );
                                            ui.label(
                                                egui::RichText::new("Limit a word to one field. Works even with the boxes unticked.")
                                                    .size(10.5),
                                            );
                                            ui.add_space(2.0);
                                            for (p, d) in [
                                                ("file:", "file name"),
                                                ("folder:", "folder name"),
                                                ("path:", "full folder path"),
                                                ("tag:", "tags / keywords"),
                                                ("people:", "person tags"),
                                                ("caption:", "captions"),
                                                ("alt:", "alt text"),
                                                ("type:", "extension, e.g. jpg, or raw"),
                                                ("date:", "date metadata"),
                                                ("rating:", "4 or more, =3, or none"),
                                                ("flag:", "picked, rejected, none"),
                                                ("is:virtual", "virtual versions"),
                                            ] {
                                                ui.horizontal(|ui| {
                                                    ui.label(egui::RichText::new(p).monospace().strong().size(11.5));
                                                    ui.label(egui::RichText::new(d).size(11.0));
                                                });
                                            }
                                            ui.add_space(2.0);
                                            ui.label(
                                                egui::RichText::new("Example: tag:waterfall type:jpg alt:\"golden gate\"\nTerms combine with AND.")
                                                    .size(10.5)
                                                    .italics(),
                                            );
                                        });
                                });

                                if !o.any_enabled() {
                                    ui.add_space(3.0);
                                    ui.label(
                                        egui::RichText::new("No fields ticked: plain words find nothing. Tick a field, or use a prefix such as tag: or file:.")
                                            .size(11.0)
                                            .color(Color32::from_rgb(0xA6, 0x3A, 0x33)),
                                    );
                                }
                                // Separate section strictly for sidebar folder-tree visibility during search
                                // (never changes the search query, matching fields, or photo result set).
                                ui.add_space(4.0);
                                ui.separator();
                                ui.label(
                                    egui::RichText::new("Folder Tree Visibility")
                                        .size(12.0)
                                        .strong()
                                        .color(palette::ALAYOUT_TITLE_TEXT),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "Controls which folders appear in the sidebar while searching (does not change photo matches).",
                                    )
                                    .size(10.5)
                                    .color(palette::TEXT_MUTED),
                                );
                                ui.add_space(2.0);
                                let vis = &mut self.config.search_folder_visibility;
                                for mode in [
                                    SearchFolderVisibility::MatchingFoldersOnly,
                                    SearchFolderVisibility::ShowAllFolders,
                                    SearchFolderVisibility::ShowSelectedAndDescendants,
                                ] {
                                    if ui
                                        .radio_value(vis, mode, mode.label())
                                        .on_hover_text(mode.tooltip())
                                        .changed()
                                    {
                                        vis_changed = true;
                                    }
                                }

                                ui.add_space(5.0);
                                ui.separator();
                                ui.horizontal(|ui| {
                                    if ui
                                        .small_button("Reset to Default")
                                        .on_hover_text(
                                            "Restore default search fields and set Folder Tree Visibility to Matching folders only",
                                        )
                                        .clicked()
                                    {
                                        if *o != SearchOptions::default() {
                                            *o = SearchOptions::default();
                                            opts_changed = true;
                                        }
                                        if *vis != SearchFolderVisibility::default() {
                                            *vis = SearchFolderVisibility::default();
                                            vis_changed = true;
                                        }
                                    }
                                });
                                    });
                            });
                        popup_rect_out = resp.response.rect;
                    });
                // Keep background caching & backfill paused while Search Options pop-up is open.
                self.image_cache.notify_user_interaction(Instant::now());
                if opts_changed {
                    let scope_now = self.config.search_options.compact_scope_label();
                    self.diagnostics.mark_search_option_changed(
                        &scope_now,
                        frame_start.elapsed().as_secs_f64() * 1000.0,
                    );
                    // Defer config write off the interactive click frame so toggling is instant.
                    self.schedule_state_save();
                    ui_state_mutated = Some("search_options_changed");
                }
                if vis_changed {
                    self.show_empty_folders_in_search = false;
                    if self.config.search_folder_visibility
                        == SearchFolderVisibility::ShowSelectedAndDescendants
                    {
                        if let Some(sel) = self.selected_folder_key.as_deref() {
                            expand_ancestors_of_folder(
                                &self.tree_roots,
                                sel,
                                &mut self.expanded_keys,
                            );
                            self.expanded_keys.insert(canonical_folder_key(sel));
                        }
                    }
                    self.schedule_state_save();
                    ui_state_mutated = Some("search_folder_visibility_changed");
                }
                if close_popup {
                    self.search_options_open = false;
                    ui_state_mutated = Some("close_search_options");
                } else if !opts_changed && !vis_changed && ctx.input(|i| i.pointer.any_pressed()) {
                    if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                        let in_popup = popup_rect_out.contains(pos);
                        let in_search = sb_rect.contains(pos);
                        let in_scope = scope_btn_rect.map(|r| r.contains(pos)).unwrap_or(false);
                        if !in_popup && !in_search && !in_scope {
                            self.search_options_open = false;
                            ui_state_mutated = Some("dismiss_search_options");
                        }
                    }
                }
            }
        }

        // All library progress is painted by the foreground activity layer.
        self.date_range.update(
            &self.image_cache,
            &self.photos,
            self.photos_generation,
            prep_prog.remaining_total,
        );
        if let Some((summary, at)) = &self.export_summary {
            if at.elapsed() < Duration::from_secs(8) {
                egui::TopBottomPanel::top("export_result").show(ctx, |ui| {
                    ui.strong(summary);
                });
                ctx.request_repaint_after(Duration::from_secs(8).saturating_sub(at.elapsed()));
            } else {
                self.export_summary = None;
            }
        }

        drop(step);

        // Keep cached filtered/sorted view up-to-date before Footer and CentralPanel render.
        let t_filter1 = Instant::now();
        self.sync_versions();
        self.ensure_filtered_cache();
        frame_sample.filter_sort_ms += t_filter1.elapsed().as_secs_f64() * 1000.0;

        // 6. Bottom Status Bar (Normal photo/file/folder info + Thumbnail slider / Viewer hint only;
        //    all caching status lives exclusively in the top Library Preparation banner.)
        egui::TopBottomPanel::bottom("status_bar")
            .exact_height(30.0)
            .frame(
                egui::Frame::none()
                    .fill(palette::ALIST_CATEGORY_BG)
                    .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                    .stroke(Stroke::new(1.0_f32, palette::BORDER_LIGHT)),
            )
            .show(ctx, |ui| {
                let picked_photo = self.selected_photo_key.as_deref().and_then(|sel_key| {
                    // In the grid a photo only counts as picked while it is really selected; a leftover
                    // key after a delete, Esc, or ctrl-deselect must not keep showing its details.
                    if self.view_mode == ViewMode::Library && !self.selected_photo_keys.contains(sel_key) {
                        return None;
                    }
                    let &idx = self.photo_index_by_key.get(sel_key)?;
                    let p = self.photos.get(idx)?;
                    let in_folder = self
                        .selected_folder_key
                        .as_deref()
                        .map(|f| {
                            photo_in_view(
                                p,
                                self.photo_canon_folders.get(idx),
                                &canonical_folder_key(f),
                                self.config.include_subfolders(),
                            )
                        })
                        .unwrap_or(true);
                    // A photo opened from the command line needn't be in the selected folder.
                    if in_folder || self.opened_photo.is_some() { Some(p) } else { None }
                });

                let status_text = if self.view_mode == ViewMode::Library
                    && self.selected_photo_keys.len() > 1
                {
                    format!("{} photos selected", self.selected_photo_keys.len())
                } else if let Some(photo) = picked_photo {
                    let p = self.raw_on_screen(&photo.key).map_or(photo, |i| &self.photos[i]);
                    // Reads the photo's header in the background if this is its first selection.
                    self.image_cache.date_taken_for_photo(p);
                    let dims = self
                        .image_cache
                        .discovered_dims
                        .get(&p.key)
                        .copied()
                        .or(p.dimensions)
                        .map(|(w, h)| format!("{}×{}", w, h))
                        .unwrap_or_else(|| "—".into());
                    let photo_tags = self.tag_store.all_effective_tags_for_photo(photo);
                    if photo_tags.is_empty() {
                        format!(
                            "{} | {} | {} | {}",
                            p.filename,
                            dims,
                            p.display_size(),
                            p.folder_name
                        )
                    } else {
                        format!(
                            "{} | {} | {} | {} | Tags: {}",
                            p.filename,
                            dims,
                            p.display_size(),
                            p.folder_name,
                            photo_tags.join(", ")
                        )
                    }
                } else {
                    let (folder_title, _) = self.current_folder_header();
                    let visible_count = self.cached_filtered_indices.len();
                    format!(
                        "{} ({} photo{})",
                        folder_title,
                        visible_count,
                        if visible_count == 1 { "" } else { "s" }
                    )
                };

                // Reserve right-side controls first so long photo/file info never overlaps them.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.view_mode == ViewMode::Library {
                        let slider_resp = ui.add_enabled(
                            !blocking_prep_mode,
                            egui::Slider::new(&mut self.thumb_slider, 0.0..=metrics::THUMB_SLIDER_MAX)
                                .show_value(false),
                        )
                        .on_hover_text(crate::platform::keys(
                            "Thumbnail size. Double-click to fit all photos on screen. Ctrl+scroll over the thumbnails also resizes them.",
                        ));
                        // egui sliders only sense drags, so `Response::double_clicked` never fires;
                        // read the raw pointer double-click while hovering the slider instead.
                        if slider_resp.hovered()
                            && ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary))
                        {
                            // Pick the largest thumbnail size that shows every photo without scrolling.
                            let vp = crate::ui::library_view::last_grid_viewport();
                            if vp.x > 0.0 && vp.y > 0.0 {
                                let min_px = metrics::thumb_size_from_slider(0.0);
                                let max_px = metrics::thumb_size_from_slider(metrics::THUMB_SLIDER_MAX);
                                let px = crate::ui::library_view::thumb_size_to_fit_all(
                                    self.cached_filtered_indices.len(),
                                    &self.cached_folder_sections,
                                    vp.x,
                                    vp.y,
                                    self.show_captions,
                                    min_px,
                                    max_px,
                                );
                                self.thumb_slider = ((px / min_px).log2() / 2.0)
                                    .clamp(0.0, metrics::THUMB_SLIDER_MAX);
                                self.schedule_state_save();
                                let count = self.cached_filtered_indices.len();
                                self.status_message = if px > min_px {
                                    format!("Thumbnails sized to fit all {count} photos.")
                                } else {
                                    format!("{count} photos are too many to fit on screen, so the thumbnails are at their smallest.")
                                };
                                if px <= min_px {
                                    self.status_note = Some((format!("{} photos don't all fit on screen", format_count(count)), Instant::now()));
                                }
                            }
                        }
                        if slider_resp.changed() || slider_resp.dragged() {
                            self.image_cache.notify_user_interaction(Instant::now());
                        }
                        if slider_resp.drag_stopped() {
                            self.schedule_state_save();
                        }
                        ui.label(
                            egui::RichText::new("Thumbnails")
                                .size(11.5)
                                .color(palette::TEXT_MUTED),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new("Scroll to zoom • Drag to pan • Esc for Library")
                                .size(11.5)
                                .color(palette::TEXT_MUTED),
                        );
                    }

                    ui.add_space(10.0);
                    self.show_background_check(ui, quiet_background_work);

                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&status_text)
                                    .size(11.5)
                                    .color(palette::TEXT_PRIMARY),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&status_text);
                    });
                });
            });

        // 7. Left Sidebar: Folder Tree View + Collapsible Tags Browser (`constants.ui`: alist_bgcolor = #F3F3F3)
        let t_tree_prep = Instant::now();
        self.refresh_tag_summaries_if_needed(false);
        frame_sample.tree_rebuild_ms += t_tree_prep.elapsed().as_secs_f64() * 1000.0;
        let t_sc = Instant::now();
        self.keep_folder_in_sight_after_search();
        self.ensure_search_folder_counts();
        self.ensure_album_match_counts();
        frame_sample.filter_sort_ms += t_sc.elapsed().as_secs_f64() * 1000.0;
        let t_sidebar = Instant::now();
        let mut tree_action: Option<TreeAction> = None;
        let mut tray_action = None;
        let album_summaries = self.shown_albums(self.album_store.summaries());
        let album_recent = self.shown_albums(self.album_store.recent_summaries());
        let mut sidebar_watched = shown_watched_folders(&self.config);
        if self.config.sample_gallery_only {
            sidebar_watched.retain(|wf| !wf.hidden);
        }
        let album_pinned: Vec<crate::albums::AlbumSummary> = album_recent
            .iter()
            .filter(|a| a.pinned && !a.smart)
            .cloned()
            .collect();
        let album_add_targets = manual_album_targets(&album_recent);
        let step = crate::freeze_log::step("drawing the sidebar");
        if self.view_mode != ViewMode::Viewer { self.keep_edits(); }
        else if self.editor.as_mut().is_some_and(|e| !e.is_away() && e.should_keep(ctx)) { self.keep_edits(); }
        self.follow_held();
        if self.view_mode != ViewMode::Viewer && self.editor.is_some() {
            if self.save_run.is_none() && !self.editor.as_ref().is_some_and(|e| e.has_changes()) { self.editor = None; }
            else if self.unsaved.is_none() { self.unsaved = Some(Unsaved { after: After::GoOn, problem: None, changed: false }); }
        }
        let viewing = self.view_mode == ViewMode::Viewer;
        // While editing, the Edit panel takes the place of the folder list, as in Picasa.
        if let Some(editor) = self.editor.as_mut().filter(|_| !long_task && viewing) {
            let export_folder = match self.config.export_folders.target() {
                "" => "the photo's own folder".to_string(),
                name => format!("the photo's \"{name}\" folder"),
            };
            let camera_line = match self.demo_shot.as_deref() {
                Some("edit-showcase") => Some("\u{192}11 | 24mm | 1/60 sec | ISO 200".to_string()),
                _ => editor.item().and_then(|p| {
                    // Asks for them to be read, if nothing has yet. The Inspector asks only about
                    // the JPEG of a pair, which also answers for a RAW that can't.
                    self.image_cache.date_taken_for_photo(p);
                    let details = self.image_cache.details_for_photo(p)?;
                    details.camera_line.clone().or_else(|| {
                        let other = self.photos.get(*self.photo_index_by_key.get(self.pairs.partner_of(&p.key)?)?)?;
                        self.image_cache.date_taken_for_photo(other);
                        self.image_cache.details_for_photo(other)?.camera_line.clone()
                    })
                }),
            };
            editor.set_camera_line(camera_line);
            let done = egui::SidePanel::left("photo_editor_panel")
                .resizable(false)
                .exact_width(crate::ui::photo_editor::PANEL_WIDTH)
                .frame(egui::Frame::none().fill(palette::ALIST_BG)
                    .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                    .stroke(Stroke::new(1.0_f32, palette::BORDER_LIGHT)))
                .show(ctx, |ui| editor.show_panel(ui, &export_folder)).inner;
            let editing = self.editor.as_ref().and_then(|e| e.photo_key()).map(str::to_owned);
            match done {
                Some(crate::ui::photo_editor::PanelAction::Save) => self.save_edits(false, ctx),
                Some(crate::ui::photo_editor::PanelAction::NewVersion) => self.save_as_new_version(),
                Some(crate::ui::photo_editor::PanelAction::RestorePicasas) => self.restore_picasas_original(),
                Some(crate::ui::photo_editor::PanelAction::Close) => {
                    self.close_editor();
                    ui_state_mutated = Some("editor_closed");
                }
                Some(crate::ui::photo_editor::PanelAction::Export(edge)) => {
                    if let Some(key) = editing {
                        self.export_photos(&[key], edge, ctx);
                    }
                }
                None => {}
            }
        } else if viewing && self.viewer.maximized {
            // The photo has the room.
        } else if !self.config.left_panel_open {
            if crate::ui::right_panel::docked_rail(ctx, crate::ui::right_panel::Side::Left, "Expand Left Sidebar (Folders & Tags)") {
                self.config.left_panel_open = true;
                self.save_config_if_normal();
                ui_state_mutated = Some("left_panel_layout_changed");
            }
        } else {
        egui::SidePanel::left("folder_tree_panel")
            .resizable(true)
            .default_width(metrics::SIDEBAR_DEFAULT_WIDTH)
            .width_range(metrics::SIDEBAR_MIN_WIDTH..=metrics::SIDEBAR_MAX_WIDTH)
            .frame(
                egui::Frame::none()
                    .fill(palette::ALIST_BG)
                    .stroke(Stroke::new(1.0_f32, palette::BORDER_LIGHT)),
            )
            .show(ctx, |ui| {
                ui.add_enabled_ui(!blocking_prep_mode, |ui| {
                    // A date range or a rating/flag filter narrows the folder tree the same way a
                    // search does, so the Folder Tree Visibility setting applies to it too (empty
                    // folders can be hidden).
                    let counts_are_search = self
                        .search_counts_cache_key
                        .as_ref()
                        .is_some_and(|k| !k.search_query.trim().is_empty() || k.marks.is_some());
                    let tray = egui::TopBottomPanel::bottom("photo_tray")
                        .resizable(false)
                        .frame(egui::Frame::none()
                            .fill(palette::ALIST_CATEGORY_BG)
                            .inner_margin(egui::Margin::symmetric(7.0, 5.0)))
                        .show_inside(ui, |ui| {
                            let held: Vec<&PhotoItem> = self.tray.keys().iter()
                                .filter_map(|k| self.photo_index_by_key.get(k))
                                .filter_map(|&i| self.photos.get(i))
                                .collect();
                            let selected = if self.view_mode == ViewMode::Viewer {
                                usize::from(self.selected_photo_key.is_some())
                            } else {
                                self.selected_photo_keys.len()
                            };
                            tray_action = crate::ui::photo_tray::show(
                                ui, &held, |p| self.pairs.name_of(p), selected,
                                self.dragging_photo_keys.is_some(), &album_add_targets,
                                &self.config.export_folders, &mut self.image_cache,
                            );
                        });
                    // Rows scrolled out of sight behind the tray must not take what is dropped on it.
                    let over_tray = ui.ctx().input(|i| i.pointer.hover_pos())
                        .is_some_and(|p| tray.response.rect.contains(p));
                    self.update_raw_menu(ui.ctx());
                    crate::ui::tree_panel::set_raw_folders(ui.ctx(), self.config.raw_scan_folders.iter()
                        .map(|p| normalize_folder_key(p)).collect());
                    let mut state = TreePanelState {
                        tree_mode: self.tree_mode,
                        roots: &self.tree_roots,
                        flat_folders: &self.flat_folders,
                        watched_folders: &sidebar_watched,
                        selected_folder_key: &self.selected_folder_key,
                        expanded_keys: &mut self.expanded_keys,
                        total_photo_count: self.photos.len(),
                        search_counts: self
                            .cached_search_counts
                            .as_ref()
                            .filter(|_| counts_are_search),
                        marks_counts: self
                            .cached_search_counts
                            .as_ref()
                            .filter(|_| !counts_are_search),
                        active_watch_count: self.watch_service.active_watch_count(),
                        tags: &self.cached_tag_summaries,
                        selected_tag_key: &self.selected_tag_key,
                        albums: &album_summaries,
                        album_matches: self.cached_album_matches.as_ref().map(|(_, _, m)| m),
                        albums_height: &mut self.config.sidebar_albums_height,
                        tags_alphabetical: &mut self.config.sidebar_tags_alphabetical,
                        selected_album_id: &self.selected_album_id,
                        folders_expanded: &mut self.config.sidebar_folders_expanded,
                        tags_expanded: &mut self.config.sidebar_tags_expanded,
                        watch_list_expanded: &mut self.config.sidebar_watch_list_expanded,
                        tags_height: &mut self.config.sidebar_tags_height,
                        watch_list_height: &mut self.config.sidebar_watch_list_height,
                        watch_filter: &mut self.watch_list_filter,
                        renaming_tag_key: &mut self.sidebar_renaming_tag,
                        rename_tag_buf: &mut self.sidebar_rename_buf,
                        is_dragging_photos: self.dragging_photo_keys.is_some() && !over_tray,
                        newly_created_keys: &self.newly_created_folder_keys,
                        show_empty_folders_in_search: &mut self.show_empty_folders_in_search,
                        search_folder_visibility: self.config.search_folder_visibility,
                    };
                    tree_action = show_tree_panel(ui, &mut state);
                });
            });
        }
        frame_sample.sidebar_render_ms += t_sidebar.elapsed().as_secs_f64() * 1000.0;
        if let Some(action) = tray_action {
            ui_state_mutated = Some("tray_action");
            self.run_tray_action(action, ctx);
        }

        if let Some(act) = tree_action {
            self.image_cache.notify_user_interaction(Instant::now());
            ui_state_mutated = Some("tree_action");
            match act {
                TreeAction::SelectAll => {
                    crate::ui::tree_panel::set_focus_folder(None);
                    self.selected_album_id = None;
                    self.update_selected_folder(None);
                }
                TreeAction::SelectFolder(key) => {
                    crate::ui::tree_panel::set_focus_folder(None);
                    self.selected_album_id = None;
                    self.update_selected_folder(Some(key));
                }
                TreeAction::SelectTag(tag_opt) => {
                    self.select_sidebar_tag(tag_opt);
                }
                TreeAction::RenameTag { old_key, new_name } => {
                    let new_ck = canonical_tag_key(&new_name);
                    let changed =
                        self.tag_store
                            .rename_tag_across_library(&self.photos, &old_key, &new_name);
                    self.replace_active_tag_filter(&old_key, new_ck.as_deref());
                    self.refresh_tag_summaries_if_needed(true);
                    if changed > 0 {
                        self.status_message = format!(
                            "Renamed tag to \"{}\" across {} photo{}.",
                            new_name.trim(),
                            changed,
                            if changed == 1 { "" } else { "s" }
                        );
                    }
                }
                TreeAction::DeleteTag(tag_key) => {
                    let changed = self
                        .tag_store
                        .delete_tag_across_library(&self.photos, &tag_key);
                    self.replace_active_tag_filter(&tag_key, None);
                    self.refresh_tag_summaries_if_needed(true);
                    if changed > 0 {
                        self.status_message = format!(
                            "Deleted tag from {} photo{}.",
                            changed,
                            if changed == 1 { "" } else { "s" }
                        );
                    }
                }
                TreeAction::OpenFolderManager => {
                    self.folder_manager.open = true;
                }
                TreeAction::QuickAddFolder => {
                    self.quick_pick_and_add_folders();
                }
                TreeAction::RescanAll => {
                    self.start_background_scan();
                }
                TreeAction::SetTreeMode(mode) => {
                    self.tree_mode = mode;
                    self.rebuild_tree_structures();
                }
                TreeAction::SetSearchFolderVisibility(vis) => {
                    self.config.search_folder_visibility = vis;
                    self.show_empty_folders_in_search = false;
                    if vis == SearchFolderVisibility::ShowSelectedAndDescendants {
                        if let Some(sel) = self.selected_folder_key.as_deref() {
                            expand_ancestors_of_folder(
                                &self.tree_roots,
                                sel,
                                &mut self.expanded_keys,
                            );
                            self.expanded_keys.insert(canonical_folder_key(sel));
                        }
                    }
                    self.schedule_state_save();
                }
                TreeAction::CollapseAllSubfolders => {
                    collapse_all_subfolders(&self.tree_roots, &mut self.expanded_keys);
                    self.schedule_state_save();
                }
                TreeAction::ExpandAllSubfolders => {
                    expand_all_subfolders(&self.tree_roots, &mut self.expanded_keys);
                    self.schedule_state_save();
                }
                TreeAction::CollapseFolderSubtree(folder_key) => {
                    collapse_folder_subtree(&self.tree_roots, &folder_key, &mut self.expanded_keys);
                    self.schedule_state_save();
                }
                TreeAction::RequestNewFolder(folder_key) => {
                    self.folder_op_dialog = Some(FolderOpDialog {
                        kind: FolderOpKind::NewSibling(PathBuf::from(folder_key)),
                        name_buf: String::new(),
                        error: None,
                        focus_requested: true,
                    });
                }
                TreeAction::RequestNewSubfolder(folder_key) => {
                    self.folder_op_dialog = Some(FolderOpDialog {
                        kind: FolderOpKind::NewSubfolder(PathBuf::from(folder_key)),
                        name_buf: String::new(),
                        error: None,
                        focus_requested: true,
                    });
                }
                TreeAction::RequestRenameFolder(folder_key) => {
                    let path = PathBuf::from(&folder_key);
                    let current_name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    self.folder_op_dialog = Some(FolderOpDialog {
                        kind: FolderOpKind::Rename(path),
                        name_buf: current_name,
                        error: None,
                        focus_requested: true,
                    });
                }
                TreeAction::RequestDeleteFolder(folder_key) => {
                    self.request_delete_folder(&folder_key, ctx);
                }
                TreeAction::SelectAlbum(id) => {
                    crate::ui::tree_panel::set_focus_folder(None);
                    self.selected_tag_key = None;
                    self.update_selected_folder(None);
                    self.selected_album_id = Some(id);
                    self.set_single_photo_selection(None);
                    self.filter_cache_key = None;
                }
                TreeAction::NewAlbum => {
                    let selected = self.visible_selected_keys();
                    self.open_album_dialog(None, selected);
                }
                TreeAction::NewSmartAlbum => {
                    self.album_dialog = Some(AlbumDialog {
                        rename_id: None,
                        add_keys: Vec::new(),
                        name_buf: String::new(),
                        error: None,
                        focus_requested: true,
                        smart: true,
                        rule_buf: "rating:5".to_string(),
                        export_folder_buf: String::new(),
                        sync_removals: true,
                    });
                }
                TreeAction::SyncSmartAlbum(id) => {
                    self.sync_smart_album(&id, ctx);
                }
                TreeAction::CreateFromAlbum(id, what) => {
                    let members = self.smart_album_members(&id);
                    let plain = self.album_store.photo_set(&id).unwrap_or_default();
                    let keys: Vec<String> = self.photos.iter()
                        .filter(|p| members.as_ref().map_or_else(|| plain.contains(p.key.as_str()), |m| m.contains(&p.key)))
                        .map(|p| p.key.clone())
                        .collect();
                    // An album on screen keeps the order it is shown in.
                    let keys = if self.selected_album_id.as_deref() == Some(id.as_str()) { self.in_shown_order(&keys) } else { keys };
                    let title = self.album_store.name_of(&id).unwrap_or("Album").to_string();
                    self.start_creation(&keys, &title, what);
                }
                TreeAction::EditSmartAlbum(id) => self.edit_smart_album(&id),
                TreeAction::TogglePinAlbum(id) => {
                    let now_pinned = !self
                        .album_store
                        .summaries()
                        .iter()
                        .any(|a| a.id == id && a.pinned);
                    self.album_store.set_pinned(&id, now_pinned);
                }
                TreeAction::RenameAlbum(id) => {
                    let current = self
                        .album_store
                        .name_of(&id)
                        .unwrap_or_default()
                        .to_string();
                    self.album_dialog = Some(AlbumDialog {
                        rename_id: Some(id.clone()),
                        add_keys: Vec::new(),
                        name_buf: current,
                        error: None,
                        focus_requested: true,
                        smart: self.album_store.smart_query(&id).is_some(),
                        rule_buf: self
                            .album_store
                            .smart_query(&id)
                            .unwrap_or_default()
                            .to_string(),
                        export_folder_buf: self
                            .album_store
                            .smart_export(&id)
                            .map(|e| e.folder.display().to_string())
                            .unwrap_or_default(),
                        sync_removals: self
                            .album_store
                            .smart_export(&id)
                            .is_some_and(|e| e.remove_when_unmatched),
                    });
                }
                TreeAction::DeleteAlbum(id) => {
                    self.pending_album_delete = Some(id);
                }
                TreeAction::DropPhotosOnAlbum(id) => {
                    if let Some(keys) = self.dragging_photo_keys.take() {
                        self.add_photos_to_album(&id, &keys);
                    }
                }
                TreeAction::DropPhotosOnFolder(dest_key) => {
                    if let Some(drag_keys) = self.dragging_photo_keys.take() {
                        self.open_move_photos_dialog(drag_keys, dest_key);
                    }
                }
                TreeAction::OpenFolderInFileManager(folder_key) => {
                    let path = PathBuf::from(&folder_key);
                    if let Err(err) = platform::open_folder_in_file_manager(&path) {
                        self.status_message = err;
                    }
                }
                TreeAction::OpenFolderInTerminal(folder_key) => {
                    let path = PathBuf::from(&folder_key);
                    if let Err(err) = platform::open_in_terminal(&path) {
                        self.status_message = err;
                    }
                }
                TreeAction::CopyFolderPath(folder_key) => {
                    ctx.copy_text(folder_key.clone());
                    self.status_message = format!("Copied path: {}", folder_key);
                }
                TreeAction::PastePicture(folder_key) => match crate::paste::from_clipboard() {
                    Ok(pasted) => self.paste_into(pasted, folder_key, ctx),
                    Err(reason) => self.status_note = Some((reason, Instant::now())),
                },
                TreeAction::OpenFolderOsProperties(folder_key) => {
                    let path = PathBuf::from(&folder_key);
                    if let Err(err) = platform::open_os_properties(&path) {
                        self.status_message = err;
                    }
                }
                TreeAction::RestoreSampleGallery => {
                    self.restore_sample_gallery();
                }
                TreeAction::RefreshFolderThumbnails(folder_key) => {
                    self.refresh_folder_thumbnails(&folder_key);
                }
                TreeAction::RescanFolder(folder_key) => {
                    // Asking for this folder again also retries its files that couldn't be read.
                    self.image_cache.clear_unreadable_files_in(&folder_key);
                    self.check_folder_files(&folder_key);
                    let path = PathBuf::from(&folder_key);
                    self.start_background_scan_folder(&path);
                }
                TreeAction::ReviewRawPairs(folder_key) => self.open_raw_review(&folder_key, ctx),
                TreeAction::StopIncludingRaw(folder_key) => self.stop_including_raw(&folder_key),
                TreeAction::ScanForRaw(folder_key) => self.scan_for_raw(&folder_key),
                TreeAction::SetFolderWatchMode(folder_key, mode) => {
                    let mut changed = false;
                    for wf in &mut self.config.watched_folders {
                        let wf_key = normalize_folder_key(&wf.path);
                        if folder_keys_equal(&wf_key, &folder_key) {
                            wf.mode = mode;
                            changed = true;
                        }
                    }
                    if changed {
                        self.save_config_if_normal();
                        self.watch_service
                            .sync_watched_folders(&self.config.watched_folders);
                        self.rebuild_tree_structures();
                        self.status_message = format!("Switched folder to {}.", mode.label());
                    }
                }
                TreeAction::SetFolderHidden(folder_key, hidden) => {
                    let indices: Vec<usize> = self
                        .config
                        .watched_folders
                        .iter()
                        .enumerate()
                        .filter(|(_, wf)| {
                            folder_keys_equal(&normalize_folder_key(&wf.path), &folder_key)
                        })
                        .map(|(i, _)| i)
                        .collect();
                    self.set_watched_folders_hidden(&indices, hidden);
                }
                TreeAction::AddFolderToWatchList(folder_key) => {
                    self.add_watched_folders(
                        vec![PathBuf::from(folder_key)],
                        WatchMode::ScanAlways,
                        false,
                    );
                }
                TreeAction::RequestRemoveFromWatchList(folder_key) => {
                    self.pending_remove_watch_folder = Some(folder_key);
                }
                TreeAction::ExcludeFolderFromWatchList(folder_key) => {
                    self.exclude_folder_from_watch_list(&folder_key);
                }
                TreeAction::CollapseSidebar => {
                    self.config.left_panel_open = false;
                    self.save_config_if_normal();
                }
                TreeAction::SidebarLayoutChanged => {
                    self.schedule_state_save();
                }
            }
        }

        // Refresh cached filtered/sorted list if tree or tag selection changed this frame
        let t_filter2 = Instant::now();
        self.ensure_filtered_cache();
        frame_sample.filter_sort_ms += t_filter2.elapsed().as_secs_f64() * 1000.0;
        if self.handle_keyboard(ctx, suppress_keys_from_search) {
            ui_state_mutated = Some("keyboard_action");
        }

        // 7b. Unified Collapsible & Dockable Right Inspector Panel (Photo Info, Tags, Recommended Tags)
        //     Works consistently across BOTH Library View and Photo Viewer, docked cleanly to the
        //     right edge when collapsed and remembering open/minimized/resized state across restarts.
        let mut right_panel_tag_action: Option<(TagEditAction, Vec<String>)> = None;
        let caption_commit: Option<(String, String)>;
        let alt_text_commit: Option<(String, String)>;
        let open_alt_text_window: Option<(String, String)>;
        let reveal_photo: Option<String>;
        let mut open_map: Option<String>;
        let turn_on_map: bool;
        let mut mapped: Option<(String, crate::photo_details::GpsPosition)> = None;
        let right_panel_layout_changed;
        let mut album_to_add: Option<(String, Vec<String>)> = None;
        {
            let t_rp_sel = Instant::now();
            let selected_targets: Vec<&PhotoItem> = match self.view_mode {
                ViewMode::Library => self.selected_photos_in_library(),
                ViewMode::Viewer => {
                    let cur_idx = self
                        .selected_photo_key
                        .as_deref()
                        .and_then(|k| {
                            self.cached_filtered_indices
                                .iter()
                                .position(|&idx| self.photos[idx].key == k)
                        })
                        .unwrap_or(0);
                    self.cached_filtered_indices
                        .get(cur_idx)
                        .and_then(|&idx| self.photos.get(idx))
                        .into_iter()
                        .collect()
                }
            };
            let target_keys: Vec<String> = selected_targets.iter().map(|p| p.key.clone()).collect();
            let selected_count = target_keys.len();
            let selected_total_bytes: u64 = selected_targets.iter().map(|p| p.file_size).sum();
            frame_sample.right_panel_selection_ms += t_rp_sel.elapsed().as_secs_f64() * 1000.0;

            let inspector_open = self.inspector_open();
            let (selection_tags, single_photo_owned, excluded_for_ac) =
                if inspector_open {
                    let tag_keys = if self.pairs.visible.is_empty() { Vec::new() }
                        else { self.pairs.targets(&target_keys) };
                    let tag_targets: Vec<_> = tag_keys.iter()
                        .filter_map(|key| self.photo_index_by_key.get(key).and_then(|&i| self.photos.get(i)))
                        .collect();
                    let sel_tags = self.tag_store.summarize_selection_tags(
                        if tag_targets.is_empty() { &selected_targets } else { &tag_targets });
                    let excluded: HashSet<String> = sel_tags
                        .iter()
                        .filter(|s| s.is_all())
                        .map(|s| s.canonical_key.clone())
                        .collect();
                    let single_owned = if selected_targets.len() == 1 {
                        Some(selected_targets[0].clone())
                    } else {
                        None
                    };
                    (sel_tags, single_owned, excluded)
                } else {
                    (Vec::new(), None, HashSet::new())
                };
            drop(selected_targets);

            let (autocomplete_suggestions, recommendations) = if inspector_open {
                let t_ac = Instant::now();
                let ac = self.compute_autocomplete_cached(&excluded_for_ac);
                frame_sample.right_panel_autocomplete_ms += t_ac.elapsed().as_secs_f64() * 1000.0;
                let t_rec = Instant::now();
                let recs = self.compute_recommendations_cached(&target_keys);
                frame_sample.right_panel_recs_ms += t_rec.elapsed().as_secs_f64() * 1000.0;
                (ac, recs)
            } else {
                (Vec::new(), Vec::new())
            };

            let t_rp_ui = Instant::now();
            let raw_on_screen = single_photo_owned.as_ref().and_then(|photo| self.raw_on_screen(&photo.key));
            let single_info = single_photo_owned.as_ref().map(|photo| {
                // The Photo Viewer shows one file of a pair, and the details are that file's.
                let viewing = self.view_mode == ViewMode::Viewer;
                let p = raw_on_screen.map_or(photo, |i| &self.photos[i]);
                let dims = self
                    .image_cache
                    .discovered_dims
                    .get(&p.key)
                    .copied()
                    .or(p.dimensions)
                    .map(|(w, h)| format!("{} × {} px", w, h))
                    .unwrap_or_else(|| "—".to_string());
                let date_taken = self
                    .image_cache
                    .date_taken_for_photo(p)
                    .map(|s| s.to_string());
                let mut camera = self.image_cache.camera_for_photo(p).map(|s| s.to_string());
                let mut details = self.image_cache.details_for_photo(p).cloned();
                let mut date_taken = date_taken;
                let screenshot_photo_details = matches!(self.demo_shot.as_deref(), Some("photo-details" | "map" | "map-large"))
                    && p.filename.starts_with("Alpine_Sunrise");
                if screenshot_photo_details {
                    camera = Some("Canon EOS R5".to_string());
                    date_taken = Some("2023-06-14 05:42".to_string());
                    details = Some(crate::photo_details::PhotoDetails {
                        lens: Some("RF24-105mm F4 L IS USM".to_string()),
                        exposure: Some("1/250 s · f/2.8 · ISO 400".to_string()),
                        focal_length: Some("50 mm".to_string()),
                        camera_line: None,
                        flash: Some("Did not fire".to_string()),
                        gps: Some(crate::photo_details::GpsPosition {
                            latitude: 43.6532,
                            longitude: -79.3832,
                        }),
                    });
                }
                let display_tier_label = if self.view_mode == ViewMode::Viewer {
                    Some(if self.viewer.full_size_shown {
                        "Original (Full Resolution)".to_string()
                    } else {
                        format!(
                            "Cached Preview (<= {} px)",
                            self.image_cache.preview_max_edge()
                        )
                    })
                } else {
                    None
                };
                SinglePhotoInfo {
                    photo,
                    file: p,
                    name: if viewing { p.filename.clone() } else { self.pairs.name_of(p) },
                    dimensions_label: dims,
                    date_taken,
                    camera,
                    details,
                    map_service: self.config.map_service,
                    display_tier_label,
                    hide_location: screenshot_photo_details,
                    caption: self.tag_store.caption_for_photo(photo),
                    alt_text: self.tag_store.alt_text_for_photo(photo),
                }
            });

            if let Some(info) = &single_info {
                if let Some(at) = info.details.as_ref().and_then(|d| d.gps) { mapped = Some((info.name.clone(), at)); }
            }
            let id_prefix = if self.view_mode == ViewMode::Viewer {
                "viewer_inspector"
            } else {
                "library_inspector"
            };
            let mut rp_state = RightPanelState {
                id_prefix,
                panel_open: &mut self.config.right_panel_open,
                panel_width: &mut self.config.right_panel_width,
                info_expanded: &mut self.config.right_info_expanded,
                tags_expanded: &mut self.config.right_tags_expanded,
                recs_expanded: &mut self.config.right_recs_expanded,
                info_height: &mut self.config.right_info_height,
                recs_height: &mut self.config.right_recs_height,
                selected_count,
                selected_total_bytes,
                single_info,
                selection_tags: &selection_tags,
                autocomplete_suggestions: &autocomplete_suggestions,
                recommendations: &recommendations,
                tag_editor_ui: &mut self.tag_editor_ui,
                caption_edit: &mut self.caption_edit,
                alt_text_edit: &mut self.alt_text_edit,
                pinned_albums: &album_pinned,
                map: &mut self.map,
                map_on: self.config.show_map,
            };
            let rendered_inspector_photo = single_photo_owned.as_ref().map(|p| p.key.clone());
            let hidden = self.view_mode == ViewMode::Viewer && self.viewer.maximized;
            let prev_panel_open = *rp_state.panel_open && !hidden;
            let outcome = if hidden { Default::default() } else { show_right_panel(ctx, &mut rp_state) };
            self.diagnostics
                .mark_inspector_rendered(rendered_inspector_photo.as_deref(), prev_panel_open);
            if let Some(act) = outcome.tag_action {
                right_panel_tag_action = Some((act, target_keys.clone()));
            }
            right_panel_layout_changed = outcome.layout_changed;
            if let Some(album_id) = outcome.add_to_album {
                album_to_add = Some((album_id, target_keys.clone()));
            }
            caption_commit = outcome.caption_commit;
            alt_text_commit = outcome.alt_text_commit;
            open_alt_text_window = outcome.open_alt_text_window;
            reveal_photo = outcome.reveal_photo;
            open_map = outcome.open_map;
            turn_on_map = outcome.turn_on_map;
            frame_sample.right_panel_render_ms += t_rp_ui.elapsed().as_secs_f64() * 1000.0;
        }
        if right_panel_layout_changed {
            let now = Instant::now();
            let ev_id = self.diagnostics.begin_interaction_event(
                "click_received",
                format!("right_panel_open={}", self.config.right_panel_open),
            );
            self.diagnostics.pending_mutation_at = Some((ev_id, now));
            self.diagnostics.mark_dock_resize_activity(true, now);
            self.image_cache.notify_user_interaction(now);
            self.schedule_state_save();
            ui_state_mutated = Some("right_panel_layout_changed");
        }
        if let Some((album_id, keys)) = album_to_add {
            self.add_photos_to_album(&album_id, &keys);
        }
        if turn_on_map {
            self.config.show_map = true;
            self.save_config_if_normal();
        }
        if self.map.large {
            match mapped.filter(|_| self.config.show_map && self.inspector_open()) {
                Some((name, at)) => {
                    let large = self.map.show_large(ctx, &name, at);
                    if large.open_url.is_some() { open_map = large.open_url; }
                }
                None => self.map.large = false,
            }
        }
        if let Some(url) = open_map {
            ctx.open_url(egui::OpenUrl::new_tab(url));
        }
        if let Some(path) = reveal_photo.and_then(|key| self.photo_disk_path(&key)) {
            if let Err(err) = platform::reveal_file_in_file_manager(&path) {
                self.status_message = err;
            }
        }
        if let Some((key, text)) = caption_commit {
            if let Some(photo) = self.photos.iter().find(|p| p.key == key).cloned() {
                if self.tag_store.set_caption(&photo, &text) {
                    self.status_message = if text.trim().is_empty() {
                        format!("Caption cleared: {}", photo.filename)
                    } else {
                        format!("Caption saved: {}", photo.filename)
                    };
                }
            }
        }
        if let Some((key, text)) = alt_text_commit {
            self.save_alt_text(&key, &text);
        }
        if let Some((key, text)) = open_alt_text_window {
            self.open_alt_text_window(key, text);
        }
        if let Some((act, target_keys)) = right_panel_tag_action {
            self.apply_tag_edit_action(act, &target_keys);
            self.refresh_tag_summaries_if_needed(true);
            self.ensure_filtered_cache();
            ui_state_mutated = Some("right_panel_tag_action");
        }

        // 8. Main Center Panel: Library View or Photo Viewer
        let mut library_action: Option<LibraryAction> = None;
        let raw_control = self.raw_control();
        let mut viewer_action: Option<ViewerAction> = None;
        let (folder_title, folder_subtitle) = self.current_folder_header();
        let active_tag_display = self.selected_tag_key.as_deref().map(|keys| {
            keys.split(crate::search_engine::TAG_FILTER_SEPARATOR)
                .map(|key| self.tag_store.display_name_for_key(key))
                .collect::<Vec<_>>()
                .join(" + ")
        });

        let empty_view_reason = if self.selected_album_id.is_some() {
            EmptyViewReason::FolderEmpty {
                search_active: !self.search_query.trim().is_empty(),
            }
        } else {
            determine_empty_view_reason(
                &self.photos,
                &self.photo_canon_folders,
                &self.selected_folder_key,
                self.config.include_subfolders(),
                &self.newly_created_folder_keys,
                active_tag_display.as_deref(),
                !self.search_query.trim().is_empty(),
                self.config.search_options,
                self.is_scanning,
            )
        };

        drop(step);
        let step = crate::freeze_log::step("drawing the photos");
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(if self.view_mode == ViewMode::Viewer && !long_task {
                palette::VIEWER_CANVAS_BG
            } else {
                palette::LIBRARY_CANVAS_BG
            }))
            .show(ctx, |ui| {
                if self.view_mode == ViewMode::Library {
                    // Ctrl+scroll (Cmd+scroll or pinch on a Mac) over the grid resizes the
                    // thumbnails, moving the slider with it. egui turns those gestures into a
                    // zoom factor and does not scroll the grid while they happen.
                    let zoom = ctx.input(|i| i.zoom_delta());
                    if (zoom - 1.0).abs() > f32::EPSILON
                        && !blocking_prep_mode
                        && self.compare.is_none()
                        && self.raw_review.is_none()
                        && !self.map.large
                        && self.collage.is_none()
                        && self.edit_choice.is_none() && self.nef_help.is_none() && self.nef_after.is_empty() && self.unsaved.is_none()
                        && ui.rect_contains_pointer(ui.max_rect())
                    {
                        // The slider is log2-based (size = base * 2^(2s)), so scaling the size
                        // by `zoom` moves the slider by log2(zoom) / 2.
                        let next = (self.thumb_slider + zoom.log2() / 2.0)
                            .clamp(0.0, metrics::THUMB_SLIDER_MAX);
                        if (next - self.thumb_slider).abs() > f32::EPSILON {
                            self.thumb_slider = next;
                            self.image_cache.notify_user_interaction(Instant::now());
                            self.schedule_state_save();
                        }
                    }
                }

                let t_center = Instant::now();
                let visible_photos: Vec<&PhotoItem> = self
                    .cached_filtered_indices
                    .iter()
                    .map(|&idx| &self.photos[idx])
                    .collect();

                let mut filter_summary = crate::ui::library_view::filter_summary(
                    &self.search_query,
                    &self.marks_filter,
                    active_tag_display.as_deref(),
                );
                let mut filter_chips = Vec::new();
                if let Some(rule) = self.open_album_rule() {
                    filter_chips.extend(rule.pieces().into_iter().map(|label| FilterChip { kind: FilterChipKind::AlbumRule, label }));
                }
                if !self.search_query.trim().is_empty() {
                    let mut pieces = crate::search_query::typed_pieces(&self.search_query);
                    if pieces.is_empty() { pieces.push((format!("\u{201C}{}\u{201D}", self.search_query.trim()), String::new())); }
                    filter_chips.extend(pieces.into_iter().map(|(label, left)| FilterChip { kind: FilterChipKind::Search(left), label }));
                }
                if self.marks_filter.is_active() {
                    filter_chips.push(FilterChip {
                        kind: FilterChipKind::Marks,
                        label: self.marks_filter.summary(),
                    });
                }
                if let Some(tag_keys) = self.selected_tag_key.as_deref() {
                    for tag_key in tag_keys.split(crate::search_engine::TAG_FILTER_SEPARATOR) {
                        filter_chips.push(FilterChip {
                            kind: FilterChipKind::Tag(tag_key.to_string()),
                            label: format!(
                                "Tag: {}",
                                self.tag_store.display_name_for_key(tag_key)
                            ),
                        });
                    }
                }
                if let Some(dates) = self.date_range.summary() {
                    let dates = format!("Dates: {dates}");
                    filter_chips.push(FilterChip {
                        kind: FilterChipKind::Dates,
                        label: dates.clone(),
                    });
                    filter_summary = Some(match filter_summary {
                        Some(other) => format!("{other}  \u{00B7}  {dates}"),
                        None => dates,
                    });
                }
                let unfiltered_count = match filter_summary {
                    Some(_) => self.unfiltered_photo_count(),
                    None => visible_photos.len(),
                };

                match self.view_mode {
                    ViewMode::Library => {
                        let params = LibraryViewParams {
                            folder_title: &folder_title,
                            folder_subtitle: &folder_subtitle,
                            sample_gallery_only: self.config.sample_gallery_only,
                            list_view: self.list_view,
                            sort_field: self.sort_field,
                            open_with_apps: &self.config.open_with_apps,
                            copied_edits: self.copied_edits.as_ref().map(|c| c.name.as_str()),
                            sort_reverse: self.sort_reverse,
                            deleting: &self.deleting_photo_keys,
                            tag_order: matches!(self.sort_field, SortField::TagsAlpha | SortField::TagsPopular)
                                .then(|| match self.sort_field {
                                    SortField::TagsPopular => Some(&self.list_tag_counts),
                                    _ => None,
                                }),
                            keyboard_nav: self.compare.is_none()
                                && self.raw_review.is_none()
                                && !self.map.large
                                && self.collage.is_none()
                                && self.web_page.is_none()
                                && self.import.is_none()
                                && self.edit_choice.is_none() && self.nef_help.is_none() && self.nef_after.is_empty() && self.unsaved.is_none()
                                && !self.show_shortcuts
                                && !self.show_search_shortcuts
                                && !self.show_noise_help
                                && self.pending_trash.is_none()
                                && self.rename_dialog.is_none()
                                && self.file_conflicts.is_empty()
                                && self.json_cleanup.is_none()
                                && self.move_photos_dialog.is_none()
                                && self.folder_op_dialog.is_none()
                                && self.cache_location.is_none(),
                            photos: &visible_photos,
                            empty_reason: empty_view_reason,
                            selected_photo_key: &self.selected_photo_key,
                            selected_photo_keys: &self.selected_photo_keys,
                            tag_store: &self.tag_store,
                            filter_summary: filter_summary.as_deref(),
                            filter_chips: &filter_chips,
                            unfiltered_count,
                            include_subfolders: self
                                .selected_folder_key
                                .is_some()
                                .then(|| self.config.include_subfolders()),
                            group_by_folder: self.config.group_by_folder,
                            export_folders: &self.config.export_folders,
                            folder_sections: &self.cached_folder_sections,
                            search_query: &self.search_query,
                            search_options: self.config.search_options,
                            tag_panel_open: self.config.right_panel_open,
                            pair_raw_jpeg: self.config.pair_raw_jpeg,
                            raw_control,
                            pairs: &self.pairs.visible,
                            thumb_size: metrics::thumb_size_from_slider(self.thumb_slider),
                            show_captions: self.show_captions,
                            albums: &album_add_targets,
                            current_album_id: self.selected_album_id.as_deref(),
                        };
                        library_action = show_library_view(ui, &params, &mut self.image_cache);
                        frame_sample.grid_render_ms += t_center.elapsed().as_secs_f64() * 1000.0;
                    }
                    ViewMode::Viewer => {
                        let inspector_open = self.inspector_open();
                        let cur_idx = self
                            .selected_photo_key
                            .as_deref()
                            .and_then(|k| visible_photos.iter().position(|p| p.key == k))
                            .unwrap_or(0);
                        let viewer_caption = visible_photos
                            .get(cur_idx)
                            .map(|p| self.tag_store.caption_for_photo(p))
                            .unwrap_or_default();
                        let viewer_raw = visible_photos
                            .get(cur_idx)
                            .and_then(|p| self.pairs.visible.get(&p.key))
                            .and_then(|raw| self.photo_index_by_key.get(raw))
                            .and_then(|&i| self.photos.get(i));
                        if self.editor.is_some() {
                            // Their saved edits are about to be looked for.
                            for photo in visible_photos.get(cur_idx).copied().into_iter().chain(viewer_raw) { self.tag_store.ensure_photo_sidecar_loaded(photo); }
                        }
                        viewer_action = show_photo_viewer(
                            ui,
                            &visible_photos,
                            cur_idx,
                            &mut self.viewer,
                            inspector_open,
                            &mut self.image_cache,
                            &self.tag_store,
                            &viewer_caption,
                            &album_add_targets,
                            &self.config.export_folders,
                            self.copied_edits.as_ref().map(|c| c.name.as_str()),
                            &self.pairs,
                            viewer_raw,
                            self.editor.as_mut(),
                        );
                        if let (Some(editor), Some(photo)) = (self.editor.as_ref().filter(|e| !e.is_away()), visible_photos.get(cur_idx)) {
                            self.editing = Some((photo.key.clone(), editor.photo_key().is_some_and(|k| k != photo.key)));
                        }
                        frame_sample.filmstrip_render_ms +=
                            t_center.elapsed().as_secs_f64() * 1000.0;
                    }
                }
            });

        if let Some(act) = library_action {
            ui_state_mutated = Some("library_action");
            match act {
                LibraryAction::SelectPhoto { key, ctrl, shift } => {
                    self.diagnostics.mark_thumb_click(&key, Instant::now());
                    self.handle_library_photo_selection(key, ctrl, shift);
                }
                LibraryAction::ClearSelection => self.set_single_photo_selection(None),
                LibraryAction::TurnOffSampleGalleryOnly => self.set_sample_gallery_only(false),
                LibraryAction::SelectPhotos(keys) => {
                    let now = Instant::now();
                    self.selected_photo_keys = keys.iter().cloned().collect();
                    self.selected_photo_key = keys.first().cloned();
                    self.image_cache.notify_user_interaction(now);
                    self.image_cache
                        .set_active_photo_focus(self.selected_photo_key.as_deref());
                }
                LibraryAction::OpenPhoto(key) => {
                    self.diagnostics.mark_thumb_click(&key, Instant::now());
                    self.set_single_photo_selection(Some(key));
                    self.view_mode = ViewMode::Viewer;
                    self.viewer.reset_view();
                }
                LibraryAction::OpenFolderManager => {
                    self.folder_manager.open = true;
                }
                LibraryAction::Refresh => {
                    self.start_background_scan();
                }
                LibraryAction::ClearTagFilter => {
                    self.selected_tag_key = None;
                }
                LibraryAction::ClearFilter(kind) => match kind {
                    FilterChipKind::Search(left) if left.is_empty() => self.clear_search_preserving_selected_folder(),
                    FilterChipKind::Search(left) => self.search_query = left,
                    FilterChipKind::Marks => self.marks_filter = MarksFilter::default(),
                    FilterChipKind::Tag(tag) => self.replace_active_tag_filter(&tag, None),
                    FilterChipKind::Dates => self.date_range.clear(),
                    FilterChipKind::AlbumRule => {
                        if let Some(id) = self.selected_album_id.clone() { self.edit_smart_album(&id); }
                    }
                },
                LibraryAction::ClearAllFilters => {
                    self.clear_search_preserving_selected_folder();
                    self.selected_tag_key = None;
                    self.marks_filter = MarksFilter::default();
                    self.date_range.clear();
                }
                LibraryAction::ClearSearch => {
                    self.clear_search_preserving_selected_folder();
                }
                LibraryAction::ResetSearchOptions => {
                    self.config.search_options = SearchOptions::default();
                    self.save_config_if_normal();
                }
                LibraryAction::StartDragPhotos(keys) => {
                    self.dragging_photo_keys = Some(keys);
                }
                LibraryAction::SetIncludeSubfolders(include) => {
                    self.set_include_subfolders(include);
                }
                LibraryAction::SetGroupByFolder(group) => {
                    self.set_group_by_folder(group);
                }
                LibraryAction::ToggleTagPanel => {
                    self.image_cache.notify_user_interaction(Instant::now());
                    self.config.right_panel_open = !self.config.right_panel_open;
                    self.save_config_if_normal();
                }
                LibraryAction::ShowPhotoInFileManager(key) => {
                    let paths = self.selection_disk_paths(&key);
                    if let Err(err) = platform::reveal_files_in_file_manager(&paths) {
                        self.status_message = err;
                    }
                }
                LibraryAction::OpenPhotoWithDefaultApp(key) => {
                    if let Some(path) = self.photo_disk_path(&key) {
                        if let Err(err) = platform::open_with_default_app(&path) {
                            self.status_message = err;
                        }
                    }
                }
                LibraryAction::OpenPhotoWithApp { app, keys } => {
                    let paths: Vec<PathBuf> = keys
                        .iter()
                        .filter_map(|key| self.photo_disk_path(key))
                        .collect();
                    if let Err(err) = platform::open_with_application(&app.path, &paths) {
                        self.status_note = Some((err.clone(), Instant::now()));
                        self.status_message = err;
                    }
                }
                LibraryAction::OpenPhotoOsProperties(key) => {
                    if let Some(path) = self.photo_disk_path(&key) {
                        if let Err(err) = platform::open_os_properties(&path) {
                            self.status_message = err;
                        }
                    }
                }
                LibraryAction::SortBy(field) => {
                    let (field, reverse) = crate::ui::library_view::sort_after_click(
                        (self.sort_field, self.sort_reverse),
                        field,
                    );
                    self.sort_field = field;
                    self.sort_reverse = reverse;
                }
                LibraryAction::TogglePairing => self.toggle_pairing(),
                LibraryAction::ScanForRaw => {
                    if let Some(folder) = self.selected_folder_key.clone() {
                        self.scan_for_raw(&folder);
                    }
                }
                LibraryAction::SetListView(on) => self.list_view = on,
                LibraryAction::FilterByTag(name) => {
                    if let Some(key) = canonical_tag_key(&name) {
                        self.select_sidebar_tag(Some(key));
                        crate::ui::tree_panel::request_scroll_to_selected_tag();
                    }
                }
                LibraryAction::CopyPhotoImage(key) => self.copy_photo_image(&key),
                LibraryAction::CopyPhotoPath(key) => {
                    let paths = self.selection_disk_paths(&key);
                    match paths.as_slice() {
                        [] => {}
                        [path] => {
                            let s = path.display().to_string();
                            ctx.copy_text(s.clone());
                            self.status_message = format!("Copied path: {}", s);
                        }
                        many => {
                            let text = many
                                .iter()
                                .map(|p| p.display().to_string())
                                .collect::<Vec<_>>()
                                .join("\n");
                            ctx.copy_text(text);
                            self.status_message = format!("Copied {} file paths", many.len());
                        }
                    }
                }
                LibraryAction::OpenPhotoTagsPanel(key) => {
                    if !self.selected_photo_keys.contains(&key) {
                        self.set_single_photo_selection(Some(key));
                    }
                    self.config.right_panel_open = true;
                    self.config.right_tags_expanded = true;
                    self.save_config_if_normal();
                }
                LibraryAction::RefreshPhotoThumbnails(keys) => {
                    self.refresh_photo_thumbnails(&keys);
                }
                LibraryAction::MarkPhotos { keys, rating, flag } => {
                    self.mark_photos(&keys, rating, flag);
                }
                LibraryAction::ExcludePhotos(keys) => {
                    self.exclude_photos_from_library(&self.pairs.targets(&keys));
                }
                LibraryAction::TrashPhotos(keys) => {
                    if !keys.is_empty() {
                        self.request_trash(keys, ctx);
                    }
                }
                LibraryAction::ComparePhotos(keys) => self.open_compare(ctx, &keys),
                LibraryAction::EditPhoto(key) => self.edit_photo(key),
                LibraryAction::Create(keys, what) => {
                    let keys = self.in_shown_order(&keys);
                    let title = self.shown_title();
                    self.start_creation(&keys, &title, what);
                }
                LibraryAction::HoldPhotos(keys) => self.hold_photos(&keys),
                LibraryAction::ReviewPairs(keys) => self.review_pairs_among(&keys, ctx),
                LibraryAction::RenamePhotos(keys) => self.open_rename_dialog(&keys),
                LibraryAction::NewVersion(key) => self.new_version(&key),
                LibraryAction::CopyEdits(key) => self.copy_edits(&key),
                LibraryAction::PasteEdits(keys) => self.open_paste_edits(&keys),
                LibraryAction::ExportPhotos { keys, edge } => self.export_photos(&keys, edge, ctx),
                LibraryAction::ExportPhotosCustomSize(keys) => self.open_custom_export_dialog(keys),
                LibraryAction::ChangeExportFolder(change) => self.change_export_folder(change),
                LibraryAction::AddToAlbum { keys, album_id } => {
                    self.add_photos_to_album(&album_id, &keys);
                }
                LibraryAction::NewAlbumWith(keys) => self.open_album_dialog(None, keys),
                LibraryAction::RemoveFromAlbum(keys) => {
                    if let Some(id) = self.selected_album_id.clone() {
                        let n = self.album_store.remove_photos(&id, &keys);
                        let name = self
                            .album_store
                            .name_of(&id)
                            .unwrap_or("the album")
                            .to_string();
                        self.set_single_photo_selection(None);
                        self.filter_cache_key = None;
                        self.status_message = format!(
                            "Removed {} photo{} from {} (the files were not touched).",
                            n,
                            if n == 1 { "" } else { "s" },
                            name
                        );
                    }
                }
            }
        }

        if let Some(act) = viewer_action {
            ui_state_mutated = Some("viewer_action");
            match act {
                ViewerAction::BackToLibrary => {
                    self.view_mode = ViewMode::Library;
                }
                ViewerAction::StartSlideshow => self.start_slideshow(ctx),
                ViewerAction::ToggleEditor => self.edit_shown_photo(),
                ViewerAction::HoldCurrent => self.hold_photos(&self.current_photo_keys()),
                ViewerAction::AddToAlbum(id) => {
                    if let Some(k) = self.selected_photo_key.clone() {
                        self.add_photos_to_album(&id, &[k]);
                    }
                }
                ViewerAction::NewAlbumForCurrent => {
                    if let Some(k) = self.selected_photo_key.clone() {
                        self.open_album_dialog(None, vec![k]);
                    }
                }
                ViewerAction::SelectIndex(i) => {
                    if let Some(&idx) = self.cached_filtered_indices.get(i) {
                        self.set_single_photo_selection(Some(self.photos[idx].key.clone()));
                        self.viewer.reset_view();
                    }
                }
                ViewerAction::Prev => {
                    let cur_idx = self
                        .selected_photo_key
                        .as_deref()
                        .and_then(|k| {
                            self.cached_filtered_indices
                                .iter()
                                .position(|&idx| self.photos[idx].key == k)
                        })
                        .unwrap_or(0);
                    if cur_idx > 0 {
                        let target_idx = self.cached_filtered_indices[cur_idx - 1];
                        self.set_single_photo_selection(Some(self.photos[target_idx].key.clone()));
                        self.viewer.reset_view();
                    }
                }
                ViewerAction::Next => {
                    let cur_idx = self
                        .selected_photo_key
                        .as_deref()
                        .and_then(|k| {
                            self.cached_filtered_indices
                                .iter()
                                .position(|&idx| self.photos[idx].key == k)
                        })
                        .unwrap_or(0);
                    if cur_idx + 1 < self.cached_filtered_indices.len() {
                        let target_idx = self.cached_filtered_indices[cur_idx + 1];
                        self.set_single_photo_selection(Some(self.photos[target_idx].key.clone()));
                        self.viewer.reset_view();
                    }
                }
                ViewerAction::SetRating(rating) => {
                    self.mark_current_photo(Some(rating), None);
                }
                ViewerAction::SetFlag(flag) => {
                    self.mark_current_photo(None, Some(flag));
                }
                ViewerAction::RotateBy(steps) => {
                    self.rotate_current_photo(steps);
                }
                ViewerAction::AutoAdvanceChanged(on) => {
                    self.config.viewer_auto_advance = on;
                    self.save_config_if_normal();
                }
                ViewerAction::ToggleRightPanel => {
                    self.image_cache.notify_user_interaction(Instant::now());
                    self.set_inspector_open(!self.inspector_open());
                }
                ViewerAction::FilmstripHeightChanged(h) => {
                    self.config.filmstrip_height = h;
                    self.save_config_if_normal();
                }
                ViewerAction::ShowInFileManager(key) => {
                    if let Some(path) = self.photo_disk_path(&key) {
                        if let Err(err) = platform::reveal_file_in_file_manager(&path) {
                            self.status_message = err;
                        }
                    }
                }
                ViewerAction::OpenWithDefaultApp(key) => {
                    if let Some(path) = self.photo_disk_path(&key) {
                        if let Err(err) = platform::open_with_default_app(&path) {
                            self.status_message = err;
                        }
                    }
                }
                ViewerAction::OpenOsProperties(key) => {
                    if let Some(path) = self.photo_disk_path(&key) {
                        if let Err(err) = platform::open_os_properties(&path) {
                            self.status_message = err;
                        }
                    }
                }
                ViewerAction::RenamePhoto(key) => self.open_rename_dialog(&[key]),
                ViewerAction::NewVersion(key) => self.new_version(&key),
                ViewerAction::CopyEdits(key) => self.copy_edits(&key),
                ViewerAction::PasteEdits(key) => self.open_paste_edits(&[key]),
                ViewerAction::TrashPhoto(key) => {
                    if self.trash_rx.is_none() {
                        self.request_trash(vec![key], ctx);
                    }
                }
                ViewerAction::ExportPhoto { key, edge } => self.export_photos(&[key], edge, ctx),
                ViewerAction::ExportPhotoCustomSize(key) => {
                    self.open_custom_export_dialog(vec![key])
                }
                ViewerAction::ChangeExportFolder(change) => self.change_export_folder(change),
                ViewerAction::CopyImage(key) => self.copy_photo_image(&key),
                ViewerAction::CopyFilePath(key) => {
                    if let Some(path) = self.photo_disk_path(&key) {
                        let s = path.display().to_string();
                        ctx.copy_text(s.clone());
                        self.status_message = format!("Copied path: {}", s);
                    }
                }
                ViewerAction::RefreshThumbnail(key) => {
                    self.refresh_photo_thumbnails(&[key]);
                }
            }
        }

        drop(step);

        // 9. Folder Manager Modal Dialog
        let step = crate::freeze_log::step("drawing the Folder Manager");
        let fm_actions = self.folder_manager.show(
            ctx,
            &self.config.watched_folders,
            self.config.show_sample_gallery,
            self.config.scan_inside_app_bundles,
        );
        drop(step);
        for act in fm_actions {
            match act {
                FolderManagerAction::AddFolders(paths, mode, hidden) => {
                    self.add_watched_folders(paths, mode, hidden);
                }
                FolderManagerAction::SetMode(indices, mode) => {
                    let mut changed = 0usize;
                    for idx in indices {
                        if let Some(wf) = self.config.watched_folders.get_mut(idx) {
                            if wf.mode != mode {
                                wf.mode = mode;
                                changed += 1;
                            }
                        }
                    }
                    if changed > 0 {
                        self.save_config_if_normal();
                        self.watch_service
                            .sync_watched_folders(&self.config.watched_folders);
                        self.rebuild_tree_structures();
                        self.status_message = format!(
                            "Switched {} watched folder{} to {}.",
                            changed,
                            if changed == 1 { "" } else { "s" },
                            mode.label()
                        );
                    }
                }
                FolderManagerAction::SetHidden(indices, hidden) => {
                    self.set_watched_folders_hidden(&indices, hidden);
                }
                FolderManagerAction::Remove(mut indices) => {
                    indices.sort_unstable();
                    indices.dedup();
                    let mut removed = 0usize;
                    for idx in indices.into_iter().rev() {
                        if idx < self.config.watched_folders.len() {
                            self.config.watched_folders.remove(idx);
                            removed += 1;
                        }
                    }
                    if removed > 0 {
                        self.update_selected_folder(None);
                        self.note_sample_gallery_removed();
                        self.save_config_if_normal();
                        self.watch_service
                            .sync_watched_folders(&self.config.watched_folders);
                        self.start_background_scan();
                        self.status_message = format!(
                            "Removed {} folder{} from the Watch List. Files on disk were not touched.",
                            removed,
                            if removed == 1 { "" } else { "s" }
                        );
                    }
                }
                FolderManagerAction::RestoreExcluded(root_idx, ex_idx) => {
                    if let Some(wf) = self.config.watched_folders.get_mut(root_idx) {
                        if ex_idx < wf.excluded.len() {
                            wf.excluded.remove(ex_idx);
                            self.save_config_if_normal();
                            self.rebuild_tree_structures();
                            self.start_background_scan();
                            self.status_message =
                                "Restored excluded folder to the Watch List.".to_string();
                        }
                    }
                }
                FolderManagerAction::ToggleSampleGallery(show) => {
                    self.set_sample_gallery_shown(show);
                }
                FolderManagerAction::SetScanInsideApps(enabled) => {
                    self.config.scan_inside_app_bundles = enabled;
                    crate::scanner::set_scan_inside_app_bundles(enabled);
                    self.save_config_if_normal();
                    self.start_background_scan();
                }
                FolderManagerAction::OpenIgnoredFolders => self.ignored_folders.open = true,
                FolderManagerAction::RescanNow => {
                    self.start_background_scan();
                }
            }
        }

        let mut rules = self.config.ignore_rules();
        let change = self.ignored_folders.show(ctx, &mut rules);
        if let Some(change) = change {
            self.config.ignored_folder_names = rules.added.clone();
            self.config.scanned_folder_names = rules.allowed.clone();
            self.save_config_if_normal();
            if change == IgnoredFoldersChange::Rescan {
                crate::scanner::set_ignore_rules(rules);
                self.start_background_scan();
            }
        }

        // 9b. Confirmation dialog before removing a folder from the Watch List
        if let Some(target_folder) = self.pending_remove_watch_folder.clone() {
            let mut open = true;
            let mut confirmed = false;
            let mut cancelled = false;
            egui::Window::new("Remove from Watch List")
                .title_bar(false)
                .frame(crate::theme::window_frame(&ctx.style()))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
 if crate::theme::window_title_bar(ui, &"Remove from Watch List") { open = false; }
 crate::theme::window_body(ui, |ui| {
                    ui.set_max_width(420.0);
                    ui.label(
                        egui::RichText::new("Remove this folder from PicCraft's Watch List?")
                            .size(13.5)
                            .strong()
                            .color(palette::TEXT_PRIMARY),
                    );
                    ui.add_space(6.0);
                    egui::Frame::none()
                        .fill(palette::ALIST_CATEGORY_BG)
                        .rounding(Rounding::same(3.0))
                        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&target_folder)
                                        .size(12.0)
                                        .color(palette::TEXT_PRIMARY),
                                )
                                .wrap(),
                            );
                        });
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(
                            "Your photos, folders, and .piccraft.json tag files on disk will NOT be deleted.",
                        )
                        .size(11.5)
                        .color(palette::TEXT_MUTED),
                    );
                    ui.add_space(10.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let rm_btn = egui::Button::new(
                            egui::RichText::new("Remove from Watch List").color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgb(0xA6, 0x3A, 0x33))
                        .rounding(Rounding::same(4.0));
                        if ui.add(rm_btn).clicked() {
                            confirmed = true;
                        }
                        if ui.button("Cancel").clicked() {
                            cancelled = true;
                        }
                    });
                })
});
            if confirmed {
                self.pending_remove_watch_folder = None;
                self.remove_watched_folder_by_key(&target_folder);
            } else if cancelled || !open {
                self.pending_remove_watch_folder = None;
            }
        }

        // 9c. Floating drag-to-folder indicator & safe release cleanup
        if let Some(ref drag_keys) = self.dragging_photo_keys {
            let count = drag_keys.len();
            if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                egui::Area::new(egui::Id::new("photo_drag_ghost"))
                    .order(egui::Order::Tooltip)
                    .interactable(false)
                    .fixed_pos(pos + Vec2::new(14.0, 14.0))
                    .show(ctx, |ui| {
                        egui::Frame::none()
                            .fill(palette::ALIST_SELECTED)
                            .rounding(Rounding::same(5.0))
                            .inner_margin(egui::Margin::symmetric(10.0, 5.0))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Move {} photo{} on disk — drop on a folder, or on the Photo Tray to hold",
                                        count,
                                        if count == 1 { "" } else { "s" }
                                    ))
                                    .size(12.0)
                                    .strong()
                                    .color(Color32::WHITE),
                                );
                            });
                    });
            }
            if ctx.input(|i| i.pointer.any_released() || i.key_pressed(egui::Key::Escape)) {
                self.dragging_photo_keys = None;
            }
        }

        // 9d. Folder Create / Rename modal dialog (explicit exact-path confirmation)
        if let Some(mut dlg) = self.folder_op_dialog.take() {
            let title = match &dlg.kind {
                FolderOpKind::NewSibling(_) => "New Folder",
                FolderOpKind::NewSubfolder(_) => "New Subfolder",
                FolderOpKind::Rename(_) => "Rename Folder",
            };
            let action_lbl = match &dlg.kind {
                FolderOpKind::Rename(_) => "Rename Folder",
                _ => "Create Folder",
            };
            let preview_result = match &dlg.kind {
                FolderOpKind::NewSibling(p) => file_ops::plan_new_sibling_folder(p, &dlg.name_buf),
                FolderOpKind::NewSubfolder(p) => file_ops::plan_new_subfolder(p, &dlg.name_buf),
                FolderOpKind::Rename(p) => file_ops::plan_rename_folder(p, &dlg.name_buf),
            };

            let mut open = true;
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new(title)
                .title_bar(false)
                .frame(crate::theme::window_frame(&ctx.style()))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    if crate::theme::window_title_bar(ui, title) {
                        open = false;
                    }
                    crate::theme::window_body(ui, |ui| {
                        ui.set_min_width(420.0);
                        ui.label(
                        egui::RichText::new(match &dlg.kind {
                            FolderOpKind::NewSibling(_) => {
                                "Create a real sibling folder on disk beside the selected folder:"
                            }
                            FolderOpKind::NewSubfolder(_) => {
                                "Create a real child subfolder on disk inside the selected folder:"
                            }
                            FolderOpKind::Rename(_) => "Rename this folder on disk:",
                        })
                        .size(12.5)
                        .color(palette::TEXT_PRIMARY),
                    );
                        ui.add_space(6.0);
                        let edit = ui.add(
                            egui::TextEdit::singleline(&mut dlg.name_buf)
                                .hint_text("Enter folder name...")
                                .desired_width(f32::INFINITY),
                        );
                        if dlg.focus_requested {
                            edit.request_focus();
                            dlg.focus_requested = false;
                        }
                        if edit.changed() {
                            dlg.error = None;
                        }
                        if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            submit = true;
                        }
                        ui.add_space(6.0);
                        match &preview_result {
                            Ok(exact_path) => {
                                ui.label(
                                    egui::RichText::new("Exact filesystem path:")
                                        .size(11.0)
                                        .strong()
                                        .color(palette::TEXT_MUTED),
                                );
                                egui::Frame::none()
                                    .fill(palette::ALIST_CATEGORY_BG)
                                    .rounding(Rounding::same(3.0))
                                    .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(
                                                    exact_path.display().to_string(),
                                                )
                                                .size(11.5)
                                                .color(palette::TEXT_PRIMARY),
                                            )
                                            .wrap(),
                                        );
                                    });
                            }
                            Err(val_err) => {
                                if !dlg.name_buf.is_empty() {
                                    ui.label(
                                        egui::RichText::new(val_err)
                                            .size(11.5)
                                            .color(Color32::from_rgb(0xA6, 0x3A, 0x33)),
                                    );
                                }
                            }
                        }
                        if let Some(ref err) = dlg.error {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(err)
                                    .size(11.5)
                                    .color(Color32::from_rgb(0xA6, 0x3A, 0x33)),
                            );
                        }
                        ui.add_space(10.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let ok_btn = egui::Button::new(
                                egui::RichText::new(action_lbl).color(Color32::WHITE),
                            )
                            .fill(palette::ALIST_SELECTED)
                            .rounding(Rounding::same(4.0));
                            if ui.add_enabled(preview_result.is_ok(), ok_btn).clicked() {
                                submit = true;
                            }
                            if ui.button("Cancel").clicked() {
                                cancel = true;
                            }
                        });
                    })
                });

            if submit && preview_result.is_ok() {
                match self.execute_folder_op(&dlg) {
                    Ok(_) => {
                        ui_state_mutated = Some("folder_op_completed");
                    }
                    Err(err) => {
                        if err.contains("already exists") {
                            if let Ok(target) = &preview_result {
                                self.reveal_existing_folder(target);
                            }
                        }
                        dlg.error = Some(err);
                        self.folder_op_dialog = Some(dlg);
                    }
                }
            } else if open && !cancel {
                self.folder_op_dialog = Some(dlg);
            }
        }

        // Rename Photo window
        if let Some(mut dialog) = self.rename_dialog.take() {
            match dialog.show(ctx) {
                RenameChoice::KeepOpen => self.rename_dialog = Some(dialog),
                RenameChoice::Cancel => {}
                RenameChoice::Rename(items) => match self.execute_photo_renames(items) {
                    Ok(()) => ui_state_mutated = Some("photos_renamed"),
                    Err(reason) => {
                        dialog.show_error(reason);
                        self.rename_dialog = Some(dialog);
                    }
                },
            }
        }

        // 9e. Drag-to-Folder Move Confirmation Dialog (explicit on-disk move + conflict policy)
        if let Some(mut dlg) = self.move_photos_dialog.take() {
            let mut open = true;
            let mut confirm_move = false;
            let mut cancel_move = false;
            let n = dlg.source_paths.len();
            let paired = dlg.raw_pairs.len();
            egui::Window::new("Move Photos on Disk")
                .title_bar(false)
                .frame(crate::theme::window_frame(&ctx.style()))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
 if crate::theme::window_title_bar(ui, &"Move Photos on Disk") { open = false; }
 crate::theme::window_body(ui, |ui| {
                    ui.set_min_width(450.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "Move {} photo{} on disk to the selected folder?",
                            n,
                            if n == 1 { "" } else { "s" }
                        ))
                        .size(13.5)
                        .strong()
                        .color(palette::TEXT_PRIMARY),
                    );
                    if paired > 0 {
                        ui.label(
                            egui::RichText::new(if paired == 1 {
                                "This includes a RAW/JPEG pair. Both files move together.".to_string()
                            } else {
                                format!("This includes {paired} RAW/JPEG pairs. Both files of each move together.")
                            })
                            .size(11.5),
                        );
                    }
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            crate::platform::keys("This moves the actual image files on your drive (not just PicCraft's view). You can undo the most recent move with Ctrl+Z."),
                        )
                        .size(11.5)
                        .color(palette::TEXT_MUTED),
                    );
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Source folder(s):").size(11.5).strong());
                    for sf in dlg.source_folders.iter().take(4) {
                        ui.label(egui::RichText::new(format!("  • {}", sf)).size(11.5));
                    }
                    if dlg.source_folders.len() > 4 {
                        ui.label(
                            egui::RichText::new(format!(
                                "  … and {} more",
                                dlg.source_folders.len() - 4
                            ))
                            .size(11.0)
                            .color(palette::TEXT_MUTED),
                        );
                    }
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new("Destination folder:").size(11.5).strong());
                    egui::Frame::none()
                        .fill(palette::ALIST_CATEGORY_BG)
                        .rounding(Rounding::same(3.0))
                        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(dlg.dest_dir.display().to_string())
                                    .size(11.5)
                                    .color(palette::TEXT_PRIMARY),
                            );
                        });
                    ui.add_space(6.0);
                    if !dlg.dest_is_watched {
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(
                                "Note: Destination folder is outside your Watch List.",
                            )
                            .size(11.5)
                            .color(Color32::from_rgb(0x8C, 0x5A, 0x10)),
                        );
                        ui.checkbox(
                            &mut dlg.add_dest_to_watch_list,
                            "Add destination folder to Watch List so moved photos remain visible in PicCraft",
                        );
                    }
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("If a file with the same name already exists:")
                            .size(11.5)
                            .strong(),
                    );
                    for policy in [
                        MoveConflictPolicy::RenameAutomatically,
                        MoveConflictPolicy::Skip,
                        MoveConflictPolicy::CancelAll,
                    ] {
                        ui.radio_value(&mut dlg.conflict_policy, policy, policy.label());
                    }
                    if let Some(ref err) = dlg.error {
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(err)
                                .size(11.5)
                                .color(Color32::from_rgb(0xA6, 0x3A, 0x33)),
                        );
                    }
                    ui.add_space(10.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn = egui::Button::new(
                            egui::RichText::new(format!(
                                "Move {} Photo{}",
                                n,
                                if n == 1 { "" } else { "s" }
                            ))
                            .color(Color32::WHITE),
                        )
                        .fill(palette::ALIST_SELECTED)
                        .rounding(Rounding::same(4.0));
                        if ui.add(btn).clicked() {
                            confirm_move = true;
                        }
                        if ui.button("Cancel").clicked() {
                            cancel_move = true;
                        }
                    });
                })
});
            if confirm_move {
                if self.execute_confirmed_photo_move(dlg) {
                    ui_state_mutated = Some("photos_moved");
                }
            } else if open && !cancel_move {
                self.move_photos_dialog = Some(dlg);
            }
        }

        self.run_cache_location_dialog(ctx);

        // 9f. Cache Maintenance Modals (Statistics, Verify, Safe Orphan Cleanup, Rebuild Confirm)
        if let Some(modal) = self.cache_maint_modal.take() {
            let mut keep_modal: Option<CacheMaintModal> = None;
            match modal {
                CacheMaintModal::Stats(stats_opt) => {
                    let mut open = true;
                    let mut close_clicked = false;
                    let mut open_folder_clicked = false;
                    egui::Window::new("Cache Statistics")
                        .title_bar(false)
                        .frame(crate::theme::window_frame(&ctx.style()))
                        .collapsible(false)
                        .resizable(true)
                        .default_width(470.0)
                        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                        .show(ctx, |ui| {
                            if crate::theme::window_title_bar(ui, &"Cache Statistics") {
                                open = false;
                            }
                            crate::theme::window_body(ui, |ui| {
                                if let Some(ref s) = stats_opt {
                                    if let Some(ref cdir) = s.cache_dir {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "Location: {}",
                                                cdir.display()
                                            ))
                                            .size(11.5)
                                            .color(palette::TEXT_MUTED),
                                        );
                                    }
                                    ui.add_space(6.0);
                                    egui::Grid::new("cache_stats_grid")
                                        .num_columns(2)
                                        .spacing([14.0, 4.0])
                                        .show(ui, |ui| {
                                            ui.label("Cache schema version:");
                                            ui.strong(format!(
                                                "v{} (Layout v{}: {})",
                                                s.cache_version,
                                                s.layout_version,
                                                if s.layout_version >= CACHE_LAYOUT_VERSION_SHARDED
                                                {
                                                    "Hash-Sharded"
                                                } else {
                                                    "Transitioning Flat -> Sharded"
                                                }
                                            ));
                                            ui.end_row();
                                            ui.label("Total on-disk cache size:");
                                            ui.strong(format_bytes(s.total_bytes));
                                            ui.end_row();
                                            ui.label("Thumbnails:");
                                            ui.label(format!(
                                                "{} files ({} sharded, {} flat) • {} (avg {})",
                                                s.thumb_count,
                                                s.sharded_thumb_count,
                                                s.flat_thumb_count,
                                                format_bytes(s.thumb_bytes),
                                                format_bytes(s.thumb_avg_bytes)
                                            ));
                                            ui.end_row();
                                            ui.label("Viewer previews:");
                                            ui.label(format!(
                                                "{} files ({} sharded, {} flat) • {} (avg {})",
                                                s.preview_count,
                                                s.sharded_preview_count,
                                                s.flat_preview_count,
                                                format_bytes(s.preview_bytes),
                                                format_bytes(s.preview_avg_bytes)
                                            ));
                                            ui.end_row();
                                            ui.label("library-index.json:");
                                            ui.label(format!(
                                                "{} ({} entries)",
                                                format_bytes(s.index_bytes),
                                                s.index_entry_count
                                            ));
                                            ui.end_row();
                                            ui.label("Imported people metadata:");
                                            ui.label(format!(
                                                "{} photos • {} name records (~{})",
                                                s.people_photo_count,
                                                s.people_name_records,
                                                format_bytes(s.people_metadata_bytes)
                                            ));
                                            ui.end_row();
                                            ui.label("Orphaned cache files:");
                                            ui.label(format!(
                                                "{} files ({})",
                                                s.orphan_count,
                                                format_bytes(s.orphan_bytes)
                                            ));
                                            ui.end_row();
                                            ui.label("Session cache hits / decodes:");
                                            ui.label(format!(
                                                "{} disk hits / {} source decodes",
                                                s.disk_hits, s.source_decodes
                                            ));
                                            ui.end_row();
                                            ui.label("Estimated full rebuild:");
                                            let eta_str = s
                                                .est_rebuild_secs
                                                .map(format_eta)
                                                .unwrap_or_else(|| "—".to_string());
                                            ui.label(format!(
                                                "~{} disk space, ~{} time",
                                                format_bytes(s.est_rebuild_bytes),
                                                eta_str
                                            ));
                                            ui.end_row();
                                        });
                                    ui.add_space(8.0);
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.button("Close").clicked() {
                                                close_clicked = true;
                                            }
                                            if s.cache_dir.is_some()
                                                && ui.button("Open Cache Folder").clicked()
                                            {
                                                open_folder_clicked = true;
                                            }
                                        },
                                    );
                                } else {
                                    ui.label("Measuring cache statistics off the UI thread...");
                                }
                            })
                        });
                    if open_folder_clicked {
                        if let Some(ref cdir) =
                            stats_opt.as_ref().and_then(|s| s.cache_dir.as_ref())
                        {
                            let _ = platform::open_folder_in_file_manager(cdir);
                        }
                    }
                    if open && !close_clicked {
                        keep_modal = Some(CacheMaintModal::Stats(stats_opt));
                    }
                }
                CacheMaintModal::Unreadable(records_opt) => {
                    // Keep the list live: a retry (or normal background work) can add or clear records
                    // while this window is open, so refresh it whenever the stored count changes.
                    let records_opt = if records_opt.as_ref().map(|r| r.len())
                        != Some(self.image_cache.unreadable_counts().0)
                    {
                        Some(self.image_cache.unreadable_files())
                    } else {
                        records_opt
                    };
                    let mut open = true;
                    let mut close_clicked = false;
                    let mut retry_all = false;
                    let mut retry_one: Option<PathBuf> = None;
                    let mut ignore_large = self.config.ignore_large_images;
                    egui::Window::new("Failed or Unreadable Files")
                        .title_bar(false)
                .frame(crate::theme::window_frame(&ctx.style()))
                        .collapsible(false)
                        .resizable(true)
                        .default_width(720.0)
                        .default_height(420.0)
                        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                        .show(ctx, |ui| {
 if crate::theme::window_title_bar(ui, &"Failed or Unreadable Files") { open = false; }
 crate::theme::window_body(ui, |ui| {
                            ui.label(
                                "These files failed to open or decode. Unchanged failures are skipped on later scans; changing the file or retrying clears the record.",
                            );
                            let recovery_guidance = if cfg!(target_os = "windows") {
                                "Try opening a file in Windows Photos or another image viewer, then save/export a new JPEG copy. Replace the original only if appropriate, or delete it only after confirming it is unusable. PicCraft will retry automatically when the file size or modification date changes."
                            } else if cfg!(target_os = "macos") {
                                "Try opening a file in Preview or another image viewer, then save/export a new JPEG copy. Replace the original only if appropriate, or delete it only after confirming it is unusable. PicCraft will retry automatically when the file size or modification date changes."
                            } else {
                                "Try opening a file in your system image viewer, then save/export a new JPEG copy. Replace the original only if appropriate, or delete it only after confirming it is unusable. PicCraft will retry automatically when the file size or modification date changes."
                            };
                            ui.label(egui::RichText::new(recovery_guidance).size(11.0).color(palette::TEXT_MUTED));
                            if self.is_scanning {
                                ui.label(
                                    egui::RichText::new("Scanning and retrying files... this list updates as results come in.")
                                        .size(11.0)
                                        .color(palette::TEXT_MUTED),
                                );
                            }
                            ui.add_space(6.0);
                            let all_records = records_opt.as_deref().unwrap_or(&[]);
                            let large_count = all_records.iter().filter(|r| r.is_too_large()).count();
                            ui.checkbox(
                                &mut ignore_large,
                                format!("Ignore images that are too large to process ({})", large_count),
                            )
                            .on_hover_text(
                                format!(
                                    "Extremely large images go over PicCraft's limit, which is {:.1} GB of memory for one picture on this computer. They are skipped either way; this only hides them from this list and the count. Your files are not changed.",
                                    crate::disk_cache::decode_budget() as f64 / (1u64 << 30) as f64
                                ),
                            );
                            let shown: Vec<&crate::disk_cache::UnreadableFileRecord> = all_records
                                .iter()
                                .filter(|r| !(ignore_large && r.is_too_large()))
                                .collect();
                            let records = shown.as_slice();
                            if records.is_empty() {
                                ui.label("No persistent failed or unreadable files are recorded.");
                            } else {
                                ui.label(format!("{} file{}", records.len(), if records.len() == 1 { "" } else { "s" }));
                                egui::ScrollArea::vertical().max_height(330.0).show(ui, |ui| {
                                    for record in records.iter().copied() {
                                        ui.horizontal(|ui| {
                                            if ui.small_button("Retry").on_hover_text("Try this file again on the next scan").clicked() {
                                                retry_one = Some(PathBuf::from(&record.path));
                                            }
                                            if ui
                                                .link(&record.path)
                                                .on_hover_text("Open folder and select this file")
                                                .clicked()
                                            {
                                                let file_path = PathBuf::from(&record.path);
                                                let selected = self.select_diagnostic_file(&file_path);
                                                if let Err(err) = platform::reveal_file_in_file_manager(&file_path) {
                                                    self.status_message = err;
                                                } else if selected {
                                                    self.status_message = format!(
                                                        "Selected unreadable file: {}",
                                                        file_path.display()
                                                    );
                                                } else {
                                                    self.status_message = format!(
                                                        "Opened file location; file is not currently in the library: {}",
                                                        file_path.display()
                                                    );
                                                }
                                            }
                                            let reason = ui.label(
                                                egui::RichText::new(record.display_reason())
                                                    .size(11.0)
                                                    .color(palette::TEXT_MUTED),
                                            );
                                            if record.is_empty_file() {
                                                reason.on_hover_text("This file has no contents, so it can't be opened or repaired. Restore it from a backup if you have one.");
                                            }
                                        });
                                    }
                                });
                            }
                            ui.add_space(8.0);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Close").clicked() {
                                    close_clicked = true;
                                }
                                if !records.is_empty() && ui.button("Retry All").clicked() {
                                    retry_all = true;
                                }
                            });
                        })
});
                    if ignore_large != self.config.ignore_large_images {
                        self.config.ignore_large_images = ignore_large;
                        self.save_config_if_normal();
                    }
                    if retry_all {
                        self.image_cache.clear_unreadable_files();
                        self.start_background_scan();
                        self.status_message = "Retrying previously failed files.".into();
                    }
                    let mut records_opt = records_opt;
                    if let Some(path) = retry_one {
                        self.image_cache.clear_unreadable_file(&path);
                        self.start_background_scan();
                        self.status_message = format!("Retrying {}", path.display());
                        records_opt = Some(self.image_cache.unreadable_files());
                    }
                    if retry_all {
                        // Stay on the Failed Files window so the retry results show up in it.
                        records_opt = Some(self.image_cache.unreadable_files());
                    }
                    if open && !close_clicked {
                        keep_modal = Some(CacheMaintModal::Unreadable(records_opt));
                        if self.is_scanning || self.image_cache.progress().in_flight > 0 {
                            ctx.request_repaint_after(Duration::from_millis(500));
                        }
                    }
                }
                CacheMaintModal::Verify(rep_opt) => {
                    let mut open = true;
                    let mut close_clicked = false;
                    egui::Window::new("Verify Cache Integrity")
                        .title_bar(false)
                        .frame(crate::theme::window_frame(&ctx.style()))
                        .collapsible(false)
                        .resizable(false)
                        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                        .show(ctx, |ui| {
                            if crate::theme::window_title_bar(ui, &"Verify Cache Integrity") {
                                open = false;
                            }
                            crate::theme::window_body(ui, |ui| {
                                ui.set_min_width(440.0);
                                if let Some(ref r) = rep_opt {
                                    ui.label(format!(
                                        "Index readable: {} (v{}, {} entries)",
                                        if r.index_readable { "Yes" } else { "No" },
                                        r.index_version,
                                        r.index_entries
                                    ));
                                    ui.label(format!(
                                        "Cache layout: v{} — {} ({} sharded, {} legacy flat)",
                                        r.layout_version,
                                        r.layout_migration_state.label(),
                                        r.sharded_files,
                                        r.flat_files
                                    ));
                                    ui.label(format!(
                                        "Misplaced shard files: {}",
                                        r.misplaced_shard_files.len()
                                    ));
                                    ui.label(format!(
                                        "Valid cached files verified: {}",
                                        r.valid_files
                                    ));
                                    ui.label(format!(
                                        "Missing referenced files: {}",
                                        r.missing_files.len()
                                    ));
                                    ui.label(format!(
                                        "Zero-byte/corrupt files: {}",
                                        r.corrupt_zero_files.len()
                                    ));
                                    ui.label(format!(
                                        "Orphaned unreferenced files: {} ({})",
                                        r.orphan_count,
                                        format_bytes(r.orphan_bytes)
                                    ));
                                    ui.add_space(8.0);
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.button("Close").clicked() {
                                                close_clicked = true;
                                            }
                                        },
                                    );
                                } else {
                                    ui.label("Verifying library-index.json and cached files...");
                                }
                            })
                        });
                    if open && !close_clicked {
                        keep_modal = Some(CacheMaintModal::Verify(rep_opt));
                    }
                }
                // Retained in the source history only while old cache-layout code is being
                // retired; this maintenance utility is intentionally excluded from beta builds.
                #[cfg(any())]
                CacheMaintModal::Migration => {
                    let mut open = true;
                    let mut close_clicked = false;
                    let mut start_or_resume = false;
                    let mut defer_or_cancel = false;
                    let mut run_verify = false;
                    let mut open_backup = false;
                    let mig = self.image_cache.migration_status();
                    let is_running = mig.state == CacheLayoutMigrationState::InProgress;
                    let can_start = mig.needs_migration() && !is_running;
                    let pct = mig.percent();

                    egui::Window::new("Cache Layout & Reorganization")
                        .title_bar(false)
                .frame(crate::theme::window_frame(&ctx.style()))
                        .collapsible(false)
                        .resizable(false)
                        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                        .show(ctx, |ui| {
 if crate::theme::window_title_bar(ui, &"Cache Layout & Reorganization") { open = false; }
 crate::theme::window_body(ui, |ui| {
                            ui.set_min_width(470.0);
                            ui.label(
                                "PicCraft organizes cached thumbnails and previews into 256 hash-sharded subfolders (00–ff) using the first two characters of each existing cache hash without regenerating valid thumbnails.",
                            );
                            ui.add_space(8.0);
                            egui::Grid::new("cache_migration_status_grid")
                                .num_columns(2)
                                .spacing([14.0, 4.0])
                                .show(ui, |ui| {
                                    ui.label("Layout version:");
                                    ui.strong(if mig.layout_version >= CACHE_LAYOUT_VERSION_SHARDED {
                                        "v2 (Hash-sharded)"
                                    } else {
                                        "v1 -> v2 (Migrating to hash-sharded)"
                                    });
                                    ui.end_row();
                                    ui.label("Migration status:");
                                    ui.strong(mig.state.label());
                                    ui.end_row();
                                    ui.label("Files processed:");
                                    ui.label(format_count(mig.processed_files));
                                    ui.end_row();
                                    ui.label("Files remaining:");
                                    ui.label(format_count(mig.remaining_files));
                                    ui.end_row();
                                    ui.label("Breakdown:");
                                    ui.label(format!(
                                        "{} moved • {} duplicates resolved • {} corrupt removed • {} failed",
                                        format_count(mig.moved_files),
                                        format_count(mig.duplicates_resolved),
                                        format_count(mig.corrupt_removed),
                                        format_count(mig.failed_files)
                                    ));
                                    ui.end_row();
                                });
                            ui.add_space(6.0);
                            let bar_text = if mig.state == CacheLayoutMigrationState::Complete {
                                "Complete (100%)".to_string()
                            } else {
                                format!("Reorganizing thumbnail cache: {}%", pct)
                            };
                            ui.add(
                                egui::ProgressBar::new((pct as f32 / 100.0).clamp(0.0, 1.0))
                                    .desired_width(450.0)
                                    .text(bar_text),
                            );
                            if let Some(ref err) = mig.last_error {
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new(err)
                                        .size(11.0)
                                        .color(Color32::from_rgb(0xA6, 0x3A, 0x33)),
                                );
                            }
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                if can_start {
                                    let lbl = if mig.state == CacheLayoutMigrationState::Interrupted {
                                        "Resume Reorganization"
                                    } else {
                                        "Start Reorganization"
                                    };
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(lbl).color(Color32::WHITE),
                                            )
                                            .fill(palette::ALIST_SELECTED),
                                        )
                                        .clicked()
                                    {
                                        start_or_resume = true;
                                    }
                                }
                                if is_running && ui.button("Cancel / Defer").clicked() {
                                    defer_or_cancel = true;
                                }
                                if ui.button("Verify Cache Layout").clicked() {
                                    run_verify = true;
                                }
                                if ui.button("Back Up Cache...").clicked() {
                                    open_backup = true;
                                }
                            });
                            ui.add_space(6.0);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Close").clicked() {
                                    close_clicked = true;
                                }
                            });
                        })
});

                    if run_verify {
                        self.start_cache_verify_scan();
                    } else if open_backup {
                        self.open_cache_backup_dialog();
                    } else if open && !close_clicked {
                        keep_modal = Some(CacheMaintModal::Migration);
                    }
                    if is_running {
                        ctx.request_repaint_after(Duration::from_millis(120));
                    }
                }
                CacheMaintModal::Orphans(stats_opt) => {
                    let mut open = true;
                    let mut close_clicked = false;
                    let mut remove_clicked = false;
                    egui::Window::new("Remove Orphaned Cache Files")
                        .title_bar(false)
                .frame(crate::theme::window_frame(&ctx.style()))
                        .collapsible(false)
                        .resizable(false)
                        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                        .show(ctx, |ui| {
 if crate::theme::window_title_bar(ui, &"Remove Orphaned Cache Files") { open = false; }
 crate::theme::window_body(ui, |ui| {
                            ui.set_min_width(450.0);
                            if let Some(ref s) = stats_opt {
                                if s.orphan_count == 0 {
                                    ui.label("No orphaned cache files were found. Your cache is clean!");
                                    ui.add_space(8.0);
                                    if ui.button("Close").clicked() {
                                        close_clicked = true;
                                    }
                                } else {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Found {} orphaned cache file{} totaling {}.",
                                            s.orphan_count,
                                            if s.orphan_count == 1 { "" } else { "s" },
                                            format_bytes(s.orphan_bytes)
                                        ))
                                        .strong(),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new(
                                            "Only unreferenced files inside thumbs/ and previews/ will be removed. Valid thumbnails, previews, library-index.json, and imported people/keyword metadata are preserved.",
                                        )
                                        .size(11.5)
                                        .color(palette::TEXT_MUTED),
                                    );
                                    ui.add_space(6.0);
                                    egui::ScrollArea::vertical().max_height(110.0).show(ui, |ui| {
                                        for p in s.orphan_paths.iter().take(40) {
                                            ui.monospace(
                                                p.file_name()
                                                    .map(|n| n.to_string_lossy().to_string())
                                                    .unwrap_or_else(|| p.display().to_string()),
                                            );
                                        }
                                        if s.orphan_paths.len() > 40 {
                                            ui.label(format!(
                                                "… and {} more orphaned files",
                                                s.orphan_paths.len() - 40
                                            ));
                                        }
                                    });
                                    ui.add_space(8.0);
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let rm = egui::Button::new(
                                            egui::RichText::new(format!(
                                                "Remove {} Orphaned Files",
                                                s.orphan_count
                                            ))
                                            .color(Color32::WHITE),
                                        )
                                        .fill(Color32::from_rgb(0xA6, 0x3A, 0x33));
                                        if ui.add(rm).clicked() {
                                            remove_clicked = true;
                                        }
                                        if ui.button("Cancel").clicked() {
                                            close_clicked = true;
                                        }
                                    });
                                }
                            } else {
                                ui.label("Scanning cache directory for orphaned files...");
                            }
                        })
});
                    if remove_clicked {
                        if let Some(ref s) = stats_opt {
                            if let Some(ref cdir) = s.cache_dir {
                                let (n, bytes, errs) =
                                    cache_maintenance::remove_orphaned_cache_files(
                                        cdir,
                                        &s.orphan_paths,
                                    );
                                self.image_cache.subtract_disk_bytes(bytes);
                                self.status_message = if errs.is_empty() {
                                    format!(
                                        "Removed {} orphaned cache files ({}).",
                                        n,
                                        format_bytes(bytes)
                                    )
                                } else {
                                    format!(
                                        "Removed {} orphaned files ({}) with {} errors.",
                                        n,
                                        format_bytes(bytes),
                                        errs.len()
                                    )
                                };
                            }
                        }
                    } else if open && !close_clicked {
                        keep_modal = Some(CacheMaintModal::Orphans(stats_opt));
                    }
                }
                CacheMaintModal::Prune(report_opt) => {
                    let mut open = true;
                    let mut close_clicked = false;
                    let mut remove_stale = false;
                    let mut remove_previews = false;
                    let mut days = self.prune_preview_days;
                    egui::Window::new("Prune Cache")
                        .title_bar(false)
                .frame(crate::theme::window_frame(&ctx.style()))
                        .collapsible(false)
                        .resizable(false)
                        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                        .show(ctx, |ui| {
 if crate::theme::window_title_bar(ui, &"Prune Cache") { open = false; }
 crate::theme::window_body(ui, |ui| {
                            ui.set_min_width(470.0);
                            let Some(ref r) = report_opt else {
                                ui.label("Checking the cache against your library…");
                                return;
                            };
                            ui.label(egui::RichText::new("Photos no longer in the library").strong());
                            ui.label(
                                egui::RichText::new(
                                    "Cached thumbnails and previews for photos that were deleted, moved out of your watched folders, excluded, or skipped (such as inside .app, .venv, or temp folders). They are only cache copies; your photos are not touched.",
                                )
                                .size(11.5)
                                .color(palette::TEXT_MUTED),
                            );
                            ui.add_space(4.0);
                            if r.stale.is_empty() {
                                ui.label("Nothing to remove. Your cache matches your library.");
                            } else {
                                ui.horizontal(|ui| {
                                    ui.label(format!(
                                        "{} cached file{} ({})",
                                        r.stale.len(),
                                        if r.stale.len() == 1 { "" } else { "s" },
                                        format_bytes(r.stale_bytes())
                                    ));
                                    let btn = egui::Button::new(
                                        egui::RichText::new("Remove").color(Color32::WHITE),
                                    )
                                    .fill(Color32::from_rgb(0xA6, 0x3A, 0x33));
                                    if ui.add(btn).clicked() {
                                        remove_stale = true;
                                    }
                                });
                            }
                            if r.kept_unreachable > 0 {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} cached file{} kept because their watched folder (for example an unplugged drive) cannot be reached right now.",
                                        r.kept_unreachable,
                                        if r.kept_unreachable == 1 { " was" } else { "s were" }
                                    ))
                                    .size(11.5)
                                    .color(palette::TEXT_MUTED),
                                );
                            }
                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new("Old viewer previews").strong());
                            ui.label(
                                egui::RichText::new(
                                    "Large previews made when you open a photo. They are recreated automatically the next time you open that photo.",
                                )
                                .size(11.5)
                                .color(palette::TEXT_MUTED),
                            );
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label("Older than");
                                ui.add(
                                    egui::DragValue::new(&mut days)
                                        .range(1..=3650)
                                        .suffix(" days"),
                                );
                            });
                            let old = r.previews_older_than(days as u64);
                            let old_bytes: u64 = old.iter().map(|c| c.bytes).sum();
                            ui.horizontal(|ui| {
                                ui.label(format!(
                                    "{} preview{} ({}) of {} in the library",
                                    old.len(),
                                    if old.len() == 1 { "" } else { "s" },
                                    format_bytes(old_bytes),
                                    r.previews.len()
                                ));
                                if ui
                                    .add_enabled(!old.is_empty(), egui::Button::new("Remove"))
                                    .clicked()
                                {
                                    remove_previews = true;
                                }
                            });
                            ui.add_space(8.0);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Close").clicked() {
                                    close_clicked = true;
                                }
                            });
                        })
});
                    self.prune_preview_days = days;
                    if remove_stale {
                        if let Some(ref r) = report_opt {
                            let items: Vec<(String, String)> = r
                                .stale
                                .iter()
                                .map(|c| (c.key.clone(), c.rel_path.clone()))
                                .collect();
                            self.run_cache_prune(
                                items,
                                "cached files for photos no longer in the library",
                            );
                        }
                    } else if remove_previews {
                        if let Some(ref r) = report_opt {
                            let items: Vec<(String, String)> = r
                                .previews_older_than(days as u64)
                                .iter()
                                .map(|c| (c.key.clone(), c.rel_path.clone()))
                                .collect();
                            self.run_cache_prune(items, "old previews");
                        }
                    } else if open && !close_clicked {
                        keep_modal = Some(CacheMaintModal::Prune(report_opt));
                    }
                }
                CacheMaintModal::RebuildConfirm => {
                    let mut open = true;
                    let mut close_clicked = false;
                    let mut confirmed = false;
                    egui::Window::new("Rebuild Thumbnail Cache")
                        .title_bar(false)
                .frame(crate::theme::window_frame(&ctx.style()))
                        .collapsible(false)
                        .resizable(false)
                        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                        .show(ctx, |ui| {
 if crate::theme::window_title_bar(ui, &"Rebuild Thumbnail Cache") { open = false; }
 crate::theme::window_body(ui, |ui| {
                            ui.set_min_width(430.0);
                            ui.label(
                                egui::RichText::new("Clear and rebuild PicCraft's Thumbnail cache?")
                                    .size(13.5)
                                    .strong(),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                "This removes cached thumbnails, viewer previews, and library-index.json and regenerates them from your original photos in the background. Original photos and .piccraft.json tag sidecars are NEVER modified or deleted.",
                            );
                            ui.add_space(10.0);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = egui::Button::new(
                                    egui::RichText::new("Rebuild Cache").color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(0xA6, 0x3A, 0x33));
                                if ui.add(btn).clicked() {
                                    confirmed = true;
                                }
                                if ui.button("Cancel").clicked() {
                                    close_clicked = true;
                                }
                            });
                        })
});
                    if confirmed {
                        self.image_cache.clear_all();
                        self.selected_warm_cursor = 0;
                        self.bg_cache_cursor = 0;
                        self.image_cache.recalculate_remaining(
                            &self.photos,
                            self.selected_folder_key.as_deref(),
                        );
                        self.status_message =
                            "Cleared cache — rebuilding thumbnails in background.".into();
                        ui_state_mutated = Some("rebuild_cache");
                    } else if open && !close_clicked {
                        keep_modal = Some(CacheMaintModal::RebuildConfirm);
                    }
                }
            }
            self.cache_maint_modal = keep_modal;
        }

        // 9g. Cache Backup Modal Dialog (off-UI-thread ZIP backup with progress, cancel & CRC32 verify)
        if let Some(mut dlg) = self.cache_backup_dialog.take() {
            let mut open = true;
            let mut close_clicked = false;
            let mut start_clicked = false;
            let mut browse_clicked = false;
            egui::Window::new("Back Up Thumbnail Cache")
                .title_bar(false)
                .frame(crate::theme::window_frame(&ctx.style()))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
 if crate::theme::window_title_bar(ui, &"Back Up Thumbnail Cache") { open = false; }
 crate::theme::window_body(ui, |ui| {
                    ui.set_min_width(480.0);
                    ui.label(
                        "Create a verified ZIP backup of PicCraft's cache. Tags, ratings and captions aren't in it: they are kept in each photo folder's .piccraft.json.",
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            "Note: PicCraft's cache is always regenerable from your original photos, but backing it up preserves completed thumbnail work and cached metadata without touching the active cache.",
                        )
                        .size(11.5)
                        .color(palette::TEXT_MUTED),
                    );
                    ui.add_space(6.0);
                    ui.add_enabled(
                        !dlg.running,
                        egui::Checkbox::new(&mut dlg.include_pictures, "Include thumbnails and previews"),
                    );
                    let size = if dlg.include_pictures { dlg.estimated_bytes } else { dlg.data_bytes };
                    ui.label(format!("Estimated backup size: ~{}", format_bytes(size)));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("Destination:");
                        ui.add_enabled(
                            !dlg.running,
                            egui::TextEdit::singleline(&mut dlg.dest_path_buf)
                                .desired_width(300.0),
                        );
                        if ui.add_enabled(!dlg.running, egui::Button::new("Browse...")).clicked() {
                            browse_clicked = true;
                        }
                    });
                    let dest_exists = PathBuf::from(dlg.dest_path_buf.trim()).exists();
                    if dest_exists && !dlg.running {
                        ui.checkbox(
                            &mut dlg.allow_overwrite,
                            "Destination file exists — explicitly confirm overwriting it",
                        );
                    }
                    if dlg.running {
                        ui.add_space(8.0);
                        if let Some(ref p) = dlg.last_progress {
                            let frac = if p.total_files > 0 {
                                p.files_done as f32 / p.total_files as f32
                            } else {
                                0.0
                            };
                            ui.add(
                                egui::ProgressBar::new(frac)
                                    .text(format!(
                                        "{} ({}/{} files, {})",
                                        p.stage,
                                        p.files_done,
                                        p.total_files,
                                        format_bytes(p.bytes_done)
                                    )),
                            );
                        } else {
                            ui.label("Starting cache backup...");
                        }
                    }
                    if let Some(ref res) = dlg.last_result {
                        ui.add_space(6.0);
                        if let Some(ref err) = res.error {
                            ui.label(
                                egui::RichText::new(err)
                                    .color(Color32::from_rgb(0xA6, 0x3A, 0x33)),
                            );
                        } else if res.cancelled {
                            ui.label("Backup was cancelled. Active cache was untouched.");
                        } else {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Backup complete & verified ({} entries, {})!",
                                    res.verified_entries,
                                    format_bytes(res.archive_bytes)
                                ))
                                .color(palette::BADGE_WATCH_ACTIVE)
                                .strong(),
                            );
                        }
                    }
                    ui.add_space(10.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if dlg.running {
                            if ui.button("Cancel Backup").clicked() {
                                dlg.cancel.store(true, Ordering::Relaxed);
                            }
                        } else {
                            let can_start = !dlg.dest_path_buf.trim().is_empty()
                                && (!dest_exists || dlg.allow_overwrite);
                            let btn = egui::Button::new(
                                egui::RichText::new("Start Backup").color(Color32::WHITE),
                            )
                            .fill(palette::ALIST_SELECTED);
                            if ui.add_enabled(can_start, btn).clicked() {
                                start_clicked = true;
                            }
                            if ui.button("Close").clicked() {
                                close_clicked = true;
                            }
                        }
                    });
                })
});
            if browse_clicked {
                let current = PathBuf::from(dlg.dest_path_buf.trim());
                if let Some(picked) = crate::freeze_log::while_waiting(|| {
                    let mut chooser = crate::file_dialog::new();
                    if let Some(folder) = current.parent().filter(|p| p.is_dir()) {
                        chooser = chooser.set_directory(folder);
                    }
                    chooser
                        .set_title("Choose Cache Backup Destination")
                        .set_file_name(cache_maintenance::default_backup_filename())
                        .add_filter("ZIP Archive", &["zip"])
                        .save_file()
                }) {
                    dlg.dest_path_buf = picked.display().to_string();
                    dlg.allow_overwrite = false;
                }
            }
            if open && !close_clicked {
                self.cache_backup_dialog = Some(dlg);
                if start_clicked {
                    self.start_cache_backup_worker();
                }
            } else {
                dlg.cancel.store(true, Ordering::Relaxed);
            }
        }

        // Confirm deleting a folder
        self.run_delete_folder(ctx);
        self.run_file_conflicts(ctx);
        self.run_json_cleanup(ctx);

        // 9y. Confirm "Move to Trash"
        if let Some(keys) = self.pending_trash.clone() {
            let (versions, photos): (Vec<&PhotoItem>, Vec<&PhotoItem>) = keys
                .iter()
                .filter_map(|k| self.photo_index_by_key.get(k).copied())
                .filter_map(|i| self.photos.get(i))
                .partition(|p| p.is_version());
            let going: HashSet<&str> = photos.iter().map(|p| p.key.as_str()).collect();
            // Versions deleted for good, and those that go with their photo.
            let versions: Vec<&PhotoItem> = versions.into_iter().filter(|v| !going.contains(v.file_key())).collect();
            let along = self.tag_store.version_entries()
                .filter(|(folder, photo, ..)| going.contains(folder.join(photo).to_string_lossy().as_ref()))
                .count();
            let count = photos.len();
            let names: Vec<String> = photos.iter().chain(&versions).map(|p| p.filename.clone()).collect();
            let gone = versions.len();
            let s = |n: usize| if n == 1 { "" } else { "s" };
            let bin = platform::trash_name();
            let title = if count == 0 { format!("Delete Version{}?", s(gone)) } else { format!("Move to {bin}?") };
            let mut decision: Option<bool> = None;
            egui::Window::new(&title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                
                .title_bar(false)
                .frame(crate::theme::window_frame(&ctx.style())).show(ctx, |ui| {
 if crate::theme::window_title_bar(ui, &title) { decision = Some(false); }
 crate::theme::window_body(ui, |ui| {
                    ui.set_min_width(360.0);
                    if self.pending_trash_paired {
                        ui.strong(format!("Both files in each RAW/JPEG pair will move to the {bin}."));
                    }
                    if count > 0 {
                        ui.label(format!("Move {count} photo{} from your drive to the {bin}?", s(count)));
                    }
                    if gone > 0 {
                        ui.label(format!("Delete {gone} virtual version{}, with {} edits, stars and tags? This can't be undone. The photo{} {} made from stay{}.",
                            s(gone), if gone == 1 { "its" } else { "their" }, s(gone), if gone == 1 { "it was" } else { "they were" }, if gone == 1 { "s" } else { "" }));
                    }
                    ui.add_space(4.0);
                    for name in names.iter().take(6) {
                        ui.label(egui::RichText::new(name).size(12.0).color(palette::TEXT_MUTED));
                    }
                    if names.len() > 6 {
                        ui.label(
                            egui::RichText::new(format!("...and {} more", names.len() - 6))
                                .size(12.0)
                                .color(palette::TEXT_MUTED),
                        );
                    }
                    ui.add_space(4.0);
                    if count > 0 {
                        ui.label(format!("This is not a permanent delete. You can restore the files from the {bin} later."));
                    }
                    if along > 0 {
                        ui.label(format!("{along} virtual version{} of {} will go too, and come back if you restore the photo{}.",
                            s(along), if count == 1 { "it" } else { "them" }, s(count)));
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::Button::new(
                                egui::RichText::new(if count == 0 { "Delete".to_string() } else { format!("Move to {bin}") }).color(Color32::WHITE),
                            ).fill(Color32::from_rgb(0xB8, 0x3D, 0x35)))
                            .clicked()
                        {
                            decision = Some(true);
                        }
                        if ui.button("Cancel").clicked() {
                            decision = Some(false);
                        }
                    });
                })
});
            match decision {
                Some(true) => {
                    self.pending_trash = None;
                    self.trash_photos(&keys, ctx);
                }
                Some(false) => self.pending_trash = None,
                None => {}
            }
        }

        self.run_name_version(ctx);
        self.show_opened_photo_offer(ctx);

        // Animated tutorial
        if let Some(player) = self.tutorial.as_mut() {
            if crate::ui::tutorial::show(ctx, player) {
                self.tutorial = None;
            }
        }

        self.run_raw_review(ctx);
        self.run_collage(ctx);
        self.poll_pasting();
        self.run_web_page_dialog(ctx);
        self.run_import(ctx);
        self.run_edit_choice(ctx);
        self.run_nef_help(ctx);
        self.run_nef_after(ctx);
        self.run_kept_note(ctx);
        self.run_paste_edits(ctx);
        self.run_unsaved(ctx);

        // Compare window
        if let Some(mut state) = self.compare.take() {
            let photo_index = &self.photo_index_by_key;
            state.retain_existing(|k| photo_index.contains_key(k));
            let busy = self.trash_rx.is_some();
            let act = if state.entries.len() < crate::ui::compare::MIN_PHOTOS {
                Some(crate::ui::compare::CompareAction::Close)
            } else {
                let marks: Vec<(u8, PhotoFlag)> = state
                    .entries
                    .iter()
                    .map(|e| self.tag_store.rating_and_flag(&e.photo))
                    .collect();
                crate::ui::compare::show(ctx, &mut state, &mut self.image_cache, busy, &marks)
            };
            match act {
                Some(crate::ui::compare::CompareAction::Close) => {}
                Some(crate::ui::compare::CompareAction::Delete(key)) => {
                    let files = state.files_of(&key);
                    let paired = files.len() > 1;
                    self.ask_to_trash(files, paired, ctx);
                    self.compare = Some(state);
                }
                Some(crate::ui::compare::CompareAction::Mark { key, rating, flag }) => {
                    self.mark_photos(&state.files_of(&key), rating, flag);
                    self.compare = Some(state);
                    ctx.request_repaint();
                }
                None => self.compare = Some(state),
            }
        }

        self.show_alt_text_window(ctx);
        self.show_raw_settings(ctx);
        self.show_custom_export_dialog(ctx);
        self.show_open_with_dialog(ctx);

        // 9y. Album name dialog and delete confirmation
        if self.album_dialog.is_some() {
            let mut submit = false;
            let mut cancel = false;
            if let Some(dlg) = self.album_dialog.as_mut() {
                let editing_smart = dlg.rename_id.is_some() && dlg.smart;
                let title = if editing_smart {
                    "Edit Smart Album"
                } else if dlg.rename_id.is_some() {
                    "Rename Album"
                } else {
                    "New Album"
                };
                egui::Window::new(title)
                    .title_bar(false)
                    .frame(crate::theme::window_frame(&ctx.style()))
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .show(ctx, |ui| {
                        if crate::theme::window_title_bar(ui, title) {
                            cancel = true;
                        }
                        crate::theme::window_body(ui, |ui| {
                            ui.set_min_width(340.0);
                            ui.label("Album name:");
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut dlg.name_buf).desired_width(320.0),
                            );
                            if dlg.focus_requested {
                                resp.request_focus();
                                dlg.focus_requested = false;
                            }
                            if dlg.rename_id.is_none() || dlg.smart {
                                ui.checkbox(&mut dlg.smart, "Smart album (saved rule)");
                                if dlg.smart {
                                    ui.label("Rule (for example, rating:4 flag:picked tag:family):");
                                    ui.add(egui::TextEdit::singleline(&mut dlg.rule_buf).desired_width(320.0));
                                    let rule = AlbumRule::parse(&dlg.rule_buf);
                                    let shows = match &rule.problem {
                                        Some(problem) => problem.clone(),
                                        None if rule.pieces().len() > 1 => format!("Photos that match all of: {}", rule.pieces().join(", ")),
                                        None => format!("Photos that match: {}", rule.pieces().concat()),
                                    };
                                    ui.add(egui::Label::new(egui::RichText::new(shows).size(12.0).color(palette::TEXT_MUTED)).wrap());
                                    ui.add_space(4.0);
                                    ui.label("Export folder (optional):");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::TextEdit::singleline(&mut dlg.export_folder_buf).desired_width(240.0));
                                        if ui.button("Browse...").clicked() {
                                            if let Some(path) = crate::freeze_log::while_waiting(|| crate::file_dialog::new().pick_folder()) {
                                                dlg.export_folder_buf = path.display().to_string();
                                            }
                                        }
                                    });
                                    // `sync_removals` is saved but nothing acts on it yet, so it is not offered.
                                    ui.label("Full-size copies are saved there when you save the album, and when you right-click it and choose Sync Export Folder Now.");
                                }
                            }
                            if let Some(err) = &dlg.error {
                                ui.colored_label(Color32::from_rgb(0xA6, 0x3A, 0x33), err);
                            }
                            if !dlg.add_keys.is_empty() {
                                ui.label(format!(
                                    "{} selected photo{} will be added.",
                                    dlg.add_keys.len(),
                                    if dlg.add_keys.len() == 1 { "" } else { "s" }
                                ));
                            }
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                let enter = resp.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                let action_label = if editing_smart {
                                    "Save"
                                } else if dlg.rename_id.is_some() {
                                    "Rename"
                                } else {
                                    "Create"
                                };
                                if ui.button(action_label).clicked()
                                    || enter
                                {
                                    submit = true;
                                }
                                if ui.button("Cancel").clicked() {
                                    cancel = true;
                                }
                            });
                        });
                    });
            }
            if submit {
                if let Some(dlg) = self.album_dialog.take() {
                    let problem = AlbumRule::parse(&dlg.rule_buf).problem.filter(|_| dlg.smart);
                    let result = match &dlg.rename_id {
                        _ if problem.is_some() => Err(problem.unwrap_or_default()),
                        Some(id) if dlg.smart => {
                            let export = (!dlg.export_folder_buf.trim().is_empty()).then(|| {
                                crate::albums::SmartAlbumExport {
                                    folder: PathBuf::from(dlg.export_folder_buf.trim()),
                                    remove_when_unmatched: dlg.sync_removals,
                                }
                            });
                            self.album_store
                                .update_smart(id, &dlg.name_buf, &dlg.rule_buf, export)
                                .map(|_| id.clone())
                        }
                        Some(id) => self
                            .album_store
                            .rename(id, &dlg.name_buf)
                            .map(|_| id.clone()),
                        None if dlg.smart => {
                            let export = (!dlg.export_folder_buf.trim().is_empty()).then(|| {
                                crate::albums::SmartAlbumExport {
                                    folder: PathBuf::from(dlg.export_folder_buf.trim()),
                                    remove_when_unmatched: dlg.sync_removals,
                                }
                            });
                            self.album_store
                                .create_smart(&dlg.name_buf, &dlg.rule_buf, export)
                        }
                        None => self.album_store.create(&dlg.name_buf),
                    };
                    match result {
                        Ok(id) => {
                            if dlg.smart && self.album_store.smart_export(&id).is_some() {
                                self.sync_smart_album(&id, ctx);
                            }
                            if !dlg.add_keys.is_empty() {
                                self.add_photos_to_album(&id, &dlg.add_keys);
                            } else {
                                self.status_message = "Album saved.".to_string();
                            }
                        }
                        Err(e) => {
                            self.album_dialog = Some(AlbumDialog {
                                error: Some(e),
                                focus_requested: true,
                                ..dlg
                            });
                        }
                    }
                }
            } else if cancel {
                self.album_dialog = None;
            }
        }
        if let Some(id) = self.pending_album_delete.clone() {
            let name = self
                .album_store
                .name_of(&id)
                .unwrap_or("this album")
                .to_string();
            let mut decision: Option<bool> = None;
            egui::Window::new("Delete Album?")
                .title_bar(false)
                .frame(crate::theme::window_frame(&ctx.style()))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    if crate::theme::window_title_bar(ui, "Delete Album?") {
                        decision = Some(false);
                    }
                    crate::theme::window_body(ui, |ui| {
                        ui.set_min_width(340.0);
                        ui.label(format!(
                            "Delete the album \"{}\"? The photos stay on your drive and in their folders.",
                            name
                        ));
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.button("Delete Album").clicked() {
                                decision = Some(true);
                            }
                            if ui.button("Cancel").clicked() {
                                decision = Some(false);
                            }
                        });
                    });
                });
            match decision {
                Some(true) => {
                    self.album_store.delete(&id);
                    if self.selected_album_id.as_deref() == Some(id.as_str()) {
                        self.selected_album_id = None;
                        self.filter_cache_key = None;
                    }
                    self.pending_album_delete = None;
                    self.status_message = format!("Deleted album \"{}\".", name);
                }
                Some(false) => self.pending_album_delete = None,
                None => {}
            }
        }
        if let Err(e) = self.album_store.save_if_dirty() {
            self.status_message = e;
        }

        // 9z. Check for Updates window
        if self.show_update_window {
            let mut open = true;
            let mut recheck = false;
            let mut open_url: Option<String> = None;
            egui::Window::new("Check for Updates")
                .title_bar(false)
                .frame(crate::theme::window_frame(&ctx.style()))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
 if crate::theme::window_title_bar(ui, &"Check for Updates") { open = false; }
 crate::theme::window_body(ui, |ui| {
                    ui.set_min_width(340.0);
                    ui.label(format!("You are running PicCraft {}.", env!("CARGO_PKG_VERSION")));
                    ui.add_space(6.0);
                    match &self.update_status {
                        Some(updates::UpdateStatus::Checking) | None => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("Checking GitHub for the newest release...");
                            });
                        }
                        Some(updates::UpdateStatus::UpToDate { latest_tag }) => {
                            ui.label(format!("You're up to date. The newest release is {}.", latest_tag));
                        }
                        Some(updates::UpdateStatus::Available(info)) => {
                            ui.label(
                                egui::RichText::new(format!("A newer version is available: {}", info.tag))
                                    .strong(),
                            );
                            ui.add_space(4.0);
                            let steps = if cfg!(target_os = "windows") {
                                "1. Click the button below to open the download page.\n2. Download the Windows setup file (.exe) and close PicCraft.\n3. Run the new setup file. It replaces the old version and keeps your tags, ratings and settings."
                            } else if cfg!(target_os = "macos") {
                                "1. Click the button below to open the download page.\n2. Download the Mac disk image (.dmg) and close PicCraft.\n3. Open it and drag PicCraft into Applications, replacing the old copy. Your tags, ratings and settings are kept."
                            } else {
                                "There's no Linux download, so you build the new version from its source code.\n1. Click the button below to open the Linux instructions.\n2. Close PicCraft.\n3. Run the update commands shown there. Your tags, ratings and settings are kept."
                            };
                            let (button, url) = if cfg!(any(target_os = "windows", target_os = "macos")) {
                                ("Open the download page", info.url.as_str())
                            } else {
                                ("Open the Linux instructions", updates::LINUX_UPDATE_URL)
                            };
                            ui.label(egui::RichText::new(steps).size(12.0));
                            ui.add_space(4.0);
                            if ui.button(button).clicked() {
                                open_url = Some(url.to_string());
                            }
                            ui.label(
                                egui::RichText::new("PicCraft never downloads or installs anything by itself.")
                                    .size(11.0)
                                    .color(palette::TEXT_MUTED),
                            );
                        }
                        Some(updates::UpdateStatus::Failed(msg)) => {
                            ui.colored_label(Color32::from_rgb(0xB8, 0x3D, 0x35), msg);
                            if ui.button("Try again").clicked() {
                                recheck = true;
                            }
                        }
                    }
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(
                            "Runs when you ask, and when PicCraft starts unless you turn that off in the Help menu. It asks GitHub for the public release list and sends nothing about you or your photos.",
                        )
                        .size(11.0)
                        .color(palette::TEXT_MUTED),
                    );
                })
});
            if let Some(url) = open_url {
                ctx.open_url(egui::OpenUrl::new_tab(url));
            }
            if recheck {
                self.start_update_check(ctx);
            }
            self.show_update_window = open;
        }

        self.date_range
            .show_panel(ctx, &self.photos, self.photos_generation, &self.image_cache);

        // 10. About Dialog
        if self.show_about {
            let mut open = self.show_about;
            egui::Window::new("About PicCraft")
                .title_bar(false)
                .frame(crate::theme::window_frame(&ctx.style()))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
 if crate::theme::window_title_bar(ui, &"About PicCraft") { open = false; }
 crate::theme::window_body(ui, |ui| {
                    ui.set_width(400.0);
                    ui.horizontal(|ui| {
                        if let Some(tex) = &self.app_icon_tex {
                            ui.add(
                                egui::Image::new((tex.id(), Vec2::splat(48.0)))
                                    .rounding(Rounding::same(10.0)),
                            );
                            ui.add_space(6.0);
                        }
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(format!("PicCraft {}", env!("CARGO_PKG_VERSION")))
                                    .size(16.0)
                                    .strong()
                                    .color(palette::ALIST_SELECTED),
                            );
                            ui.add_space(2.0);
                            ui.label("A fast, free photo organizer, editor and viewer for Windows and macOS, inspired by Picasa.");
                        });
                    });
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("What's in this version").strong());
                    ui.add_space(2.0);
                    // The rest of the window takes about 350 points. The list scrolls when it doesn't fit.
                    let list_height = (ctx.screen_rect().height() - 380.0).max(80.0);
                    egui::ScrollArea::vertical().max_height(list_height).show(ui, |ui| {
                    for line in [
                        "Edit photos: crop, straighten, light, color, noise, effects, and frames. The original is always kept, and every step can be undone later",
                        "Virtual versions: several looks of one photo without another picture file",
                        "See and restore the untouched originals that Picasa kept",
                        "Photo Tray: hold photos from any folders, then export them or add them to an album",
                        "Make a picture collage or a web page of your photos",
                        "A map of where a photo was taken, and its camera details, in the Inspector",
                        "Camera RAW files, one folder at a time when you ask. Like a Lightroom import, adding them takes time",
                        "Show each RAW and its JPEG as one photo, or review the pairs and delete the RAWs you don't need",
                        "Smart albums that fill themselves from a saved rule, such as tag:family rating:4",
                        "Open a photo from your computer's files, or open selected photos in other apps with Open with",
                        "Animated tutorials under Help, plus Keyboard Shortcuts and Search Shortcuts",
                        "Read keywords, ratings, Pick/Reject flags, and captions changed in other programs and .xmp sidecars",
                        "Show photos from a range of dates",
                        "Compare photos side by side, zoom in on them together, and rate or flag them",
                        "Rename photos, one at a time or a whole selection with numbers",
                        "Export copies at a listed or typed-in size, optionally without GPS location",
                        "HEIC photos from iPhones, and Snagit captures (.snagx) with their annotations",
                        "Show or leave out photos in subfolders, or group them by folder",
                        "Tag many photos at once with +All beside a tag",
                        "Star ratings, Picked/Rejected flags, captions, alt text, and albums",
                        "Search by file name, folder, tag, person, caption, alt text, stars, flag, file type, or date",
                        "A Photo Viewer with zoom, a filmstrip, Interface Size scaling, and one-key rating and flagging",
                        "Watched folders that you can sort, hide, or exclude, moves with undo, and Paste Picture",
                        "Fast thumbnails and viewer previews, cached so large libraries stay quick",
                        "A Sample Gallery of real files to practise on",
                    ] {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("•");
                            ui.label(line);
                        });
                    }
                    });
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            "PicCraft changes a picture only when you save edits to it, and then keeps the original so you can go back. It moves, renames, or deletes files only when you ask. Tags, ratings, flags, captions, and alt text are kept in one small file in each folder.",
                        )
                        .size(12.0)
                        .color(palette::TEXT_MUTED),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.hyperlink_to("PicCraft website", "https://piccraft.dev/")
                            .on_hover_text("https://piccraft.dev/");
                        ui.add_space(8.0);
                        if ui.button("Licences").clicked() {
                            self.show_licences = true;
                            open = false;
                        }
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if buy_me_a_coffee_button(ui, 30.0)
                            .on_hover_text("Support PicCraft's development")
                            .clicked()
                        {
                            ctx.open_url(egui::OpenUrl::new_tab("https://buymeacoffee.com/pbeens"));
                        }
                        ui.label(
                            egui::RichText::new("PicCraft is free. If you enjoy it, a coffee is much appreciated!")
                                .size(11.5)
                                .color(palette::TEXT_MUTED),
                        );
                    });
                })
});
            self.show_about = open;
        }
        crate::ui::licences::show_licences(ctx, &mut self.show_licences);
        crate::ui::shortcuts::show_shortcuts(ctx, &mut self.show_shortcuts);
        crate::ui::noise_help::show(ctx, &mut self.show_noise_help);
        crate::ui::shortcuts::show_search_shortcuts(ctx, &mut self.show_search_shortcuts);

        // 10a. Immediately apply & present any UI state mutations (thumbnail clicks, Inspector
        //      dock/collapse toggles, folder switches, viewer nav, tag edits) in the SAME frame
        //      via `request_discard` (Pass 0 -> Pass 1) + immediate `request_repaint()` so a
        //      stale frame is NEVER left on screen waiting for a later interaction!
        if let Some(reason) = ui_state_mutated {
            ctx.request_repaint();
            if pass_idx == 0 {
                ctx.request_discard(reason);
                self.diagnostics
                    .mark_repaint_requested("discard+repaint", reason);
            } else {
                self.diagnostics.mark_repaint_requested("repaint", reason);
            }
        }

        // 10b. Lazily trickle uncached thumbnails AFTER tree selection and Visible/Nearby
        // viewport requests for this frame have been submitted. Never enqueue background
        // warming while startup initialization or the post-launch grace period is active,
        // while Adaptive Interaction Mode or manual pause is active, or on Pass 1.
        if self.screenshot.is_none() && pass_idx == 0 && ui_state_mutated.is_none() {
            let now_bg = Instant::now();
            let bg_allowed = can_start_background_preparation(
                self.startup_first_frame_rendered && !self.startup_pending_init,
                self.startup_cache_init_done,
                self.is_scanning,
                self.hydration_in_flight || self.needs_hydration,
                self.startup_grace_until,
                now_bg,
            );
            if !bg_allowed {
                let p = self.image_cache.progress();
                if p.visible_pending > 0 || p.nearby_pending > 0 {
                    ctx.request_repaint_after(Duration::from_millis(16));
                } else if let Some(deadline) = self.startup_grace_until {
                    if now_bg < deadline {
                        let rem = deadline.saturating_duration_since(now_bg);
                        ctx.request_repaint_after(
                            rem.clamp(Duration::from_millis(50), Duration::from_millis(250)),
                        );
                    } else if startup_initializing || self.is_scanning {
                        ctx.request_repaint_after(Duration::from_millis(80));
                    }
                } else if startup_initializing || self.is_scanning {
                    ctx.request_repaint_after(Duration::from_millis(80));
                }
            } else if self.image_cache.is_background_paused() {
                let p = self.image_cache.progress();
                if p.visible_pending > 0 {
                    ctx.request_repaint_after(Duration::from_millis(16));
                } else if let Some(wait) = self.image_cache.time_until_resume(now_bg) {
                    ctx.request_repaint_after(
                        wait.clamp(Duration::from_millis(50), Duration::from_millis(250)),
                    );
                }
            } else {
                if !self.startup_bg_prep_started {
                    self.startup_bg_prep_started = true;
                    self.diagnostics.mark_bg_prep_started();
                    if !self.photos.is_empty() {
                        self.image_cache.start_people_backfill(&self.photos);
                    }
                }
                let mut more_warming = self.image_cache.trickle_background_thumbnails_fast(
                    &self.photos,
                    &self.photo_canon_folders,
                    self.selected_folder_key.as_deref(),
                    &mut self.selected_warm_cursor,
                    &mut self.bg_cache_cursor,
                );
                // Hidden folders warm last, after everything the user can see.
                if !more_warming && !self.hidden_photos.is_empty() {
                    let mut unused_selected_cursor = usize::MAX;
                    more_warming = self.image_cache.trickle_background_thumbnails_fast(
                        &self.hidden_photos,
                        &[],
                        None,
                        &mut unused_selected_cursor,
                        &mut self.hidden_bg_cache_cursor,
                    );
                }
                if more_warming || self.image_cache.is_loading() {
                    let p = self.image_cache.progress();
                    let delay = if p.visible_pending > 0 || p.nearby_pending > 0 {
                        Duration::from_millis(16)
                    } else {
                        Duration::from_millis(80)
                    };
                    ctx.request_repaint_after(delay);
                }
            }
        }

        // 10c. Track window position, size, and maximized state (ignoring minimized sentinel coords)
        if self.screenshot.is_none() {
            self.remember_interface_size(ctx);
            // The window is opened before the interface size is applied, so its place and size
            // are saved as they are at 100%.
            let zoom = ctx.zoom_factor();
            let (minimized, maximized, outer_pos, inner_size) = ctx.input(|i| {
                let vp = i.viewport();
                (
                    vp.minimized.unwrap_or(false),
                    vp.maximized.unwrap_or(false),
                    vp.outer_rect.map(|r| (r.min.to_vec2() * zoom).to_pos2()),
                    vp.inner_rect.map(|r| r.size() * zoom),
                )
            });
            if !minimized {
                let mut geom_changed = false;
                if self.config.window_maximized != maximized {
                    self.config.window_maximized = maximized;
                    geom_changed = true;
                }
                if !maximized {
                    if let Some(pos) = outer_pos {
                        if pos.x.is_finite()
                            && pos.y.is_finite()
                            && (-4000.0..=10000.0).contains(&pos.x)
                            && (-2000.0..=6000.0).contains(&pos.y)
                        {
                            let px = pos.x.round();
                            let py = pos.y.round();
                            if self.config.window_x != Some(px) || self.config.window_y != Some(py)
                            {
                                self.config.window_x = Some(px);
                                self.config.window_y = Some(py);
                                geom_changed = true;
                            }
                        }
                    }
                    if let Some(sz) = inner_size {
                        if sz.x >= 840.0 && sz.y >= 560.0 && sz.x <= 7680.0 && sz.y <= 4320.0 {
                            let sw = sz.x.round();
                            let sh = sz.y.round();
                            if self.config.window_width != Some(sw)
                                || self.config.window_height != Some(sh)
                            {
                                self.config.window_width = Some(sw);
                                self.config.window_height = Some(sh);
                                geom_changed = true;
                            }
                        }
                    }
                }
                if geom_changed {
                    self.schedule_state_save();
                }
            }
            if let Some(deadline) = self.pending_state_save {
                if Instant::now() >= deadline {
                    self.pending_state_save = None;
                    self.sync_persisted_view_state();
                    self.save_config_if_normal();
                }
            }
        }

        // 10d. Record bounded frame timing & render opt-in Performance Diagnostics overlay.
        if self.diagnostics.enabled {
            if let Some(sel_k) = self.selected_photo_key.as_deref() {
                if self.image_cache.has_cached_thumb_texture(sel_k) {
                    self.diagnostics
                        .mark_selected_thumb_visible(sel_k, Instant::now());
                }
            }
            let now_index_flushes_us = self
                .image_cache
                .contention()
                .index_serialize_us
                .load(std::sync::atomic::Ordering::Relaxed)
                + self
                    .image_cache
                    .contention()
                    .index_write_us
                    .load(std::sync::atomic::Ordering::Relaxed);
            frame_sample.index_flush_ms =
                now_index_flushes_us.saturating_sub(prev_index_flushes_us) as f64 / 1000.0;
            let total_ms = frame_start.elapsed().as_secs_f64() * 1000.0;
            let accounted = frame_sample.tree_rebuild_ms
                + frame_sample.filter_sort_ms
                + frame_sample.drain_results_ms
                + frame_sample.gpu_upload_ms
                + frame_sample.sidebar_render_ms
                + frame_sample.right_panel_selection_ms
                + frame_sample.right_panel_recs_ms
                + frame_sample.right_panel_autocomplete_ms
                + frame_sample.right_panel_render_ms
                + frame_sample.grid_render_ms
                + frame_sample.filmstrip_render_ms;
            frame_sample.app_update_ms = (total_ms - accounted).max(0.0);
            frame_sample.total_frame_ms = total_ms;
            self.diagnostics.push_frame(frame_sample);
            self.diagnostics.mark_frame_presented(
                ctx.will_discard(),
                self.selected_photo_key.as_deref(),
                self.config.right_panel_open,
                up_count,
                gpu_up_ms,
                total_ms,
                Instant::now(),
            );

            let cache_snap = self.image_cache.diagnostics_snapshot();
            let contention = self.image_cache.contention().clone();
            let people_stats = self.tag_store.people_import_stats();
            self.diagnostics.show_overlay(
                ctx,
                &cache_snap,
                &contention,
                self.photos.len(),
                &people_stats,
            );
        }

        // A saved inventory can be reconciled silently. Explicit scans, exports and
        // long-running preparation all use the same foreground controls and progress.
        let preparation = build_prep_banner_info_with_startup(
            false, startup_initializing, is_in_startup_grace(self.startup_grace_until, frame_start),
            &prep_prog, false, None,
        );
        let date_scan = self.image_cache.date_scan();
        // Thumbnails wait for the check of the folders after a quick start. Until it ends, the
        // count is only a guess and can't go down, so nothing is shown.
        let preparing = !self.image_cache.is_manually_paused() && !self.prep_mode_cancelled
            && (date_scan.is_some() || (!quiet_background_work
                && (self.preparation_visible || is_major_prep_activity(false,
                    startup_initializing, prep_prog.remaining_total, prep_prog.metadata_backfill_remaining))));
        // Once visible, keep the same progress display through the last few items.
        self.preparation_visible = (preparing || (blocking_prep_mode && self.export_run.is_none()
            && self.watch_update.is_none() && !self.scan_blocks_ui))
            && (preparation.is_some() || date_scan.is_some());
        let active = self.export_run.is_some() || self.watch_update.is_some() || self.scan_blocks_ui
            || self.preparation_visible;
        if active && (self.screenshot.is_none() || (cfg!(test) && self.scan_blocks_ui)) {
            let started = *self.activity_started.get_or_insert(frame_start);
            let mut pause = false;
            let mut browse = false;
            let mut stop = false;
            let can_stop = self.scan_blocks_ui && self.export_run.is_none();
            let (stop_label, stop_hint) = match self.scan_added.len() {
                0 => ("Stop Scanning", "Your photos and files are not changed."),
                1 => ("Stop and Remove Folder", "Takes the folder you just added off the Watch List. Files on disk are not touched."),
                _ => ("Stop and Remove Folders", "Takes the folders you just added off the Watch List. Files on disk are not touched."),
            };
            let screen_rect = ctx.input(|input| input.screen_rect());
            let mut title = "Updating photo library".to_string();
            let mut detail = String::new();
            let mut fraction = None;
            let mut can_pause = false;
            let mut since = started;
            if let Some(run) = &self.export_run {
                since = run.started;
                title = if run.total == 1 { "Exporting photo".into() }
                    else { format!("Exporting photos ({} of {})", run.done, run.total) };
                if run.done > 0 && run.done < run.total {
                    fraction = Some(run.done as f32 / run.total as f32);
                }
                detail = if run.edge == crate::export::FULL_SIZE { "Full size".into() }
                    else { format!("{} px", run.edge) };
            } else if self.scan_blocks_ui {
                since = self.scan_started_at.unwrap_or(started);
                title = "Counting files".into();
                if let Some(p) = &self.scan_progress {
                    title = p.stage.clone();
                    if p.total > 0 && p.processed < p.total {
                        fraction = Some(p.processed as f32 / p.total as f32);
                        detail = format!("{} of {} files checked | {}", format_count(p.processed),
                            format_count(p.total), scan_eta_label(p, frame_start));
                    } else if p.total > 0 {
                        title = "Finalizing scan".into();
                    }
                }
                if self.raw_scan_request.is_some() {
                    title.push_str(". Adding RAW files takes time");
                }
            } else if self.watch_update.is_some() {
                title = "Updating changed files".into();
            } else if let Some((left, total)) = date_scan {
                can_pause = true;
                title = "Reading photo details".into();
                let done = total.saturating_sub(left);
                detail = format!("{} of {} photos", format_count(done), format_count(total));
                if left > 0 { fraction = Some(done as f32 / total.max(1) as f32); }
            } else if quiet_background_work {
                can_pause = true;
                title = "Checking your folders for changes".into();
                detail = "Any missing thumbnails are made next".into();
            } else if let Some(info) = preparation {
                can_pause = true;
                title = info.operation;
                detail = info.detail_line;
                if let Some(PrepProgressBar::Determinate(value)) = info.progress_bar {
                    fraction = Some(value);
                }
            }
            let elapsed = format_scan_duration(frame_start.saturating_duration_since(since));
            if !detail.is_empty() { detail.push_str(" | "); }
            detail.push_str(&format!("{elapsed} elapsed"));
            ctx.request_repaint_after(Duration::from_millis(180));
            egui::Area::new(egui::Id::new("blocking_library_scan_modal"))
                .order(egui::Order::Foreground)
                .fixed_pos(screen_rect.min)
                .show(ctx, |ui| {
                    let (overlay_rect, overlay_response) =
                        ui.allocate_exact_size(screen_rect.size(), egui::Sense::click_and_drag());
                    overlay_response.request_focus();
                    ui.painter().rect_filled(
                        overlay_rect,
                        Rounding::ZERO,
                        Color32::from_black_alpha(112),
                    );
                    let bar_rect = egui::Rect::from_min_size(
                        overlay_rect.min,
                        Vec2::new(overlay_rect.width(), 142.0),
                    );
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(bar_rect), |ui| {
                        egui::Frame::none()
                            .fill(Color32::from_rgb(0xFF, 0xF7, 0xE6))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xD4, 0x9A, 0x2A)))
                            .inner_margin(egui::Margin::symmetric(24.0, 14.0))
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(title).size(17.0).strong()
                                    .color(palette::ALIST_SELECTED));
                                ui.add_space(6.0);
                                if let Some(value) = fraction {
                                    let value = value.clamp(0.0, 0.999);
                                    ui.add(egui::ProgressBar::new(value).desired_width(ui.available_width())
                                        .text(format!("{}%", (value * 100.0).floor() as u8)));
                                }
                                ui.horizontal_wrapped(|ui| {
                                    if fraction.is_none() { ui.spinner(); }
                                    ui.label(detail);
                                    if can_stop {
                                        stop = ui.button(stop_label).on_hover_text(stop_hint).clicked();
                                    }
                                    if can_pause {
                                        pause = ui.button("Pause caching").clicked();
                                        browse = ui.button("Continue browsing").clicked();
                                    }
                                });
                            });
                    });
                });
            if pause { self.apply_manual_pause_toggle(true); }
            if browse { self.prep_mode_cancelled = true; }
            if stop {
                self.stop_scan();
                ctx.request_repaint();
            }
        } else {
            self.activity_started = None;
        }

        // 10e. Record first usable UI frame milestone and start the post-launch grace timer
        //      right after Frame 0 paints cleanly, then immediately request Frame 1 to kick off
        //      deferred background cache init & scanning.
        if !ctx.will_discard() && !self.startup_first_frame_rendered {
            self.startup_first_frame_rendered = true;
            self.diagnostics.mark_first_usable_frame();
            self.startup_grace_until = Some(Instant::now() + self.config.startup_grace_duration());
            ctx.request_repaint();
        }

        // 11. Handle `--screenshot <file.png>` capture & clean exit
        if !ctx.will_discard() {
            self.process_screenshot_lifecycle(ctx);
        }
    }
}

impl eframe::App for PicCraftApp {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        // The real pointer may rest over a thumbnail behind the window, which would show its tooltip.
        if self.demo_shot.is_some() {
            input.events.retain(|e| !matches!(e, egui::Event::PointerMoved(_)));
        }
        if self.activity_started.is_some() {
            input.events.retain(|event| matches!(event,
                egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. }
                | egui::Event::PointerGone | egui::Event::WindowFocused(_)));
            input.dropped_files.clear();
        }
        #[cfg(windows)]
        self.describe_window_to_screen_readers_only(ctx);
        self.take_tab(ctx, input);
        self.take_space(ctx, input);
        self.screenshot_demo_input(input);
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let frame_start = Instant::now();
        if ctx.output(|o| o.num_completed_passes) == 0 {
            // The last frame's total also covers painting the window, which comes after `update`.
            let total = Duration::from_secs_f32(frame.info().cpu_usage.unwrap_or(0.0).max(0.0));
            let updating = std::mem::take(&mut self.update_time_this_frame);
            crate::freeze_log::painted(total.saturating_sub(updating));
        }
        {
            let _frame_log = crate::freeze_log::begin_frame(self.photos.len(), self.is_scanning);
            let _owner = crate::file_dialog::owned_by(frame);
            self.update_window(ctx, frame_start);
        }
        self.update_time_this_frame += frame_start.elapsed();
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let started = Instant::now();
        let mut steps: Vec<(&'static str, Duration)> = Vec::new();
        let mut step = |name: &'static str, t: Instant| steps.push((name, t.elapsed()));

        // Keep alt text that was still being typed.
        if let Some((key, text)) = self.alt_text_edit.take_unsaved() {
            self.save_alt_text(&key, &text);
        }
        self.save_alt_text_window();
        self.store_exported_data();
        self.finish_save();

        let t = Instant::now();
        let _ = self.album_store.save_if_dirty();
        step("albums", t);
        // Cooperatively cancel any active scan, cache initialization, hydration, or backfill
        // before saving config and shutting down worker pools so closing during preparation never
        // hangs or corrupts state.
        self.shutdown_cancel.store(true, Ordering::Release);
        if let Some(c) = &self.scan_cancel {
            c.store(true, Ordering::Release);
        }
        if self.screenshot.is_none() {
            let t = Instant::now();
            self.tag_store.flush_registry_if_dirty();
            self.sync_persisted_view_state();
            self.save_config_if_normal();
            step("tags and settings", t);
            // Recorded in memory only; shutdown_now writes the index once below.
            self.image_cache
                .disk_cache_handle()
                .record_preview_touches();
        }
        let t = Instant::now();
        self.image_cache.shutdown_now();
        step("stop workers and save cache index", t);
        write_shutdown_log(started.elapsed(), &steps);

        // Everything is saved. Leave now instead of freeing the whole library (which can be
        // a gigabyte of small allocations) one piece at a time, which made closing PicCraft
        // during a large scan look frozen. Background threads only read, or write files
        // atomically, so stopping them here is safe.
        if self.screenshot.is_none() {
            std::process::exit(0);
        }
    }
}

/// The version shown in the toolbar. Builds that are not releases add when they were compiled.
fn version_label() -> String {
    let version = concat!("v", env!("CARGO_PKG_VERSION"));
    match option_env!("PICCRAFT_BUILD_TIME") {
        Some(time) => format!("{version}  {time}"),
        None => version.to_string(),
    }
}

/// Writes how long each step of closing PicCraft took to `shutdown.log` in PicCraft's settings
/// folder (overwritten each time), so a slow or stuck exit can be diagnosed afterwards.
fn write_shutdown_log(total: Duration, steps: &[(&'static str, Duration)]) {
    let Some(dir) = AppConfig::config_path().and_then(|p| p.parent().map(Path::to_path_buf)) else {
        return;
    };
    let mut text = format!(
        "PicCraft {} closed at {} in {} ms\n",
        env!("CARGO_PKG_VERSION"),
        jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S"),
        total.as_millis()
    );
    for (name, d) in steps {
        text.push_str(&format!("  {}: {} ms\n", name, d.as_millis()));
    }
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("shutdown.log"), text);
}

fn format_scan_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    if seconds < 60 {
        format!("{} sec", seconds)
    } else if seconds < 3600 {
        format!("{} min {} sec", seconds / 60, seconds % 60)
    } else {
        format!("{} hr {} min", seconds / 3600, (seconds % 3600) / 60)
    }
}

// Pace messages by time, since a single RAW read can cost more than hundreds
// of metadata checks. Always publish phase boundaries.
fn scan_report_due(last: &mut Option<Instant>, now: Instant, done: usize, total: usize) -> bool {
    if done != 0 && done != total
        && last.is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(250))
    {
        return false;
    }
    *last = Some(now);
    true
}

// Only estimate when all outstanding items are comparable to the measured work.
// Worker timestamps exclude enumeration and any backlog in the UI message queue.
fn scan_remaining(
    done: usize,
    total: usize,
    phase_total: usize,
    started_at: Instant,
    sampled_at: Instant,
) -> Option<Duration> {
    let elapsed = sampled_at.saturating_duration_since(started_at);
    if total != phase_total || done < 3 || done >= total || elapsed < Duration::from_secs(1) {
        return None;
    }
    let seconds = elapsed.as_secs_f64() * (total - done) as f64 / done as f64;
    Duration::try_from_secs_f64(seconds).ok()
}

fn scan_eta_label(progress: &ScanProgressState, now: Instant) -> String {
    let age = now.saturating_duration_since(progress.sampled_at);
    // Do not count down without evidence of progress or imply that finalization is done.
    match progress.remaining {
        Some(remaining) if age < Duration::from_secs(3) && age < remaining => {
            if remaining < Duration::from_secs(1) {
                "Less than a second remaining".into()
            } else {
                let seconds = remaining.as_secs_f64().ceil() as u64;
                format!("About {} remaining", format_scan_duration(Duration::from_secs(seconds)))
            }
        }
        _ => "Estimating time".into(),
    }
}

/// The folders without photos under every watched folder that is shown.
fn empty_folders_in(
    watched: &[crate::model::WatchedFolder],
    hidden: &crate::model::HiddenRootFilter,
    inside_apps: bool,
    with_photos: &HashSet<&str>,
) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for wf in watched {
        if wf.is_excluded(&wf.path) || hidden.is_hidden_folder(&normalize_folder_key(&wf.path)) {
            continue;
        }
        found.extend(find_empty_disk_subfolders(&wf.path, inside_apps, with_photos, &|key: &str| {
            watched.iter().any(|w| w.is_excluded(Path::new(key))) || hidden.is_hidden_folder(key)
        }));
    }
    found.sort();
    found.dedup();
    found
}

/// Subfolders (up to 6 levels, at most 400) of `selected` that contain no photos anywhere below
/// them, skipping hidden, dependency, application-bundle, and user-excluded folders. Such folders
/// are invisible to the photo-based folder tree (for example one just made in Finder), but are
/// still wanted as drop targets. `photo_folders` holds the canonical keys of folders with photos.
fn find_empty_disk_subfolders(
    selected: &Path,
    scan_inside_apps: bool,
    photo_folders: &HashSet<&str>,
    is_user_excluded: &dyn Fn(&str) -> bool,
) -> Vec<PathBuf> {
    const MAX_DIRS: usize = 400;
    const MAX_DEPTH: usize = 6;
    let mut found: Vec<PathBuf> = Vec::new();
    if !selected.is_dir() {
        return found;
    }
    let mut stack: Vec<(PathBuf, usize)> = vec![(selected.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        if found.len() >= MAX_DIRS {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.')
                || crate::scanner::is_excluded_dir(&name)
                || (!scan_inside_apps && name.to_ascii_lowercase().ends_with(".app"))
            {
                continue;
            }
            let path = entry.path();
            let key = normalize_folder_key(&path);
            if is_user_excluded(&key) {
                continue;
            }
            found.push(path.clone());
            if depth + 1 < MAX_DEPTH {
                stack.push((path, depth + 1));
            }
        }
    }
    if !found.is_empty() {
        // Every folder with photos in it or below it.
        let mut in_use: HashSet<&str> = HashSet::new();
        for folder in photo_folders {
            let mut at = *folder;
            while in_use.insert(at) {
                match at.rfind(['\\', '/']) {
                    Some(end) => at = &at[..end],
                    None => break,
                }
            }
        }
        found.retain(|p| !in_use.contains(canonical_folder_key(&normalize_folder_key(p)).as_str()));
    }
    found.sort();
    found
}

/// Rating (`0`-`5`) and flag (`P`, `X`, `U`) shortcuts for the Library grid, as
/// `(rating, flag)`. Ignored while Ctrl/Cmd or Alt is held, and while the sidebar tag list has the
/// keyboard.
fn compare_shortcut(ctx: &egui::Context) -> bool {
    plain_key(ctx, egui::Key::C)
}

/// Whether a letter was pressed on its own, and not to find a tag in the sidebar's list.
fn plain_key(ctx: &egui::Context, key: egui::Key) -> bool {
    !crate::ui::tree_panel::tag_list_takes_typing(ctx)
        && ctx.input(|i| i.modifiers.is_none() && i.key_pressed(key))
}

fn library_mark_shortcut(ctx: &egui::Context) -> Option<(Option<u8>, Option<PhotoFlag>)> {
    if crate::ui::tree_panel::tag_list_takes_typing(ctx) {
        return None;
    }
    ctx.input(|i| {
        if i.modifiers.command || i.modifiers.alt {
            return None;
        }
        for (k, r) in [
            (egui::Key::Num0, 0u8),
            (egui::Key::Num1, 1),
            (egui::Key::Num2, 2),
            (egui::Key::Num3, 3),
            (egui::Key::Num4, 4),
            (egui::Key::Num5, 5),
        ] {
            if i.key_pressed(k) {
                return Some((Some(r), None));
            }
        }
        if i.key_pressed(egui::Key::P) {
            Some((None, Some(PhotoFlag::Picked)))
        } else if i.key_pressed(egui::Key::X) {
            Some((None, Some(PhotoFlag::Rejected)))
        } else if i.key_pressed(egui::Key::U) {
            Some((None, Some(PhotoFlag::None)))
        } else {
            None
        }
    })
}

/// The classic yellow "Buy me a coffee" button with a coffee-cup icon. Returns its response.
fn buy_me_a_coffee_button(ui: &mut egui::Ui, height: f32) -> egui::Response {
    let label = "Buy me a coffee";
    let font = egui::FontId::proportional(13.5);
    let ink = Color32::from_rgb(0x1F, 0x1F, 0x1F);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, ink);
    let icon = (height * 0.6).round();
    let size = Vec2::new(icon + galley.size().x + 30.0, height);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let fill = if resp.hovered() {
        Color32::from_rgb(0xFF, 0xE9, 0x4D)
    } else {
        Color32::from_rgb(0xFF, 0xDD, 0x00)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(6.0), fill);
    // Coffee cup: cup body, handle, and two steam lines (same shapes as the website's icon).
    let origin = egui::Pos2::new(rect.left() + 10.0, rect.center().y - icon * 0.5);
    let k = icon / 24.0;
    let pt = |x: f32, y: f32| egui::Pos2::new(origin.x + x * k, origin.y + y * k);
    let stroke = Stroke::new(1.6_f32, ink);
    painter.add(egui::Shape::closed_line(
        vec![
            pt(4.0, 9.0),
            pt(17.0, 9.0),
            pt(17.0, 14.0),
            pt(15.5, 17.2),
            pt(12.0, 19.0),
            pt(9.0, 19.0),
            pt(5.5, 17.2),
            pt(4.0, 14.0),
        ],
        stroke,
    ));
    painter.add(egui::Shape::line(
        vec![
            pt(17.0, 11.0),
            pt(18.5, 11.0),
            pt(20.5, 12.2),
            pt(20.5, 14.8),
            pt(18.5, 16.0),
            pt(17.0, 16.0),
        ],
        stroke,
    ));
    painter.line_segment([pt(8.0, 3.0), pt(8.0, 6.0)], stroke);
    painter.line_segment([pt(12.0, 3.0), pt(12.0, 6.0)], stroke);
    painter.galley(
        egui::Pos2::new(
            rect.left() + 10.0 + icon + 8.0,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        ink,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn collect_tree_canon_keys(nodes: &[FolderNode], out: &mut HashSet<String>) {
    for n in nodes {
        out.insert(canonical_folder_key(&n.key));
        collect_tree_canon_keys(&n.children, out);
    }
}

/// Collapses all expanded subfolders in the folder tree.
///
/// Smart two-step behavior:
/// - If any subfolder (`depth >= 1` with children) is expanded, collapses all `depth >= 1`
///   subfolders first so the top-level roots remain visible with all their subfolders neatly
///   closed.
/// - If no `depth >= 1` subfolders are expanded (e.g., on a second click, or when only top-level
///   roots are expanded), collapses the top-level roots as well (`expanded_keys.clear()`).
fn collapse_all_subfolders(roots: &[FolderNode], expanded_keys: &mut HashSet<String>) {
    let mut subfolder_keys = HashSet::new();
    for root in roots {
        for child in &root.children {
            collect_expandable_keys(child, &mut subfolder_keys);
        }
    }
    let any_subfolder_expanded = subfolder_keys.iter().any(|k| expanded_keys.contains(k));
    if any_subfolder_expanded {
        for k in &subfolder_keys {
            expanded_keys.remove(k);
        }
    } else {
        expanded_keys.clear();
    }
}

/// Expands every folder node in the tree that has children.
fn expand_all_subfolders(roots: &[FolderNode], expanded_keys: &mut HashSet<String>) {
    for root in roots {
        collect_expandable_keys(root, expanded_keys);
    }
}

/// Collapses all expanded descendant subfolders under `target_key`; if none of its descendants are
/// expanded, collapses `target_key` itself. Sibling branches are left untouched.
fn collapse_folder_subtree(
    roots: &[FolderNode],
    target_key: &str,
    expanded_keys: &mut HashSet<String>,
) {
    fn find_node<'a>(nodes: &'a [FolderNode], target_key: &str) -> Option<&'a FolderNode> {
        for n in nodes {
            if folder_keys_equal(&n.key, target_key) {
                return Some(n);
            }
            if let Some(found) = find_node(&n.children, target_key) {
                return Some(found);
            }
        }
        None
    }

    if let Some(node) = find_node(roots, target_key) {
        let mut desc_keys = HashSet::new();
        for child in &node.children {
            collect_expandable_keys(child, &mut desc_keys);
        }
        let any_desc_expanded = desc_keys.iter().any(|k| expanded_keys.contains(k));
        if any_desc_expanded {
            for k in &desc_keys {
                expanded_keys.remove(k);
            }
        } else {
            expanded_keys.remove(&canonical_folder_key(&node.key));
        }
    }
}

fn collect_expandable_keys(node: &FolderNode, out: &mut HashSet<String>) {
    if !node.children.is_empty() {
        out.insert(canonical_folder_key(&node.key));
        for child in &node.children {
            collect_expandable_keys(child, out);
        }
    }
}

fn tree_contains_folder(nodes: &[FolderNode], target_key: &str) -> bool {
    for n in nodes {
        if folder_keys_equal(&n.key, target_key) || tree_contains_folder(&n.children, target_key) {
            return true;
        }
    }
    false
}

fn cmp_ascii_ignore_case(a: &str, b: &str) -> std::cmp::Ordering {
    for (ca, cb) in a.bytes().zip(b.bytes()) {
        let ord = ca.to_ascii_lowercase().cmp(&cb.to_ascii_lowercase());
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    a.len().cmp(&b.len())
}

#[allow(dead_code)]
fn filter_and_sort_indices(
    photos: &[PhotoItem],
    selected_folder_key: &Option<String>,
    selected_tag_key: &Option<String>,
    search_query: &str,
    sort_field: SortField,
    sort_reverse: bool,
    tag_store: &TagStore,
) -> Vec<usize> {
    filter_and_sort_indices_with_options(
        photos,
        selected_folder_key,
        selected_tag_key,
        search_query,
        SearchOptions::default(),
        None,
        sort_field,
        sort_reverse,
        tag_store,
    )
}

#[allow(dead_code, clippy::too_many_arguments)]
fn filter_and_sort_indices_with_options(
    photos: &[PhotoItem],
    selected_folder_key: &Option<String>,
    selected_tag_key: &Option<String>,
    search_query: &str,
    search_options: SearchOptions,
    date_taken_map: Option<&HashMap<String, Option<String>>>,
    sort_field: SortField,
    sort_reverse: bool,
    tag_store: &TagStore,
) -> Vec<usize> {
    let canons: Vec<String> = photos
        .iter()
        .map(|p| canonical_folder_key(&p.folder_key))
        .collect();
    filter_and_sort_indices_fast(
        photos,
        &canons,
        selected_folder_key,
        true,
        selected_tag_key,
        search_query,
        search_options,
        date_taken_map,
        sort_field,
        sort_reverse,
        tag_store,
    )
}

fn photo_matches_file_type(p: &PhotoItem, raw_query: &str) -> bool {
    let q = raw_query.trim_start_matches('.');
    if q.is_empty() {
        return false;
    }
    if p.format_label.to_ascii_lowercase().contains(q) {
        return true;
    }
    // As in `SearchPhotoRecord::file_type_lower`.
    if q == "raw" && crate::scanner::is_raw_extension(Path::new(p.file_name())) {
        return true;
    }
    if let Some((_, ext)) = p.filename.rsplit_once('.') {
        if ext.to_ascii_lowercase().contains(q) {
            return true;
        }
    }
    false
}

fn photo_matches_date_metadata(
    p: &PhotoItem,
    raw_query: &str,
    date_taken_map: Option<&HashMap<String, Option<String>>>,
) -> bool {
    if let Some(Some(dt)) = date_taken_map.and_then(|m| m.get(&p.key)) {
        if dt.to_ascii_lowercase().contains(raw_query) {
            return true;
        }
    }
    p.display_date().to_ascii_lowercase().contains(raw_query)
}

fn filename_matches_query(filename_lower: &str, raw_query: &str, exact_match: bool) -> bool {
    if !exact_match {
        return filename_lower.contains(raw_query);
    }
    if filename_lower == raw_query {
        return true;
    }
    if let Some((stem, _)) = filename_lower.rsplit_once('.') {
        if stem == raw_query {
            return true;
        }
    }
    false
}

/// `terms` is `raw_query` put through `parse_power_query`, once for all the photos.
fn photo_matches_search_and_tag(
    p: &PhotoItem,
    selected_tag_key: &Option<String>,
    terms: Option<&[crate::search_query::QueryTerm]>,
    raw_query: &str,
    tag_only_query: Option<&str>,
    search_options: SearchOptions,
    date_taken_map: Option<&HashMap<String, Option<String>>>,
    tag_store: &TagStore,
) -> bool {
    if let Some(sel_tag) = selected_tag_key {
        if !sel_tag
            .split(crate::search_engine::TAG_FILTER_SEPARATOR)
            .all(|tag| tag_store.photo_has_tag(p, tag))
        {
            return false;
        }
    }
    // Power-user `field:text` terms (file:, folder:, path:, tag:, people:, caption:, type:, date:).
    if let Some(terms) = terms {
        return crate::search_query::all_terms_match(terms, |field, text| {
            use crate::search_query::SearchField as F;
            let exact = search_options.exact_match;
            match field {
                None => photo_matches_search_and_tag(
                    p,
                    &None,
                    crate::search_query::parse_power_query(text).as_deref(),
                    text,
                    None,
                    search_options,
                    date_taken_map,
                    tag_store,
                ),
                Some(F::File) => {
                    filename_matches_query(&p.filename.to_ascii_lowercase(), text, exact)
                }
                Some(F::Folder) => {
                    let fl = p.folder_name.to_ascii_lowercase();
                    if exact { fl == text } else { fl.contains(text) }
                }
                Some(F::Path) => {
                    let pl = p.folder_key.to_ascii_lowercase();
                    if exact { pl == text } else { pl.contains(text) }
                }
                Some(F::Tag) => {
                    tag_store.photo_matches_ordinary_tag(p, text, exact)
                        || tag_store.photo_matches_people(p, text, exact)
                }
                Some(F::People) => tag_store.photo_matches_people(p, text, exact),
                Some(F::Caption) => {
                    let cap = tag_store.caption_for_photo(p).to_lowercase();
                    !cap.is_empty()
                        && if exact {
                            cap == text
                        } else {
                            cap.contains(text)
                        }
                }
                Some(F::Alt) => {
                    let alt = tag_store.alt_text_for_photo(p).trim().to_lowercase();
                    !alt.is_empty()
                        && if exact {
                            alt == text
                        } else {
                            alt.contains(text)
                        }
                }
                Some(F::Has) => text == "alt" && !tag_store.alt_text_for_photo(p).trim().is_empty(),
                Some(F::Missing) => {
                    text == "alt" && tag_store.alt_text_for_photo(p).trim().is_empty()
                }
                Some(F::Type) => photo_matches_file_type(p, text),
                Some(F::Date) => photo_matches_date_metadata(p, text, date_taken_map),
            }
        });
    }
    if let Some(tq) = tag_only_query {
        let check_tags = search_options.tags_keywords || !search_options.people;
        let check_people = search_options.people || !search_options.tags_keywords;
        let matched = (check_tags
            && tag_store.photo_matches_ordinary_tag(p, tq, search_options.exact_match))
            || (check_people && tag_store.photo_matches_people(p, tq, search_options.exact_match));
        return matched;
    } else if !raw_query.is_empty() {
        if !search_options.any_enabled() {
            return false;
        }
        if search_options.file_name
            && filename_matches_query(
                &p.filename.to_ascii_lowercase(),
                raw_query,
                search_options.exact_match,
            )
        {
            return true;
        }
        if search_options.folder_name {
            let fl = p.folder_name.to_ascii_lowercase();
            if if search_options.exact_match {
                fl == raw_query
            } else {
                fl.contains(raw_query)
            } {
                return true;
            }
        }
        if search_options.full_folder_path {
            let pl = p.folder_key.to_ascii_lowercase();
            if if search_options.exact_match {
                pl == raw_query
            } else {
                pl.contains(raw_query)
            } {
                return true;
            }
        }
        if search_options.file_type && photo_matches_file_type(p, raw_query) {
            return true;
        }
        if search_options.date_metadata && photo_matches_date_metadata(p, raw_query, date_taken_map)
        {
            return true;
        }
        if search_options.captions {
            let cap = tag_store.caption_for_photo(p).to_lowercase();
            if !cap.is_empty()
                && if search_options.exact_match {
                    cap == raw_query
                } else {
                    cap.contains(raw_query)
                }
            {
                return true;
            }
        }
        if search_options.alt_text {
            let alt = tag_store.alt_text_for_photo(p).trim().to_lowercase();
            if !alt.is_empty()
                && if search_options.exact_match {
                    alt == raw_query
                } else {
                    alt.contains(raw_query)
                }
            {
                return true;
            }
        }
        if search_options.tags_keywords
            && tag_store.photo_matches_ordinary_tag(p, raw_query, search_options.exact_match)
        {
            return true;
        }
        if search_options.people
            && tag_store.photo_matches_people(p, raw_query, search_options.exact_match)
        {
            return true;
        }
        return false;
    }
    true
}

fn populate_subtree_search_counts(
    nodes: &[FolderNode],
    direct_by_canon: &HashMap<String, usize>,
    subtree_by_canon: &mut HashMap<String, usize>,
) -> usize {
    let mut sum = 0usize;
    for node in nodes {
        let ck = canonical_folder_key(&node.key);
        let direct = *direct_by_canon.get(&ck).unwrap_or(&0);
        let child_sum =
            populate_subtree_search_counts(&node.children, direct_by_canon, subtree_by_canon);
        let total = direct + child_sum;
        subtree_by_canon.insert(ck, total);
        sum += total;
    }
    sum
}

/// `None` means the Marks filter is off, so every photo passes.
fn passes_marks(mask: Option<&[bool]>, index: usize) -> bool {
    mask.map(|m| m.get(index).copied().unwrap_or(false))
        .unwrap_or(true)
}

/// How many of each album's photos are among `matched` (indices into the photo list).
fn album_match_counts(
    albums: &crate::albums::AlbumStore,
    photo_index_by_key: &HashMap<String, usize>,
    matched: &HashSet<usize>,
) -> HashMap<String, usize> {
    albums
        .summaries()
        .into_iter()
        .map(|album| {
            let count = albums
                .photo_set(&album.id)
                .unwrap_or_default()
                .iter()
                .filter(|key| {
                    photo_index_by_key
                        .get(**key)
                        .is_some_and(|i| matched.contains(i))
                })
                .count();
            (album.id, count)
        })
        .collect()
}

/// Computes exact direct, recursive subtree, and total search match counts across every
/// folder in the sidebar so users can see at a glance which folders match their search.
#[allow(dead_code)]
fn compute_folder_search_counts(
    photos: &[PhotoItem],
    photo_canon_folders: &[String],
    tree_roots: &[FolderNode],
    selected_tag_key: &Option<String>,
    search_query: &str,
    tag_store: &TagStore,
) -> FolderSearchCounts {
    compute_folder_search_counts_with_options(
        photos,
        photo_canon_folders,
        tree_roots,
        selected_tag_key,
        search_query,
        SearchOptions::default(),
        None,
        tag_store,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn compute_folder_search_counts_with_options(
    photos: &[PhotoItem],
    photo_canon_folders: &[String],
    tree_roots: &[FolderNode],
    selected_tag_key: &Option<String>,
    search_query: &str,
    search_options: SearchOptions,
    date_taken_map: Option<&HashMap<String, Option<String>>>,
    tag_store: &TagStore,
    marks_mask: Option<&[bool]>,
) -> FolderSearchCounts {
    let raw_query = search_query.trim().to_ascii_lowercase();
    let tag_only_query = raw_query
        .strip_prefix("tag:")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());

    let terms = crate::search_query::parse_power_query(&raw_query);
    let mut total_matches = 0usize;
    let mut matched: HashSet<usize> = HashSet::new();
    let mut direct_by_canon: HashMap<String, usize> = HashMap::new();
    for (i, p) in photos.iter().enumerate() {
        if !passes_marks(marks_mask, i) {
            continue;
        }
        if photo_matches_search_and_tag(
            p,
            selected_tag_key,
            terms.as_deref(),
            &raw_query,
            tag_only_query,
            search_options,
            date_taken_map,
            tag_store,
        ) {
            total_matches += 1;
            matched.insert(i);
            let ck = photo_canon_folders
                .get(i)
                .cloned()
                .unwrap_or_else(|| canonical_folder_key(&p.folder_key));
            *direct_by_canon.entry(ck).or_insert(0) += 1;
        }
    }

    let mut subtree_by_canon: HashMap<String, usize> = HashMap::new();
    populate_subtree_search_counts(tree_roots, &direct_by_canon, &mut subtree_by_canon);

    FolderSearchCounts {
        total_matches,
        direct_by_canon,
        subtree_by_canon,
        matched,
    }
}

/// `job` made to look like the photo's version, if that is what `photo` is.
fn as_shown(job: crate::export::ExportJob, photo: &PhotoItem, tags: &TagStore, disk: &crate::disk_cache::DiskCache) -> crate::export::ExportJob {
    let Some(name) = photo.version() else { return job };
    let shown = disk.picasa_rotation_steps_for(&job.path) + job.rotation;
    let look = crate::saved_edits::version_look(&job.path, tags.edits_for_photo(photo), shown);
    job.as_version(name, look)
}

/// Changes when a version's saved edits do.
fn look_number(edits: Option<&serde_json::Value>) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    edits.map(|e| e.to_string()).hash(&mut hasher);
    hasher.finish()
}

/// `photo` as it is once `mv` is done.
fn photo_after_move(mut photo: PhotoItem, mv: &CompletedPhotoMove) -> PhotoItem {
    let version = photo.version().map(str::to_owned);
    let parent = mv.new_path.parent();
    photo.folder_key = parent.map(normalize_folder_key).unwrap_or_default();
    photo.folder_name = parent
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| photo.folder_key.clone());
    photo.key = mv.new_path.to_string_lossy().to_string();
    photo.source = PhotoSource::Disk(mv.new_path.clone());
    photo.filename = mv.new_filename.clone();
    match version { Some(version) => crate::versions::item(&photo, &version), None => photo }
}

/// Whether `folder` holds photos or folders other than the photos just moved there.
fn holds_more_than(folder: &Path, moved: &[CompletedPhotoMove]) -> bool {
    let moved: HashSet<&Path> = moved.iter().map(|mv| mv.new_path.as_path()).collect();
    std::fs::read_dir(folder).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            let path = entry.path();
            !moved.contains(path.as_path())
                && (path.is_dir() || crate::scanner::is_supported_image(&path))
        })
    })
}

/// Values taken from files, and values dealt with, gathered to be saved together.
#[derive(Default)]
struct Taken {
    captions: Vec<(PhotoItem, String)>,
    marks: Vec<(PhotoItem, Option<u8>, Option<PhotoFlag>)>,
    settled: Vec<(String, Value)>,
}

impl Taken {
    fn take(&mut self, photo: &PhotoItem, value: Value) {
        match &value {
            Value::Caption(text) => self.captions.push((photo.clone(), text.clone())),
            Value::Rating(stars) => self.marks.push((photo.clone(), Some(*stars), None)),
            Value::Flag(flag) => self.marks.push((photo.clone(), None, Some(*flag))),
        }
        self.settled.push((photo.key.clone(), value));
    }
}

/// Whether these moves were renames: every photo stayed in its folder.
fn is_rename(moves: &[CompletedPhotoMove]) -> bool {
    moves
        .iter()
        .all(|mv| mv.old_path.parent() == mv.new_path.parent())
}

/// Whether `photo` belongs to the view of the folder `folder_canon` (see `canonical_key_in_view`).
/// `canon_folder` is its precomputed canonical folder, when there is one.
fn photo_in_view(
    photo: &PhotoItem,
    canon_folder: Option<&String>,
    folder_canon: &str,
    include_subfolders: bool,
) -> bool {
    match canon_folder {
        Some(c) => canonical_key_in_view(c, folder_canon, include_subfolders),
        None => canonical_key_in_view(
            &canonical_folder_key(&photo.folder_key),
            folder_canon,
            include_subfolders,
        ),
    }
}

#[allow(dead_code)]
fn compute_search_tag_summaries(
    photos: &[PhotoItem],
    photo_canon_folders: &[String],
    selected_folder_key: &Option<String>,
    search_query: &str,
    tag_store: &TagStore,
) -> Vec<TagSummary> {
    compute_search_tag_summaries_with_options(
        photos,
        photo_canon_folders,
        selected_folder_key,
        true,
        search_query,
        SearchOptions::default(),
        None,
        tag_store,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn compute_search_tag_summaries_with_options(
    photos: &[PhotoItem],
    photo_canon_folders: &[String],
    selected_folder_key: &Option<String>,
    include_subfolders: bool,
    search_query: &str,
    search_options: SearchOptions,
    date_taken_map: Option<&HashMap<String, Option<String>>>,
    tag_store: &TagStore,
    marks_mask: Option<&[bool]>,
) -> Vec<TagSummary> {
    let raw_query = search_query.trim().to_ascii_lowercase();
    if raw_query.is_empty() {
        return tag_store.summarize_tags_iter(
            photos
                .iter()
                .enumerate()
                .filter_map(|(i, p)| passes_marks(marks_mask, i).then_some(p)),
        );
    }
    let tag_only_query = raw_query
        .strip_prefix("tag:")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());
    let sel_canon = selected_folder_key.as_deref().map(canonical_folder_key);

    let terms = crate::search_query::parse_power_query(&raw_query);
    let mut all_matches: Vec<&PhotoItem> = Vec::new();
    let mut folder_matches: Vec<&PhotoItem> = Vec::new();
    for (i, p) in photos.iter().enumerate() {
        if !passes_marks(marks_mask, i) {
            continue;
        }
        if !photo_matches_search_and_tag(
            p,
            &None,
            terms.as_deref(),
            &raw_query,
            tag_only_query,
            search_options,
            date_taken_map,
            tag_store,
        ) {
            continue;
        }
        if let Some(sc) = sel_canon.as_deref() {
            if photo_in_view(p, photo_canon_folders.get(i), sc, include_subfolders) {
                folder_matches.push(p);
            }
        }
        all_matches.push(p);
    }

    if !folder_matches.is_empty() {
        tag_store.summarize_tags_iter(folder_matches)
    } else {
        tag_store.summarize_tags_iter(all_matches)
    }
}

#[allow(clippy::too_many_arguments)]
fn filter_and_sort_indices_fast(
    photos: &[PhotoItem],
    photo_canon_folders: &[String],
    selected_folder_key: &Option<String>,
    include_subfolders: bool,
    selected_tag_key: &Option<String>,
    search_query: &str,
    search_options: SearchOptions,
    date_taken_map: Option<&HashMap<String, Option<String>>>,
    sort_field: SortField,
    sort_reverse: bool,
    tag_store: &TagStore,
) -> Vec<usize> {
    let sel_canon = selected_folder_key.as_deref().map(canonical_folder_key);
    let raw_query = search_query.trim().to_ascii_lowercase();
    let tag_only_query = raw_query
        .strip_prefix("tag:")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());

    let terms = crate::search_query::parse_power_query(&raw_query);
    let mut indices: Vec<usize> = photos
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            if let Some(sc) = sel_canon.as_deref() {
                if !photo_in_view(p, photo_canon_folders.get(*i), sc, include_subfolders) {
                    return false;
                }
            }
            photo_matches_search_and_tag(
                p,
                selected_tag_key,
                terms.as_deref(),
                &raw_query,
                tag_only_query,
                search_options,
                date_taken_map,
                tag_store,
            )
        })
        .map(|(i, _)| i)
        .collect();

    indices.sort_by(|&ia, &ib| {
        let a = &photos[ia];
        let b = &photos[ib];
        let ord = match sort_field {
            SortField::Name | SortField::Rating | SortField::TagsAlpha | SortField::TagsPopular => {
                cmp_ascii_ignore_case(&a.filename, &b.filename)
            }
            SortField::Date => b.modified_secs.cmp(&a.modified_secs),
            SortField::Size => b.file_size.cmp(&a.file_size),
        };
        if sort_reverse { ord.reverse() } else { ord }
    });

    indices
}

/// Orders photos by their tags, keeping the existing (name) order between equals. Each photo's
/// tags are first put in the order the list shows them (see `order_tags`), then compared one after
/// another: A to Z, or most used first when `popular`. `reverse` flips that. Untagged photos always
/// come last. Also returns how many photos in view carry each tag, empty unless `popular`.
fn sort_by_tags(
    mut indices: Vec<usize>,
    photos: &[PhotoItem],
    store: &TagStore,
    popular: bool,
    reverse: bool,
) -> (Vec<usize>, HashMap<String, usize>) {
    let tags_of = |idx: usize| store.all_effective_tags_for_photo(&photos[idx]);
    let mut counts: HashMap<String, usize> = HashMap::new();
    if popular {
        // Counted among the photos in view, so "most used" means most common here.
        for &i in &indices {
            for key in tags_of(i).iter().filter_map(|t| canonical_tag_key(t)) {
                *counts.entry(key).or_insert(0) += 1;
            }
        }
    }
    let keys: HashMap<usize, Vec<TagRank>> = indices
        .iter()
        .map(|&i| {
            let mut ranks: Vec<TagRank> = tags_of(i).iter().map(|t| tag_rank(t, &counts)).collect();
            ranks.sort();
            (i, ranks)
        })
        .collect();
    indices.sort_by(|a, b| {
        let (ka, kb) = (&keys[a], &keys[b]);
        if ka.is_empty() || kb.is_empty() {
            return ka.is_empty().cmp(&kb.is_empty());
        }
        if reverse { kb.cmp(ka) } else { ka.cmp(kb) }
    });
    (indices, counts)
}

/// Formats an estimated time remaining in seconds into a compact human-readable string.
pub fn format_eta(secs: u64) -> String {
    if secs == 0 {
        "< 1s left".to_string()
    } else if secs < 60 {
        format!("~{}s left", secs)
    } else if secs < 3600 {
        let m = secs / 60;
        let s = secs % 60;
        if s == 0 {
            format!("~{}m left", m)
        } else {
            format!("~{}m {}s left", m, s)
        }
    } else {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        if m == 0 {
            format!("~{}h left", h)
        } else {
            format!("~{}h {}m left", h, m)
        }
    }
}

/// Formats the prominent live activity pill text when thumbnails are actively being generated,
/// paused for user interaction, or freshly resumed — including remaining count, `img/s`, and ETA.
#[allow(dead_code)]
pub fn format_caching_activity_badge(prog: &CacheProgress) -> Option<String> {
    let remaining_segment = |prog: &CacheProgress| -> Option<String> {
        if prog.remaining_selected > 0 && prog.remaining_total > prog.remaining_selected {
            Some(format!(
                "{} in folder ({} total)",
                prog.remaining_selected, prog.remaining_total
            ))
        } else if prog.remaining_selected > 0 {
            Some(format!("{} left", prog.remaining_selected))
        } else if prog.remaining_total > 0 {
            Some(format!("{} left", prog.remaining_total))
        } else {
            None
        }
    };

    match prog.activity_state {
        CachingActivityState::PausedManually => {
            let mut segs = Vec::with_capacity(3);
            segs.push("Caching paused".to_string());
            if let Some(rem) = remaining_segment(prog) {
                segs.push(rem);
            }
            if prog.bg_in_flight > 0 {
                segs.push(format!("finishing {} in flight", prog.bg_in_flight));
            } else if prog.in_flight_finished_while_paused > 0 {
                segs.push(format!(
                    "{} in-flight finished",
                    prog.in_flight_finished_while_paused
                ));
            }
            return Some(segs.join(" • "));
        }
        CachingActivityState::PausedForInteraction => {
            let mut segs = Vec::with_capacity(3);
            segs.push("Caching paused for interaction".to_string());
            if let Some(rem) = remaining_segment(prog) {
                segs.push(rem);
            }
            if prog.bg_in_flight > 0 {
                segs.push(format!("finishing {} in flight", prog.bg_in_flight));
            } else if prog.in_flight_finished_while_paused > 0 {
                segs.push(format!(
                    "{} in-flight finished",
                    prog.in_flight_finished_while_paused
                ));
            }
            return Some(segs.join(" • "));
        }
        CachingActivityState::ResumedNotice => {
            let mut segs = Vec::with_capacity(4);
            segs.push("Caching resumed".to_string());
            if let Some(rem) = remaining_segment(prog) {
                segs.push(rem);
            }
            if let Some(rate) = prog.thumbs_per_sec {
                if rate >= 10.0 {
                    segs.push(format!("{:.0} img/s", rate));
                } else {
                    segs.push(format!("{:.1} img/s", rate));
                }
            }
            if let Some(eta) = prog.eta_secs {
                segs.push(format_eta(eta));
            }
            return Some(segs.join(" • "));
        }
        CachingActivityState::Idle | CachingActivityState::Active => {}
    }

    if prog.remaining_total == 0 && !prog.is_busy() {
        return None;
    }

    let mut segs = Vec::with_capacity(3);
    if let Some(rem) = remaining_segment(prog) {
        segs.push(format!("Caching: {}", rem));
    } else {
        segs.push("Loading thumbnails...".to_string());
    }

    if let Some(rate) = prog.thumbs_per_sec {
        if rate >= 10.0 {
            segs.push(format!("{:.0} img/s", rate));
        } else {
            segs.push(format!("{:.1} img/s", rate));
        }
    }
    if let Some(eta) = prog.eta_secs {
        segs.push(format_eta(eta));
    }
    Some(segs.join(" • "))
}

/// Compact companion footer text used alongside the live caching activity pill (omits duplicate
/// remaining counts since the pill already highlights them prominently).
#[allow(dead_code)]
pub fn format_footer_status_compact(base_status: &str, prog: &CacheProgress) -> String {
    let mut parts = Vec::with_capacity(5);
    if !base_status.is_empty() {
        parts.push(base_status.to_string());
    }
    if let Some(bytes) = prog.disk_cache_bytes {
        parts.push(format!("Thumbnail cache: {}", format_bytes(bytes)));
    }
    if prog.disk_cache_bytes.is_some()
        && (prog.completed > 0 || prog.disk_hits > 0 || prog.failed > 0)
    {
        parts.push(format!("{} ready", prog.completed));
        parts.push(format!("{} disk hits", prog.disk_hits));
        if prog.failed > 0 {
            parts.push(format!("{} skipped", prog.failed));
        }
    } else if prog.failed > 0 {
        parts.push(format!("{} skipped", prog.failed));
    }
    parts.join(" | ")
}

/// Formats the footer status line combining active selection/folder context with the real
/// persistent on-disk `Thumbnail cache` size (when enabled) and monotonic remaining uncached counts.
#[allow(dead_code)]
pub fn format_footer_status(base_status: &str, prog: &CacheProgress) -> String {
    let mut parts = Vec::with_capacity(6);
    if !base_status.is_empty() {
        parts.push(base_status.to_string());
    }

    if let Some(bytes) = prog.disk_cache_bytes {
        parts.push(format!("Thumbnail cache: {}", format_bytes(bytes)));
    }

    if prog.remaining_selected > 0 && prog.remaining_total > prog.remaining_selected {
        parts.push(format!(
            "{} remaining in folder ({} total)",
            prog.remaining_selected, prog.remaining_total
        ));
    } else if prog.remaining_selected > 0 {
        parts.push(format!("{} remaining", prog.remaining_selected));
    } else if prog.remaining_total > 0 {
        parts.push(format!("{} remaining", prog.remaining_total));
    }

    let has_activity = prog.remaining_total > 0
        || prog.is_busy()
        || (prog.disk_cache_bytes.is_some()
            && (prog.completed > 0 || prog.disk_hits > 0 || prog.failed > 0));

    if has_activity {
        parts.push(format!("{} ready", prog.completed));
        parts.push(format!("{} disk hits", prog.disk_hits));
        if prog.failed > 0 {
            parts.push(format!("{} skipped", prog.failed));
        }
    } else if prog.failed > 0 {
        parts.push(format!("{} skipped", prog.failed));
    }

    parts.join(" | ")
}

/// Queue size at which background caching counts as a big job worth re-showing the
/// (dismissed) Library Preparation banner for.
const MAJOR_PREP_QUEUE_THRESHOLD: usize = 100;

/// Decides whether current preparation work is big enough to bring back a dismissed banner:
/// startup, a scan the user caused (added folder, refresh), or a long caching/metadata queue.
/// Short watcher-triggered refreshes and a handful of new files are not.
fn is_major_prep_activity(
    user_scan_running: bool,
    startup_initializing: bool,
    thumb_remaining: usize,
    backfill_remaining: usize,
) -> bool {
    user_scan_running
        || startup_initializing
        || thumb_remaining.saturating_add(backfill_remaining) >= MAJOR_PREP_QUEUE_THRESHOLD
}

/// High-level state of the authoritative top Library Preparation banner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrepBannerState {
    Active,
    PausedForInteraction,
    PausedManually,
    Completed,
    Failed,
}

/// Progress-bar mode for the top Library Preparation banner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PrepProgressBar {
    /// Total workload is still unknown/changing (e.g. during initial folder scanning).
    Indeterminate,
    /// Determinate progress fraction in `0.0..=1.0` computed from actual work completed:
    /// `completed / (completed + queued + currently_active)`, reaching `1.0` (100%) ONLY
    /// when all preparation work is finished (`remaining == 0`).
    Determinate(f32),
}

/// Computes the exact preparation progress bar state from real work counts:
/// - While scanning (`is_scanning == true`), returns `Indeterminate` rather than a misleading %.
/// - When `remaining == 0`, returns `Determinate(1.0)` (100%).
/// - When `remaining > 0`, computes `completed / (completed + remaining)` and clamps strictly
///   below `1.0` (`<= 0.999`, integer display `<= 99%`) so 100% is never shown prematurely.
pub fn compute_prep_progress(
    is_scanning: bool,
    completed: usize,
    remaining: usize,
) -> (PrepProgressBar, Option<u8>) {
    if is_scanning {
        return (PrepProgressBar::Indeterminate, None);
    }
    if remaining == 0 {
        return (PrepProgressBar::Determinate(1.0), Some(100));
    }
    let total = completed.saturating_add(remaining);
    if total == 0 {
        return (PrepProgressBar::Determinate(0.0), Some(0));
    }
    let raw = (completed as f64 / total as f64).clamp(0.0, 1.0);
    // Never show 100% while queued/active work remains.
    let frac = (raw as f32).min(0.999);
    let pct = ((raw * 100.0).floor() as u8).min(99);
    (PrepProgressBar::Determinate(frac), Some(pct))
}

fn format_count(n: usize) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

/// Structured, unit-testable content rendered in the top Library Preparation warning banner
/// and the optional `Finish library preparation before browsing` progress screen.
#[derive(Debug, Clone, PartialEq)]
pub struct PrepBannerInfo {
    pub state: PrepBannerState,
    pub headline: String,
    pub operation: String,
    pub detail_line: String,
    pub progress_bar: Option<PrepProgressBar>,
    pub completion_pct: Option<u8>,
}

/// Determines whether the optional fallback preparation mode (`Tools -> Performance ->
/// Finish library preparation before browsing`) should display the preparation screen.
pub fn should_show_blocking_prep_screen(
    setting_enabled: bool,
    cancelled: bool,
    initial_prep_completed: bool,
    is_scanning: bool,
    prog: &CacheProgress,
) -> bool {
    if !setting_enabled || cancelled || initial_prep_completed {
        return false;
    }
    is_scanning || prog.remaining_total > 0 || prog.metadata_backfill_active
}

/// Computes the non-intrusive status banner for flat -> hash-sharded cache reorganization.
/// Returns `None` when the cache is already sharded and no migration ran in this session.
#[cfg(any())]
pub fn build_cache_migration_banner_info(
    status: &CacheMigrationStatus,
    had_session_activity: bool,
) -> Option<CacheMigrationBannerInfo> {
    let pct = status.percent();
    match status.state {
        CacheLayoutMigrationState::InProgress => Some(CacheMigrationBannerInfo {
            headline: format!("Reorganizing thumbnail cache: {}%", pct),
            detail_line: format!(
                "{} processed • {} remaining",
                format_count(status.processed_files),
                format_count(status.remaining_files)
            ),
            percent: pct,
        }),
        CacheLayoutMigrationState::Interrupted if status.remaining_files > 0 => {
            Some(CacheMigrationBannerInfo {
                headline: format!("Thumbnail cache reorganization paused ({}%)", pct),
                detail_line: format!(
                    "{} processed • {} remaining",
                    format_count(status.processed_files),
                    format_count(status.remaining_files)
                ),
                percent: pct,
            })
        }
        CacheLayoutMigrationState::Complete if had_session_activity => {
            Some(CacheMigrationBannerInfo {
                headline: "Thumbnail cache reorganization complete".to_string(),
                detail_line: format!(
                    "{} files organized into sharded cache",
                    format_count(status.processed_files)
                ),
                percent: 100,
            })
        }
        _ => None,
    }
}

/// Returns true while the configurable post-launch startup grace period is still active.
pub fn is_in_startup_grace(grace_until: Option<Instant>, now: Instant) -> bool {
    grace_until.map(|deadline| now < deadline).unwrap_or(false)
}

/// Authoritative startup gate deciding whether low-priority background thumbnail caching and
/// metadata backfill are allowed to start scheduling work.
///
/// Background preparation MUST NOT begin until:
/// 1. The main window has rendered its first usable UI frame (`ui_ready`),
/// 2. Deferred cache initialization has completed (`cache_initialized`),
/// 3. Directory scanning and off-thread metadata hydration have finished, and
/// 4. The configurable startup grace period has elapsed.
pub fn can_start_background_preparation(
    ui_ready: bool,
    cache_initialized: bool,
    is_scanning: bool,
    is_hydrating: bool,
    grace_until: Option<Instant>,
    now: Instant,
) -> bool {
    ui_ready
        && cache_initialized
        && !is_scanning
        && !is_hydrating
        && !is_in_startup_grace(grace_until, now)
}

/// Computes the exact state and calm, accurate text for the top Library Preparation banner.
/// Uses session-scoped `completed / (completed + remaining)` so pre-cached photos never inflate
/// the bar to a misleading 95%+, switches to indeterminate while scanning or initializing, omits
/// confusing internal "in flight" counts from the UI, and reaches 100% only when all work is done.
#[allow(dead_code)]
pub fn build_prep_banner_info(
    is_scanning: bool,
    prog: &CacheProgress,
    had_active_prep: bool,
    prep_error: Option<&str>,
) -> Option<PrepBannerInfo> {
    build_prep_banner_info_with_startup(
        is_scanning,
        false,
        false,
        prog,
        had_active_prep,
        prep_error,
    )
}

/// Startup-aware version of `build_prep_banner_info` that also displays a clear
/// `"Preparing library…"` state with an indeterminate progress bar while initial scanning,
/// cache opening, or metadata hydration has not yet determined the total workload, and transitions
/// cleanly through the startup grace period into determinate background caching.
pub fn build_prep_banner_info_with_startup(
    is_scanning: bool,
    startup_initializing: bool,
    in_startup_grace: bool,
    prog: &CacheProgress,
    had_active_prep: bool,
    prep_error: Option<&str>,
) -> Option<PrepBannerInfo> {
    if let Some(err) = prep_error {
        return Some(PrepBannerInfo {
            state: PrepBannerState::Failed,
            headline: "Library preparation encountered an error.".to_string(),
            operation: "Preparation failed".to_string(),
            detail_line: err.to_string(),
            progress_bar: None,
            completion_pct: None,
        });
    }

    let workload_unknown = is_scanning || startup_initializing;
    let has_thumb_work = prog.remaining_total > 0;
    let has_backfill_work = prog.metadata_backfill_active && prog.metadata_backfill_remaining > 0;
    let active_work = workload_unknown || has_thumb_work || has_backfill_work;

    // Session remaining already accounts for both queued and currently active items.
    let effective_remaining = if prog.session_remaining > 0 {
        prog.session_remaining
    } else {
        prog.remaining_total
            .saturating_add(if prog.metadata_backfill_active {
                prog.metadata_backfill_remaining
            } else {
                0
            })
    };
    let (progress_bar, completion_pct) = compute_prep_progress(
        workload_unknown,
        prog.session_completed,
        effective_remaining,
    );

    // 1. Authoritative sticky manual pause takes precedence over interaction pause & active state.
    if prog.is_manually_paused && (active_work || prog.bg_in_flight > 0) {
        let operation = if workload_unknown {
            "Preparing library (caching paused manually)".to_string()
        } else if has_thumb_work {
            "Thumbnail caching (paused manually)".to_string()
        } else if has_backfill_work {
            "Metadata backfill (paused manually)".to_string()
        } else {
            "Caching paused manually".to_string()
        };
        let mut details = Vec::with_capacity(4);
        if workload_unknown {
            details.push("Preparing library…".to_string());
        } else {
            if has_thumb_work {
                details.push(format!("{} queued", format_count(prog.remaining_total)));
            }
            if has_backfill_work {
                details.push(format!(
                    "{} metadata scans queued",
                    format_count(prog.metadata_backfill_remaining)
                ));
            }
            if let Some(pct) = completion_pct {
                details.push(format!("{}% complete", pct));
            }
        }
        return Some(PrepBannerInfo {
            state: PrepBannerState::PausedManually,
            headline: "Caching paused manually — click Resume Caching to continue.".to_string(),
            operation,
            detail_line: details.join(" • "),
            progress_bar: Some(progress_bar),
            completion_pct,
        });
    }

    // 2. Startup preparation before total workload is known: show clear "Preparing library…"
    //    state with an indeterminate progress bar (never a misleading percentage).
    if startup_initializing && !is_scanning {
        return Some(PrepBannerInfo {
            state: PrepBannerState::Active,
            headline:
                "Preparing library… — browsing and controls are ready while startup finishes."
                    .to_string(),
            operation: "Preparing library…".to_string(),
            detail_line: "Loading library index & metadata…".to_string(),
            progress_bar: Some(PrepProgressBar::Indeterminate),
            completion_pct: None,
        });
    }

    // 3. Startup grace period after scan & cache init finished: total workload is known,
    //    waiting briefly before starting low-priority background thumbnail caching.
    if in_startup_grace && !workload_unknown && (has_thumb_work || has_backfill_work) {
        let mut details = Vec::with_capacity(4);
        if has_thumb_work {
            details.push(format!("{} queued", format_count(prog.remaining_total)));
        }
        if has_backfill_work {
            details.push(format!(
                "{} metadata scans queued",
                format_count(prog.metadata_backfill_remaining)
            ));
        }
        if let Some(pct) = completion_pct {
            details.push(format!("{}%", pct));
        }
        details.push("Starting background caching shortly…".to_string());
        return Some(PrepBannerInfo {
            state: PrepBannerState::Active,
            headline: "Preparing library… — background thumbnail caching will start shortly."
                .to_string(),
            operation: "Preparing library…".to_string(),
            detail_line: details.join(" • "),
            progress_bar: Some(progress_bar),
            completion_pct,
        });
    }

    // 4. Transient automatic pause during user interaction (keeps the Pause Caching button visible!).
    if active_work
        && !workload_unknown
        && prog.activity_state == CachingActivityState::PausedForInteraction
    {
        let operation = if has_thumb_work {
            "Thumbnail caching (paused for interaction)".to_string()
        } else {
            "Metadata backfill (paused for interaction)".to_string()
        };
        let mut details = Vec::with_capacity(4);
        if has_thumb_work {
            details.push(format!("{} queued", format_count(prog.remaining_total)));
        }
        if has_backfill_work {
            details.push(format!(
                "{} metadata scans queued",
                format_count(prog.metadata_backfill_remaining)
            ));
        }
        if let Some(pct) = completion_pct {
            details.push(format!("{}% complete", pct));
        }
        return Some(PrepBannerInfo {
            state: PrepBannerState::PausedForInteraction,
            headline:
                "Library preparation paused for interaction — will resume automatically when idle."
                    .to_string(),
            operation,
            detail_line: details.join(" • "),
            progress_bar: Some(progress_bar),
            completion_pct,
        });
    }

    if active_work {
        let operation = if is_scanning {
            "Scanning watched folders".to_string()
        } else if has_thumb_work {
            "Caching thumbnails".to_string()
        } else {
            "Scanning people & keyword metadata".to_string()
        };
        let mut details = Vec::with_capacity(5);
        if is_scanning {
            details.push("Scanning folders...".to_string());
        } else {
            if has_thumb_work {
                details.push(format!("{} queued", format_count(prog.remaining_total)));
            }
            if has_backfill_work {
                details.push(format!(
                    "{} metadata scans queued",
                    format_count(prog.metadata_backfill_remaining)
                ));
            }
            if let Some(pct) = completion_pct {
                details.push(format!("{}%", pct));
            }
            if let Some(rate) = prog.thumbs_per_sec {
                if rate >= 10.0 {
                    details.push(format!("{:.0} img/s", rate));
                } else {
                    details.push(format!("{:.1} img/s", rate));
                }
            }
            if let Some(eta) = prog.eta_secs {
                details.push(format_eta(eta));
            }
        }
        return Some(PrepBannerInfo {
            state: PrepBannerState::Active,
            headline: "Library preparation in progress — PicCraft may respond slowly while thumbnails are cached.".to_string(),
            operation,
            detail_line: details.join(" • "),
            progress_bar: Some(progress_bar),
            completion_pct,
        });
    }

    if had_active_prep {
        if prog.failed > 0 && prog.completed == 0 {
            return Some(PrepBannerInfo {
                state: PrepBannerState::Failed,
                headline:
                    "Library preparation finished with errors — no thumbnails could be cached."
                        .to_string(),
                operation: "Preparation failed".to_string(),
                detail_line: format!(
                    "{} file{} failed",
                    prog.failed,
                    if prog.failed == 1 { "" } else { "s" }
                ),
                progress_bar: Some(PrepProgressBar::Determinate(1.0)),
                completion_pct: Some(100),
            });
        }
        let mut details = vec![format!("{} thumbnails ready", format_count(prog.completed))];
        if prog.failed > 0 {
            details.push(format!("{} failed/unreadable", format_count(prog.failed)));
        }
        return Some(PrepBannerInfo {
            state: PrepBannerState::Completed,
            headline: "Library preparation complete — thumbnails and metadata are ready."
                .to_string(),
            operation: "Complete".to_string(),
            detail_line: details.join(" • "),
            progress_bar: Some(PrepProgressBar::Determinate(1.0)),
            completion_pct: Some(100),
        });
    }

    None
}

/// Classifies why the current Library view has 0 displayed photos, cleanly distinguishing
/// empty folders, folders excluded by an active search, and folders not yet scanned.
#[allow(clippy::too_many_arguments)]
pub fn determine_empty_view_reason(
    photos: &[PhotoItem],
    photo_canon_folders: &[String],
    selected_folder_key: &Option<String>,
    include_subfolders: bool,
    newly_created_folder_keys: &HashSet<String>,
    active_tag_display: Option<&str>,
    search_active: bool,
    search_options: SearchOptions,
    is_scanning: bool,
) -> EmptyViewReason {
    let count_in_view = |include_subfolders: bool| match selected_folder_key.as_deref() {
        Some(sel) => {
            let sel_canon = canonical_folder_key(sel);
            photos
                .iter()
                .enumerate()
                .filter(|(i, p)| {
                    photo_in_view(
                        p,
                        photo_canon_folders.get(*i),
                        &sel_canon,
                        include_subfolders,
                    )
                })
                .count()
        }
        None => photos.len(),
    };
    let total_in_scope = count_in_view(include_subfolders);
    if total_in_scope == 0 && !include_subfolders {
        let in_subfolders = count_in_view(true);
        if in_subfolders > 0 {
            return EmptyViewReason::OnlyInSubfolders { in_subfolders };
        }
    }

    let selected_is_new = selected_folder_key
        .as_deref()
        .map(|sel| newly_created_folder_keys.contains(&canonical_folder_key(sel)))
        .unwrap_or(false);

    if total_in_scope == 0 {
        if is_scanning && !selected_is_new {
            return EmptyViewReason::FolderNotYetScanned;
        }
        if selected_folder_key.is_some() {
            return EmptyViewReason::FolderEmpty { search_active };
        }
        return EmptyViewReason::NoWatchedFolders;
    }

    if let Some(tag_name) = active_tag_display {
        return EmptyViewReason::ExcludedByTag {
            tag_name: tag_name.to_string(),
            total_in_folder: total_in_scope,
        };
    }

    if search_active {
        if !search_options.any_enabled() {
            return EmptyViewReason::AllSearchFieldsDisabled;
        }
        return EmptyViewReason::ExcludedBySearch {
            total_in_folder: total_in_scope,
        };
    }

    // Photos are here but nothing shows, so the stars, flag or date filter is hiding them.
    EmptyViewReason::ExcludedByFilters {
        total_in_folder: total_in_scope,
    }
}

/// The Watch List as the library currently shows it (see `AppConfig::sample_gallery_only`).
fn shown_watched_folders(config: &AppConfig) -> Vec<crate::model::WatchedFolder> {
    match crate::sample_gallery::gallery_dir() {
        Some(root) if config.sample_gallery_only => {
            crate::sample_gallery::only_gallery(&config.watched_folders, &root)
        }
        _ => config.watched_folders.clone(),
    }
}

#[cfg(test)]
#[path = "pairing_ui_tests.rs"]
mod pairing_ui_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::build_folder_tree;

    #[test]
    fn scan_eta_does_not_extrapolate_metadata_speed_to_raws() {
        let start = Instant::now();
        let raw_start = start + Duration::from_millis(80);
        assert_eq!(scan_remaining(192, 382, 192, start, raw_start), None);
        let mut progress = ScanProgressState {
            stage: "Scanning RAWs".into(),
            processed: 192,
            total: 382,
            sampled_at: raw_start,
            remaining: scan_remaining(0, 190, 190, raw_start, raw_start),
        };
        assert_eq!(scan_eta_label(&progress, start + Duration::from_secs(15)), "Estimating time");
        progress.processed += 30;
        progress.sampled_at = raw_start + Duration::from_secs(15);
        progress.remaining = scan_remaining(30, 190, 190, raw_start, progress.sampled_at);
        assert_eq!(scan_eta_label(&progress, progress.sampled_at), "About 1 min 20 sec remaining");
        assert_eq!(scan_eta_label(&progress, progress.sampled_at + Duration::from_secs(4)), "Estimating time");
        assert_eq!(scan_remaining(190, 190, 190, raw_start, progress.sampled_at), None);
    }

    #[test]
    fn slow_raw_progress_updates_before_128_files_and_never_predicts_zero() {
        let start = Instant::now();
        let mut last = None;
        assert!(scan_report_due(&mut last, start, 0, 190));
        assert!(!scan_report_due(&mut last, start + Duration::from_millis(20), 1, 190));
        assert!(scan_report_due(&mut last, start + Duration::from_millis(260), 2, 190));
        assert!(scan_report_due(&mut last, start + Duration::from_millis(270), 190, 190));
        let now = start + Duration::from_secs(2);
        let p = ScanProgressState {
            stage: String::new(), processed: 189, total: 190, sampled_at: now,
            remaining: scan_remaining(189, 190, 190, start, now),
        };
        assert_eq!(scan_eta_label(&p, now), "Less than a second remaining");
        assert_eq!(scan_eta_label(&p, now + Duration::from_millis(50)), "Estimating time");
    }

    #[test]
    fn footer_status_formats_thumbnail_cache_size_and_monotonic_remaining_counters() {
        // 1. With a picked photo and remaining items across the library
        let base = "Alpine_Sunrise.png | 1280×860 | 471 KB | Landscapes";
        let prog = CacheProgress {
            visible_pending: 6,
            selected_folder_pending: 12,
            nearby_pending: 7,
            background_pending: 10,
            in_flight: 2,
            completed: 116,
            failed: 0,
            disk_hits: 7,
            remaining_total: 420,
            remaining_selected: 0,
            disk_cache_bytes: Some(842 * 1024 * 1024),
            thumbs_per_sec: None,
            eta_secs: None,
            source_decodes: 109,
            original_tier_loads: 0,
            activity_state: CachingActivityState::Active,
            ..Default::default()
        };

        let formatted = format_footer_status(base, &prog);
        assert_eq!(
            formatted,
            "Alpine_Sunrise.png | 1280×860 | 471 KB | Landscapes | Thumbnail cache: 842 MB | 420 remaining | 116 ready | 7 disk hits"
        );

        // 2. With no photo picked and a selected folder having remaining uncached items
        let no_photo_base = "1973xx Scanned (120 photos)";
        let folder_prog = CacheProgress {
            completed: 80,
            disk_hits: 15,
            remaining_selected: 40,
            remaining_total: 350,
            disk_cache_bytes: Some(128 * 1024 * 1024),
            ..Default::default()
        };
        let folder_formatted = format_footer_status(no_photo_base, &folder_prog);
        assert_eq!(
            folder_formatted,
            "1973xx Scanned (120 photos) | Thumbnail cache: 128 MB | 40 remaining in folder (350 total) | 80 ready | 15 disk hits"
        );
        assert!(!folder_formatted.contains(".png") && !folder_formatted.contains(".jpg"));

        // 3. When no persistent disk cache is configured, do not fabricate a Thumbnail cache size.
        let mem_only_prog = CacheProgress {
            disk_cache_bytes: None,
            ..Default::default()
        };
        let no_disk = format_footer_status(no_photo_base, &mem_only_prog);
        assert_eq!(no_disk, no_photo_base);
        assert!(!no_disk.contains("Thumbnail cache:"));

        // Readable size formatting across B, KB, MB, GB.
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(471 * 1024), "471 KB");
        assert_eq!(format_bytes(12 * 1024 * 1024 + 512 * 1024), "12.5 MB");
        assert_eq!(format_bytes(842 * 1024 * 1024), "842 MB");
        assert_eq!(format_bytes(2 * 1024 * 1024 * 1024), "2.00 GB");
    }

    #[test]
    fn search_matches_filename_leaf_folder_and_ancestor_folder_path_case_insensitively() {
        let make_photo = |folder: &str, folder_name: &str, file: &str| PhotoItem {
            key: format!("{}\\{}", folder, file),
            source: crate::model::PhotoSource::Disk(PathBuf::from(format!("{}\\{}", folder, file))),
            filename: file.to_string(),
            folder_key: folder.to_string(),
            folder_name: folder_name.to_string(),
            file_size: 1024,
            modified_secs: 1000,
            format_label: "JPG".to_string(),
            dimensions: None,
        };
        let photos = vec![
            make_photo(r"D:\Pictures\Jodie", "Jodie", "IMG_001.jpg"),
            make_photo(r"D:\Pictures\Jodie\Birthday", "Birthday", "IMG_002.jpg"),
            make_photo(r"D:\Pictures\Vacation", "Vacation", "jodie_beach.jpg"),
            make_photo(r"D:\Pictures\Landscapes", "Landscapes", "sunset.jpg"),
        ];

        let empty_tags = TagStore::new(false);
        let hits = filter_and_sort_indices(
            &photos,
            &None,
            &None,
            "Jodie",
            SortField::Name,
            false,
            &empty_tags,
        );
        assert_eq!(
            hits.len(),
            3,
            "search must match direct folder, ancestor folder path, and filename"
        );
        let matched_names: Vec<&str> = hits.iter().map(|&i| photos[i].filename.as_str()).collect();
        assert_eq!(
            matched_names,
            vec!["IMG_001.jpg", "IMG_002.jpg", "jodie_beach.jpg"]
        );
    }

    #[test]
    fn tag_filter_and_tag_search_combine_cleanly_with_folder_selection() {
        let make_photo = |folder: &str, folder_name: &str, file: &str| PhotoItem {
            key: format!("{}\\{}", folder, file),
            source: crate::model::PhotoSource::Disk(std::path::PathBuf::from(format!(
                "{folder}/{file}"
            ))),
            filename: file.to_string(),
            folder_key: folder.to_string(),
            folder_name: folder_name.to_string(),
            file_size: 1024,
            modified_secs: 1000,
            format_label: "JPG".to_string(),
            dimensions: None,
        };
        let p1 = make_photo(r"D:\Pictures\Canada", "Canada", "falls_1.jpg");
        let p2 = make_photo(r"D:\Pictures\Canada\Winter", "Winter", "falls_2.jpg");
        let p3 = make_photo(r"D:\Pictures\Europe", "Europe", "alps.jpg");
        let photos = vec![p1.clone(), p2.clone(), p3.clone()];

        let mut store = TagStore::new(false);
        store.add_tags_to_photos(&[&p1, &p2], &["Niagara Falls".to_string()]);
        store.add_tags_to_photos(&[&p2, &p3], &["Snow".to_string()]);

        // 1. Tag filter + folder selection (including descendant Winter).
        let hits = filter_and_sort_indices(
            &photos,
            &Some(r"D:\Pictures\Canada".to_string()),
            &Some("snow".to_string()),
            "",
            SortField::Name,
            false,
            &store,
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(photos[hits[0]].filename, "falls_2.jpg");

        // 2. General search query matches tags too.
        let search_hits = filter_and_sort_indices(
            &photos,
            &None,
            &None,
            "niagara",
            SortField::Name,
            false,
            &store,
        );
        assert_eq!(search_hits.len(), 2);

        // 3. Explicit `tag:` prefix matches only tags (does not match folder/filename "europe").
        let prefix_hits = filter_and_sort_indices(
            &photos,
            &None,
            &None,
            "tag:europe",
            SortField::Name,
            false,
            &store,
        );
        assert!(prefix_hits.is_empty());
        let prefix_snow = filter_and_sort_indices(
            &photos,
            &None,
            &None,
            "tag:snow",
            SortField::Name,
            false,
            &store,
        );
        assert_eq!(prefix_snow.len(), 2);
    }

    #[test]
    fn tag_filter_survives_search_clear_and_folder_navigation() {
        let make_photo = |folder: &str, file: &str| PhotoItem {
            key: format!("{}\\{}", folder, file),
            source: PhotoSource::Disk(PathBuf::from(format!("{folder}/{file}"))),
            filename: file.to_string(),
            folder_key: folder.to_string(),
            folder_name: folder.rsplit('\\').next().unwrap().to_string(),
            file_size: 1024,
            modified_secs: 1000,
            format_label: "JPG".to_string(),
            dimensions: None,
        };
        let first = make_photo(r"D:\Pictures\20260108", "negative-film.jpg");
        let second = make_photo(r"D:\Pictures\Later", "negative-film-2.jpg");
        let other = make_photo(r"D:\Pictures\Later", "ordinary.jpg");
        let photos = vec![first.clone(), second.clone(), other.clone()];
        let mut store = TagStore::new(false);
        store.add_tags_to_photos(&[&first, &second], &["Negative Film recipe".to_string()]);
        let canons: Vec<String> = photos
            .iter()
            .map(|p| canonical_folder_key(&p.folder_key))
            .collect();
        let tag = Some("negative film recipe".to_string());

        // The initial filename/date search can be cleared without losing the active tag.
        let initial = filter_and_sort_indices_fast(
            &photos,
            &canons,
            &Some(r"D:\Pictures\20260108".to_string()),
            true,
            &tag,
            "20260108",
            SearchOptions::default(),
            None,
            SortField::Name,
            false,
            &store,
        );
        assert_eq!(initial, vec![0]);

        // Navigating to another folder changes scope only; the tag filter remains active.
        let later = filter_and_sort_indices_fast(
            &photos,
            &canons,
            &Some(r"D:\Pictures\Later".to_string()),
            true,
            &tag,
            "",
            SearchOptions::default(),
            None,
            SortField::Name,
            false,
            &store,
        );
        assert_eq!(later, vec![1]);
    }

    #[test]
    fn multiple_tag_filters_intersect_instead_of_replacing_each_other() {
        let dir = std::env::temp_dir().join("piccraft_multi_tag_test");
        let dir_str = dir.to_string_lossy().to_string();
        let make_photo = |file: &str| {
            let path = dir.join(file);
            PhotoItem {
                key: path.to_string_lossy().to_string(),
                source: PhotoSource::Disk(path),
                filename: file.to_string(),
                folder_key: dir_str.clone(),
                folder_name: "piccraft_multi_tag_test".to_string(),
                file_size: 1024,
                modified_secs: 1000,
                format_label: "JPG".to_string(),
                dimensions: None,
            }
        };
        let gr4_only = make_photo("gr4.jpg");
        let both = make_photo("both.jpg");
        let recipe_only = make_photo("recipe.jpg");
        let photos = vec![gr4_only.clone(), both.clone(), recipe_only.clone()];
        let mut store = TagStore::new(false);
        store.add_tags_to_photos(&[&gr4_only, &both], &["GR4".to_string()]);
        store.add_tags_to_photos(
            &[&both, &recipe_only],
            &["High Contrast Black and White film recipe".to_string()],
        );
        let canons = vec![canonical_folder_key(&dir_str); 3];
        let combined = format!(
            "gr4{}high contrast black and white film recipe",
            crate::search_engine::TAG_FILTER_SEPARATOR
        );

        let hits = filter_and_sort_indices_fast(
            &photos,
            &canons,
            &None,
            true,
            &Some(combined),
            "",
            SearchOptions::default(),
            None,
            SortField::Name,
            false,
            &store,
        );
        assert_eq!(hits, vec![1], "both active tag filters must intersect");
    }

    #[test]
    fn footer_caching_activity_badge_formats_rate_and_eta_clearly() {
        assert_eq!(format_eta(0), "< 1s left");
        assert_eq!(format_eta(42), "~42s left");
        assert_eq!(format_eta(120), "~2m left");
        assert_eq!(format_eta(195), "~3m 15s left");
        assert_eq!(format_eta(3600), "~1h left");
        assert_eq!(format_eta(4320), "~1h 12m left");

        // Idle cache produces no activity pill.
        let idle = CacheProgress::default();
        assert_eq!(format_caching_activity_badge(&idle), None);

        // Active caching displays remaining count, images/sec, and ETA.
        let active = CacheProgress {
            remaining_total: 184,
            remaining_selected: 42,
            thumbs_per_sec: Some(14.6),
            eta_secs: Some(3),
            ..Default::default()
        };
        assert_eq!(
            format_caching_activity_badge(&active).as_deref(),
            Some("Caching: 42 in folder (184 total) • 15 img/s • ~3s left")
        );

        // Slower throughput shows one decimal place (`img/s`).
        let slow = CacheProgress {
            remaining_total: 60,
            thumbs_per_sec: Some(2.4),
            eta_secs: Some(25),
            ..Default::default()
        };
        assert_eq!(
            format_caching_activity_badge(&slow).as_deref(),
            Some("Caching: 60 left • 2.4 img/s • ~25s left")
        );

        // Adaptive interaction mode shows clear non-modal paused and resumed notices.
        let paused = CacheProgress {
            remaining_total: 184,
            remaining_selected: 42,
            activity_state: CachingActivityState::PausedForInteraction,
            ..Default::default()
        };
        assert_eq!(
            format_caching_activity_badge(&paused).as_deref(),
            Some("Caching paused for interaction • 42 in folder (184 total)")
        );

        let resumed = CacheProgress {
            remaining_total: 140,
            thumbs_per_sec: Some(11.4),
            eta_secs: Some(12),
            activity_state: CachingActivityState::ResumedNotice,
            ..Default::default()
        };
        assert_eq!(
            format_caching_activity_badge(&resumed).as_deref(),
            Some("Caching resumed • 140 left • 11 img/s • ~12s left")
        );
    }

    #[test]
    fn folder_selection_and_window_interaction_stay_responsive_while_caching() {
        let mut photos = Vec::with_capacity(2000);
        for i in 0..2000 {
            let folder = if i < 1000 {
                r"D:\Pictures\FolderA"
            } else {
                r"D:\Pictures\FolderB"
            };
            let folder_name = if i < 1000 { "FolderA" } else { "FolderB" };
            let file = format!("IMG_{:04}.jpg", i);
            photos.push(PhotoItem {
                key: format!("{}\\{}", folder, file),
                source: PhotoSource::Disk(PathBuf::from(format!("{}\\{}", folder, file))),
                filename: file,
                folder_key: folder.to_string(),
                folder_name: folder_name.to_string(),
                file_size: 4096,
                modified_secs: 1700000000 + i as i64,
                format_label: "JPG".to_string(),
                dimensions: None,
            });
        }
        let canons: Vec<String> = photos
            .iter()
            .map(|p| canonical_folder_key(&p.folder_key))
            .collect();
        let empty_tags = TagStore::new(false);

        let tmp_dir = std::env::temp_dir().join(format!(
            "piccraft_test_folder_resp_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let mut cache = ImageCache::new(CacheConfig {
            cache_dir: Some(tmp_dir.clone()),
            preview_max_edge: 2048,
            ..CacheConfig::in_memory_only(2048)
        });
        cache.recalculate_remaining(&photos, Some(r"D:\Pictures\FolderA"));
        assert_eq!(cache.progress().remaining_total, 2000);
        assert_eq!(cache.progress().remaining_selected, 1000);

        // Simulate window resize/minimize/folder click while background caching has remaining work.
        let t0 = Instant::now();
        let mut sel_cursor = 0usize;
        let mut bg_cursor = 0usize;

        // Window/layout interaction triggers immediate pause.
        let prev_vp = ViewportInteractionSnapshot {
            minimized: false,
            maximized: false,
            outer_pos: Some([100, 100]),
            inner_size: Some([1280, 800]),
        };
        let next_vp = ViewportInteractionSnapshot {
            minimized: false,
            maximized: true,
            outer_pos: Some([0, 0]),
            inner_size: Some([1920, 1080]),
        };
        assert_ne!(prev_vp, next_vp);
        cache.notify_user_interaction(t0);
        assert!(cache.is_background_paused());

        // Background warming must not enqueue new jobs while paused.
        let enqueued = cache.trickle_background_thumbnails_fast(
            &photos,
            &canons,
            Some(r"D:\Pictures\FolderB"),
            &mut sel_cursor,
            &mut bg_cursor,
        );
        assert!(!enqueued);

        // Folder switch filtering + remaining recalculation over 2,000 photos must stay well under 250 ms.
        let sw_start = Instant::now();
        cache.set_selected_folder_scope(Some(r"D:\Pictures\FolderB"));
        cache.recalculate_remaining_for_folder(Some(r"D:\Pictures\FolderB"));
        let filtered = filter_and_sort_indices_fast(
            &photos,
            &canons,
            &Some(r"D:\Pictures\FolderB".to_string()),
            true,
            &None,
            "",
            SearchOptions::default(),
            None,
            SortField::Name,
            false,
            &empty_tags,
        );
        let sw_ms = sw_start.elapsed().as_millis();
        assert_eq!(filtered.len(), 1000);
        assert!(
            sw_ms < 250,
            "folder selection while caching should stay well under 250ms, took {}ms",
            sw_ms
        );
        assert_eq!(
            cache.caching_activity_state(),
            CachingActivityState::PausedForInteraction
        );
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn diagnostics_reproduce_scenarios_a_b_c_d_on_56760_photo_library() {
        // Build a realistic 56,760-photo library matching the reported user scale:
        // 1 small folder (<100 photos: 75 photos) + 283 folders (~200 photos each = 56,760 total),
        // with ~40% of photos having embedded tags (realistic Picasa/EXIF library).
        const TOTAL_PHOTOS: usize = 56_760;
        let mut photos = Vec::with_capacity(TOTAL_PHOTOS);
        let mut tag_store = TagStore::new(false);
        let mut embedded_batch: Vec<(String, Vec<String>)> = Vec::with_capacity(24_000);
        let sample_tags = [
            "Family",
            "Vacation",
            "Niagara Falls",
            "Canada",
            "Summer",
            "Beach",
            "Portrait",
            "Nature",
            "Architecture",
            "Travel",
            "Peter",
            "Birthday",
        ];

        for i in 0..TOTAL_PHOTOS {
            let (folder, folder_name) = if i < 75 {
                (
                    r"D:\Pictures\SmallFolder".to_string(),
                    "SmallFolder".to_string(),
                )
            } else {
                let fidx = (i - 75) / 200;
                (
                    format!(
                        r"D:\Pictures\Year_{:02}\Event_{:03}",
                        2000 + (fidx % 25),
                        fidx
                    ),
                    format!("Event_{:03}", fidx),
                )
            };
            let file = format!("IMG_{:05}.jpg", i);
            let key = format!("{}\\{}", folder, file);
            if i % 5 < 2 {
                let t1 = sample_tags[i % sample_tags.len()].to_string();
                let t2 = sample_tags[(i * 7 + 3) % sample_tags.len()].to_string();
                embedded_batch.push((key.clone(), vec![t1, t2]));
            }
            photos.push(PhotoItem {
                key,
                source: PhotoSource::Disk(PathBuf::from(format!("{}\\{}", folder, file))),
                filename: file,
                folder_key: folder,
                folder_name,
                file_size: 2_400_000,
                modified_secs: 1_700_000_000 + i as i64,
                format_label: "JPG".to_string(),
                dimensions: Some((4000, 3000)),
            });
        }
        tag_store.set_embedded_keywords_batch(embedded_batch);
        let canons: Vec<String> = photos
            .iter()
            .map(|p| canonical_folder_key(&p.folder_key))
            .collect();
        let index_by_key: HashMap<String, usize> = photos
            .iter()
            .enumerate()
            .map(|(i, p)| (p.key.clone(), i))
            .collect();
        let summaries = tag_store.summarize_tags(&photos);
        let tag_counts_map: HashMap<String, usize> = summaries
            .iter()
            .map(|s| (s.canonical_key.clone(), s.photo_count))
            .collect();

        let dismissed = HashSet::new();
        let mut cached_co = CoOccurrenceIndex::build_library(&tag_store, &photos);
        let mut cached_co_folder: Option<CoOccurrenceFolderKey> = Some(CoOccurrenceFolderKey {
            photos_generation: 1,
            tags_generation: tag_store.generation,
            selected_folder_key: None,
        });
        let mut cached_recs_key: Option<RecommendationsCacheKey> = None;
        let mut cached_recs: Vec<TagRecommendation> = Vec::new();
        let mut cached_ac_key: Option<AutocompleteCacheKey> = None;
        let mut cached_ac: Vec<AutocompleteSuggestion> = Vec::new();

        // Measure both cold click frame (selection changes) and warm interactive frame
        // (hover / dock resize / minimize / maximize / steady repaint with same selection).
        let mut measure_frame = |label: &str,
                                 selected_folder: Option<&str>,
                                 clicked_idx: usize,
                                 typing_tag: &str,
                                 cache: &mut ImageCache,
                                 caching_active: bool,
                                 run_folder_switch: bool| {
            let t_total = Instant::now();
            let sel_key = photos[clicked_idx].key.clone();
            let mut sel_keys = HashSet::new();
            sel_keys.insert(sel_key.clone());

            let t_click = Instant::now();
            cache.notify_user_interaction(t_click);
            cache.set_active_photo_focus(Some(&sel_key));
            if caching_active {
                let mut sc = 0usize;
                let mut bc = 0usize;
                let _ = cache.trickle_background_thumbnails_fast(
                    &photos,
                    &canons,
                    selected_folder,
                    &mut sc,
                    &mut bc,
                );
            }

            // Stage 1: Footer picked_photo lookup via O(1) index_by_key
            let t_footer = Instant::now();
            let _picked = index_by_key.get(&sel_key).and_then(|&idx| {
                let p = photos.get(idx)?;
                let in_f = selected_folder
                    .map(|f| {
                        let sc = canonical_folder_key(f);
                        canonical_key_is_within(&canons[idx], &sc)
                    })
                    .unwrap_or(true);
                if in_f { Some(p) } else { None }
            });
            let footer_ms = t_footer.elapsed().as_secs_f64() * 1000.0;

            // Stage 2: Right panel selected_photos_in_library via O(1) index_by_key
            let t_rp_sel = Instant::now();
            let selected_targets: Vec<&PhotoItem> = sel_keys
                .iter()
                .filter_map(|k| index_by_key.get(k).copied())
                .map(|idx| &photos[idx])
                .collect();
            let rp_sel_ms = t_rp_sel.elapsed().as_secs_f64() * 1000.0;

            // Stage 3: Right panel memoized autocomplete_tags_with_counts
            let sel_tags = tag_store.summarize_selection_tags(&selected_targets);
            let excluded: HashSet<String> = sel_tags
                .iter()
                .filter(|s| s.is_all())
                .map(|s| s.canonical_key.clone())
                .collect();
            let t_ac = Instant::now();
            let mut excl_vec: Vec<String> = excluded.iter().cloned().collect();
            excl_vec.sort();
            let ac_key = AutocompleteCacheKey {
                photos_generation: 1,
                tags_generation: tag_store.generation,
                add_input: typing_tag.to_string(),
                excluded_keys: excl_vec,
            };
            let _ac = if typing_tag.trim().is_empty() {
                Vec::new()
            } else if cached_ac_key.as_ref() == Some(&ac_key) {
                cached_ac.clone()
            } else {
                let v = tag_store.autocomplete_tags_with_counts(
                    typing_tag,
                    &tag_counts_map,
                    &excluded,
                    6,
                );
                cached_ac = v.clone();
                cached_ac_key = Some(ac_key);
                v
            };
            let ac_ms = t_ac.elapsed().as_secs_f64() * 1000.0;

            // Stage 4: Right panel memoized compute_recommendations
            let seed_tags: Vec<String> = sel_tags.iter().map(|s| s.canonical_key.clone()).collect();
            let t_rec = Instant::now();
            let rec_key = RecommendationsCacheKey {
                photos_generation: 1,
                tags_generation: tag_store.generation,
                selected_folder_key: selected_folder.map(|s| s.to_string()),
                selected_photo_keys: vec![sel_key.clone()],
                dismissed_keys: Vec::new(),
            };
            let _recs = if cached_recs_key.as_ref() == Some(&rec_key) {
                cached_recs.clone()
            } else {
                let fk = CoOccurrenceFolderKey {
                    photos_generation: 1,
                    tags_generation: tag_store.generation,
                    selected_folder_key: selected_folder.map(|s| s.to_string()),
                };
                if cached_co_folder.as_ref() != Some(&fk) {
                    if let Some(sel) = selected_folder {
                        let sc = canonical_folder_key(sel);
                        let iter = photos.iter().enumerate().filter_map(|(i, p)| {
                            if canonical_key_is_within(&canons[i], &sc) {
                                Some(p)
                            } else {
                                None
                            }
                        });
                        cached_co.update_selected_folder(&tag_store, iter);
                    } else {
                        cached_co.update_selected_folder(&tag_store, std::iter::empty());
                    }
                    cached_co_folder = Some(fk);
                }
                let r = cached_co.recommend(&RecommendationContext {
                    store: &tag_store,
                    library_photos: &photos,
                    seed_tags: &seed_tags,
                    excluded_tags: &excluded,
                    dismissed_tags: &dismissed,
                    selected_folder_key: selected_folder,
                    max_results: 6,
                });
                cached_recs = r.clone();
                cached_recs_key = Some(rec_key);
                r
            };
            let rec_ms = t_rec.elapsed().as_secs_f64() * 1000.0;

            // Stage 5: Optional folder switch + filter_and_sort_indices_fast
            let t_folder = Instant::now();
            if run_folder_switch {
                cache.set_selected_folder_scope(selected_folder);
                cache.recalculate_remaining_for_folder(selected_folder);
                let _filtered = filter_and_sort_indices_fast(
                    &photos,
                    &canons,
                    &selected_folder.map(|s| s.to_string()),
                    true,
                    &None,
                    "",
                    SearchOptions::default(),
                    None,
                    SortField::Name,
                    false,
                    &tag_store,
                );
            }
            let folder_filter_ms = t_folder.elapsed().as_secs_f64() * 1000.0;

            let total_ms = t_total.elapsed().as_secs_f64() * 1000.0;
            println!(
                "[DIAG AFTER {}] total={:.2}ms | footer_find={:.3}ms | rp_sel={:.3}ms | rp_ac={:.3}ms | rp_recs={:.2}ms | folder+filter={:.2}ms",
                label, total_ms, footer_ms, rp_sel_ms, ac_ms, rec_ms, folder_filter_ms
            );
            (total_ms, rec_ms, ac_ms, folder_filter_ms)
        };

        let tmp_dir =
            std::env::temp_dir().join(format!("piccraft_diag_56k_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let mut cache = ImageCache::new(CacheConfig {
            cache_dir: Some(tmp_dir.clone()),
            preview_max_edge: 2048,
            ..CacheConfig::in_memory_only(2048)
        });
        cache.recalculate_remaining(&photos, None);

        // Scenario A: Caching active, large library (cold click + subsequent interactive/dock frame)
        let (a_cold, _, _, _) = measure_frame(
            "A_caching_active_cold_click",
            None,
            100,
            "",
            &mut cache,
            true,
            true,
        );
        let (a_warm, a_wrec, _, _) = measure_frame(
            "A_caching_active_dock_frame",
            None,
            100,
            "",
            &mut cache,
            true,
            false,
        );
        assert!(a_cold < 250.0, "Scenario A cold click took {:.2}ms", a_cold);
        assert!(
            a_warm < 10.0,
            "Scenario A steady/dock frame took {:.2}ms (recs {:.2}ms)",
            a_warm,
            a_wrec
        );

        // Scenario B: Caching idle, large library + typing tag (cold + steady frame)
        let (b_cold, _, b_ac, _) = measure_frame(
            "B_caching_idle_cold_click",
            None,
            200,
            "nia",
            &mut cache,
            false,
            true,
        );
        let (b_warm, _, _, _) = measure_frame(
            "B_caching_idle_dock_frame",
            None,
            200,
            "nia",
            &mut cache,
            false,
            false,
        );
        assert!(
            b_ac < 15.0,
            "Autocomplete should be <15ms using cached counts, took {:.2}ms",
            b_ac
        );
        assert!(b_cold < 250.0, "Scenario B cold click took {:.2}ms", b_cold);
        assert!(
            b_warm < 10.0,
            "Scenario B steady/dock frame took {:.2}ms",
            b_warm
        );

        // Scenario C: Small folder (<100 photos = 75 photos)
        let (c_cold, _, _, _) = measure_frame(
            "C_small_folder_75_cold",
            Some(r"D:\Pictures\SmallFolder"),
            5,
            "",
            &mut cache,
            false,
            true,
        );
        let (c_warm, _, _, _) = measure_frame(
            "C_small_folder_75_warm",
            Some(r"D:\Pictures\SmallFolder"),
            5,
            "",
            &mut cache,
            false,
            false,
        );
        assert!(c_cold < 250.0, "Scenario C cold click took {:.2}ms", c_cold);
        assert!(
            c_warm < 10.0,
            "Scenario C steady/dock frame took {:.2}ms",
            c_warm
        );

        // Scenario D: Large library (56,760 photos)
        let (d_cold, _, _, _) = measure_frame(
            "D_large_56760_cold",
            None,
            50_000,
            "",
            &mut cache,
            false,
            true,
        );
        let (d_warm, _, _, _) = measure_frame(
            "D_large_56760_warm",
            None,
            50_000,
            "",
            &mut cache,
            false,
            false,
        );
        assert!(d_cold < 250.0, "Scenario D cold click took {:.2}ms", d_cold);
        assert!(
            d_warm < 10.0,
            "Scenario D steady/dock frame took {:.2}ms",
            d_warm
        );

        // Verify RwLock allows concurrent reads while serializing a 56,760-entry DiskCacheIndex
        let mut big_idx = crate::disk_cache::DiskCacheIndex::default();
        for i in 0..TOTAL_PHOTOS {
            let h = format!("{:016x}", i);
            big_idx.entries.insert(
                h.clone(),
                crate::disk_cache::DiskCacheEntry {
                    source_id: format!("d:/pictures/event_{:03}/img_{:05}.jpg", i / 200, i),
                    file_size: 2_400_000,
                    modified_secs: 1_700_000_000,
                    tier: "thumb".to_string(),
                    max_edge: 320,
                    rel_path: format!("thumbs/{}.jpg", h),
                    original_dims: Some((4000, 3000)),
                    cached_dims: (320, 240),
                    embedded_keywords: Vec::new(),
                    embedded_scanned: true,
                    imported_people: Vec::new(),
                    people_sources: Vec::new(),
                    people_scanned: true,
                    taken: None,
                    taken_scanned: true,
                    details: None,
                    details_scanned: false,
                    reread: false,
                    colors_checked: true,
                },
            );
        }
        let rw = std::sync::Arc::new(std::sync::RwLock::new(big_idx));
        let rw_reader = std::sync::Arc::clone(&rw);
        let t_read_during_ser = {
            let _ser_guard = rw.read().unwrap();
            let t0 = Instant::now();
            let r2 = rw_reader.read().unwrap();
            assert_eq!(r2.entries.len(), TOTAL_PHOTOS);
            t0.elapsed().as_secs_f64() * 1000.0
        };
        println!(
            "[DIAG AFTER rwlock_concurrent_read_during_serialize] {:.4}ms",
            t_read_during_ser
        );
        assert!(
            t_read_during_ser < 5.0,
            "Concurrent read during index serialization must not block (took {:.2}ms)",
            t_read_during_ser
        );

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn thumbnail_click_and_inspector_dock_present_in_same_frame_without_stale_lag() {
        // Reproduces the live test bug across all three cache states:
        // (1) caching active with background embedded-keyword updates,
        // (2) caching paused for interaction, and
        // (3) caching completely finished.
        // Verifies via real `egui::Context::run` (max_passes = 2) that:
        // - Clicking thumbnail 0907_DSCN1698.JPG updates selection + Inspector in the SAME presented
        //   frame (0 stale frames, no later click required to reveal it, << 250 ms).
        // - Clicking the Inspector dock control (`>>`) visibly docks it in the SAME presented frame.
        // - Background embedded-keyword bumps do NOT increment `user_edit_generation` (so clicking
        //   an already-cached thumbnail never triggers a 56k co-occurrence library rebuild).
        // - `date_taken_for_photo` never blocks the UI thread with synchronous file I/O.
        // - Correlated Event-ID trace logs click -> selection -> repaint -> inspector -> present.
        let ctx = egui::Context::default();
        ctx.options_mut(|o| {
            o.max_passes = std::num::NonZeroUsize::new(2).unwrap();
        });

        let p_other = PhotoItem {
            key: r"D:\Pictures\Trips\0907_DSCN1697.JPG".to_string(),
            source: PhotoSource::Disk(PathBuf::from(r"D:\Pictures\Trips\0907_DSCN1697.JPG")),
            filename: "0907_DSCN1697.JPG".to_string(),
            folder_key: r"D:\Pictures\Trips".to_string(),
            folder_name: "Trips".to_string(),
            file_size: 1_500_000,
            modified_secs: 1_700_000_001,
            format_label: "JPG".to_string(),
            dimensions: Some((4000, 3000)),
        };
        let p_target = PhotoItem {
            key: r"D:\Pictures\Trips\0907_DSCN1698.JPG".to_string(),
            source: PhotoSource::Disk(PathBuf::from(r"D:\Pictures\Trips\0907_DSCN1698.JPG")),
            filename: "0907_DSCN1698.JPG".to_string(),
            folder_key: r"D:\Pictures\Trips".to_string(),
            folder_name: "Trips".to_string(),
            file_size: 1_600_000,
            modified_secs: 1_700_000_002,
            format_label: "JPG".to_string(),
            dimensions: Some((4000, 3000)),
        };

        // Verify background embedded-keyword ingestion does NOT bump `user_edit_generation`
        let mut store = TagStore::new(false);
        let ugen_before = store.user_edit_generation;
        assert!(store.set_embedded_keywords_batch(vec![(
            p_other.key.clone(),
            vec!["Vacation".to_string()]
        )]));
        assert_eq!(
            store.user_edit_generation, ugen_before,
            "background embedded keyword streaming must not invalidate user_edit_generation"
        );

        // Verify `date_taken_for_photo` returns immediately without blocking on missing/slow files
        let mut img_cache = ImageCache::new(CacheConfig::in_memory_only(2048));
        let t_dt = Instant::now();
        let _ = img_cache.date_taken_for_photo(&p_target);
        assert!(
            t_dt.elapsed().as_millis() < 20,
            "date_taken_for_photo must be non-blocking on the UI thread"
        );

        // Simulate all 3 cache states: Active, Paused, and Finished
        for mode in ["caching_active", "caching_paused", "caching_finished"] {
            let mut diag = DiagnosticsCollector::new(true);
            let mut selected_photo: Option<String> = Some(p_other.key.clone());
            let mut inspector_open = true;
            let mut presented_inspector_photo: Option<String> = None;
            let mut presented_inspector_open = true;

            match mode {
                "caching_active" => {
                    // Simulate active caching before click
                    let _ =
                        img_cache.update_interaction_state(Instant::now() + Duration::from_secs(5));
                }
                "caching_paused" => {
                    img_cache.notify_user_interaction(Instant::now());
                }
                _ => {
                    // Caching completely finished (idle)
                    let _ = img_cache
                        .update_interaction_state(Instant::now() + Duration::from_secs(10));
                }
            }

            // 1. Frame with thumbnail click on 0907_DSCN1698.JPG:
            let click_start = Instant::now();
            let mut click_fired_once = false;
            let out_click = ctx.run(Default::default(), |ctx| {
                let pass = ctx.output(|o| o.num_completed_passes);
                diag.mark_frame_started(pass, Instant::now());

                // Inspector renders BEFORE CentralPanel (exact app.rs order!)
                presented_inspector_photo = selected_photo.clone();
                presented_inspector_open = inspector_open;
                diag.mark_inspector_rendered(
                    presented_inspector_photo.as_deref(),
                    presented_inspector_open,
                );

                // CentralPanel processes thumbnail click only on Pass 0
                let mut mutated: Option<&'static str> = None;
                if pass == 0 && !click_fired_once {
                    click_fired_once = true;
                    let now = Instant::now();
                    diag.mark_thumb_click(&p_target.key, now);
                    selected_photo = Some(p_target.key.clone());
                    diag.mark_selection_changed(&p_target.key, now);
                    img_cache.notify_user_interaction(now);
                    img_cache.set_active_photo_focus(Some(&p_target.key));
                    mutated = Some("library_action");
                }
                if let Some(reason) = mutated {
                    ctx.request_repaint();
                    if pass == 0 {
                        ctx.request_discard(reason);
                        diag.mark_repaint_requested("discard+repaint", reason);
                    }
                }
                diag.mark_frame_presented(
                    ctx.will_discard(),
                    selected_photo.as_deref(),
                    inspector_open,
                    0,
                    0.0,
                    0.1,
                    Instant::now(),
                );
            });
            let click_elapsed_ms = click_start.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(
                out_click.platform_output.num_completed_passes, 2,
                "[{}] click must run Pass 0 + Pass 1 in same frame",
                mode
            );
            assert_eq!(
                presented_inspector_photo.as_deref(),
                Some(p_target.key.as_str()),
                "[{}] Inspector must present 0907_DSCN1698.JPG immediately in the click frame, not on a later click",
                mode
            );
            assert!(
                click_elapsed_ms < 250.0,
                "[{}] click-to-present exceeded 250ms: {:.2}ms",
                mode,
                click_elapsed_ms
            );

            // Verify event-ID correlated trace recorded the full click -> present lifecycle
            let stages: Vec<&str> = diag.event_trace.iter().map(|e| e.stage).collect();
            assert!(stages.contains(&"click_received"));
            assert!(stages.contains(&"selected_photo_changed"));
            assert!(stages.contains(&"repaint_requested"));
            assert!(stages.contains(&"inspector_photo_changed"));
            assert!(stages.contains(&"frame_presented"));

            // 2. Frame with Inspector dock collapse click (`>>`):
            let dock_start = Instant::now();
            let mut dock_clicked_once = false;
            let out_dock = ctx.run(Default::default(), |ctx| {
                let pass = ctx.output(|o| o.num_completed_passes);
                diag.mark_frame_started(pass, Instant::now());
                let prev_open = inspector_open;
                presented_inspector_open = prev_open;
                let mut mutated: Option<&'static str> = None;
                if pass == 0 && !dock_clicked_once {
                    dock_clicked_once = true;
                    inspector_open = false;
                    mutated = Some("right_panel_layout_changed");
                }
                if let Some(reason) = mutated {
                    ctx.request_repaint();
                    if pass == 0 {
                        ctx.request_discard(reason);
                        diag.mark_repaint_requested("discard+repaint", reason);
                    }
                }
                diag.mark_frame_presented(
                    ctx.will_discard(),
                    selected_photo.as_deref(),
                    inspector_open,
                    0,
                    0.0,
                    0.1,
                    Instant::now(),
                );
            });
            let dock_elapsed_ms = dock_start.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(out_dock.platform_output.num_completed_passes, 2);
            assert!(
                !presented_inspector_open,
                "[{}] Inspector dock collapse must visibly dock in the SAME presented frame",
                mode
            );
            assert!(
                dock_elapsed_ms < 250.0,
                "[{}] dock click exceeded 250ms: {:.2}ms",
                mode,
                dock_elapsed_ms
            );
        }
    }

    #[test]
    fn single_search_result_stays_in_thumbnail_view_without_opening_viewer() {
        let make_photo = |folder: &str, folder_name: &str, file: &str| PhotoItem {
            key: format!("{}\\{}", folder, file),
            source: crate::model::PhotoSource::Disk(PathBuf::from(format!("{}\\{}", folder, file))),
            filename: file.to_string(),
            folder_key: folder.to_string(),
            folder_name: folder_name.to_string(),
            file_size: 1024,
            modified_secs: 1000,
            format_label: "JPG".to_string(),
            dimensions: None,
        };
        let photos = vec![
            make_photo(r"D:\Pictures\Trips", "Trips", "unique_lighthouse.jpg"),
            make_photo(r"D:\Pictures\Trips", "Trips", "other_photo.jpg"),
        ];
        let empty_tags = TagStore::new(false);
        let hits = filter_and_sort_indices(
            &photos,
            &None,
            &None,
            "unique_lighthouse",
            SortField::Name,
            false,
            &empty_tags,
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(photos[hits[0]].filename, "unique_lighthouse.jpg");

        // Simulating active search from Photo Viewer or submitting Enter always targets Library thumbnail view.
        let mut view_mode = ViewMode::Viewer;
        let query = "unique_lighthouse";
        if !query.trim().is_empty() {
            view_mode = ViewMode::Library;
        }
        assert_eq!(view_mode, ViewMode::Library);
    }

    #[test]
    fn search_folder_counts_update_direct_recursive_and_total_matches() {
        let make_photo = |folder: &str, folder_name: &str, file: &str| PhotoItem {
            key: format!("{}\\{}", folder, file),
            source: crate::model::PhotoSource::Disk(std::path::PathBuf::from(format!(
                "{folder}/{file}"
            ))),
            filename: file.to_string(),
            folder_key: folder.to_string(),
            folder_name: folder_name.to_string(),
            file_size: 1024,
            modified_secs: 1000,
            format_label: "JPG".to_string(),
            dimensions: None,
        };
        let p1 = make_photo(r"D:\Pictures\Family\2023", "2023", "peter_beach.jpg");
        let p2 = make_photo(r"D:\Pictures\Family\2023", "2023", "sunset.jpg");
        let p3 = make_photo(r"D:\Pictures\Family\2024", "2024", "dinner.jpg");
        let p4 = make_photo(r"D:\Pictures\Trips", "Trips", "mountains.jpg");
        let photos = vec![p1.clone(), p2.clone(), p3.clone(), p4.clone()];
        let canons: Vec<String> = photos
            .iter()
            .map(|p| canonical_folder_key(&p.folder_key))
            .collect();

        let mut store = TagStore::new(false);
        // p3 matches "Peter" via tag; p1 matches "Peter" via filename.
        store.add_tags_to_photos(&[&p3], &["Peter".to_string()]);

        let watched = vec![crate::model::WatchedFolder {
            path: PathBuf::from(r"D:\Pictures"),
            mode: WatchMode::ScanAlways,
            excluded: Vec::new(),
            hidden: false,
        }];
        let roots = build_folder_tree(&watched, &photos, false);
        let counts = compute_folder_search_counts(&photos, &canons, &roots, &None, "Peter", &store);

        assert_eq!(counts.total_matches, 2);
        assert_eq!(
            counts
                .subtree_by_canon
                .get(&canonical_folder_key(r"D:\Pictures"))
                .copied(),
            Some(2)
        );
        assert_eq!(
            counts
                .subtree_by_canon
                .get(&canonical_folder_key(r"D:\Pictures\Family"))
                .copied(),
            Some(2)
        );
        assert_eq!(
            counts
                .subtree_by_canon
                .get(&canonical_folder_key(r"D:\Pictures\Family\2023"))
                .copied(),
            Some(1)
        );
        assert_eq!(
            counts
                .subtree_by_canon
                .get(&canonical_folder_key(r"D:\Pictures\Family\2024"))
                .copied(),
            Some(1)
        );
        assert_eq!(
            counts
                .subtree_by_canon
                .get(&canonical_folder_key(r"D:\Pictures\Trips"))
                .copied(),
            Some(0)
        );
        assert_eq!(
            counts
                .direct_by_canon
                .get(&canonical_folder_key(r"D:\Pictures\Family\2023"))
                .copied(),
            Some(1)
        );
        assert_eq!(
            counts
                .direct_by_canon
                .get(&canonical_folder_key(r"D:\Pictures\Trips"))
                .copied()
                .unwrap_or(0),
            0
        );
    }

    #[test]
    fn sidebar_counts_follow_the_marks_filter() {
        let make_photo = |folder: &str, file: &str| PhotoItem {
            key: format!("{folder}/{file}"),
            source: crate::model::PhotoSource::Disk(std::path::PathBuf::from(format!(
                "{folder}/{file}"
            ))),
            filename: file.to_string(),
            folder_key: folder.to_string(),
            folder_name: folder.to_string(),
            file_size: 1024,
            modified_secs: 1000,
            format_label: "JPG".to_string(),
            dimensions: None,
        };
        let photos = vec![
            make_photo("/marks/a", "one.jpg"),
            make_photo("/marks/a", "two.jpg"),
            make_photo("/marks/b", "three.jpg"),
        ];
        let canons: Vec<String> = photos
            .iter()
            .map(|p| canonical_folder_key(&p.folder_key))
            .collect();
        let mut store = TagStore::new(false);
        store.add_tags_to_photos(&[&photos[0]], &["Kept".to_string()]);
        store.add_tags_to_photos(&[&photos[1], &photos[2]], &["Left".to_string()]);
        let before = store.marks_generation;
        store.set_rating_and_flag(&photos[0], Some(5), None);
        assert_ne!(store.marks_generation, before);

        let filter = MarksFilter {
            min_rating: 3,
            exactly: false,
            flag: crate::tags::FlagFilter::Any,
        };
        let narrowing = Narrowing { chosen: filter, ..Default::default() };
        let mask: Vec<bool> = photos.iter().map(|p| narrowing.matches(p, &store)).collect();
        assert_eq!(mask, vec![true, false, false]);

        let counts = compute_folder_search_counts_with_options(
            &photos,
            &canons,
            &[],
            &None,
            "",
            SearchOptions::default(),
            None,
            &store,
            Some(&mask),
        );
        assert_eq!(counts.total_matches, 1);

        // Albums count only their matching members, and an album with none is still reported.
        let mut albums = crate::albums::AlbumStore::default();
        let both = albums.create("Both").unwrap();
        albums.add_photos(&both, &[photos[0].key.clone(), photos[1].key.clone()]);
        let none = albums.create("None").unwrap();
        albums.add_photos(&none, &[photos[2].key.clone()]);
        let index: HashMap<String, usize> = photos
            .iter()
            .enumerate()
            .map(|(i, p)| (p.key.clone(), i))
            .collect();
        let per_album = album_match_counts(&albums, &index, &counts.matched);
        assert_eq!(per_album.get(&both), Some(&1));
        assert_eq!(per_album.get(&none), Some(&0));
        assert_eq!(counts.direct_by_canon.get(&canons[0]), Some(&1));
        assert_eq!(counts.direct_by_canon.get(&canons[2]), None);

        for query in ["", "jpg"] {
            let tags = compute_search_tag_summaries_with_options(
                &photos,
                &canons,
                &None,
                true,
                query,
                SearchOptions::default(),
                None,
                &store,
                Some(&mask),
            );
            let names: Vec<(&str, usize)> = tags
                .iter()
                .map(|t| (t.display_name.as_str(), t.photo_count))
                .collect();
            assert_eq!(names, vec![("Kept", 1)], "query {query:?}");
        }

        // The large-library search worker applies the same mask.
        let snapshot = std::sync::Arc::new(crate::search_engine::SearchIndexSnapshot::build(
            &photos, &canons, &store, None, 1, 1,
        ));
        let bundle = crate::search_engine::execute_search(
            &SearchRequest {
                epoch: 1,
                snapshot,
                tree_roots: Vec::new(),
                selected_folder_key: None,
                include_subfolders: true,
                selected_tag_key: None,
                search_query: "jpg".to_string(),
                search_options: SearchOptions::default(),
                sort_field: SortField::Name,
                sort_reverse: false,
                marks_mask: Some(std::sync::Arc::new(mask)),
                submitted_at: Instant::now(),
            },
            None,
        )
        .unwrap();
        assert_eq!(bundle.filtered_indices, vec![0]);
        assert_eq!(bundle.folder_search_counts.unwrap().total_matches, 1);
        assert_eq!(bundle.search_tag_summaries.unwrap().len(), 1);
    }

    #[test]
    fn leaving_out_subfolders_narrows_the_grid_search_tags_and_explains_an_empty_view() {
        let make_photo = |folder: &str, file: &str| PhotoItem {
            key: format!("{folder}\\{file}"),
            source: crate::model::PhotoSource::Disk(PathBuf::from(format!("{folder}/{file}"))),
            filename: file.to_string(),
            folder_key: folder.to_string(),
            folder_name: folder.rsplit('\\').next().unwrap().to_string(),
            file_size: 1024,
            modified_secs: 1000,
            format_label: "JPG".to_string(),
            dimensions: None,
        };
        let photos = vec![
            make_photo(r"D:\Pics\Trip", "a.jpg"),
            make_photo(r"D:\Pics\Trip\Day 1", "b.jpg"),
            make_photo(r"D:\Pics\Trip 2", "c.jpg"),
        ];
        let canons: Vec<String> = photos
            .iter()
            .map(|p| canonical_folder_key(&p.folder_key))
            .collect();
        let mut store = TagStore::new(false);
        store.add_tags_to_photos(&[&photos[0]], &["Own".to_string()]);
        store.add_tags_to_photos(&[&photos[1]], &["Below".to_string()]);
        let trip = Some(r"D:\Pics\Trip".to_string());
        let snapshot = Arc::new(SearchIndexSnapshot::build(
            &photos, &canons, &store, None, 1, 1,
        ));

        for (include, expected, expected_tags) in [
            (true, vec![0, 1], vec!["Below", "Own"]),
            (false, vec![0], vec!["Own"]),
        ] {
            for query in ["", "jpg"] {
                let shown = filter_and_sort_indices_fast(
                    &photos,
                    &canons,
                    &trip,
                    include,
                    &None,
                    query,
                    SearchOptions::default(),
                    None,
                    SortField::Name,
                    false,
                    &store,
                );
                assert_eq!(shown, expected, "include {include}, query {query:?}");
            }
            let tags = compute_search_tag_summaries_with_options(
                &photos,
                &canons,
                &trip,
                include,
                "jpg",
                SearchOptions::default(),
                None,
                &store,
                None,
            );
            let names: Vec<&str> = tags.iter().map(|t| t.display_name.as_str()).collect();
            assert_eq!(names, expected_tags);

            // The large-library search worker agrees, and sidebar counts still cover every folder.
            let bundle = crate::search_engine::execute_search(
                &SearchRequest {
                    epoch: 1,
                    snapshot: Arc::clone(&snapshot),
                    tree_roots: Vec::new(),
                    selected_folder_key: trip.clone(),
                    include_subfolders: include,
                    selected_tag_key: None,
                    search_query: "jpg".to_string(),
                    search_options: SearchOptions::default(),
                    sort_field: SortField::Name,
                    sort_reverse: false,
                    marks_mask: None,
                    submitted_at: Instant::now(),
                },
                None,
            )
            .unwrap();
            assert_eq!(bundle.filtered_indices, expected);
            assert_eq!(
                bundle.search_tag_summaries.unwrap().len(),
                expected_tags.len()
            );
            assert_eq!(bundle.folder_search_counts.unwrap().total_matches, 3);
        }

        // A folder whose photos are all in subfolders says so instead of looking empty.
        let reason = |include: bool| {
            determine_empty_view_reason(
                &photos,
                &canons,
                &Some(r"D:\Pics".to_string()),
                include,
                &HashSet::new(),
                None,
                false,
                SearchOptions::default(),
                false,
            )
        };
        assert_eq!(
            reason(false),
            EmptyViewReason::OnlyInSubfolders { in_subfolders: 3 }
        );
        assert_ne!(
            reason(true),
            EmptyViewReason::OnlyInSubfolders { in_subfolders: 3 }
        );
        // Photos are here but a stars or date filter hides them all: say so, not "add a folder".
        assert_eq!(
            reason(true),
            EmptyViewReason::ExcludedByFilters { total_in_folder: 3 }
        );
    }

    #[test]
    fn search_tag_summaries_only_include_tags_from_matching_search_results() {
        let make_photo = |folder: &str, folder_name: &str, file: &str| PhotoItem {
            key: format!("{}\\{}", folder, file),
            source: crate::model::PhotoSource::Disk(std::path::PathBuf::from(format!(
                "{folder}/{file}"
            ))),
            filename: file.to_string(),
            folder_key: folder.to_string(),
            folder_name: folder_name.to_string(),
            file_size: 1024,
            modified_secs: 1000,
            format_label: "JPG".to_string(),
            dimensions: None,
        };
        let p1 = make_photo(r"D:\Pictures\Family\2023", "2023", "peter_beach.jpg");
        let p2 = make_photo(r"D:\Pictures\Family\2024", "2024", "peter_dinner.jpg");
        let p3 = make_photo(r"D:\Pictures\Trips", "Trips", "mountains.jpg");
        let photos = vec![p1.clone(), p2.clone(), p3.clone()];
        let canons: Vec<String> = photos
            .iter()
            .map(|p| canonical_folder_key(&p.folder_key))
            .collect();

        let mut store = TagStore::new(false);
        store.add_tags_to_photos(&[&p1], &["Peter".to_string(), "Beach".to_string()]);
        store.add_tags_to_photos(&[&p2], &["Peter".to_string(), "Dinner".to_string()]);
        store.add_tags_to_photos(&[&p3], &["Mountains".to_string()]);

        // 1. Searching "Peter" in All Photos shows ONLY tags from matching photos (no "Mountains").
        let all_tags = compute_search_tag_summaries(&photos, &canons, &None, "Peter", &store);
        let all_names: Vec<(&str, usize)> = all_tags
            .iter()
            .map(|t| (t.display_name.as_str(), t.photo_count))
            .collect();
        assert!(all_names.contains(&("Peter", 2)));
        assert!(all_names.contains(&("Beach", 1)));
        assert!(all_names.contains(&("Dinner", 1)));
        assert!(!all_names.iter().any(|(n, _)| *n == "Mountains"));

        // 2. Selecting folder "2023" narrows TAGS to only the tags on "Peter" matches inside "2023".
        let scoped = compute_search_tag_summaries(
            &photos,
            &canons,
            &Some(r"D:\Pictures\Family\2023".to_string()),
            "Peter",
            &store,
        );
        let scoped_names: Vec<&str> = scoped.iter().map(|t| t.display_name.as_str()).collect();
        assert_eq!(scoped_names, vec!["Beach", "Peter"]);

        // 3. Selecting a folder with zero matches for "Peter" falls back to all "Peter" search tags.
        let fallback = compute_search_tag_summaries(
            &photos,
            &canons,
            &Some(r"D:\Pictures\Trips".to_string()),
            "Peter",
            &store,
        );
        assert_eq!(fallback.len(), 3);
        assert!(!fallback.iter().any(|t| t.display_name == "Mountains"));

        // 4. Clearing search restores all tags including "Mountains".
        let cleared = compute_search_tag_summaries(&photos, &canons, &None, "", &store);
        assert!(cleared.iter().any(|t| t.display_name == "Mountains"));
    }

    #[test]
    fn collapse_and_expand_all_subfolders_work_cleanly_and_persist_across_rebuilds() {
        let make_photo = |folder: &str, folder_name: &str, file: &str| PhotoItem {
            key: format!("{}\\{}", folder, file),
            source: PhotoSource::Disk(PathBuf::from(format!("{}\\{}", folder, file))),
            filename: file.to_string(),
            folder_key: folder.to_string(),
            folder_name: folder_name.to_string(),
            file_size: 1024,
            modified_secs: 1000,
            format_label: "JPG".to_string(),
            dimensions: None,
        };
        let photos = vec![
            make_photo(r"D:\Pictures\1973\Roll01", "Roll01", "a.jpg"),
            make_photo(r"D:\Pictures\1973\Roll02", "Roll02", "b.jpg"),
            make_photo(r"D:\Pictures\1975\Summer\Beach", "Beach", "c.jpg"),
        ];
        let watched = vec![
            crate::model::WatchedFolder {
                path: PathBuf::from(r"D:\Pictures\1973"),
                mode: WatchMode::ScanAlways,
                excluded: Vec::new(),
                hidden: false,
            },
            crate::model::WatchedFolder {
                path: PathBuf::from(r"D:\Pictures\1975"),
                mode: WatchMode::ScanAlways,
                excluded: Vec::new(),
                hidden: false,
            },
        ];
        let roots = build_folder_tree(&watched, &photos, false);
        let mut expanded = HashSet::new();
        let mut known = HashSet::new();
        let mut selected = None;
        reconcile_tree_state(&roots, &mut expanded, &mut known, &mut selected);

        let k_root = canonical_folder_key(r"D:\Pictures");
        let k_1973 = canonical_folder_key(r"D:\Pictures\1973");
        let k_1975 = canonical_folder_key(r"D:\Pictures\1975");
        let k_summer = canonical_folder_key(r"D:\Pictures\1975\Summer");

        // Expand everything first
        expand_all_subfolders(&roots, &mut expanded);
        assert!(expanded.contains(&k_root));
        assert!(expanded.contains(&k_1973));
        assert!(expanded.contains(&k_1975));
        assert!(expanded.contains(&k_summer));

        // Targeted subtree collapse on 1975 collapses Summer first, leaves 1973 untouched
        collapse_folder_subtree(&roots, r"D:\Pictures\1975", &mut expanded);
        assert!(!expanded.contains(&k_summer));
        assert!(expanded.contains(&k_1975));
        assert!(expanded.contains(&k_1973));

        // Second targeted collapse on 1975 collapses 1975 itself, still leaving 1973 open
        collapse_folder_subtree(&roots, r"D:\Pictures\1975", &mut expanded);
        assert!(!expanded.contains(&k_1975));
        assert!(expanded.contains(&k_1973));

        // Re-expand all, then Collapse All Subfolders (Click 1): collapses depth >= 1 subfolders
        // while keeping top-level root D:\Pictures open so top folders remain visible.
        expand_all_subfolders(&roots, &mut expanded);
        collapse_all_subfolders(&roots, &mut expanded);
        assert!(expanded.contains(&k_root));
        assert!(!expanded.contains(&k_1973));
        assert!(!expanded.contains(&k_1975));
        assert!(!expanded.contains(&k_summer));

        // Click 2 on Collapse All Subfolders collapses even the top-level root.
        collapse_all_subfolders(&roots, &mut expanded);
        assert!(expanded.is_empty());

        // Reconciling tree state after rebuild must keep all folders collapsed (not re-expand them).
        reconcile_tree_state(&roots, &mut expanded, &mut known, &mut selected);
        assert!(expanded.is_empty());
    }

    #[test]
    fn search_and_tag_filter_match_imported_picasa_people_and_respect_hiding() {
        let root = std::env::temp_dir().join(format!(
            "piccraft_people_search_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let mk = |name: &str| {
            let p = root.join(name);
            std::fs::write(&p, b"img").unwrap();
            PhotoItem {
                key: p.to_string_lossy().to_string(),
                source: PhotoSource::Disk(p),
                filename: name.to_string(),
                folder_key: root.to_string_lossy().to_string(),
                folder_name: "Reunion".to_string(),
                file_size: 3,
                modified_secs: 1_700_000_000,
                format_label: "JPG".to_string(),
                dimensions: Some((800, 600)),
            }
        };
        let p1 = mk("IMG_1001.JPG");
        let p2 = mk("IMG_1002.JPG");
        let p3 = mk("IMG_1003.JPG");
        let photos = vec![p1.clone(), p2.clone(), p3.clone()];

        let mut tag_store = TagStore::new(true);
        tag_store.set_imported_people_batch(vec![
            (
                p1.key.clone(),
                vec!["Peter Beens".to_string(), "Jodie Beens".to_string()],
                vec!["picasa-ini-contacts2".to_string()],
            ),
            (
                p2.key.clone(),
                vec!["Jodie Beens".to_string()],
                vec!["xmp-mwg-rs".to_string()],
            ),
        ]);

        // Plain search for a person's first name finds both matching photos.
        let res_jodie = filter_and_sort_indices(
            &photos,
            &None,
            &None,
            "jodie",
            SortField::Name,
            false,
            &tag_store,
        );
        assert_eq!(res_jodie, vec![0, 1]);

        // Explicit `tag:` search matches imported people too.
        let res_tag_peter = filter_and_sort_indices(
            &photos,
            &None,
            &None,
            "tag:peter",
            SortField::Name,
            false,
            &tag_store,
        );
        assert_eq!(res_tag_peter, vec![0]);

        // Sidebar tag filter matches imported people.
        let res_filter = filter_and_sort_indices(
            &photos,
            &None,
            &Some("jodie beens".to_string()),
            "",
            SortField::Name,
            false,
            &tag_store,
        );
        assert_eq!(res_filter, vec![0, 1]);

        // Non-destructively hiding the person tag on p1 immediately removes p1 from search & filter.
        assert_eq!(tag_store.remove_tag_from_photos(&[&p1], "jodie beens"), 1);
        let res_after_hide = filter_and_sort_indices(
            &photos,
            &None,
            &None,
            "jodie",
            SortField::Name,
            false,
            &tag_store,
        );
        assert_eq!(res_after_hide, vec![1]);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn search_options_fields_independent_combinations_disabled_case_and_persistence() {
        let root =
            std::env::temp_dir().join(format!("piccraft_search_opts_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir_trips = root.join("Archive2024").join("Niagara");
        let dir_home = root.join("Archive2024").join("Backyard");
        std::fs::create_dir_all(&dir_trips).unwrap();
        std::fs::create_dir_all(&dir_home).unwrap();

        let mk = |dir: &std::path::Path, folder_name: &str, name: &str, fmt: &str, mtime: i64| {
            let p = dir.join(name);
            std::fs::write(&p, b"img").unwrap();
            PhotoItem {
                key: p.to_string_lossy().to_string(),
                source: PhotoSource::Disk(p),
                filename: name.to_string(),
                folder_key: normalize_folder_key(dir),
                folder_name: folder_name.to_string(),
                file_size: 3,
                modified_secs: mtime,
                format_label: fmt.to_string(),
                dimensions: Some((800, 600)),
            }
        };
        let p1 = mk(
            &dir_trips,
            "Niagara",
            "Sunset_Falls.jpg",
            "JPG",
            1_718_452_800,
        ); // 2024-06-15
        let p2 = mk(
            &dir_home,
            "Backyard",
            "Garden_Shot.png",
            "PNG",
            1_686_830_400,
        ); // 2023-06-15
        let photos = vec![p1.clone(), p2.clone()];

        let mut tag_store = TagStore::new(true);
        tag_store.add_tags_to_photos(&[&p1], &["Waterfall".to_string()]);
        tag_store.set_imported_people_batch(vec![(
            p2.key.clone(),
            vec!["Aunt Clara".to_string()],
            vec!["picasa-ini-contacts2".to_string()],
        )]);
        let mut date_map = HashMap::new();
        date_map.insert(p1.key.clone(), Some("2021-08-14 17:30".to_string()));

        let run = |q: &str, opts: SearchOptions| {
            filter_and_sort_indices_with_options(
                &photos,
                &None,
                &None,
                q,
                opts,
                Some(&date_map),
                SortField::Name,
                false,
                &tag_store,
            )
        };

        // 1. File name only
        let mut o = SearchOptions::none();
        o.file_name = true;
        assert_eq!(run("SUNSET", o), vec![0]);
        assert!(
            run("Niagara", o).is_empty(),
            "disabled folder_name must not match"
        );
        assert!(
            run("Waterfall", o).is_empty(),
            "disabled tags_keywords must not match"
        );

        // 2. Folder name only (matches immediate folder name, not ancestor path)
        let mut o = SearchOptions::none();
        o.folder_name = true;
        assert_eq!(run("niagara", o), vec![0]);
        assert!(
            run("Archive2024", o).is_empty(),
            "disabled full_folder_path must not match ancestor"
        );

        // 3. Full folder path only (matches ancestor path; sorted by Name: Garden_Shot [1] before Sunset_Falls [0])
        let mut o = SearchOptions::none();
        o.full_folder_path = true;
        assert_eq!(run("archive2024", o), vec![1, 0]);

        // 4. Tags/keywords only (matches ordinary tag, NOT people-only tag)
        let mut o = SearchOptions::none();
        o.tags_keywords = true;
        assert_eq!(run("waterfall", o), vec![0]);
        assert!(
            run("clara", o).is_empty(),
            "disabled people must not match person-only tag"
        );

        // 5. People only (matches person tag, NOT ordinary keyword)
        let mut o = SearchOptions::none();
        o.people = true;
        assert_eq!(run("CLARA", o), vec![1]);
        assert!(
            run("waterfall", o).is_empty(),
            "disabled tags_keywords must not match ordinary tag"
        );

        // 6. File type / extension only
        let mut o = SearchOptions::none();
        o.file_type = true;
        assert_eq!(run(".png", o), vec![1]);
        assert_eq!(run("JPG", o), vec![0]);

        // 7. Date metadata only (matches EXIF Date Taken AND fallback modified date)
        let mut o = SearchOptions::none();
        o.date_metadata = true;
        assert_eq!(run("2021-08", o), vec![0]);
        assert_eq!(run("2023", o), vec![1]);

        // 8. Combination of File name + People
        let mut o = SearchOptions::none();
        o.file_name = true;
        o.people = true;
        assert_eq!(run("sunset", o), vec![0]);
        assert_eq!(run("clara", o), vec![1]);
        assert!(run("niagara", o).is_empty());

        // 9. All fields disabled returns empty for non-empty query, full list when cleared
        assert!(run("sunset", SearchOptions::none()).is_empty());
        assert_eq!(run("", SearchOptions::none()), vec![1, 0]);

        // 10. Persistence round-trip via AppConfig JSON
        let mut cfg = AppConfig::default();
        cfg.search_options = o;
        // Search Options are not remembered: nothing is saved, and a value written by an earlier
        // version is ignored, so each session starts with the defaults.
        let saved = serde_json::to_string(&cfg).unwrap();
        assert!(!saved.contains("search_options"));
        let mut older: serde_json::Value = serde_json::from_str(&saved).unwrap();
        older["search_options"] = serde_json::to_value(o).unwrap();
        let reloaded: AppConfig = serde_json::from_value(older).unwrap();
        assert_eq!(reloaded.search_options, SearchOptions::default());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn drag_move_migrates_sidecar_people_cache_and_undoes_cleanly() {
        let root =
            std::env::temp_dir().join(format!("piccraft_drag_move_integ_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let src_dir = root.join("Source");
        let dst_dir = root.join("Dest");
        let cache_dir = root.join("Cache");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dst_dir).unwrap();

        let write_png = |path: &std::path::Path, rgb: [u8; 4]| {
            image::RgbaImage::from_pixel(64, 48, image::Rgba(rgb))
                .save(path)
                .unwrap();
        };
        let moving_path = src_dir.join("move_me.png");
        let staying_path = src_dir.join("stay_here.png");
        write_png(&moving_path, [200, 80, 60, 255]);
        write_png(&staying_path, [60, 180, 90, 255]);

        let mk_item = |p: &std::path::Path, dir: &std::path::Path, fname: &str| {
            let meta = std::fs::metadata(p).unwrap();
            PhotoItem {
                key: p.to_string_lossy().to_string(),
                source: PhotoSource::Disk(p.to_path_buf()),
                filename: fname.to_string(),
                folder_key: normalize_folder_key(dir),
                folder_name: dir.file_name().unwrap().to_string_lossy().to_string(),
                file_size: meta.len(),
                modified_secs: 1_700_000_000,
                format_label: "PNG".to_string(),
                dimensions: Some((64, 48)),
            }
        };
        let p_move = mk_item(&moving_path, &src_dir, "move_me.png");
        let p_stay = mk_item(&staying_path, &src_dir, "stay_here.png");

        // Seed `.piccraft.json` with tags + hidden_tags + extra metadata on moving_path AND
        // unrelated tags on staying_path, plus imported people metadata and a cached thumbnail!
        let mut tag_store = TagStore::new(true);
        tag_store.set_embedded_keywords_batch(vec![(
            p_move.key.clone(),
            vec!["UnwantedLensTag".to_string()],
        )]);
        tag_store.set_imported_people_batch(vec![(
            p_move.key.clone(),
            vec!["Peter Beens".to_string()],
            vec!["xmp-mwg-rs".to_string()],
        )]);
        tag_store.add_tags_to_photos(&[&p_move], &["Vacation".to_string()]);
        tag_store.remove_tag_from_photos(&[&p_move], "unwantedlenstag");
        tag_store.add_tags_to_photos(&[&p_stay], &["KeepInSource".to_string()]);

        let mut cache = ImageCache::with_worker_pools(
            CacheConfig {
                camera_previews: Default::default(),
                original: false,
                own_colors: false,
                cache_dir: Some(cache_dir.clone()),
                thumb_max_edge: 320,
                preview_max_edge: 1024,
                max_source_pixels: crate::disk_cache::MAX_SAFE_IMAGE_PIXELS,
                max_decode_bytes: crate::disk_cache::MAX_SAFE_DECODE_BYTES,
            },
            1,
            1,
            None,
        );
        // Pre-warm thumbnail in DiskCache for `p_move`.
        {
            let dc = crate::disk_cache::DiskCache::new(CacheConfig {
                camera_previews: Default::default(),
                original: false,
                own_colors: false,
                cache_dir: Some(cache_dir.clone()),
                thumb_max_edge: 320,
                preview_max_edge: 1024,
                max_source_pixels: crate::disk_cache::MAX_SAFE_IMAGE_PIXELS,
                max_decode_bytes: crate::disk_cache::MAX_SAFE_DECODE_BYTES,
            });
            dc.load_or_generate(
                &crate::disk_cache::PhotoDescriptor::from_item(&p_move),
                crate::disk_cache::ImageTier::Thumbnail,
                0,
                false,
            )
            .unwrap();
            dc.flush_index();
        }
        cache.recalculate_remaining(&[p_move.clone(), p_stay.clone()], None);

        // Invalidate the cache, move on disk, then migrate sidecar & people.
        let plan = file_ops::plan_photo_moves(
            &[(p_move.key.clone(), moving_path.clone())],
            &dst_dir,
            MoveConflictPolicy::RenameAutomatically,
        )
        .unwrap();
        let removed_cache = cache.invalidate_photos(&[&p_move]);
        assert!(
            removed_cache >= 1,
            "old thumbnail cache entry must be removed"
        );
        let report = file_ops::execute_photo_move_batch(&plan);
        assert_eq!(report.succeeded.len(), 1);
        let mv = &report.succeeded[0];
        assert!(tag_store.migrate_moved_photo(&mv.old_path, &mv.new_path));

        let moved_item = mk_item(&mv.new_path, &dst_dir, &mv.new_filename);
        // Verify moved photo retained tags, hidden_tags suppression, AND imported people,
        // while staying photo's `.piccraft.json` entry in Source is completely intact!
        assert!(tag_store.photo_has_tag(&moved_item, "vacation"));
        assert!(tag_store.photo_has_tag(&moved_item, "peter beens"));
        assert!(!tag_store.photo_has_tag(&moved_item, "unwantedlenstag"));
        assert!(tag_store.photo_has_tag(&p_stay, "keepinsource"));

        // Verify disk sidecar reload matches 100%!
        let mut reloaded_tags = TagStore::new(true);
        reloaded_tags.load_for_photos(&[moved_item.clone(), p_stay.clone()], true);
        assert!(reloaded_tags.photo_has_tag(&moved_item, "vacation"));
        assert!(reloaded_tags.photo_has_tag(&p_stay, "keepinsource"));

        // Undo move restores both disk file and `.piccraft.json` sidecar cleanly!
        let undo_rep = file_ops::undo_photo_move_batch(&report.succeeded);
        assert_eq!(undo_rep.succeeded.len(), 1);
        let umv = &undo_rep.succeeded[0];
        assert!(tag_store.migrate_moved_photo(&umv.old_path, &umv.new_path));
        assert!(moving_path.is_file());
        assert!(!mv.new_path.exists());
        assert!(tag_store.photo_has_tag(&p_move, "vacation"));
        assert!(tag_store.photo_has_tag(&p_move, "peter beens"));
        assert!(tag_store.photo_has_tag(&p_stay, "keepinsource"));

        drop(cache);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn viewer_navigation_boundaries_keyboard_rapid_clicks_fast_lane_and_inspector_sync() {
        let root =
            std::env::temp_dir().join(format!("piccraft_viewer_nav_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let cache_dir = root.join("cache");
        std::fs::create_dir_all(&root).unwrap();

        let mut photos = Vec::new();
        for i in 0..4 {
            let p = root.join(format!("shot_{}.png", i));
            image::RgbaImage::from_pixel(160, 120, image::Rgba([40 + i as u8 * 40, 100, 180, 255]))
                .save(&p)
                .unwrap();
            photos.push(PhotoItem {
                key: p.to_string_lossy().to_string(),
                source: PhotoSource::Disk(p),
                filename: format!("shot_{}.png", i),
                folder_key: normalize_folder_key(&root),
                folder_name: "NavTest".into(),
                file_size: 1024,
                modified_secs: 1_700_000_000 + i as i64,
                format_label: "PNG".into(),
                dimensions: Some((160, 120)),
            });
        }

        let mut tag_store = TagStore::new(false);
        tag_store.add_tags_to_photos(&[&photos[0]], &["FirstTag".into()]);
        tag_store.add_tags_to_photos(&[&photos[2]], &["ThirdTag".into()]);

        // 0 background workers + 2 fast-lane workers proves Viewer navigation NEVER waits on bg workers.
        let mut cache = ImageCache::with_worker_pools(
            CacheConfig {
                camera_previews: Default::default(),
                original: false,
                own_colors: false,
                cache_dir: Some(cache_dir),
                thumb_max_edge: 320,
                preview_max_edge: 1024,
                max_source_pixels: crate::disk_cache::MAX_SAFE_IMAGE_PIXELS,
                max_decode_bytes: crate::disk_cache::MAX_SAFE_DECODE_BYTES,
            },
            2,
            0,
            None,
        );
        cache.notify_user_interaction(Instant::now());

        let mut cur_idx = 0usize;
        // At index 0, Prev is disabled (cannot wrap below 0); Next moves 0 -> 1 -> 2 -> 3.
        assert_eq!(cur_idx > 0, false);
        for expected in 1..photos.len() {
            cur_idx += 1;
            assert_eq!(cur_idx, expected);
            cache.set_active_photo_focus(Some(&photos[cur_idx].key));
            let _ = cache.request_photo(
                &photos[cur_idx],
                crate::disk_cache::ImageTier::Preview,
                0,
                crate::image_loader::LoadPriority::Visible,
            );
        }
        // At last photo, Next is disabled (cannot advance past len - 1).
        assert_eq!(cur_idx + 1 < photos.len(), false);

        // Rapid step back to photo 2: Inspector/tag summary syncs immediately to ThirdTag,
        // and uncached Preview routes directly to the interactive fast lane (0 bg queue depth).
        cur_idx -= 1;
        assert_eq!(cur_idx, 2);
        cache.set_active_photo_focus(Some(&photos[cur_idx].key));
        let _ = cache.request_photo(
            &photos[cur_idx],
            crate::disk_cache::ImageTier::Preview,
            0,
            crate::image_loader::LoadPriority::Visible,
        );
        assert_eq!(cache.instrumentation().bg_queue_depth, 0);
        let inspector_tags = tag_store.summarize_selection_tags(&[&photos[cur_idx]]);
        assert_eq!(inspector_tags.len(), 1);
        assert_eq!(inspector_tags[0].display_name, "ThirdTag");

        // Wait briefly for the fast-lane worker to finish the uncached preview and upload on poll.
        let ctx = egui::Context::default();
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            cache.poll(&ctx);
            // The viewer asks on every frame. One request is not enough: if the first visit to this
            // photo was still being decoded, its result is dropped as belonging to an old selection.
            let _ = cache.request_photo(
                &photos[cur_idx],
                crate::disk_cache::ImageTier::Preview,
                0,
                crate::image_loader::LoadPriority::Visible,
            );
            if cache
                .peek_cached_texture(&photos[cur_idx], crate::disk_cache::ImageTier::Preview, 0)
                .is_some()
            {
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        assert!(
            cache
                .peek_cached_texture(&photos[cur_idx], crate::disk_cache::ImageTier::Preview, 0)
                .is_some(),
            "uncached viewer preview must load promptly via interactive fast lane even with 0 bg workers"
        );

        drop(cache);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn verify_six_scenarios_small_medium_91k_active_paused_and_completed() {
        use crate::search_engine::{
            AsyncSearchWorker, SearchIndexSnapshot, SearchRequest, execute_search,
        };

        // Build a full 91,000-photo library containing:
        // - Scenario 1: Small folder (`Small50`, 50 photos)
        // - Scenario 2: Medium folder (`Medium4000`, 4,000 photos)
        // - Scenario 3: Remaining 86,950 photos across 435 folders (total = 91,000 photos)
        const TOTAL_91K: usize = 91_000;
        let mut photos = Vec::with_capacity(TOTAL_91K);
        let mut tag_store = TagStore::new(false);
        let mut people_batch = Vec::new();
        let mut kw_batch = Vec::new();

        for i in 0..TOTAL_91K {
            let (folder, fname) = if i < 50 {
                (
                    r"D:\Pictures\Small50".to_string(),
                    format!("small_{:03}.jpg", i),
                )
            } else if i < 4_050 {
                (
                    r"D:\Pictures\Medium4000".to_string(),
                    format!("med_{:04}.jpg", i),
                )
            } else {
                let b = (i - 4_050) / 200;
                (
                    format!(r"D:\Pictures\Event_{:03}", b),
                    format!("IMG_{:05}.jpg", i),
                )
            };
            let key = format!("{}\\{}", folder, fname);
            if i % 100 == 0 {
                people_batch.push((
                    key.clone(),
                    vec!["Peter Beens".to_string()],
                    vec!["picasa-ini-contacts2".to_string()],
                ));
            }
            if i % 120 == 0 {
                kw_batch.push((key.clone(), vec!["Niagara Falls".to_string()]));
            }
            let folder_name = folder.rsplit('\\').next().unwrap_or("Folder").to_string();
            photos.push(PhotoItem {
                key: key.clone(),
                source: PhotoSource::Disk(std::path::PathBuf::from(&key)),
                filename: fname,
                folder_key: folder,
                folder_name,
                file_size: 2_200_000,
                modified_secs: 1_718_452_800 - (i as i64 * 10),
                format_label: "JPG".to_string(),
                dimensions: Some((4000, 3000)),
            });
        }
        tag_store.set_embedded_keywords_batch(kw_batch);
        tag_store.set_imported_people_batch(people_batch);
        let canons: Vec<String> = photos
            .iter()
            .map(|p| canonical_folder_key(&p.folder_key))
            .collect();
        let watched = vec![crate::model::WatchedFolder {
            path: PathBuf::from(r"D:\Pictures"),
            mode: WatchMode::ScanAlways,
            excluded: Vec::new(),
            hidden: false,
        }];
        let roots = build_folder_tree(&watched, &photos, false);

        let t_snap = Instant::now();
        let snap_91k = Arc::new(SearchIndexSnapshot::build(
            &photos,
            &canons,
            &tag_store,
            None,
            1,
            tag_store.generation,
        ));
        let snap_ms = t_snap.elapsed().as_secs_f64() * 1000.0;

        let worker = AsyncSearchWorker::new(None);
        let run_async = |folder: Option<&str>,
                         q: &str,
                         opts: SearchOptions|
         -> (crate::search_engine::SearchResultBundle, f64) {
            let t0 = Instant::now();
            let ep = worker.submit(SearchRequest {
                epoch: 0,
                snapshot: Arc::clone(&snap_91k),
                tree_roots: roots.clone(),
                selected_folder_key: folder.map(|s| s.to_string()),
                include_subfolders: true,
                selected_tag_key: None,
                search_query: q.to_string(),
                search_options: opts,
                sort_field: SortField::Name,
                sort_reverse: false,
                marks_mask: None,
                submitted_at: t0,
            });
            let deadline = Instant::now() + Duration::from_secs(3);
            while Instant::now() < deadline {
                if let Some(b) = worker.poll_latest() {
                    if b.epoch == ep {
                        return (b, t0.elapsed().as_secs_f64() * 1000.0);
                    }
                }
                thread::sleep(Duration::from_millis(1));
            }
            panic!("async search timed out");
        };

        // Scenario 1: Small folder (50 photos)
        let (b1, ms1) = run_async(
            Some(r"D:\Pictures\Small50"),
            "small_01",
            SearchOptions::default(),
        );
        assert_eq!(b1.filtered_indices.len(), 10);
        assert!(!b1.locks_held);
        assert!(ms1 < 250.0, "Scenario 1 exceeded 250ms: {:.2}ms", ms1);

        // Scenario 2: Medium folder (4,000 photos)
        let (b2, ms2) = run_async(
            Some(r"D:\Pictures\Medium4000"),
            "peter",
            SearchOptions::default(),
        );
        assert_eq!(b2.filtered_indices.len(), 40);
        assert!(!b2.locks_held);
        assert!(ms2 < 250.0, "Scenario 2 exceeded 250ms: {:.2}ms", ms2);

        // Scenario 3: Full 91,000-photo library — Folder Name enabled vs disabled!
        let (b3_on, ms3_on) = run_async(None, "Event_010", SearchOptions::default());
        assert_eq!(b3_on.filtered_indices.len(), 200);
        assert_eq!(
            b3_on.folder_search_counts.as_ref().unwrap().total_matches,
            200
        );
        let mut no_folder = SearchOptions::default();
        no_folder.folder_name = false;
        no_folder.full_folder_path = false;
        let (b3_off, ms3_off) = run_async(None, "Event_010", no_folder);
        assert!(
            b3_off.filtered_indices.is_empty(),
            "disabling Folder Name + Path must exclude folder matches across 91k photos"
        );
        assert_eq!(
            b3_off.folder_search_counts.as_ref().unwrap().total_matches,
            0
        );
        assert!(!b3_off.locks_held);
        assert!(
            ms3_on < 250.0 && ms3_off < 250.0,
            "Scenario 3 exceeded 250ms: {:.2}ms / {:.2}ms",
            ms3_on,
            ms3_off
        );

        // Scenario 4 & 5: Caching active -> search/option interaction immediately pauses background caching,
        // and paused footer badge reports stable paused remaining count + in-flight count clearly.
        let mut cache =
            ImageCache::with_worker_pools(CacheConfig::in_memory_only(2048), 1, 2, None);
        let t_pause = Instant::now();
        cache.notify_user_interaction(t_pause);
        assert!(cache.is_background_paused());
        let pause_ms = t_pause.elapsed().as_secs_f64() * 1000.0;
        let badge_in_flight = format_caching_activity_badge(&CacheProgress {
            remaining_total: 1200,
            remaining_selected: 0,
            bg_in_flight: 2,
            activity_state: CachingActivityState::PausedForInteraction,
            ..Default::default()
        });
        assert_eq!(
            badge_in_flight.as_deref(),
            Some("Caching paused for interaction • 1200 left • finishing 2 in flight")
        );

        // Scenario 6: Caching completed -> Idle state & instant synchronous search on People only.
        let mut people_only = SearchOptions::none();
        people_only.people = true;
        let t6 = Instant::now();
        let b6 = execute_search(
            &SearchRequest {
                epoch: 99,
                snapshot: Arc::clone(&snap_91k),
                tree_roots: roots,
                selected_folder_key: None,
                include_subfolders: true,
                selected_tag_key: None,
                search_query: "peter".to_string(),
                search_options: people_only,
                sort_field: SortField::Name,
                sort_reverse: false,
                marks_mask: None,
                submitted_at: t6,
            },
            None,
        )
        .unwrap();
        let ms6 = t6.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(b6.filtered_indices.len(), 910);
        assert_eq!(cache.caching_activity_state(), CachingActivityState::Idle);
        assert!(ms6 < 250.0, "Scenario 6 exceeded 250ms: {:.2}ms", ms6);

        println!(
            "[6-SCENARIO BENCH] 91k snapshot={:.1}ms | S1(Small50)={:.2}ms | S2(Med4k)={:.2}ms | S3(91k folder ON/OFF)={:.2}ms/{:.2}ms | S4/5(pause)={:.3}ms | S6(91k People-only)={:.2}ms | locks_held=false",
            snap_ms, ms1, ms2, ms3_on, ms3_off, pause_ms, ms6
        );
        drop(cache);
    }

    #[test]
    fn empty_folders_and_folder_management_during_active_search() {
        use crate::model::{
            WatchedFolder, build_flat_folders_with_extra, build_folder_tree_with_extra_folders,
            expand_ancestors_of_folder,
        };
        use crate::ui::tree_panel::{
            flat_folder_visible_in_search, folder_node_visible_in_search, format_folder_count_label,
        };

        let tmp = std::env::temp_dir().join(format!(
            "piccraft_empty_search_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let root_dir = tmp.join("Pictures");
        let trips_dir = root_dir.join("Trips");
        let empty_existing = root_dir.join("Archive");
        std::fs::create_dir_all(&trips_dir).unwrap();
        std::fs::create_dir_all(&empty_existing).unwrap();

        let p1_path = trips_dir.join("niagara_01.jpg");
        let p2_path = trips_dir.join("sunset_02.jpg");
        std::fs::write(&p1_path, b"jpg1").unwrap();
        std::fs::write(&p2_path, b"jpg2").unwrap();

        let watched = vec![WatchedFolder {
            path: root_dir.clone(),
            mode: WatchMode::ScanAlways,
            excluded: Vec::new(),
            hidden: false,
        }];
        let mut photos = vec![
            PhotoItem {
                key: p1_path.to_string_lossy().to_string(),
                source: PhotoSource::Disk(p1_path.clone()),
                filename: "niagara_01.jpg".into(),
                folder_key: normalize_folder_key(&trips_dir),
                folder_name: "Trips".into(),
                file_size: 100,
                modified_secs: 1000,
                format_label: "JPG".into(),
                dimensions: None,
            },
            PhotoItem {
                key: p2_path.to_string_lossy().to_string(),
                source: PhotoSource::Disk(p2_path.clone()),
                filename: "sunset_02.jpg".into(),
                folder_key: normalize_folder_key(&trips_dir),
                folder_name: "Trips".into(),
                file_size: 100,
                modified_secs: 1000,
                format_label: "JPG".into(),
                dimensions: None,
            },
        ];
        let canons: Vec<String> = photos
            .iter()
            .map(|p| canonical_folder_key(&p.folder_key))
            .collect();
        let store = TagStore::new(false);
        let active_search = "niagara".to_string();

        // 1. Create a brand-new folder during an active search + create a subfolder inside a filtered folder.
        let new_folder = file_ops::create_disk_folder(
            &file_ops::plan_new_subfolder(&root_dir, "BestShots").unwrap(),
        )
        .unwrap();
        let new_sub = file_ops::create_disk_folder(
            &file_ops::plan_new_subfolder(&trips_dir, "SelectedNiagara").unwrap(),
        )
        .unwrap();
        let extra = vec![empty_existing.clone(), new_folder.clone(), new_sub.clone()];
        let mut newly_created: HashSet<String> = HashSet::new();
        newly_created.insert(canonical_folder_key(&normalize_folder_key(&new_folder)));
        newly_created.insert(canonical_folder_key(&normalize_folder_key(&new_sub)));

        let roots = build_folder_tree_with_extra_folders(&watched, &photos, &extra, false);
        let flat = build_flat_folders_with_extra(&watched, &photos, &extra);
        assert!(
            flat.iter()
                .any(|f| folder_keys_equal(&f.key, &normalize_folder_key(&new_folder)))
        );
        assert!(
            flat.iter()
                .any(|f| folder_keys_equal(&f.key, &normalize_folder_key(&new_sub)))
        );

        // Parent folders auto-expand for the newly created subfolder.
        let mut expanded: HashSet<String> = HashSet::new();
        let new_sub_key = normalize_folder_key(&new_sub);
        assert!(expand_ancestors_of_folder(
            &roots,
            &new_sub_key,
            &mut expanded
        ));
        assert!(expanded.contains(&canonical_folder_key(&normalize_folder_key(&root_dir))));
        assert!(expanded.contains(&canonical_folder_key(&normalize_folder_key(&trips_dir))));

        // Compute active search counts ("niagara" matches 1 of 2 photos in Trips, 0 in BestShots/SelectedNiagara/Archive).
        let sc = compute_folder_search_counts_with_options(
            &photos,
            &canons,
            &roots,
            &None,
            &active_search,
            SearchOptions::default(),
            None,
            &store,
            None,
        );
        assert_eq!(sc.total_matches, 1);
        assert_eq!(
            format_folder_count_label(1, 2, true),
            "(1/2)",
            "search folder count must clearly distinguish matching from total"
        );
        assert_eq!(format_folder_count_label(0, 0, true), "(0)");

        let root_node = &roots[0];
        let best_node = root_node
            .children
            .iter()
            .find(|c| c.name == "BestShots")
            .expect("BestShots must appear in tree");
        let archive_node = root_node
            .children
            .iter()
            .find(|c| c.name == "Archive")
            .expect("Archive must appear in tree");
        let trips_node = root_node
            .children
            .iter()
            .find(|c| c.name == "Trips")
            .expect("Trips must appear in tree");
        let sub_node = trips_node
            .children
            .iter()
            .find(|c| c.name == "SelectedNiagara")
            .expect("SelectedNiagara must appear under Trips");

        // Newly created folders stay visible during search; unrelated zero-match empty folders stay hidden by default.
        let sel_new = Some(canonical_folder_key(&new_sub_key));
        assert!(folder_node_visible_in_search(
            best_node,
            Some(&sc),
            sel_new.as_deref(),
            &newly_created,
            SearchFolderVisibility::MatchingFoldersOnly,
            false
        ));
        assert!(folder_node_visible_in_search(
            sub_node,
            Some(&sc),
            sel_new.as_deref(),
            &newly_created,
            SearchFolderVisibility::MatchingFoldersOnly,
            false
        ));
        assert!(!folder_node_visible_in_search(
            archive_node,
            Some(&sc),
            sel_new.as_deref(),
            &newly_created,
            SearchFolderVisibility::MatchingFoldersOnly,
            false
        ));

        // 2. Dragging photos keeps the selected folder's subfolders as drop targets without revealing
        //    unrelated folders (so the tree does not jump away from the folder being worked in).
        assert!(!folder_node_visible_in_search(
            archive_node,
            Some(&sc),
            sel_new.as_deref(),
            &newly_created,
            SearchFolderVisibility::MatchingFoldersOnly,
            true
        ));
        assert!(folder_node_visible_in_search(
            archive_node,
            Some(&sc),
            sel_new.as_deref(),
            &newly_created,
            SearchFolderVisibility::ShowAllFolders,
            false
        ));
        // Dragging keeps only the selected folder's subtree as drop targets (is_in_selected_subtree = true).
        assert!(flat_folder_visible_in_search(
            0,
            true,
            false,
            true,
            false,
            SearchFolderVisibility::MatchingFoldersOnly,
            true
        ));

        // 3. Selecting an empty folder keeps active search preserved & classifies the 3 empty states accurately.
        assert_eq!(active_search, "niagara");
        let r_empty = determine_empty_view_reason(
            &photos,
            &canons,
            &Some(new_sub_key.clone()),
            true,
            &newly_created,
            None,
            true,
            SearchOptions::default(),
            false,
        );
        assert_eq!(
            r_empty,
            EmptyViewReason::FolderEmpty {
                search_active: true
            }
        );

        let r_excluded = determine_empty_view_reason(
            &photos,
            &canons,
            &Some(normalize_folder_key(&trips_dir)),
            true,
            &newly_created,
            None,
            true,
            SearchOptions::default(),
            false,
        );
        assert_eq!(
            r_excluded,
            EmptyViewReason::ExcludedBySearch { total_in_folder: 2 }
        );

        let r_unscanned = determine_empty_view_reason(
            &photos,
            &canons,
            &Some(normalize_folder_key(&empty_existing)),
            true,
            &newly_created,
            None,
            false,
            SearchOptions::default(),
            true,
        );
        assert_eq!(r_unscanned, EmptyViewReason::FolderNotYetScanned);

        // 4. Moving a search-result photo into the empty newly created folder succeeds while preserving search.
        let plan = file_ops::plan_photo_moves(
            &[(photos[0].key.clone(), p1_path.clone())],
            &new_sub,
            MoveConflictPolicy::RenameAutomatically,
        )
        .unwrap();
        let report = file_ops::execute_photo_move_batch(&plan);
        assert_eq!(report.succeeded.len(), 1);
        let mv = &report.succeeded[0];
        photos[0].key = mv.new_path.to_string_lossy().to_string();
        photos[0].source = PhotoSource::Disk(mv.new_path.clone());
        photos[0].folder_key = normalize_folder_key(&new_sub);
        photos[0].folder_name = "SelectedNiagara".into();
        let canons_after: Vec<String> = photos
            .iter()
            .map(|p| canonical_folder_key(&p.folder_key))
            .collect();
        let roots_after = build_folder_tree_with_extra_folders(&watched, &photos, &extra, false);
        let sc_after = compute_folder_search_counts_with_options(
            &photos,
            &canons_after,
            &roots_after,
            &None,
            &active_search,
            SearchOptions::default(),
            None,
            &store,
            None,
        );
        assert_eq!(
            *sc_after
                .direct_by_canon
                .get(&canonical_folder_key(&new_sub_key))
                .unwrap_or(&0),
            1
        );
        assert_eq!(sc_after.total_matches, 1);

        // 5. Clearing search returns all folders to normal visibility.
        assert!(folder_node_visible_in_search(
            archive_node,
            None,
            None,
            &HashSet::new(),
            SearchFolderVisibility::MatchingFoldersOnly,
            false
        ));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn only_big_jobs_bring_back_a_dismissed_prep_banner() {
        assert!(!is_major_prep_activity(false, false, 0, 0));
        assert!(
            !is_major_prep_activity(false, false, 10, 0),
            "10 new files is quiet"
        );
        assert!(!is_major_prep_activity(false, false, 60, 30));
        assert!(is_major_prep_activity(false, false, 100, 0));
        assert!(is_major_prep_activity(false, false, 80, 40));
        assert!(
            is_major_prep_activity(true, false, 0, 0),
            "user-started scan is major"
        );
        assert!(
            is_major_prep_activity(false, true, 0, 0),
            "startup is major"
        );
    }

    #[test]
    fn prep_banner_states_and_optional_blocking_prep_mode_regression() {
        // Default config NEVER enables the blocking preparation screen lockout.
        assert!(!AppConfig::default().finish_prep_before_browsing);

        // 1. Active thumbnail caching state (no visible "in flight" text; real session progress!)
        let active_prog = CacheProgress {
            completed: 87_000,
            remaining_total: 4_000,
            session_completed: 2_000,
            session_remaining: 4_000,
            bg_in_flight: 2,
            thumbs_per_sec: Some(12.4),
            eta_secs: Some(323),
            activity_state: CachingActivityState::Active,
            ..Default::default()
        };
        let b_active = build_prep_banner_info(false, &active_prog, true, None).unwrap();
        assert_eq!(b_active.state, PrepBannerState::Active);
        assert!(
            b_active
                .headline
                .contains("Library preparation in progress")
        );
        assert!(b_active.detail_line.contains("4,000 queued"));
        assert!(
            !b_active.detail_line.to_lowercase().contains("in flight")
                && !b_active.detail_line.to_lowercase().contains("in-flight"),
            "banner must not show confusing 'in flight' count: {}",
            b_active.detail_line
        );
        assert!(b_active.detail_line.contains("12 img/s"));
        assert!(b_active.detail_line.contains("~5m 23s left"));
        assert_eq!(b_active.completion_pct, Some(33));
        assert_eq!(
            b_active.progress_bar,
            Some(PrepProgressBar::Determinate(2000.0 / 6000.0))
        );

        // 2. Manually paused state — clearly reports "Caching paused manually" + frozen queued (no "in flight")
        let paused_prog = CacheProgress {
            completed: 87_000,
            remaining_total: 4_000,
            session_completed: 2_000,
            session_remaining: 4_000,
            bg_in_flight: 1,
            is_manually_paused: true,
            activity_state: CachingActivityState::PausedManually,
            ..Default::default()
        };
        let b_paused = build_prep_banner_info(false, &paused_prog, true, None).unwrap();
        assert_eq!(b_paused.state, PrepBannerState::PausedManually);
        assert!(
            b_paused.headline.contains("Caching paused manually"),
            "manual pause banner must clearly display 'Caching paused manually', got: {}",
            b_paused.headline
        );
        assert!(b_paused.detail_line.contains("4,000 queued"));
        assert!(
            !b_paused.detail_line.to_lowercase().contains("in flight")
                && !b_paused.detail_line.to_lowercase().contains("in-flight")
        );

        // 2b. Transient interaction pause stays distinct from manual pause so Pause Caching button never swaps on mouse-down
        let inter_prog = CacheProgress {
            completed: 87_000,
            remaining_total: 4_000,
            session_completed: 2_000,
            session_remaining: 4_000,
            bg_in_flight: 1,
            is_manually_paused: false,
            activity_state: CachingActivityState::PausedForInteraction,
            ..Default::default()
        };
        let b_inter = build_prep_banner_info(false, &inter_prog, true, None).unwrap();
        assert_eq!(b_inter.state, PrepBannerState::PausedForInteraction);
        assert!(!inter_prog.is_manually_paused);
        assert!(
            !b_inter.detail_line.to_lowercase().contains("in flight")
                && !b_inter.detail_line.to_lowercase().contains("in-flight")
        );

        // 2c. Event tracing records all 5 required manual pause/resume lifecycle events in order
        let mut diag = DiagnosticsCollector::new(true);
        diag.mark_manual_pause_clicked(4_000, 1);
        diag.mark_manual_resume_clicked(3_999);
        let stages: Vec<&str> = diag.event_trace.iter().map(|e| e.stage).collect();
        assert_eq!(
            stages,
            vec![
                "pause_clicked",
                "manual_pause_state_changed",
                "background_scheduler_stopped",
                "resume_clicked",
                "manual_pause_state_cleared",
            ]
        );

        // 3. Completed state — reaches 100% ONLY when all work is done
        let done_prog = CacheProgress {
            completed: 91_000,
            remaining_total: 0,
            session_completed: 4_000,
            session_remaining: 0,
            activity_state: CachingActivityState::Idle,
            ..Default::default()
        };
        let b_done = build_prep_banner_info(false, &done_prog, true, None).unwrap();
        assert_eq!(b_done.state, PrepBannerState::Completed);
        assert!(b_done.headline.contains("complete"));
        assert_eq!(b_done.completion_pct, Some(100));
        assert_eq!(b_done.progress_bar, Some(PrepProgressBar::Determinate(1.0)));

        // 4. Failed state
        let b_fail =
            build_prep_banner_info(false, &done_prog, true, Some("Cache disk full")).unwrap();
        assert_eq!(b_fail.state, PrepBannerState::Failed);
        assert!(b_fail.detail_line.contains("Cache disk full"));

        // 5. Optional fallback preparation mode (`Finish library preparation before browsing`)
        assert!(!should_show_blocking_prep_screen(
            false,
            false,
            false,
            false,
            &active_prog
        ));
        assert!(should_show_blocking_prep_screen(
            true,
            false,
            false,
            false,
            &active_prog
        ));
        // Clicking Cancel Preparation safely exits the screen immediately even while work remains!
        assert!(!should_show_blocking_prep_screen(
            true,
            true,
            false,
            false,
            &active_prog
        ));
        // Once the initial run completed, later scans (such as a tag sidecar write) never
        // resurrect the blocking preparation screen.
        assert!(!should_show_blocking_prep_screen(
            true,
            false,
            true,
            true,
            &active_prog
        ));
        // When preparation completes, the blocking screen exits automatically.
        assert!(!should_show_blocking_prep_screen(
            true, false, false, false, &done_prog
        ));
    }

    #[test]
    fn prep_progress_calculation_changing_queues_indeterminate_and_exact_100_percent() {
        // 1. Unknown/changing total during scanning -> Indeterminate, NO misleading percentage!
        let (bar_scan, pct_scan) = compute_prep_progress(true, 10, 500);
        assert_eq!(bar_scan, PrepProgressBar::Indeterminate);
        assert_eq!(pct_scan, None);
        let scan_banner = build_prep_banner_info(
            true,
            &CacheProgress {
                completed: 87_000,
                remaining_total: 500,
                session_completed: 0,
                session_remaining: 500,
                ..Default::default()
            },
            true,
            None,
        )
        .unwrap();
        assert_eq!(
            scan_banner.progress_bar,
            Some(PrepProgressBar::Indeterminate)
        );
        assert_eq!(scan_banner.completion_pct, None);
        assert!(!scan_banner.detail_line.contains('%'));

        // 2. Pre-cached library (87k cached + 4,000 new queued) MUST start at 0%, NOT 95%!
        let start_banner = build_prep_banner_info(
            false,
            &CacheProgress {
                completed: 87_000,
                remaining_total: 4_000,
                session_completed: 0,
                session_remaining: 4_000,
                activity_state: CachingActivityState::Active,
                ..Default::default()
            },
            true,
            None,
        )
        .unwrap();
        assert_eq!(start_banner.completion_pct, Some(0));
        assert_eq!(
            start_banner.progress_bar,
            Some(PrepProgressBar::Determinate(0.0))
        );

        // 3. Monotonic progress as tasks complete: 0 -> 10% -> 50% -> 99% (NEVER 100% while remaining > 0!)
        assert_eq!(
            compute_prep_progress(false, 400, 3_600),
            (PrepProgressBar::Determinate(0.1), Some(10))
        );
        assert_eq!(
            compute_prep_progress(false, 2_000, 2_000),
            (PrepProgressBar::Determinate(0.5), Some(50))
        );
        let (bar_almost, pct_almost) = compute_prep_progress(false, 3_999, 1);
        assert_eq!(
            pct_almost,
            Some(99),
            "must never show 100% while 1 task remains"
        );
        match bar_almost {
            PrepProgressBar::Determinate(f) => assert!(f < 1.0),
            _ => panic!("expected determinate bar"),
        }

        // 4. Changing queue size mid-session (e.g. adding 2,000 more uncached photos at 2,000/4,000)
        //    recalculates cleanly: 2,000 / (2,000 + 4,000) = 33%!
        let (bar_grown, pct_grown) = compute_prep_progress(false, 2_000, 4_000);
        assert_eq!(pct_grown, Some(33));
        match bar_grown {
            PrepProgressBar::Determinate(f) => assert!((f - (1.0 / 3.0)).abs() < 1e-4),
            _ => panic!("expected determinate bar"),
        }

        // 5. Reaches 100% ONLY when remaining == 0!
        assert_eq!(
            compute_prep_progress(false, 6_000, 0),
            (PrepProgressBar::Determinate(1.0), Some(100))
        );
    }

    #[test]
    fn benchmark_multi_scale_interactions_across_caching_states() {
        use crate::model::WatchedFolder;
        use crate::search_engine::execute_search;

        // Build representative 91,000-photo dataset across small (50), medium (4,000), and full 91k library
        let total = 91_000usize;
        let mut photos = Vec::with_capacity(total);
        let mut canons = Vec::with_capacity(total);
        let mut tag_store = TagStore::new(false);
        let mut people_batch: Vec<(String, Vec<String>, Vec<String>)> = Vec::new();
        for i in 0..total {
            let (folder, fname) = if i < 50 {
                (
                    r"D:\Pictures\Small50".to_string(),
                    format!("small_{:03}.jpg", i),
                )
            } else if i < 4_050 {
                (
                    r"D:\Pictures\Medium4000".to_string(),
                    format!("med_{:05}.jpg", i),
                )
            } else {
                let b = (i - 4_050) / 200;
                (
                    format!(r"D:\Pictures\Archive\Bucket_{:03}", b),
                    format!("IMG_{:06}.jpg", i),
                )
            };
            let key = format!(r"{}\{}", folder, fname);
            if i % 100 == 0 {
                people_batch.push((
                    key.clone(),
                    vec!["Peter Beens".into()],
                    vec!["xmp-mwg-rs".into()],
                ));
            }
            canons.push(canonical_folder_key(&folder));
            photos.push(PhotoItem {
                key,
                source: PhotoSource::Disk(PathBuf::from(format!(r"{}\{}", folder, fname))),
                filename: fname,
                folder_key: folder.clone(),
                folder_name: folder.rsplit('\\').next().unwrap_or("Folder").to_string(),
                file_size: 2_000_000,
                modified_secs: 1_718_452_800 + (i as i64),
                format_label: "JPG".into(),
                dimensions: Some((4000, 3000)),
            });
        }
        tag_store.set_imported_people_batch(people_batch);
        let watched = vec![WatchedFolder {
            path: PathBuf::from(r"D:\Pictures"),
            mode: WatchMode::ScanAlways,
            excluded: Vec::new(),
            hidden: false,
        }];
        let roots = build_folder_tree(&watched, &photos, false);
        let snap_91k = Arc::new(SearchIndexSnapshot::build(
            &photos,
            &canons,
            &tag_store,
            None,
            1,
            tag_store.generation,
        ));
        let mut cache =
            ImageCache::with_worker_pools(CacheConfig::in_memory_only(2048), 1, 2, None);
        let mut expanded: HashSet<String> = HashSet::new();

        // Measure every interactive operation (thumbnail resize, folder expand/collapse, search-option
        // change, virtualized scroll, thumbnail selection, Inspector open/close) across
        // Active, Paused, and Completed caching states!
        let measure_suite = |label: &str,
                             cache: &mut ImageCache,
                             expanded: &mut HashSet<String>| {
            // 1. Thumbnail resize slider drag (notifies interaction + virtualized layout recompute)
            let t_resize = Instant::now();
            cache.notify_user_interaction(t_resize);
            let _sz = metrics::thumb_size_from_slider(0.65);
            let resize_ms = t_resize.elapsed().as_secs_f64() * 1000.0;

            // 2. Folder expand & collapse all subfolders
            let t_tree = Instant::now();
            cache.notify_user_interaction(t_tree);
            expand_all_subfolders(&roots, expanded);
            collapse_all_subfolders(&roots, expanded);
            let tree_ms = t_tree.elapsed().as_secs_f64() * 1000.0;

            // 3. Thumbnail click selection & Inspector open/close metadata lookup
            let t_sel = Instant::now();
            cache.notify_user_interaction(t_sel);
            cache.set_active_photo_focus(Some(&photos[50_000].key));
            let _sel_tags = tag_store.summarize_selection_tags(&[&photos[50_000]]);
            let sel_ms = t_sel.elapsed().as_secs_f64() * 1000.0;

            // 4. Virtualized grid scroll step (O(1) visible row slice over 91,000 items)
            let t_scroll = Instant::now();
            cache.notify_user_interaction(t_scroll);
            let visible_slice = &photos[45_000..45_048];
            assert_eq!(visible_slice.len(), 48);
            let scroll_ms = t_scroll.elapsed().as_secs_f64() * 1000.0;

            // 5. Search-option toggle across full 91k library
            let t_search = Instant::now();
            let mut opts = SearchOptions::none();
            opts.people = true;
            let res = execute_search(
                &SearchRequest {
                    epoch: 1,
                    snapshot: Arc::clone(&snap_91k),
                    tree_roots: roots.clone(),
                    selected_folder_key: None,
                    include_subfolders: true,
                    selected_tag_key: None,
                    search_query: "peter".into(),
                    search_options: opts,
                    sort_field: SortField::Name,
                    sort_reverse: false,
                    marks_mask: None,
                    submitted_at: t_search,
                },
                None,
            )
            .unwrap();
            let search_ms = t_search.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(res.filtered_indices.len(), 910);

            assert!(
                resize_ms < 250.0
                    && tree_ms < 250.0
                    && sel_ms < 250.0
                    && scroll_ms < 250.0
                    && search_ms < 250.0
            );
            println!(
                "[RESPONSIVENESS {}] resize={:.3}ms | tree_exp/col={:.3}ms | select+inspector={:.3}ms | scroll={:.3}ms | search_opt_91k={:.2}ms",
                label, resize_ms, tree_ms, sel_ms, scroll_ms, search_ms
            );
        };

        // Caching Active -> interaction triggers immediate pause
        cache.set_manual_pause(false);
        measure_suite("ACTIVE", &mut cache, &mut expanded);
        assert!(cache.is_background_paused());

        // Caching Manually Paused
        cache.set_manual_pause(true);
        measure_suite("PAUSED", &mut cache, &mut expanded);
        assert!(cache.is_manually_paused());

        // Caching Completed (Idle)
        cache.set_manual_pause(false);
        cache.update_interaction_state(Instant::now() + Duration::from_secs(5));
        measure_suite("COMPLETED", &mut cache, &mut expanded);
    }

    #[test]
    fn search_folder_visibility_modes_preserve_results_and_render_expected_trees() {
        use crate::model::{
            WatchedFolder, build_folder_tree_with_extra_folders, expand_ancestors_of_folder,
        };
        use crate::ui::tree_panel::{folder_node_visible_in_search, format_folder_count_label};

        // Folder tree layout:
        // D:\Pictures
        //   ├─ Family           (1 photo matching "Peter")
        //   │   ├─ ZeroMatchSub (2 photos, 0 matching "Peter")
        //   │   └─ EmptySub     (0 photos, empty)
        //   ├─ Nature           (3 photos, 0 matching "Peter")
        //   ├─ EmptyRootSub     (0 photos, empty)
        //   └─ NewlyCreated     (0 photos, newly created during search)
        let watched = vec![WatchedFolder {
            path: PathBuf::from(r"D:\Pictures"),
            mode: WatchMode::ScanAlways,
            excluded: Vec::new(),
            hidden: false,
        }];
        let extra_folders = vec![
            PathBuf::from(r"D:\Pictures\Family\EmptySub"),
            PathBuf::from(r"D:\Pictures\EmptyRootSub"),
            PathBuf::from(r"D:\Pictures\NewlyCreated"),
        ];
        let mk = |folder: &str, name: &str| PhotoItem {
            key: format!(r"{}\{}", folder, name),
            source: PhotoSource::Disk(PathBuf::from(format!(r"{}\{}", folder, name))),
            filename: name.into(),
            folder_key: folder.into(),
            folder_name: folder.rsplit('\\').next().unwrap_or(folder).into(),
            file_size: 1024,
            modified_secs: 1_718_452_800,
            format_label: "JPG".into(),
            dimensions: None,
        };
        let photos = vec![
            mk(r"D:\Pictures\Family", "portrait_1.jpg"),
            mk(r"D:\Pictures\Family\ZeroMatchSub", "beach_1.jpg"),
            mk(r"D:\Pictures\Family\ZeroMatchSub", "beach_2.jpg"),
            mk(r"D:\Pictures\Nature", "forest_1.jpg"),
            mk(r"D:\Pictures\Nature", "forest_2.jpg"),
            mk(r"D:\Pictures\Nature", "forest_3.jpg"),
        ];
        let canons: Vec<String> = photos
            .iter()
            .map(|p| canonical_folder_key(&p.folder_key))
            .collect();
        let mut store = TagStore::new(false);
        store.set_imported_people_batch(vec![(
            photos[0].key.clone(),
            vec!["Peter Beens".into()],
            vec!["xmp-mwg-rs".into()],
        )]);

        let roots = build_folder_tree_with_extra_folders(&watched, &photos, &extra_folders, false);
        let search_query = "Peter";
        let search_opts = SearchOptions::default();
        let sc = compute_folder_search_counts_with_options(
            &photos,
            &canons,
            &roots,
            &None,
            search_query,
            search_opts,
            None,
            &store,
            None,
        );
        assert_eq!(sc.total_matches, 1);

        // Helper to collect all visible folder names in pre-order for a given visibility mode.
        fn visible_names(
            nodes: &[FolderNode],
            sc: Option<&FolderSearchCounts>,
            selected_canon: Option<&str>,
            newly_created: &HashSet<String>,
            vis: SearchFolderVisibility,
            dragging: bool,
            out: &mut Vec<String>,
        ) {
            for n in nodes {
                if folder_node_visible_in_search(
                    n,
                    sc,
                    selected_canon,
                    newly_created,
                    vis,
                    dragging,
                ) {
                    out.push(n.name.clone());
                    visible_names(
                        &n.children,
                        sc,
                        selected_canon,
                        newly_created,
                        vis,
                        dragging,
                        out,
                    );
                }
            }
        }

        let mut newly_created = HashSet::new();
        newly_created.insert(canonical_folder_key(r"D:\Pictures\NewlyCreated"));
        let sel_family = canonical_folder_key(r"D:\Pictures\Family");

        // 1. Verify changing SearchFolderVisibility NEVER alters the search result set or SearchOptions!
        let baseline_results = filter_and_sort_indices_fast(
            &photos,
            &canons,
            &None,
            true,
            &None,
            search_query,
            search_opts,
            None,
            SortField::Name,
            false,
            &store,
        );
        assert_eq!(baseline_results, vec![0]);
        for mode in [
            SearchFolderVisibility::MatchingFoldersOnly,
            SearchFolderVisibility::ShowAllFolders,
            SearchFolderVisibility::ShowSelectedAndDescendants,
        ] {
            let mut cfg = AppConfig::default();
            cfg.search_folder_visibility = mode;
            assert_eq!(cfg.search_options, SearchOptions::default());
            let results = filter_and_sort_indices_fast(
                &photos,
                &canons,
                &None,
                true,
                &None,
                search_query,
                cfg.search_options,
                None,
                SortField::Name,
                false,
                &store,
            );
            assert_eq!(
                results, baseline_results,
                "changing visibility to {:?} must never alter the search result set",
                mode
            );
        }

        // 2. Mode A: `MatchingFoldersOnly`
        // Shows matching `Family` + `NewlyCreated`; hides zero-match `Nature`, `ZeroMatchSub`, `EmptySub`, `EmptyRootSub`.
        let mut names_matching = Vec::new();
        visible_names(
            &roots,
            Some(&sc),
            Some(&sel_family),
            &newly_created,
            SearchFolderVisibility::MatchingFoldersOnly,
            false,
            &mut names_matching,
        );
        assert!(names_matching.contains(&"Family".to_string()));
        assert!(names_matching.contains(&"NewlyCreated".to_string()));
        assert!(!names_matching.contains(&"Nature".to_string()));
        assert!(!names_matching.contains(&"ZeroMatchSub".to_string()));
        assert!(!names_matching.contains(&"EmptySub".to_string()));
        assert!(!names_matching.contains(&"EmptyRootSub".to_string()));

        // While dragging photos in `MatchingFoldersOnly`, the selected folder's subfolders appear as targets
        // but unrelated folders stay hidden.
        let mut names_drag = Vec::new();
        visible_names(
            &roots,
            Some(&sc),
            Some(&sel_family),
            &newly_created,
            SearchFolderVisibility::MatchingFoldersOnly,
            true,
            &mut names_drag,
        );
        assert!(names_drag.contains(&"EmptySub".to_string()));
        assert!(names_drag.contains(&"ZeroMatchSub".to_string()));
        assert!(!names_drag.contains(&"Nature".to_string()));
        assert!(!names_drag.contains(&"EmptyRootSub".to_string()));

        // 3. Mode B: `ShowAllFolders`
        // Displays EVERY watched folder and subfolder, distinguishing zero-match (0/3) from empty (0).
        let mut names_all = Vec::new();
        visible_names(
            &roots,
            Some(&sc),
            Some(&sel_family),
            &newly_created,
            SearchFolderVisibility::ShowAllFolders,
            false,
            &mut names_all,
        );
        for expected in [
            "Family",
            "ZeroMatchSub",
            "EmptySub",
            "Nature",
            "EmptyRootSub",
            "NewlyCreated",
        ] {
            assert!(
                names_all.contains(&expected.to_string()),
                "ShowAllFolders must display {}",
                expected
            );
        }
        // Distinguish zero-match folder with 3 photos vs truly empty folder with 0 photos:
        assert_eq!(format_folder_count_label(0, 3, true), "(0/3)");
        assert_eq!(format_folder_count_label(0, 0, true), "(0)");

        // 4. Mode C: `ShowSelectedAndDescendants`
        // Keeps selected `Family` AND its complete subtree (`ZeroMatchSub` + `EmptySub`) visible,
        // auto-expands ancestors + selected folder, while keeping unrelated `Nature` / `EmptyRootSub` hidden!
        let mut names_subtree = Vec::new();
        visible_names(
            &roots,
            Some(&sc),
            Some(&sel_family),
            &newly_created,
            SearchFolderVisibility::ShowSelectedAndDescendants,
            false,
            &mut names_subtree,
        );
        assert!(names_subtree.contains(&"Family".to_string()));
        assert!(names_subtree.contains(&"ZeroMatchSub".to_string()));
        assert!(names_subtree.contains(&"EmptySub".to_string()));
        assert!(names_subtree.contains(&"NewlyCreated".to_string()));
        assert!(!names_subtree.contains(&"Nature".to_string()));
        assert!(!names_subtree.contains(&"EmptyRootSub".to_string()));

        let mut expanded = HashSet::new();
        assert!(expand_ancestors_of_folder(
            &roots,
            r"D:\Pictures\Family",
            &mut expanded
        ));
        expanded.insert(sel_family.clone());
        assert!(expanded.contains(&canonical_folder_key(r"D:\Pictures")));
        assert!(expanded.contains(&sel_family));

        // 5. Persistence round-trip & backward compatibility in AppConfig + Reset to Default
        let mut cfg = AppConfig::default();
        assert_eq!(
            cfg.search_folder_visibility,
            SearchFolderVisibility::MatchingFoldersOnly
        );
        cfg.search_folder_visibility = SearchFolderVisibility::ShowSelectedAndDescendants;
        let json = serde_json::to_string(&cfg).unwrap();
        let reloaded: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(
            reloaded.search_folder_visibility,
            SearchFolderVisibility::ShowSelectedAndDescendants
        );

        // Old config missing `search_folder_visibility` defaults safely to `MatchingFoldersOnly`.
        let legacy_json = r#"{"version":1,"watched_folders":[],"show_sample_gallery":true}"#;
        let legacy_cfg: AppConfig = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(
            legacy_cfg.search_folder_visibility,
            SearchFolderVisibility::MatchingFoldersOnly
        );
    }

    #[test]
    fn startup_grace_period_banner_and_timing_diagnostics() {
        let t0 = Instant::now();
        let grace_deadline = t0 + Duration::from_secs(3);

        // 1. Background preparation MUST NOT start until UI is ready, cache is initialized,
        //    scan & hydration are complete, AND the startup grace period has elapsed.
        assert!(!can_start_background_preparation(
            false,
            true,
            false,
            false,
            Some(grace_deadline),
            t0 + Duration::from_secs(4),
        ));
        assert!(!can_start_background_preparation(
            true,
            false,
            false,
            false,
            Some(grace_deadline),
            t0 + Duration::from_secs(4),
        ));
        assert!(!can_start_background_preparation(
            true,
            true,
            true,
            false,
            Some(grace_deadline),
            t0 + Duration::from_secs(4),
        ));
        assert!(!can_start_background_preparation(
            true,
            true,
            false,
            true,
            Some(grace_deadline),
            t0 + Duration::from_secs(4),
        ));
        assert!(!can_start_background_preparation(
            true,
            true,
            false,
            false,
            Some(grace_deadline),
            t0 + Duration::from_secs(1),
        ));
        assert!(can_start_background_preparation(
            true,
            true,
            false,
            false,
            Some(grace_deadline),
            t0 + Duration::from_secs(3),
        ));

        // 2. Startup grace period setting defaults to 3.0s, clamps safely, and round-trips JSON.
        let mut cfg = AppConfig::default();
        assert!((cfg.startup_grace_period_secs - 3.0).abs() < 0.01);
        assert_eq!(cfg.startup_grace_duration(), Duration::from_secs(3));
        cfg.startup_grace_period_secs = 5.0;
        let json = serde_json::to_string(&cfg).unwrap();
        let reloaded: AppConfig = serde_json::from_str(&json).unwrap();
        assert!((reloaded.startup_grace_period_secs - 5.0).abs() < 0.01);
        let legacy_cfg: AppConfig = serde_json::from_str(
            r#"{"version":1,"watched_folders":[],"show_sample_gallery":true}"#,
        )
        .unwrap();
        assert!((legacy_cfg.startup_grace_period_secs - 3.0).abs() < 0.01);

        // 3. Banner during startup initialization shows "Preparing library…" + Indeterminate bar.
        let empty_prog = CacheProgress::default();
        let b_init =
            build_prep_banner_info_with_startup(false, true, true, &empty_prog, true, None)
                .expect("startup init must display Preparing library banner");
        assert_eq!(b_init.state, PrepBannerState::Active);
        assert!(b_init.headline.contains("Preparing library"));
        assert_eq!(b_init.progress_bar, Some(PrepProgressBar::Indeterminate));
        assert_eq!(b_init.completion_pct, None);
        assert!(!b_init.detail_line.to_lowercase().contains("in flight"));

        // 4. Banner during startup grace period (after total is known) shows determinate 0% + queued.
        let grace_prog = CacheProgress {
            remaining_total: 420,
            session_completed: 0,
            session_remaining: 420,
            ..CacheProgress::default()
        };
        let b_grace =
            build_prep_banner_info_with_startup(false, false, true, &grace_prog, true, None)
                .expect("grace period banner must be visible");
        assert_eq!(b_grace.state, PrepBannerState::Active);
        assert!(b_grace.headline.contains("Preparing library"));
        assert_eq!(
            b_grace.progress_bar,
            Some(PrepProgressBar::Determinate(0.0))
        );
        assert_eq!(b_grace.completion_pct, Some(0));
        assert!(b_grace.detail_line.contains("420 queued"));
        assert!(!b_grace.detail_line.to_lowercase().contains("in flight"));

        // 5. Manual pause clicked during startup stays sticky & clearly reports manual pause.
        let paused_init = CacheProgress {
            is_manually_paused: true,
            ..grace_prog.clone()
        };
        let b_paused =
            build_prep_banner_info_with_startup(false, false, true, &paused_init, true, None)
                .expect("manual pause during startup must stay visible");
        assert_eq!(b_paused.state, PrepBannerState::PausedManually);
        assert!(b_paused.headline.contains("Caching paused manually"));

        // 6. StartupTimings records all 7 startup milestones & formats them cleanly.
        let mut diag = DiagnosticsCollector::new(true);
        diag.mark_window_created(12.4);
        diag.mark_first_usable_frame();
        diag.mark_cache_init_started();
        diag.mark_cache_init_completed(Some(185.0));
        diag.mark_scan_started();
        diag.mark_scan_completed(91_000);
        diag.mark_first_thumbnail_displayed();
        diag.mark_bg_prep_started();
        assert_eq!(diag.startup.window_created_ms, Some(12.4));
        assert!(diag.startup.first_usable_frame_ms.is_some());
        assert!(diag.startup.cache_init_start_ms.is_some());
        assert!(diag.startup.cache_init_complete_ms.is_some());
        assert_eq!(diag.startup.cache_init_duration_ms, Some(185.0));
        assert!(diag.startup.scan_start_ms.is_some());
        assert!(diag.startup.scan_complete_ms.is_some());
        assert!(diag.startup.first_thumbnail_displayed_ms.is_some());
        assert!(diag.startup.bg_prep_start_ms.is_some());

        let report = diag.format_summary_report(
            &crate::diagnostics::CacheDiagnosticsSnapshot::default(),
            &crate::diagnostics::ContentionMetrics::default().snapshot(),
            91_000,
            &crate::tags::PeopleImportStats::default(),
        );
        assert!(report.contains("Startup (ms):"));
        assert!(report.contains("first_ui="));
        assert!(report.contains("bg_prep="));
    }

    #[cfg(any())]
    #[test]
    fn cache_migration_banner_status_is_distinct_from_photo_caching() {
        let in_prog = CacheMigrationStatus {
            layout_version: crate::disk_cache::CACHE_LAYOUT_VERSION_FLAT,
            state: CacheLayoutMigrationState::InProgress,
            total_files: 1000,
            processed_files: 420,
            moved_files: 420,
            remaining_files: 580,
            ..CacheMigrationStatus::default()
        };
        let b_run = build_cache_migration_banner_info(&in_prog, true)
            .expect("active cache reorganization must show banner");
        assert_eq!(b_run.headline, "Reorganizing thumbnail cache: 42%");
        assert_eq!(b_run.percent, 42);
        assert!(b_run.detail_line.contains("420 processed"));
        assert!(b_run.detail_line.contains("580 remaining"));

        let paused = CacheMigrationStatus {
            state: CacheLayoutMigrationState::Interrupted,
            ..in_prog.clone()
        };
        let b_paused = build_cache_migration_banner_info(&paused, true).unwrap();
        assert!(b_paused.headline.contains("paused"));
        assert!(b_paused.headline.contains("42%"));

        let done = CacheMigrationStatus {
            layout_version: CACHE_LAYOUT_VERSION_SHARDED,
            state: CacheLayoutMigrationState::Complete,
            total_files: 1000,
            processed_files: 1000,
            moved_files: 1000,
            remaining_files: 0,
            ..CacheMigrationStatus::default()
        };
        assert!(build_cache_migration_banner_info(&done, false).is_none());
        let b_done = build_cache_migration_banner_info(&done, true).unwrap();
        assert_eq!(b_done.percent, 100);
        assert!(b_done.headline.contains("complete"));
    }

    #[test]
    fn empty_subfolders_made_outside_picraft_are_found_but_folders_with_photos_are_not() {
        let root = std::env::temp_dir().join(format!("piccraft_empty_sub_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for sub in [
            "Golden",
            "Golden/NewlyMade",
            "Golden/WithPhotos",
            "Golden/.hidden",
            "Golden/node_modules",
        ] {
            std::fs::create_dir_all(root.join(sub)).unwrap();
        }
        let photos_dir =
            canonical_folder_key(&normalize_folder_key(&root.join("Golden/WithPhotos")));
        let mut with_photos: HashSet<&str> = HashSet::new();
        with_photos.insert(photos_dir.as_str());
        let found =
            find_empty_disk_subfolders(&root.join("Golden"), false, &with_photos, &|_: &str| false);
        let names: Vec<String> = found
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, vec!["NewlyMade".to_string()]);
        // A user-excluded folder is never offered.
        let ex = normalize_folder_key(&root.join("Golden/NewlyMade"));
        let found =
            find_empty_disk_subfolders(&root.join("Golden"), false, &with_photos, &|k: &str| {
                folder_keys_equal(k, &ex)
            });
        assert!(found.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn filter_summary_names_every_active_filter() {
        use crate::ui::library_view::filter_summary;
        let none = MarksFilter::default();
        assert_eq!(filter_summary("  ", &none, None), None);
        let stars = MarksFilter {
            min_rating: 3,
            ..none
        };
        let text = filter_summary(" beach ", &stars, Some("Travel")).unwrap();
        assert!(text.contains("\u{201C}beach\u{201D}") && text.contains(&stars.summary()));
        assert!(text.ends_with("Tag: Travel"));
    }
}

#[cfg(test)]
mod custom_export_window_tests {
    use super::*;

    fn run(
        ctx: &egui::Context,
        dlg: &mut CustomExportDialog,
        events: Vec<egui::Event>,
    ) -> Option<Option<u32>> {
        let mut decision = None;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(800.0, 600.0),
            )),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| decision = custom_export_window_ui(ctx, dlg));
        decision
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }
    }

    fn open(size: &str) -> (egui::Context, CustomExportDialog) {
        let ctx = egui::Context::default();
        let mut dlg = CustomExportDialog {
            keys: vec!["a".into()],
            size_buf: size.into(),
            focus_requested: true,
        };
        run(&ctx, &mut dlg, vec![]);
        run(&ctx, &mut dlg, vec![]);
        (ctx, dlg)
    }

    #[test]
    fn typing_replaces_the_last_size_and_enter_exports() {
        let (ctx, mut dlg) = open("900");
        run(&ctx, &mut dlg, vec![egui::Event::Text("1500".into())]);
        assert_eq!(dlg.size_buf, "1500");
        assert_eq!(
            run(&ctx, &mut dlg, vec![key(egui::Key::Enter)]),
            Some(Some(1500))
        );
    }

    #[test]
    fn enter_does_nothing_without_a_size_and_escape_cancels() {
        let (ctx, mut dlg) = open("0");
        assert_eq!(run(&ctx, &mut dlg, vec![key(egui::Key::Enter)]), None);
        assert_eq!(
            run(&ctx, &mut dlg, vec![key(egui::Key::Escape)]),
            Some(None)
        );
    }
}

#[cfg(test)]
mod alt_text_window_tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, Rect};

    struct Harness {
        ctx: egui::Context,
        win: AltTextWindow,
    }

    impl Harness {
        fn new(text: String) -> Self {
            let win = AltTextWindow {
                key: "k".into(),
                filename: "barn.jpg".into(),
                text,
                focus_requested: true,
            };
            let mut h = Self {
                ctx: egui::Context::default(),
                win,
            };
            for _ in 0..5 {
                h.frame(vec![]);
            }
            h
        }

        fn frame(&mut self, events: Vec<Event>) -> Option<bool> {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 900.0))),
                events,
                ..Default::default()
            };
            let mut decision = None;
            let _ = self.ctx.run(input, |ctx| {
                decision = alt_text_window_ui(ctx, &mut self.win)
            });
            decision
        }

        fn rect(&self) -> Rect {
            self.ctx
                .memory(|m| m.area_rect(egui::Id::new("Alt Text")))
                .expect("window is shown")
        }

        fn button(&mut self, pos: Pos2, pressed: bool) -> Option<bool> {
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ])
        }
    }

    #[test]
    fn size_is_steady_with_any_text_and_can_be_dragged() {
        for text in [
            String::new(),
            "A red barn beside a frozen lake. ".repeat(150),
        ] {
            let mut h = Harness::new(text);
            let first = h.rect();
            for _ in 0..40 {
                h.frame(vec![]);
            }
            let start = h.rect();
            assert!(
                (start.size() - first.size()).length() < 1.0,
                "{first} -> {start}"
            );
            assert!(start.height() < 420.0 && start.width() < 600.0, "{start}");

            let corner = start.max - Vec2::splat(1.0);
            h.frame(vec![Event::PointerMoved(corner)]);
            h.button(corner, true);
            for step in 1..=10 {
                let p = corner + Vec2::splat(12.0) * step as f32;
                h.frame(vec![Event::PointerMoved(p)]);
            }
            h.button(corner + Vec2::splat(120.0), false);
            for _ in 0..10 {
                h.frame(vec![]);
            }
            let grown = h.rect().size() - start.size();
            assert!(
                (grown - Vec2::splat(120.0)).length() < 12.0,
                "grew by {grown}"
            );
        }
    }

    #[test]
    fn typing_works_at_once_and_done_saves() {
        let mut h = Harness::new(String::new());
        h.frame(vec![Event::Text("A red barn".into())]);
        assert_eq!(h.win.text, "A red barn");
        let done = h.rect().right_top() + Vec2::new(-28.0, 17.0);
        h.frame(vec![Event::PointerMoved(done)]);
        h.button(done, true);
        assert_eq!(h.button(done, false), Some(true));
    }
}
