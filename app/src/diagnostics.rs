use crate::tags::PeopleImportStats;
use egui::{Color32, Rounding, Stroke, Vec2};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAX_FRAME_SAMPLES: usize = 120;
const MAX_LATENCY_LOG: usize = 64;
const MAX_EVENT_TRACE: usize = 128;

#[derive(Debug, Clone)]
pub struct CorrelatedEvent {
    pub event_id: u64,
    pub frame_seq: u64,
    pub t_ms: f64,
    pub stage: &'static str,
    pub detail: String,
}

/// Lock-free atomic contention & worker timing accumulators shared across UI thread,
/// worker pools, and `DiskCache`. Zero mutex overhead and safe to sample anytime.
#[derive(Default)]
pub struct ContentionMetrics {
    pub index_lock_wait_us: AtomicU64,
    pub index_lock_hold_us: AtomicU64,
    pub index_lock_max_wait_us: AtomicU64,
    pub index_lock_acquires: AtomicU64,

    pub queue_lock_wait_us: AtomicU64,
    pub queue_lock_max_wait_us: AtomicU64,
    pub fast_queue_lock_wait_us: AtomicU64,
    pub fast_queue_lock_max_wait_us: AtomicU64,
    pub hashes_lock_wait_us: AtomicU64,

    pub disk_read_us: AtomicU64,
    pub disk_write_us: AtomicU64,
    pub index_serialize_us: AtomicU64,
    pub index_write_us: AtomicU64,
    pub index_flush_count: AtomicU64,

    pub source_decode_us: AtomicU64,
    pub source_decode_count: AtomicU64,
    pub cached_thumb_decode_us: AtomicU64,
    pub cached_thumb_decode_count: AtomicU64,

    pub active_gen_workers: AtomicUsize,
    pub active_fast_workers: AtomicUsize,
}

impl ContentionMetrics {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn record_max(slot: &AtomicU64, val: u64) {
        let mut cur = slot.load(Ordering::Relaxed);
        while val > cur {
            match slot.compare_exchange_weak(cur, val, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => break,
                Err(next) => cur = next,
            }
        }
    }

    pub fn record_index_lock_wait(&self, wait: Duration) {
        let us = wait.as_micros() as u64;
        self.index_lock_wait_us.fetch_add(us, Ordering::Relaxed);
        self.index_lock_acquires.fetch_add(1, Ordering::Relaxed);
        Self::record_max(&self.index_lock_max_wait_us, us);
    }

    pub fn record_index_lock_hold(&self, hold: Duration) {
        self.index_lock_hold_us
            .fetch_add(hold.as_micros() as u64, Ordering::Relaxed);
    }

    pub fn record_queue_lock_wait(&self, is_fast: bool, wait: Duration) {
        let us = wait.as_micros() as u64;
        if is_fast {
            self.fast_queue_lock_wait_us.fetch_add(us, Ordering::Relaxed);
            Self::record_max(&self.fast_queue_lock_max_wait_us, us);
        } else {
            self.queue_lock_wait_us.fetch_add(us, Ordering::Relaxed);
            Self::record_max(&self.queue_lock_max_wait_us, us);
        }
    }

    pub fn record_hashes_lock_wait(&self, wait: Duration) {
        self.hashes_lock_wait_us
            .fetch_add(wait.as_micros() as u64, Ordering::Relaxed);
    }

    pub fn record_disk_read(&self, d: Duration) {
        self.disk_read_us
            .fetch_add(d.as_micros() as u64, Ordering::Relaxed);
    }

    pub fn record_disk_write(&self, d: Duration) {
        self.disk_write_us
            .fetch_add(d.as_micros() as u64, Ordering::Relaxed);
    }

    pub fn record_index_flush(&self, serialize: Duration, write: Duration) {
        self.index_serialize_us
            .fetch_add(serialize.as_micros() as u64, Ordering::Relaxed);
        self.index_write_us
            .fetch_add(write.as_micros() as u64, Ordering::Relaxed);
        self.index_flush_count.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_source_decode(&self, d: Duration) {
        self.source_decode_us
            .fetch_add(d.as_micros() as u64, Ordering::Relaxed);
        self.source_decode_count.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_cached_thumb_decode(&self, d: Duration) {
        self.cached_thumb_decode_us
            .fetch_add(d.as_micros() as u64, Ordering::Relaxed);
        self.cached_thumb_decode_count
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> ContentionSnapshot {
        ContentionSnapshot {
            index_lock_wait_ms: self.index_lock_wait_us.load(Ordering::Relaxed) as f64 / 1000.0,
            index_lock_hold_ms: self.index_lock_hold_us.load(Ordering::Relaxed) as f64 / 1000.0,
            index_lock_max_wait_ms: self.index_lock_max_wait_us.load(Ordering::Relaxed) as f64
                / 1000.0,
            index_lock_acquires: self.index_lock_acquires.load(Ordering::Relaxed),
            queue_lock_wait_ms: self.queue_lock_wait_us.load(Ordering::Relaxed) as f64 / 1000.0,
            queue_lock_max_wait_ms: self.queue_lock_max_wait_us.load(Ordering::Relaxed) as f64
                / 1000.0,
            fast_queue_lock_wait_ms: self.fast_queue_lock_wait_us.load(Ordering::Relaxed) as f64
                / 1000.0,
            fast_queue_lock_max_wait_ms: self.fast_queue_lock_max_wait_us.load(Ordering::Relaxed)
                as f64
                / 1000.0,
            hashes_lock_wait_ms: self.hashes_lock_wait_us.load(Ordering::Relaxed) as f64 / 1000.0,
            disk_read_ms: self.disk_read_us.load(Ordering::Relaxed) as f64 / 1000.0,
            disk_write_ms: self.disk_write_us.load(Ordering::Relaxed) as f64 / 1000.0,
            index_serialize_ms: self.index_serialize_us.load(Ordering::Relaxed) as f64 / 1000.0,
            index_write_ms: self.index_write_us.load(Ordering::Relaxed) as f64 / 1000.0,
            index_flush_count: self.index_flush_count.load(Ordering::Relaxed),
            source_decode_ms: self.source_decode_us.load(Ordering::Relaxed) as f64 / 1000.0,
            source_decode_count: self.source_decode_count.load(Ordering::Relaxed),
            cached_thumb_decode_ms: self.cached_thumb_decode_us.load(Ordering::Relaxed) as f64
                / 1000.0,
            cached_thumb_decode_count: self.cached_thumb_decode_count.load(Ordering::Relaxed),
            active_gen_workers: self.active_gen_workers.load(Ordering::Relaxed),
            active_fast_workers: self.active_fast_workers.load(Ordering::Relaxed),
        }
    }

    pub fn reset(&self) {
        self.index_lock_wait_us.store(0, Ordering::Relaxed);
        self.index_lock_hold_us.store(0, Ordering::Relaxed);
        self.index_lock_max_wait_us.store(0, Ordering::Relaxed);
        self.index_lock_acquires.store(0, Ordering::Relaxed);
        self.queue_lock_wait_us.store(0, Ordering::Relaxed);
        self.queue_lock_max_wait_us.store(0, Ordering::Relaxed);
        self.fast_queue_lock_wait_us.store(0, Ordering::Relaxed);
        self.fast_queue_lock_max_wait_us.store(0, Ordering::Relaxed);
        self.hashes_lock_wait_us.store(0, Ordering::Relaxed);
        self.disk_read_us.store(0, Ordering::Relaxed);
        self.disk_write_us.store(0, Ordering::Relaxed);
        self.index_serialize_us.store(0, Ordering::Relaxed);
        self.index_write_us.store(0, Ordering::Relaxed);
        self.index_flush_count.store(0, Ordering::Relaxed);
        self.source_decode_us.store(0, Ordering::Relaxed);
        self.source_decode_count.store(0, Ordering::Relaxed);
        self.cached_thumb_decode_us.store(0, Ordering::Relaxed);
        self.cached_thumb_decode_count.store(0, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Default)]
pub struct ContentionSnapshot {
    pub index_lock_wait_ms: f64,
    pub index_lock_hold_ms: f64,
    pub index_lock_max_wait_ms: f64,
    pub index_lock_acquires: u64,
    pub queue_lock_wait_ms: f64,
    pub queue_lock_max_wait_ms: f64,
    pub fast_queue_lock_wait_ms: f64,
    pub fast_queue_lock_max_wait_ms: f64,
    pub hashes_lock_wait_ms: f64,
    pub disk_read_ms: f64,
    pub disk_write_ms: f64,
    pub index_serialize_ms: f64,
    pub index_write_ms: f64,
    pub index_flush_count: u64,
    pub source_decode_ms: f64,
    pub source_decode_count: u64,
    pub cached_thumb_decode_ms: f64,
    pub cached_thumb_decode_count: u64,
    pub active_gen_workers: usize,
    pub active_fast_workers: usize,
}

/// Per-frame timing breakdown collected by `--diagnostics` / `Tools -> Performance Diagnostics`.
#[derive(Debug, Clone, Default)]
pub struct FrameTimingSample {
    pub total_frame_ms: f64,
    pub app_update_ms: f64,
    pub tree_rebuild_ms: f64,
    pub filter_sort_ms: f64,
    pub drain_results_ms: f64,
    pub gpu_upload_ms: f64,
    pub index_flush_ms: f64,
    pub sidebar_render_ms: f64,
    pub right_panel_selection_ms: f64,
    pub right_panel_recs_ms: f64,
    pub right_panel_autocomplete_ms: f64,
    pub right_panel_render_ms: f64,
    pub grid_render_ms: f64,
    pub filmstrip_render_ms: f64,
    pub gpu_uploads_count: usize,
    pub gpu_upload_pixels: u64,
    pub pending_upload_backlog: usize,
}

impl FrameTimingSample {
    pub fn slowest_stage(&self) -> (&'static str, f64) {
        let stages = [
            ("right_panel_recs", self.right_panel_recs_ms),
            ("right_panel_autocomplete", self.right_panel_autocomplete_ms),
            ("right_panel_selection", self.right_panel_selection_ms),
            ("right_panel_render", self.right_panel_render_ms),
            ("filter_sort", self.filter_sort_ms),
            ("tree_rebuild", self.tree_rebuild_ms),
            ("drain_results", self.drain_results_ms),
            ("gpu_upload", self.gpu_upload_ms),
            ("index_flush", self.index_flush_ms),
            ("sidebar_render", self.sidebar_render_ms),
            ("grid_render", self.grid_render_ms),
            ("filmstrip_render", self.filmstrip_render_ms),
            ("app_update_other", self.app_update_ms),
        ];
        stages
            .into_iter()
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .unwrap_or(("none", 0.0))
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct InteractionEventRecord {
    pub kind: &'static str,
    pub detail: String,
    pub latency_ms: f64,
}

#[derive(Debug, Clone, Default)]
pub struct CacheDiagnosticsSnapshot {
    pub caching_state: &'static str,
    pub fast_queue_len: usize,
    pub bg_queue_len: usize,
    pub in_flight: usize,
    pub bg_in_flight: usize,
    pub in_flight_finished_while_paused: usize,
    pub completed: usize,
    pub skipped: usize,
    pub failed: usize,
    pub metadata_scans: usize,
    pub disk_hits: u64,
    pub source_decodes: u64,
    pub waiting_gpu_upload: usize,
    pub last_frame_uploads: usize,
    pub last_frame_upload_pixels: u64,
}

/// Milliseconds-since-launch timings for staged asynchronous startup diagnostics.
#[derive(Debug, Clone, Default)]
pub struct StartupTimings {
    pub window_created_ms: Option<f64>,
    pub first_usable_frame_ms: Option<f64>,
    pub cache_init_start_ms: Option<f64>,
    pub cache_init_complete_ms: Option<f64>,
    pub cache_init_duration_ms: Option<f64>,
    pub scan_start_ms: Option<f64>,
    pub scan_complete_ms: Option<f64>,
    pub first_thumbnail_displayed_ms: Option<f64>,
    pub bg_prep_start_ms: Option<f64>,
}

/// Bounded rolling diagnostics recorder for UI frames, interaction latencies, cache state,
/// and lock/IO contention.
pub struct DiagnosticsCollector {
    pub enabled: bool,
    pub started_at: Instant,
    pub frame_seq: u64,
    pub next_event_id: u64,
    pub active_event_id: u64,
    pub frames: VecDeque<FrameTimingSample>,
    pub interaction_log: VecDeque<InteractionEventRecord>,
    pub event_trace: VecDeque<CorrelatedEvent>,
    pub worst_frame_ms: f64,
    pub worst_interaction_ms: f64,

    // Active interaction timestamps (monotone Instant)
    pub pending_thumb_click: Option<(u64, Instant, String)>,
    pub pending_mutation_at: Option<(u64, Instant)>,
    pub last_rendered_inspector_photo: Option<String>,
    pub last_rendered_inspector_open: Option<bool>,
    pub last_selection_change_ms: Option<f64>,
    pub last_mutation_to_next_frame_ms: Option<f64>,
    pub last_click_to_present_ms: Option<f64>,
    pub last_selected_thumb_appear_ms: Option<f64>,
    pub last_viewer_preview_appear_ms: Option<f64>,
    pub last_folder_switch_ms: Option<f64>,
    pub dock_resize_started: Option<Instant>,
    pub last_dock_resize_ms: Option<f64>,

    // Search interaction & async filtering diagnostics
    pub last_search_click_to_focus_ms: Option<f64>,
    pub last_search_option_click_to_state_ms: Option<f64>,
    pub last_query_to_filter_complete_ms: Option<f64>,
    pub last_filter_to_frame_presented_ms: Option<f64>,
    pub pending_filter_completed_at: Option<Instant>,
    pub last_photos_examined: usize,
    pub last_search_locks_held: bool,

    // Staged async startup timing diagnostics
    pub startup: StartupTimings,
}

impl Default for DiagnosticsCollector {
    fn default() -> Self {
        Self::new(false)
    }
}

impl DiagnosticsCollector {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            started_at: Instant::now(),
            frame_seq: 0,
            next_event_id: 1,
            active_event_id: 0,
            frames: VecDeque::with_capacity(MAX_FRAME_SAMPLES),
            interaction_log: VecDeque::with_capacity(MAX_LATENCY_LOG),
            event_trace: VecDeque::with_capacity(MAX_EVENT_TRACE),
            worst_frame_ms: 0.0,
            worst_interaction_ms: 0.0,
            pending_thumb_click: None,
            pending_mutation_at: None,
            last_rendered_inspector_photo: None,
            last_rendered_inspector_open: None,
            last_selection_change_ms: None,
            last_mutation_to_next_frame_ms: None,
            last_click_to_present_ms: None,
            last_selected_thumb_appear_ms: None,
            last_viewer_preview_appear_ms: None,
            last_folder_switch_ms: None,
            dock_resize_started: None,
            last_dock_resize_ms: None,
            last_search_click_to_focus_ms: None,
            last_search_option_click_to_state_ms: None,
            last_query_to_filter_complete_ms: None,
            last_filter_to_frame_presented_ms: None,
            pending_filter_completed_at: None,
            last_photos_examined: 0,
            last_search_locks_held: false,
            startup: StartupTimings::default(),
        }
    }

    fn elapsed_since_launch_ms(&self) -> f64 {
        self.started_at.elapsed().as_secs_f64() * 1000.0
    }

    pub fn mark_window_created(&mut self, dur_ms: f64) {
        if self.startup.window_created_ms.is_none() {
            self.startup.window_created_ms = Some(dur_ms);
            self.log_event(0, "startup_window_created", format!("{:.2}ms", dur_ms));
        }
    }

    pub fn mark_first_usable_frame(&mut self) {
        if self.startup.first_usable_frame_ms.is_none() {
            let ms = self.elapsed_since_launch_ms();
            self.startup.first_usable_frame_ms = Some(ms);
            self.log_event(0, "startup_first_usable_frame", format!("{:.2}ms", ms));
        }
    }

    pub fn mark_cache_init_started(&mut self) {
        if self.startup.cache_init_start_ms.is_none() {
            let ms = self.elapsed_since_launch_ms();
            self.startup.cache_init_start_ms = Some(ms);
            self.log_event(0, "startup_cache_init_start", format!("{:.2}ms", ms));
        }
    }

    pub fn mark_cache_init_completed(&mut self, duration_ms: Option<f64>) {
        if self.startup.cache_init_complete_ms.is_none() {
            let ms = self.elapsed_since_launch_ms();
            self.startup.cache_init_complete_ms = Some(ms);
            self.startup.cache_init_duration_ms = duration_ms;
            self.log_event(
                0,
                "startup_cache_init_complete",
                format!("{:.2}ms (dur={:?}ms)", ms, duration_ms),
            );
        }
    }

    pub fn mark_scan_started(&mut self) {
        if self.startup.scan_start_ms.is_none() {
            let ms = self.elapsed_since_launch_ms();
            self.startup.scan_start_ms = Some(ms);
            self.log_event(0, "startup_scan_start", format!("{:.2}ms", ms));
        }
    }

    pub fn mark_scan_completed(&mut self, photo_count: usize) {
        if self.startup.scan_complete_ms.is_none() {
            let ms = self.elapsed_since_launch_ms();
            self.startup.scan_complete_ms = Some(ms);
            self.log_event(
                0,
                "startup_scan_complete",
                format!("{:.2}ms ({} photos)", ms, photo_count),
            );
        }
    }

    pub fn mark_first_thumbnail_displayed(&mut self) {
        if self.startup.first_thumbnail_displayed_ms.is_none() {
            let ms = self.elapsed_since_launch_ms();
            self.startup.first_thumbnail_displayed_ms = Some(ms);
            self.log_event(0, "startup_first_thumb_displayed", format!("{:.2}ms", ms));
        }
    }

    pub fn mark_bg_prep_started(&mut self) {
        if self.startup.bg_prep_start_ms.is_none() {
            let ms = self.elapsed_since_launch_ms();
            self.startup.bg_prep_start_ms = Some(ms);
            self.log_event(0, "startup_bg_prep_start", format!("{:.2}ms", ms));
        }
    }

    pub fn log_event(&mut self, event_id: u64, stage: &'static str, detail: impl Into<String>) {
        if !self.enabled {
            return;
        }
        let t_ms = self.started_at.elapsed().as_secs_f64() * 1000.0;
        let detail = detail.into();
        if self.event_trace.len() >= MAX_EVENT_TRACE {
            self.event_trace.pop_front();
        }
        self.event_trace.push_back(CorrelatedEvent {
            event_id,
            frame_seq: self.frame_seq,
            t_ms,
            stage,
            detail,
        });
    }

    pub fn begin_interaction_event(&mut self, stage: &'static str, detail: impl Into<String>) -> u64 {
        if !self.enabled {
            return 0;
        }
        let id = self.next_event_id;
        self.next_event_id = self.next_event_id.wrapping_add(1).max(1);
        self.active_event_id = id;
        self.log_event(id, stage, detail);
        id
    }

    pub fn mark_frame_started(&mut self, pass_idx: usize, now: Instant) {
        if !self.enabled {
            return;
        }
        if pass_idx == 0 {
            self.frame_seq = self.frame_seq.wrapping_add(1);
        }
        if let Some((ev_id, mut_at)) = self.pending_mutation_at.take() {
            let ms = now.saturating_duration_since(mut_at).as_secs_f64() * 1000.0;
            self.last_mutation_to_next_frame_ms = Some(ms);
            self.record_interaction("mutation_to_next_frame", format!("ev#{}", ev_id), ms);
            self.log_event(
                ev_id,
                "frame_started",
                format!("pass={} after_mutation={:.2}ms", pass_idx, ms),
            );
        } else if self.active_event_id != 0 {
            self.log_event(
                self.active_event_id,
                "frame_started",
                format!("pass={}", pass_idx),
            );
        }
    }

    pub fn mark_repaint_requested(&mut self, kind: &str, reason: &str) {
        if !self.enabled {
            return;
        }
        let ev_id = self.active_event_id;
        self.log_event(ev_id, "repaint_requested", format!("{} ({})", kind, reason));
    }

    /// Records correlated event trace entries when the user explicitly clicks `Pause Caching`.
    pub fn mark_manual_pause_clicked(&mut self, remaining_total: usize, bg_in_flight: usize) {
        let ev_id = self.begin_interaction_event(
            "pause_clicked",
            format!("remaining={} in_flight={}", remaining_total, bg_in_flight),
        );
        self.log_event(
            ev_id,
            "manual_pause_state_changed",
            "manual_pause=true (sticky until explicit Resume)",
        );
        self.log_event(
            ev_id,
            "background_scheduler_stopped",
            format!(
                "queued={} in_flight={} backfill_paused=true index_flush_paused=true",
                remaining_total, bg_in_flight
            ),
        );
    }

    /// Records correlated event trace entries when the user explicitly clicks `Resume Caching`.
    pub fn mark_manual_resume_clicked(&mut self, remaining_total: usize) {
        let ev_id = self.begin_interaction_event(
            "resume_clicked",
            format!("remaining={}", remaining_total),
        );
        self.log_event(
            ev_id,
            "manual_pause_state_cleared",
            format!("manual_pause=false remaining={}", remaining_total),
        );
    }

    pub fn mark_inspector_rendered(&mut self, photo_key: Option<&str>, panel_open: bool) {
        if !self.enabled {
            return;
        }
        let photo_changed = self.last_rendered_inspector_photo.as_deref() != photo_key;
        let open_changed = self.last_rendered_inspector_open != Some(panel_open);
        if photo_changed || open_changed {
            self.last_rendered_inspector_photo = photo_key.map(|s| s.to_string());
            self.last_rendered_inspector_open = Some(panel_open);
            let ev_id = self.active_event_id;
            self.log_event(
                ev_id,
                "inspector_photo_changed",
                format!(
                    "photo={} open={}",
                    photo_key.unwrap_or("<none>"),
                    panel_open
                ),
            );
        }
    }

    pub fn mark_frame_presented(
        &mut self,
        will_discard: bool,
        selected_photo_key: Option<&str>,
        inspector_open: bool,
        upload_count: usize,
        upload_ms: f64,
        total_ms: f64,
        now: Instant,
    ) {
        if !self.enabled {
            return;
        }
        let ev_id = self.active_event_id;
        if upload_count > 0 {
            self.log_event(
                ev_id,
                "texture_upload_ended",
                format!("count={} dur={:.2}ms", upload_count, upload_ms),
            );
        }
        self.log_event(
            ev_id,
            "frame_ended",
            format!("total={:.2}ms discard={}", total_ms, will_discard),
        );
        if !will_discard {
            if let Some(done_at) = self.pending_filter_completed_at.take() {
                let f2p = now.saturating_duration_since(done_at).as_secs_f64() * 1000.0;
                self.last_filter_to_frame_presented_ms = Some(f2p);
                self.record_interaction("filter_to_frame_presented", "search_grid", f2p);
            }
            let mut presented_detail = format!(
                "sel={} inspector_open={}",
                selected_photo_key.unwrap_or("<none>"),
                inspector_open
            );
            if let Some((click_ev, clicked_at, ref key)) = self.pending_thumb_click {
                if selected_photo_key == Some(key.as_str()) {
                    let ms = now.saturating_duration_since(clicked_at).as_secs_f64() * 1000.0;
                    self.last_click_to_present_ms = Some(ms);
                    self.record_interaction("click_to_present", key.clone(), ms);
                    presented_detail.push_str(&format!(" click_to_present={:.2}ms", ms));
                    self.log_event(click_ev, "frame_presented", presented_detail);
                    self.active_event_id = 0;
                    return;
                }
            }
            if ev_id != 0 {
                self.log_event(ev_id, "frame_presented", presented_detail);
                if self.pending_mutation_at.is_none() {
                    self.active_event_id = 0;
                }
            }
        }
    }

    pub fn push_frame(&mut self, sample: FrameTimingSample) {
        if !self.enabled {
            return;
        }
        if sample.total_frame_ms > self.worst_frame_ms {
            self.worst_frame_ms = sample.total_frame_ms;
        }
        if self.frames.len() >= MAX_FRAME_SAMPLES {
            self.frames.pop_front();
        }
        self.frames.push_back(sample);
    }

    pub fn record_interaction(&mut self, kind: &'static str, detail: impl Into<String>, latency_ms: f64) {
        if !self.enabled {
            return;
        }
        if latency_ms > self.worst_interaction_ms {
            self.worst_interaction_ms = latency_ms;
        }
        if self.interaction_log.len() >= MAX_LATENCY_LOG {
            self.interaction_log.pop_front();
        }
        self.interaction_log.push_back(InteractionEventRecord {
            kind,
            detail: detail.into(),
            latency_ms,
        });
    }

    pub fn mark_thumb_click(&mut self, photo_key: &str, now: Instant) {
        if !self.enabled {
            return;
        }
        let ev_id = self.begin_interaction_event("click_received", format!("thumb={}", photo_key));
        self.pending_thumb_click = Some((ev_id, now, photo_key.to_string()));
    }

    pub fn mark_selection_changed(&mut self, photo_key: &str, now: Instant) {
        if !self.enabled {
            return;
        }
        if let Some((ev_id, clicked_at, ref key)) = self.pending_thumb_click {
            if key == photo_key {
                let ms = now.saturating_duration_since(clicked_at).as_secs_f64() * 1000.0;
                self.last_selection_change_ms = Some(ms);
                self.pending_mutation_at = Some((ev_id, now));
                self.record_interaction("selection_change", photo_key.to_string(), ms);
                self.log_event(
                    ev_id,
                    "selected_photo_changed",
                    format!("{} ({:.2}ms)", photo_key, ms),
                );
                return;
            }
        }
        let ev_id = self.begin_interaction_event("selected_photo_changed", photo_key.to_string());
        self.pending_mutation_at = Some((ev_id, now));
    }

    pub fn mark_selected_thumb_visible(&mut self, photo_key: &str, now: Instant) {
        if !self.enabled {
            return;
        }
        if let Some((ev_id, clicked_at, ref key)) = self.pending_thumb_click {
            if key == photo_key {
                let ms = now.saturating_duration_since(clicked_at).as_secs_f64() * 1000.0;
                self.last_selected_thumb_appear_ms = Some(ms);
                self.record_interaction("selected_thumb_appear", photo_key.to_string(), ms);
                self.log_event(
                    ev_id,
                    "selected_thumb_ready",
                    format!("{} ({:.2}ms)", photo_key, ms),
                );
                self.pending_thumb_click = None;
            }
        }
    }

    pub fn mark_viewer_preview_visible(&mut self, photo_key: &str, click_ms: f64) {
        if !self.enabled {
            return;
        }
        self.last_viewer_preview_appear_ms = Some(click_ms);
        self.record_interaction("viewer_preview_appear", photo_key.to_string(), click_ms);
    }

    pub fn mark_folder_switch(&mut self, folder_label: &str, elapsed: Duration) {
        if !self.enabled {
            return;
        }
        let ms = elapsed.as_secs_f64() * 1000.0;
        self.last_folder_switch_ms = Some(ms);
        self.record_interaction("folder_switch", folder_label.to_string(), ms);
    }

    pub fn mark_search_click_to_focus(&mut self, ms: f64) {
        if !self.enabled {
            return;
        }
        self.last_search_click_to_focus_ms = Some(ms);
        self.record_interaction("search_click_to_focus", "search_box", ms);
        self.log_event(
            self.active_event_id,
            "search_focused",
            format!("{:.2}ms", ms),
        );
    }

    pub fn mark_search_option_changed(&mut self, scope_label: &str, ms: f64) {
        if !self.enabled {
            return;
        }
        self.last_search_option_click_to_state_ms = Some(ms);
        self.record_interaction("search_option_toggle", scope_label.to_string(), ms);
        self.log_event(
            self.active_event_id,
            "search_option_changed",
            format!("scope={} ({:.2}ms)", scope_label, ms),
        );
    }

    pub fn mark_search_filter_completed(
        &mut self,
        query_to_complete_ms: f64,
        photos_examined: usize,
        locks_held: bool,
        completed_at: Instant,
    ) {
        if !self.enabled {
            return;
        }
        self.last_query_to_filter_complete_ms = Some(query_to_complete_ms);
        self.last_photos_examined = photos_examined;
        self.last_search_locks_held = locks_held;
        self.pending_filter_completed_at = Some(completed_at);
        self.record_interaction(
            "query_to_filter_complete",
            format!("examined={} locks={}", photos_examined, locks_held),
            query_to_complete_ms,
        );
        self.log_event(
            self.active_event_id,
            "search_filter_done",
            format!(
                "{:.2}ms examined={} locks_held={}",
                query_to_complete_ms, photos_examined, locks_held
            ),
        );
    }

    pub fn mark_dock_resize_activity(&mut self, active: bool, now: Instant) {
        if !self.enabled {
            return;
        }
        if active {
            if self.dock_resize_started.is_none() {
                self.dock_resize_started = Some(now);
            }
        } else if let Some(started) = self.dock_resize_started.take() {
            let ms = now.saturating_duration_since(started).as_secs_f64() * 1000.0;
            self.last_dock_resize_ms = Some(ms);
            self.record_interaction("dock_or_window_resize", "completed", ms);
        }
    }

    pub fn avg_frame_ms(&self) -> f64 {
        if self.frames.is_empty() {
            return 0.0;
        }
        let sum: f64 = self.frames.iter().map(|f| f.total_frame_ms).sum();
        sum / self.frames.len() as f64
    }

    pub fn rolling_slowest_stage(&self) -> (&'static str, f64) {
        let mut best = ("none", 0.0_f64);
        for f in &self.frames {
            let (name, ms) = f.slowest_stage();
            if ms > best.1 {
                best = (name, ms);
            }
        }
        best
    }

    pub fn reset(&mut self, contention: &ContentionMetrics) {
        self.frames.clear();
        self.interaction_log.clear();
        self.event_trace.clear();
        self.worst_frame_ms = 0.0;
        self.worst_interaction_ms = 0.0;
        self.last_selection_change_ms = None;
        self.last_mutation_to_next_frame_ms = None;
        self.last_click_to_present_ms = None;
        self.last_selected_thumb_appear_ms = None;
        self.last_viewer_preview_appear_ms = None;
        self.last_folder_switch_ms = None;
        self.last_dock_resize_ms = None;
        self.last_search_click_to_focus_ms = None;
        self.last_search_option_click_to_state_ms = None;
        self.last_query_to_filter_complete_ms = None;
        self.last_filter_to_frame_presented_ms = None;
        self.pending_filter_completed_at = None;
        self.last_photos_examined = 0;
        self.last_search_locks_held = false;
        contention.reset();
    }

    pub fn format_summary_report(
        &self,
        cache: &CacheDiagnosticsSnapshot,
        contention: &ContentionSnapshot,
        photo_count: usize,
        people_stats: &PeopleImportStats,
    ) -> String {
        let latest = self.frames.back().cloned().unwrap_or_default();
        let (slow_name, slow_ms) = self.rolling_slowest_stage();
        let people_sources_text = if people_stats.counts_by_source.is_empty() {
            "none".to_string()
        } else {
            people_stats
                .counts_by_source
                .iter()
                .map(|(src, n)| format!("{}={}", src, n))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut report = format!(
            "PicCraft Performance Diagnostics ({} photos)\n\
             Startup (ms): win_create={:?} first_ui={:?} cache_init={:?}->{:?}(dur {:?}) scan={:?}->{:?} first_thumb={:?} bg_prep={:?}\n\
             Frame avg={:.2}ms worst={:.2}ms latest={:.2}ms | slowest stage: {} ({:.2}ms)\n\
             Stages (latest ms): update={:.2} tree={:.2} filter={:.2} drain={:.2} gpu_up={:.2} idx_flush={:.2} sidebar={:.2} rp_sel={:.2} rp_recs={:.2} rp_ac={:.2} rp_ui={:.2} grid={:.2} filmstrip={:.2}\n\
             Interaction (ms): worst={:.2} sel_chg={:?} mut->frm={:?} clk->pres={:?} thumb_ready={:?} viewer_prev={:?} folder_sw={:?} dock_resize={:?}\n\
             Search (ms): click->focus={:?} opt_toggle={:?} query->filter={:?} filter->present={:?} examined={} locks_held={}\n\
             Cache: state={} queued={} (fast_q={} bg_q={}) in_flight={} (bg_in_flt={} paused_fin={}) completed={} hits={} skipped={} failed={} meta_scans={} waiting_up={} uploads={} ({} px) decodes={}\n\
             People Import (read-only, no face coords): photos={} unique_people={} sources=[{}]\n\
             Contention: gen_w={} fast_w={} idx_wait={:.2}ms(max {:.2}ms, hold {:.2}ms, {}x) hash_wait={:.2}ms q_wait={:.2}ms(max {:.2}ms) fast_q_wait={:.2}ms(max {:.2}ms) idx_ser={:.2}ms idx_wr={:.2}ms({}) src_dec={:.2}ms({}) thumb_dec={:.2}ms({})",
            photo_count,
            self.startup.window_created_ms,
            self.startup.first_usable_frame_ms,
            self.startup.cache_init_start_ms,
            self.startup.cache_init_complete_ms,
            self.startup.cache_init_duration_ms,
            self.startup.scan_start_ms,
            self.startup.scan_complete_ms,
            self.startup.first_thumbnail_displayed_ms,
            self.startup.bg_prep_start_ms,
            self.avg_frame_ms(),
            self.worst_frame_ms,
            latest.total_frame_ms,
            slow_name,
            slow_ms,
            latest.app_update_ms,
            latest.tree_rebuild_ms,
            latest.filter_sort_ms,
            latest.drain_results_ms,
            latest.gpu_upload_ms,
            latest.index_flush_ms,
            latest.sidebar_render_ms,
            latest.right_panel_selection_ms,
            latest.right_panel_recs_ms,
            latest.right_panel_autocomplete_ms,
            latest.right_panel_render_ms,
            latest.grid_render_ms,
            latest.filmstrip_render_ms,
            self.worst_interaction_ms,
            self.last_selection_change_ms,
            self.last_mutation_to_next_frame_ms,
            self.last_click_to_present_ms,
            self.last_selected_thumb_appear_ms,
            self.last_viewer_preview_appear_ms,
            self.last_folder_switch_ms,
            self.last_dock_resize_ms,
            self.last_search_click_to_focus_ms,
            self.last_search_option_click_to_state_ms,
            self.last_query_to_filter_complete_ms,
            self.last_filter_to_frame_presented_ms,
            self.last_photos_examined,
            self.last_search_locks_held,
            cache.caching_state,
            cache.fast_queue_len + cache.bg_queue_len,
            cache.fast_queue_len,
            cache.bg_queue_len,
            cache.in_flight,
            cache.bg_in_flight,
            cache.in_flight_finished_while_paused,
            cache.completed,
            cache.disk_hits,
            cache.skipped,
            cache.failed,
            cache.metadata_scans,
            cache.waiting_gpu_upload,
            cache.last_frame_uploads,
            cache.last_frame_upload_pixels,
            cache.source_decodes,
            people_stats.photos_with_people,
            people_stats.unique_people_names,
            people_sources_text,
            contention.active_gen_workers,
            contention.active_fast_workers,
            contention.index_lock_wait_ms,
            contention.index_lock_max_wait_ms,
            contention.index_lock_hold_ms,
            contention.index_lock_acquires,
            contention.hashes_lock_wait_ms,
            contention.queue_lock_wait_ms,
            contention.queue_lock_max_wait_ms,
            contention.fast_queue_lock_wait_ms,
            contention.fast_queue_lock_max_wait_ms,
            contention.index_serialize_ms,
            contention.index_write_ms,
            contention.index_flush_count,
            contention.source_decode_ms,
            contention.source_decode_count,
            contention.cached_thumb_decode_ms,
            contention.cached_thumb_decode_count,
        );
        if !self.event_trace.is_empty() {
            report.push_str("\nRecent Correlated Events:\n");
            for ev in self.event_trace.iter().rev().take(16).rev() {
                report.push_str(&format!(
                    "  ev#{} f#{} {:.2}ms {} {}\n",
                    ev.event_id, ev.frame_seq, ev.t_ms, ev.stage, ev.detail
                ));
            }
        }
        report
    }

    pub fn show_overlay(
        &mut self,
        ctx: &egui::Context,
        cache: &CacheDiagnosticsSnapshot,
        contention: &ContentionMetrics,
        photo_count: usize,
        people_stats: &PeopleImportStats,
    ) {
        if !self.enabled {
            return;
        }
        let snap = contention.snapshot();
        let latest = self.frames.back().cloned().unwrap_or_default();
        let (slow_name, slow_ms) = self.rolling_slowest_stage();
        let mut open = self.enabled;
        let mut reset_clicked = false;
        let mut copy_clicked = false;

        // The panel is dark, so its title, close button and buttons need the dark theme's colors too.
        let app_style = ctx.style();
        let mut dark = (*app_style).clone();
        dark.visuals = egui::Visuals::dark();
        dark.visuals.override_text_color = Some(Color32::from_rgb(232, 238, 244));
        ctx.set_style(dark);

        egui::Window::new("Performance Diagnostics")
            .open(&mut open)
            .resizable(true)
            .default_width(430.0)
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(Color32::from_rgba_unmultiplied(24, 28, 34, 238))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(80, 110, 140)))
                    .rounding(Rounding::same(6.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Frame: avg {:.1}ms | max {:.1}ms | last {:.1}ms",
                            self.avg_frame_ms(),
                            self.worst_frame_ms,
                            latest.total_frame_ms
                        ))
                        .strong()
                        .size(12.0),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Reset").clicked() {
                            reset_clicked = true;
                        }
                        if ui.small_button("Copy").clicked() {
                            copy_clicked = true;
                        }
                    });
                });
                ui.label(
                    egui::RichText::new(format!(
                        "Slowest stage (rolling): {} ({:.2} ms)  •  {} photos",
                        slow_name, slow_ms, photo_count
                    ))
                    .color(if slow_ms > 16.0 {
                        Color32::from_rgb(255, 190, 95)
                    } else {
                        Color32::from_rgb(130, 225, 160)
                    })
                    .size(11.5),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "Startup: win {} | 1st UI {} | cache {}→{} ({}) | scan {}→{} | 1st thumb {} | bg prep {}",
                        fmt_opt_ms(self.startup.window_created_ms),
                        fmt_opt_ms(self.startup.first_usable_frame_ms),
                        fmt_opt_ms(self.startup.cache_init_start_ms),
                        fmt_opt_ms(self.startup.cache_init_complete_ms),
                        fmt_opt_ms(self.startup.cache_init_duration_ms),
                        fmt_opt_ms(self.startup.scan_start_ms),
                        fmt_opt_ms(self.startup.scan_complete_ms),
                        fmt_opt_ms(self.startup.first_thumbnail_displayed_ms),
                        fmt_opt_ms(self.startup.bg_prep_start_ms),
                    ))
                    .size(10.5)
                    .color(Color32::from_rgb(175, 210, 240)),
                );
                ui.separator();

                ui.label(egui::RichText::new("1. UI Frame Breakdown (ms)").strong().size(11.5));
                ui.monospace(format!(
                    "update:{:5.1} tree:{:5.1} filter:{:5.1} drain:{:5.1}\n\
                     gpu_up:{:5.1} idx:{:5.1} side:{:5.1} grid:{:5.1}\n\
                     rp_sel:{:5.1} rp_rec:{:5.1} rp_ac:{:5.1} rp_ui:{:5.1}",
                    latest.app_update_ms,
                    latest.tree_rebuild_ms,
                    latest.filter_sort_ms,
                    latest.drain_results_ms,
                    latest.gpu_upload_ms,
                    latest.index_flush_ms,
                    latest.sidebar_render_ms,
                    latest.grid_render_ms,
                    latest.right_panel_selection_ms,
                    latest.right_panel_recs_ms,
                    latest.right_panel_autocomplete_ms,
                    latest.right_panel_render_ms,
                ));
                ui.separator();

                ui.label(egui::RichText::new("2. Interaction Latency (ms)").strong().size(11.5));
                ui.monospace(format!(
                    "worst:{:5.1} sel:{:5} mut->frm:{:5} clk->pres:{:5}\n\
                     thumb:{:5} viewer:{:5} folder:{:5} dock/win:{:5}\n\
                     srch_foc:{:5} srch_opt:{:5} q->flt:{:5} flt->prs:{:5}\n\
                     srch_examined:{} locks_held:{}",
                    self.worst_interaction_ms,
                    fmt_opt_ms(self.last_selection_change_ms),
                    fmt_opt_ms(self.last_mutation_to_next_frame_ms),
                    fmt_opt_ms(self.last_click_to_present_ms),
                    fmt_opt_ms(self.last_selected_thumb_appear_ms),
                    fmt_opt_ms(self.last_viewer_preview_appear_ms),
                    fmt_opt_ms(self.last_folder_switch_ms),
                    fmt_opt_ms(self.last_dock_resize_ms),
                    fmt_opt_ms(self.last_search_click_to_focus_ms),
                    fmt_opt_ms(self.last_search_option_click_to_state_ms),
                    fmt_opt_ms(self.last_query_to_filter_complete_ms),
                    fmt_opt_ms(self.last_filter_to_frame_presented_ms),
                    self.last_photos_examined,
                    self.last_search_locks_held,
                ));
                ui.separator();

                ui.label(egui::RichText::new("3. Cache & Upload State").strong().size(11.5));
                ui.monospace(format!(
                    "state:{} q:{} (f:{} bg:{}) in_flt:{} (bg:{} p_fin:{})\n\
                     done:{} hits:{} skip:{} fail:{} meta_scans:{}\n\
                     wait_up:{} up/f:{} ({} px) decodes:{}",
                    cache.caching_state,
                    cache.fast_queue_len + cache.bg_queue_len,
                    cache.fast_queue_len,
                    cache.bg_queue_len,
                    cache.in_flight,
                    cache.bg_in_flight,
                    cache.in_flight_finished_while_paused,
                    cache.completed,
                    cache.disk_hits,
                    cache.skipped,
                    cache.failed,
                    cache.metadata_scans,
                    cache.waiting_gpu_upload,
                    cache.last_frame_uploads,
                    cache.last_frame_upload_pixels,
                    cache.source_decodes,
                ));
                ui.separator();

                ui.label(egui::RichText::new("4. Lock & I/O Contention").strong().size(11.5));
                ui.monospace(format!(
                    "workers: gen={} fast={} | idx_lock wait:{:.1}ms(max {:.1}ms) hold:{:.1}ms\n\
                     q_wait:{:.1}ms(max {:.1}ms) fast_q:{:.1}ms | idx_ser:{:.1}ms wr:{:.1}ms ({}x)\n\
                     src_dec:{:.1}ms({}) thumb_dec:{:.1}ms({}) disk_rw:{:.1}/{:.1}ms",
                    snap.active_gen_workers,
                    snap.active_fast_workers,
                    snap.index_lock_wait_ms,
                    snap.index_lock_max_wait_ms,
                    snap.index_lock_hold_ms,
                    snap.queue_lock_wait_ms,
                    snap.queue_lock_max_wait_ms,
                    snap.fast_queue_lock_wait_ms,
                    snap.index_serialize_ms,
                    snap.index_write_ms,
                    snap.index_flush_count,
                    snap.source_decode_ms,
                    snap.source_decode_count,
                    snap.cached_thumb_decode_ms,
                    snap.cached_thumb_decode_count,
                    snap.disk_read_ms,
                    snap.disk_write_ms,
                ));

                ui.separator();
                ui.label(
                    egui::RichText::new("5. People Metadata Import (read-only)")
                        .strong()
                        .size(11.5),
                );
                let sources_line = if people_stats.counts_by_source.is_empty() {
                    "none yet".to_string()
                } else {
                    people_stats
                        .counts_by_source
                        .iter()
                        .map(|(src, n)| format!("{}: {}", src, n))
                        .collect::<Vec<_>>()
                        .join("  |  ")
                };
                ui.monospace(format!(
                    "photos_with_people: {}  |  unique_names: {}\nsources: {}",
                    people_stats.photos_with_people,
                    people_stats.unique_people_names,
                    sources_line,
                ));

                if !self.event_trace.is_empty() {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new("6. Correlated Event Trace").strong().size(11.5));
                    egui::ScrollArea::vertical()
                        .id_salt("diag_event_trace")
                        .max_height(100.0)
                        .show(ui, |ui| {
                            for ev in self.event_trace.iter().rev().take(12) {
                                ui.monospace(format!(
                                    "ev#{:<3} f#{:<4} {:7.1}ms {:22} {}",
                                    ev.event_id, ev.frame_seq, ev.t_ms, ev.stage, ev.detail
                                ));
                            }
                        });
                }
                ui.allocate_space(Vec2::new(1.0, 1.0));
            });

        ctx.set_style(app_style);

        self.enabled = open;
        if copy_clicked {
            let report = self.format_summary_report(cache, &snap, photo_count, people_stats);
            ctx.copy_text(report);
        }
        if reset_clicked {
            self.reset(contention);
        }
    }
}

fn fmt_opt_ms(v: Option<f64>) -> String {
    match v {
        Some(ms) => format!("{:.1}", ms),
        None => "-".to_string(),
    }
}
