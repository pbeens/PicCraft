# PicCraft UI Responsiveness Diagnostics Report (56,760-Photo Library)

This report records the `Instant`-instrumented measurements collected via PicCraft's diagnostic mode (`--diagnostics` / `Tools -> Performance Diagnostics`) across Scenarios A, B, C, and D on a 56,760-photo library (~40% tagged, 284 folders including a 75-photo small folder, and a 56,760-entry `library-index.json` cache index).

## 1. Diagnosed Root Causes (Measured BEFORE Fix)

1. **Per-frame full-library tag recommendation recomputation (`app.rs` -> `tags.rs` `CoOccurrenceRecommender::recommend`) — Primary UI-Thread Blocker**:
   - Whenever the Right Inspector panel was open and a photo was selected, `update()` rescanned all **56,760 photos on every single UI frame** (including hover, scroll, dock resize, and minimize/maximize).
   - Inside a small 75-photo folder (Scenario C), it was **even slower (`253.09 ms/frame`)** because `folder_key_is_within` normalized 56,760 folder paths twice per frame.
2. **Per-frame full-library autocomplete scan (`app.rs` -> `tags.rs` `autocomplete_tags`)**:
   - Whenever tag input text was non-empty, every frame scanned all 56,760 photos (`85.61 ms/frame`).
3. **Per-frame O(N) selection lookups (`app.rs` `selected_photos_in_library` & footer `picked_photo`)**:
   - Scanned all 56,760 photos on every frame just to resolve 1 selected photo (`14.6–15.4 ms/frame`).
4. **Continuous 60 FPS `egui::Spinner` repaint loop (`app.rs` footer activity pill)**:
   - `egui::Spinner::new()` internally calls `ctx.request_repaint()` on every frame. Combined with `130–270 ms` synchronous frames above, the UI thread stayed saturated at ~100% of one CPU core even after background caching stopped, queuing clicks and dock/window resize events behind multi-second frame backlogs.
5. **56,760-entry `library-index.json` exclusive `Mutex` hold during serialization (`disk_cache.rs`)**:
   - Holding `Mutex<DiskCacheIndex>` while running `serde_json::to_string` over 56,760 entries (15.3 MB JSON) blocked readers for **`515.64 ms`**, including UI-thread `is_likely_disk_hit(..., Preview)` lookups.

## 2. Before vs. After Measurements (56,760 Photos, Debug Profile)

| Scenario | BEFORE (Every UI Frame) | Slowest Stage (BEFORE) | AFTER (Cold Click + Folder Switch) | AFTER (Dock / Resize / Hover / Steady Frame) |
|---|---|---|---|---|
| **A. Caching active (56,760 photos)** | **131.53 ms** (+515.64 ms index lock) | `rp_recs` (99.87 ms) + `index.lock` (515.64 ms) | **16.83 ms** (`rp_recs` 0.02 ms, `rp_sel` 0.007 ms) | **0.07 ms** |
| **B. Caching idle + tag typing (56,760 photos)** | **213.08 ms** | `rp_recs` (96.39 ms) + `rp_ac` (85.61 ms) | **16.01 ms** (`rp_recs` 0.00 ms, `rp_ac` 0.051 ms) | **0.04 ms** |
| **C. Small folder (75 photos in 56k library)** | **271.65 ms** | `rp_recs` (253.09 ms) | **4.93 ms** (`rp_recs` 1.53 ms, `rp_sel` 0.001 ms) | **0.02 ms** |
| **D. Large library / All Photos (56,760 photos)** | **142.77 ms** | `rp_recs` (107.42 ms) + `rp_sel` (15.41 ms) | **16.06 ms** (`rp_recs` 0.01 ms, `rp_sel` 0.001 ms) | **0.03 ms** |
| **Index serialization lock contention (56,760 entries)** | **515.64 ms** exclusive `Mutex` hold | `DiskCache::index.lock()` | **0.0003 ms** concurrent `RwLock` read (and paused during interaction) | **0.0003 ms** |

## 3. Targeted Code Changes

- `app/src/diagnostics.rs`, `app/src/main.rs`, `app/src/app.rs`, `app/src/image_loader.rs`, `app/src/disk_cache.rs`: Added opt-in `--diagnostics` flag and `Tools -> Performance Diagnostics` menu toggle with bounded rolling buffers (120 frame samples, 64 interaction events), lock-free atomic contention metrics, and live overlay with Copy/Reset.
- `app/src/tags.rs`: Added `CoOccurrenceIndex::build_library` (built once per library/tag generation) + `update_selected_folder` (scans only photos inside the selected folder), `photo_may_have_tags` fast skip, `autocomplete_tags_with_counts`, and fast `is_sample_only_tag`.
- `app/src/app.rs`: Added O(1) `photo_index_by_key` for footer/selection/folder pruning, memoized Right Inspector recommendations and autocomplete, and replaced 60 FPS `egui::Spinner` with a calm low-frequency painted dot indicator.
- `app/src/disk_cache.rs` & `app/src/image_loader.rs`: Switched `DiskCache::index` from `Mutex` to `RwLock` (serializing under a shared read lock), added `cached_preview_hashes` so UI-thread `is_likely_disk_hit` never locks `index`, and deferred periodic 15s `library-index.json` flushes while background caching is paused for interaction. Existing cache format (`thumbs/`, `previews/`, `library-index.json` v3) is 100% preserved.

---

## 4. Search Options, Off-UI-Thread Search & Pause Semantics Verification (91,000-Photo Library, 2026-12-11)

### Root Causes Diagnosed
1. **Three synchronous 91k-photo passes on the UI thread per keystroke or Search Option toggle**: `ensure_filtered_cache`, `ensure_search_folder_counts`, and `refresh_tag_summaries_if_needed` each iterated all 91,000 photos on the UI thread and called `ordinary_tags_for_photo` + `effective_people_for_photo` (allocating per-photo `HashSet` + `Vec` buffers), while Search Option toggles also wrote `watchedfolders.json` synchronously on the click frame.
2. **Paused remaining counter ticking down during `"Caching paused for interaction"`**: Already-running background workers finishing their current JPEG decode decremented `remaining_total`/`remaining_selected` directly while `bg_paused == true` without separating in-flight completions from paused queued work.
3. **Search interaction not pausing background caching**: Clicking/focusing the search box, typing, or toggling Search Options did not call `notify_user_interaction`, allowing background workers and people-metadata backfill to compete with interactive searching.

### Targeted Fixes Applied
- **`app/src/search_engine.rs` (`SearchIndexSnapshot` + `AsyncSearchWorker`)**: Built a pre-lowercased immutable `Arc<SearchIndexSnapshot>` (reused across all keystrokes and Search Option toggles) and moved large-library (`> 2,000` photos) filtering, sorting, folder-count aggregation, and search-scoped tag summaries onto a single-flight off-UI-thread worker with instant epoch superseding, zero `DiskCache`/`TagStore`/`library-index.json` locks (`locks_held = false`), and coherent single-frame atomic result publication (zero blank intermediate grids).
- **`app/src/model.rs` & `app/src/app.rs`**: Updated the visible toolbar scope indicator so it displays `Default (5)` only for the default field set and immediately names customized fields (never saying `Default` when customized), added a clear `Reset to Default` button, paused background caching/warming/people backfill during search focus/typing/options editing, deferred config saves off the click frame, and logged `search_click_to_focus`, `search_option_toggle`, `query_to_filter_complete`, `filter_to_frame_presented`, `photos_examined`, and `locks_held` in Performance Diagnostics.
- **`app/src/image_loader.rs` & `app/src/diagnostics.rs`**: Froze `paused_display_snapshot` on pause entry so paused remaining/completed counters remain completely stable while already-running in-flight jobs finish (`finishing N in flight` / `N in-flight finished` shown separately in the footer), separated `queued`, `in_flight`, `bg_in_flight`, `completed`, `disk_hits`, `skipped`, `failed`, and `metadata_scans` counters, and updated all totals atomically when caching resumes.

### Measured Results Across All 6 Scenarios (91,000 Photos, Debug Profile, `verify_six_scenarios_small_medium_91k_active_paused_and_completed`)

| Scenario | Library / Folder Scope | Measured Latency | Photos Examined | Cache State & Locks Held |
|---|---|---|---|---|
| **1. Small folder** | 50 photos (in 91k library) | **38.45 ms** (`< 250 ms`) | 91,000 (snapshot) | `locks_held = false` |
| **2. Medium folder** | 4,000 photos (in 91k library) | **33.94 ms** (`< 250 ms`) | 91,000 (snapshot) | `locks_held = false` |
| **3. Full 91k library (Folder Name ON / OFF)** | 91,000 photos (`Event_010`) | **35.80 ms** ON / **18.29 ms** OFF | 91,000 | `locks_held = false`, 200 -> 0 results & counts coherently |
| **4. Caching active -> search/option pause** | Active workers -> `notify_user_interaction` | **0.023 ms** pause transition | — | Background workers, warming, backfill & index flushes paused immediately |
| **5. Caching paused during interaction** | 2 in-flight jobs finishing while paused | **0 ms** counter drift (stable `500 -> 500`, atomic `498` on resume) | — | `PausedForInteraction`, `"finishing N in flight"` / `"N in-flight finished"` shown separately |
| **6. Caching completed (Idle)** | 91,000 photos (`People`-only query) | **6.88 ms** (`< 250 ms`) | 91,000 | `Idle`, `locks_held = false`, 910 matches |

*Note*: One-time `SearchIndexSnapshot::build` over 91,000 photos measured `481.6 ms` in unoptimized debug mode (built once per library/tag generation and reused across every subsequent search query and Search Option toggle with `0 ms` rebuild).

---

## 5. Multi-Scale Responsiveness Safeguards, Off-Thread Backfill & Banner Verification (91,000-Photo Library, 2026-12-11)

### Additional UI-Thread Blockers Identified & Fixed
1. **Synchronous 91k-photo people-backfill candidate scan on `ScanMessage::Finished` (`image_loader.rs`)**: `start_people_backfill` previously called `disk_cache.photos_needing_people_backfill(photos)` synchronously on the UI thread (acquiring `index.read()` and hashing all 91,000 paths). Moved candidate enumeration completely inside the low-priority backfill worker thread with live `people_backfill_active` / `people_backfill_remaining` atomics for the top banner.
2. **Synchronous first-search `SearchIndexSnapshot::build` (`app.rs`)**: Moved `SearchIndexSnapshot::build` onto a dedicated background thread (`start_async_search_snapshot_build`, pre-warmed after `ScanMessage::Finished` and refreshed lazily off-UI-thread) so even the very first search on 91,000 photos avoids the one-time `~480 ms` build on the UI thread.
3. **Background worker contention & unthrottled interactions (`image_loader.rs`, `app.rs`)**: Lowered default background generation concurrency from `(cores / 2).clamp(2, 4)` to `(cores / 3).clamp(1, 2)`, added explicit manual **`Pause Caching` / `Resume Caching`** (`set_manual_pause`) surfaced on the top preparation banner and `Tools -> Performance`, and wired `notify_user_interaction` into thumbnail-slider resizing (with debounced saves on drag stop), every folder tree expand/collapse action, and Inspector toggles.

### Measured Results (`benchmark_multi_scale_interactions_across_caching_states`, 91,000 Photos, Debug Profile)

| Caching State | Thumbnail Resize | Folder Expand + Collapse | Thumbnail Select + Inspector | Virtualized Scroll (91k) | Search-Option Toggle (91k) |
|---|---|---|---|---|---|
| **Active -> Auto-Paused** | **0.052 ms** | **0.058 ms** | **0.083 ms** | **0.000 ms** | **8.00 ms** |
| **Manually Paused** | **0.002 ms** | **0.033 ms** | **0.021 ms** | **0.000 ms** | **6.72 ms** |
| **Completed (Idle)** | **0.002 ms** | **0.026 ms** | **0.017 ms** | **0.001 ms** | **7.52 ms** |

All measured operations across small (50), medium (4,000), and full 91,000-photo libraries complete well within the `< 250 ms` interactive target (`0.000–8.00 ms`), so the opt-in `Tools -> Performance -> Finish library preparation before browsing` fallback mode remains **disabled by default** while staying one click away when desired.

---

## 6. Sticky Manual Pause Root-Cause Diagnosis, Event Tracing & Banner Consolidation (2026-12-11)

### Root Cause Diagnosed
- When the user pressed the mouse button over `Pause Caching` in the top banner, Pass 0 immediately detected `pointer.any_pressed()` and called `notify_user_interaction(frame_now)`, transitioning `CachingActivityState` from `Active` to `PausedForInteraction` **before** the banner rendered.
- Because `build_prep_banner_info` previously mapped both `PausedForInteraction` and `PausedManually` to a single `PrepBannerState::Paused` variant, the `Pause Caching` button was swapped out for `Resume Caching` on pointer-down—causing pointer-release to either swallow the click or fire `Resume Caching`, after which the `750 ms` idle timer resumed background caching automatically.

### Targeted Fixes & Event Tracing
- **Single Authoritative Pause State (`image_loader.rs`)**: Shared `manual_pause: Arc<AtomicBool>` directly between `ImageCache` (banner, `trickle_background_thumbnails_fast`, `prefetch_photo`, `update_interaction_state`, counters) and `PriorityWorkQueue::pop_next_for_pool(true)`, keeping `people_backfill_pause` and `DiskCache` index flushes paused and queued counts frozen (`paused_display_snapshot`) with in-flight jobs reported separately until `set_manual_pause(false)` is explicitly called.
- **Decoupled Banner State & Non-Overlapping Controls (`app.rs`)**: Split `PrepBannerState::PausedManually` (headline `"Caching paused manually — click Resume Caching to continue."`) from `PrepBannerState::PausedForInteraction`, reserved the right-side button strip before wrapped left-side status text, and drove the stable-ID `Pause Caching` / `Resume Caching` button strictly from `is_manually_paused` so transient interaction pauses never swap the button during a click.
- **Lifecycle Event Tracing (`diagnostics.rs`, `app.rs`)**: Added correlated event trace recording for `pause_clicked`, `manual_pause_state_changed`, `background_scheduler_stopped`, `resume_clicked`, and `manual_pause_state_cleared`.
- **Single Caching Status Display (`app.rs`)**: Removed the duplicate caching pill, spinner/dot, progress bar, remaining count, `img/s`, ETA, and cache totals from the bottom status bar so the top Library Preparation banner is the sole caching-status indicator.
- **Verification**: `sticky_manual_pause_survives_seconds_interactions_folder_changes_and_worker_completions` proves manual pause holds for `> 2.2 s` (55× longer than the `40 ms` idle timer) across scrolling, thumbnail clicks, folder switches, search changes, repaints, and in-flight worker completions with zero queued-count drift and zero new background jobs popped until explicit `Resume Caching`, after which normal interaction-aware pause/resume resumes cleanly.

---

## 7. Startup Responsiveness & Non-Blocking Library Preparation (`2026-12-11`)

- **Measured Root Causes of >5 s Startup Freeze / Windows "Not Responding"**:
  1. `PicCraftApp::new` called `ImageCache::new_with_ctx` -> `DiskCache::new_with_metrics` synchronously on the UI thread before Frame 0 could paint, deserializing the `34.6 MB` `library-index.json` (~91k entries) and walking all ~91k files in `thumbs/` via NTFS `read_dir` + `metadata()` (4–8 s on the main thread).
  2. `PicCraftApp::new` registered filesystem watchers (`watch_service.sync_watched_folders`) and spawned directory scanning before Frame 0 finished presenting.
  3. On `ScanMessage::Finished` (91k photos), the UI thread synchronously called `tag_store.load_for_photos`, `indexed_embedded_keywords`, `indexed_imported_people`, and `recalculate_remaining`, hashing 91k paths 3× and reading `.piccraft.json` sidecars on the UI thread.
  4. Closing mid-initialization lacked cooperative cancellation and could risk writing an incomplete `library-index.json`.
- **Staged Async Architecture Implemented**:
  - **Stage 0 (Frame 0, UI thread only)**: `PicCraftApp::new` creates `ImageCache::new_async_with_ctx` (`DiskCache::new_deferred`, returning in `< 1 ms` with zero disk/JSON work) and renders the full interactive window immediately with the calm `"Preparing library…"` indeterminate banner.
  - **Stage 1 (Post-Frame-0 background init)**: After Frame 0 presents (`startup_first_frame_rendered`), Frame 1 launches `start_async_cache_init()` (low-priority background thread running `run_deferred_init()`), `scan_library_streaming_cancellable` (prioritizing `last_selected_folder`), and `watch_service.sync_watched_folders`.
  - **Stage 2 (Off-UI-thread hydration)**: When cache init + scan complete, `start_async_hydration` computes `IndexedPhotoFast`, embedded keywords, imported people, and `.piccraft.json` sidecar preloading (`preload_sidecars_for_photos`) off the UI thread and applies the resulting `HydrationBundle` in milliseconds.
  - **Stage 3 (Configurable Grace Period -> Cooperative Background Caching)**: `can_start_background_preparation(...)` keeps low-priority background thumbnail warming and metadata backfill deferred until UI ready + cache init + scan + hydration + `AppConfig::startup_grace_period_secs` (default `3.0 s`, selectable `2–5 s` in `Tools -> Performance -> Startup Grace Period`) have elapsed, while first-screen visible thumbnails load immediately through the fast lane.
  - **Cooperative Cancellation & Clean Shutdown**: `close_requested()` and `eframe::App::on_exit` set `shutdown_cancel`, cancel cache init/scanner/hydration/backfill, shut down and join worker pools via `ImageCache::shutdown_now()`, and guard `DiskCache::flush_index()` with `is_initialized()` so closing mid-startup never hangs or overwrites an existing `library-index.json`.
- **Startup Timing Diagnostics**: Added `StartupTimings` to `DiagnosticsCollector` (displayed in the `--diagnostics` overlay and `Copy` summary report) tracking `window_created_ms`, `first_usable_frame_ms`, `cache_init_start_ms`, `cache_init_complete_ms`, `cache_init_duration_ms`, `scan_start_ms`, `scan_complete_ms`, `first_thumbnail_displayed_ms`, and `bg_prep_start_ms`.
- **Automated Verification (`100/100` tests passing)**:
  - `disk_cache::tests::deferred_disk_cache_init_is_non_blocking_and_cancels_without_corrupting_index`
  - `image_loader::tests::async_startup_and_clean_shutdown_during_preparation`
  - `app::tests::startup_grace_period_banner_and_timing_diagnostics`

---

## 8. Hash-Sharded Cache Layout & Resumable Migration Verification (`2026-12-11`)

- **Target Layout**: `cache/thumbs/<xx>/<full-hash>.jpg` and `cache/previews/<xx>/<full-hash>.jpg`, where `<xx>` is strictly the first two lowercase hex characters (`00`..`ff`, max 256 top-level directories per tier) of the unchanged 128-bit cache hash (`compute_cache_key` untouched).
- **Non-Destructive Dual-Layout & Crash Safety**:
  - `resolve_existing_artifact_path` checks the sharded path first and falls back to the legacy flat path (`load_or_generate` transparently retries the sharded path if concurrent migration renames a flat file mid-read). All new writes use the sharded path.
  - `library-index.json` migrates in place (`v3/v4 -> v5`, zero invalidation), while a small atomic `cache/layout-state.json` checkpoints `NotStarted` / `InProgress` / `Complete` / `Interrupted` every 500 files so crashes or `Cancel / Defer` resume cleanly on next launch.
  - Background migration runs strictly off the UI thread AFTER Frame 0, async cache init, scan, hydration, and the startup grace period, yielding immediately whenever user interaction or visible thumbnail requests are active (`migration_yield`).
- **Measured 20,000-File NTFS Migration Benchmark (`large_cache_20000_files_non_blocking_startup_interrupt_resume_and_zero_regeneration`)**:
  - Legacy flat cache seeded with **20,000 files** (`19,800` thumbnails + `200` previews spanning all 256 hex shards `00`..`ff`):
  - `DiskCache::new_deferred` (UI thread): **`0.06 ms`**
  - `run_deferred_init()` (off UI thread): **`52.1 ms`**
  - Phase 1 (first `5,000` files -> interrupted mid-run -> browsing verified across mixed layout): **`2,189.4 ms`**
  - Phase 2 (fresh restart detecting `Interrupted` -> resumed remaining `15,000` files -> `Complete`): **`6,043.5 ms`** (`~2,480 files/s`)
  - Final shard directories: **`256`** (`0` legacy flat files remaining)
  - Source image decodes / thumbnail regenerations: **`0`**
  - Disk-byte accounting delta vs `measure_owned_disk_cache_bytes`: **`0` bytes**
- **Automated Verification (`105/105` tests passing)**:
  - `disk_cache::tests::sharded_layout_calculation_dual_lookup_new_writes_and_cache_key_stability`
  - `disk_cache::tests::migration_handles_interrupt_resume_duplicates_corrupt_missing_separate_dirs_and_size_accounting`
  - `disk_cache::tests::large_cache_20000_files_non_blocking_startup_interrupt_resume_and_zero_regeneration`
  - `cache_maintenance::tests::maintenance_stats_verify_orphan_cleanup_and_backup_understand_both_flat_and_sharded_layouts`
  - `app::tests::cache_migration_banner_status_is_distinct_from_photo_caching`
