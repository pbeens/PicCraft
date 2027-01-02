use crate::diagnostics::{CacheDiagnosticsSnapshot, ContentionMetrics};
use crate::disk_cache::{CacheConfig, DiskCache, ImageTier, IndexedPhotoFast, PhotoDescriptor};
use crate::model::{canonical_folder_key, canonical_key_is_within, folder_key_is_within, PhotoItem};
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Thumbnails kept ready to draw, about 300 KB each. The least recently shown are dropped first, but
/// never one that is on screen.
pub const MAX_GPU_THUMB_TEXTURES: usize = 1000;
pub const MAX_GPU_PREVIEW_TEXTURES: usize = 16;
/// Full-size photos kept besides those on screen. One of 24 megapixels takes about 100 MB.
const MAX_GPU_ORIGINAL_TEXTURES: usize = 2;
/// Image data sent to the graphics card per frame: about 25 thumbnails, or one large preview, while
/// the user is scrolling or clicking, and three times that when idle.
const INTERACTIVE_UPLOAD_PIXELS_PER_FRAME: u64 = 2_000_000;
const NORMAL_UPLOAD_PIXELS_PER_FRAME: u64 = 6_000_000;
pub const MAX_SELECTED_FOLDER_QUEUE: usize = 128;
pub const MAX_BACKGROUND_QUEUE: usize = 256;

/// Tunable controls for adaptive interaction-aware throttling.
///
/// While the user interacts (clicks, scrolls, changes folders, drags/resizes/minimizes/maximizes,
/// or uses keyboard shortcuts), background thumbnail warming pauses immediately and per-frame GPU
/// texture uploads drop sharply so the UI stays responsive. After `idle_resume_delay` with no
/// interaction, background warming resumes smoothly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InteractionThrottleConfig {
    /// Idle period after the most recent user interaction before resuming background caching.
    pub idle_resume_delay: Duration,
    /// Maximum background-warming workers allowed during active user interaction (`0` = paused).
    pub paused_bg_workers: usize,
    /// Maximum background-warming workers allowed during idle background caching (caps CPU usage
    /// so OS window management and UI responsiveness are never starved).
    pub idle_bg_workers: usize,
    /// Maximum GPU texture uploads per frame while the user is actively interacting.
    pub interactive_uploads_per_frame: usize,
    /// Maximum GPU texture uploads per frame during settled/idle frames.
    pub normal_uploads_per_frame: usize,
    /// Duration to show the non-modal "Caching resumed" notice after resuming from pause.
    pub resumed_notice_duration: Duration,
}

impl Default for InteractionThrottleConfig {
    fn default() -> Self {
        let cores = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        // Keep background caching capped conservatively (1..=2 workers) so OS/DWM/UI and
        // interactive disk I/O always have generous headroom during steady-state warming.
        let idle_bg_workers = (cores / 3).clamp(1, 2);
        Self {
            idle_resume_delay: Duration::from_millis(750),
            paused_bg_workers: 0,
            idle_bg_workers,
            interactive_uploads_per_frame: 32,
            normal_uploads_per_frame: 64,
            resumed_notice_duration: Duration::from_secs(3),
        }
    }
}

/// High-level non-modal status of background caching for the banner and footer UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CachingActivityState {
    #[default]
    Idle,
    Active,
    PausedForInteraction,
    PausedManually,
    ResumedNotice,
}

/// Lightweight telemetry snapshot for diagnostics and interactive-responsiveness verification.
#[derive(Debug, Clone, Copy, Default)]
pub struct CacheInstrumentation {
    pub last_selection_to_thumb_ms: Option<f64>,
    pub last_selection_to_preview_ms: Option<f64>,
    pub interactive_queue_depth: usize,
    pub bg_queue_depth: usize,
    pub active_interactive_workers: usize,
    pub active_bg_workers: usize,
    pub total_completed_jobs: usize,
    pub last_frame_uploads: usize,
    pub total_uploads: usize,
    pub stale_interactive_cancelled: usize,
    pub stale_interactive_dropped: usize,
    pub pause_count: usize,
    pub resume_count: usize,
}

/// Scheduling priority for lazy thumbnail and preview generation.
///
/// Order (highest to lowest):
/// 1. `Visible` — active viewer image and thumbnails currently visible in the viewport.
/// 2. `SelectedFolder` — images inside the currently selected folder and its descendants.
/// 3. `Nearby` — nearby grid rows or adjacent viewer images outside the selected-folder boost.
/// 4. `Background` — remaining library images warmed lazily to disk cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LoadPriority {
    /// Active viewer image and thumbnails currently visible in the viewport.
    Visible = 0,
    /// Images anywhere inside the currently selected folder (including all descendants).
    SelectedFolder = 1,
    /// Adjacent grid rows or next/previous photo in Viewer.
    Nearby = 2,
    /// Remaining library items warmed lazily to disk cache in the background.
    Background = 3,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextureKey {
    pub photo_key: String,
    pub file_size: u64,
    pub modified_secs: i64,
    pub tier: ImageTier,
    pub max_edge: u32,
    pub rotation_steps: u8,
}

#[derive(Debug, Clone)]
pub struct WorkJob {
    pub key: TextureKey,
    pub photo: PhotoDescriptor,
    pub priority: LoadPriority,
    /// When false (background warming), the worker builds & persists the disk artifact
    /// without returning pixel buffers for GPU upload.
    pub need_pixels: bool,
    /// Optional selection epoch for active interactive requests so superseded selections
    /// can be dropped without overwriting newer user selections (while keeping disk files).
    pub request_epoch: Option<u64>,
}

struct WorkResult {
    key: TextureKey,
    folder_key: String,
    image: Option<ColorImage>,
    original_dims: Option<(u32, u32)>,
    error: Option<String>,
    need_pixels: bool,
    newly_cached_thumb: bool,
    embedded_keywords: Option<Vec<String>>,
    imported_people: Option<(Vec<String>, Vec<String>)>,
    file_caption: Option<String>,
    request_epoch: Option<u64>,
}

/// Bounded, deduplicated priority queue shared by a fixed worker pool.
pub struct PriorityWorkQueue {
    visible: VecDeque<TextureKey>,
    selected_folder: VecDeque<TextureKey>,
    nearby: VecDeque<TextureKey>,
    background: VecDeque<TextureKey>,
    jobs: HashMap<TextureKey, WorkJob>,
    in_flight: usize,
    bg_in_flight: usize,
    bg_paused: bool,
    /// Single authoritative manual-pause flag shared with `ImageCache`, the top banner,
    /// scheduler, and worker threads. Never cleared by interaction timers or worker completions.
    manual_pause: Arc<AtomicBool>,
    max_bg_in_flight: usize,
    paused_bg_in_flight: usize,
    shutdown: bool,
}

impl PriorityWorkQueue {
    pub fn new() -> Self {
        Self::new_with_manual_pause(Arc::new(AtomicBool::new(false)))
    }

    pub fn new_with_manual_pause(manual_pause: Arc<AtomicBool>) -> Self {
        Self {
            visible: VecDeque::new(),
            selected_folder: VecDeque::new(),
            nearby: VecDeque::new(),
            background: VecDeque::new(),
            jobs: HashMap::new(),
            in_flight: 0,
            bg_in_flight: 0,
            bg_paused: false,
            manual_pause,
            max_bg_in_flight: 4,
            paused_bg_in_flight: 0,
            shutdown: false,
        }
    }

    pub fn set_background_throttle(
        &mut self,
        paused: bool,
        paused_bg_limit: usize,
        idle_bg_limit: usize,
    ) {
        self.bg_paused = paused;
        self.paused_bg_in_flight = paused_bg_limit;
        self.max_bg_in_flight = idle_bg_limit;
    }

    /// Enqueues a job or promotes an already-queued job to a higher priority.
    /// Returns true if the job is newly queued or promoted.
    pub fn enqueue(&mut self, job: WorkJob) -> bool {
        if let Some(existing) = self.jobs.get_mut(&job.key) {
            let mut changed = false;
            if job.need_pixels && !existing.need_pixels {
                existing.need_pixels = true;
                changed = true;
            }
            if job.request_epoch.is_some() && job.request_epoch != existing.request_epoch {
                existing.request_epoch = job.request_epoch;
                changed = true;
            }
            if job.priority < existing.priority {
                let old_prio = existing.priority;
                if job.priority == LoadPriority::SelectedFolder
                    && self.selected_folder.len() >= MAX_SELECTED_FOLDER_QUEUE
                {
                    return changed;
                }
                existing.priority = job.priority;
                self.remove_from_deque(&job.key, old_prio);
                self.push_to_deque(job.key, job.priority);
                changed = true;
            }
            return changed;
        }

        if job.priority == LoadPriority::SelectedFolder
            && self.selected_folder.len() >= MAX_SELECTED_FOLDER_QUEUE
        {
            return false;
        }
        if job.priority == LoadPriority::Background && self.background.len() >= MAX_BACKGROUND_QUEUE
        {
            return false;
        }

        let key = job.key.clone();
        let prio = job.priority;
        self.jobs.insert(key.clone(), job);
        self.push_to_deque(key, prio);
        true
    }

    /// Cancels queued (not yet in-flight) interactive `Preview` / `Original` requests or older
    /// selection-epoch jobs for photos other than `newest_photo_key` so stale clicks never delay
    /// or overwrite the user's newest selection. Never deletes disk cache files.
    pub fn cancel_stale_interactive(&mut self, newest_photo_key: Option<&str>) -> Vec<TextureKey> {
        let stale_keys: Vec<TextureKey> = self
            .jobs
            .iter()
            .filter_map(|(k, job)| {
                let is_different_photo = newest_photo_key
                    .map(|nk| k.photo_key != nk)
                    .unwrap_or(true);
                let is_superseded = is_different_photo
                    && (matches!(k.tier, ImageTier::Preview | ImageTier::Original)
                        || job.request_epoch.is_some());
                if is_superseded {
                    Some(k.clone())
                } else {
                    None
                }
            })
            .collect();
        for key in &stale_keys {
            self.remove(key);
        }
        stale_keys
    }

    #[cfg(test)]
    pub fn pop_next(&mut self) -> Option<WorkJob> {
        self.pop_next_for_pool(false)
    }

    /// Pops the highest-priority eligible job for a worker thread.
    /// When `respect_bg_pause` is true (generation pool), `Visible` jobs are always eligible,
    /// while non-`Visible` background work (`SelectedFolder`, `Nearby`, `Background`) respects
    /// the adaptive pause / active-worker throttle limit so background caching yields CPU
    /// immediately during user interaction.
    pub fn pop_next_for_pool(&mut self, respect_bg_pause: bool) -> Option<WorkJob> {
        if let Some(key) = self.visible.pop_front() {
            return self.jobs.remove(&key);
        }
        if respect_bg_pause {
            if self.manual_pause.load(Ordering::Acquire) {
                return None;
            }
            let allowed_bg = if self.bg_paused {
                self.paused_bg_in_flight
            } else {
                self.max_bg_in_flight
            };
            if self.bg_in_flight >= allowed_bg {
                return None;
            }
        }
        let key = self
            .selected_folder
            .pop_front()
            .or_else(|| self.nearby.pop_front())
            .or_else(|| self.background.pop_front())?;
        self.jobs.remove(&key)
    }

    /// Updates queued jobs immediately when the selected folder changes:
    /// - Preserves all jobs already in flight on worker threads and never deletes cached files.
    /// - When `new_selected` is `Some(folder)`:
    ///   - Keeps `Visible` jobs that belong to `folder` (including descendants) at `Visible`,
    ///     and demotes/cancels stale `Visible` and `Nearby` jobs outside `folder` so they
    ///     never block the newly selected folder's images from loading first!
    ///   - Keeps `SelectedFolder` jobs inside `folder` and promotes matching `Nearby` /
    ///     `Background` jobs to `SelectedFolder` (up to `MAX_SELECTED_FOLDER_QUEUE`).
    ///   - Demotes/cancels `SelectedFolder` jobs from the previous folder.
    /// - When `new_selected` is `None` (All Photos):
    ///   - Demotes/cancels queued `SelectedFolder` jobs back to `Background`.
    ///
    /// Returns `(promoted_to_selected, demoted_to_background, cancelled)` so callers can keep
    /// their pending map in sync.
    pub fn reprioritize_for_selected_folder(
        &mut self,
        new_selected: Option<&str>,
    ) -> (Vec<TextureKey>, Vec<TextureKey>, Vec<TextureKey>) {
        let mut promoted = Vec::new();
        let mut demoted = Vec::new();
        let mut cancelled = Vec::new();

        // Helper: demote a stale job to Background (dropping GPU pixel requirement if it was
        // only needed for the old viewport) or cancel it if the Background queue is full.
        let demote_or_cancel = |key: TextureKey,
                                    background: &mut VecDeque<TextureKey>,
                                    jobs: &mut HashMap<TextureKey, WorkJob>,
                                    demoted: &mut Vec<TextureKey>,
                                    cancelled: &mut Vec<TextureKey>| {
            if background.len() < MAX_BACKGROUND_QUEUE {
                if let Some(job) = jobs.get_mut(&key) {
                    job.priority = LoadPriority::Background;
                    job.need_pixels = false;
                }
                background.push_back(key.clone());
                demoted.push(key);
            } else {
                jobs.remove(&key);
                cancelled.push(key);
            }
        };

        // 1. Demote or cancel stale `Visible` jobs that fall outside `new_selected`.
        if let Some(sel) = new_selected {
            let old_visible: Vec<TextureKey> = std::mem::take(&mut self.visible).into_iter().collect();
            for key in old_visible {
                let matches = self
                    .jobs
                    .get(&key)
                    .map(|job| folder_key_is_within(&job.photo.folder_key, sel))
                    .unwrap_or(false);
                if matches {
                    self.visible.push_back(key);
                } else {
                    demote_or_cancel(
                        key,
                        &mut self.background,
                        &mut self.jobs,
                        &mut demoted,
                        &mut cancelled,
                    );
                }
            }
        }

        // 2. Demote or cancel queued `SelectedFolder` jobs that no longer belong to `new_selected`.
        let old_selected: Vec<TextureKey> = std::mem::take(&mut self.selected_folder)
            .into_iter()
            .collect();
        for key in old_selected {
            let still_matches = new_selected
                .and_then(|sel| {
                    self.jobs
                        .get(&key)
                        .map(|job| folder_key_is_within(&job.photo.folder_key, sel))
                })
                .unwrap_or(false);
            if still_matches {
                self.selected_folder.push_back(key);
            } else {
                demote_or_cancel(
                    key,
                    &mut self.background,
                    &mut self.jobs,
                    &mut demoted,
                    &mut cancelled,
                );
            }
        }

        // 3. Reclassify queued `Nearby` and `Background` jobs against `new_selected`.
        if let Some(sel) = new_selected {
            let nearby_keys: Vec<TextureKey> = std::mem::take(&mut self.nearby).into_iter().collect();
            for key in nearby_keys {
                let matches = self
                    .jobs
                    .get(&key)
                    .map(|job| folder_key_is_within(&job.photo.folder_key, sel))
                    .unwrap_or(false);
                if matches && self.selected_folder.len() < MAX_SELECTED_FOLDER_QUEUE {
                    if let Some(job) = self.jobs.get_mut(&key) {
                        job.priority = LoadPriority::SelectedFolder;
                    }
                    self.selected_folder.push_back(key.clone());
                    promoted.push(key);
                } else if matches {
                    self.nearby.push_back(key);
                } else {
                    demote_or_cancel(
                        key,
                        &mut self.background,
                        &mut self.jobs,
                        &mut demoted,
                        &mut cancelled,
                    );
                }
            }

            let bg_keys: Vec<TextureKey> = std::mem::take(&mut self.background).into_iter().collect();
            for key in bg_keys {
                let matches = self
                    .jobs
                    .get(&key)
                    .map(|job| folder_key_is_within(&job.photo.folder_key, sel))
                    .unwrap_or(false);
                if matches && self.selected_folder.len() < MAX_SELECTED_FOLDER_QUEUE {
                    if let Some(job) = self.jobs.get_mut(&key) {
                        job.priority = LoadPriority::SelectedFolder;
                    }
                    self.selected_folder.push_back(key.clone());
                    promoted.push(key);
                } else {
                    self.background.push_back(key);
                }
            }
        }

        (promoted, demoted, cancelled)
    }

    /// Takes queued jobs for `unwanted` thumbnails out of the on-screen queues, because the user has
    /// scrolled past them. With `keep_warming`, they are still prepared on disk in the background.
    /// Returns the keys that were found; jobs already on a worker thread are not affected.
    fn retire(&mut self, unwanted: &HashSet<TextureKey>, keep_warming: bool) -> Vec<TextureKey> {
        let mut retired = Vec::new();
        for deque in [&mut self.visible, &mut self.nearby] {
            deque.retain(|k| {
                let stale = unwanted.contains(k);
                if stale {
                    retired.push(k.clone());
                }
                !stale
            });
        }
        for key in &retired {
            if keep_warming {
                if let Some(job) = self.jobs.get_mut(key) {
                    job.priority = LoadPriority::Background;
                    job.need_pixels = false;
                    job.request_epoch = None;
                }
                self.background.push_back(key.clone());
            } else {
                self.jobs.remove(key);
            }
        }
        retired
    }

    pub fn clear_pending(&mut self) {
        self.visible.clear();
        self.selected_folder.clear();
        self.nearby.clear();
        self.background.clear();
        self.jobs.clear();
    }

    pub fn remove(&mut self, key: &TextureKey) -> bool {
        if let Some(job) = self.jobs.remove(key) {
            self.remove_from_deque(key, job.priority);
            true
        } else {
            false
        }
    }

    pub fn counts(&self) -> (usize, usize, usize, usize, usize) {
        (
            self.visible.len(),
            self.selected_folder.len(),
            self.nearby.len(),
            self.background.len(),
            self.in_flight,
        )
    }

    fn push_to_deque(&mut self, key: TextureKey, prio: LoadPriority) {
        match prio {
            LoadPriority::Visible => {
                // Active Viewer Previews and Originals always jump to the front ahead of thumbnails.
                if matches!(key.tier, ImageTier::Preview | ImageTier::Original) {
                    self.visible.push_front(key);
                } else {
                    self.visible.push_back(key);
                }
            }
            LoadPriority::SelectedFolder => self.selected_folder.push_back(key),
            LoadPriority::Nearby => self.nearby.push_back(key),
            LoadPriority::Background => self.background.push_back(key),
        }
    }

    fn remove_from_deque(&mut self, key: &TextureKey, prio: LoadPriority) {
        let dq = match prio {
            LoadPriority::Visible => &mut self.visible,
            LoadPriority::SelectedFolder => &mut self.selected_folder,
            LoadPriority::Nearby => &mut self.nearby,
            LoadPriority::Background => &mut self.background,
        };
        if let Some(pos) = dq.iter().position(|k| k == key) {
            dq.remove(pos);
        }
    }
}

/// What a check of one photo's files found, for the app to apply.
pub struct FileCheck {
    pub key: String,
    pub file_size: u64,
    pub modified_secs: i64,
    /// Present when the photo or its sidecar had to be read.
    pub keywords: Option<Vec<String>>,
    /// Present when something the file says hasn't been dealt with.
    pub unsettled: Option<crate::file_meta::Record>,
}

/// Rereads the photos asked about whose file or sidecar changed since last time. A request for a
/// single photo (the one being looked at) goes ahead of a whole folder.
fn check_files(
    requests: Receiver<Vec<PhotoItem>>,
    results: mpsc::Sender<Vec<FileCheck>>,
    disk_cache: Arc<DiskCache>,
    store: Arc<Mutex<crate::file_meta::Store>>,
    ctx: Option<egui::Context>,
) {
    let mut queue: VecDeque<PhotoItem> = VecDeque::new();
    let take = |queue: &mut VecDeque<PhotoItem>, mut photos: Vec<PhotoItem>| {
        if photos.len() == 1 {
            queue.push_front(photos.remove(0));
        } else {
            queue.extend(photos);
        }
    };
    let mut found: Vec<FileCheck> = Vec::new();
    loop {
        if queue.is_empty() {
            let Ok(photos) = requests.recv() else {
                return;
            };
            take(&mut queue, photos);
        }
        while let Ok(photos) = requests.try_recv() {
            take(&mut queue, photos);
        }
        if let Some(photo) = queue.pop_front() {
            found.extend(check_file(photo, &disk_cache, &store));
        }
        if !found.is_empty() && (queue.is_empty() || found.len() >= 50) {
            if results.send(std::mem::take(&mut found)).is_err() {
                return;
            }
            if let Some(ctx) = &ctx {
                ctx.request_repaint();
            }
        }
        if queue.is_empty() {
            if let Ok(mut store) = store.lock() {
                store.save();
            }
        }
    }
}

/// Reads once more the DNGs that an earlier version read incompletely. It shows no progress and
/// stops while the person is using PicCraft; what is left is read after the next start.
#[allow(clippy::too_many_arguments)]
fn reread_incomplete(
    photos: &[PhotoItem],
    disk_cache: &DiskCache,
    store: &Mutex<crate::file_meta::Store>,
    checks: Option<mpsc::Sender<Vec<PhotoItem>>>,
    results: mpsc::Sender<Vec<BackfillFound>>,
    cancel: &AtomicBool,
    pause: &AtomicBool,
    ctx: Option<egui::Context>,
) {
    let todo = disk_cache.photos_to_reread(photos);
    if todo.is_empty() {
        return;
    }
    let started = Instant::now();
    crate::freeze_log::note(&format!("Rereading {} DNGs that an earlier version read", todo.len()));
    if let (Ok(mut store), Some(dir)) = (store.lock(), disk_cache.cache_dir()) {
        store.open(&dir);
    }
    let mut found: Vec<BackfillFound> = Vec::new();
    // Photos whose stars, flag and caption were read too. The file checker decides about those,
    // and saves its list after each batch, so the batches are large.
    let mut to_check: Vec<PhotoItem> = Vec::new();
    let send = |found: &mut Vec<BackfillFound>, to_check: &mut Vec<PhotoItem>| {
        if !found.is_empty() {
            let _ = results.send(std::mem::take(found));
        }
        if let Some(checks) = checks.as_ref().filter(|_| !to_check.is_empty()) {
            let _ = checks.send(std::mem::take(to_check));
        }
        if let Some(ctx) = &ctx {
            ctx.request_repaint();
        }
    };
    for photo in todo {
        while pause.load(Ordering::Relaxed) && !cancel.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(80));
        }
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let outcome = disk_cache.reread_photo(&photo);
        found.push((photo.key.clone(), outcome));
        if store.lock().is_ok_and(|s| s.needs_reread(&photo.key)) {
            to_check.push(photo);
        }
        if found.len() >= 250 {
            send(&mut found, &mut to_check);
        }
    }
    send(&mut found, &mut to_check);
    disk_cache.flush_index_if_dirty();
    crate::freeze_log::note(&format!(
        "Rereading DNGs ended after {:.0} s; {} left",
        started.elapsed().as_secs_f64(),
        disk_cache.photos_to_reread(photos).len()
    ));
}

fn check_file(
    mut photo: PhotoItem,
    disk_cache: &DiskCache,
    store: &Mutex<crate::file_meta::Store>,
) -> Option<FileCheck> {
    let crate::model::PhotoSource::Disk(path) = photo.source.clone();
    let stamp = crate::file_meta::Stamp::of(&path)?;
    let listed_differently =
        stamp.size != photo.file_size || stamp.modified_secs() != photo.modified_secs;
    let before = {
        let mut store = store.lock().ok()?;
        if let Some(dir) = disk_cache.cache_dir() {
            store.open(&dir);
        }
        store.get(&photo.key).cloned()
    };
    let unchanged = before.as_ref().is_some_and(|r| crate::file_meta::is_current(r, &path));
    // A question that was never answered is asked again.
    let unsettled = before.as_ref().is_some_and(crate::file_meta::Record::has_unsettled);
    if unchanged && !listed_differently && !unsettled {
        return None;
    }
    photo.file_size = stamp.size;
    photo.modified_secs = stamp.modified_secs();
    // Brings the camera details up to date; captions are decided from the record below.
    disk_cache.read_details_for_photo(&photo);
    let mut record = before.clone();
    let mut keywords = None;
    if !unchanged {
        if let Some(mut read) = crate::file_meta::read(&path) {
            if let Some(before) = &before {
                read.keep_settled(before);
            }
            keywords = Some(read.keywords.clone());
            if let Ok(mut store) = store.lock() {
                store.set(photo.key.clone(), read.clone());
            }
            record = Some(read);
        }
    }
    Some(FileCheck {
        key: photo.key,
        file_size: stamp.size,
        modified_secs: stamp.modified_secs(),
        keywords,
        unsettled: record.filter(crate::file_meta::Record::has_unsettled),
    })
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CacheProgress {
    pub visible_pending: usize,
    pub selected_folder_pending: usize,
    pub nearby_pending: usize,
    pub background_pending: usize,
    pub in_flight: usize,
    /// Background-pool jobs already in flight when pause took effect (shown separately from paused queued count).
    pub bg_in_flight: usize,
    /// Already-running background jobs that completed while caching was paused (explained explicitly
    /// without silently ticking down the frozen paused remaining count).
    pub in_flight_finished_while_paused: usize,
    /// Unique library photos with a ready cached thumbnail (`completed + remaining_total + failed == library_photos`).
    pub completed: usize,
    /// Non-disk / sample or explicitly skipped library photos (separate from failed files).
    pub skipped: usize,
    /// Unique library photos whose thumbnail could not be decoded.
    pub failed: usize,
    pub disk_hits: usize,
    /// Metadata-only header / `.picasa.ini` scans completed off-UI-thread (separate from thumbnail generation).
    pub metadata_scans: usize,
    /// True while background people/metadata backfill is actively scanning unbackfilled photos.
    pub metadata_backfill_active: bool,
    /// Remaining photos queued (including active) for header-only metadata backfill.
    pub metadata_backfill_remaining: usize,
    /// Tasks completed in the current preparation session (newly cached/processed thumbnails
    /// plus metadata backfill scans). Used by the determinate preparation progress bar so
    /// previously cached photos never inflate the bar to a misleading 95%+.
    pub session_completed: usize,
    /// Total preparation tasks still remaining (queued + currently active) across thumbnails
    /// and metadata backfill in the current preparation session.
    pub session_remaining: usize,
    /// True when the user explicitly clicked "Pause Caching" (stays paused until resumed).
    pub is_manually_paused: bool,
    /// Total uncached disk thumbnails remaining across the entire library (monotonic countdown).
    pub remaining_total: usize,
    /// Total uncached disk thumbnails remaining inside the currently selected folder & descendants.
    pub remaining_selected: usize,
    /// Persistent on-disk Thumbnail cache size in bytes (`None` if disk caching is disabled).
    /// Strictly excludes in-memory / GPU texture cache memory.
    pub disk_cache_bytes: Option<u64>,
    /// Smoothed thumbnail generation throughput over the recent sliding window (`images / sec`).
    pub thumbs_per_sec: Option<f32>,
    /// Estimated seconds remaining for active thumbnail caching (folder-scoped if a folder has
    /// uncached items, otherwise library-wide).
    pub eta_secs: Option<u64>,
    /// Current adaptive interaction state (`Idle`, `Active`, `PausedForInteraction`, `ResumedNotice`).
    pub activity_state: CachingActivityState,
    #[allow(dead_code)]
    pub source_decodes: usize,
    #[allow(dead_code)]
    pub original_tier_loads: usize,
}

impl CacheProgress {
    pub fn total_active(&self) -> usize {
        self.visible_pending
            + self.selected_folder_pending
            + self.nearby_pending
            + self.background_pending
            + self.in_flight
    }

    pub fn is_busy(&self) -> bool {
        self.total_active() > 0
    }
}

pub enum TextureLookup<'a> {
    Ready(&'a TextureHandle),
    Loading,
    Failed(&'a str),
}

/// What is shown in place of thumbnails that are out of date, so that they don't go blank.
#[derive(Default)]
struct StandIns {
    /// By photo key, until the new thumbnail is ready.
    pictures: HashMap<String, TextureHandle>,
    /// The photo whose edits are being made. Nothing is drawn for it until that is over.
    held: Option<String>,
}

struct CachedTexture {
    handle: TextureHandle,
    last_used: u64,
}

#[derive(Debug, Clone, Copy)]
struct PausedDisplaySnapshot {
    remaining_total: usize,
    remaining_selected: usize,
    ready_total: usize,
    session_thumbs_completed: usize,
    metadata_backfill_remaining: usize,
    metadata_backfill_completed: usize,
}

/// Which thumbnails the screen has asked for lately.
#[derive(Default)]
struct OnScreen {
    /// Thumbnails asked for since the last `poll` that were not ready to draw.
    wanted: HashSet<TextureKey>,
    /// Whether any thumbnail at all was asked for since the last `poll`.
    any_requested: bool,
    /// `lru_clock` at the last `poll`: textures used after it are on screen now.
    clock_at_last_poll: u64,
}

/// What the background header read returns for a selected photo: its key, Date Taken, camera,
/// displayed size, and its other camera details and position.
type MetaRead = (
    String,
    Option<String>,
    Option<String>,
    Option<(u32, u32)>,
    crate::photo_details::PhotoDetails,
);

/// One photo's findings from the background pass: its key, people's names with their sources,
/// and a caption from the file to store.
type BackfillFound = (String, crate::disk_cache::BackfillOutcome);

/// Photos already dealt with that one step of background caching may pass over. Each is only a
/// lookup in memory, so a library of 200,000 is crossed in about 2 seconds.
const MAX_SETTLED_PER_TICK: usize = 8192;

pub struct ImageCache {
    disk_cache: Arc<DiskCache>,
    /// Dedicated fast-lane queue for already-cached disk hits and synthetic samples so
    /// cached folders load immediately without waiting behind slow full-image generation.
    fast_queue: Arc<(Mutex<PriorityWorkQueue>, Condvar)>,
    fast_workers: Vec<JoinHandle<()>>,
    /// Generation queue for uncached thumbnails, previews, and explicit Original loads.
    queue: Arc<(Mutex<PriorityWorkQueue>, Condvar)>,
    workers: Vec<JoinHandle<()>>,
    res_rx: Receiver<WorkResult>,

    textures: HashMap<TextureKey, CachedTexture>,
    stand_ins: StandIns,
    /// Saved per-photo rotation (90-degree clockwise steps) keyed by `PhotoItem::key`. Folded into
    /// every texture key so the grid, viewer, and filmstrip all show the photo the way the user left it.
    user_rotation: HashMap<String, u8>,
    failed: HashMap<TextureKey, String>,
    failed_thumb_photos: HashSet<String>,
    pending: HashMap<TextureKey, LoadPriority>,
    on_screen: OnScreen,
    lru_clock: u64,
    ready_total: usize,
    remaining_total: usize,
    remaining_selected: usize,
    /// Thumbnails completed (cached or failed) during the active preparation session.
    session_thumbs_completed: usize,
    /// Tracks whether the previous preparation session finished at 0 remaining so a later
    /// new batch starts cleanly from 0%.
    prep_session_was_idle: bool,
    active_selected_folder: Option<String>,
    active_selected_folder_canon: Option<String>,
    /// Precomputed per-photo canonical folder keys & thumbnail hashes (rebuilt once per scan)
    /// so clicking a folder across 50,000+ photos recomputes remaining counts in <1 ms.
    indexed_photos: Vec<IndexedPhotoFast>,
    /// Same table for photos in hidden watched folders. They are not browsable, but their
    /// thumbnails are still prepared, so they count toward the preparation totals.
    hidden_indexed_photos: Vec<IndexedPhotoFast>,
    /// Sliding window of recent task completion timestamps (thumbnails or metadata backfill)
    /// for accurate live `img/s` & ETA.
    recent_thumb_completions: VecDeque<Instant>,
    gen_burst_started: Option<Instant>,
    last_observed_backfill_completed: usize,
    pub discovered_dims: HashMap<String, (u32, u32)>,
    pub discovered_embedded_keywords: Vec<(String, Vec<String>)>,
    pub discovered_imported_people: Vec<(String, Vec<String>, Vec<String>)>,
    /// Lazy header-only cache of EXIF/XMP Date Taken strings keyed by photo key.
    date_taken_cache: HashMap<String, Option<String>>,
    /// Dedicated non-blocking background channel for EXIF/XMP Date Taken header reads so
    /// clicking an already-cached thumbnail NEVER performs synchronous file I/O on the UI thread.
    meta_tx: Option<mpsc::Sender<(String, std::path::PathBuf)>>,
    meta_rx: Option<Receiver<MetaRead>>,
    camera_cache: HashMap<String, Option<String>>,
    /// Lens, exposure and GPS position for photos that have been selected, read with the camera.
    /// Kept in memory only.
    details_cache: HashMap<String, crate::photo_details::PhotoDetails>,
    /// Low-priority, interaction-pause-aware background backfill for migrated v3 -> v4 cache entries.
    people_backfill_rx: Option<Receiver<Vec<BackfillFound>>>,
    /// Asks the details thread to check photos' files again (a folder or photo was opened).
    details_check_tx: Option<mpsc::Sender<Vec<PhotoItem>>>,
    details_check_rx: Option<Receiver<Vec<FileCheck>>>,
    /// What photos' files and sidecars said the last time they were read.
    file_store: Arc<Mutex<crate::file_meta::Store>>,
    /// Captions read from files that the app should now store: `(photo key, caption)`.
    discovered_file_captions: Vec<(String, String)>,
    people_backfill_pause: Arc<AtomicBool>,
    people_backfill_cancel: Arc<AtomicBool>,
    people_backfill_active: Arc<AtomicBool>,
    people_backfill_remaining: Arc<AtomicUsize>,
    people_backfill_session_completed: Arc<AtomicUsize>,
    metadata_scans_completed: Arc<AtomicUsize>,
    repaint_ctx: Option<Context>,

    // Adaptive interaction mode, single authoritative manual pause, & active-selection prioritization
    throttle_config: InteractionThrottleConfig,
    manual_pause: Arc<AtomicBool>,
    bg_paused: bool,
    paused_with_remaining_work: bool,
    /// Frozen display counters captured at pause entry so pausing stops all visible progress
    /// metrics from advancing while already-running workers finish safely; cleared atomically
    /// when caching resumes.
    paused_display_snapshot: Option<PausedDisplaySnapshot>,
    in_flight_finished_while_paused: usize,
    skipped_photos_count: usize,
    last_interaction_at: Option<Instant>,
    resumed_notice_until: Option<Instant>,
    active_photo_key: Option<String>,
    active_selection_epoch: u64,
    active_selection_started_at: Option<Instant>,
    instrumentation: CacheInstrumentation,
    last_frame_drain_ms: f64,
    last_frame_gpu_upload_ms: f64,
    last_frame_upload_pixels: u64,
    completed_waiting_upload: Arc<std::sync::atomic::AtomicUsize>,
}

/// Files what is stored under `old` under `new` instead.
fn rekey<V>(map: &mut HashMap<String, V>, old: &str, new: &str) {
    if let Some(value) = map.remove(old) {
        map.insert(new.to_string(), value);
    }
}

#[cfg(windows)]
fn lower_current_thread_priority() {
    // Win32 `THREAD_PRIORITY_BELOW_NORMAL` (-1) ensures background thumbnail decodes always
    // yield immediately to the UI thread, DWM window compositor, and interactive fast-lane workers.
    extern "system" {
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(h_thread: isize, n_priority: i32) -> i32;
    }
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), -1);
    }
}

#[cfg(not(windows))]
fn lower_current_thread_priority() {}

fn spawn_worker_pool(
    count: usize,
    queue: &Arc<(Mutex<PriorityWorkQueue>, Condvar)>,
    disk_cache: &Arc<DiskCache>,
    res_tx: &mpsc::Sender<WorkResult>,
    completed_waiting_upload: &Arc<std::sync::atomic::AtomicUsize>,
    repaint_ctx: Option<&Context>,
    is_background_pool: bool,
) -> Vec<JoinHandle<()>> {
    let mut workers = Vec::with_capacity(count);
    for _ in 0..count {
        let q = Arc::clone(queue);
        let dc = Arc::clone(disk_cache);
        let tx = res_tx.clone();
        let waiting_up = Arc::clone(completed_waiting_upload);
        let ctx_opt = repaint_ctx.cloned();
        workers.push(thread::spawn(move || {
            if is_background_pool {
                lower_current_thread_priority();
            }
            loop {
                let (job, counted_as_bg) = {
                    let (lock, cvar) = &*q;
                    let t_qlock = Instant::now();
                    let mut guard = match lock.lock() {
                        Ok(g) => g,
                        Err(_) => break,
                    };
                    dc.contention
                        .record_queue_lock_wait(!is_background_pool, t_qlock.elapsed());
                    loop {
                        if guard.shutdown {
                            return;
                        }
                        if let Some(j) = guard.pop_next_for_pool(is_background_pool) {
                            guard.in_flight += 1;
                            let is_bg = is_background_pool && j.priority != LoadPriority::Visible;
                            if is_bg {
                                guard.bg_in_flight += 1;
                            }
                            break (j, is_bg);
                        }
                        guard = match cvar.wait(guard) {
                            Ok(g) => g,
                            Err(_) => return,
                        };
                    }
                };

                if is_background_pool {
                    dc.contention.active_gen_workers.fetch_add(1, Ordering::Relaxed);
                } else {
                    dc.contention.active_fast_workers.fetch_add(1, Ordering::Relaxed);
                }
                let need_pixels = job.need_pixels;
                let request_epoch = job.request_epoch;
                let result = match dc.load_or_generate(
                    &job.photo,
                    job.key.tier,
                    job.key.rotation_steps,
                    need_pixels,
                ) {
                    Ok(art) => WorkResult {
                        key: job.key,
                        folder_key: job.photo.folder_key,
                        image: art.image,
                        original_dims: art.original_dims,
                        error: None,
                        need_pixels,
                        newly_cached_thumb: art.newly_cached_thumb,
                        embedded_keywords: art.embedded_keywords,
                        imported_people: art.imported_people,
                        file_caption: art.file_caption,
                        request_epoch,
                    },
                    Err(err) => {
                        // Persist only real read/decode failures. A previously recorded failure
                        // is a deliberate skip and must not inflate its retry count.
                        if !matches!(err, crate::disk_cache::DecodeError::PreviouslyUnreadable(_)) {
                            dc.record_unreadable_failure(&job.photo, err.message());
                        }
                        WorkResult {
                            key: job.key,
                            folder_key: job.photo.folder_key,
                            image: None,
                            original_dims: None,
                            error: Some(err.message().to_string()),
                            need_pixels,
                            newly_cached_thumb: false,
                            embedded_keywords: None,
                            imported_people: None,
                            file_caption: None,
                            request_epoch,
                        }
                    },
                };
                if is_background_pool {
                    dc.contention.active_gen_workers.fetch_sub(1, Ordering::Relaxed);
                } else {
                    dc.contention.active_fast_workers.fetch_sub(1, Ordering::Relaxed);
                }

                {
                    let (lock, cvar) = &*q;
                    if let Ok(mut guard) = lock.lock() {
                        guard.in_flight = guard.in_flight.saturating_sub(1);
                        if counted_as_bg {
                            guard.bg_in_flight = guard.bg_in_flight.saturating_sub(1);
                            if !guard.bg_paused && !guard.manual_pause.load(Ordering::Acquire) {
                                cvar.notify_one();
                            }
                        }
                    }
                }
                if result.image.is_some() {
                    waiting_up.fetch_add(1, Ordering::Relaxed);
                }
                let _ = tx.send(result);
                if need_pixels {
                    if let Some(ctx) = &ctx_opt {
                        ctx.request_repaint();
                    }
                }
            }
        }));
    }
    workers
}

impl ImageCache {
    #[allow(dead_code)]
    pub fn new(config: CacheConfig) -> Self {
        Self::new_with_ctx(config, None)
    }

    pub fn new_with_ctx(config: CacheConfig, repaint_ctx: Option<Context>) -> Self {
        let throttle = InteractionThrottleConfig::default();
        let gen_workers = throttle.idle_bg_workers.max(2);
        let fast_workers = 2;
        let mut cache = Self::with_worker_pools(config, fast_workers, gen_workers, repaint_ctx);
        cache.set_throttle_config(throttle);
        cache
    }

    /// Creates an `ImageCache` in <1 ms on the UI thread with deferred persistent disk-cache
    /// initialization (`library-index.json` + `thumbs/` scan run off the UI thread after the
    /// first usable UI frame paints when `start_async_cache_init()` is invoked).
    pub fn new_async_with_ctx(config: CacheConfig, repaint_ctx: Option<Context>) -> Self {
        let throttle = InteractionThrottleConfig::default();
        let gen_workers = throttle.idle_bg_workers.max(2);
        let fast_workers = 2;
        let mut cache = Self::with_worker_pools_deferred(
            config,
            fast_workers,
            gen_workers,
            repaint_ctx,
            true,
        );
        cache.set_throttle_config(throttle);
        cache
    }

    #[allow(dead_code)]
    pub fn with_workers(config: CacheConfig, worker_count: usize) -> Self {
        Self::with_worker_pools(config, 2, worker_count.max(1), None)
    }

    pub fn with_worker_pools(
        config: CacheConfig,
        fast_worker_count: usize,
        gen_worker_count: usize,
        repaint_ctx: Option<Context>,
    ) -> Self {
        Self::with_worker_pools_deferred(
            config,
            fast_worker_count,
            gen_worker_count,
            repaint_ctx,
            false,
        )
    }

    fn with_worker_pools_deferred(
        config: CacheConfig,
        fast_worker_count: usize,
        gen_worker_count: usize,
        repaint_ctx: Option<Context>,
        deferred_disk_init: bool,
    ) -> Self {
        let throttle_config = InteractionThrottleConfig {
            idle_bg_workers: gen_worker_count.max(1),
            ..InteractionThrottleConfig::default()
        };
        let disk_cache = Arc::new(if deferred_disk_init {
            DiskCache::new_deferred(config, ContentionMetrics::new())
        } else {
            DiskCache::new(config)
        });
        let manual_pause = Arc::new(AtomicBool::new(false));
        let fast_queue = Arc::new((Mutex::new(PriorityWorkQueue::new()), Condvar::new()));
        let mut bg_q = PriorityWorkQueue::new_with_manual_pause(Arc::clone(&manual_pause));
        bg_q.set_background_throttle(
            false,
            throttle_config.paused_bg_workers,
            throttle_config.idle_bg_workers,
        );
        let queue = Arc::new((Mutex::new(bg_q), Condvar::new()));
        let (res_tx, res_rx) = mpsc::channel::<WorkResult>();
        let completed_waiting_upload = Arc::new(std::sync::atomic::AtomicUsize::new(0));

        let fast_workers = spawn_worker_pool(
            fast_worker_count,
            &fast_queue,
            &disk_cache,
            &res_tx,
            &completed_waiting_upload,
            repaint_ctx.as_ref(),
            false,
        );
        let workers = spawn_worker_pool(
            gen_worker_count,
            &queue,
            &disk_cache,
            &res_tx,
            &completed_waiting_upload,
            repaint_ctx.as_ref(),
            true,
        );

        let (meta_tx, meta_req_rx) = mpsc::channel::<(String, std::path::PathBuf)>();
        let (meta_res_tx, meta_rx) = mpsc::channel::<MetaRead>();
        let meta_ctx = repaint_ctx.clone();
        let meta_disk_cache = disk_cache.clone();
        thread::spawn(move || {
            while let Ok((key, path)) = meta_req_rx.recv() {
                let meta = crate::embedded_keywords::extract_embedded_metadata(&path);
                let dims = meta_disk_cache.read_original_dims(&path, &meta);
                let details = crate::photo_details::read(&path);
                if meta_res_tx.send((key, meta.date_taken, meta.camera, dims, details)).is_err() {
                    break;
                }
                if let Some(ctx) = &meta_ctx {
                    ctx.request_repaint();
                }
            }
        });

        // Checks the files of a photo or folder that was opened, for camera details and a caption
        // that another program changed. Only the start of each file is read.
        let (details_check_tx, details_req_rx) = mpsc::channel::<Vec<PhotoItem>>();
        let (details_res_tx, details_check_rx) = mpsc::channel::<Vec<FileCheck>>();
        let details_ctx = repaint_ctx.clone();
        let details_disk_cache = disk_cache.clone();
        let file_store: Arc<Mutex<crate::file_meta::Store>> = Arc::default();
        let details_store = Arc::clone(&file_store);
        thread::spawn(move || {
            lower_current_thread_priority();
            check_files(details_req_rx, details_res_tx, details_disk_cache, details_store, details_ctx);
        });

        Self {
            disk_cache,
            fast_queue,
            fast_workers,
            queue,
            workers,
            res_rx,
            textures: HashMap::new(),
            stand_ins: StandIns::default(),
            user_rotation: HashMap::new(),
            failed: HashMap::new(),
            failed_thumb_photos: HashSet::new(),
            pending: HashMap::new(),
            on_screen: OnScreen::default(),
            lru_clock: 0,
            ready_total: 0,
            remaining_total: 0,
            remaining_selected: 0,
            session_thumbs_completed: 0,
            prep_session_was_idle: true,
            active_selected_folder: None,
            active_selected_folder_canon: None,
            indexed_photos: Vec::new(),
            hidden_indexed_photos: Vec::new(),
            recent_thumb_completions: VecDeque::new(),
            gen_burst_started: None,
            last_observed_backfill_completed: 0,
            discovered_dims: HashMap::new(),
            discovered_embedded_keywords: Vec::new(),
            discovered_imported_people: Vec::new(),
            date_taken_cache: HashMap::new(),
            camera_cache: HashMap::new(),
            details_cache: HashMap::new(),
            meta_tx: Some(meta_tx),
            meta_rx: Some(meta_rx),
            people_backfill_rx: None,
            details_check_tx: Some(details_check_tx),
            details_check_rx: Some(details_check_rx),
            file_store,
            discovered_file_captions: Vec::new(),
            people_backfill_pause: Arc::new(AtomicBool::new(false)),
            people_backfill_cancel: Arc::new(AtomicBool::new(false)),
            people_backfill_active: Arc::new(AtomicBool::new(false)),
            people_backfill_remaining: Arc::new(AtomicUsize::new(0)),
            people_backfill_session_completed: Arc::new(AtomicUsize::new(0)),
            metadata_scans_completed: Arc::new(AtomicUsize::new(0)),
            repaint_ctx,
            throttle_config,
            manual_pause,
            bg_paused: false,
            paused_with_remaining_work: false,
            paused_display_snapshot: None,
            in_flight_finished_while_paused: 0,
            skipped_photos_count: 0,
            last_interaction_at: None,
            resumed_notice_until: None,
            active_photo_key: None,
            active_selection_epoch: 0,
            active_selection_started_at: None,
            instrumentation: CacheInstrumentation::default(),
            last_frame_drain_ms: 0.0,
            last_frame_gpu_upload_ms: 0.0,
            last_frame_upload_pixels: 0,
            completed_waiting_upload,
        }
    }

    /// Spawns a single low-priority background thread to load `library-index.json` and scan
    /// `thumbs/`/`previews/` off the UI thread. Safe and idempotent; wakes the UI on completion.
    pub fn start_async_cache_init(&self) {
        if self.disk_cache.is_initialized() {
            return;
        }
        let dc = Arc::clone(&self.disk_cache);
        let ctx_opt = self.repaint_ctx.clone();
        thread::spawn(move || {
            lower_current_thread_priority();
            let _completed = dc.run_deferred_init();
            if let Some(ctx) = &ctx_opt {
                ctx.request_repaint();
            }
        });
    }

    pub fn is_cache_initialized(&self) -> bool {
        self.disk_cache.is_initialized()
    }

    pub fn cache_init_duration_ms(&self) -> Option<f64> {
        self.disk_cache.init_duration_ms()
    }

    pub fn disk_cache_handle(&self) -> Arc<DiskCache> {
        Arc::clone(&self.disk_cache)
    }

    pub fn has_any_displayed_thumbnail(&self) -> bool {
        self.textures
            .keys()
            .any(|k| k.tier == ImageTier::Thumbnail)
    }

    /// Applies an `IndexedPhotoFast` table computed off the UI thread and updates remaining totals
    /// in <1 ms on the UI thread without hashing 91,000 paths synchronously.
    pub fn apply_hydrated_photo_index(
        &mut self,
        indexed: Vec<IndexedPhotoFast>,
        selected_folder: Option<&str>,
    ) {
        self.indexed_photos = indexed;
        self.recalculate_remaining_for_folder(selected_folder);
    }

    /// Replaces the hidden-folder photo table (built off the UI thread) and refreshes totals.
    #[cfg(test)]
    pub fn set_hidden_photo_index(
        &mut self,
        indexed: Vec<IndexedPhotoFast>,
        selected_folder: Option<&str>,
    ) {
        self.hidden_indexed_photos = indexed;
        self.recalculate_remaining_for_folder(selected_folder);
    }

    /// Replaces both tables, and counts once.
    pub fn set_photo_indexes(
        &mut self,
        shown: Vec<IndexedPhotoFast>,
        hidden: Vec<IndexedPhotoFast>,
        selected_folder: Option<&str>,
    ) {
        self.hidden_indexed_photos = hidden;
        self.apply_hydrated_photo_index(shown, selected_folder);
    }

    /// Cancels all startup/background work and shuts down worker pools cleanly without hanging
    /// or writing an uninitialized index.
    pub fn shutdown_now(&mut self) {
        // Already shut down (on_exit runs this, then Drop runs it again): don't serialize and
        // write the whole library index a second time.
        if self.fast_queue.0.lock().map(|q| q.shutdown).unwrap_or(false) {
            return;
        }
        self.disk_cache.cancel_init();
        self.people_backfill_cancel.store(true, Ordering::Release);
        self.people_backfill_active.store(false, Ordering::Release);
        for q_pair in [&self.fast_queue, &self.queue] {
            let (lock, cvar) = &**q_pair;
            if let Ok(mut q) = lock.lock() {
                q.shutdown = true;
                q.clear_pending();
                cvar.notify_all();
            }
        }
        for handle in self.fast_workers.drain(..) {
            let _ = handle.join();
        }
        for handle in self.workers.drain(..) {
            let _ = handle.join();
        }
        if self.disk_cache.is_initialized() {
            self.disk_cache.flush_index();
        }
    }

    pub fn has_cached_thumb_texture(&self, photo_key: &str) -> bool {
        self.textures
            .keys()
            .any(|k| k.photo_key == photo_key && k.tier == ImageTier::Thumbnail)
    }

    pub fn contention(&self) -> &Arc<ContentionMetrics> {
        &self.disk_cache.contention
    }

    pub fn last_poll_timings(&self) -> (f64, f64, usize, u64, usize) {
        (
            self.last_frame_drain_ms,
            self.last_frame_gpu_upload_ms,
            self.instrumentation.last_frame_uploads,
            self.last_frame_upload_pixels,
            self.completed_waiting_upload.load(Ordering::Relaxed),
        )
    }

    pub fn diagnostics_snapshot(&self) -> CacheDiagnosticsSnapshot {
        let fast_q = self.fast_queue.0.lock().map(|q| q.jobs.len()).unwrap_or(0);
        let (bg_q, bg_in_flight_total, bg_only_in_flight) = self
            .queue
            .0
            .lock()
            .map(|q| (q.jobs.len(), q.in_flight, q.bg_in_flight))
            .unwrap_or((0, 0, 0));
        let fast_in_flight = self.fast_queue.0.lock().map(|q| q.in_flight).unwrap_or(0);
        let state_str = match self.caching_activity_state() {
            CachingActivityState::Idle => "Idle",
            CachingActivityState::Active => "Active",
            CachingActivityState::PausedManually => "Paused (Manual)",
            CachingActivityState::PausedForInteraction => {
                if self.throttle_config.paused_bg_workers == 0 {
                    "Paused"
                } else {
                    "Throttled"
                }
            }
            CachingActivityState::ResumedNotice => "Resumed",
        };
        let prog = self.progress();
        CacheDiagnosticsSnapshot {
            caching_state: state_str,
            fast_queue_len: fast_q,
            bg_queue_len: bg_q,
            in_flight: fast_in_flight + bg_in_flight_total,
            bg_in_flight: bg_only_in_flight,
            in_flight_finished_while_paused: self.in_flight_finished_while_paused,
            completed: prog.completed,
            skipped: prog.skipped,
            failed: prog.failed,
            metadata_scans: prog.metadata_scans,
            disk_hits: self.disk_cache.disk_hits.load(Ordering::Relaxed) as u64,
            source_decodes: self.disk_cache.source_decodes.load(Ordering::Relaxed) as u64,
            waiting_gpu_upload: self.completed_waiting_upload.load(Ordering::Relaxed),
            last_frame_uploads: self.instrumentation.last_frame_uploads,
            last_frame_upload_pixels: self.last_frame_upload_pixels,
        }
    }

    /// Returns the current tunable interaction-throttling configuration.
    #[allow(dead_code)]
    pub fn throttle_config(&self) -> InteractionThrottleConfig {
        self.throttle_config
    }

    /// Updates the tunable idle delay, worker concurrency cap, and per-frame upload budgets.
    pub fn set_throttle_config(&mut self, cfg: InteractionThrottleConfig) {
        self.throttle_config = cfg;
        let effective_paused = self.is_background_paused();
        let paused_limit = if self.is_manually_paused() {
            0
        } else {
            cfg.paused_bg_workers
        };
        if let Ok(mut q) = self.queue.0.lock() {
            q.set_background_throttle(effective_paused, paused_limit, cfg.idle_bg_workers);
        }
    }

    /// Returns true while background thumbnail warming is paused (either manually by the user
    /// or temporarily for active user interaction).
    pub fn is_background_paused(&self) -> bool {
        self.is_manually_paused() || self.bg_paused
    }

    /// Returns true if the user explicitly paused background caching via `Pause Caching`.
    pub fn is_manually_paused(&self) -> bool {
        self.manual_pause.load(Ordering::Acquire)
    }

    fn capture_paused_snapshot(&self) -> PausedDisplaySnapshot {
        PausedDisplaySnapshot {
            remaining_total: self.remaining_total,
            remaining_selected: self.remaining_selected,
            ready_total: self.ready_total,
            session_thumbs_completed: self.session_thumbs_completed,
            metadata_backfill_remaining: self.people_backfill_remaining.load(Ordering::Relaxed),
            metadata_backfill_completed: self
                .people_backfill_session_completed
                .load(Ordering::Relaxed),
        }
    }

    /// Explicitly pauses or resumes background caching, warming, metadata backfill, and index flushes.
    /// Manual pause uses the single authoritative `manual_pause` state shared by the banner,
    /// scheduler, workers, and counters, and remains sticky until `set_manual_pause(false)`.
    pub fn set_manual_pause(&mut self, paused: bool) {
        if paused {
            if self.is_manually_paused() {
                return;
            }
            let was_effectively_paused = self.is_background_paused();
            self.manual_pause.store(true, Ordering::Release);
            self.resumed_notice_until = None;
            if !was_effectively_paused {
                self.paused_display_snapshot = Some(self.capture_paused_snapshot());
                self.in_flight_finished_while_paused = 0;
                self.instrumentation.pause_count += 1;
            }
            self.people_backfill_pause.store(true, Ordering::Relaxed);
            self.disk_cache.set_index_flushes_paused(true);
            if let Ok(mut q) = self.queue.0.lock() {
                q.set_background_throttle(true, 0, self.throttle_config.idle_bg_workers);
            }
        } else {
            if !self.is_manually_paused() && !self.bg_paused {
                return;
            }
            self.manual_pause.store(false, Ordering::Release);
            self.bg_paused = false;
            self.paused_display_snapshot = None;
            self.in_flight_finished_while_paused = 0;
            // Reset rate window on resume so post-resume img/s and ETA reflect current throughput cleanly.
            self.recent_thumb_completions.clear();
            self.gen_burst_started = None;
            self.people_backfill_pause.store(false, Ordering::Relaxed);
            self.disk_cache.set_index_flushes_paused(false);
            self.instrumentation.resume_count += 1;
            let has_work = self.remaining_total > 0
                || self.has_queued_bg_work()
                || self.people_backfill_active.load(Ordering::Relaxed);
            if has_work {
                self.resumed_notice_until =
                    Some(Instant::now() + self.throttle_config.resumed_notice_duration);
            }
            self.paused_with_remaining_work = false;
            if let Ok(mut q) = self.queue.0.lock() {
                q.set_background_throttle(
                    false,
                    self.throttle_config.paused_bg_workers,
                    self.throttle_config.idle_bg_workers,
                );
            }
            self.queue.1.notify_all();
        }
    }

    /// Returns how long until background caching will resume if currently paused for interaction.
    /// Returns `None` when manually paused (manual pause waits for explicit user resume).
    pub fn time_until_resume(&self, now: Instant) -> Option<Duration> {
        if self.is_manually_paused() || !self.bg_paused {
            return None;
        }
        let last = self.last_interaction_at?;
        let elapsed = now.saturating_duration_since(last);
        if elapsed >= self.throttle_config.idle_resume_delay {
            Some(Duration::ZERO)
        } else {
            Some(self.throttle_config.idle_resume_delay - elapsed)
        }
    }

    /// Immediately pauses/throttles background thumbnail warming in response to user interaction
    /// (clicks, scrolling, folder changes, viewer open/nav, drag/resize/minimize/maximize, keys).
    /// Preserves all already-cached disk files and never cancels the active user request or
    /// clears an active sticky manual pause.
    pub fn notify_user_interaction(&mut self, now: Instant) {
        self.last_interaction_at = Some(now);
        self.resumed_notice_until = None;
        let has_bg_work = self.remaining_total > 0
            || self.has_queued_bg_work()
            || self.people_backfill_active.load(Ordering::Relaxed);
        if has_bg_work {
            self.paused_with_remaining_work = true;
        }
        if !self.bg_paused {
            let was_effectively_paused = self.is_background_paused();
            self.bg_paused = true;
            if !was_effectively_paused {
                self.paused_display_snapshot = Some(self.capture_paused_snapshot());
                self.in_flight_finished_while_paused = 0;
                self.instrumentation.pause_count += 1;
            }
            self.people_backfill_pause.store(true, Ordering::Relaxed);
            self.disk_cache.set_index_flushes_paused(true);
            let paused_limit = if self.is_manually_paused() {
                0
            } else {
                self.throttle_config.paused_bg_workers
            };
            if let Ok(mut q) = self.queue.0.lock() {
                q.set_background_throttle(
                    true,
                    paused_limit,
                    self.throttle_config.idle_bg_workers,
                );
            }
        }
    }

    /// Advances the debounced idle timer and resumes background thumbnail warming once the user
    /// has been idle for `throttle_config.idle_resume_delay` (unless manually paused).
    /// Returns true if a state transition occurred (e.g. paused -> resumed).
    pub fn update_interaction_state(&mut self, now: Instant) -> bool {
        if self.is_manually_paused() {
            // Sticky manual pause is NEVER cleared by idle or debounce timers.
            return false;
        }
        let mut transitioned = false;
        if self.bg_paused {
            let should_resume = self
                .last_interaction_at
                .map(|last| now.saturating_duration_since(last) >= self.throttle_config.idle_resume_delay)
                .unwrap_or(true);
            if should_resume {
                self.bg_paused = false;
                self.paused_display_snapshot = None;
                self.in_flight_finished_while_paused = 0;
                self.recent_thumb_completions.clear();
                self.gen_burst_started = None;
                self.people_backfill_pause.store(false, Ordering::Relaxed);
                self.disk_cache.set_index_flushes_paused(false);
                self.instrumentation.resume_count += 1;
                if self.paused_with_remaining_work
                    && (self.remaining_total > 0
                        || self.has_queued_bg_work()
                        || self.people_backfill_active.load(Ordering::Relaxed))
                {
                    self.resumed_notice_until =
                        Some(now + self.throttle_config.resumed_notice_duration);
                }
                self.paused_with_remaining_work = false;
                if let Ok(mut q) = self.queue.0.lock() {
                    q.set_background_throttle(
                        false,
                        self.throttle_config.paused_bg_workers,
                        self.throttle_config.idle_bg_workers,
                    );
                }
                self.queue.1.notify_all();
                transitioned = true;
            }
        } else if let Some(until) = self.resumed_notice_until {
            if now >= until {
                self.resumed_notice_until = None;
                transitioned = true;
            }
        }
        transitioned
    }

    /// Updates the user's active focused/selected photo.
    /// Supersedes and cancels any stale queued interactive Preview/Original requests for earlier
    /// photos so the newest selection always receives exclusive fast-lane priority.
    pub fn set_active_photo_focus(&mut self, photo_key: Option<&str>) {
        let changed = self.active_photo_key.as_deref() != photo_key;
        if !changed {
            return;
        }
        self.active_photo_key = photo_key.map(|s| s.to_string());
        self.active_selection_epoch = self.active_selection_epoch.wrapping_add(1);
        self.active_selection_started_at = photo_key.map(|_| Instant::now());

        let mut cancelled_total = 0usize;
        for q_pair in [&self.fast_queue, &self.queue] {
            let cancelled = if let Ok(mut q) = q_pair.0.lock() {
                q.cancel_stale_interactive(photo_key)
            } else {
                Vec::new()
            };
            cancelled_total += cancelled.len();
            for k in cancelled {
                self.pending.remove(&k);
            }
        }
        self.instrumentation.stale_interactive_cancelled += cancelled_total;
    }

    fn has_queued_bg_work(&self) -> bool {
        self.queue
            .0
            .lock()
            .map(|q| {
                !q.selected_folder.is_empty()
                    || !q.nearby.is_empty()
                    || !q.background.is_empty()
                    || q.bg_in_flight > 0
            })
            .unwrap_or(false)
    }

    pub fn caching_activity_state(&self) -> CachingActivityState {
        let has_work = self.remaining_total > 0
            || self.has_queued_bg_work()
            || self.people_backfill_active.load(Ordering::Relaxed);
        if self.is_manually_paused() && has_work {
            CachingActivityState::PausedManually
        } else if self.bg_paused && has_work {
            CachingActivityState::PausedForInteraction
        } else if self.resumed_notice_until.is_some() && has_work {
            CachingActivityState::ResumedNotice
        } else if has_work {
            CachingActivityState::Active
        } else {
            CachingActivityState::Idle
        }
    }

    /// Returns current instrumentation counters (latency, queue depths, active workers, uploads).
    #[allow(dead_code)]
    pub fn instrumentation(&self) -> CacheInstrumentation {
        let mut snap = self.instrumentation;
        if let Ok(fq) = self.fast_queue.0.lock() {
            snap.interactive_queue_depth =
                fq.visible.len() + fq.selected_folder.len() + fq.nearby.len() + fq.background.len();
            snap.active_interactive_workers = fq.in_flight;
        }
        if let Ok(gq) = self.queue.0.lock() {
            snap.bg_queue_depth =
                gq.visible.len() + gq.selected_folder.len() + gq.nearby.len() + gq.background.len();
            snap.active_bg_workers = gq.in_flight;
        }
        snap
    }

    /// Returns the photo's EXIF/XMP Date Taken string, reading only the lightweight file header
    /// on demand on first inspection (never decoding image pixels) and caching the result.
    /// The first call for a photo also reads its size (into `discovered_dims`) and camera.
    ///
    /// Returns cached EXIF/XMP Date Taken for `photo` without EVER performing blocking file I/O
    /// on the UI thread. On a cache miss, queues a lightweight asynchronous header-only read on a
    /// background thread and returns `None` immediately so thumbnail selection stays instant.
    pub fn date_taken_for_photo(&mut self, photo: &PhotoItem) -> Option<&str> {
        if !self.date_taken_cache.contains_key(&photo.key) {
            self.date_taken_cache.insert(photo.key.clone(), None);
            let crate::model::PhotoSource::Disk(path) = &photo.source;
            if let Some(tx) = &self.meta_tx {
                let _ = tx.send((photo.key.clone(), path.clone()));
            }
        }
        self.date_taken_cache
            .get(&photo.key)
            .and_then(|opt| opt.as_deref())
    }

    /// Cached camera make/model for `photo` (filled by the same background header read as Date
    /// Taken; `None` until that read finishes or when the file has no camera EXIF).
    pub fn camera_for_photo(&self, photo: &PhotoItem) -> Option<&str> {
        self.camera_cache.get(&photo.key).and_then(|c| c.as_deref())
    }

    /// Lens, exposure, focal length, flash and GPS position for `photo`, filled by the same
    /// background read as the camera; `None` until that read finishes.
    pub fn details_for_photo(&self, photo: &PhotoItem) -> Option<&crate::photo_details::PhotoDetails> {
        self.details_cache.get(&photo.key)
    }

    /// `(left, total)` while the one-time date scan is reading photos, else `None`.
    pub fn date_scan(&self) -> Option<(usize, usize)> {
        self.disk_cache.date_scan()
    }

    /// The date read from inside each photo (from the cache index), indexed like `photos`.
    pub fn taken_dates(&self, photos: &[PhotoItem]) -> Vec<Option<String>> {
        self.disk_cache.taken_dates(photos)
    }

    /// Zero-I/O read-only reference to the cached EXIF/XMP Date Taken map for optional date search.
    pub fn date_taken_map(&self) -> &HashMap<String, Option<String>> {
        &self.date_taken_cache
    }

    /// Returns read-only embedded keywords already stored in `library-index.json` for `photos`.
    #[allow(dead_code)]
    pub fn indexed_embedded_keywords(&self, photos: &[PhotoItem]) -> Vec<(String, Vec<String>)> {
        self.disk_cache.indexed_embedded_keywords(photos)
    }

    pub fn take_discovered_embedded_keywords(&mut self) -> Vec<(String, Vec<String>)> {
        std::mem::take(&mut self.discovered_embedded_keywords)
    }

    /// Returns read-only imported people metadata already stored in `library-index.json` for `photos`.
    #[allow(dead_code)]
    pub fn indexed_imported_people(
        &self,
        photos: &[PhotoItem],
    ) -> Vec<(String, Vec<String>, Vec<String>)> {
        self.disk_cache.indexed_imported_people(photos)
    }

    /// Has the files of `photos` read again for camera details and a caption changed by another
    /// program. Call when a folder or photo is opened; the work happens on a background thread.
    pub fn check_photo_files(&self, mut photos: Vec<PhotoItem>) {
        // What a file says belongs to the photo, not to its virtual versions.
        photos.retain(|p| !p.is_version());
        if photos.is_empty() {
            return;
        }
        if let Some(tx) = &self.details_check_tx {
            let _ = tx.send(photos);
        }
    }

    /// Captions read from files while making thumbnails and in the one-time pass, since the
    /// last call, as `(photo key, caption)`, for the app to store.
    pub fn take_discovered_file_captions(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.discovered_file_captions)
    }

    /// What `check_photo_files` has found since the last call.
    pub fn take_file_checks(&mut self) -> Vec<FileCheck> {
        let mut found = Vec::new();
        if let Some(rx) = &self.details_check_rx {
            while let Ok(batch) = rx.try_recv() {
                found.extend(batch);
            }
        }
        found
    }

    pub fn file_store(&self) -> Arc<Mutex<crate::file_meta::Store>> {
        Arc::clone(&self.file_store)
    }

    /// Keep the fast thumbnail rows aligned with the library's append and swap_remove.
    pub fn watch_insert(&mut self, photo: &PhotoItem, hidden: bool) {
        let rows = self.disk_cache.build_fast_photo_index(std::slice::from_ref(photo));
        let index = if hidden { &mut self.hidden_indexed_photos } else { &mut self.indexed_photos };
        index.extend(rows);
    }

    pub fn watch_remove(&mut self, i: usize, key: &str, hidden: bool) {
        let index = if hidden { &mut self.hidden_indexed_photos } else { &mut self.indexed_photos };
        if index.get(i).is_some_and(|entry| entry.photo_key == key) {
            index.swap_remove(i);
        }
        self.forget_file(key);
    }

    /// Drops what is held in memory about a photo whose file has changed, so that it is read
    /// again. `new` has the file's new size and date.
    /// A photo's picture is out of date, and will change more: what is on screen stays, and nothing
    /// new is drawn until `release`. Its files in the cache go now, in case PicCraft stops.
    pub fn hold(&mut self, photo: &PhotoItem) {
        let thumbnail = self.textures.iter().find(|(k, _)| k.photo_key == photo.key && k.tier == ImageTier::Thumbnail).map(|(_, t)| t.handle.clone());
        if let Some(thumbnail) = thumbnail { self.stand_ins.pictures.entry(photo.key.clone()).or_insert(thumbnail); }
        self.stand_ins.held = Some(photo.key.clone());
        self.invalidate_photos(&[photo]);
    }

    /// Shows this picture as the held photo's thumbnail.
    pub fn stand_in(&mut self, picture: TextureHandle) {
        if let Some(key) = &self.stand_ins.held { self.stand_ins.pictures.insert(key.clone(), picture); }
    }

    /// New pictures of the held photo may be drawn. Until then the last one stays, if the photo is
    /// still `listed`.
    pub fn release(&mut self, listed: bool) {
        if let Some(key) = self.stand_ins.held.take().filter(|_| !listed) { self.stand_ins.pictures.remove(&key); }
    }

    pub fn file_changed(&mut self, new: &PhotoItem) {
        let key = new.key.as_str();
        self.forget_file(key);
        if let Some(entry) = self.indexed_photos.iter_mut().chain(&mut self.hidden_indexed_photos).find(|e| e.photo_key == key) {
            let fresh = self.disk_cache.build_fast_photo_index(std::slice::from_ref(new));
            if let Some(fresh) = fresh.into_iter().next() {
                *entry = fresh;
            }
        }
    }

    fn forget_file(&mut self, key: &str) {
        self.textures.retain(|k, _| k.photo_key != key);
        self.failed.retain(|k, _| k.photo_key != key);
        self.failed_thumb_photos.remove(key);
        self.pending.retain(|k, _| k.photo_key != key);
        self.discovered_dims.remove(key);
        self.date_taken_cache.remove(key);
        self.camera_cache.remove(key);
        self.details_cache.remove(key);
    }

    pub fn take_discovered_imported_people(
        &mut self,
    ) -> Vec<(String, Vec<String>, Vec<String>)> {
        std::mem::take(&mut self.discovered_imported_people)
    }

    /// Starts a single low-priority, interaction-pause-aware background pass to scan header-only
    /// XMP people metadata and `.picasa.ini` `[Contacts2]` records for migrated v3 -> v4 cache
    /// entries (`people_scanned == false`) without decoding pixels, regenerating thumbnails, or
    /// performing candidate-list hashing on the UI thread.
    pub fn start_people_backfill(&mut self, photos: &[PhotoItem]) {
        let _step = crate::freeze_log::step("starting to read dates and people");
        self.people_backfill_cancel.store(true, Ordering::Relaxed);
        self.people_backfill_rx = None;
        self.people_backfill_active.store(false, Ordering::Relaxed);
        self.people_backfill_remaining.store(0, Ordering::Relaxed);
        self.people_backfill_session_completed.store(0, Ordering::Relaxed);
        self.last_observed_backfill_completed = 0;
        if photos.is_empty() || self.disk_cache.cache_dir().is_none() {
            return;
        }

        let photos_owned = photos.to_vec();
        let cancel = Arc::new(AtomicBool::new(false));
        self.people_backfill_cancel = Arc::clone(&cancel);
        let pause = Arc::clone(&self.people_backfill_pause);
        let active_flag = Arc::clone(&self.people_backfill_active);
        let remaining_counter = Arc::clone(&self.people_backfill_remaining);
        let session_done_counter = Arc::clone(&self.people_backfill_session_completed);
        let meta_scans = Arc::clone(&self.metadata_scans_completed);
        let dc = Arc::clone(&self.disk_cache);
        let ctx_opt = self.repaint_ctx.clone();
        let (tx, rx) = mpsc::channel::<Vec<BackfillFound>>();
        self.people_backfill_rx = Some(rx);
        let store = Arc::clone(&self.file_store);
        let checks = self.details_check_tx.clone();

        thread::spawn(move || {
            lower_current_thread_priority();
            let counted = dc.count_taken_unscanned(&photos_owned);
            dc.begin_date_scan(counted);
            let todo = dc.photos_needing_people_backfill(&photos_owned);
            let started = Instant::now();
            if counted > 0 || !todo.is_empty() {
                crate::freeze_log::note(&format!(
                    "Details scan: {} photos listed, {} to read for dates and details, {} to read in all",
                    photos_owned.len(),
                    counted,
                    todo.len()
                ));
            }
            let log_result = |how: &str| {
                if counted > 0 {
                    crate::freeze_log::note(&format!(
                        "Details scan {how} after {:.0} s; {} of the listed photos still unread. Results: {}",
                        started.elapsed().as_secs_f64(),
                        dc.count_taken_unscanned(&photos_owned),
                        crate::disk_cache::take_details_scan_results()
                    ));
                }
            };
            if todo.is_empty() || cancel.load(Ordering::Relaxed) {
                dc.end_date_scan();
                active_flag.store(false, Ordering::Relaxed);
                remaining_counter.store(0, Ordering::Relaxed);
                reread_incomplete(&photos_owned, &dc, &store, checks, tx, &cancel, &pause, ctx_opt);
                return;
            }
            active_flag.store(true, Ordering::Relaxed);
            remaining_counter.store(todo.len(), Ordering::Relaxed);
            if let Some(ctx) = &ctx_opt {
                ctx.request_repaint();
            }

            let mut batch: Vec<BackfillFound> = Vec::with_capacity(32);
            for photo in todo {
                if cancel.load(Ordering::Relaxed) {
                    active_flag.store(false, Ordering::Relaxed);
                    remaining_counter.store(0, Ordering::Relaxed);
                    dc.end_date_scan();
                    log_result("stopped");
                    return;
                }
                while pause.load(Ordering::Relaxed) {
                    if cancel.load(Ordering::Relaxed) {
                        active_flag.store(false, Ordering::Relaxed);
                        remaining_counter.store(0, Ordering::Relaxed);
                        dc.end_date_scan();
                        return;
                    }
                    thread::sleep(Duration::from_millis(80));
                }
                let res = dc.backfill_people_for_photo(&photo);
                meta_scans.fetch_add(1, Ordering::Relaxed);
                session_done_counter.fetch_add(1, Ordering::Relaxed);
                let _ = remaining_counter.try_update(Ordering::Relaxed, Ordering::Relaxed, |v| {
                    Some(v.saturating_sub(1))
                });
                if res.people.is_some() || res.file_caption.is_some() {
                    batch.push((photo.key, res));
                    if batch.len() >= 32 {
                        let send_batch = std::mem::take(&mut batch);
                        if tx.send(send_batch).is_err() {
                            active_flag.store(false, Ordering::Relaxed);
                            remaining_counter.store(0, Ordering::Relaxed);
                            return;
                        }
                        if let Some(ctx) = &ctx_opt {
                            ctx.request_repaint();
                        }
                    }
                }
            }
            if !batch.is_empty() {
                let _ = tx.send(batch);
            }
            // Ends the visible part of the pass.
            active_flag.store(false, Ordering::Relaxed);
            remaining_counter.store(0, Ordering::Relaxed);
            dc.end_date_scan();
            dc.flush_index_if_dirty();
            log_result("finished");
            if let Some(ctx) = &ctx_opt {
                ctx.request_repaint();
            }
            reread_incomplete(&photos_owned, &dc, &store, checks, tx, &cancel, &pause, ctx_opt);
        });
    }

    /// Rebuilds the precomputed photo index once (call when `photos` changes or cache is cleared)
    /// and updates `(ready_total, remaining_selected, remaining_total)` cleanly.
    pub fn recalculate_remaining(&mut self, photos: &[PhotoItem], selected_folder: Option<&str>) {
        self.indexed_photos = self.disk_cache.build_fast_photo_index(photos);
        self.recalculate_remaining_for_folder(selected_folder);
    }

    /// Ultra-fast folder-switch recalculation over `self.indexed_photos` (zero path parsing,
    /// zero hashing, zero heap allocations per photo — <1 ms even for 50,000+ photos).
    pub fn recalculate_remaining_for_folder(&mut self, selected_folder: Option<&str>) {
        let _step = crate::freeze_log::step("counting thumbnails left to make");
        self.active_selected_folder = selected_folder.map(|s| s.to_string());
        self.active_selected_folder_canon = selected_folder.map(canonical_folder_key);
        // Files that failed in an earlier session are finished with, not waiting. A file that has
        // changed since drops out of the list and is tried again.
        self.failed_thumb_photos = self
            .disk_cache
            .known_failed_thumbs(self.indexed_photos.iter().chain(&self.hidden_indexed_photos));
        let still_failed = &self.failed_thumb_photos;
        self.failed
            .retain(|k, _| k.tier != ImageTier::Thumbnail || still_failed.contains(&k.photo_key));
        let (mut ready_tot, rem_sel, mut rem_tot) = self.disk_cache.count_thumb_cache_totals_fast(
            &self.indexed_photos,
            selected_folder,
            &self.failed_thumb_photos,
        );
        if !self.hidden_indexed_photos.is_empty() {
            let (hidden_ready, _, hidden_rem) = self.disk_cache.count_thumb_cache_totals_fast(
                &self.hidden_indexed_photos,
                None,
                &self.failed_thumb_photos,
            );
            ready_tot += hidden_ready;
            rem_tot += hidden_rem;
        }
        let prev_remaining = self.remaining_total;
        self.ready_total = ready_tot;
        self.remaining_selected = rem_sel;
        self.remaining_total = rem_tot;
        if rem_tot > 0 && (self.prep_session_was_idle || prev_remaining == 0) {
            // Starting a fresh preparation batch after idle: reset session counter so the
            // determinate progress bar begins accurately at 0% instead of carrying over old totals.
            self.session_thumbs_completed = 0;
            self.prep_session_was_idle = false;
        } else if rem_tot == 0 && !self.people_backfill_active.load(Ordering::Relaxed) {
            self.prep_session_was_idle = true;
        }
        if self.is_background_paused() {
            // Re-anchor paused snapshot to the newly selected folder's counts while preserving
            // the frozen remaining/session totals if only the selected folder changed.
            if let Some(mut snap) = self.paused_display_snapshot {
                snap.remaining_selected = self.remaining_selected;
                snap.remaining_total = self.remaining_total;
                snap.ready_total = self.ready_total;
                self.paused_display_snapshot = Some(snap);
            } else {
                self.paused_display_snapshot = Some(self.capture_paused_snapshot());
            }
        }
        if self.remaining_total == 0 && !self.people_backfill_active.load(Ordering::Relaxed) {
            self.recent_thumb_completions.clear();
            self.gen_burst_started = None;
        }
    }

    pub fn preview_max_edge(&self) -> u32 {
        self.disk_cache.preview_max_edge()
    }

    pub fn set_preview_max_edge(&mut self, edge: u32) {
        self.disk_cache.set_preview_max_edge(edge);
        // Evict cached preview GPU textures so subsequent viewer requests use the new edge limit.
        self.textures.retain(|k, _| k.tier != ImageTier::Preview);
        self.failed.retain(|k, _| k.tier != ImageTier::Preview);
        self.pending.retain(|k, _| k.tier != ImageTier::Preview);
    }

    /// Invalidation can create misses behind all three completed warming passes.
    /// Reuse the hydrated hash tables, without rescanning folders or rebuilding paths.
    pub fn refresh_cached_thumbnails(
        &mut self,
        targets: &[&PhotoItem],
        selected_folder: Option<&str>,
        selected_cursor: &mut usize,
        library_cursor: &mut usize,
        hidden_cursor: &mut usize,
    ) {
        if targets.is_empty() {
            return;
        }
        self.invalidate_photos(targets);
        *selected_cursor = 0;
        *library_cursor = 0;
        *hidden_cursor = 0;
        self.recalculate_remaining_for_folder(selected_folder);
    }

    pub fn set_camera_previews(&mut self, prefs: crate::raw_settings::CameraPreviews) {
        self.disk_cache.set_camera_previews(prefs);
    }

    /// Drains finished worker results and uploads visible/nearby images to GPU textures using
    /// an adaptive per-frame upload budget (sharply reduced during active user interaction so
    /// clicks, drags, scrolls, and window controls stay responsive).
    /// Returns true if any state changed (so the UI should repaint).
    pub fn poll(&mut self, ctx: &Context) -> bool {
        let poll_start = Instant::now();
        let mut gpu_upload_dur = Duration::ZERO;
        let mut upload_pixels_this_frame = 0u64;
        let mut updated = false;
        self.drop_scrolled_past_requests();
        if let Some(rx) = &self.meta_rx {
            while let Ok((photo_key, date_taken, camera, dims, details)) = rx.try_recv() {
                if let Some(dims) = dims {
                    self.discovered_dims.insert(photo_key.clone(), dims);
                }
                self.camera_cache.insert(photo_key.clone(), camera);
                self.details_cache.insert(photo_key.clone(), details);
                self.date_taken_cache.insert(photo_key, date_taken);
                updated = true;
            }
        }
        if let Some(rx) = &self.people_backfill_rx {
            let mut drained_batches = 0usize;
            while drained_batches < 4 {
                match rx.try_recv() {
                    Ok(batch) => {
                        for (key, found) in batch {
                            if let Some(keywords) = found.keywords {
                                self.discovered_embedded_keywords.push((key.clone(), keywords));
                            }
                            if let Some((people, sources)) = found.people {
                                self.discovered_imported_people.push((key.clone(), people, sources));
                            }
                            if let Some(caption) = found.file_caption {
                                self.discovered_file_captions.push((key, caption));
                            }
                            updated = true;
                        }
                        drained_batches += 1;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.people_backfill_rx = None;
                        break;
                    }
                }
            }
        }
        let (max_uploads, max_pixels) = if self.is_background_paused() {
            (
                self.throttle_config.interactive_uploads_per_frame.max(1),
                INTERACTIVE_UPLOAD_PIXELS_PER_FRAME,
            )
        } else {
            (
                self.throttle_config.normal_uploads_per_frame.max(1),
                NORMAL_UPLOAD_PIXELS_PER_FRAME,
            )
        };
        let mut uploads_this_frame = 0usize;
        let mut processed_this_frame = 0usize;
        const MAX_RESULTS_PER_FRAME: usize = 256;

        while uploads_this_frame < max_uploads
            && upload_pixels_this_frame < max_pixels
            && processed_this_frame < MAX_RESULTS_PER_FRAME
        {
            let Ok(res) = self.res_rx.try_recv() else {
                break;
            };
            if res.image.is_some() {
                let _ = self.completed_waiting_upload.try_update(
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                    |v| Some(v.saturating_sub(1)),
                );
            }
            processed_this_frame += 1;
            self.instrumentation.total_completed_jobs += 1;
            updated = true;

            self.pending.remove(&res.key);
            if res.key.tier == ImageTier::Thumbnail && self.stand_ins.held.as_ref() != Some(&res.key.photo_key) {
                self.stand_ins.pictures.remove(&res.key.photo_key);
            }
            if let Some(dims) = res.original_dims {
                self.discovered_dims.insert(res.key.photo_key.clone(), dims);
            }
            if let Some(kw) = res.embedded_keywords {
                if !kw.is_empty() {
                    self.discovered_embedded_keywords
                        .push((res.key.photo_key.clone(), kw));
                }
            }
            if let Some((people, sources)) = res.imported_people {
                if !people.is_empty() {
                    self.discovered_imported_people
                        .push((res.key.photo_key.clone(), people, sources));
                }
            }
            if let Some(caption) = res.file_caption {
                self.discovered_file_captions.push((res.key.photo_key.clone(), caption));
            }

            if let Some(err) = res.error {
                let first_thumb_fail = res.key.tier == ImageTier::Thumbnail
                    && self.failed_thumb_photos.insert(res.key.photo_key.clone());
                if first_thumb_fail {
                    self.session_thumbs_completed += 1;
                    self.remaining_total = self.remaining_total.saturating_sub(1);
                    if let Some(sel_canon) = self.active_selected_folder_canon.as_deref() {
                        let res_canon = canonical_folder_key(&res.folder_key);
                        if canonical_key_is_within(&res_canon, sel_canon) {
                            self.remaining_selected = self.remaining_selected.saturating_sub(1);
                        }
                    }
                }
                self.failed.insert(res.key, err);
            } else {
                if res.newly_cached_thumb {
                    let now = Instant::now();
                    if self.gen_burst_started.is_none() {
                        self.gen_burst_started = Some(now);
                    }
                    self.recent_thumb_completions.push_back(now);
                    self.ready_total += 1;
                    self.session_thumbs_completed += 1;
                    self.remaining_total = self.remaining_total.saturating_sub(1);
                    if let Some(sel_canon) = self.active_selected_folder_canon.as_deref() {
                        let res_canon = canonical_folder_key(&res.folder_key);
                        if canonical_key_is_within(&res_canon, sel_canon) {
                            self.remaining_selected = self.remaining_selected.saturating_sub(1);
                        }
                    }
                    if self.is_background_paused() {
                        // Already-running in-flight job finished during pause: keep valid disk work
                        // internally, track it explicitly, and keep paused display counters frozen
                        // until resume updates all totals atomically.
                        self.in_flight_finished_while_paused += 1;
                    }
                }
                // Drop stale GPU uploads from superseded interactive preview/original selections
                // (their persisted disk cache files remain completely valid on disk).
                let is_stale_interactive = res
                    .request_epoch
                    .map(|ep| ep < self.active_selection_epoch)
                    .unwrap_or(false)
                    && res.key.tier != ImageTier::Thumbnail;
                if is_stale_interactive {
                    self.instrumentation.stale_interactive_dropped += 1;
                } else if res.need_pixels {
                    if let Some(color_img) = res.image {
                        uploads_this_frame += 1;
                        self.instrumentation.total_uploads += 1;
                        self.lru_clock += 1;
                        let is_active_photo = self
                            .active_photo_key
                            .as_deref()
                            .map(|ak| ak == res.key.photo_key)
                            .unwrap_or(false);
                        if is_active_photo {
                            if let Some(started) = self.active_selection_started_at {
                                let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
                                match res.key.tier {
                                    ImageTier::Thumbnail => {
                                        self.instrumentation.last_selection_to_thumb_ms =
                                            Some(elapsed_ms);
                                    }
                                    ImageTier::Preview | ImageTier::Original => {
                                        self.instrumentation.last_selection_to_preview_ms =
                                            Some(elapsed_ms);
                                    }
                                }
                            }
                        }
                        let tex_name = format!(
                            "piccraft:{}:{}:{}:{}",
                            res.key.photo_key,
                            res.key.tier.as_tag(),
                            res.key.max_edge,
                            res.key.rotation_steps
                        );
                        upload_pixels_this_frame +=
                            (color_img.size[0] as u64) * (color_img.size[1] as u64);
                        let t_up = Instant::now();
                        let handle = ctx.load_texture(tex_name, color_img, TextureOptions::LINEAR);
                        gpu_upload_dur += t_up.elapsed();
                        self.textures.insert(
                            res.key,
                            CachedTexture {
                                handle,
                                last_used: self.lru_clock,
                            },
                        );
                    }
                }
            }
        }
        if uploads_this_frame > 0 {
            self.evict_gpu_lru_if_needed();
        }
        self.on_screen.clock_at_last_poll = self.lru_clock;
        self.instrumentation.last_frame_uploads = uploads_this_frame;
        let total_poll_dur = poll_start.elapsed();
        self.last_frame_gpu_upload_ms = gpu_upload_dur.as_secs_f64() * 1000.0;
        self.last_frame_drain_ms =
            total_poll_dur.saturating_sub(gpu_upload_dur).as_secs_f64() * 1000.0;
        self.last_frame_upload_pixels = upload_pixels_this_frame;

        // Record metadata-backfill completions into the sliding throughput window when only
        // metadata backfill is running so img/s and ETA stay accurate during metadata scans too.
        let bf_done_now = self.people_backfill_session_completed.load(Ordering::Relaxed);
        if bf_done_now > self.last_observed_backfill_completed {
            let delta = bf_done_now - self.last_observed_backfill_completed;
            self.last_observed_backfill_completed = bf_done_now;
            if self.remaining_total == 0 && !self.is_background_paused() {
                let now = Instant::now();
                if self.gen_burst_started.is_none() {
                    self.gen_burst_started = Some(now);
                }
                for _ in 0..delta.min(256) {
                    self.recent_thumb_completions.push_back(now);
                }
                updated = true;
            }
        }

        // Prune throughput window so idle pauses drop off cleanly.
        const RATE_WINDOW: Duration = Duration::from_secs(10);
        let now = Instant::now();
        while let Some(&front) = self.recent_thumb_completions.front() {
            if now.saturating_duration_since(front) > RATE_WINDOW {
                self.recent_thumb_completions.pop_front();
            } else {
                break;
            }
        }
        let bf_rem = self.people_backfill_remaining.load(Ordering::Relaxed);
        if self.remaining_total == 0 && bf_rem == 0 {
            self.recent_thumb_completions.clear();
            self.gen_burst_started = None;
            self.prep_session_was_idle = true;
        }
        updated
    }

    pub fn progress(&self) -> CacheProgress {
        let (f_vis, f_sel, f_near, f_bg, f_in_flight) = self
            .fast_queue
            .0
            .lock()
            .map(|q| q.counts())
            .unwrap_or((0, 0, 0, 0, 0));
        let (g_vis, g_sel, g_near, g_bg, g_in_flight, bg_only_in_flight) = self
            .queue
            .0
            .lock()
            .map(|q| {
                let (v, s, n, b, inf) = q.counts();
                (v, s, n, b, inf, q.bg_in_flight)
            })
            .unwrap_or((0, 0, 0, 0, 0, 0));

        let (thumbs_per_sec, eta_secs) = if self.is_background_paused() {
            (None, None)
        } else {
            self.compute_rate_and_eta()
        };

        let live_bf_rem = self.people_backfill_remaining.load(Ordering::Relaxed);
        let live_bf_done = self.people_backfill_session_completed.load(Ordering::Relaxed);
        let snap = if self.is_background_paused() {
            self.paused_display_snapshot
                .unwrap_or_else(|| self.capture_paused_snapshot())
        } else {
            PausedDisplaySnapshot {
                remaining_total: self.remaining_total,
                remaining_selected: self.remaining_selected,
                ready_total: self.ready_total,
                session_thumbs_completed: self.session_thumbs_completed,
                metadata_backfill_remaining: live_bf_rem,
                metadata_backfill_completed: live_bf_done,
            }
        };
        let session_completed = snap.session_thumbs_completed + snap.metadata_backfill_completed;
        let session_remaining = snap.remaining_total + snap.metadata_backfill_remaining;

        CacheProgress {
            visible_pending: f_vis + g_vis,
            selected_folder_pending: f_sel + g_sel,
            nearby_pending: f_near + g_near,
            background_pending: f_bg + g_bg,
            in_flight: f_in_flight + g_in_flight,
            bg_in_flight: bg_only_in_flight,
            in_flight_finished_while_paused: self.in_flight_finished_while_paused,
            completed: snap.ready_total,
            skipped: self.skipped_photos_count,
            failed: self.failed_thumb_photos.len(),
            disk_hits: self.disk_cache.disk_hits.load(Ordering::Relaxed),
            metadata_scans: self.metadata_scans_completed.load(Ordering::Relaxed),
            metadata_backfill_active: self.people_backfill_active.load(Ordering::Relaxed),
            metadata_backfill_remaining: snap.metadata_backfill_remaining,
            session_completed,
            session_remaining,
            is_manually_paused: self.is_manually_paused(),
            remaining_total: snap.remaining_total,
            remaining_selected: snap.remaining_selected,
            disk_cache_bytes: self.disk_cache.persistent_disk_bytes(),
            thumbs_per_sec,
            eta_secs,
            activity_state: self.caching_activity_state(),
            source_decodes: self.disk_cache.source_decodes.load(Ordering::Relaxed),
            original_tier_loads: self.disk_cache.original_tier_loads.load(Ordering::Relaxed),
        }
    }

    fn compute_rate_and_eta(&self) -> (Option<f32>, Option<u64>) {
        let bf_rem = self.people_backfill_remaining.load(Ordering::Relaxed);
        let target_remaining = if self.remaining_total > 0 {
            self.remaining_total
        } else {
            bf_rem
        };
        if target_remaining == 0 {
            return (None, None);
        }
        let now = Instant::now();
        let cutoff = Duration::from_secs(10);
        let mut count = 0usize;
        let mut oldest: Option<Instant> = None;
        for &ts in &self.recent_thumb_completions {
            if now.saturating_duration_since(ts) <= cutoff {
                count += 1;
                if oldest.is_none() {
                    oldest = Some(ts);
                }
            }
        }
        if count == 0 {
            return (None, None);
        }
        let span_start = self
            .gen_burst_started
            .map(|start| {
                if let Some(old) = oldest {
                    old.min(start)
                } else {
                    start
                }
            })
            .or(oldest)
            .unwrap_or(now);
        let elapsed = now
            .saturating_duration_since(span_start)
            .as_secs_f64()
            .clamp(0.5, 10.0);
        // Require at least 2 completions (or >= 0.8s elapsed) for a stable reading.
        if count < 2 && elapsed < 0.8 {
            return (None, None);
        }
        let rate = (count as f64) / elapsed;
        if rate <= 0.01 {
            return (None, None);
        }
        let eta = ((target_remaining as f64) / rate).ceil() as u64;
        (Some(rate as f32), Some(eta))
    }

    /// Immediately updates queued cache jobs when the selected folder changes:
    /// promotes jobs inside `new_selected`, demotes/cancels stale queued jobs from the
    /// previous folder, leaves in-flight jobs running, and preserves all disk-cached files.
    pub fn set_selected_folder_scope(&mut self, new_selected: Option<&str>) {
        for q_pair in [&self.fast_queue, &self.queue] {
            let (promoted, demoted, cancelled) = {
                let (lock, cvar) = &**q_pair;
                let res = if let Ok(mut q) = lock.lock() {
                    q.reprioritize_for_selected_folder(new_selected)
                } else {
                    (Vec::new(), Vec::new(), Vec::new())
                };
                if !res.0.is_empty() {
                    cvar.notify_all();
                }
                res
            };

            for k in promoted {
                self.pending.insert(k, LoadPriority::SelectedFolder);
            }
            for k in demoted {
                self.pending.insert(k, LoadPriority::Background);
            }
            for k in cancelled {
                self.pending.remove(&k);
            }
        }
    }

    pub fn is_loading(&self) -> bool {
        self.progress().is_busy()
            || !self.pending.is_empty()
            || self.people_backfill_active.load(Ordering::Relaxed)
    }

    pub fn clear_memory_only(&mut self) {
        self.textures.clear();
        self.failed.clear();
        self.failed_thumb_photos.clear();
        self.pending.clear();
        self.date_taken_cache.clear();
        self.camera_cache.clear();
        self.details_cache.clear();
        if let Ok(mut q) = self.fast_queue.0.lock() {
            q.clear_pending();
        }
        if let Ok(mut q) = self.queue.0.lock() {
            q.clear_pending();
        }
    }

    pub fn clear_all(&mut self) {
        self.people_backfill_cancel.store(true, Ordering::Relaxed);
        self.people_backfill_active.store(false, Ordering::Relaxed);
        self.people_backfill_remaining.store(0, Ordering::Relaxed);
        self.people_backfill_session_completed.store(0, Ordering::Relaxed);
        self.last_observed_backfill_completed = 0;
        self.people_backfill_rx = None;
        self.clear_memory_only();
        self.disk_cache.clear_disk_cache();
        self.ready_total = 0;
        self.session_thumbs_completed = 0;
        self.prep_session_was_idle = true;
    }

    /// Returns the active persistent cache directory path, if disk caching is enabled.
    pub fn cache_dir(&self) -> Option<std::path::PathBuf> {
        self.disk_cache.cache_dir()
    }

    /// Returns a cloned snapshot of `DiskCacheIndex` for Cache Maintenance statistics/verify.
    pub fn index_snapshot(&self) -> crate::disk_cache::DiskCacheIndex {
        self.disk_cache.index_snapshot()
    }

    /// `(all failed files, of which too large to decode safely)`.
    pub fn unreadable_counts(&self) -> (usize, usize) {
        self.disk_cache.unreadable_counts()
    }

    /// Forgets one file's failure record so it is tried again on the next scan.
    pub fn clear_unreadable_file(&mut self, path: &std::path::Path) {
        self.disk_cache.clear_unreadable_failure(path);
        self.failed.clear();
        self.failed_thumb_photos.clear();
    }

    /// Forgets the failures in `folder` and the folders inside it: the person asked to rescan it.
    pub fn clear_unreadable_files_in(&mut self, folder: &str) {
        self.disk_cache.clear_unreadable_failures_in(folder);
        let folder = canonical_folder_key(folder);
        let inside = |key: &str| canonical_key_is_within(&canonical_folder_key(key), &folder);
        self.failed.retain(|k, _| !inside(&k.photo_key));
        self.failed_thumb_photos.retain(|key| !inside(key));
    }

    pub fn unreadable_files(&self) -> Vec<crate::disk_cache::UnreadableFileRecord> {
        self.disk_cache.unreadable_files()
    }

    pub fn clear_unreadable_files(&mut self) {
        self.disk_cache.clear_all_unreadable_failures();
        self.failed.clear();
        self.failed_thumb_photos.clear();
    }

    /// Flushes `library-index.json` to disk immediately (used before cache backup / verification).
    pub fn flush_index_now(&self) {
        self.disk_cache.flush_index();
    }

    /// Updates tracked persistent cache bytes after safe orphan file deletion.
    pub fn subtract_disk_bytes(&self, removed_bytes: u64) {
        self.disk_cache.subtract_disk_bytes(removed_bytes);
    }

    /// Invalidates both in-memory GPU textures and persisted disk thumbnails/previews ONLY
    /// for `photos`, leaving the rest of the library's Thumbnail cache intact.
    pub fn invalidate_photos(&mut self, photos: &[&PhotoItem]) -> usize {
        if photos.is_empty() {
            return 0;
        }
        let key_set: HashSet<&str> = photos.iter().map(|p| p.key.as_str()).collect();
        self.textures
            .retain(|k, _| !key_set.contains(k.photo_key.as_str()));
        self.failed
            .retain(|k, _| !key_set.contains(k.photo_key.as_str()));
        self.failed_thumb_photos
            .retain(|pk| !key_set.contains(pk.as_str()));
        self.pending
            .retain(|k, _| !key_set.contains(k.photo_key.as_str()));
        let (removed, index_changed) = self.disk_cache.drop_photos(photos);
        if index_changed {
            self.save_index_in_background();
        }
        removed
    }

    fn save_index_in_background(&self) {
        let disk_cache = Arc::clone(&self.disk_cache);
        thread::spawn(move || {
            lower_current_thread_priority();
            disk_cache.flush_index();
        });
    }

    /// Keeps the pictures and details of moved or renamed photos, given as `(before, after)`,
    /// under their new paths, and saves the cache index in the background.
    pub fn retarget_photos(&mut self, moves: Vec<(PhotoItem, PhotoItem)>) {
        if moves.is_empty() {
            return;
        }
        self.disk_cache.retarget_photos(&moves);
        let new_keys: HashMap<&str, &PhotoItem> =
            moves.iter().map(|(before, after)| (before.key.as_str(), after)).collect();
        let is_moved = |key: &str| new_keys.contains_key(key);
        self.failed.retain(|k, _| !is_moved(&k.photo_key));
        self.failed_thumb_photos.retain(|key| !is_moved(key));
        self.pending.retain(|k, _| !is_moved(&k.photo_key));

        let shown: Vec<TextureKey> =
            self.textures.keys().filter(|k| is_moved(&k.photo_key)).cloned().collect();
        for old in shown {
            if let Some(texture) = self.textures.remove(&old) {
                let photo_key = new_keys[old.photo_key.as_str()].key.clone();
                self.textures.insert(TextureKey { photo_key, ..old }, texture);
            }
        }
        for (before, after) in &moves {
            rekey(&mut self.discovered_dims, &before.key, &after.key);
            rekey(&mut self.date_taken_cache, &before.key, &after.key);
            rekey(&mut self.camera_cache, &before.key, &after.key);
            rekey(&mut self.details_cache, &before.key, &after.key);
            rekey(&mut self.user_rotation, &before.key, &after.key);
        }

        self.save_index_in_background();
    }

    fn make_key(&self, photo: &PhotoItem, tier: ImageTier, rotation_steps: u8) -> TextureKey {
        let max_edge = match tier {
            ImageTier::Thumbnail => crate::disk_cache::DEFAULT_THUMB_MAX_EDGE,
            ImageTier::Preview => self.disk_cache.preview_max_edge(),
            ImageTier::Original => 0,
        };
        TextureKey {
            photo_key: photo.key.clone(),
            file_size: photo.file_size,
            modified_secs: photo.modified_secs,
            tier,
            max_edge,
            rotation_steps: (rotation_steps + self.user_rotation.get(&photo.key).copied().unwrap_or(0))
                % 4,
        }
    }

    /// Replaces the saved-rotation map (used after sidecars load).
    /// How far this photo was turned in PicCraft, in quarter turns clockwise.
    pub fn user_rotation(&self, photo_key: &str) -> u8 {
        self.user_rotation.get(photo_key).copied().unwrap_or(0)
    }

    pub fn set_user_rotations(&mut self, map: HashMap<String, u8>) {
        self.user_rotation = map;
    }

    /// Records one photo's saved rotation (`0` removes it).
    pub fn set_user_rotation(&mut self, photo_key: &str, steps: u8) {
        if steps % 4 == 0 {
            self.user_rotation.remove(photo_key);
        } else {
            self.user_rotation.insert(photo_key.to_string(), steps % 4);
        }
    }

    /// Read-only GPU texture lookup (does not enqueue work). Used by Photo Viewer to show
    /// an already-cached Thumbnail immediately while a higher-resolution Preview loads.
    pub fn peek_cached_texture(
        &self,
        photo: &PhotoItem,
        tier: ImageTier,
        rotation_steps: u8,
    ) -> Option<&TextureHandle> {
        let key = self.make_key(photo, tier, rotation_steps);
        let stand_in = self.stand_ins.pictures.get(&photo.key).filter(|_| tier == ImageTier::Thumbnail);
        self.textures.get(&key).map(|entry| &entry.handle).or(stand_in)
    }

    /// Requests a photo texture for rendering (Visible or Nearby).
    /// Returns `Ready(&TextureHandle)`, `Loading`, or `Failed(&str)`.
    pub fn request_photo(
        &mut self,
        photo: &PhotoItem,
        tier: ImageTier,
        rotation_steps: u8,
        priority: LoadPriority,
    ) -> TextureLookup<'_> {
        let key = self.make_key(photo, tier, rotation_steps);
        let has_stand_in = tier == ImageTier::Thumbnail && self.stand_ins.pictures.contains_key(&photo.key);
        if has_stand_in && self.stand_ins.held.as_ref() == Some(&photo.key) {
            return TextureLookup::Ready(&self.stand_ins.pictures[&photo.key]);
        }
        if self.textures.contains_key(&key) {
            self.lru_clock += 1;
            if let Some(entry) = self.textures.get_mut(&key) {
                entry.last_used = self.lru_clock;
            }
            self.on_screen.any_requested |= tier == ImageTier::Thumbnail;
            return TextureLookup::Ready(&self.textures.get(&key).unwrap().handle);
        }
        if self.failed.contains_key(&key) {
            return TextureLookup::Failed(self.failed.get(&key).unwrap().as_str());
        }
        if tier == ImageTier::Thumbnail {
            self.on_screen.any_requested = true;
            self.on_screen.wanted.insert(key.clone());
        }

        let was_pending = self.pending.contains_key(&key);
        let should_enqueue = match self.pending.get(&key) {
            None => true,
            Some(&existing_prio) => priority < existing_prio,
        };

        if should_enqueue {
            let photo_desc = PhotoDescriptor::from_item(photo);
            let is_active_focus = self
                .active_photo_key
                .as_deref()
                .map(|ak| ak == photo.key)
                .unwrap_or(false);
            // Route active Viewer Previews/Originals, the user's active selected photo (even if
            // uncached!), and cached disk hits directly into the dedicated interactive fast lane
            // so user actions NEVER wait behind background thumbnail generation.
            let is_viewer_hero = priority == LoadPriority::Visible
                && (matches!(tier, ImageTier::Preview | ImageTier::Original) || is_active_focus);
            let use_fast_lane = is_viewer_hero
                || self.disk_cache.is_likely_disk_hit(&photo_desc, tier);
            let (target_q, other_q) = if use_fast_lane {
                (&self.fast_queue, &self.queue)
            } else {
                (&self.queue, &self.fast_queue)
            };
            if was_pending {
                if let Ok(mut oq) = other_q.0.lock() {
                    oq.remove(&key);
                }
            }
            self.pending.insert(key.clone(), priority);
            let request_epoch = if is_viewer_hero {
                Some(self.active_selection_epoch)
            } else {
                None
            };
            let job = WorkJob {
                key,
                photo: photo_desc,
                priority,
                need_pixels: true,
                request_epoch,
            };
            let (lock, cvar) = &**target_q;
            if let Ok(mut q) = lock.lock() {
                if q.enqueue(job) {
                    cvar.notify_one();
                }
            }
        }

        if has_stand_in { return TextureLookup::Ready(&self.stand_ins.pictures[&photo.key]); }
        TextureLookup::Loading
    }

    /// Prefetches a photo at `Nearby` (with GPU upload) or `SelectedFolder` / `Background`
    /// (disk-cache warming without allocating GPU textures until visible).
    pub fn prefetch_photo(&mut self, photo: &PhotoItem, tier: ImageTier, priority: LoadPriority) {
        let key = self.make_key(photo, tier, 0);
        if self.stand_ins.held.as_ref() == Some(&photo.key) || self.textures.contains_key(&key) || self.failed.contains_key(&key) {
            return;
        }
        let need_pixels = matches!(priority, LoadPriority::Visible | LoadPriority::Nearby);
        if !need_pixels && self.is_background_paused() {
            return;
        }
        if need_pixels && tier == ImageTier::Thumbnail {
            self.on_screen.wanted.insert(key.clone());
        }
        let photo_desc = PhotoDescriptor::from_item(photo);
        // For background Thumbnail warming, use the O(1) in-memory disk-hit index instead of
        // calling synchronous NTFS `is_file()` syscalls on the UI thread!
        if !need_pixels {
            let already_cached = if tier == ImageTier::Thumbnail {
                self.disk_cache.is_likely_disk_hit(&photo_desc, tier)
            } else {
                self.disk_cache.has_cached_artifact(&photo_desc, tier)
            };
            if already_cached {
                return;
            }
        }
        let was_pending = self.pending.contains_key(&key);
        if let Some(&existing_prio) = self.pending.get(&key) {
            if priority >= existing_prio {
                return;
            }
        }

        let use_fast_lane =
            need_pixels && self.disk_cache.is_likely_disk_hit(&photo_desc, tier);
        let (target_q, other_q) = if use_fast_lane {
            (&self.fast_queue, &self.queue)
        } else {
            (&self.queue, &self.fast_queue)
        };
        if was_pending {
            if let Ok(mut oq) = other_q.0.lock() {
                oq.remove(&key);
            }
        }

        let job = WorkJob {
            key: key.clone(),
            photo: photo_desc,
            priority,
            need_pixels,
            request_epoch: None,
        };
        let (lock, cvar) = &**target_q;
        if let Ok(mut q) = lock.lock() {
            if q.enqueue(job) {
                self.pending.insert(key, priority);
                cvar.notify_one();
            }
        }
    }

    /// Lazily warms uncached thumbnails into the persistent disk cache in bounded batches:
    /// 1. When `selected_folder` is `Some(folder)`, first warms uncached thumbnails inside that
    ///    folder and all true descendants at `LoadPriority::SelectedFolder` (bounded watermark).
    /// 2. When no folder is selected, or once the selected folder scan finishes, warms the
    ///    remaining library at `LoadPriority::Background`.
    ///
    /// Returns `true` if more warming work was scheduled or remains to be scanned (so the UI
    /// knows to schedule another repaint rather than stalling on an idle frame).
    #[allow(dead_code)]
    pub fn trickle_background_thumbnails(
        &mut self,
        photos: &[PhotoItem],
        selected_folder: Option<&str>,
        selected_cursor: &mut usize,
        library_cursor: &mut usize,
    ) -> bool {
        self.trickle_background_thumbnails_fast(
            photos,
            &[],
            selected_folder,
            selected_cursor,
            library_cursor,
        )
    }

    /// Whether `photo`, at `idx` in its list, needs no thumbnail made: it has one, or it failed
    /// and hasn't changed. Uses the precomputed index, so a big library is walked quickly; `false`
    /// when the index doesn't cover the photo, which is then checked the slower way.
    fn thumb_is_settled(&self, idx: usize, photo: &PhotoItem) -> bool {
        [&self.indexed_photos, &self.hidden_indexed_photos]
            .into_iter()
            .filter_map(|list| list.get(idx))
            .find(|p| p.photo_key == photo.key)
            .is_some_and(|p| {
                self.disk_cache.has_thumb_hash(&p.thumb_hash) || self.failed_thumb_photos.contains(&p.photo_key)
            })
    }

    pub fn trickle_background_thumbnails_fast(
        &mut self,
        photos: &[PhotoItem],
        photo_canon_folders: &[String],
        selected_folder: Option<&str>,
        selected_cursor: &mut usize,
        library_cursor: &mut usize,
    ) -> bool {
        let _step = crate::freeze_log::step("choosing the next thumbnails to make");
        if photos.is_empty() || self.disk_cache.cache_dir().is_none() {
            return false;
        }
        // Adaptive interaction mode & explicit manual pause: immediately stop scheduling ANY
        // new background-warming jobs while paused.
        if self.is_background_paused() {
            return false;
        }
        let prog = self.progress();
        if prog.visible_pending > 0 {
            return true;
        }

        // Phase 1: Selected folder (including true descendants) prioritized ahead of Background.
        // Keep a tight, bounded watermark (24 queued, max 16 per tick) so pausing is instantaneous.
        if let Some(sel) = selected_folder {
            if *selected_cursor < photos.len() {
                if prog.selected_folder_pending >= 24 {
                    return true;
                }
                let sel_canon = canonical_folder_key(sel);
                let mut enqueued = 0usize;
                let mut stat_checks = 0usize;
                while enqueued < 16 && stat_checks < 256 && *selected_cursor < photos.len() {
                    let idx = *selected_cursor;
                    let photo = &photos[idx];
                    *selected_cursor += 1;

                    let in_selected = if let Some(pc) = photo_canon_folders.get(idx) {
                        canonical_key_is_within(pc, &sel_canon)
                    } else {
                        let pc = canonical_folder_key(&photo.folder_key);
                        canonical_key_is_within(&pc, &sel_canon)
                    };
                    if !in_selected || self.thumb_is_settled(idx, photo) {
                        continue;
                    }
                    stat_checks += 1;
                    let before = self.pending.len();
                    self.prefetch_photo(photo, ImageTier::Thumbnail, LoadPriority::SelectedFolder);
                    if self.pending.len() > before {
                        enqueued += 1;
                    }
                }
                // An already warm selection must still wake the next pass for
                // invalidated files outside this folder.
                return enqueued > 0 || *selected_cursor < photos.len() || *library_cursor < photos.len();
            }
        }

        // Phase 2: Remaining library background warming (when no folder is selected, or after
        // the selected folder's thumbnails have finished queuing).
        if prog.nearby_pending > 0
            || prog.selected_folder_pending > 0
            || prog.background_pending >= 24
        {
            return true;
        }

        if *library_cursor >= photos.len() {
            return false;
        }

        let mut enqueued = 0usize;
        let mut stat_checks = 0usize;
        let mut settled = 0usize;
        while enqueued < 16 && stat_checks < 256 && settled < MAX_SETTLED_PER_TICK && *library_cursor < photos.len() {
            let idx = *library_cursor;
            let photo = &photos[idx];
            *library_cursor += 1;

            if self.thumb_is_settled(idx, photo) {
                settled += 1;
                continue;
            }
            stat_checks += 1;
            let before = self.pending.len();
            self.prefetch_photo(photo, ImageTier::Thumbnail, LoadPriority::Background);
            if self.pending.len() > before {
                enqueued += 1;
            }
        }
        enqueued > 0 || *library_cursor < photos.len()
    }

    /// Forgets queued thumbnails that were on screen earlier but have been scrolled past, so the
    /// ones on screen now load first. Does nothing while no thumbnails are being shown.
    fn drop_scrolled_past_requests(&mut self) {
        let wanted = std::mem::take(&mut self.on_screen.wanted);
        if !std::mem::take(&mut self.on_screen.any_requested) {
            return;
        }
        let unwanted: HashSet<TextureKey> = self
            .pending
            .iter()
            .filter(|(k, prio)| {
                k.tier == ImageTier::Thumbnail
                    && matches!(prio, LoadPriority::Visible | LoadPriority::Nearby)
                    && !wanted.contains(*k)
            })
            .map(|(k, _)| k.clone())
            .collect();
        if unwanted.is_empty() {
            return;
        }
        // The fast queue only holds thumbnails that are already on disk.
        if let Ok(mut q) = self.fast_queue.0.lock() {
            for key in q.retire(&unwanted, false) {
                self.pending.remove(&key);
            }
        }
        let keep_warming = self.disk_cache.cache_dir().is_some();
        if let Ok(mut q) = self.queue.0.lock() {
            for key in q.retire(&unwanted, keep_warming) {
                if keep_warming {
                    self.pending.insert(key, LoadPriority::Background);
                } else {
                    self.pending.remove(&key);
                }
            }
        }
    }

    fn evict_gpu_lru_if_needed(&mut self) {
        let on_screen_since = self.on_screen.clock_at_last_poll;
        evict_oldest(&mut self.textures, ImageTier::Thumbnail, MAX_GPU_THUMB_TEXTURES, on_screen_since);
        evict_oldest(&mut self.textures, ImageTier::Original, MAX_GPU_ORIGINAL_TEXTURES, on_screen_since);
        let non_thumb_count = self
            .textures
            .keys()
            .filter(|k| k.tier != ImageTier::Thumbnail)
            .count();
        if non_thumb_count > MAX_GPU_PREVIEW_TEXTURES {
            let to_remove = non_thumb_count - MAX_GPU_PREVIEW_TEXTURES;
            let mut candidates: Vec<(TextureKey, u64)> = self
                .textures
                .iter()
                .filter(|(k, _)| k.tier != ImageTier::Thumbnail)
                .map(|(k, v)| (k.clone(), v.last_used))
                .collect();
            candidates.sort_by_key(|(_, ts)| *ts);
            for (k, _) in candidates.into_iter().take(to_remove) {
                self.textures.remove(&k);
            }
        }
    }
}

/// Drops the least recently shown pictures of this tier until `max_entries` are left. Those used after
/// `on_screen_since` are kept even if there are more, or a screen full of tiny thumbnails would
/// never finish loading.
fn evict_oldest(
    textures: &mut HashMap<TextureKey, CachedTexture>,
    tier: ImageTier,
    max_entries: usize,
    on_screen_since: u64,
) {
    let mut times: Vec<u64> = textures
        .iter()
        .filter(|(k, _)| k.tier == tier)
        .map(|(_, t)| t.last_used)
        .collect();
    if times.len() <= max_entries {
        return;
    }
    // Every use gets its own clock value, so a cut-off time removes an exact number.
    let excess = times.len() - max_entries;
    let (_, &mut newest_to_drop, _) = times.select_nth_unstable(excess - 1);
    let cutoff = newest_to_drop.min(on_screen_since);
    textures.retain(|k, t| k.tier != tier || t.last_used > cutoff);
}

impl Drop for ImageCache {
    fn drop(&mut self) {
        self.shutdown_now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PhotoSource;
    use std::path::PathBuf;

    fn dummy_job_in_folder(
        folder: &str,
        name: &str,
        tier: ImageTier,
        prio: LoadPriority,
        need_pixels: bool,
    ) -> WorkJob {
        let full = format!("{}\\{}", folder.trim_end_matches(['\\', '/']), name);
        let key = TextureKey {
            photo_key: full.clone(),
            file_size: 100,
            modified_secs: 1000,
            tier,
            max_edge: if tier == ImageTier::Thumbnail { 320 } else { 2048 },
            rotation_steps: 0,
        };
        let photo = PhotoDescriptor {
            key: full.clone(),
            folder_key: folder.to_string(),
            source: PhotoSource::Disk(PathBuf::from(full)),
            file_size: 100,
            modified_secs: 1000,
        };
        WorkJob {
            key,
            photo,
            priority: prio,
            need_pixels,
            request_epoch: None,
        }
    }

    fn dummy_job(name: &str, prio: LoadPriority, need_pixels: bool) -> WorkJob {
        dummy_job_in_folder(r"D:\Pictures\Misc", name, ImageTier::Thumbnail, prio, need_pixels)
    }

    fn make_disk_photo_item(folder: &str, name: &str) -> PhotoItem {
        let full = format!("{}\\{}", folder.trim_end_matches(['\\', '/']), name);
        PhotoItem {
            key: full.clone(),
            source: PhotoSource::Disk(PathBuf::from(full)),
            filename: name.to_string(),
            folder_key: folder.to_string(),
            folder_name: folder
                .rsplit(['\\', '/'])
                .find(|s| !s.is_empty())
                .unwrap_or("Folder")
                .to_string(),
            file_size: 2048,
            modified_secs: 1_733_000_000,
            format_label: "JPG".to_string(),
            dimensions: Some((1600, 1200)),
        }
    }

    /// Creates a paused `ImageCache` (0 worker threads) with a real temp cache dir so
    /// tests can deterministically inspect scheduling order and queue bounds.
    fn paused_cache_with_dir(tag: &str) -> (ImageCache, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "piccraft_sched_test_{}_{}",
            tag,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let disk_cache = Arc::new(DiskCache::new(CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(dir.clone()),
            thumb_max_edge: 320,
            preview_max_edge: 2048,
            max_source_pixels: crate::disk_cache::MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: crate::disk_cache::MAX_SAFE_DECODE_BYTES,
        }));
        let fast_queue = Arc::new((Mutex::new(PriorityWorkQueue::new()), Condvar::new()));
        let queue = Arc::new((Mutex::new(PriorityWorkQueue::new()), Condvar::new()));
        let (_tx, res_rx) = mpsc::channel();
        let cache = ImageCache {
            disk_cache,
            fast_queue,
            fast_workers: Vec::new(),
            queue,
            workers: Vec::new(),
            res_rx,
            textures: HashMap::new(),
            stand_ins: StandIns::default(),
            user_rotation: HashMap::new(),
            failed: HashMap::new(),
            failed_thumb_photos: HashSet::new(),
            pending: HashMap::new(),
            on_screen: OnScreen::default(),
            lru_clock: 0,
            ready_total: 0,
            remaining_total: 0,
            remaining_selected: 0,
            session_thumbs_completed: 0,
            prep_session_was_idle: true,
            active_selected_folder: None,
            active_selected_folder_canon: None,
            indexed_photos: Vec::new(),
            hidden_indexed_photos: Vec::new(),
            recent_thumb_completions: VecDeque::new(),
            gen_burst_started: None,
            last_observed_backfill_completed: 0,
            discovered_dims: HashMap::new(),
            discovered_embedded_keywords: Vec::new(),
            discovered_imported_people: Vec::new(),
            date_taken_cache: HashMap::new(),
            camera_cache: HashMap::new(),
            details_cache: HashMap::new(),
            meta_tx: None,
            meta_rx: None,
            people_backfill_rx: None,
            details_check_tx: None,
            file_store: Default::default(),
            details_check_rx: None,
            discovered_file_captions: Vec::new(),
            people_backfill_pause: Arc::new(AtomicBool::new(false)),
            people_backfill_cancel: Arc::new(AtomicBool::new(false)),
            people_backfill_active: Arc::new(AtomicBool::new(false)),
            people_backfill_remaining: Arc::new(AtomicUsize::new(0)),
            people_backfill_session_completed: Arc::new(AtomicUsize::new(0)),
            metadata_scans_completed: Arc::new(AtomicUsize::new(0)),
            repaint_ctx: None,
            throttle_config: InteractionThrottleConfig::default(),
            manual_pause: Arc::new(AtomicBool::new(false)),
            bg_paused: false,
            paused_with_remaining_work: false,
            paused_display_snapshot: None,
            in_flight_finished_while_paused: 0,
            skipped_photos_count: 0,
            last_interaction_at: None,
            resumed_notice_until: None,
            active_photo_key: None,
            active_selection_epoch: 0,
            active_selection_started_at: None,
            instrumentation: CacheInstrumentation::default(),
            last_frame_drain_ms: 0.0,
            last_frame_gpu_upload_ms: 0.0,
            last_frame_upload_pixels: 0,
            completed_waiting_upload: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        };
        (cache, dir)
    }

    #[test]
    fn files_that_failed_before_are_not_queued_again_until_they_change_or_their_folder_is_rescanned() {
        let (mut cache, dir) = paused_cache_with_dir("known_failures");
        let photo = |folder: &str, name: &str, size: u64| {
            let folder_key = dir.join(folder).to_string_lossy().to_string();
            let path = dir.join(folder).join(name);
            PhotoItem {
                key: path.to_string_lossy().to_string(),
                source: crate::model::PhotoSource::Disk(path),
                filename: name.into(),
                folder_name: folder.into(),
                folder_key,
                file_size: size,
                modified_secs: 1_733_000_000,
                format_label: "JPG".into(),
                dimensions: None,
            }
        };
        let mut photos = vec![photo("a", "bad.jpg", 10), photo("b", "bad.jpg", 10), photo("b", "good.jpg", 10)];
        for bad in &photos[..2] {
            cache.disk_cache.record_unreadable_failure(&PhotoDescriptor::from_item(bad), "Corrupt");
        }
        let queued = |cache: &mut ImageCache, photos: &[PhotoItem]| {
            cache.recalculate_remaining(photos, None);
            cache.trickle_background_thumbnails(photos, None, &mut 0, &mut 0);
            let mut names: Vec<String> = cache
                .pending
                .drain()
                .map(|(k, _)| k.photo_key[dir.to_string_lossy().len() + 1..].replace('\\', "/"))
                .collect();
            names.sort();
            cache.queue.0.lock().unwrap().clear_pending();
            names
        };

        // As after a restart: only the file that never failed is waiting.
        assert_eq!(queued(&mut cache, &photos), ["b/good.jpg"]);
        assert_eq!(cache.progress().remaining_total, 1);
        assert_eq!(cache.progress().failed, 2);

        // Rescanning a folder by hand retries its failures, and only its.
        let folder_b = photos[1].folder_key.clone();
        cache.clear_unreadable_files_in(&folder_b);
        assert_eq!(queued(&mut cache, &photos), ["b/bad.jpg", "b/good.jpg"]);
        assert_eq!(cache.progress().remaining_total, 2);

        // A file that was replaced is tried again by itself.
        photos[0].file_size = 11;
        assert_eq!(queued(&mut cache, &photos), ["a/bad.jpg", "b/bad.jpg", "b/good.jpg"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn priority_queue_orders_visible_then_selected_then_nearby_then_background_and_promotes() {
        let mut q = PriorityWorkQueue::new();

        assert!(q.enqueue(dummy_job("bg1.jpg", LoadPriority::Background, false)));
        assert!(q.enqueue(dummy_job("bg_promoted.jpg", LoadPriority::Background, false)));
        assert!(q.enqueue(dummy_job("near1.jpg", LoadPriority::Nearby, true)));
        assert!(q.enqueue(dummy_job("sel1.jpg", LoadPriority::SelectedFolder, false)));
        assert!(q.enqueue(dummy_job("vis1.jpg", LoadPriority::Visible, true)));

        // Promote already-queued background item to Visible with GPU pixels required.
        assert!(q.enqueue(dummy_job("bg_promoted.jpg", LoadPriority::Visible, true)));

        let first = q.pop_next().unwrap();
        assert_eq!(first.key.photo_key, r"D:\Pictures\Misc\vis1.jpg");
        assert_eq!(first.priority, LoadPriority::Visible);

        let second = q.pop_next().unwrap();
        assert_eq!(second.key.photo_key, r"D:\Pictures\Misc\bg_promoted.jpg");
        assert_eq!(second.priority, LoadPriority::Visible);
        assert!(second.need_pixels, "promotion must also upgrade need_pixels");

        let third = q.pop_next().unwrap();
        assert_eq!(third.key.photo_key, r"D:\Pictures\Misc\sel1.jpg");
        assert_eq!(third.priority, LoadPriority::SelectedFolder);

        let fourth = q.pop_next().unwrap();
        assert_eq!(fourth.key.photo_key, r"D:\Pictures\Misc\near1.jpg");
        assert_eq!(fourth.priority, LoadPriority::Nearby);

        let fifth = q.pop_next().unwrap();
        assert_eq!(fifth.key.photo_key, r"D:\Pictures\Misc\bg1.jpg");
        assert_eq!(fifth.priority, LoadPriority::Background);

        assert!(q.pop_next().is_none());
    }

    #[test]
    fn priority_queue_bounds_background_backlog_without_blocking_visible() {
        let mut q = PriorityWorkQueue::new();
        for i in 0..(MAX_BACKGROUND_QUEUE + 50) {
            q.enqueue(dummy_job(
                &format!("bg_{}.jpg", i),
                LoadPriority::Background,
                false,
            ));
        }
        let (vis, sel, near, bg, _) = q.counts();
        assert_eq!(vis, 0);
        assert_eq!(sel, 0);
        assert_eq!(near, 0);
        assert_eq!(bg, MAX_BACKGROUND_QUEUE);

        // Visible items are still accepted and jump straight to the front.
        assert!(q.enqueue(dummy_job("urgent_visible.jpg", LoadPriority::Visible, true)));
        let next = q.pop_next().unwrap();
        assert_eq!(next.key.photo_key, r"D:\Pictures\Misc\urgent_visible.jpg");
    }

    #[test]
    fn selected_folder_prioritizes_descendants_and_enforces_exact_path_boundaries() {
        let (mut cache, dir) = paused_cache_with_dir("boundaries");
        let photos = vec![
            make_disk_photo_item(r"D:\Pictures\19730", "wrong_prefix.jpg"),
            make_disk_photo_item(r"D:\Pictures\1975", "unrelated.jpg"),
            make_disk_photo_item(r"D:\Pictures\1973", "direct.jpg"),
            make_disk_photo_item(r"D:\Pictures\1973\Roll1\Sub", "descendant.jpg"),
        ];

        let mut sel_cursor = 0;
        let mut lib_cursor = 0;
        cache.trickle_background_thumbnails(
            &photos,
            Some(r"D:\Pictures\1973"),
            &mut sel_cursor,
            &mut lib_cursor,
        );

        let mut q = cache.queue.0.lock().unwrap();
        let (_, sel_cnt, _, bg_cnt, _) = q.counts();
        assert_eq!(sel_cnt, 2, "only direct and true descendant should be prioritized");
        assert_eq!(bg_cnt, 0, "unrelated items wait until selected folder scan finishes");

        let j1 = q.pop_next().unwrap();
        let j2 = q.pop_next().unwrap();
        assert_eq!(j1.priority, LoadPriority::SelectedFolder);
        assert_eq!(j2.priority, LoadPriority::SelectedFolder);
        assert!(j1.key.photo_key.ends_with("direct.jpg"));
        assert!(j2.key.photo_key.ends_with("descendant.jpg"));
        drop(q);

        // Next trickle moves on to remaining library photos (including 19730) at Background priority.
        cache.trickle_background_thumbnails(
            &photos,
            Some(r"D:\Pictures\1973"),
            &mut sel_cursor,
            &mut lib_cursor,
        );
        let mut q = cache.queue.0.lock().unwrap();
        let (_, sel_cnt2, _, bg_cnt2, _) = q.counts();
        assert_eq!(sel_cnt2, 0);
        assert_eq!(bg_cnt2, 2);
        let b1 = q.pop_next().unwrap();
        assert_eq!(b1.priority, LoadPriority::Background);
        assert!(b1.key.photo_key.ends_with("wrong_prefix.jpg"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn selected_folder_normalizes_case_and_separators() {
        let (mut cache, dir) = paused_cache_with_dir("case_sep");
        let photos = vec![
            make_disk_photo_item(r"D:\PICTURES\1973", "upper.jpg"),
            make_disk_photo_item("d:/pictures/1973/Roll2/", "mixed.jpg"),
            make_disk_photo_item(r"D:\Pictures\1973_Extra", "not_child.jpg"),
        ];

        let mut sel_cursor = 0;
        let mut lib_cursor = 0;
        cache.trickle_background_thumbnails(
            &photos,
            Some("d:/pictures/1973/"),
            &mut sel_cursor,
            &mut lib_cursor,
        );

        let mut q = cache.queue.0.lock().unwrap();
        assert_eq!(q.counts().1, 2);
        let a = q.pop_next().unwrap();
        let b = q.pop_next().unwrap();
        assert!(a.key.photo_key.ends_with("upper.jpg"));
        assert!(b.key.photo_key.ends_with("mixed.jpg"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn changing_selected_folder_promotes_new_demotes_stale_visible_and_old_and_preserves_in_flight() {
        let mut q = PriorityWorkQueue::new();
        q.in_flight = 2; // Simulate 2 jobs already running on workers.

        // A Visible job already inside NewFolder stays Visible.
        q.enqueue(dummy_job_in_folder(
            r"D:\Pictures\NewFolder",
            "vis_in_new.jpg",
            ImageTier::Thumbnail,
            LoadPriority::Visible,
            true,
        ));
        // Stale Visible and Nearby jobs from OldFolder must be demoted so they never block NewFolder!
        q.enqueue(dummy_job_in_folder(
            r"D:\Pictures\OldFolder",
            "stale_vis_old.jpg",
            ImageTier::Thumbnail,
            LoadPriority::Visible,
            true,
        ));
        q.enqueue(dummy_job_in_folder(
            r"D:\Pictures\OldFolder",
            "stale_near_old.jpg",
            ImageTier::Thumbnail,
            LoadPriority::Nearby,
            true,
        ));
        q.enqueue(dummy_job_in_folder(
            r"D:\Pictures\OldFolder",
            "old1.jpg",
            ImageTier::Thumbnail,
            LoadPriority::SelectedFolder,
            false,
        ));
        q.enqueue(dummy_job_in_folder(
            r"D:\Pictures\NewFolder\Sub",
            "new1.jpg",
            ImageTier::Thumbnail,
            LoadPriority::Background,
            false,
        ));
        q.enqueue(dummy_job_in_folder(
            r"D:\Pictures\NewFolder",
            "new_preview.jpg",
            ImageTier::Preview,
            LoadPriority::Nearby,
            true,
        ));

        let (promoted, demoted, cancelled) =
            q.reprioritize_for_selected_folder(Some("d:/pictures/newfolder/"));
        assert_eq!(promoted.len(), 2, "both NewFolder jobs should promote to SelectedFolder");
        assert_eq!(
            demoted.len(),
            3,
            "stale Visible, Nearby, and SelectedFolder jobs from OldFolder must demote to Background"
        );
        assert!(cancelled.is_empty());
        assert_eq!(q.in_flight, 2, "in-flight jobs must remain untouched");

        // Pop order: Visible (in NewFolder) -> SelectedFolder (NewFolder Preview + Thumb) -> Background (OldFolder).
        let p1 = q.pop_next().unwrap();
        assert_eq!(p1.priority, LoadPriority::Visible);
        assert!(p1.key.photo_key.ends_with("vis_in_new.jpg"));

        let p2 = q.pop_next().unwrap();
        assert_eq!(p2.priority, LoadPriority::SelectedFolder);
        assert_eq!(p2.key.tier, ImageTier::Preview);

        let p3 = q.pop_next().unwrap();
        assert_eq!(p3.priority, LoadPriority::SelectedFolder);
        assert_eq!(p3.key.tier, ImageTier::Thumbnail);

        // Only after ALL NewFolder jobs finish do the demoted OldFolder jobs pop at Background priority.
        for _ in 0..3 {
            let old = q.pop_next().unwrap();
            assert_eq!(old.priority, LoadPriority::Background);
            assert!(old.key.photo_key.contains("OldFolder"));
        }
        assert!(q.pop_next().is_none());
    }

    #[test]
    fn raw_setting_change_restarts_finished_warming_passes_for_515_files() {
        let (mut cache, dir) = paused_cache_with_dir("raw_refresh");
        let photos: Vec<_> = (0..515)
            .map(|i| make_disk_photo_item("Other", &format!("capture{i}.NEF")))
            .collect();
        let hidden = vec![make_disk_photo_item("Hidden", "hidden.DNG")];
        let folder = Some("AlreadyWarm");
        cache.recalculate_remaining(&photos, folder);
        cache.set_hidden_photo_index(cache.disk_cache.build_fast_photo_index(&hidden), folder);
        let (mut selected, mut library, mut hidden_cursor) = (photos.len(), photos.len(), hidden.len());
        let targets: Vec<_> = photos.iter().chain(&hidden).collect();
        cache.set_camera_previews(Default::default());
        cache.refresh_cached_thumbnails(&targets, folder, &mut selected, &mut library, &mut hidden_cursor);
        assert_eq!((selected, library, hidden_cursor), (0, 0, 0));
        assert_eq!(cache.progress().remaining_total, 516);
        assert!(cache.trickle_background_thumbnails(&photos, folder, &mut selected, &mut library));
        assert!(cache.trickle_background_thumbnails(&photos, folder, &mut selected, &mut library));
        assert_eq!(cache.progress().background_pending, 16);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn selected_folder_deep_in_large_library_warms_on_first_tick_without_stalling() {
        let (mut cache, dir) = paused_cache_with_dir("deep_in_lib");
        let mut photos: Vec<PhotoItem> = (0..2000)
            .map(|i| make_disk_photo_item(r"D:\Pictures\EarlierFolder", &format!("a_{:04}.jpg", i)))
            .collect();
        for i in 0..100 {
            photos.push(make_disk_photo_item(
                r"D:\Pictures\TargetFolder\Sub",
                &format!("target_{:03}.jpg", i),
            ));
        }

        let mut sel_cursor = 0;
        let mut lib_cursor = 0;
        let more = cache.trickle_background_thumbnails(
            &photos,
            Some(r"D:\Pictures\TargetFolder"),
            &mut sel_cursor,
            &mut lib_cursor,
        );

        assert!(more, "must signal more warming work remains");
        let prog = cache.progress();
        assert_eq!(
            prog.selected_folder_pending, 16,
            "first tick must skip past 2,000 unrelated items and immediately enqueue TargetFolder batch"
        );
        assert_eq!(prog.background_pending, 0);

        let mut q = cache.queue.0.lock().unwrap();
        let first = q.pop_next().unwrap();
        assert_eq!(first.priority, LoadPriority::SelectedFolder);
        assert!(first.key.photo_key.contains("TargetFolder"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_selected_folder_retains_whole_library_background_warming() {
        let (mut cache, dir) = paused_cache_with_dir("no_sel");
        let photos = vec![
            make_disk_photo_item(r"D:\Pictures\A", "a.jpg"),
            make_disk_photo_item(r"D:\Pictures\B", "b.jpg"),
            make_disk_photo_item(r"D:\Pictures\C", "c.jpg"),
        ];

        let mut sel_cursor = 0;
        let mut lib_cursor = 0;
        cache.trickle_background_thumbnails(&photos, None, &mut sel_cursor, &mut lib_cursor);

        let q = cache.queue.0.lock().unwrap();
        let (vis, sel, near, bg, _) = q.counts();
        assert_eq!(vis, 0);
        assert_eq!(sel, 0);
        assert_eq!(near, 0);
        assert_eq!(bg, 3);
        assert_eq!(lib_cursor, 3);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn large_selected_folder_of_1800_images_remains_bounded_and_never_blocks_visible() {
        let (mut cache, dir) = paused_cache_with_dir("large_1800");
        let photos: Vec<PhotoItem> = (0..1800)
            .map(|i| make_disk_photo_item(r"D:\Pictures\HugeTrip", &format!("img_{:04}.jpg", i)))
            .collect();

        let mut sel_cursor = 0;
        let mut lib_cursor = 0;
        // Simulate 50 UI frames trickling without workers draining the queue.
        for _ in 0..50 {
            cache.trickle_background_thumbnails(
                &photos,
                Some(r"D:\Pictures\HugeTrip"),
                &mut sel_cursor,
                &mut lib_cursor,
            );
        }

        let prog = cache.progress();
        assert!(
            prog.selected_folder_pending > 0 && prog.selected_folder_pending <= MAX_SELECTED_FOLDER_QUEUE,
            "selected folder queue must remain strictly bounded (got {})",
            prog.selected_folder_pending
        );
        assert_eq!(prog.background_pending, 0);
        assert!(
            sel_cursor < 1800,
            "must not enqueue all 1,800 images at once"
        );

        // Requesting a visible photo still jumps immediately to the front of the queue!
        let _ = cache.request_photo(
            &photos[1799],
            ImageTier::Thumbnail,
            0,
            LoadPriority::Visible,
        );
        let mut q = cache.queue.0.lock().unwrap();
        let first = q.pop_next().unwrap();
        assert_eq!(first.priority, LoadPriority::Visible);
        assert!(first.key.photo_key.ends_with("img_1799.jpg"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cached_thumbnails_use_fast_lane_even_when_generation_pool_is_blocked() {
        let dir = std::env::temp_dir().join(format!(
            "piccraft_fastlane_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // Create a real small PNG source image on disk and pre-warm its thumbnail into DiskCache.
        let src_path = dir.join("already_cached.png");
        let img = image::RgbaImage::from_fn(400, 300, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, 128, 255])
        });
        img.save(&src_path).unwrap();
        let meta = std::fs::metadata(&src_path).unwrap();
        let modified_secs = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        let photo = PhotoItem {
            key: src_path.to_string_lossy().to_string(),
            source: PhotoSource::Disk(src_path.clone()),
            filename: "already_cached.png".to_string(),
            folder_key: dir.to_string_lossy().to_string(),
            folder_name: "cache_test".to_string(),
            file_size: meta.len(),
            modified_secs,
            format_label: "PNG".to_string(),
            dimensions: Some((400, 300)),
        };

        let cache_dir = dir.join("thumb_cache");
        let cfg = CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir.clone()),
            thumb_max_edge: 320,
            preview_max_edge: 2048,
            max_source_pixels: crate::disk_cache::MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: crate::disk_cache::MAX_SAFE_DECODE_BYTES,
        };
        {
            let prewarm = DiskCache::new(cfg.clone());
            let desc = PhotoDescriptor::from_item(&photo);
            prewarm
                .load_or_generate(&desc, ImageTier::Thumbnail, 0, false)
                .unwrap();
        }

        // Create an ImageCache with 2 fast-lane workers and 0 generation workers
        // (simulating all generation workers fully occupied by slow original decodes).
        let mut cache = ImageCache::with_worker_pools(cfg, 2, 0, None);
        assert!(
            cache
                .disk_cache
                .is_likely_disk_hit(&PhotoDescriptor::from_item(&photo), ImageTier::Thumbnail),
            "startup cache scan must recognize pre-cached thumbnail in O(1) memory"
        );

        let _ = cache.request_photo(&photo, ImageTier::Thumbnail, 0, LoadPriority::Visible);
        assert_eq!(
            cache.queue.0.lock().unwrap().counts().0,
            0,
            "cached thumbnail must not be placed in the busy generation queue"
        );

        // Wait briefly for the fast-lane worker to decode and return the cached thumbnail.
        let res = cache
            .res_rx
            .recv_timeout(std::time::Duration::from_secs(3))
            .expect("fast-lane worker must decode cached thumbnail even with 0 generation workers");
        assert!(res.error.is_none());
        assert!(res.image.is_some(), "cached thumbnail pixels must be returned");
        assert!(
            cache.disk_cache.disk_hits.load(Ordering::Relaxed) >= 1,
            "must register as a disk cache hit"
        );
        assert_eq!(
            cache.disk_cache.source_decodes.load(Ordering::Relaxed),
            0,
            "must never re-decode the original source file on a cache hit"
        );

        drop(cache);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn viewer_preview_jumps_ahead_of_thumbnails_and_uses_interactive_fast_lane() {
        // 1. PriorityWorkQueue places Visible Previews at the front ahead of queued Visible thumbnails.
        let mut q = PriorityWorkQueue::new();
        let t1 = dummy_job_in_folder(r"D:\P", "thumb_1.jpg", ImageTier::Thumbnail, LoadPriority::Visible, true);
        let t2 = dummy_job_in_folder(r"D:\P", "thumb_2.jpg", ImageTier::Thumbnail, LoadPriority::Visible, true);
        let pv = dummy_job_in_folder(r"D:\P", "hero_preview.jpg", ImageTier::Preview, LoadPriority::Visible, true);
        assert!(q.enqueue(t1));
        assert!(q.enqueue(t2));
        assert!(q.enqueue(pv));
        assert!(q.pop_next().unwrap().key.photo_key.ends_with("hero_preview.jpg"));
        assert!(q.pop_next().unwrap().key.photo_key.ends_with("thumb_1.jpg"));
        assert!(q.pop_next().unwrap().key.photo_key.ends_with("thumb_2.jpg"));

        // 2. Uncached Visible Preview routes to the interactive fast lane even when 0 generation
        //    workers are free (all background workers occupied).
        let dir = std::env::temp_dir().join(format!("piccraft_hero_fast_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache_dir = dir.join("cache");
        let img_path = dir.join("hero.png");
        std::fs::create_dir_all(&dir).unwrap();
        image::RgbaImage::from_pixel(300, 200, image::Rgba([60, 120, 200, 255]))
            .save(&img_path)
            .unwrap();
        let photo = PhotoItem {
            key: img_path.to_string_lossy().to_string(),
            source: crate::model::PhotoSource::Disk(img_path.clone()),
            filename: "hero.png".into(),
            folder_key: dir.to_string_lossy().to_string(),
            folder_name: "hero".into(),
            file_size: std::fs::metadata(&img_path).unwrap().len(),
            modified_secs: 1_700_000_000,
            format_label: "PNG".into(),
            dimensions: Some((300, 200)),
        };
        let cfg = CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir),
            thumb_max_edge: 320,
            preview_max_edge: 2048,
            max_source_pixels: crate::disk_cache::MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: crate::disk_cache::MAX_SAFE_DECODE_BYTES,
        };
        let mut cache = ImageCache::with_worker_pools(cfg, 2, 0, None);
        let _ = cache.request_photo(&photo, ImageTier::Preview, 0, LoadPriority::Visible);
        assert_eq!(
            cache.queue.0.lock().unwrap().counts().0,
            0,
            "interactive viewer preview must not wait behind background generation workers"
        );
        let res = cache
            .res_rx
            .recv_timeout(std::time::Duration::from_secs(3))
            .expect("interactive fast-lane worker must generate viewer preview immediately");
        assert!(res.error.is_none());
        assert!(res.image.is_some());

        drop(cache);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn interaction_mode_pauses_background_warming_and_resumes_after_idle_delay() {
        let (mut cache, dir) = paused_cache_with_dir("interact_pause");
        let mut cfg = InteractionThrottleConfig::default();
        cfg.idle_resume_delay = Duration::from_millis(200);
        cfg.paused_bg_workers = 0;
        cfg.resumed_notice_duration = Duration::from_secs(2);
        cache.set_throttle_config(cfg);

        // Create real disk photos and pre-cache one of them to verify existing cache files stay intact.
        let mut photos = Vec::new();
        for i in 0..8 {
            let p = dir.join(format!("img_{}.png", i));
            image::RgbaImage::from_pixel(64, 48, image::Rgba([40 + i as u8 * 10, 90, 140, 255]))
                .save(&p)
                .unwrap();
            photos.push(PhotoItem {
                key: p.to_string_lossy().to_string(),
                source: PhotoSource::Disk(p.clone()),
                filename: format!("img_{}.png", i),
                folder_key: dir.to_string_lossy().to_string(),
                folder_name: "interact_pause".into(),
                file_size: std::fs::metadata(&p).unwrap().len(),
                modified_secs: 1_733_000_000,
                format_label: "PNG".into(),
                dimensions: Some((64, 48)),
            });
        }
        // Pre-cache photo 0 on disk and verify its cached artifact exists.
        let desc0 = PhotoDescriptor::from_item(&photos[0]);
        cache
            .disk_cache
            .load_or_generate(&desc0, ImageTier::Thumbnail, 0, false)
            .unwrap();
        let (_, thumb0_path, _) = cache
            .disk_cache
            .artifact_path_for(&desc0, ImageTier::Thumbnail)
            .unwrap();
        assert!(thumb0_path.is_file());
        cache.recalculate_remaining(&photos, None);
        assert_eq!(cache.progress().remaining_total, 7);

        let mut sel_cur = 0;
        let mut bg_cur = 0;
        // Before interaction, background warming schedules jobs normally.
        assert!(cache.trickle_background_thumbnails_fast(
            &photos,
            &[],
            None,
            &mut sel_cur,
            &mut bg_cur
        ));
        let queued_before = cache.queue.0.lock().unwrap().counts().3;
        assert!(queued_before > 0);

        // User interacts -> immediately pauses background workers & stops new warming!
        let t0 = Instant::now();
        cache.notify_user_interaction(t0);
        assert!(cache.is_background_paused());
        assert_eq!(
            cache.caching_activity_state(),
            CachingActivityState::PausedForInteraction
        );
        // Background pool must NOT pop background jobs while paused.
        assert!(
            cache
                .queue
                .0
                .lock()
                .unwrap()
                .pop_next_for_pool(true)
                .is_none(),
            "background pool must yield immediately while paused for interaction"
        );
        // Visible job STILL pops even while background warming is paused!
        cache
            .queue
            .0
            .lock()
            .unwrap()
            .enqueue(dummy_job("vis_override.jpg", LoadPriority::Visible, true));
        assert!(
            cache
                .queue
                .0
                .lock()
                .unwrap()
                .pop_next_for_pool(true)
                .is_some(),
            "visible requests must never be blocked by background pause"
        );
        // Trickle warming must schedule 0 new jobs while paused.
        let bg_cur_before = bg_cur;
        assert!(!cache.trickle_background_thumbnails_fast(
            &photos,
            &[],
            None,
            &mut sel_cur,
            &mut bg_cur
        ));
        assert_eq!(bg_cur, bg_cur_before);

        // Still paused before idle_resume_delay elapses.
        assert!(!cache.update_interaction_state(t0 + Duration::from_millis(100)));
        assert!(cache.is_background_paused());

        // After idle_resume_delay, resumes automatically and surfaces ResumedNotice!
        assert!(cache.update_interaction_state(t0 + Duration::from_millis(250)));
        assert!(!cache.is_background_paused());
        assert_eq!(
            cache.caching_activity_state(),
            CachingActivityState::ResumedNotice
        );
        assert!(
            cache
                .queue
                .0
                .lock()
                .unwrap()
                .pop_next_for_pool(true)
                .is_some(),
            "background pool must resume popping queued jobs once idle"
        );
        // Previously cached disk artifact must remain completely intact.
        assert!(thumb0_path.is_file());
        assert_eq!(cache.instrumentation().pause_count, 1);
        assert_eq!(cache.instrumentation().resume_count, 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn active_selection_bypasses_background_work_and_cancels_stale_requests() {
        let dir = std::env::temp_dir().join(format!("piccraft_active_sel_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache_dir = dir.join("cache");
        std::fs::create_dir_all(&dir).unwrap();

        let make_real_photo = |name: &str, rgb: [u8; 4]| {
            let p = dir.join(name);
            image::RgbaImage::from_pixel(240, 180, image::Rgba(rgb))
                .save(&p)
                .unwrap();
            PhotoItem {
                key: p.to_string_lossy().to_string(),
                source: PhotoSource::Disk(p.clone()),
                filename: name.to_string(),
                folder_key: dir.to_string_lossy().to_string(),
                folder_name: "active_sel".into(),
                file_size: std::fs::metadata(&p).unwrap().len(),
                modified_secs: 1_733_000_000,
                format_label: "PNG".into(),
                dimensions: Some((240, 180)),
            }
        };

        let photo_a = make_real_photo("a.png", [200, 60, 60, 255]);
        let photo_b = make_real_photo("b.png", [60, 200, 60, 255]);

        // 1. Deterministic stale cancellation check with 0 fast workers first.
        let (mut paused_cache, pdir) = paused_cache_with_dir("stale_cancel");
        paused_cache.set_active_photo_focus(Some(&photo_a.key));
        let _ = paused_cache.request_photo(&photo_a, ImageTier::Preview, 0, LoadPriority::Visible);
        assert_eq!(paused_cache.instrumentation().interactive_queue_depth, 1);

        // User switches selection to photo B before photo A started -> photo A is cancelled!
        paused_cache.set_active_photo_focus(Some(&photo_b.key));
        assert_eq!(paused_cache.instrumentation().stale_interactive_cancelled, 1);
        assert_eq!(paused_cache.instrumentation().interactive_queue_depth, 0);

        let _ = paused_cache.request_photo(&photo_b, ImageTier::Preview, 0, LoadPriority::Visible);
        assert_eq!(paused_cache.instrumentation().interactive_queue_depth, 1);
        let _ = std::fs::remove_dir_all(&pdir);

        // 2. End-to-end latency check: active selected uncached thumbnail AND preview complete
        //    on the exclusive fast lane even when 0 background workers are running!
        let cfg = CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir),
            thumb_max_edge: 320,
            preview_max_edge: 2048,
            max_source_pixels: crate::disk_cache::MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: crate::disk_cache::MAX_SAFE_DECODE_BYTES,
        };
        let mut live_cache = ImageCache::with_worker_pools(cfg, 2, 0, None);
        live_cache.notify_user_interaction(Instant::now());
        live_cache.set_active_photo_focus(Some(&photo_b.key));

        let started = Instant::now();
        let _ = live_cache.request_photo(&photo_b, ImageTier::Thumbnail, 0, LoadPriority::Visible);
        let _ = live_cache.request_photo(&photo_b, ImageTier::Preview, 0, LoadPriority::Visible);
        assert_eq!(
            live_cache.instrumentation().bg_queue_depth,
            0,
            "active selected thumbnail and viewer preview must bypass the background queue"
        );

        let mut got_thumb = false;
        let mut got_preview = false;
        while !(got_thumb && got_preview) {
            let res = live_cache
                .res_rx
                .recv_timeout(Duration::from_secs(2))
                .expect("active selection must complete promptly on interactive lane");
            assert!(res.error.is_none());
            assert_eq!(res.key.photo_key, photo_b.key);
            if res.key.tier == ImageTier::Thumbnail {
                got_thumb = true;
            } else if res.key.tier == ImageTier::Preview {
                got_preview = true;
            }
        }
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "active thumbnail and viewer preview must complete within interactive target"
        );

        drop(live_cache);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn thumbnails_scrolled_past_give_way_to_the_ones_on_screen() {
        let (mut cache, dir) = paused_cache_with_dir("scrolled_past");
        let photos: Vec<PhotoItem> =
            (0..40).map(|i| make_disk_photo_item("folder", &format!("{i}.jpg"))).collect();
        let ctx = egui::Context::default();
        let show = |cache: &mut ImageCache, range: std::ops::Range<usize>| {
            for p in &photos[range] {
                let _ = cache.request_photo(p, ImageTier::Thumbnail, 0, LoadPriority::Visible);
            }
        };
        show(&mut cache, 0..10);
        cache.poll(&ctx);
        show(&mut cache, 5..15);
        cache.prefetch_photo(&photos[15], ImageTier::Thumbnail, LoadPriority::Nearby);
        cache.poll(&ctx);

        // None are on disk yet, so the five scrolled past are still prepared, after the rest.
        let mut q = cache.queue.0.lock().unwrap();
        assert_eq!(q.counts(), (10, 0, 1, 5, 0));
        let next = q.pop_next().unwrap();
        assert!(next.need_pixels && next.photo.key.ends_with("5.jpg"));
        drop(q);

        // Scrolling back asks for them again, and a frame without thumbnails drops nothing.
        show(&mut cache, 0..10);
        cache.poll(&ctx);
        cache.poll(&ctx);
        let first = cache.make_key(&photos[0], ImageTier::Thumbnail, 0);
        assert_eq!(cache.pending.get(&first), Some(&LoadPriority::Visible));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn oldest_thumbnails_are_dropped_but_never_those_on_screen() {
        let ctx = egui::Context::default();
        let fill = || -> HashMap<TextureKey, CachedTexture> {
            (1..=10u64)
                .map(|i| {
                    let key = TextureKey {
                        photo_key: format!("{i}"),
                        file_size: 1,
                        modified_secs: 1,
                        tier: ImageTier::Thumbnail,
                        max_edge: 320,
                        rotation_steps: 0,
                    };
                    let img = ColorImage::new([1, 1], egui::Color32::WHITE);
                    let handle = ctx.load_texture(format!("{i}"), img, TextureOptions::LINEAR);
                    (key, CachedTexture { handle, last_used: i })
                })
                .collect()
        };
        let left = |t: &HashMap<TextureKey, CachedTexture>| {
            let mut v: Vec<u64> = t.values().map(|t| t.last_used).collect();
            v.sort();
            v
        };
        let mut t = fill();
        evict_oldest(&mut t, ImageTier::Thumbnail, 4, 8);
        assert_eq!(left(&t), vec![7, 8, 9, 10]);
        let mut t = fill();
        evict_oldest(&mut t, ImageTier::Thumbnail, 4, 3);
        assert_eq!(left(&t), vec![4, 5, 6, 7, 8, 9, 10]);
        let mut t = fill();
        evict_oldest(&mut t, ImageTier::Thumbnail, 10, 10);
        assert_eq!(t.len(), 10);
        // Full-size photos have their own limit, and leave the thumbnails alone.
        let full = |t: HashMap<TextureKey, CachedTexture>| t.into_iter().map(|(k, v)| (TextureKey { tier: ImageTier::Original, ..k }, v));
        t.extend(full(fill()));
        evict_oldest(&mut t, ImageTier::Original, MAX_GPU_ORIGINAL_TEXTURES, 10);
        let count = |tier| t.keys().filter(|k| k.tier == tier).count();
        assert_eq!((count(ImageTier::Thumbnail), count(ImageTier::Original)), (10, MAX_GPU_ORIGINAL_TEXTURES));
        // All of those being compared stay, however many.
        let mut t: HashMap<_, _> = full(fill()).collect();
        evict_oldest(&mut t, ImageTier::Original, MAX_GPU_ORIGINAL_TEXTURES, 6);
        assert_eq!(left(&t), vec![7, 8, 9, 10]);
    }

    #[test]
    fn stale_in_flight_preview_and_upload_budget_respect_interaction_mode() {
        let dir = std::env::temp_dir().join(format!("piccraft_upload_cap_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let disk_cache = Arc::new(DiskCache::new(CacheConfig::in_memory_only(2048)));
        let fast_queue = Arc::new((Mutex::new(PriorityWorkQueue::new()), Condvar::new()));
        let queue = Arc::new((Mutex::new(PriorityWorkQueue::new()), Condvar::new()));
        let (tx, res_rx) = mpsc::channel();
        let mut cfg = InteractionThrottleConfig::default();
        cfg.interactive_uploads_per_frame = 2;
        cfg.normal_uploads_per_frame = 10;

        let mut cache = ImageCache {
            disk_cache,
            fast_queue,
            fast_workers: Vec::new(),
            queue,
            workers: Vec::new(),
            res_rx,
            textures: HashMap::new(),
            stand_ins: StandIns::default(),
            user_rotation: HashMap::new(),
            failed: HashMap::new(),
            failed_thumb_photos: HashSet::new(),
            pending: HashMap::new(),
            on_screen: OnScreen::default(),
            lru_clock: 0,
            ready_total: 0,
            remaining_total: 0,
            remaining_selected: 0,
            session_thumbs_completed: 0,
            prep_session_was_idle: true,
            active_selected_folder: None,
            active_selected_folder_canon: None,
            indexed_photos: Vec::new(),
            hidden_indexed_photos: Vec::new(),
            recent_thumb_completions: VecDeque::new(),
            gen_burst_started: None,
            last_observed_backfill_completed: 0,
            discovered_dims: HashMap::new(),
            discovered_embedded_keywords: Vec::new(),
            discovered_imported_people: Vec::new(),
            date_taken_cache: HashMap::new(),
            camera_cache: HashMap::new(),
            details_cache: HashMap::new(),
            meta_tx: None,
            meta_rx: None,
            people_backfill_rx: None,
            details_check_tx: None,
            file_store: Default::default(),
            details_check_rx: None,
            discovered_file_captions: Vec::new(),
            people_backfill_pause: Arc::new(AtomicBool::new(false)),
            people_backfill_cancel: Arc::new(AtomicBool::new(false)),
            people_backfill_active: Arc::new(AtomicBool::new(false)),
            people_backfill_remaining: Arc::new(AtomicUsize::new(0)),
            people_backfill_session_completed: Arc::new(AtomicUsize::new(0)),
            metadata_scans_completed: Arc::new(AtomicUsize::new(0)),
            repaint_ctx: None,
            throttle_config: cfg,
            manual_pause: Arc::new(AtomicBool::new(false)),
            bg_paused: false,
            paused_with_remaining_work: false,
            paused_display_snapshot: None,
            in_flight_finished_while_paused: 0,
            skipped_photos_count: 0,
            last_interaction_at: None,
            resumed_notice_until: None,
            active_photo_key: None,
            active_selection_epoch: 0,
            active_selection_started_at: None,
            instrumentation: CacheInstrumentation::default(),
            last_frame_drain_ms: 0.0,
            last_frame_gpu_upload_ms: 0.0,
            last_frame_upload_pixels: 0,
            completed_waiting_upload: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        };

        // Select photo A (epoch 1), then switch to photo B (epoch 2).
        cache.set_active_photo_focus(Some("photo_a.jpg"));
        let stale_epoch = cache.active_selection_epoch;
        cache.set_active_photo_focus(Some("photo_b.jpg"));
        let current_epoch = cache.active_selection_epoch;
        cache.notify_user_interaction(Instant::now());

        // Inject 1 stale preview result from epoch 1 + 5 normal thumbnail results.
        let dummy_img = || ColorImage::new([4, 4], egui::Color32::WHITE);
        let _ = tx.send(WorkResult {
            key: TextureKey {
                photo_key: "photo_a.jpg".into(),
                file_size: 100,
                modified_secs: 1000,
                tier: ImageTier::Preview,
                max_edge: 2048,
                rotation_steps: 0,
            },
            folder_key: "folder".into(),
            image: Some(dummy_img()),
            original_dims: Some((4, 4)),
            error: None,
            need_pixels: true,
            newly_cached_thumb: false,
            embedded_keywords: None,
            imported_people: None,
            file_caption: None,
            request_epoch: Some(stale_epoch),
        });
        for i in 0..5 {
            let _ = tx.send(WorkResult {
                key: TextureKey {
                    photo_key: if i == 0 {
                        "photo_b.jpg".into()
                    } else {
                        format!("thumb_{}.jpg", i)
                    },
                    file_size: 100,
                    modified_secs: 1000,
                    tier: if i == 0 {
                        ImageTier::Preview
                    } else {
                        ImageTier::Thumbnail
                    },
                    max_edge: if i == 0 { 2048 } else { 320 },
                    rotation_steps: 0,
                },
                folder_key: "folder".into(),
                image: Some(dummy_img()),
                original_dims: Some((4, 4)),
                error: None,
                need_pixels: true,
                newly_cached_thumb: false,
                embedded_keywords: None,
                imported_people: None,
                file_caption: None,
                request_epoch: if i == 0 { Some(current_epoch) } else { None },
            });
        }

        let ctx = egui::Context::default();
        assert!(cache.poll(&ctx));
        let inst = cache.instrumentation();
        assert_eq!(
            inst.stale_interactive_dropped, 1,
            "stale in-flight preview from older selection must be dropped without overwriting newest selection"
        );
        assert_eq!(
            inst.last_frame_uploads, 2,
            "interactive upload budget must cap per-frame uploads during user interaction"
        );
        assert!(
            inst.last_selection_to_preview_ms.is_some(),
            "active selection preview latency must be recorded"
        );
        assert!(
            !cache
                .textures
                .keys()
                .any(|k| k.photo_key == "photo_a.jpg" && k.tier == ImageTier::Preview),
            "stale preview must not enter GPU texture cache"
        );
        assert!(
            cache
                .textures
                .keys()
                .any(|k| k.photo_key == "photo_b.jpg" && k.tier == ImageTier::Preview),
            "newest selection preview must upload immediately"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn paused_counters_stay_stable_while_in_flight_finishes_and_update_atomically_on_resume() {
        let disk_cache = Arc::new(DiskCache::new(CacheConfig::in_memory_only(2048)));
        let fast_queue = Arc::new((Mutex::new(PriorityWorkQueue::new()), Condvar::new()));
        let queue = Arc::new((Mutex::new(PriorityWorkQueue::new()), Condvar::new()));
        let (tx, res_rx) = mpsc::channel();
        let mut cfg = InteractionThrottleConfig::default();
        cfg.idle_resume_delay = Duration::from_millis(150);

        let mut cache = ImageCache {
            disk_cache,
            fast_queue,
            fast_workers: Vec::new(),
            queue,
            workers: Vec::new(),
            res_rx,
            textures: HashMap::new(),
            stand_ins: StandIns::default(),
            user_rotation: HashMap::new(),
            failed: HashMap::new(),
            failed_thumb_photos: HashSet::new(),
            pending: HashMap::new(),
            on_screen: OnScreen::default(),
            lru_clock: 0,
            ready_total: 100,
            remaining_total: 500,
            remaining_selected: 50,
            session_thumbs_completed: 0,
            prep_session_was_idle: false,
            active_selected_folder: Some(r"D:\Pictures\Trip".into()),
            active_selected_folder_canon: Some(canonical_folder_key(r"D:\Pictures\Trip")),
            indexed_photos: Vec::new(),
            hidden_indexed_photos: Vec::new(),
            recent_thumb_completions: VecDeque::new(),
            gen_burst_started: None,
            last_observed_backfill_completed: 0,
            discovered_dims: HashMap::new(),
            discovered_embedded_keywords: Vec::new(),
            discovered_imported_people: Vec::new(),
            date_taken_cache: HashMap::new(),
            camera_cache: HashMap::new(),
            details_cache: HashMap::new(),
            meta_tx: None,
            meta_rx: None,
            people_backfill_rx: None,
            details_check_tx: None,
            file_store: Default::default(),
            details_check_rx: None,
            discovered_file_captions: Vec::new(),
            people_backfill_pause: Arc::new(AtomicBool::new(false)),
            people_backfill_cancel: Arc::new(AtomicBool::new(false)),
            people_backfill_active: Arc::new(AtomicBool::new(false)),
            people_backfill_remaining: Arc::new(AtomicUsize::new(0)),
            people_backfill_session_completed: Arc::new(AtomicUsize::new(0)),
            metadata_scans_completed: Arc::new(AtomicUsize::new(12)),
            repaint_ctx: None,
            throttle_config: cfg,
            manual_pause: Arc::new(AtomicBool::new(false)),
            bg_paused: false,
            paused_with_remaining_work: false,
            paused_display_snapshot: None,
            in_flight_finished_while_paused: 0,
            skipped_photos_count: 8,
            last_interaction_at: None,
            resumed_notice_until: None,
            active_photo_key: None,
            active_selection_epoch: 0,
            active_selection_started_at: None,
            instrumentation: CacheInstrumentation::default(),
            last_frame_drain_ms: 0.0,
            last_frame_gpu_upload_ms: 0.0,
            last_frame_upload_pixels: 0,
            completed_waiting_upload: Arc::new(AtomicUsize::new(0)),
        };

        // 1. User interacts -> pauses caching, pauses people backfill, freezes paused display snapshot.
        let t0 = Instant::now();
        cache.notify_user_interaction(t0);
        assert!(cache.is_background_paused());
        assert!(cache.people_backfill_pause.load(Ordering::Relaxed));
        let p_start = cache.progress();
        assert_eq!(p_start.remaining_total, 500);
        assert_eq!(p_start.remaining_selected, 50);
        assert_eq!(p_start.completed, 100);
        assert_eq!(p_start.skipped, 8);
        assert_eq!(p_start.metadata_scans, 12);

        // 2. Simulate 2 already-running in-flight background thumbnails finishing while paused!
        for i in 0..2 {
            let _ = tx.send(WorkResult {
                key: TextureKey {
                    photo_key: format!(r"D:\Pictures\Trip\img_{}.jpg", i),
                    file_size: 100,
                    modified_secs: 1000,
                    tier: ImageTier::Thumbnail,
                    max_edge: 320,
                    rotation_steps: 0,
                },
                folder_key: r"D:\Pictures\Trip".into(),
                image: None,
                original_dims: Some((1600, 1200)),
                error: None,
                need_pixels: false,
                newly_cached_thumb: true,
                embedded_keywords: None,
                imported_people: None,
                file_caption: None,
                request_epoch: None,
            });
        }
        let ctx = egui::Context::default();
        assert!(cache.poll(&ctx));

        // Paused display counters MUST remain rock-steady while in-flight completions are tracked separately!
        let p_mid = cache.progress();
        assert_eq!(p_mid.activity_state, CachingActivityState::PausedForInteraction);
        assert_eq!(p_mid.remaining_total, 500, "paused remaining_total must not silently tick down");
        assert_eq!(p_mid.remaining_selected, 50, "paused remaining_selected must not silently tick down");
        assert_eq!(p_mid.completed, 100, "paused completed count stays frozen until atomic resume");
        assert_eq!(p_mid.in_flight_finished_while_paused, 2);

        // 3. Once idle delay elapses and caching resumes, all counters update atomically & accurately!
        assert!(cache.update_interaction_state(t0 + Duration::from_millis(200)));
        assert!(!cache.is_background_paused());
        assert!(!cache.people_backfill_pause.load(Ordering::Relaxed));
        let p_resumed = cache.progress();
        assert_eq!(p_resumed.remaining_total, 498);
        assert_eq!(p_resumed.remaining_selected, 48);
        assert_eq!(p_resumed.completed, 102);
        assert_eq!(p_resumed.in_flight_finished_while_paused, 0);
    }

    #[test]
    fn manual_pause_stays_paused_past_idle_delay_and_blocks_new_bg_scheduling() {
        let cfg = InteractionThrottleConfig {
            idle_resume_delay: Duration::from_millis(50),
            paused_bg_workers: 0,
            idle_bg_workers: 2,
            ..InteractionThrottleConfig::default()
        };
        let disk_cache = Arc::new(DiskCache::new(CacheConfig::in_memory_only(2048)));
        let fast_queue = Arc::new((Mutex::new(PriorityWorkQueue::new()), Condvar::new()));
        let queue = Arc::new((Mutex::new(PriorityWorkQueue::new()), Condvar::new()));
        let (_tx, res_rx) = mpsc::channel::<WorkResult>();

        let mut cache = ImageCache {
            disk_cache,
            fast_queue,
            fast_workers: Vec::new(),
            queue,
            workers: Vec::new(),
            res_rx,
            textures: HashMap::new(),
            stand_ins: StandIns::default(),
            user_rotation: HashMap::new(),
            failed: HashMap::new(),
            failed_thumb_photos: HashSet::new(),
            pending: HashMap::new(),
            on_screen: OnScreen::default(),
            lru_clock: 0,
            ready_total: 25,
            remaining_total: 400,
            remaining_selected: 40,
            session_thumbs_completed: 0,
            prep_session_was_idle: false,
            active_selected_folder: None,
            active_selected_folder_canon: None,
            indexed_photos: Vec::new(),
            hidden_indexed_photos: Vec::new(),
            recent_thumb_completions: VecDeque::new(),
            gen_burst_started: None,
            last_observed_backfill_completed: 0,
            discovered_dims: HashMap::new(),
            discovered_embedded_keywords: Vec::new(),
            discovered_imported_people: Vec::new(),
            date_taken_cache: HashMap::new(),
            camera_cache: HashMap::new(),
            details_cache: HashMap::new(),
            meta_tx: None,
            meta_rx: None,
            people_backfill_rx: None,
            details_check_tx: None,
            file_store: Default::default(),
            details_check_rx: None,
            discovered_file_captions: Vec::new(),
            people_backfill_pause: Arc::new(AtomicBool::new(false)),
            people_backfill_cancel: Arc::new(AtomicBool::new(false)),
            people_backfill_active: Arc::new(AtomicBool::new(false)),
            people_backfill_remaining: Arc::new(AtomicUsize::new(0)),
            people_backfill_session_completed: Arc::new(AtomicUsize::new(0)),
            metadata_scans_completed: Arc::new(AtomicUsize::new(0)),
            repaint_ctx: None,
            throttle_config: cfg,
            manual_pause: Arc::new(AtomicBool::new(false)),
            bg_paused: false,
            paused_with_remaining_work: false,
            paused_display_snapshot: None,
            in_flight_finished_while_paused: 0,
            skipped_photos_count: 0,
            last_interaction_at: None,
            resumed_notice_until: None,
            active_photo_key: None,
            active_selection_epoch: 0,
            active_selection_started_at: None,
            instrumentation: CacheInstrumentation::default(),
            last_frame_drain_ms: 0.0,
            last_frame_gpu_upload_ms: 0.0,
            last_frame_upload_pixels: 0,
            completed_waiting_upload: Arc::new(AtomicUsize::new(0)),
        };

        // Click Pause Caching -> stays manually paused even long after idle_resume_delay!
        let t0 = Instant::now();
        cache.set_manual_pause(true);
        assert!(cache.is_manually_paused());
        assert!(cache.is_background_paused());
        assert!(cache.people_backfill_pause.load(Ordering::Relaxed));
        assert_eq!(cache.time_until_resume(t0), None);
        assert_eq!(
            cache.progress().activity_state,
            CachingActivityState::PausedManually
        );
        assert!(cache.progress().is_manually_paused);

        // Passing idle_resume_delay must NOT auto-resume a manual pause.
        assert!(!cache.update_interaction_state(t0 + Duration::from_secs(60)));
        assert!(cache.is_manually_paused());
        assert!(cache.is_background_paused());

        // Background prefetch must NOT schedule new jobs while manually paused.
        let sample_photo = PhotoItem {
            key: r"D:\Pictures\A\img.jpg".into(),
            source: crate::model::PhotoSource::Disk(std::path::PathBuf::from(
                r"D:\Pictures\A\img.jpg",
            )),
            filename: "img.jpg".into(),
            folder_key: r"D:\Pictures\A".into(),
            folder_name: "A".into(),
            file_size: 1024,
            modified_secs: 1000,
            format_label: "JPG".into(),
            dimensions: None,
        };
        cache.prefetch_photo(&sample_photo, ImageTier::Thumbnail, LoadPriority::Background);
        assert!(
            cache.pending.is_empty(),
            "manual pause must never schedule new background warming jobs"
        );

        // Explicit Resume Caching clears manual pause and wakes background workers.
        cache.set_manual_pause(false);
        assert!(!cache.is_manually_paused());
        assert!(!cache.is_background_paused());
        assert!(!cache.people_backfill_pause.load(Ordering::Relaxed));
        assert_eq!(
            cache.progress().activity_state,
            CachingActivityState::ResumedNotice
        );
    }

    #[test]
    fn sticky_manual_pause_survives_seconds_interactions_folder_changes_and_worker_completions() {
        let cfg = InteractionThrottleConfig {
            idle_resume_delay: Duration::from_millis(40),
            paused_bg_workers: 0,
            idle_bg_workers: 2,
            ..InteractionThrottleConfig::default()
        };
        let disk_cache = Arc::new(DiskCache::new(CacheConfig::in_memory_only(2048)));
        let manual_pause = Arc::new(AtomicBool::new(false));
        let fast_queue = Arc::new((Mutex::new(PriorityWorkQueue::new()), Condvar::new()));
        let queue = Arc::new((
            Mutex::new(PriorityWorkQueue::new_with_manual_pause(Arc::clone(
                &manual_pause,
            ))),
            Condvar::new(),
        ));
        let (tx, res_rx) = mpsc::channel::<WorkResult>();

        let mut cache = ImageCache {
            disk_cache,
            fast_queue,
            fast_workers: Vec::new(),
            queue: Arc::clone(&queue),
            workers: Vec::new(),
            res_rx,
            textures: HashMap::new(),
            stand_ins: StandIns::default(),
            user_rotation: HashMap::new(),
            failed: HashMap::new(),
            failed_thumb_photos: HashSet::new(),
            pending: HashMap::new(),
            on_screen: OnScreen::default(),
            lru_clock: 0,
            ready_total: 100,
            remaining_total: 600,
            remaining_selected: 80,
            session_thumbs_completed: 0,
            prep_session_was_idle: false,
            active_selected_folder: Some(r"D:\Pictures\A".into()),
            active_selected_folder_canon: Some(canonical_folder_key(r"D:\Pictures\A")),
            indexed_photos: Vec::new(),
            hidden_indexed_photos: Vec::new(),
            recent_thumb_completions: VecDeque::new(),
            gen_burst_started: None,
            last_observed_backfill_completed: 0,
            discovered_dims: HashMap::new(),
            discovered_embedded_keywords: Vec::new(),
            discovered_imported_people: Vec::new(),
            date_taken_cache: HashMap::new(),
            camera_cache: HashMap::new(),
            details_cache: HashMap::new(),
            meta_tx: None,
            meta_rx: None,
            people_backfill_rx: None,
            details_check_tx: None,
            file_store: Default::default(),
            details_check_rx: None,
            discovered_file_captions: Vec::new(),
            people_backfill_pause: Arc::new(AtomicBool::new(false)),
            people_backfill_cancel: Arc::new(AtomicBool::new(false)),
            people_backfill_active: Arc::new(AtomicBool::new(true)),
            people_backfill_remaining: Arc::new(AtomicUsize::new(250)),
            people_backfill_session_completed: Arc::new(AtomicUsize::new(0)),
            metadata_scans_completed: Arc::new(AtomicUsize::new(0)),
            repaint_ctx: None,
            throttle_config: cfg,
            manual_pause,
            bg_paused: false,
            paused_with_remaining_work: false,
            paused_display_snapshot: None,
            in_flight_finished_while_paused: 0,
            skipped_photos_count: 0,
            last_interaction_at: None,
            resumed_notice_until: None,
            active_photo_key: None,
            active_selection_epoch: 0,
            active_selection_started_at: None,
            instrumentation: CacheInstrumentation::default(),
            last_frame_drain_ms: 0.0,
            last_frame_gpu_upload_ms: 0.0,
            last_frame_upload_pixels: 0,
            completed_waiting_upload: Arc::new(AtomicUsize::new(0)),
        };

        // Enqueue a background job before pausing so we can prove workers won't pop it while manually paused.
        let bg_photo = PhotoItem {
            key: r"D:\Pictures\B\bg_1.jpg".into(),
            source: crate::model::PhotoSource::Disk(std::path::PathBuf::from(
                r"D:\Pictures\B\bg_1.jpg",
            )),
            filename: "bg_1.jpg".into(),
            folder_key: r"D:\Pictures\B".into(),
            folder_name: "B".into(),
            file_size: 2048,
            modified_secs: 1000,
            format_label: "JPG".into(),
            dimensions: None,
        };
        {
            let mut q = queue.0.lock().unwrap();
            q.enqueue(WorkJob {
                key: cache.make_key(&bg_photo, ImageTier::Thumbnail, 0),
                photo: PhotoDescriptor::from_item(&bg_photo),
                priority: LoadPriority::Background,
                need_pixels: false,
                request_epoch: None,
            });
        }

        // Simulate realistic click: pointer-down triggers `notify_user_interaction`, then click triggers `set_manual_pause(true)`.
        let start = Instant::now();
        cache.notify_user_interaction(start);
        assert!(!cache.is_manually_paused());
        cache.set_manual_pause(true);
        assert!(cache.is_manually_paused());
        assert!(cache.is_background_paused());
        assert!(cache.people_backfill_pause.load(Ordering::Relaxed));

        // Prove worker queue refuses to pop background work while manually paused.
        assert!(
            queue.0.lock().unwrap().pop_next_for_pool(true).is_none(),
            "background worker pool must not start any new job while manually paused"
        );

        let ctx = egui::Context::default();
        // Run for 2.2 real seconds (55x longer than the 40ms idle_resume_delay!) while exercising
        // idle timers, scrolling, thumbnail clicks, folder switches, search changes, repaints, and worker completions.
        for step in 0..11 {
            thread::sleep(Duration::from_millis(200));
            let now = Instant::now();
            match step % 5 {
                0 => {
                    // Idle/debounce timer tick
                    assert!(!cache.update_interaction_state(now));
                }
                1 => {
                    // Scrolling & mouse movement
                    cache.notify_user_interaction(now);
                    assert!(!cache.update_interaction_state(now + Duration::from_secs(10)));
                }
                2 => {
                    // Thumbnail click
                    cache.notify_user_interaction(now);
                    cache.set_active_photo_focus(Some(&format!(r"D:\Pictures\A\thumb_{}.jpg", step)));
                }
                3 => {
                    // Folder change
                    cache.set_selected_folder_scope(Some(r"D:\Pictures\B"));
                }
                _ => {
                    // Search change + background worker completing an already-running in-flight job
                    cache.notify_user_interaction(now);
                    let _ = tx.send(WorkResult {
                        key: TextureKey {
                            photo_key: format!(r"D:\Pictures\A\inflight_{}.jpg", step),
                            file_size: 100,
                            modified_secs: 1000,
                            tier: ImageTier::Thumbnail,
                            max_edge: 320,
                            rotation_steps: 0,
                        },
                        folder_key: r"D:\Pictures\A".into(),
                        image: None,
                        original_dims: Some((1200, 800)),
                        error: None,
                        need_pixels: false,
                        newly_cached_thumb: true,
                        embedded_keywords: None,
                        imported_people: None,
                        file_caption: None,
                        request_epoch: None,
                    });
                }
            }

            // Repaint/poll cycle & attempted background scheduling must keep manual pause sticky!
            let _ = cache.poll(&ctx);
            cache.prefetch_photo(&bg_photo, ImageTier::Thumbnail, LoadPriority::Background);
            let mut sel_cur = 0;
            let mut bg_cur = 0;
            assert!(!cache.trickle_background_thumbnails_fast(
                std::slice::from_ref(&bg_photo),
                &[],
                Some(r"D:\Pictures\B"),
                &mut sel_cur,
                &mut bg_cur,
            ));

            assert!(
                cache.is_manually_paused(),
                "manual pause must stay sticky at step {}",
                step
            );
            assert!(cache.is_background_paused());
            assert!(cache.people_backfill_pause.load(Ordering::Relaxed));
            assert!(queue.0.lock().unwrap().pop_next_for_pool(true).is_none());

            let p = cache.progress();
            assert_eq!(p.activity_state, CachingActivityState::PausedManually);
            assert!(p.is_manually_paused);
            assert_eq!(
                p.remaining_total, 600,
                "queued count must stay rock-steady while manually paused"
            );
            assert_eq!(p.completed, 100);
        }

        assert!(start.elapsed() >= Duration::from_secs(2));
        // Two in-flight completions arrived (steps 4 & 9) and were tracked separately!
        assert_eq!(cache.progress().in_flight_finished_while_paused, 2);

        // Explicit Resume Caching clears manual pause, reconciles counts atomically, and allows workers to pop jobs!
        cache.set_manual_pause(false);
        assert!(!cache.is_manually_paused());
        assert!(!cache.is_background_paused());
        assert!(!cache.people_backfill_pause.load(Ordering::Relaxed));
        let p_after = cache.progress();
        assert_eq!(p_after.remaining_total, 598);
        assert_eq!(p_after.completed, 102);
        assert_eq!(p_after.in_flight_finished_while_paused, 0);
        assert!(
            queue.0.lock().unwrap().pop_next_for_pool(true).is_some(),
            "after explicit Resume, worker queue must pop background work again"
        );

        // Normal interaction-aware pause/resume behavior works cleanly after resuming!
        let t_inter = Instant::now();
        cache.notify_user_interaction(t_inter);
        assert!(cache.is_background_paused());
        assert!(!cache.is_manually_paused());
        assert!(cache.update_interaction_state(t_inter + Duration::from_millis(100)));
        assert!(!cache.is_background_paused());
    }

    #[test]
    fn live_session_progress_updates_per_task_freezes_on_pause_recalculates_eta_and_hits_100_at_end() {
        let disk_cache = Arc::new(DiskCache::new(CacheConfig::in_memory_only(2048)));
        let manual_pause = Arc::new(AtomicBool::new(false));
        let fast_queue = Arc::new((Mutex::new(PriorityWorkQueue::new()), Condvar::new()));
        let queue = Arc::new((
            Mutex::new(PriorityWorkQueue::new_with_manual_pause(Arc::clone(
                &manual_pause,
            ))),
            Condvar::new(),
        ));
        let (tx, res_rx) = mpsc::channel::<WorkResult>();

        let mut cache = ImageCache {
            disk_cache,
            fast_queue,
            fast_workers: Vec::new(),
            queue,
            workers: Vec::new(),
            res_rx,
            textures: HashMap::new(),
            stand_ins: StandIns::default(),
            user_rotation: HashMap::new(),
            failed: HashMap::new(),
            failed_thumb_photos: HashSet::new(),
            pending: HashMap::new(),
            on_screen: OnScreen::default(),
            lru_clock: 0,
            // 87,000 already cached previously + 4 uncached tasks to process in this session!
            ready_total: 87_000,
            remaining_total: 4,
            remaining_selected: 4,
            session_thumbs_completed: 0,
            prep_session_was_idle: false,
            active_selected_folder: None,
            active_selected_folder_canon: None,
            indexed_photos: Vec::new(),
            hidden_indexed_photos: Vec::new(),
            recent_thumb_completions: VecDeque::new(),
            gen_burst_started: None,
            last_observed_backfill_completed: 0,
            discovered_dims: HashMap::new(),
            discovered_embedded_keywords: Vec::new(),
            discovered_imported_people: Vec::new(),
            date_taken_cache: HashMap::new(),
            camera_cache: HashMap::new(),
            details_cache: HashMap::new(),
            meta_tx: None,
            meta_rx: None,
            people_backfill_rx: None,
            details_check_tx: None,
            file_store: Default::default(),
            details_check_rx: None,
            discovered_file_captions: Vec::new(),
            people_backfill_pause: Arc::new(AtomicBool::new(false)),
            people_backfill_cancel: Arc::new(AtomicBool::new(false)),
            people_backfill_active: Arc::new(AtomicBool::new(false)),
            people_backfill_remaining: Arc::new(AtomicUsize::new(0)),
            people_backfill_session_completed: Arc::new(AtomicUsize::new(0)),
            metadata_scans_completed: Arc::new(AtomicUsize::new(0)),
            repaint_ctx: None,
            throttle_config: InteractionThrottleConfig::default(),
            manual_pause,
            bg_paused: false,
            paused_with_remaining_work: false,
            paused_display_snapshot: None,
            in_flight_finished_while_paused: 0,
            skipped_photos_count: 0,
            last_interaction_at: None,
            resumed_notice_until: None,
            active_photo_key: None,
            active_selection_epoch: 0,
            active_selection_started_at: None,
            instrumentation: CacheInstrumentation::default(),
            last_frame_drain_ms: 0.0,
            last_frame_gpu_upload_ms: 0.0,
            last_frame_upload_pixels: 0,
            completed_waiting_upload: Arc::new(AtomicUsize::new(0)),
        };

        let ctx = egui::Context::default();
        let send_done = |tx: &mpsc::Sender<WorkResult>, idx: usize| {
            let _ = tx.send(WorkResult {
                key: TextureKey {
                    photo_key: format!(r"D:\Pictures\p_{}.jpg", idx),
                    file_size: 100,
                    modified_secs: 1000,
                    tier: ImageTier::Thumbnail,
                    max_edge: 320,
                    rotation_steps: 0,
                },
                folder_key: r"D:\Pictures".into(),
                image: None,
                original_dims: Some((1200, 800)),
                error: None,
                need_pixels: false,
                newly_cached_thumb: true,
                embedded_keywords: None,
                imported_people: None,
                file_caption: None,
                request_epoch: None,
            });
        };

        // Initial: 0/4 completed (0%), 4 queued
        let p0 = cache.progress();
        assert_eq!(p0.session_completed, 0);
        assert_eq!(p0.session_remaining, 4);
        assert_eq!(p0.remaining_total, 4);

        // Task 1 completes -> 1/4 (25%), queued drops to 3
        send_done(&tx, 1);
        assert!(cache.poll(&ctx));
        let p1 = cache.progress();
        assert_eq!(p1.session_completed, 1);
        assert_eq!(p1.session_remaining, 3);
        assert_eq!(p1.remaining_total, 3);

        // Task 2 completes -> 2/4 (50%), queued drops to 2, img/s & ETA populate!
        send_done(&tx, 2);
        assert!(cache.poll(&ctx));
        let p2 = cache.progress();
        assert_eq!(p2.session_completed, 2);
        assert_eq!(p2.session_remaining, 2);
        assert!(p2.thumbs_per_sec.is_some(), "img/s must reflect completed tasks");
        assert!(p2.eta_secs.is_some(), "ETA must calculate from rate and remaining queue");

        // Pause -> freezes progress metrics (even if task 3 finishes while paused!)
        cache.set_manual_pause(true);
        send_done(&tx, 3);
        assert!(cache.poll(&ctx));
        let p_paused = cache.progress();
        assert_eq!(p_paused.session_completed, 2, "paused progress must not advance");
        assert_eq!(p_paused.session_remaining, 2, "paused queued count must not advance");
        assert_eq!(p_paused.thumbs_per_sec, None);
        assert_eq!(p_paused.eta_secs, None);

        // Resume -> atomically updates to 3/4 (75%), queued drops to 1
        cache.set_manual_pause(false);
        let p3 = cache.progress();
        assert_eq!(p3.session_completed, 3);
        assert_eq!(p3.session_remaining, 1);
        assert_eq!(p3.remaining_total, 1);

        // Final task 4 completes -> 4/4 (100%), queued drops to 0!
        send_done(&tx, 4);
        assert!(cache.poll(&ctx));
        let p4 = cache.progress();
        assert_eq!(p4.session_completed, 4);
        assert_eq!(p4.session_remaining, 0);
        assert_eq!(p4.remaining_total, 0);
    }

    #[test]
    fn async_startup_and_clean_shutdown_during_preparation() {
        let root = std::env::temp_dir().join(format!(
            "piccraft_async_shutdown_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let cache_dir = root.join("cache");
        let photo_dir = root.join("photos");
        std::fs::create_dir_all(&photo_dir).unwrap();

        let mut photos = Vec::new();
        for i in 0..8 {
            let p = photo_dir.join(format!("img_{:02}.jpg", i));
            let img = image::RgbaImage::from_fn(80, 60, |x, y| {
                image::Rgba([(x + i as u32) as u8, y as u8, 90, 255])
            });
            image::DynamicImage::ImageRgba8(img)
                .to_rgb8()
                .save_with_format(&p, image::ImageFormat::Jpeg)
                .unwrap();
            let meta = std::fs::metadata(&p).unwrap();
            photos.push(PhotoItem {
                key: p.to_string_lossy().to_string(),
                source: PhotoSource::Disk(p.clone()),
                filename: format!("img_{:02}.jpg", i),
                folder_key: crate::model::normalize_folder_key(&photo_dir),
                folder_name: "photos".into(),
                file_size: meta.len(),
                modified_secs: 100,
                format_label: "JPG".into(),
                dimensions: None,
            });
        }

        // Verify cancellable scanner stops promptly when cancel flag is pre-set.
        let pre_cancel = AtomicBool::new(true);
        let watched = vec![crate::model::WatchedFolder {
            path: photo_dir.clone(),
            mode: crate::model::WatchMode::ScanAlways,
            excluded: Vec::new(),
            hidden: false,
        }];
        let cancelled_res = crate::scanner::scan_library_streaming_cancellable(
            &watched,
            &pre_cancel,
            |_| {},
        );
        assert!(
            cancelled_res.is_empty(),
            "Cancelled scanner must abort immediately without scanning directory trees"
        );

        // Verify ImageCache::new_async_with_ctx opens immediately, runs async init, and shuts down
        // cleanly mid-preparation without hanging or corrupting cache state.
        let cfg = CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir.clone()),
            thumb_max_edge: 320,
            preview_max_edge: 1024,
            max_source_pixels: crate::disk_cache::MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: crate::disk_cache::MAX_SAFE_DECODE_BYTES,
        };
        let t_open = Instant::now();
        let mut cache = ImageCache::new_async_with_ctx(cfg, None);
        assert!(
            t_open.elapsed() < Duration::from_millis(250),
            "Async ImageCache construction must not block startup"
        );
        assert!(!cache.is_cache_initialized());
        cache.start_async_cache_init();

        // Wait briefly for async init to complete on small test cache, hydrate off-thread index,
        // start background work, then trigger clean shutdown mid-preparation.
        let deadline = Instant::now() + Duration::from_secs(3);
        while !cache.is_cache_initialized() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(cache.is_cache_initialized());
        let dc = cache.disk_cache_handle();
        let fast_idx = dc.build_fast_photo_index(&photos);
        cache.apply_hydrated_photo_index(fast_idx, None);
        assert_eq!(cache.progress().remaining_total, 8);

        // Enqueue a visible photo + background warming, then shut down immediately mid-prep.
        let _ = cache.request_photo(&photos[0], ImageTier::Thumbnail, 0, LoadPriority::Visible);
        let mut sel_cur = 0;
        let mut bg_cur = 0;
        let canons: Vec<String> = photos
            .iter()
            .map(|p| crate::model::canonical_folder_key(&p.folder_key))
            .collect();
        cache.trickle_background_thumbnails_fast(&photos, &canons, None, &mut sel_cur, &mut bg_cur);

        let t_shutdown = Instant::now();
        cache.shutdown_now();
        assert!(
            t_shutdown.elapsed() < Duration::from_secs(3),
            "shutdown_now() must join workers and exit cleanly without hanging"
        );

        // Any persisted library-index.json written after initialized shutdown must be valid JSON.
        let index_path = cache_dir.join("library-index.json");
        if index_path.is_file() {
            let raw = std::fs::read_to_string(&index_path).unwrap();
            let parsed: serde_json::Value = serde_json::from_str(&raw)
                .expect("library-index.json must remain valid JSON after mid-prep shutdown");
            assert!(parsed.get("version").is_some());
        }

        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod reread_tests {
    use super::*;
    use crate::disk_cache::{DiskCacheEntry, DiskCacheIndex, PhotoDescriptor, compute_cache_key};
    use crate::file_meta::{Stamp, Store};
    use serde_json::{Value, json};
    use std::fs;
    use std::path::Path;

    /// A TIFF-style file with its camera and XMP at the end, after `gap` bytes of picture.
    fn dng(xmp: &str, gap: usize) -> Vec<u8> {
        let (make, model) = (b"Google\0\0", b"Pixel 6 Pro\0");
        let at = 8 + gap;
        let blocks = at + 2 + 3 * 12 + 4;
        let mut out = b"II\x2A\0".to_vec();
        out.extend((at as u32).to_le_bytes());
        out.resize(at, 0x55);
        out.extend(3u16.to_le_bytes());
        let mut next = blocks;
        for (tag, kind, block) in [(0x010Fu16, 2u16, &make[..]), (0x0110, 2, &model[..]), (0x02BC, 1, xmp.as_bytes())] {
            out.extend(tag.to_le_bytes());
            out.extend(kind.to_le_bytes());
            out.extend((block.len() as u32).to_le_bytes());
            out.extend((next as u32).to_le_bytes());
            next += block.len();
        }
        out.extend([0; 4]);
        out.extend(make);
        out.extend(model);
        out.extend(xmp.as_bytes());
        out
    }

    fn item(path: &Path) -> PhotoItem {
        let stamp = Stamp::of(path).unwrap();
        PhotoItem {
            key: path.to_string_lossy().into_owned(),
            source: crate::model::PhotoSource::Disk(path.into()),
            filename: path.file_name().unwrap().to_string_lossy().into_owned(),
            folder_key: path.parent().unwrap().to_string_lossy().into_owned(),
            folder_name: "photos".into(),
            file_size: stamp.size,
            modified_secs: stamp.modified_secs(),
            format_label: "DNG".into(),
            dimensions: None,
        }
    }

    /// Beta 11 read Pixel DNGs without finding what they keep at the end, and noted them as read.
    /// Opening its cache reads those once more, without a progress count, and nothing else.
    #[test]
    fn dngs_read_by_beta_11_are_read_once_more() {
        let root = std::env::temp_dir().join(format!("piccraft_reread_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (photos, cache_dir) = (root.join("photos"), root.join("cache"));
        fs::create_dir_all(&photos).unwrap();
        fs::create_dir_all(&cache_dir).unwrap();
        let xmp = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/" xmp:Rating="4" photoshop:DateCreated="2023-02-12T16:07:18"><dc:subject><rdf:Bag><rdf:li>Snow</rdf:li></rdf:Bag></dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        // Opened in Beta 11, never opened there, and a NEF with the same contents.
        let files: Vec<PhotoItem> = ["opened.dng", "listed.DNG", "other.nef"].iter().map(|name| {
            let path = photos.join(name);
            fs::write(&path, dng(xmp, 3_000_000)).unwrap();
            item(&path)
        }).collect();
        // On a drive that isn't connected.
        let mut away = files[0].clone();
        away.key = photos.join("away.dng").to_string_lossy().into_owned();
        away.source = crate::model::PhotoSource::Disk(photos.join("away.dng"));
        let listed: Vec<PhotoItem> = files.iter().cloned().chain([away.clone()]).collect();

        let config = CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir.clone()),
            thumb_max_edge: 320,
            preview_max_edge: 1024,
            max_source_pixels: crate::disk_cache::MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: crate::disk_cache::MAX_SAFE_DECODE_BYTES,
        };
        let mut index = DiskCacheIndex::default();
        for p in &listed {
            let hash = compute_cache_key(&PhotoDescriptor::from_item(p), ImageTier::Thumbnail, config.thumb_max_edge);
            index.entries.insert(hash.clone(), DiskCacheEntry {
                source_id: crate::model::canonical_folder_key(&p.key),
                file_size: p.file_size, modified_secs: p.modified_secs,
                tier: ImageTier::Thumbnail.as_tag().into(), max_edge: config.thumb_max_edge,
                rel_path: format!("thumbs/{}/{hash}.jpg", &hash[..2]),
                original_dims: None, cached_dims: (32, 24),
                embedded_keywords: vec![], embedded_scanned: true,
                imported_people: vec![], people_sources: vec![], people_scanned: true,
                taken: None, taken_scanned: true, details: None, details_scanned: true,
                reread: false,
                colors_checked: true,
            });
        }
        let mut saved = serde_json::to_value(&index).unwrap();
        saved["version"] = json!(6);
        fs::write(cache_dir.join("library-index.json"), saved.to_string()).unwrap();
        // The person had turned down a caption, which must not be asked about again.
        let stamp = serde_json::to_value(Stamp::of(Path::new(&files[0].key)).unwrap()).unwrap();
        let mut records = serde_json::Map::new();
        records.insert(files[0].key.clone(), json!({ "photo": stamp, "settled_caption": "No" }));
        fs::write(cache_dir.join(crate::file_meta::STORE_NAME), json!({ "version": 2, "files": records }).to_string()).unwrap();

        let run = |config: &CacheConfig| {
            let mut cache = ImageCache::with_workers(config.clone(), 1);
            assert_eq!(cache.disk_cache.count_taken_unscanned(&listed), 0, "no progress screen");
            cache.start_people_backfill(&listed);
            let mut found = Vec::new();
            // Ends when the pass drops its sender.
            while let Ok(batch) = cache.people_backfill_rx.as_ref().unwrap().recv_timeout(Duration::from_secs(20)) {
                found.extend(batch);
            }
            assert!(cache.date_scan().is_none());
            (cache, found)
        };
        let (mut cache, found) = run(&config);
        for i in [0, 1] {
            let outcome = &found.iter().find(|(key, _)| *key == files[i].key).unwrap().1;
            assert_eq!(outcome.keywords.as_deref(), Some(&["Snow".to_string()][..]), "{}", files[i].filename);
        }
        assert!(!found.iter().any(|(key, _)| *key == files[2].key), "only DNGs are read again");
        let date = Some("2023-02-12 16:07".to_string());
        assert_eq!(cache.taken_dates(&listed), [date.clone(), date, None, None]);
        assert_eq!(cache.disk_cache.photos_to_reread(&listed).iter().map(|p| &p.key).collect::<Vec<_>>(), [&away.key]);

        // Stars only for the one whose stars were read before.
        let mut checks = Vec::new();
        for _ in 0..400 {
            checks.extend(cache.take_file_checks());
            if !checks.is_empty() { break; }
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].key, files[0].key);
        let record = checks[0].unsettled.as_ref().unwrap();
        assert_eq!((record.rating, record.settled_caption.as_str()), (4, "No"));
        // The checker saves its list after the batch.
        let mut saved_store = Store::default();
        for _ in 0..400 {
            saved_store = Store::default();
            saved_store.open(&cache_dir);
            if saved_store.get(&files[0].key).is_some_and(|r| r.rating == 4) { break; }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!saved_store.needs_reread(&files[0].key));
        cache.disk_cache.flush_index();
        drop(cache);

        let saved: Value = serde_json::from_slice(&fs::read(cache_dir.join("library-index.json")).unwrap()).unwrap();
        assert_eq!(saved["version"], json!(crate::disk_cache::CURRENT_CACHE_INDEX_VERSION));
        let camera = |p: &PhotoItem| {
            let hash = compute_cache_key(&PhotoDescriptor::from_item(p), ImageTier::Thumbnail, config.thumb_max_edge);
            saved["entries"][hash]["details"].to_string()
        };
        assert!(camera(&files[1]).contains("Pixel 6 Pro"), "{}", camera(&files[1]));

        // The next start has nothing left but the photo that was away.
        let (cache, found) = run(&config);
        assert_eq!(found.iter().filter(|(_, o)| o.keywords.is_some()).count(), 0);
        assert_eq!(cache.disk_cache.photos_to_reread(&listed).len(), 1);
        drop(cache);
        fs::remove_dir_all(&root).unwrap();
    }
}
