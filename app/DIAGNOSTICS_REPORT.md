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
