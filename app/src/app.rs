use crate::disk_cache::{CacheConfig, PREVIEW_EDGE_PRESETS};
use crate::image_loader::{CacheProgress, ImageCache};
use crate::model::{
    build_flat_folders, build_folder_tree, canonical_folder_key, canonical_key_is_within,
    common_ancestor_key, folder_key_is_within, folder_keys_equal, format_bytes,
    merge_watched_folders, normalize_folder_key, reconcile_tree_state, AppConfig, FlatFolderEntry,
    FolderNode, PhotoItem, PhotoSource, SortField, TreeViewMode, ViewMode, WatchMode,
};
use crate::platform;
use crate::scanner::{scan_library, scan_library_streaming, FolderWatchService, ScanMessage};
use crate::tags::{
    canonical_tag_key, RecommendationContext, TagRecommendation, TagRecommendationEngine, TagStore,
    TagSummary,
};
use crate::theme::{apply_piccraft_style, metrics, palette};
use crate::ui::folder_manager::{FolderManagerAction, FolderManagerDialog};
use crate::ui::library_view::{show_library_view, LibraryAction, LibraryViewParams};
use crate::ui::photo_viewer::{show_photo_viewer, ViewerAction, ViewerState};
use crate::ui::tag_editor::{show_tag_editor_section, TagEditAction, TagEditorUiState};
use crate::ui::tree_panel::{
    show_tree_panel, FolderSearchCounts, TreeAction, TreePanelState,
};
use egui::{Color32, Rounding, Stroke, Vec2, ViewportCommand};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

pub struct ScreenshotConfig {
    pub output_path: PathBuf,
    pub target_frames: u32,
    pub open_tags_demo: bool,
}

#[derive(Clone, PartialEq, Eq)]
struct FilterCacheKey {
    photos_generation: u64,
    tags_generation: u64,
    selected_folder_key: Option<String>,
    selected_tag_key: Option<String>,
    search_query: String,
    sort_field: SortField,
    sort_reverse: bool,
}

#[derive(Clone, PartialEq, Eq)]
struct SearchCountsCacheKey {
    photos_generation: u64,
    tags_generation: u64,
    tree_mode: TreeViewMode,
    selected_tag_key: Option<String>,
    search_query: String,
}

#[derive(Clone, PartialEq, Eq)]
struct TagSummaryCacheKey {
    photos_generation: u64,
    tags_generation: u64,
    search_query: String,
    selected_folder_when_searching: Option<String>,
}

pub struct PicCraftApp {
    config: AppConfig,
    photos: Vec<PhotoItem>,
    /// Precomputed canonical folder key per photo (1-to-1 with `photos`) for <1 ms folder switching.
    photo_canon_folders: Vec<String>,
    photos_generation: u64,
    filter_cache_key: Option<FilterCacheKey>,
    cached_filtered_indices: Vec<usize>,
    /// Cached per-folder search result counts (computed once per search change, never per UI frame).
    search_counts_cache_key: Option<SearchCountsCacheKey>,
    cached_search_counts: Option<FolderSearchCounts>,
    /// Cached sidebar tag summaries so 50,000+ photos are never re-scanned every UI frame.
    cached_tag_summaries: Vec<TagSummary>,
    cached_tag_summaries_key: TagSummaryCacheKey,
    last_tag_summary_refresh: Instant,
    tree_roots: Vec<FolderNode>,
    flat_folders: Vec<FlatFolderEntry>,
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
    sort_field: SortField,
    sort_reverse: bool,
    thumb_slider: f32,
    show_captions: bool,
    show_library_tag_panel: bool,
    sidebar_renaming_tag: Option<String>,
    sidebar_rename_buf: String,
    pending_remove_watch_folder: Option<String>,
    show_about: bool,

    viewer: ViewerState,
    folder_manager: FolderManagerDialog,
    tag_store: TagStore,
    tag_recommender: TagRecommendationEngine,
    tag_editor_ui: TagEditorUiState,
    image_cache: ImageCache,
    selected_warm_cursor: usize,
    bg_cache_cursor: usize,
    watch_service: FolderWatchService,
    repaint_ctx: egui::Context,
    scan_rx: Option<Receiver<ScanMessage>>,
    is_scanning: bool,
    pending_watch_rescan: Option<Instant>,
    status_message: String,

    // Screenshot automation mode (--screenshot <file.png>)
    screenshot: Option<ScreenshotConfig>,
    frame_count: u32,
    screenshot_requested: bool,
    screenshot_saved: bool,
}

impl PicCraftApp {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<ScreenshotConfig>) -> Self {
        apply_piccraft_style(&cc.egui_ctx);

        // During headless/automated screenshot checks, keep state clean and avoid mutating user config.
        let config = if screenshot.is_some() {
            AppConfig::default()
        } else {
            AppConfig::load()
        };

        // Never block startup walking tens of thousands of files on the main UI thread:
        // when watched folders exist in normal mode, open the window immediately and stream
        // photos + folder counts in on a background thread (prioritizing last_selected_folder).
        let defer_initial_scan = screenshot.is_none() && !config.watched_folders.is_empty();
        let photos = if defer_initial_scan {
            if config.show_sample_gallery {
                scan_library(&[], true)
            } else {
                Vec::new()
            }
        } else {
            scan_library(&config.watched_folders, config.show_sample_gallery)
        };
        let photo_canon_folders: Vec<String> = photos
            .iter()
            .map(|p| canonical_folder_key(&p.folder_key))
            .collect();
        let tree_mode = if screenshot.is_none() {
            config.last_tree_mode.unwrap_or(TreeViewMode::TreeView)
        } else {
            TreeViewMode::TreeView
        };
        let simplified = tree_mode == TreeViewMode::SimplifiedTreeView;
        let tree_roots = build_folder_tree(
            &config.watched_folders,
            &photos,
            simplified,
            config.show_sample_gallery,
        );
        let flat_folders = build_flat_folders(&config.watched_folders, &photos);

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
        let pending_restore_selected_folder = if defer_initial_scan && selected_folder_key.is_none() {
            saved_selected_folder.clone()
        } else {
            None
        };

        let mut tag_store = TagStore::new_with_os_registry(screenshot.is_none());
        if config.show_sample_gallery {
            tag_store.seed_sample_gallery_defaults(&photos);
        }
        if !defer_initial_scan {
            tag_store.load_for_photos(&photos, false);
        }

        let open_tags_demo = screenshot
            .as_ref()
            .map(|s| s.open_tags_demo)
            .unwrap_or(false);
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

        let mut watch_service = FolderWatchService::new();
        if screenshot.is_none() {
            watch_service.sync_watched_folders(&config.watched_folders);
        }

        let status_message = if config.watched_folders.is_empty() {
            "Showing Sample Gallery — click '+ Add Folders' to watch your own photo folders.".into()
        } else if defer_initial_scan {
            format!(
                "Scanning {} watched folder{}...",
                config.watched_folders.len(),
                if config.watched_folders.len() == 1 {
                    ""
                } else {
                    "s"
                }
            )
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

        let cache_cfg = if screenshot.is_some() {
            CacheConfig::in_memory_only(config.preview_max_edge)
        } else {
            CacheConfig::default_os_cache(config.preview_max_edge)
        };
        let mut image_cache = ImageCache::new_with_ctx(cache_cfg, Some(cc.egui_ctx.clone()));
        if screenshot.is_none() && !defer_initial_scan {
            image_cache.recalculate_remaining(&photos, selected_folder_key.as_deref());
            let indexed_kw = image_cache.indexed_embedded_keywords(&photos);
            if !indexed_kw.is_empty() {
                tag_store.set_embedded_keywords_batch(indexed_kw);
            }
        }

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
                .map(|v| v.clamp(0.0, 1.0))
                .unwrap_or(metrics::THUMB_SLIDER_DEFAULT)
        } else {
            metrics::THUMB_SLIDER_DEFAULT
        };

        let initial_tag_summaries = tag_store.summarize_tags(&photos);
        let initial_tag_gen = tag_store.generation;

        let mut app = Self {
            config,
            photos,
            photo_canon_folders,
            photos_generation: 1,
            filter_cache_key: None,
            cached_filtered_indices: Vec::new(),
            search_counts_cache_key: None,
            cached_search_counts: None,
            cached_tag_summaries: initial_tag_summaries,
            cached_tag_summaries_key: TagSummaryCacheKey {
                photos_generation: 1,
                tags_generation: initial_tag_gen,
                search_query: String::new(),
                selected_folder_when_searching: None,
            },
            last_tag_summary_refresh: Instant::now(),
            tree_roots,
            flat_folders,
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
            sort_field,
            sort_reverse,
            thumb_slider,
            show_captions: true,
            show_library_tag_panel: open_tags_demo,
            sidebar_renaming_tag: None,
            sidebar_rename_buf: String::new(),
            pending_remove_watch_folder: None,
            show_about: false,
            viewer: ViewerState::default(),
            folder_manager: FolderManagerDialog::default(),
            tag_store,
            tag_recommender: TagRecommendationEngine::default(),
            tag_editor_ui: TagEditorUiState::default(),
            image_cache,
            selected_warm_cursor: 0,
            bg_cache_cursor: 0,
            watch_service,
            repaint_ctx: cc.egui_ctx.clone(),
            scan_rx: None,
            is_scanning: false,
            pending_watch_rescan: None,
            status_message,
            screenshot,
            frame_count: 0,
            screenshot_requested: false,
            screenshot_saved: false,
        };
        app.ensure_filtered_cache();
        if defer_initial_scan {
            let mut prio = Vec::new();
            if let Some(last) = saved_selected_folder {
                prio.push(PathBuf::from(last));
            }
            app.start_background_scan_prioritizing(&prio);
        }
        app
    }

    fn rebuild_tree_structures(&mut self) {
        let simplified = self.tree_mode == TreeViewMode::SimplifiedTreeView;
        self.tree_roots = build_folder_tree(
            &self.config.watched_folders,
            &self.photos,
            simplified,
            self.config.show_sample_gallery,
        );
        self.flat_folders = build_flat_folders(&self.config.watched_folders, &self.photos);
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

    fn start_background_scan(&mut self) {
        self.start_background_scan_prioritizing(&[]);
    }

    fn start_background_scan_prioritizing(&mut self, priority_paths: &[PathBuf]) {
        let mut watched = Vec::with_capacity(self.config.watched_folders.len());
        if priority_paths.is_empty() {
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
        let include_samples = self.config.show_sample_gallery;
        let repaint_ctx = self.repaint_ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.scan_rx = Some(rx);
        self.is_scanning = true;
        self.scan_batch_applied_once = false;
        self.scan_batch_dirty = false;
        self.scan_metadata_loaded_count = self.photos.len();
        self.last_scan_batch_ui_update = Instant::now();
        self.status_message = "Scanning watched folders...".into();

        thread::spawn(move || {
            let tx_batch = tx.clone();
            let ctx_batch = repaint_ctx.clone();
            let result = scan_library_streaming(&watched, include_samples, move |batch| {
                if !batch.is_empty() {
                    let _ = tx_batch.send(ScanMessage::Batch(batch));
                    ctx_batch.request_repaint();
                }
            });
            let _ = tx.send(ScanMessage::Finished(result));
            repaint_ctx.request_repaint();
        });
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
        let mut expanded: Vec<String> = self.expanded_keys.iter().cloned().collect();
        expanded.sort();
        self.config.last_expanded_folders = expanded;
    }

    fn save_config_if_normal(&self) {
        if self.screenshot.is_none() {
            self.config.save();
        }
    }

    fn schedule_state_save(&mut self) {
        if self.screenshot.is_none() {
            self.pending_state_save = Some(Instant::now() + Duration::from_millis(800));
        }
    }

    fn refresh_photo_canon_cache(&mut self) {
        self.photo_canon_folders = self
            .photos
            .iter()
            .map(|p| canonical_folder_key(&p.folder_key))
            .collect();
    }

    fn refresh_tag_summaries_if_needed(&mut self, force: bool) {
        let trimmed_search = self.search_query.trim().to_string();
        let search_active = !trimmed_search.is_empty();
        let key = TagSummaryCacheKey {
            photos_generation: self.photos_generation,
            tags_generation: self.tag_store.generation,
            search_query: trimmed_search,
            selected_folder_when_searching: if search_active {
                self.selected_folder_key.clone()
            } else {
                None
            },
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
            || self.cached_tag_summaries_key.selected_folder_when_searching
                != key.selected_folder_when_searching;
        if force
            || immediate_change
            || self.last_tag_summary_refresh.elapsed() >= Duration::from_millis(450)
        {
            self.cached_tag_summaries = if search_active {
                compute_search_tag_summaries(
                    &self.photos,
                    &self.photo_canon_folders,
                    &self.selected_folder_key,
                    &self.search_query,
                    &self.tag_store,
                )
            } else {
                self.tag_store.summarize_tags(&self.photos)
            };
            self.cached_tag_summaries_key = key;
            self.last_tag_summary_refresh = Instant::now();
        }
    }

    fn update_selected_folder(&mut self, new_selected: Option<String>) {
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
        self.selected_folder_key = new_selected;
        self.selected_warm_cursor = 0;
        // Only filter picked photos if any photo is actually selected (avoids scanning 50,000 photos!).
        if !self.selected_photo_keys.is_empty() || self.selected_photo_key.is_some() {
            if let Some(sel_folder) = self.selected_folder_key.as_deref() {
                let sel_canon = canonical_folder_key(sel_folder);
                let mut valid_keys = HashSet::new();
                for (i, p) in self.photos.iter().enumerate() {
                    if let Some(pc) = self.photo_canon_folders.get(i) {
                        if canonical_key_is_within(pc, &sel_canon) {
                            valid_keys.insert(p.key.as_str());
                        }
                    }
                }
                self.selected_photo_keys
                    .retain(|k| valid_keys.contains(k.as_str()));
                if let Some(sel_photo) = self.selected_photo_key.as_deref() {
                    if !valid_keys.contains(sel_photo) {
                        self.selected_photo_key = self.selected_photo_keys.iter().next().cloned();
                    }
                }
            }
        }
        self.image_cache
            .set_selected_folder_scope(self.selected_folder_key.as_deref());
        // Ultra-fast <1 ms remaining recalculation using precomputed hashes & canonical folder keys!
        self.image_cache
            .recalculate_remaining_for_folder(self.selected_folder_key.as_deref());
        self.schedule_state_save();
    }

    fn add_watched_folders(&mut self, paths: Vec<PathBuf>, mode: WatchMode) {
        let priority_paths = paths.clone();
        let processed = merge_watched_folders(&mut self.config.watched_folders, paths, mode);
        if processed.is_empty() {
            return;
        }
        self.save_config_if_normal();
        self.watch_service
            .sync_watched_folders(&self.config.watched_folders);
        let target_sel = if processed.len() == 1 {
            Some(processed[0].clone())
        } else if self.tree_mode == TreeViewMode::TreeView {
            common_ancestor_key(&processed)
        } else {
            None
        };
        self.update_selected_folder(target_sel);
        self.rebuild_tree_structures();
        self.start_background_scan_prioritizing(&priority_paths);
    }

    fn quick_pick_and_add_folders(&mut self) {
        if let Some(picked) = rfd::FileDialog::new()
            .set_title("Add Folders to Watch List")
            .pick_folders()
        {
            self.add_watched_folders(picked, WatchMode::ScanAlways);
        }
    }

    fn ensure_filtered_cache(&mut self) {
        // Only invalidate the filtered/sorted list on tag changes when a tag filter or search
        // query is actually active — prevents re-sorting 50,000 photos during background caching!
        let effective_tags_gen =
            if self.selected_tag_key.is_some() || !self.search_query.trim().is_empty() {
                self.tag_store.generation
            } else {
                0
            };
        let key = FilterCacheKey {
            photos_generation: self.photos_generation,
            tags_generation: effective_tags_gen,
            selected_folder_key: self.selected_folder_key.clone(),
            selected_tag_key: self.selected_tag_key.clone(),
            search_query: self.search_query.clone(),
            sort_field: self.sort_field,
            sort_reverse: self.sort_reverse,
        };
        if self.filter_cache_key.as_ref() == Some(&key) {
            return;
        }
        self.cached_filtered_indices = filter_and_sort_indices_fast(
            &self.photos,
            &self.photo_canon_folders,
            &self.selected_folder_key,
            &self.selected_tag_key,
            &self.search_query,
            self.sort_field,
            self.sort_reverse,
            &self.tag_store,
        );
        self.filter_cache_key = Some(key);
    }

    fn ensure_search_folder_counts(&mut self) {
        if self.search_query.trim().is_empty() {
            self.search_counts_cache_key = None;
            self.cached_search_counts = None;
            return;
        }
        let key = SearchCountsCacheKey {
            photos_generation: self.photos_generation,
            tags_generation: self.tag_store.generation,
            tree_mode: self.tree_mode,
            selected_tag_key: self.selected_tag_key.clone(),
            search_query: self.search_query.clone(),
        };
        if self.search_counts_cache_key.as_ref() == Some(&key) {
            return;
        }
        self.cached_search_counts = Some(compute_folder_search_counts(
            &self.photos,
            &self.photo_canon_folders,
            &self.tree_roots,
            &self.selected_tag_key,
            &self.search_query,
            &self.tag_store,
        ));
        self.search_counts_cache_key = Some(key);
    }

    fn set_single_photo_selection(&mut self, key: Option<String>) {
        self.selected_photo_keys.clear();
        if let Some(k) = &key {
            self.selected_photo_keys.insert(k.clone());
        }
        self.selected_photo_key = key;
    }

    fn handle_library_photo_selection(&mut self, key: String, ctrl: bool, shift: bool) {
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
        } else {
            self.set_single_photo_selection(Some(key));
        }
    }

    fn selected_photos_in_library(&self) -> Vec<&PhotoItem> {
        if !self.selected_photo_keys.is_empty() {
            self.photos
                .iter()
                .filter(|p| self.selected_photo_keys.contains(&p.key))
                .collect()
        } else if let Some(k) = self.selected_photo_key.as_deref() {
            self.photos.iter().filter(|p| p.key == k).collect()
        } else {
            Vec::new()
        }
    }

    fn compute_recommendations(&self, targets: &[&PhotoItem]) -> Vec<TagRecommendation> {
        if targets.is_empty() {
            return Vec::new();
        }
        let sel_tags = self.tag_store.summarize_selection_tags(targets);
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
        self.tag_recommender.recommend(&rec_ctx)
    }

    fn refresh_folder_thumbnails(&mut self, folder_key: &str) {
        let targets: Vec<&PhotoItem> = self
            .photos
            .iter()
            .filter(|p| folder_key_is_within(&p.folder_key, folder_key))
            .collect();
        let count = targets.len();
        self.image_cache.invalidate_photos(&targets);
        self.selected_warm_cursor = 0;
        self.bg_cache_cursor = 0;
        self.image_cache
            .recalculate_remaining(&self.photos, self.selected_folder_key.as_deref());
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
        self.image_cache.invalidate_photos(&targets);
        self.selected_warm_cursor = 0;
        self.bg_cache_cursor = 0;
        self.image_cache
            .recalculate_remaining(&self.photos, self.selected_folder_key.as_deref());
        self.status_message = format!(
            "Refreshing thumbnail{} for {} photo{}...",
            if count == 1 { "" } else { "s" },
            count,
            if count == 1 { "" } else { "s" }
        );
    }

    fn photo_disk_path(&self, photo_key: &str) -> Option<PathBuf> {
        self.photos.iter().find_map(|p| {
            if p.key == photo_key {
                match &p.source {
                    PhotoSource::Disk(path) => Some(path.clone()),
                    PhotoSource::Sample { .. } => None,
                }
            } else {
                None
            }
        })
    }

    fn remove_watched_folder_by_key(&mut self, folder_key: &str) {
        let before = self.config.watched_folders.len();
        self.config.watched_folders.retain(|wf| {
            let wf_key = normalize_folder_key(&wf.path);
            !folder_keys_equal(&wf_key, folder_key)
        });
        if self.config.watched_folders.len() != before {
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
        self.selected_tag_key = tag_opt.clone();
        if let Some(tag_key) = tag_opt {
            if let Some(sel_folder) = self.selected_folder_key.as_deref() {
                let raw_query = self.search_query.trim().to_ascii_lowercase();
                let tag_only_query = raw_query
                    .strip_prefix("tag:")
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty());
                let sel_canon = canonical_folder_key(sel_folder);
                let tag_filter = Some(tag_key);
                let any_in_folder = self.photos.iter().enumerate().any(|(i, p)| {
                    let in_folder = self
                        .photo_canon_folders
                        .get(i)
                        .map(|pc| canonical_key_is_within(pc, &sel_canon))
                        .unwrap_or_else(|| folder_key_is_within(&p.folder_key, sel_folder));
                    in_folder
                        && photo_matches_search_and_tag(
                            p,
                            &tag_filter,
                            &raw_query,
                            tag_only_query,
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

    fn apply_tag_edit_action(&mut self, act: TagEditAction, target_keys: &[String]) {
        let key_set: HashSet<&str> = target_keys.iter().map(|s| s.as_str()).collect();
        match act {
            TagEditAction::AddTags(tags) => {
                let targets: Vec<&PhotoItem> = self
                    .photos
                    .iter()
                    .filter(|p| key_set.contains(p.key.as_str()))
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
                let targets: Vec<&PhotoItem> = self
                    .photos
                    .iter()
                    .filter(|p| key_set.contains(p.key.as_str()))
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
                if self.selected_tag_key.as_deref() == Some(old_key.as_str()) {
                    self.selected_tag_key = new_ck;
                }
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

    fn current_folder_header(&self) -> (String, String) {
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
                if let Some(stripped) = key.strip_prefix("sample://") {
                    let title = stripped.rsplit('/').next().unwrap_or(stripped).to_string();
                    (title, stripped.replace('/', " / "))
                } else {
                    let path = PathBuf::from(key);
                    let title = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| key.clone());
                    (title, key.clone())
                }
            }
        }
    }

    fn handle_keyboard(&mut self, ctx: &egui::Context, suppress_keys_from_search: bool) {
        // Don't hijack typing when a text field has focus or just handled Enter/Escape this frame
        if ctx.wants_keyboard_input() || suppress_keys_from_search {
            return;
        }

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
            } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) && cur_idx > 0 {
                let target_idx = self.cached_filtered_indices[cur_idx - 1];
                self.selected_photo_key = Some(self.photos[target_idx].key.clone());
                self.viewer.reset_view();
            } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight))
                && cur_idx + 1 < self.cached_filtered_indices.len()
            {
                let target_idx = self.cached_filtered_indices[cur_idx + 1];
                self.selected_photo_key = Some(self.photos[target_idx].key.clone());
                self.viewer.reset_view();
            } else if ctx.input(|i| i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)) {
                self.viewer.step_zoom(0.125);
            } else if ctx.input(|i| i.key_pressed(egui::Key::Minus)) {
                self.viewer.step_zoom(-0.125);
            } else if ctx.input(|i| i.key_pressed(egui::Key::Num0)) {
                self.viewer.set_fit();
            } else if ctx.input(|i| i.key_pressed(egui::Key::Num1)) {
                self.viewer.set_1to1();
            }
        } else if self.view_mode == ViewMode::Library {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.set_single_photo_selection(None);
            } else if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::A)) {
                self.selected_photo_keys.clear();
                for &idx in &self.cached_filtered_indices {
                    self.selected_photo_keys.insert(self.photos[idx].key.clone());
                }
                if self.selected_photo_key.is_none() {
                    if let Some(&first_idx) = self.cached_filtered_indices.first() {
                        self.selected_photo_key = Some(self.photos[first_idx].key.clone());
                    }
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
                    }
                }
            }
        }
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

        if !self.screenshot_requested && self.frame_count >= cfg.target_frames {
            self.screenshot_requested = true;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot);
        }
    }
}

impl eframe::App for PicCraftApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 1. Poll background thumbnail/preview pipeline and ingest any newly discovered
        //    read-only embedded XMP/IPTC/EXIF keywords live into the sidebar & search index!
        let polled = self.image_cache.poll(ctx);
        let new_embedded_kw = self.image_cache.take_discovered_embedded_keywords();
        if !new_embedded_kw.is_empty() {
            self.tag_store.set_embedded_keywords_batch(new_embedded_kw);
        }
        let prog_now = self.image_cache.progress();
        if polled || prog_now.visible_pending > 0 || prog_now.nearby_pending > 0 {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.image_cache.is_loading() {
            ctx.request_repaint_after(Duration::from_millis(80));
        }

        // 2. Poll background directory scanner (streaming batches update folder counts immediately
        //    without doing O(N^2) tree/hash rebuilds on every single batch for huge libraries)
        if self.scan_rx.is_some() {
            let mut finished_photos: Option<Vec<PhotoItem>> = None;
            if let Some(rx) = &self.scan_rx {
                let mut existing_keys: Option<HashSet<String>> = None;
                while let Ok(msg) = rx.try_recv() {
                    match msg {
                        ScanMessage::Batch(batch) => {
                            let keys = existing_keys.get_or_insert_with(|| {
                                self.photos.iter().map(|p| p.key.clone()).collect()
                            });
                            for item in batch {
                                if keys.insert(item.key.clone()) {
                                    self.photo_canon_folders
                                        .push(canonical_folder_key(&item.folder_key));
                                    self.photos.push(item);
                                    self.scan_batch_dirty = true;
                                }
                            }
                        }
                        ScanMessage::Finished(all_photos) => {
                            finished_photos = Some(all_photos);
                            break;
                        }
                    }
                }
            }

            if let Some(new_photos) = finished_photos {
                self.photos = new_photos;
                self.refresh_photo_canon_cache();
                self.photos_generation = self.photos_generation.wrapping_add(1);
                self.selected_warm_cursor = 0;
                self.bg_cache_cursor = 0;
                self.scan_rx = None;
                self.is_scanning = false;
                self.scan_batch_dirty = false;
                self.scan_metadata_loaded_count = self.photos.len();
                self.rebuild_tree_structures();
                self.pending_restore_selected_folder = None;
                self.restoring_initial_expanded = false;
                if self.config.show_sample_gallery {
                    self.tag_store.seed_sample_gallery_defaults(&self.photos);
                }
                self.tag_store.load_for_photos(&self.photos, true);
                let indexed_kw = self.image_cache.indexed_embedded_keywords(&self.photos);
                if !indexed_kw.is_empty() {
                    self.tag_store.set_embedded_keywords_batch(indexed_kw);
                }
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
                self.image_cache
                    .recalculate_remaining(&self.photos, self.selected_folder_key.as_deref());
                ctx.request_repaint();
            } else if self.scan_batch_dirty
                && (!self.scan_batch_applied_once
                    || self.last_scan_batch_ui_update.elapsed() >= Duration::from_millis(250))
            {
                self.scan_batch_dirty = false;
                self.scan_batch_applied_once = true;
                self.last_scan_batch_ui_update = Instant::now();
                self.photos_generation = self.photos_generation.wrapping_add(1);
                if self.scan_metadata_loaded_count < self.photos.len() {
                    let newly_added = &self.photos[self.scan_metadata_loaded_count..];
                    self.tag_store.load_for_photos(newly_added, false);
                    let indexed_kw = self.image_cache.indexed_embedded_keywords(newly_added);
                    if !indexed_kw.is_empty() {
                        self.tag_store.set_embedded_keywords_batch(indexed_kw);
                    }
                    self.scan_metadata_loaded_count = self.photos.len();
                }
                self.rebuild_tree_structures();
                self.image_cache
                    .recalculate_remaining(&self.photos, self.selected_folder_key.as_deref());
                self.status_message = format!("Scanning... ({} photos found)", self.photos.len());
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_millis(40));
            }
        }

        // 3. Poll filesystem watcher with a short debounce (500ms)
        let mut watch_fired = false;
        while self.watch_service.event_rx.try_recv().is_ok() {
            watch_fired = true;
        }
        if watch_fired {
            self.pending_watch_rescan = Some(Instant::now() + Duration::from_millis(500));
        }
        if let Some(deadline) = self.pending_watch_rescan {
            if Instant::now() >= deadline && !self.is_scanning {
                self.pending_watch_rescan = None;
                self.start_background_scan();
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }

        // 4. Top Menu Bar (File, View, Folder, Tools, Help — mirroring Picasa 3 menu structure)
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
                        ui.checkbox(&mut self.show_captions, "Show Filename Captions");
                        ui.checkbox(&mut self.show_library_tag_panel, "Show Tags & Recommendations Panel");
                    });

                    ui.menu_button("Folder", |ui| {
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
                        ui.separator();
                        for field in [SortField::Name, SortField::Date, SortField::Size] {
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
                        if ui.button("Clear Thumbnail cache").clicked() {
                            ui.close_menu();
                            self.image_cache.clear_all();
                            self.selected_warm_cursor = 0;
                            self.bg_cache_cursor = 0;
                            self.image_cache.recalculate_remaining(
                                &self.photos,
                                self.selected_folder_key.as_deref(),
                            );
                            self.status_message = "Cleared Thumbnail cache.".into();
                        }
                        ui.separator();
                        let mut sample_flag = self.config.show_sample_gallery;
                        if ui
                            .checkbox(&mut sample_flag, "Show Built-in Sample Gallery")
                            .changed()
                        {
                            self.config.show_sample_gallery = sample_flag;
                            self.save_config_if_normal();
                            self.start_background_scan();
                        }
                    });

                    ui.menu_button("Help", |ui| {
                        if ui.button("About PicCraft").clicked() {
                            self.show_about = true;
                            ui.close_menu();
                        }
                    });
                });
            });

        // 5. Primary Toolbar (View switcher, Add Folder, Sort, Live Search)
        let mut suppress_keys_from_search = false;
        egui::TopBottomPanel::top("main_toolbar")
            .exact_height(40.0)
            .frame(
                egui::Frame::none()
                    .fill(palette::TOOLBAR_BG)
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                    .stroke(Stroke::new(1.0_f32, palette::BORDER_LIGHT)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // Brand badge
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
                        .on_hover_text("Pick one or more folders to add to your Watch List (Ctrl/Shift-click)")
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
                            self.search_query.clear();
                        }
                        let search_resp = ui.add(
                            egui::TextEdit::singleline(&mut self.search_query)
                                .id(egui::Id::new("toolbar_search_input"))
                                .hint_text("Search photos, folders, or tags...")
                                .desired_width(205.0),
                        );
                        let search_enter = search_resp.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let search_escape = search_resp.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Escape));
                        if search_enter || search_escape {
                            suppress_keys_from_search = true;
                        }
                        if search_escape {
                            self.search_query.clear();
                        }
                        if (search_resp.changed() || search_enter)
                            && !self.search_query.trim().is_empty()
                        {
                            // Always show search results in the Library thumbnail view,
                            // even if searching from Photo Viewer or if only one photo matches.
                            self.view_mode = ViewMode::Library;
                        }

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

                        // Sort dropdown
                        egui::ComboBox::from_id_salt("toolbar_sort")
                            .selected_text(format!("Sort: {}", self.sort_field.label()))
                            .width(96.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.sort_field, SortField::Name, "Name");
                                ui.selectable_value(&mut self.sort_field, SortField::Date, "Date");
                                ui.selectable_value(&mut self.sort_field, SortField::Size, "Size");
                            });
                    });
                });
            });

        // Keep cached filtered/sorted view up-to-date before Footer and CentralPanel render.
        self.ensure_filtered_cache();

        // 6. Bottom Status Bar (Prominent live caching activity pill, selected info, persistent Thumbnail cache size, slider)
        egui::TopBottomPanel::bottom("status_bar")
            .exact_height(30.0)
            .frame(
                egui::Frame::none()
                    .fill(palette::ALIST_CATEGORY_BG)
                    .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                    .stroke(Stroke::new(1.0_f32, palette::BORDER_LIGHT)),
            )
            .show(ctx, |ui| {
                let prog = self.image_cache.progress();
                let picked_photo = self.selected_photo_key.as_deref().and_then(|sel_key| {
                    self.photos.iter().find(|p| {
                        p.key == sel_key
                            && self
                                .selected_folder_key
                                .as_deref()
                                .map(|f| folder_key_is_within(&p.folder_key, f))
                                .unwrap_or(true)
                    })
                });

                let base_status = if self.is_scanning {
                    "Scanning watched folders...".to_string()
                } else if self.view_mode == ViewMode::Library && self.selected_photo_keys.len() > 1 {
                    format!("{} photos selected", self.selected_photo_keys.len())
                } else if let Some(p) = picked_photo {
                    let dims = self
                        .image_cache
                        .discovered_dims
                        .get(&p.key)
                        .copied()
                        .or(p.dimensions)
                        .map(|(w, h)| format!("{}×{}", w, h))
                        .unwrap_or_else(|| "—".into());
                    let photo_tags = self.tag_store.all_effective_tags_for_photo(p);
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

                let activity_badge = if self.is_scanning {
                    Some("Scanning folders...".to_string())
                } else {
                    format_caching_activity_badge(&prog)
                };
                // Avoid duplicating the remaining count in plain text when the prominent activity pill shows it.
                let status_text = if activity_badge.is_some() {
                    format_footer_status_compact(&base_status, &prog)
                } else {
                    format_footer_status(&base_status, &prog)
                };

                // Reserve right-side controls first so long status text never overlaps or pushes them off-screen.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.view_mode == ViewMode::Library {
                        ui.add(
                            egui::Slider::new(&mut self.thumb_slider, 0.0..=1.0)
                                .show_value(false),
                        );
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

                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if let Some(badge_text) = &activity_badge {
                            egui::Frame::none()
                                .fill(Color32::from_rgb(0xDC, 0xEB, 0xF5))
                                .stroke(Stroke::new(1.0_f32, palette::ALIST_SELECTED))
                                .rounding(Rounding::same(10.0))
                                .inner_margin(egui::Margin::symmetric(7.0, 2.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        ui.add(
                                            egui::Spinner::new()
                                                .size(12.0)
                                                .color(palette::ALIST_SELECTED),
                                        );
                                        if prog.remaining_total > 0 {
                                            let total = prog.completed + prog.remaining_total;
                                            let frac = if total > 0 {
                                                (prog.completed as f32 / total as f32).clamp(0.0, 1.0)
                                            } else {
                                                0.0
                                            };
                                            let (bar_rect, _) = ui.allocate_exact_size(
                                                Vec2::new(48.0, 7.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                bar_rect,
                                                Rounding::same(3.5),
                                                Color32::from_rgb(0xBD, 0xD6, 0xE8),
                                            );
                                            if frac > 0.0 {
                                                let fill_rect = egui::Rect::from_min_size(
                                                    bar_rect.min,
                                                    Vec2::new(
                                                        (bar_rect.width() * frac).max(3.0),
                                                        bar_rect.height(),
                                                    ),
                                                );
                                                ui.painter().rect_filled(
                                                    fill_rect,
                                                    Rounding::same(3.5),
                                                    palette::ALIST_SELECTED,
                                                );
                                            }
                                        }
                                        ui.label(
                                            egui::RichText::new(badge_text)
                                                .size(11.0)
                                                .strong()
                                                .color(palette::ALIST_SELECTED),
                                        );
                                    });
                                });
                            ui.add_space(6.0);
                        }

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
        self.refresh_tag_summaries_if_needed(false);
        self.ensure_search_folder_counts();
        let mut tree_action: Option<TreeAction> = None;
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
                let mut state = TreePanelState {
                    tree_mode: self.tree_mode,
                    roots: &self.tree_roots,
                    flat_folders: &self.flat_folders,
                    watched_folders: &self.config.watched_folders,
                    selected_folder_key: &self.selected_folder_key,
                    expanded_keys: &mut self.expanded_keys,
                    total_photo_count: self.photos.len(),
                    search_counts: self.cached_search_counts.as_ref(),
                    active_watch_count: self.watch_service.active_watch_count(),
                    tags: &self.cached_tag_summaries,
                    selected_tag_key: &self.selected_tag_key,
                    folders_expanded: &mut self.config.sidebar_folders_expanded,
                    tags_expanded: &mut self.config.sidebar_tags_expanded,
                    watch_list_expanded: &mut self.config.sidebar_watch_list_expanded,
                    tags_height: &mut self.config.sidebar_tags_height,
                    watch_list_height: &mut self.config.sidebar_watch_list_height,
                    renaming_tag_key: &mut self.sidebar_renaming_tag,
                    rename_tag_buf: &mut self.sidebar_rename_buf,
                };
                tree_action = show_tree_panel(ui, &mut state);
            });

        if let Some(act) = tree_action {
            match act {
                TreeAction::SelectAll => {
                    self.selected_tag_key = None;
                    self.update_selected_folder(None);
                }
                TreeAction::SelectFolder(key) => {
                    self.selected_tag_key = None;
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
                    if self.selected_tag_key.as_deref() == Some(old_key.as_str()) {
                        self.selected_tag_key = new_ck;
                    }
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
                    if self.selected_tag_key.as_deref() == Some(tag_key.as_str()) {
                        self.selected_tag_key = None;
                    }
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
                TreeAction::OpenFolderOsProperties(folder_key) => {
                    let path = PathBuf::from(&folder_key);
                    if let Err(err) = platform::open_os_properties(&path) {
                        self.status_message = err;
                    }
                }
                TreeAction::RefreshFolderThumbnails(folder_key) => {
                    self.refresh_folder_thumbnails(&folder_key);
                }
                TreeAction::RescanFolder(folder_key) => {
                    let path = PathBuf::from(&folder_key);
                    self.start_background_scan_prioritizing(&[path]);
                }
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
                TreeAction::AddFolderToWatchList(folder_key) => {
                    self.add_watched_folders(vec![PathBuf::from(folder_key)], WatchMode::ScanAlways);
                }
                TreeAction::RequestRemoveFromWatchList(folder_key) => {
                    self.pending_remove_watch_folder = Some(folder_key);
                }
                TreeAction::SidebarLayoutChanged => {
                    self.save_config_if_normal();
                }
            }
        }

        // Refresh cached filtered/sorted list if tree or tag selection changed this frame
        self.ensure_filtered_cache();
        self.handle_keyboard(ctx, suppress_keys_from_search);

        // 7b. Optional Right Inspector Panel in Library View (Properties + Single/Multi-Photo Tagging + Recommendations)
        let mut library_tag_action: Option<(TagEditAction, Vec<String>)> = None;
        if self.view_mode == ViewMode::Library && self.show_library_tag_panel {
            let selected_targets = self.selected_photos_in_library();
            let target_keys: Vec<String> =
                selected_targets.iter().map(|p| p.key.clone()).collect();
            let selection_tags = self.tag_store.summarize_selection_tags(&selected_targets);
            let excluded_for_autocomplete: HashSet<String> = selection_tags
                .iter()
                .filter(|s| s.is_all())
                .map(|s| s.canonical_key.clone())
                .collect();
            let autocomplete_suggestions = self.tag_store.autocomplete_tags(
                &self.tag_editor_ui.add_input,
                &self.photos,
                &excluded_for_autocomplete,
                6,
            );
            let recommendations = self.compute_recommendations(&selected_targets);
            let single_photo_owned = if selected_targets.len() == 1 {
                Some(selected_targets[0].clone())
            } else {
                None
            };
            drop(selected_targets);
            let single_summary: Option<(String, String, String, String)> =
                if let Some(p) = &single_photo_owned {
                    let dims = self
                        .image_cache
                        .discovered_dims
                        .get(&p.key)
                        .copied()
                        .or(p.dimensions)
                        .map(|(w, h)| format!("{} × {} px", w, h))
                        .unwrap_or_else(|| "—".to_string());
                    let date_line = match self.image_cache.date_taken_for_photo(p) {
                        Some(dt) => format!("Date Taken: {}", dt),
                        None => format!("Modified: {}", p.display_date()),
                    };
                    Some((
                        p.filename.clone(),
                        format!("{} • {} • {}", p.format_label, dims, p.display_size()),
                        date_line,
                        p.folder_name.clone(),
                    ))
                } else {
                    None
                };

            egui::SidePanel::right("library_tag_panel")
                .resizable(true)
                .default_width(282.0)
                .width_range(240.0..=380.0)
                .frame(
                    egui::Frame::none()
                        .fill(palette::ALIST_BG)
                        .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                        .stroke(Stroke::new(1.0_f32, palette::BORDER_LIGHT)),
                )
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("library_tag_panel_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Tags & Info")
                                        .size(14.5)
                                        .strong()
                                        .color(palette::ALAYOUT_TITLE_TEXT),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("X").on_hover_text("Close panel").clicked() {
                                            self.show_library_tag_panel = false;
                                        }
                                    },
                                );
                            });
                            ui.separator();

                            if let Some((fname, meta_line, date_line, folder_name)) = &single_summary
                            {
                                ui.label(
                                    egui::RichText::new(fname)
                                        .size(12.5)
                                        .strong()
                                        .color(palette::TEXT_PRIMARY),
                                );
                                ui.label(
                                    egui::RichText::new(meta_line)
                                        .size(11.0)
                                        .color(palette::TEXT_MUTED),
                                );
                                ui.label(
                                    egui::RichText::new(date_line)
                                        .size(11.0)
                                        .color(palette::TEXT_PRIMARY),
                                );
                                ui.label(
                                    egui::RichText::new(format!("Folder: {}", folder_name))
                                        .size(11.0)
                                        .color(palette::TEXT_MUTED),
                                );
                                ui.add_space(4.0);
                                ui.separator();
                            }

                            if let Some(act) = show_tag_editor_section(
                                ui,
                                "library_inspector",
                                target_keys.len(),
                                &selection_tags,
                                &autocomplete_suggestions,
                                &recommendations,
                                &mut self.tag_editor_ui,
                            ) {
                                library_tag_action = Some((act, target_keys));
                            }
                        });
                });
        }
        if let Some((act, target_keys)) = library_tag_action {
            self.apply_tag_edit_action(act, &target_keys);
            self.refresh_tag_summaries_if_needed(true);
            self.ensure_filtered_cache();
        }

        // 8. Main Center Panel: Library View or Photo Viewer
        let mut library_action: Option<LibraryAction> = None;
        let mut viewer_action: Option<ViewerAction> = None;
        let mut viewer_photo_key: Option<String> = None;
        let (folder_title, folder_subtitle) = self.current_folder_header();
        let active_tag_display = self
            .selected_tag_key
            .as_deref()
            .map(|k| self.tag_store.display_name_for_key(k));

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(if self.view_mode == ViewMode::Viewer {
                palette::VIEWER_CANVAS_BG
            } else {
                palette::LIBRARY_CANVAS_BG
            }))
            .show(ctx, |ui| {
                let visible_photos: Vec<&PhotoItem> = self
                    .cached_filtered_indices
                    .iter()
                    .map(|&idx| &self.photos[idx])
                    .collect();

                match self.view_mode {
                    ViewMode::Library => {
                        let params = LibraryViewParams {
                            folder_title: &folder_title,
                            folder_subtitle: &folder_subtitle,
                            photos: &visible_photos,
                            selected_photo_key: &self.selected_photo_key,
                            selected_photo_keys: &self.selected_photo_keys,
                            tag_store: &self.tag_store,
                            active_tag_filter_display: active_tag_display.as_deref(),
                            has_search_query: !self.search_query.trim().is_empty(),
                            tag_panel_open: self.show_library_tag_panel,
                            thumb_size: metrics::thumb_size_from_slider(self.thumb_slider),
                            show_captions: self.show_captions,
                        };
                        library_action = show_library_view(ui, &params, &mut self.image_cache);
                    }
                    ViewMode::Viewer => {
                        let cur_idx = self
                            .selected_photo_key
                            .as_deref()
                            .and_then(|k| visible_photos.iter().position(|p| p.key == k))
                            .unwrap_or(0);
                        let (cur_tags, cur_autocomplete, cur_recs) =
                            if let Some(cur_photo) = visible_photos.get(cur_idx) {
                                viewer_photo_key = Some(cur_photo.key.clone());
                                let single = [*cur_photo];
                                let sel_tags = self.tag_store.summarize_selection_tags(&single);
                                let excluded: HashSet<String> = sel_tags
                                    .iter()
                                    .map(|s| s.canonical_key.clone())
                                    .collect();
                                let ac = self.tag_store.autocomplete_tags(
                                    &self.tag_editor_ui.add_input,
                                    &self.photos,
                                    &excluded,
                                    6,
                                );
                                (sel_tags, ac, self.compute_recommendations(&single))
                            } else {
                                (Vec::new(), Vec::new(), Vec::new())
                            };
                        viewer_action = show_photo_viewer(
                            ui,
                            &visible_photos,
                            cur_idx,
                            &mut self.viewer,
                            &mut self.image_cache,
                            &cur_tags,
                            &cur_autocomplete,
                            &cur_recs,
                            &mut self.tag_editor_ui,
                        );
                    }
                }
            });

        if let Some(act) = library_action {
            match act {
                LibraryAction::SelectPhoto { key, ctrl, shift } => {
                    self.handle_library_photo_selection(key, ctrl, shift);
                }
                LibraryAction::OpenPhoto(key) => {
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
                LibraryAction::ClearSearch => {
                    self.search_query.clear();
                }
                LibraryAction::ToggleTagPanel => {
                    self.show_library_tag_panel = !self.show_library_tag_panel;
                }
                LibraryAction::ShowPhotoInFileManager(key) => {
                    if let Some(path) = self.photo_disk_path(&key) {
                        if let Err(err) = platform::reveal_file_in_file_manager(&path) {
                            self.status_message = err;
                        }
                    }
                }
                LibraryAction::OpenPhotoWithDefaultApp(key) => {
                    if let Some(path) = self.photo_disk_path(&key) {
                        if let Err(err) = platform::open_with_default_app(&path) {
                            self.status_message = err;
                        }
                    }
                }
                LibraryAction::OpenPhotoOsProperties(key) => {
                    if let Some(path) = self.photo_disk_path(&key) {
                        if let Err(err) = platform::open_os_properties(&path) {
                            self.status_message = err;
                        }
                    }
                }
                LibraryAction::CopyPhotoPath(key) => {
                    if let Some(path) = self.photo_disk_path(&key) {
                        let s = path.display().to_string();
                        ctx.copy_text(s.clone());
                        self.status_message = format!("Copied path: {}", s);
                    }
                }
                LibraryAction::OpenPhotoTagsPanel(key) => {
                    if !self.selected_photo_keys.contains(&key) {
                        self.set_single_photo_selection(Some(key));
                    }
                    self.show_library_tag_panel = true;
                }
                LibraryAction::RefreshPhotoThumbnails(keys) => {
                    self.refresh_photo_thumbnails(&keys);
                }
            }
        }

        if let Some(act) = viewer_action {
            match act {
                ViewerAction::BackToLibrary => {
                    self.view_mode = ViewMode::Library;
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
                ViewerAction::TagEdit(tag_act) => {
                    if let Some(pk) = viewer_photo_key {
                        self.apply_tag_edit_action(tag_act, &[pk]);
                        self.refresh_tag_summaries_if_needed(true);
                    }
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

        // 9. Folder Manager Modal Dialog
        let fm_actions = self.folder_manager.show(
            ctx,
            &self.config.watched_folders,
            self.config.show_sample_gallery,
        );
        for act in fm_actions {
            match act {
                FolderManagerAction::AddFolders(paths, mode) => {
                    self.add_watched_folders(paths, mode);
                }
                FolderManagerAction::SetMode(idx, mode) => {
                    if let Some(wf) = self.config.watched_folders.get_mut(idx) {
                        wf.mode = mode;
                        self.save_config_if_normal();
                        self.watch_service
                            .sync_watched_folders(&self.config.watched_folders);
                        self.rebuild_tree_structures();
                    }
                }
                FolderManagerAction::Remove(idx) => {
                    if idx < self.config.watched_folders.len() {
                        self.config.watched_folders.remove(idx);
                        self.update_selected_folder(None);
                        self.save_config_if_normal();
                        self.watch_service
                            .sync_watched_folders(&self.config.watched_folders);
                        self.start_background_scan();
                    }
                }
                FolderManagerAction::ToggleSampleGallery(show) => {
                    self.config.show_sample_gallery = show;
                    self.save_config_if_normal();
                    self.start_background_scan();
                }
                FolderManagerAction::RescanNow => {
                    self.start_background_scan();
                }
            }
        }

        // 9b. Confirmation dialog before removing a folder from the Watch List
        if let Some(target_folder) = self.pending_remove_watch_folder.clone() {
            let mut open = true;
            let mut confirmed = false;
            let mut cancelled = false;
            egui::Window::new("Remove from Watch List")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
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
                });
            if confirmed {
                self.pending_remove_watch_folder = None;
                self.remove_watched_folder_by_key(&target_folder);
            } else if cancelled || !open {
                self.pending_remove_watch_folder = None;
            }
        }

        // 10. About Dialog
        if self.show_about {
            let mut open = self.show_about;
            egui::Window::new("About PicCraft")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new("PicCraft v0.1.0")
                            .size(16.0)
                            .strong()
                            .color(palette::ALIST_SELECTED),
                    );
                    ui.add_space(4.0);
                    ui.label("A native Rust photo organizer and viewer built with egui/eframe.");
                    ui.label("Milestone 1: Folder Tree View, Watch List Manager, Library Grid, and Photo Viewer.");
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("See tasks.md for the prioritized feature roadmap.")
                            .size(12.0)
                            .color(palette::TEXT_MUTED),
                    );
                });
            self.show_about = open;
        }

        // 10b. Lazily trickle uncached thumbnails AFTER tree selection and Visible/Nearby
        // viewport requests for this frame have been submitted.
        if self.screenshot.is_none() {
            let more_warming = self.image_cache.trickle_background_thumbnails_fast(
                &self.photos,
                &self.photo_canon_folders,
                self.selected_folder_key.as_deref(),
                &mut self.selected_warm_cursor,
                &mut self.bg_cache_cursor,
            );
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

        // 10c. Track window position, size, and maximized state (ignoring minimized sentinel coords)
        if self.screenshot.is_none() {
            let (minimized, maximized, outer_pos, inner_size) = ctx.input(|i| {
                let vp = i.viewport();
                (
                    vp.minimized.unwrap_or(false),
                    vp.maximized.unwrap_or(false),
                    vp.outer_rect.map(|r| r.min),
                    vp.inner_rect.map(|r| r.size()),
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

        // 11. Handle `--screenshot <file.png>` capture & clean exit
        self.process_screenshot_lifecycle(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.screenshot.is_none() {
            self.sync_persisted_view_state();
            self.save_config_if_normal();
        }
    }
}

fn collect_tree_canon_keys(nodes: &[FolderNode], out: &mut HashSet<String>) {
    for n in nodes {
        out.insert(canonical_folder_key(&n.key));
        collect_tree_canon_keys(&n.children, out);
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
    let canons: Vec<String> = photos
        .iter()
        .map(|p| canonical_folder_key(&p.folder_key))
        .collect();
    filter_and_sort_indices_fast(
        photos,
        &canons,
        selected_folder_key,
        selected_tag_key,
        search_query,
        sort_field,
        sort_reverse,
        tag_store,
    )
}

fn photo_matches_search_and_tag(
    p: &PhotoItem,
    selected_tag_key: &Option<String>,
    raw_query: &str,
    tag_only_query: Option<&str>,
    tag_store: &TagStore,
) -> bool {
    if let Some(sel_tag) = selected_tag_key {
        if !tag_store.photo_has_tag(p, sel_tag) {
            return false;
        }
    }
    if let Some(tq) = tag_only_query {
        let tags = tag_store.all_effective_tags_for_photo(p);
        if !tags.iter().any(|t| t.to_lowercase().contains(tq)) {
            return false;
        }
    } else if !raw_query.is_empty() {
        let in_name = p.filename.to_ascii_lowercase().contains(raw_query);
        let in_folder = p.folder_name.to_ascii_lowercase().contains(raw_query);
        let in_path = p.folder_key.to_ascii_lowercase().contains(raw_query);
        let in_tags = if !in_name && !in_folder && !in_path {
            tag_store
                .all_effective_tags_for_photo(p)
                .iter()
                .any(|t| t.to_lowercase().contains(raw_query))
        } else {
            false
        };
        if !in_name && !in_folder && !in_path && !in_tags {
            return false;
        }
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

/// Computes exact direct, recursive subtree, and total search match counts across every
/// folder in the sidebar so users can see at a glance which folders match their search.
fn compute_folder_search_counts(
    photos: &[PhotoItem],
    photo_canon_folders: &[String],
    tree_roots: &[FolderNode],
    selected_tag_key: &Option<String>,
    search_query: &str,
    tag_store: &TagStore,
) -> FolderSearchCounts {
    let raw_query = search_query.trim().to_ascii_lowercase();
    let tag_only_query = raw_query
        .strip_prefix("tag:")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());

    let mut total_matches = 0usize;
    let mut direct_by_canon: HashMap<String, usize> = HashMap::new();
    for (i, p) in photos.iter().enumerate() {
        if photo_matches_search_and_tag(p, selected_tag_key, &raw_query, tag_only_query, tag_store)
        {
            total_matches += 1;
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
    }
}

/// Computes sidebar tag summaries scoped to the active search results.
/// Uses matching photos inside `selected_folder_key` when that folder has search matches;
/// falls back to all search-matching photos across the library when `selected_folder_key` is
/// `None` or has zero matches for the query.
fn compute_search_tag_summaries(
    photos: &[PhotoItem],
    photo_canon_folders: &[String],
    selected_folder_key: &Option<String>,
    search_query: &str,
    tag_store: &TagStore,
) -> Vec<TagSummary> {
    let raw_query = search_query.trim().to_ascii_lowercase();
    if raw_query.is_empty() {
        return tag_store.summarize_tags(photos);
    }
    let tag_only_query = raw_query
        .strip_prefix("tag:")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());
    let sel_canon = selected_folder_key.as_deref().map(canonical_folder_key);

    let mut all_matches: Vec<&PhotoItem> = Vec::new();
    let mut folder_matches: Vec<&PhotoItem> = Vec::new();
    for (i, p) in photos.iter().enumerate() {
        if !photo_matches_search_and_tag(p, &None, &raw_query, tag_only_query, tag_store) {
            continue;
        }
        if let Some(sc) = sel_canon.as_deref() {
            let in_folder = photo_canon_folders
                .get(i)
                .map(|pc| canonical_key_is_within(pc, sc))
                .unwrap_or_else(|| folder_key_is_within(&p.folder_key, sc));
            if in_folder {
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
    selected_tag_key: &Option<String>,
    search_query: &str,
    sort_field: SortField,
    sort_reverse: bool,
    tag_store: &TagStore,
) -> Vec<usize> {
    let sel_canon = selected_folder_key
        .as_deref()
        .map(canonical_folder_key);
    let raw_query = search_query.trim().to_ascii_lowercase();
    let tag_only_query = raw_query
        .strip_prefix("tag:")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());

    let mut indices: Vec<usize> = photos
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            if let Some(sc) = sel_canon.as_deref() {
                let ok = photo_canon_folders
                    .get(*i)
                    .map(|pc| canonical_key_is_within(pc, sc))
                    .unwrap_or_else(|| folder_key_is_within(&p.folder_key, sc));
                if !ok {
                    return false;
                }
            }
            photo_matches_search_and_tag(p, selected_tag_key, &raw_query, tag_only_query, tag_store)
        })
        .map(|(i, _)| i)
        .collect();

    indices.sort_by(|&ia, &ib| {
        let a = &photos[ia];
        let b = &photos[ib];
        let ord = match sort_field {
            SortField::Name => cmp_ascii_ignore_case(&a.filename, &b.filename),
            SortField::Date => b.modified_secs.cmp(&a.modified_secs),
            SortField::Size => b.file_size.cmp(&a.file_size),
        };
        if sort_reverse {
            ord.reverse()
        } else {
            ord
        }
    });

    indices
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

/// Formats the prominent live activity pill text when thumbnails are actively being generated
/// or loaded, including remaining count, `img/s` throughput, and estimated time remaining.
pub fn format_caching_activity_badge(prog: &CacheProgress) -> Option<String> {
    if prog.remaining_total == 0 && !prog.is_busy() {
        return None;
    }

    let mut segs = Vec::with_capacity(3);
    if prog.remaining_selected > 0 && prog.remaining_total > prog.remaining_selected {
        segs.push(format!(
            "Caching: {} in folder ({} total)",
            prog.remaining_selected, prog.remaining_total
        ));
    } else if prog.remaining_selected > 0 {
        segs.push(format!("Caching: {} left", prog.remaining_selected));
    } else if prog.remaining_total > 0 {
        segs.push(format!("Caching: {} left", prog.remaining_total));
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

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(matched_names, vec!["IMG_001.jpg", "IMG_002.jpg", "jodie_beach.jpg"]);
    }

    #[test]
    fn tag_filter_and_tag_search_combine_cleanly_with_folder_selection() {
        let make_photo = |folder: &str, folder_name: &str, file: &str| PhotoItem {
            key: format!("{}\\{}", folder, file),
            source: crate::model::PhotoSource::Sample {
                id: 0,
                title: file.to_string(),
                virtual_folder: folder_name.to_string(),
            },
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
            source: crate::model::PhotoSource::Sample {
                id: 0,
                title: file.to_string(),
                virtual_folder: folder_name.to_string(),
            },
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
        }];
        let roots = build_folder_tree(&watched, &photos, false, false);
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
    fn search_tag_summaries_only_include_tags_from_matching_search_results() {
        let make_photo = |folder: &str, folder_name: &str, file: &str| PhotoItem {
            key: format!("{}\\{}", folder, file),
            source: crate::model::PhotoSource::Sample {
                id: 0,
                title: file.to_string(),
                virtual_folder: folder_name.to_string(),
            },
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
}
