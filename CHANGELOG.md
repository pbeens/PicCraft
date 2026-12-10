# PicCraft Changelog

This changelog records user-visible behavior, architectural decisions, and significant project-direction changes. Detailed implementation tasks remain in `app/tasks.md`.

## 2026-12-10

### Added

- Added EXIF (`DateTimeOriginal` / `DateTimeDigitized` / `DateTime`) and XMP (`exif:DateTimeOriginal` / `photoshop:DateCreated` / `xmp:CreateDate`) `Date Taken` extraction and displayed it in both the Library `Tags & Info` panel and the Photo Viewer `Photo Properties` panel using lightweight on-demand header reads.
- Fixed Photo Viewer preview lag and disappearing filmstrip thumbnails in large libraries: routed active Viewer `Preview` / `Original` requests to the front of the dedicated interactive fast-lane worker pool (isolated from busy background thumbnail generation), added instant progressive display of the already-cached thumbnail while the sharp viewer preview loads, virtualized the bottom horizontal filmstrip so only visible thumbnails (plus a small nearby buffer) are requested instead of thrashing the GPU texture cache across thousands of off-screen photos, and added clear tooltips explaining the `Tree`, `Flat`, and `Simple` sidebar modes.
- Expanded automatic photo orientation across thumbnails, viewer previews, and original inspection to handle multi-APP1 and non-standard EXIF (`SHORT`/`LONG`/`BYTE`) orientation tags, PNG `eXIf` orientation chunks, XMP `tiff:Orientation` fallbacks, and read-only legacy Picasa `.picasa.ini` / `Picasa.ini` `rotate=rotate(1..3)` directives (cached per folder, never modifying originals), and bumped the regenerable Thumbnail cache schema to version 3 so previously cached sideways thumbnails regenerate upright automatically.
- Logged a P0 task in `app/tasks.md` to debounce and pre-index live search so typing in the search field stays snappy across tens of thousands of photos.
- Updated sidebar folder counts (Tree View, Simplified Tree View, Flat Folder View, `All Photos`, and the `FOLDERS` header) to show live per-folder search result counts and suppress zero-match folders whenever a search is active, and updated the sidebar `TAGS` list to show only tags associated with the matching search results (automatically restoring the full folder tree and tag list when search is cleared).
- Ensured search results always display in the Library thumbnail view (even when searching from Photo Viewer, pressing `Enter` in the search box, or matching only a single photo), preventing `Enter` in the search box from accidentally opening Photo Viewer.
- Made startup non-blocking for large libraries: PicCraft now opens its window immediately and streams watched folders on a background thread (prioritizing the last selected folder, throttling intermediate batch tree rebuilds, and reading `library-index.json` once instead of parsing it twice), restoring the saved folder and expanded tree state automatically as scanning completes.
- Unified all tags under a single `"Tags"` section (removing the `"PicCraft Tags"` / `"Embedded Tags from Photo File"` split in the UI and sidebar) while keeping removals and renames non-destructive via `hidden_tags` in per-folder `.piccraft.json` sidecars so original image files are never modified.
- Fixed tag chips clipping off the right edge of the inspector panel by replacing `horizontal_wrapped` frames with width-measured multi-row wrapping, and compacted `"Recommended Tags"` into priority-ordered wrapping chips without per-item `"Often used with..."` subtitles.
- Added root-level `tasks.md` for PicCraft project planning and AlbumCraft comparison notes while retaining `app/tasks.md` for Craft Anything application tracking.
- Recorded a staged AlbumCraft review focused on catalogue warm starts, structured metadata, a pure edit pipeline, and a shared UI/automation command boundary.

## 2026-12-09

### Added

- Added the opt-in `AI-friendly` interface mode to the future context-menu and agent/skill design: advanced automation remains hidden by default.
- Added the future folder context-menu and agent/skill integration direction to `app/tasks.md`.
- Clarified the README’s development-agent wording to name Codex, Claude Code, or Antigravity.
- Added the root MIT `LICENSE` file and linked it from `README.md`.
- Added the root `README.md` with project purpose, boundaries, current status, build commands, repository map, licensing intent, and future website plan.
- Added the website design standard as root `DESIGN.md` for the future Quarto/GitHub Pages site.
- Established root-level project traceability with `prompts.md` and this changelog.
- Recorded the decision to use versioned JSON for PicCraft-managed persistence rather than Picasa-style INI sidecars.
- Recorded the shared-parent Tree View requirement so separately watched sibling folders appear beneath their real filesystem parent.
- Recorded the browsing-first image pipeline: persistent thumbnails, medium-resolution viewer previews, and original-resolution loading only for explicit inspection, editing, or export.
- Added persistence for PicCraft's last window position, window size, maximized state (with off-screen sentinel guards), last selected folder, expanded folder tree state, tree view mode, sort order, and thumbnail slider across restarts.
- Overhauled performance for tens of thousands of photos: single-open source decoding (combining embedded keyword extraction, dimension checks, and EXIF-oriented decoding from one read), fast thumbnail area downscaling, time-debounced compact JSON `library-index.json` flushes, scaled generation worker pool (up to 8 threads), precomputed zero-allocation canonical folder keys and thumbnail hashes for instant folder switching, cached sidebar tag summaries, and gating filtered-view cache invalidation so background tag indexing no longer re-sorts the library every frame.
- Added a prominent live caching activity pill in the footer (with animated spinner, mini progress bar, real-time `img/s` throughput over a sliding window, and estimated time remaining) whenever thumbnails are being generated, and clarified the Tags panel wording between editable PicCraft tags and read-only embedded photo file tags so photos with embedded tags no longer display "No tags yet."
- Fixed sidebar folder/tag navigation so clicking a folder clears any active tag filter (preventing folders with photos from appearing empty), clicking a sidebar tag automatically switches to All Photos when the currently selected folder has no matches for that tag, and updated the empty-view screen to show explicit Clear Tag Filter or Clear Search buttons instead of a generic watch-list prompt.
- Added one-click minimize (`_`) / restore (`+`) icon buttons beside the item counts on all three left-sidebar sections (`FOLDERS`, `TAGS`, and `WATCH LIST`), immediately redistributing vertical space to expanded sections and persisting collapsed states in `watchedfolders.json`.
- Added live, read-only extraction of embedded XMP (`dc:subject`), IPTC-IIM (`2:25`), and Windows EXIF (`XPKeywords`) photo keywords during thumbnail generation, cached in `library-index.json` and displayed strictly separately from PicCraft's `.piccraft.json` tags while populating the sidebar Tags browser, filtering, search, auto-completion, and tag recommendations automatically.
- Added automatic EXIF orientation handling across thumbnails, viewer previews, and full-resolution original inspection (supporting all 8 EXIF orientation rotations/flips and post-orientation dimensions), and bumped the regenerable Thumbnail cache schema to version 2 so previously cached sideways thumbnails clear and regenerate upright automatically.
- Added draggable vertical resize handles above the sidebar `TAGS` and `WATCH LIST` sections (with resize cursors, safe height clamping, and persisted heights in `watchedfolders.json`) so users can adjust how much vertical space Folders, Tags, and Watch List occupy.
- Added a persistent versioned keyword tag registry (`data_local_dir()/tags.json`) that remembers all known tags, preferred display capitalization, and usage counts across sessions, powering live ranked tag auto-completion (prefix, word-boundary, and substring matching with `Tab`, `Up`/`Down` + `Enter`, and click-to-apply) in both the Library Tags panel and Photo Viewer Properties panel.
- Updated Windows `Show in File Explorer` to use the native Shell API (`SHOpenFolderAndSelectItems`) with normalized backslash paths (and a normalized `/select` fallback) so right-clicking a photo reliably opens File Explorer with that exact photo selected even when paths contain spaces, commas, or mixed slashes.
- Added cross-platform right-click context menus for folders (Tree, Flat, Simplified, and Watch List views) and images (Library Grid and Photo Viewer) using native OS terminology (`File Explorer` on Windows, `Finder` on macOS, `File Manager` on Linux), including opening folders and revealing exact image files, native OS Properties / Get Info dialogs, Open in Terminal, Open with Default App, Copy Path, targeted folder/image thumbnail refresh without clearing unrelated cache entries, watch-mode switching, and confirmation-protected removal from the Watch List.
- Added PicCraft’s end-to-end user-managed tagging system backed by lazy, crash-safe versioned `<folder>/.piccraft.json` sidecars (bare-filename keys, schema migration support, case/whitespace normalization with preferred display spelling, and strict separation from original files and future EXIF/IPTC/XMP metadata), multi-photo selection (`Ctrl+Click`, `Shift+Click`, `Ctrl+A`) with explicit batch tag editing, a collapsible sidebar Tags browser, combined folder/tag/search filtering (`tag:` prefix supported), and an extensible weighted co-occurrence tag recommendation engine using lift/PPMI, confidence, support, and selected-folder affinity with explainable reasons and dismissal controls.
- Sped up folder scanning and initial Tree View photo counts by removing per-file image-header reads during directory walks, prioritizing newly added folders first, and streaming scan batches incrementally into the UI; fixed the toolbar search input losing focus after the first character (via a stable widget ID and fixed clear-button slot) and expanded search matching to include ancestor folder paths.
- Fixed the footer `ready` and `skipped` counters to track unique library photos in the persistent Thumbnail cache (rather than cumulative per-session worker operations), so `ready + remaining + skipped` always matches the library photo count and never exceeds the total photos in the folder tree.
- Added a dedicated fast-lane cache-hit worker pool for the Thumbnail cache (isolated from slow background thumbnail generation), removed index lock contention on cache hits and disk flushes, enabled optimized image codec builds in development, added immediate UI wakeups with higher per-frame GPU upload budgets, and cached the filtered/sorted library view so already-cached folders load immediately even while background thumbnail generation is active.
- Added incremental persistent Thumbnail cache disk-size tracking and readable footer status display (`Thumbnail cache: <size> | <remaining> | <ready> | <disk hits>`), hiding photo filenames whenever no photo is selected, tracking total remaining uncached thumbnails monotonically (instead of the fluctuating worker-batch buffer), and counting only PicCraft-owned cache files and index metadata separate from GPU texture memory.
- Added selected-folder priority scoping to the Thumbnail cache scheduler (`Visible` -> `SelectedFolder` including true descendants via exact normalized path boundaries -> `Nearby` -> `Background`), with bounded queues, immediate reprioritization on folder change (including demoting stale queued `Visible` and `Nearby` jobs from the previous folder and scanning straight to the selected folder without stalling), preservation of in-flight jobs and cached files, and whole-library warming when no folder is selected.
- Recorded the ArtCraft `craft-libs` audit and its staged integration plan.

### Future website

- The future public website will use Quarto and GitHub Pages.
- Website creation and deployment are intentionally deferred until the desktop application is ready for that phase.

### Deferred

- ArtCraft `craft-atomic`: candidate for the first safe integration to harden cache, index, and configuration writes.
- ArtCraft `craft-browse`: audit and defer until a stable release and a suitable non-UI integration boundary exist.
- ArtCraft `craft-cms`: defer until color management is implemented.
- ArtCraft `craft-crs`: defer until RAW and XMP adjustment support is implemented.
- ArtCraft `craft-ui`: defer until a deliberate egui/UI migration is approved.
- ArtCraft `craft-settings`: consider only for future human-editable preferences, not generated cache or metadata files.
