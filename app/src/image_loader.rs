use crate::disk_cache::{CacheConfig, DiskCache, ImageTier, IndexedPhotoFast, PhotoDescriptor};
use crate::model::{canonical_folder_key, canonical_key_is_within, folder_key_is_within, PhotoItem};
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const MAX_GPU_THUMB_TEXTURES: usize = 512;
pub const MAX_GPU_PREVIEW_TEXTURES: usize = 16;
pub const MAX_SELECTED_FOLDER_QUEUE: usize = 128;
pub const MAX_BACKGROUND_QUEUE: usize = 256;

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
}

/// Bounded, deduplicated priority queue shared by the fixed worker pool.
pub struct PriorityWorkQueue {
    visible: VecDeque<TextureKey>,
    selected_folder: VecDeque<TextureKey>,
    nearby: VecDeque<TextureKey>,
    background: VecDeque<TextureKey>,
    jobs: HashMap<TextureKey, WorkJob>,
    in_flight: usize,
    shutdown: bool,
}

impl PriorityWorkQueue {
    pub fn new() -> Self {
        Self {
            visible: VecDeque::new(),
            selected_folder: VecDeque::new(),
            nearby: VecDeque::new(),
            background: VecDeque::new(),
            jobs: HashMap::new(),
            in_flight: 0,
            shutdown: false,
        }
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

    pub fn pop_next(&mut self) -> Option<WorkJob> {
        let key = self
            .visible
            .pop_front()
            .or_else(|| self.selected_folder.pop_front())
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

#[derive(Debug, Clone, Copy, Default)]
pub struct CacheProgress {
    pub visible_pending: usize,
    pub selected_folder_pending: usize,
    pub nearby_pending: usize,
    pub background_pending: usize,
    pub in_flight: usize,
    /// Unique library photos with a ready cached thumbnail (`completed + remaining_total + failed == library_photos`).
    pub completed: usize,
    /// Unique library photos whose thumbnail could not be decoded.
    pub failed: usize,
    pub disk_hits: usize,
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

struct CachedTexture {
    handle: TextureHandle,
    last_used: u64,
}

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
    failed: HashMap<TextureKey, String>,
    failed_thumb_photos: HashSet<String>,
    pending: HashMap<TextureKey, LoadPriority>,
    lru_clock: u64,
    ready_total: usize,
    remaining_total: usize,
    remaining_selected: usize,
    active_selected_folder: Option<String>,
    active_selected_folder_canon: Option<String>,
    /// Precomputed per-photo canonical folder keys & thumbnail hashes (rebuilt once per scan)
    /// so clicking a folder across 50,000+ photos recomputes remaining counts in <1 ms.
    indexed_photos: Vec<IndexedPhotoFast>,
    /// Sliding window of recent newly-generated disk thumbnail timestamps for smooth `img/s` & ETA.
    recent_thumb_completions: VecDeque<Instant>,
    gen_burst_started: Option<Instant>,
    pub discovered_dims: HashMap<String, (u32, u32)>,
    pub discovered_embedded_keywords: Vec<(String, Vec<String>)>,
    /// Lazy header-only cache of EXIF/XMP Date Taken strings keyed by photo key.
    date_taken_cache: HashMap<String, Option<String>>,
}

fn spawn_worker_pool(
    count: usize,
    queue: &Arc<(Mutex<PriorityWorkQueue>, Condvar)>,
    disk_cache: &Arc<DiskCache>,
    res_tx: &mpsc::Sender<WorkResult>,
    repaint_ctx: Option<&Context>,
) -> Vec<JoinHandle<()>> {
    let mut workers = Vec::with_capacity(count);
    for _ in 0..count {
        let q = Arc::clone(queue);
        let dc = Arc::clone(disk_cache);
        let tx = res_tx.clone();
        let ctx_opt = repaint_ctx.cloned();
        workers.push(thread::spawn(move || loop {
            let job = {
                let (lock, cvar) = &*q;
                let mut guard = match lock.lock() {
                    Ok(g) => g,
                    Err(_) => break,
                };
                loop {
                    if guard.shutdown {
                        return;
                    }
                    if let Some(j) = guard.pop_next() {
                        guard.in_flight += 1;
                        break j;
                    }
                    guard = match cvar.wait(guard) {
                        Ok(g) => g,
                        Err(_) => return,
                    };
                }
            };

            let need_pixels = job.need_pixels;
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
                },
                Err(err) => WorkResult {
                    key: job.key,
                    folder_key: job.photo.folder_key,
                    image: None,
                    original_dims: None,
                    error: Some(err.message().to_string()),
                    need_pixels,
                    newly_cached_thumb: false,
                    embedded_keywords: None,
                },
            };

            {
                let (lock, _) = &*q;
                if let Ok(mut guard) = lock.lock() {
                    guard.in_flight = guard.in_flight.saturating_sub(1);
                }
            }
            let _ = tx.send(result);
            if need_pixels {
                if let Some(ctx) = &ctx_opt {
                    ctx.request_repaint();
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
        let cores = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        // Scale generation throughput across multi-core desktops (up to 8 threads) while
        // always keeping >= 2 cores free for the UI thread and 2 fast-lane cache-hit workers.
        let gen_workers = cores.saturating_sub(2).clamp(2, 8);
        let fast_workers = 2;
        Self::with_worker_pools(config, fast_workers, gen_workers, repaint_ctx)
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
        let disk_cache = Arc::new(DiskCache::new(config));
        let fast_queue = Arc::new((Mutex::new(PriorityWorkQueue::new()), Condvar::new()));
        let queue = Arc::new((Mutex::new(PriorityWorkQueue::new()), Condvar::new()));
        let (res_tx, res_rx) = mpsc::channel::<WorkResult>();

        let fast_workers = spawn_worker_pool(
            fast_worker_count,
            &fast_queue,
            &disk_cache,
            &res_tx,
            repaint_ctx.as_ref(),
        );
        let workers = spawn_worker_pool(
            gen_worker_count,
            &queue,
            &disk_cache,
            &res_tx,
            repaint_ctx.as_ref(),
        );

        Self {
            disk_cache,
            fast_queue,
            fast_workers,
            queue,
            workers,
            res_rx,
            textures: HashMap::new(),
            failed: HashMap::new(),
            failed_thumb_photos: HashSet::new(),
            pending: HashMap::new(),
            lru_clock: 0,
            ready_total: 0,
            remaining_total: 0,
            remaining_selected: 0,
            active_selected_folder: None,
            active_selected_folder_canon: None,
            indexed_photos: Vec::new(),
            recent_thumb_completions: VecDeque::new(),
            gen_burst_started: None,
            discovered_dims: HashMap::new(),
            discovered_embedded_keywords: Vec::new(),
            date_taken_cache: HashMap::new(),
        }
    }

    /// Returns the photo's EXIF/XMP Date Taken string, reading only the lightweight file header
    /// on demand on first inspection (never decoding image pixels) and caching the result.
    pub fn date_taken_for_photo(&mut self, photo: &PhotoItem) -> Option<&str> {
        if !self.date_taken_cache.contains_key(&photo.key) {
            let parsed = match &photo.source {
                crate::model::PhotoSource::Disk(path) => {
                    crate::embedded_keywords::extract_embedded_metadata(path).date_taken
                }
                crate::model::PhotoSource::Sample { .. } => None,
            };
            self.date_taken_cache.insert(photo.key.clone(), parsed);
        }
        self.date_taken_cache
            .get(&photo.key)
            .and_then(|opt| opt.as_deref())
    }

    /// Returns read-only embedded keywords already stored in `library-index.json` for `photos`.
    pub fn indexed_embedded_keywords(&self, photos: &[PhotoItem]) -> Vec<(String, Vec<String>)> {
        self.disk_cache.indexed_embedded_keywords(photos)
    }

    pub fn take_discovered_embedded_keywords(&mut self) -> Vec<(String, Vec<String>)> {
        std::mem::take(&mut self.discovered_embedded_keywords)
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
        self.active_selected_folder = selected_folder.map(|s| s.to_string());
        self.active_selected_folder_canon = selected_folder.map(canonical_folder_key);
        let (ready_tot, rem_sel, rem_tot) = self.disk_cache.count_thumb_cache_totals_fast(
            &self.indexed_photos,
            selected_folder,
            &self.failed_thumb_photos,
        );
        self.ready_total = ready_tot;
        self.remaining_selected = rem_sel;
        self.remaining_total = rem_tot;
        if self.remaining_total == 0 {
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

    /// Drains finished worker results and uploads visible/nearby images to GPU textures.
    /// Returns true if any state changed (so the UI should repaint).
    pub fn poll(&mut self, ctx: &Context) -> bool {
        let mut updated = false;
        // Allow an entire viewport of cached thumbnails (up to 48 GPU uploads) per frame,
        // without letting lightweight background disk-warming completions burn the upload budget.
        let mut uploads_this_frame = 0usize;
        let mut processed_this_frame = 0usize;
        const MAX_UPLOADS_PER_FRAME: usize = 48;
        const MAX_RESULTS_PER_FRAME: usize = 512;

        while uploads_this_frame < MAX_UPLOADS_PER_FRAME
            && processed_this_frame < MAX_RESULTS_PER_FRAME
        {
            let Ok(res) = self.res_rx.try_recv() else {
                break;
            };
            processed_this_frame += 1;
            updated = true;

            self.pending.remove(&res.key);
            if let Some(dims) = res.original_dims {
                self.discovered_dims.insert(res.key.photo_key.clone(), dims);
            }
            if let Some(kw) = res.embedded_keywords {
                if !kw.is_empty() {
                    self.discovered_embedded_keywords
                        .push((res.key.photo_key.clone(), kw));
                }
            }

            if let Some(err) = res.error {
                let first_thumb_fail = res.key.tier == ImageTier::Thumbnail
                    && self.failed_thumb_photos.insert(res.key.photo_key.clone());
                if first_thumb_fail {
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
                    self.remaining_total = self.remaining_total.saturating_sub(1);
                    if let Some(sel_canon) = self.active_selected_folder_canon.as_deref() {
                        let res_canon = canonical_folder_key(&res.folder_key);
                        if canonical_key_is_within(&res_canon, sel_canon) {
                            self.remaining_selected = self.remaining_selected.saturating_sub(1);
                        }
                    }
                }
                if res.need_pixels {
                    if let Some(color_img) = res.image {
                        uploads_this_frame += 1;
                        self.lru_clock += 1;
                        let tex_name = format!(
                            "piccraft:{}:{}:{}:{}",
                            res.key.photo_key,
                            res.key.tier.as_tag(),
                            res.key.max_edge,
                            res.key.rotation_steps
                        );
                        let handle = ctx.load_texture(tex_name, color_img, TextureOptions::LINEAR);
                        self.textures.insert(
                            res.key,
                            CachedTexture {
                                handle,
                                last_used: self.lru_clock,
                            },
                        );
                        self.evict_gpu_lru_if_needed();
                    }
                }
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
        if self.remaining_total == 0 {
            self.recent_thumb_completions.clear();
            self.gen_burst_started = None;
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
        let (g_vis, g_sel, g_near, g_bg, g_in_flight) = self
            .queue
            .0
            .lock()
            .map(|q| q.counts())
            .unwrap_or((0, 0, 0, 0, 0));

        let (thumbs_per_sec, eta_secs) = self.compute_rate_and_eta();

        CacheProgress {
            visible_pending: f_vis + g_vis,
            selected_folder_pending: f_sel + g_sel,
            nearby_pending: f_near + g_near,
            background_pending: f_bg + g_bg,
            in_flight: f_in_flight + g_in_flight,
            completed: self.ready_total,
            failed: self.failed_thumb_photos.len(),
            disk_hits: self.disk_cache.disk_hits.load(Ordering::Relaxed),
            remaining_total: self.remaining_total,
            remaining_selected: self.remaining_selected,
            disk_cache_bytes: self.disk_cache.persistent_disk_bytes(),
            thumbs_per_sec,
            eta_secs,
            source_decodes: self.disk_cache.source_decodes.load(Ordering::Relaxed),
            original_tier_loads: self.disk_cache.original_tier_loads.load(Ordering::Relaxed),
        }
    }

    fn compute_rate_and_eta(&self) -> (Option<f32>, Option<u64>) {
        if self.remaining_total == 0 {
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
        let target_remaining = if self.remaining_selected > 0 {
            self.remaining_selected
        } else {
            self.remaining_total
        };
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
        self.progress().is_busy() || !self.pending.is_empty()
    }

    pub fn clear_memory_only(&mut self) {
        self.textures.clear();
        self.failed.clear();
        self.failed_thumb_photos.clear();
        self.pending.clear();
        self.date_taken_cache.clear();
        if let Ok(mut q) = self.fast_queue.0.lock() {
            q.clear_pending();
        }
        if let Ok(mut q) = self.queue.0.lock() {
            q.clear_pending();
        }
    }

    pub fn clear_all(&mut self) {
        self.clear_memory_only();
        self.disk_cache.clear_disk_cache();
        self.ready_total = 0;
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
        self.disk_cache.invalidate_photos(photos)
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
            rotation_steps: rotation_steps % 4,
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
        self.textures.get(&key).map(|entry| &entry.handle)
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
        if self.textures.contains_key(&key) {
            self.lru_clock += 1;
            if let Some(entry) = self.textures.get_mut(&key) {
                entry.last_used = self.lru_clock;
            }
            return TextureLookup::Ready(&self.textures.get(&key).unwrap().handle);
        }
        if self.failed.contains_key(&key) {
            return TextureLookup::Failed(self.failed.get(&key).unwrap().as_str());
        }

        let was_pending = self.pending.contains_key(&key);
        let should_enqueue = match self.pending.get(&key) {
            None => true,
            Some(&existing_prio) => priority < existing_prio,
        };

        if should_enqueue {
            let photo_desc = PhotoDescriptor::from_item(photo);
            // Route interactive Viewer Previews/Originals AND cached disk hits to the dedicated
            // interactive fast lane so opening a photo never waits behind busy background workers.
            let is_viewer_hero = priority == LoadPriority::Visible
                && matches!(tier, ImageTier::Preview | ImageTier::Original);
            let use_fast_lane = is_viewer_hero
                || self.disk_cache.is_likely_disk_hit(&photo_desc, tier)
                || matches!(photo.source, crate::model::PhotoSource::Sample { .. });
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
            let job = WorkJob {
                key,
                photo: photo_desc,
                priority,
                need_pixels: true,
            };
            let (lock, cvar) = &**target_q;
            if let Ok(mut q) = lock.lock() {
                if q.enqueue(job) {
                    cvar.notify_one();
                }
            }
        }

        TextureLookup::Loading
    }

    /// Prefetches a photo at `Nearby` (with GPU upload) or `SelectedFolder` / `Background`
    /// (disk-cache warming without allocating GPU textures until visible).
    pub fn prefetch_photo(&mut self, photo: &PhotoItem, tier: ImageTier, priority: LoadPriority) {
        let key = self.make_key(photo, tier, 0);
        if self.textures.contains_key(&key) || self.failed.contains_key(&key) {
            return;
        }
        let need_pixels = matches!(priority, LoadPriority::Visible | LoadPriority::Nearby);
        let photo_desc = PhotoDescriptor::from_item(photo);
        if !need_pixels && self.disk_cache.has_cached_artifact(&photo_desc, tier) {
            return;
        }
        let was_pending = self.pending.contains_key(&key);
        if let Some(&existing_prio) = self.pending.get(&key) {
            if priority >= existing_prio {
                return;
            }
        }

        let use_fast_lane = need_pixels
            && (self.disk_cache.is_likely_disk_hit(&photo_desc, tier)
                || matches!(photo.source, crate::model::PhotoSource::Sample { .. }));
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

    pub fn trickle_background_thumbnails_fast(
        &mut self,
        photos: &[PhotoItem],
        photo_canon_folders: &[String],
        selected_folder: Option<&str>,
        selected_cursor: &mut usize,
        library_cursor: &mut usize,
    ) -> bool {
        if photos.is_empty() || self.disk_cache.cache_dir().is_none() {
            return false;
        }
        let prog = self.progress();
        if prog.visible_pending > 0 {
            return true;
        }

        // Phase 1: Selected folder (including true descendants) prioritized ahead of Background.
        // Keep all generation workers fed (watermark 64, batch 32) while staying strictly bounded.
        if let Some(sel) = selected_folder {
            if *selected_cursor < photos.len() {
                if prog.selected_folder_pending >= 64 {
                    return true;
                }
                let sel_canon = canonical_folder_key(sel);
                let mut enqueued = 0usize;
                let mut stat_checks = 0usize;
                while enqueued < 32 && stat_checks < 256 && *selected_cursor < photos.len() {
                    let idx = *selected_cursor;
                    let photo = &photos[idx];
                    *selected_cursor += 1;

                    if matches!(photo.source, crate::model::PhotoSource::Sample { .. }) {
                        continue;
                    }
                    let in_selected = if let Some(pc) = photo_canon_folders.get(idx) {
                        canonical_key_is_within(pc, &sel_canon)
                    } else {
                        let pc = canonical_folder_key(&photo.folder_key);
                        canonical_key_is_within(&pc, &sel_canon)
                    };
                    if !in_selected {
                        continue;
                    }
                    stat_checks += 1;
                    let before = self.pending.len();
                    self.prefetch_photo(photo, ImageTier::Thumbnail, LoadPriority::SelectedFolder);
                    if self.pending.len() > before {
                        enqueued += 1;
                    }
                }
                return enqueued > 0 || *selected_cursor < photos.len();
            }
        }

        // Phase 2: Remaining library background warming (when no folder is selected, or after
        // the selected folder's thumbnails have finished queuing).
        if prog.nearby_pending > 0
            || prog.selected_folder_pending > 0
            || prog.background_pending >= 64
        {
            return true;
        }

        if *library_cursor >= photos.len() {
            return false;
        }

        let mut enqueued = 0usize;
        let mut stat_checks = 0usize;
        while enqueued < 32 && stat_checks < 256 && *library_cursor < photos.len() {
            let photo = &photos[*library_cursor];
            *library_cursor += 1;

            if matches!(photo.source, crate::model::PhotoSource::Sample { .. }) {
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

    fn evict_gpu_lru_if_needed(&mut self) {
        evict_tier_lru(&mut self.textures, ImageTier::Thumbnail, MAX_GPU_THUMB_TEXTURES);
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

fn evict_tier_lru(
    textures: &mut HashMap<TextureKey, CachedTexture>,
    tier: ImageTier,
    max_entries: usize,
) {
    let count = textures.keys().filter(|k| k.tier == tier).count();
    if count <= max_entries {
        return;
    }
    let to_remove = count - max_entries;
    let mut candidates: Vec<(TextureKey, u64)> = textures
        .iter()
        .filter(|(k, _)| k.tier == tier)
        .map(|(k, v)| (k.clone(), v.last_used))
        .collect();
    candidates.sort_by_key(|(_, ts)| *ts);
    for (k, _) in candidates.into_iter().take(to_remove) {
        textures.remove(&k);
    }
}

impl Drop for ImageCache {
    fn drop(&mut self) {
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
        self.disk_cache.flush_index();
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
            failed: HashMap::new(),
            failed_thumb_photos: HashSet::new(),
            pending: HashMap::new(),
            lru_clock: 0,
            ready_total: 0,
            remaining_total: 0,
            remaining_selected: 0,
            active_selected_folder: None,
            active_selected_folder_canon: None,
            indexed_photos: Vec::new(),
            recent_thumb_completions: VecDeque::new(),
            gen_burst_started: None,
            discovered_dims: HashMap::new(),
            discovered_embedded_keywords: Vec::new(),
            date_taken_cache: HashMap::new(),
        };
        (cache, dir)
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
            prog.selected_folder_pending, 32,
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
}
