# PicCraft — Prioritized Feature Roadmap (`tasks.md`)

This roadmap organizes every major feature from our target desktop photo organizer into clear, incremental milestones so we can build and test piece by piece in Rust. Any ad-hoc tasks, architecture decisions, or refinements requested along the way are also logged here so everything stays tracked for documentation and website changelog purposes.

---

## Completed in Milestone 1 (Current Build)

- [x] **Core Desktop Shell**: Classic light-toned top menu bar (`File`, `View`, `Folder`, `Tools`, `Help`), primary toolbar, resizable left sidebar, center canvas, and bottom status bar with thumbnail size slider.
- [x] **Folder Tree View**: Hierarchical `Tree View`, `Flat Folder View`, and `Simplified Tree` modes with expand/collapse folders and live photo counts.
- [x] **Watch List & Folder Manager**: Add folders via native OS folder picker or path input, choose **Scan Always** (live filesystem watching) or **Scan Once**, remove folders safely without deleting disk files, and persist the watch list automatically.
- [x] **Library Thumbnail Grid**: Responsive multi-column grid with background thumbnail decoding, double-outline selection highlight, filename captions, live search filter, and sorting by Name / Date / Size (with reverse order).
- [x] **Photo Viewer**: Full-canvas viewer with `← Back to Library`, Previous/Next navigation, mouse-wheel & button zoom (`Fit`, `100%`, `-`, `+`), click-drag pan, 90° preview rotation, bottom filmstrip, and collapsible Photo Properties panel.
- [x] **Headless Screenshot Check**: `--screenshot <file.png>` flag for automated visual verification.

---

## Completed User-Requested Enhancements & Refinements

Tasks and improvements requested after the initial Milestone 1 build (tracked here for project documentation and website release notes):

- [x] **Cross-Platform Versioned JSON Storage Architecture (`STORAGE_DESIGN.md`)**: Reviewed the existing `watchedfolders.json` persistence, kept its filename and OS-native config location intact with a backward-compatible `"version": 1` field, replaced the planned `.piccraft.ini` idea with a unified versioned JSON strategy separating app config, regenerable cache/index data, virtual albums, and lazy per-folder `.piccraft.json` metadata/edit sidecars with portable paths, and mapped milestone ownership for each file type.
- [x] **Tree View Shared-Parent Hierarchy Refactor**: Rebuilt Tree View around a normalized, case-insensitive path trie so separately watched sibling and nested folders group once under their shared filesystem parents (without falsely marking unwatched parents as watched), preserved Flat View and Simplified Tree behavior, added exact path-boundary subtree filtering, preserved expand/collapse and selection state across rebuilds, and added unit tests covering sibling folders, nested folders, case/slash/trailing-separator variants, watched parent + child, and unrelated similarly named folders.
- [x] **Multi-Folder Watch List Selection**: Upgraded the toolbar, sidebar, File menu, and Folder Manager `Browse...` dialog to support selecting multiple folders at once (`Ctrl`/`Shift`-click), added a staged multi-folder review list and semicolon-separated path input in Folder Manager, added batch watch-list merging/deduplication with automatic shared-parent selection in Tree View, and added unit tests.
- [x] **Verified Layout & Scaling Mechanics (`MECHANICS.md` & `mechanics.json`)**: Extracted exact UI metrics, watched-folder/scan-list rules, the 4:1 exponential library thumbnail slider curve, and the Photo Viewer piecewise `Fit -> 1:1 -> 400%` zoom curve from the target program and wired both scaling curves into the Rust build.
- [x] **Browsing-First Thumbnail cache Pipeline**: Replaced on-the-fly full decoding with a persistent, prioritized, bounded-concurrency **Thumbnail cache** in the OS cache directory (`thumbs/`, `previews/`, and versioned `library-index.json`). Library browsing renders small cached thumbnails (`<= 320 px`) in a virtualized grid (prioritizing visible rows, then nearby rows, then lazy background warming); Photo Viewer renders medium-resolution cached previews with a configurable long-edge limit (`1600`, `2048`, or `3072 px`) and never loads full-resolution originals unless the user explicitly clicks `Inspect Original`; includes bounded GPU LRU eviction, memory/pixel safety limits for huge images, live status-bar progress reporting, graceful corrupt/unsupported error handling, and full unit test coverage.
- [x] **Selected-Folder Thumbnail cache Prioritization**: Added a 4-level cache scheduler priority order (`Visible` -> `SelectedFolder` -> `Nearby` -> `Background`) using the same normalized, case-insensitive, exact path-boundary matching as Tree View (`folder_key_is_within`). Selecting a folder immediately promotes queued jobs inside that folder and its descendants, demotes or cancels stale queued jobs from the previous folder without touching in-flight jobs or valid disk-cached files, resets the selected-folder warming cursor while keeping queues strictly bounded for large folders (1,800+ photos), retains whole-library warming when no folder is selected, and adds full unit test coverage.
- [x] **Date Taken Display in Tags & Info and Photo Properties**: Added zero-dependency header-only EXIF Sub-IFD (`DateTimeOriginal` `0x9003`, `DateTimeDigitized` `0x9004`, IFD0 `DateTime` `0x0132`) and XMP (`exif:DateTimeOriginal`, `photoshop:DateCreated`, `xmp:CreateDate`) Date Taken extraction with on-demand in-memory caching so both the Library `Tags & Info` panel and Photo Viewer `Photo Properties` panel display `Date Taken` immediately without requiring a cache rebuild.
- [x] **Fast Viewer Preview Fast-Track, Progressive Placeholder & Virtualized Filmstrip**: Routed active `Visible` Photo Viewer `Preview` and `Original` loads to the front of the dedicated interactive fast-lane worker pool (so opening a photo never waits behind busy background thumbnail generation workers), added instant progressive thumbnail fallback on the viewer canvas while the higher-resolution preview sharpens, virtualized the bottom horizontal filmstrip using `ScrollArea::show_viewport` (fixing the GPU texture LRU thrashing bug that caused filmstrip thumbnails to repeatedly appear and disappear in large folders), and added explanatory tooltips to the `Tree`, `Flat`, and `Simple` sidebar tabs.
- [x] **Expanded Auto-Orientation Support (EXIF + XMP + PNG `eXIf` + Read-Only `.picasa.ini`)**: Hardened automatic orientation beyond `image::ImageDecoder::orientation()` by extracting EXIF IFD0 tag `0x0112` directly across JPEG (`APP1`, multi-APP1 safe, supporting `SHORT`/`LONG`/`BYTE`), PNG (`eXIf` chunk, which `image 0.25`'s PNG decoder omits), WebP (`EXIF`), and TIFF; added XMP `tiff:Orientation` fallback when EXIF orientation is absent; added cached read-only `.picasa.ini` / `Picasa.ini` `rotate=rotate(1..3)` support for legacy Picasa-rotated photos without ever modifying original files or `.picasa.ini`; and bumped the regenerable Thumbnail cache schema to `version: 3` so previously cached sideways thumbnails regenerate upright automatically.
- [x] **Live Search-Scoped Sidebar Folders & Tags**: Updated the sidebar `FOLDERS` header, `All Photos` row, and every folder across Tree View, Simplified Tree View, and Flat Folder View to display live cached search result counts while suppressing zero-match folders, AND updated the sidebar `TAGS` list during active searches to show only tags associated with the matching search results (scoped to the selected folder when it contains matches, falling back to all search matches otherwise, and restoring the full folder tree and tag list as soon as search is cleared).
- [x] **Search Results Always Open in Thumbnail View**: Updated toolbar search so typing a search query (including from Photo Viewer) or pressing `Enter` in the search box always displays matching results in Library thumbnail view—even when only one photo matches—and never lets the `Enter`-to-Viewer keyboard shortcut hijack a search submission (plus pressing `Escape` in the search box clears search cleanly).
- [x] **Non-Blocking Instant Startup, Unified Wrapping Tags & Compact Priority-Ordered Recommendations**: Moved initial watched-folder scanning off the main UI thread so PicCraft opens immediately even with tens of thousands of photos (prioritizing `last_selected_folder`, throttling intermediate streaming batch tree rebuilds, restoring `last_selected_folder` & `last_expanded_folders` once scanned, and eliminating redundant double-reads / `serde_json::Value` parsing of `library-index.json` on startup); unified all tags under one simple `"Tags"` heading without differentiating embedded vs. sidecar tags in the UI while keeping edits and removals 100% non-destructive via `hidden_tags` in `.piccraft.json`; replaced broken `egui` `horizontal_wrapped` frame layout with exact width-measured multi-row wrapping so tag chips never clip horizontally; and compacted `"Recommended Tags"` into priority-ordered wrapping chips without repetitive `"Often used with..."` subtitles.
- [x] **Remember Last Window & Library Position + Large-Library (50,000+ Photo) Performance Overhaul**: Persisted window position, size, maximized state (safely filtering Windows minimized sentinel coordinates), last selected folder, expanded tree folders, tree view mode, sort order, and thumbnail zoom slider in `watchedfolders.json` and restored them on startup. Overhauled large-library scaling so tens of thousands of photos cache rapidly and switching folders stays near-instant: cut per-photo disk opens from 3 down to 1 single in-memory read (extracting embedded keywords + decoding + EXIF orientation from the same buffer), switched Thumbnail downscaling to `image`'s fast area-averaging `thumbnail()` filter, replaced frequent multi-megabyte pretty-JSON `library-index.json` writes with time-debounced compact JSON flushes (every 15s + on exit), scaled background generation workers up to 8 threads with larger queue watermarks, precomputed canonical folder keys and thumbnail cache hashes for zero-allocation `<1 ms` folder switching, cached sidebar tag summaries, and prevented background tag discovery from re-sorting unfiltered library views.
- [x] **Prominent Footer Caching Activity Pill (`img/s` + ETA) & Clearer Tag Wording**: Added sliding-window thumbnail generation rate (`images/sec`) and estimated time remaining (`ETA`) tracking to `ImageCache`, rendered a prominent blue-accented footer activity pill (animated spinner, mini progress bar, remaining count, `img/s`, and `~ETA left`) whenever thumbnails are being generated or folders are scanning, and clarified the Tags panel wording (`Embedded Tags from Photo File (Read-Only)` + avoiding "No tags yet" when a photo already has embedded tags).
- [x] **Live Read-Only Embedded Keyword Extraction (XMP / IPTC / EXIF)**: Added zero-dependency read-only embedded keyword extraction (`embedded_keywords.rs`) parsing JPEG XMP `dc:subject`, IPTC-IIM `2:25 Keywords`, and Windows EXIF `XPKeywords` (`0x9C9E`) (plus PNG/WebP/TIFF XMP) automatically as thumbnails are generated, caching results in `library-index.json` (with one-time header backfill for existing cached thumbnails), feeding live updates into the sidebar `TAGS` list, search, tag filter, autocomplete, and recommendations while keeping embedded keywords strictly read-only and separate from `.piccraft.json` PicCraft tags.
- [x] **Automatic EXIF Orientation Support**: Wired `image::ImageDecoder::orientation()` and `DynamicImage::apply_orientation()` into `disk_cache.rs` so thumbnails, viewer previews, and full-resolution original inspection automatically apply all 8 EXIF orientation transforms (90°/180°/270° rotations and flips) and report post-orientation dimensions; bumped the regenerable Thumbnail cache schema to `version: 2` so previously cached un-oriented v1 thumbnails clear and regenerate upright cleanly on next launch, with an end-to-end EXIF APP1 Orientation JPEG unit test.
- [x] **Vertically Resizable & Minimizable Sidebar Sections (`FOLDERS`, `TAGS`, `WATCH LIST`)**: Added draggable horizontal splitter bars with vertical-resize cursors and centered grip handles above both the sidebar `TAGS` and `WATCH LIST` sections plus one-click minimize (`_`) / restore (`+`) icon buttons beside the item counts on all three sidebar headers (`FOLDERS`, `TAGS`, `WATCH LIST`) so any section can be flattened completely to give its vertical space to the remaining sections, persisting heights and collapsed states in `watchedfolders.json`.
- [x] **Persistent Tag Vocabulary & Auto-Completion (`tags.json`)**: Added a versioned, crash-safe persistent keyword tag registry (`ProjectDirs::data_local_dir()/tags.json`, `"version": 1`) tracking all known tags, preferred capitalization, and usage counts across sessions (automatically synced on tag load, add, rename, and delete), plus live ranked tag auto-completion (prefix -> word-boundary -> substring, ordered by popularity) in both the Library `Tags & Info` panel and Photo Viewer `Photo Properties` panel with `Tab` completion, `Up`/`Down` + `Enter` selection, comma-separated multi-tag fragment support, and click-to-apply.
- [x] **Cross-Platform Folder & Image Right-Click Context Menus**: Added OS-aware right-click menus (`platform.rs`) automatically matching the host OS terminology (`File Explorer` on Windows, `Finder` on macOS, `File Manager` on Linux). Folder menus across Tree, Flat, Simplified, and Watch List views provide Open in File Explorer/Finder, Open in Terminal, Copy Folder Path, targeted Refresh Thumbnails (invalidating only that folder subtree without wiping the rest of the Thumbnail cache), Rescan Folder, native OS Properties / Get Info (`SHObjectProperties` on Windows, Finder Get Info on macOS), watch-mode toggle, and confirmation-protected Remove from Watch List (never deleting disk files). Image menus in Library View and Photo Viewer provide Open in Photo Viewer, Photo Properties & Tags (with multi-select awareness), Show in File Explorer / Reveal in Finder (selecting the exact file), Open with Default App, Copy File Path, native OS Properties / Get Info, and targeted Refresh Thumbnail(s).
- [x] **End-to-End Tagging System & Weighted Tag Recommendations**: Implemented user-managed PicCraft keyword tags persisted lazily in crash-safe versioned `<folder>/.piccraft.json` sidecars (bare filename keys, schema migration from v0/unversioned + forward-compatible extra-field preservation, zero modification of original files or embedded EXIF/IPTC/XMP); added case/whitespace deduplication with preferred display spelling; added multi-photo selection (`Ctrl+Click`, `Shift+Click`, `Ctrl+A`) and explicit multi-photo tag editing in the collapsible Library `Tags & Info` panel and Photo Viewer `Photo Properties` panel (Enter to commit, Escape to cancel, inline rename, remove); added collapsible sidebar `TAGS` browser with click-to-filter and right-click rename/delete; integrated tag filtering and `tag:` search with folder selection and sorting; and built an extensible local weighted co-occurrence recommendation engine (smoothed lift/PPMI × confidence × log support + selected-folder affinity boost, explainable reasons, cold-start handling, and dismissal). Deferred: read-only imported EXIF/IPTC/XMP keyword display (pending P0 Item 2 EXIF reader), optional export/sync to embedded metadata, and future AI-assisted recommendation providers.
- [x] **Fast Streaming Folder Scan & Search Focus Fix**: Removed synchronous per-file image-header reads (`image_dimensions`) from directory enumeration so adding one or many folders populates Tree View counts rapidly, added prioritized streaming batch updates for newly added folders, fixed the toolbar search `TextEdit` dropping focus after the first character by assigning a stable widget ID and keeping the clear (`X`) button in a fixed slot, expanded search matching to full folder paths, and added unit tests.
- [x] **Fast-Lane Thumbnail cache Reads & UI Responsiveness**: Added a dedicated 2-thread fast-lane cache-hit worker pool isolated from the background thumbnail generation workers (using O(1) in-memory cache-hit detection), removed index mutex contention during `library-index.json` serialization/flushes, enabled `opt-level = 3` for image codec crates in dev builds, added immediate UI wakeup and higher per-frame GPU upload budgets (48 uploads/frame), cached the filtered/sorted photo index list with zero-allocation name sorting, and added a fast-lane regression unit test.
- [x] **Footer Thumbnail cache Size & Status Display**: Added incremental, owned-file-only disk byte tracking to the persistent **Thumbnail cache** (`thumbs/*.jpg`, `previews/*.jpg`, and `library-index.json`, strictly excluding in-memory/GPU textures and unrelated files), updated the footer bar to hide filenames when no photo is picked (showing folder context instead), replaced the fluctuating active worker-batch counter with a steady, monotonic count of total remaining uncached thumbnails (folder-scoped when a folder is selected, whole-library otherwise), and tied `ready` and `skipped` to unique library photos so `ready + remaining + skipped` always equals the total photo count alongside `disk hits`, with clean layout, truncation/hover support, and unit tests.
- [x] **ArtCraft Shared Libraries Audit (`CRAFT_LIBS_AUDIT.md`)**: Audited `https://github.com/storytold/craft-libs` (`main` + crates.io `1.4.7` release) against PicCraft's toolchain, `egui 0.29` UI, persistence design, and browsing-first Thumbnail cache pipeline; documented crate availability, compatibility risks, milestone assignments, wrapper boundaries, and the smallest safe first integration step (`craft-atomic = "1.4.7"`).
- [x] **Ongoing Roadmap & Changelog Tracking**: Established this section in `tasks.md` to record all user-requested additions outside the initial feature list for future documentation and website updates.

---

## Persistence & Storage Strategy

PicCraft uses a **JSON-only, versioned persistence design** documented in detail in `STORAGE_DESIGN.md` (no `.piccraft.ini` sidecars exist or are planned):

- **Application Configuration (`watchedfolders.json`)**: Already implemented in Milestone 1 inside the OS-native config directory (kept as-is, with `"version": 1`).
- **Thumbnail cache & Index Data (`library-index.json` + cached thumbnails/previews)**: Implemented in **P0 (Item 1)** inside the OS-native cache directory; fully regenerable and tracked separately from in-memory GPU textures. A future user-configurable cache location is tracked below.
- **Virtual Album Data (`albums.json`)**: Planned for **P1 (Item 7)** inside the OS-native local data directory using portable forward-slash relative paths.
- **Per-Folder Metadata & Non-Destructive Edit Sidecars (`.piccraft.json`)**: Planned lazily per folder starting in **P0 (Item 3: Starred Photos)** and expanded in **P1 (Items 8–10, 12)**, keyed by bare filename for full cross-platform portability.

---

## ArtCraft Shared Library Integration

Full technical audit, verified crate availability, and concrete file/API impact live in `CRAFT_LIBS_AUDIT.md`. Near-term work stays focused on the thumbnail/index pipeline and keeps PicCraft's own models, JSON storage policies, and UI architecture decoupled from ArtCraft.

## Future Website & Distribution

- [ ] Create a public PicCraft website when the desktop application is ready for that phase.
  - Use Quarto and deploy through GitHub Pages.
  - Follow the root `DESIGN.md` standard, including responsive light/dark themes and accessible software/product presentation.
  - Include platform information, screenshots or interface previews, repository/download links, version information, and support options.
  - Keep website source and generated output separate; do not create the Quarto site or generated `docs/` output yet.

### Release & Compatibility Risks

- **Published vs. unreleased crates**: `storytold/craft-libs` currently has no GitHub releases or tags (`0.1.0` workspace on `main`). On crates.io, `1.4.7` (`edition = "2024"`, `rust-version = "1.97"`) publishes `craft-atomic`, `craft-settings`, `craft-cms`, and `craft-ui`, whereas **`craft-browse` and `craft-crs` are not published on crates.io yet** (only on `storytold/craft-libs` `main`).
- **Rust toolchain**: Host `rustc 1.99.1` satisfies both `1.95` and `1.97` MSRVs; PicCraft (`edition = "2021"`) can depend on `edition = "2024"` crates without an immediate edition migration.
- **`egui` / `eframe` / `winit` incompatibility**: PicCraft uses upstream `egui 0.29` / `eframe 0.29`. `craft-ui 1.4.7` requires `egui ^0.36.2`, and `storytold/craft-libs` `main` (`craft-ui` and `craft-browse` with `features = ["ui"]`) requires **forked `egui 0.37` + forked `winit` + `wgpu 30`** via `[patch.crates-io]`. Any `egui`-bearing ArtCraft crate is incompatible with PicCraft today and requires a deliberate multi-session UI migration.

### Integration Plan by Category

#### 1. Recommended for Near-Term Adoption
- **`craft-atomic` (`1.4.7`, crates.io)** — **Target Milestone: P0 (Immediate Next Step)**
  - **Approach**: **Wrap behind a thin PicCraft abstraction** (`app/src/atomic_io.rs`).
  - **Scope**: Replace hand-rolled `.tmp` + rename writes in `disk_cache.rs` (`save_jpeg_atomic`, `save_disk_index`) and plain `fs::write` in `model.rs` (`AppConfig::save` for `watchedfolders.json`), plus call `sweep_temp_files` on cache startup. Also backs future P0/P1 JSON writers (`albums.json`, `.piccraft.json`).
  - **Why first**: Released and pinned on crates.io, zero `egui` coupling, immediate crash-safety win across cache, index, and config writes.

#### 2. Audit Now, Defer Adoption
- **`craft-browse` (unreleased; `main`-only)** — **Target Milestone: Post-P0 / P1 (Re-evaluate after pinned release)**
  - **Approach**: **Study for design guidance now** (`places::Directories` trait, `links::LinkMonitor`, `thumbs::ThumbDecoder`/`ThumbStore` separation); if adopted later, **wrap only the non-UI core (`default-features = false`)** behind a PicCraft adapter—never pull in the `ui` feature before a deliberate `craft-ui` migration.
  - **Reason & prerequisites**: Not yet in a pinned release, pulls in 6 internal ArtCraft runtime crates (`craft-host`, `craft-platform`, `craft-settings`, `craft-theme`, `craft-i18n`, `craft-docpath`), and PicCraft already has working, unit-tested shared-parent `build_folder_tree()`, `FolderWatchService`, and browsing-first `DiskCache` + `PriorityWorkQueue`.
- **`craft-settings` (`1.4.7`, crates.io)** — **Target Milestone: P1/P2 (User Preferences Only)**
  - **Approach**: **Wrap behind a PicCraft preferences adapter** only if PicCraft adds a dedicated user-editable `config.toml` preferences store.
  - **Reason & prerequisites**: Opinionated around TOML (`toml_edit` / `config.toml`), whereas PicCraft keeps `watchedfolders.json` as-is and uses versioned JSON for `library-index.json`, `albums.json`, and `.piccraft.json`. Must **not** be used for thumbnail caches, generated metadata, or per-folder `.piccraft.json` sidecars.

#### 3. Explicitly Postponed Until Later Milestones
- **`craft-cms` (`1.4.7`, crates.io)** — **Target Milestone: P1/P2 (Color Management & Soft Proofing)**
  - **Approach**: **Wrap behind a PicCraft color-pipeline abstraction**.
  - **Reason & prerequisites**: Defer until PicCraft extracts embedded ICC profiles (P0 Item 2 EXIF/metadata) and adds Display P3, ICC-aware preview/viewer rendering, gamut warnings, and soft proofing.
- **`craft-crs` (unreleased; `main`-only)** — **Target Milestone: P2 (RAW Development & XMP Interop, Item 18)**
  - **Approach**: **Wrap behind a PicCraft sidecar/XMP translation layer** (mapping `crs:` adjustments to/from `.piccraft.json`).
  - **Reason & prerequisites**: Not yet in a pinned release; requires P0 metadata parsing, P1 non-destructive edit pipeline, and P2 RAW image decoding first.
- **`craft-ui` (`1.4.7` / `main`)** — **Target Milestone: P3 (Standalone UI Framework Migration)**
  - **Approach**: **Study for design guidance only** until a deliberate UI migration is scheduled.
  - **Reason & prerequisites**: Blocked by the `egui 0.29` vs. `egui 0.36.2` / forked `egui 0.37` + forked `winit` gap; migrating requires updating `Cargo.toml`, `main.rs`, `theme.rs`, and every UI view (`app.rs`, `tree_panel.rs`, `library_view.rs`, `photo_viewer.rs`, `folder_manager.rs`).

### Recommended Smallest Safe First Integration Step
Add pinned `craft-atomic = "1.4.7"` behind a small `app/src/atomic_io.rs` wrapper, wire it into `disk_cache.rs` (`save_jpeg_atomic`, `save_disk_index`, startup temp sweep) and `model.rs` (`AppConfig::save`), and add crash-safety unit tests—without changing any UI framework, storage filenames, or PicCraft domain models.

---

## P0 — Next Up: Essential Library & Photo Viewing Upgrades

These directly strengthen day-to-day browsing, speed, and reliability before we add editing tools.

1. ~~**Persistent Thumbnail cache & Metadata Index (Versioned JSON Index + Disk Thumbnails)**~~ *(Completed — persistent Thumbnail cache with `library-index.json`, previews, and footer size display implemented; EXIF fields will extend the same index in Item 2.)*
2. **EXIF Metadata Reader & Auto-Orientation** *(EXIF auto-orientation implemented across thumbnails, previews, and originals; remaining: full EXIF camera/lens/exposure/GPS fields in Photo Properties and `library-index.json`.)*
3. **Starred Photos & Favorites Filter**
   - Toggle a star on any photo (`Space` or star badge in grid/viewer), persisted lazily in per-folder `.piccraft.json` sidecars (`version: 1`), plus a one-click "Starred Only" filter and quick Smart Collection in the sidebar.
4. **Right-Click Context Menus & File Actions** *(Core cross-platform folder & image right-click menus implemented: Open/Show in File Explorer/Finder/File Manager, Open in Terminal, Open with Default App, Copy Path, native OS Properties / Get Info, targeted Refresh Thumbnails, Rescan Folder, watch-mode switch, and confirmation-protected Remove from Watch List; remaining: editor/agent app detection such as VS Code / Antigravity and opt-in `AI-friendly` mode toggle.)*
5. **Fullscreen Slideshow Mode**
   - Clean fullscreen slideshow with play/pause, adjustable interval, loop toggle, and keyboard navigation (`Space`, `Left`, `Right`, `Esc`).
6. **Keyboard-First Library Navigation**
   - Arrow-key movement across the thumbnail grid, `Ctrl+A` Select All, multi-select (`Shift+Click`, `Ctrl+Click`), and `Enter` to open in Viewer.
7. **Configurable Thumbnail Cache Location**
   - Add a cross-platform setting to relocate the disk-backed thumbnail/preview cache and `library-index.json` from the default OS cache directory to a user-selected folder or volume.
   - Validate the destination, create it when needed, explain required read/write permissions, and prevent selecting a source-photo folder or another unsafe/conflicting location.
8. **Responsive Live Search Input for Large Libraries (50,000+ Photos)**
   - Debounce toolbar search filtering (e.g., ~150–200 ms) and pre-index lowercased filename/path/tag search fields so typing in the search box never stalls recomputing filtered views, per-folder counts, and tag summaries synchronously on every keystroke.
   - Support moving or copying existing cache data, preserving valid entries where possible, with progress, cancellation, failure recovery, and a safe fallback to the previous location.
   - Persist the location in versioned application configuration, normalize paths per platform, and handle unavailable, disconnected, read-only, or changed-volume destinations gracefully.
   - Keep the cache fully regenerable and never treat relocation as moving or copying original photos; update footer cache-size reporting and cache invalidation/cleanup behavior accordingly.
   - Add migration, path-validation, relocation, restart, unavailable-destination, and permissions/error-path tests.

---

## P1 — Core Organization & Non-Destructive Photo Editing

Bring in the signature fast organization and non-destructive editing workflow.

7. **Virtual Albums & Collections**
   - Create named Albums stored in PicCraft's versioned `albums.json` data file (using portable relative photo references, not INI files) that group photos across multiple folders without duplicating files on disk.
8. **Sidecar Edits (Non-Destructive Edit Pipeline)**
   - Save edit parameters lazily in versioned per-folder `.piccraft.json` sidecars (keyed by bare filename) so original image files stay untouched until exported or explicitly saved (with `Undo All Edits` / `Revert`).
9. **Basic Fixes Tab (Edit View)**
   - Crop (with aspect ratio presets: 4×6, 5×7, 16×9, Square, Custom)
   - Straighten (horizon tilt slider with alignment grid)
   - Auto Contrast, Auto Color, Fill Light, and One-Click "Auto Enhance"
   - Permanent lossless/saved 90° Rotate
10. **Tuning Tab (Lighting & Color Sliders)**
    - Fill Light, Highlights, Shadows, Black Point / White Point, Color Temperature, Saturation, and Neutral Color Picker dropper.
11. **Export & Batch Resize**
    - Export selected photos or a whole folder/album to a destination folder with target max dimension (`640`, `800`, `1024`, `1600`, `Original`), JPEG quality slider, and optional text watermark.
12. **Tags, Captions & Instant Search** *(PicCraft keyword tags, `.piccraft.json` sidecars, persistent `tags.json` autocomplete, live read-only embedded XMP/IPTC/EXIF keyword extraction, multi-photo tagging, sidebar tag browser, tag search/filtering, and weighted co-occurrence tag recommendations implemented; remaining: photo captions and date-range/camera/starred filters.)*

---

## P2 — Power Features & Creative Tools

Features that elevate PicCraft from a fast organizer to a full creative studio.

13. **Effects Tab (Creative Filters)**
    - Sharpen, Sepia, Black & White, Filtered B&W, Warmify, Film Grain, Soft Focus, Vignette, Glow, Tint, Graduated Tint, and Boost.
14. **Compare Side-by-Side View**
    - Inspect two photos side-by-side (or Before/After split view while editing) with synchronized zoom and pan.
15. **Duplicate Photo Finder**
    - Scan watched folders for exact duplicates (content hash) and near-duplicates (perceptual hash) with a safe review screen.
16. **Timeline View**
    - Visual chronological timeline organized by year and month using EXIF Date Taken.
17. **Photo Tray / Selection Basket**
    - Bottom-left holding tray to gather photos from multiple folders for batch export, album creation, or collage building.
18. **RAW & Video Thumbnail Support**
    - Preview common camera RAW formats (`.CR2`, `.NEF`, `.ARW`, `.DNG`, `.ORF`, `.RAF`) and video thumbnails (`.MP4`, `.MOV`, `.AVI`).
19. **Import Wizard**
    - Import photos from SD cards, cameras, or external drives with duplicate detection and automatic date-based subfolder naming.

---

## P3 — Nice-to-Have / Future Exploration

Optional features to consider once P0–P2 are rock solid.

20. **Picture Collage Maker** — Grid, Mosaic, and Polaroid-style multi-photo layouts exported to PNG/JPEG.
21. **Contact Sheet & Print Layout** — Print single photos or multi-photo contact sheets with standard paper sizes (`4×6`, `5×7`, `8×10`).
22. **Map / Places View (Geotagging)** — Display GPS-tagged photos on a local map view.
23. **Local Face Tagging (Offline)** — Optional on-device face detection and People albums (100% private/offline, no cloud uploads).
24. **Batch Timestamp Adjustment** — Shift EXIF timestamps across a set of photos (helpful when a camera clock was in the wrong time zone).
25. **Dark / Light Theme Switcher & Custom Accent Color** — Keep the classic light organizer look by default while offering a full dark mode for editing.

## Future Agent and Skill Integration

- [ ] Design a safe, extensible skill system for folder-level photo workflows.
  - Start with external skills launched by the Rust host so users can write skills in Python, shell, or any executable language without waiting for a Rust plugin SDK.
  - Define a versioned JSON skill manifest describing the skill name, entry point, supported platforms, inputs, outputs, required permissions, and dry-run support.
  - Provide a user-managed skills directory and configuration UI; never scan and execute arbitrary programs silently.
  - Require explicit confirmation for skills that modify, move, delete, upload, or transmit files.
  - Stream progress, warnings, and results back into PicCraft and make operations cancellable where possible.
  - Keep a future native Rust skill API as an optional high-performance extension, not the only initial mechanism.
  - Keep configured agent actions separate from the skill runner: opening a folder in an installed agent must not automatically send prompts or expose files to an external service.
