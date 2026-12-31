# ArtCraft Shared Libraries (`craft-libs`) Compatibility & Architecture Audit

## Review of 2026-12-29 (current)

Looked at `storytold/craft-libs` at commit `fe1a50a2`, the one PicCraft uses. It has 278 crates and still no release tag, so PicCraft keeps pinning a commit. The licence is MIT or Apache-2.0.

### In use

| Crate | For |
| --- | --- |
| `craft-atomic` | Saving every file PicCraft writes |
| `craft-metadata` | Camera details, GPS, stars and captions in photos and XMP files |
| `craft-raw`, `craft-develop`, `craft-develop-model` | RAW files and noise reduction |
| `craft-heif` (added 2026-12-29, after this review) | HEIC photos |
| `craft-cms` (added 2026-12-29, after this review) | Color profiles in photos |
| `lightcraft-denoise-core` (from LightCraft) | Denoise RAW |

### Recommended, in this order

1. **`craft-metadata` instead of PicCraft's own readers** in `embedded_keywords.rs`. Nothing new to add. The ignored test `compare_with_craft_metadata` read the watched folders with both, and was removed after the switch:

   | Mac library, 2026-12-29 | Photos |
   | --- | --- |
   | Compared | 171,761 |
   | Only `craft-metadata` found the camera, date or rotation | 31 values |
   | Only PicCraft found the date (PNG) | 2 |
   | Tags differ | 1 |
   | People differ | 0 |

   | PC library, 2026-12-30 (up to 4,000 photos of each type) | Photos |
   | --- | --- |
   | Compared | 18,800 of 302,843 |
   | Have tags / people | 4,376 / 233 |
   | Only PicCraft found tags | 126 (99 DNG, 27 JPG) |
   | Both found tags, but different ones | 57 (22 DNG, 35 JPG) |
   | Only `craft-metadata` found tags | 1 (TIFF) |
   | Only `craft-metadata` found the camera | 30 |
   | Camera differs | 8 (4 JPG, 4 TIFF) |
   | Only PicCraft found the date | 1 (JPG) |
   | Rotation or people differ | 0 |

   **Decided and done 2026-12-30:** the library reads the camera, date, rotation and people; PicCraft still reads the tags. The library doesn't read `XPKeywords`, and it uses XMP tags instead of IPTC ones where PicCraft combines them.

   The finished switch was checked against the old code on 9,400 of the PC's photos:

   - Tags, people and dates: the same in every photo.
   - Camera: found in some photos where PicCraft found none, and a few garbled names are now readable.
   - Rotation: one photo now says "upright" where nothing was found before.

   The check found one fault. Some photos have an EXIF date such as `2024-09-30T00:00:00Z`. The library skips it and takes the date the file was changed, so PicCraft reads those dates itself.

2. **`craft-heif`** for HEIC photos. **Approved and added the same day.** Written in Rust, nothing to install, one more library (`heic-rs` 0.1.4). Tried outside the project on 103 HEIC photos: all opened, half of them in 51 ms or less and the slowest in 220 ms. Six compared with macOS's own decoder differ by 0.6 or less out of 255 on average. 72 have a small picture inside, read in 2 ms. Not covered: 4:2:2 and 4:4:4 HIF files from Canon and Sony cameras, and saving HEIC. `heic-rs` is young; `craft-heif` turns a crash inside it into an ordinary error.
3. **`craft-cms`** for color profiles. **Approved and added the same day** (`color_profile.rs`). It was already compiled in through `craft-develop`. Compared with macOS's own conversion on Display P3, Adobe RGB, ProPhoto and gray photos, it differs by less than 0.5 out of 255 on average, and takes 16 ms for 12 megapixels. Not covered: profiles for printing inks (CMYK), whose photos are shown as before, and the monitor's own profile on Windows and Linux.

### Not now

| Crate | Why |
| --- | --- |
| `craft-image-codecs` | Brings a second set of picture readers beside `image`, for formats PicCraft doesn't need yet |
| `craft-zip` | Made for reading files from strangers safely. PicCraft only opens Snagit captures, and it would add an older second `zip` |
| `craft-platform`, `craft-dialogs`, `craft-update`, `craft-ui`, `craft-browse` | Bring ArtCraft's app framework or its version of egui. Wait until PicCraft moves to a newer egui |
| `craft-settings` | Stores settings as TOML; PicCraft uses JSON |

---

# Audit of 2026-12-09 (kept for its reasons)

**Audited repository**: `https://github.com/storytold/craft-libs` (`main` commit `e51481986e`, inspected 2026-12-09)  
**Released crates checked**: crates.io `1.4.7` suite (`2026-10-24`, published from `aphrody-labs/craft-libs`)  
**PicCraft baseline**: `app/Cargo.toml` — Rust `1.99.1` (edition `2021`), `eframe 0.29` / `egui 0.29`, `image 0.25`, `rfd 0.15`, `notify 6.1`, `serde 1.0`, `serde_json 1.0`, `walkdir 2.5`, `directories 5.0`.

> **Update 2026-12-19:** `craft-atomic` is now in use, taken from `storytold/craft-libs` at commit `09402a72` rather than from crates.io, whose `1.4.7` is published from a different repository. PicCraft calls it directly, with no wrapper. Every `craft-libs` crate added later must use the same commit. The rest of this audit describes the repository as it was on 2026-12-09.
>
> **Update 2026-12-29:** PicCraft now uses `craft-atomic`, `craft-metadata`, `craft-raw`, `craft-develop` and `craft-develop-model`, all at commit `fe1a50a2`.

---

## 1. Release & Crate Availability Verification

Before proposing any dependency, we verified both GitHub releases/tags on `storytold/craft-libs` and published versions on crates.io:

- `storytold/craft-libs` currently has **no GitHub Releases and no Git tags** (`version = "0.1.0"` workspace on `main`, `edition = "2024"`, `resolver = "3"`, `rust-version = "1.95"`).
- **crates.io** hosts a released, pinned **`1.4.7`** version (`edition = "2024"`, `rust-version = "1.97"`) for **four** of the six evaluated crates; the other two exist **only** on `storytold/craft-libs` `main`:

| Crate | crates.io Release (`1.4.7`) | `storytold/craft-libs` `main` | Key Dependencies | Recommendation |
|---|---|---|---|---|
| **`craft-atomic`** | **Published (`1.4.7`)** | `crates/atomic` (`0.1.0`) | `rustix` (Unix only); `winapi-util` (Windows on `main`) | **Near-term adoption** (wrap lightly) |
| **`craft-browse`** | **Not published (`404`)** | `crates/browse` (`0.1.0`) | Core: `craft-docpath`, `craft-host`, `craft-i18n`, `craft-platform`, `craft-settings`, `craft-theme`, `serde`; `ui` feature: `craft-ui`, forked `egui 0.37`, `kurbo` | **Audit & defer** (study now; consider non-UI core only after release) |
| **`craft-settings`** | **Published (`1.4.7`)** | `crates/settings` (`0.1.0`) | `craft-atomic`, `dirs 7`, `serde`, `toml_edit 0.25` (TOML-centric `config.toml`) | **Audit & defer** (evaluate only for future user preferences, not caches/sidecars) |
| **`craft-cms`** | **Published (`1.4.7`)** | `crates/cms` (`0.1.0`) | `rayon` (`md5` + optional `serde` on `main`) | **Postpone** (P1/P2 color management milestone) |
| **`craft-crs`** | **Not published (`404`)** | `crates/crs` (`0.1.0`) | `craft-metadata`, `craft-xml`, `thiserror` | **Postpone** (P2 RAW / XMP milestone) |
| **`craft-ui`** | **Published (`1.4.7`)** | `crates/ui` (`0.1.0`) | `1.4.7`: `egui ^0.36.2` + `aphrody-*`; `main`: **forked `egui 0.37` + forked `winit` + `wgpu 30`** | **Postpone** (standalone P3 UI migration milestone) |

---

## 2. Codebase Compatibility Matrix

### 2.1 Rust Toolchain & Edition
- **Host compiler**: `rustc 1.99.1` / `cargo 1.99.1`.
- **MSRV compatibility**: Satisfies both `craft-atomic 1.4.7` (`rust-version = "1.97"`, `edition = "2024"`) and `storytold/craft-libs` `main` (`rust-version = "1.95"`, `edition = "2024"`). Cargo natively allows PicCraft (`edition = "2021"`) to depend on `edition = "2024"` crates without forcing an immediate edition jump in PicCraft.

### 2.2 `egui` / `eframe` / `winit` Incompatibility (Primary Risk)
- **PicCraft**: Upstream `egui = "0.29"` and `eframe = "0.29"` (linking `winit 0.30.13`, `wgpu 22.1.0`).
- **`craft-ui 1.4.7`**: Depends on `egui ^0.36.2` plus `aphrody-identity`, `aphrody-m3`, and `aphrody-m3-tokens`.
- **`storytold/craft-libs` `main`** (`craft-ui` and `craft-browse` with `features = ["ui"]`): Pins `egui = "0.37"` and patches `egui`, `eframe`, `ecolor`, `emath`, `epaint`, `egui-winit`, `egui-wgpu`, `egui_glow`, and `winit` to **custom Storytold Git forks** (`storytold/egui.git` + `storytold/winit.git`) alongside `wgpu 30`.
- **Consequence**: Any crate pulling in `egui` from `craft-libs` cannot coexist cleanly with `egui 0.29`. Adopting `craft-ui` is **not** a small dependency bump—it is a full UI framework migration across 8 major `egui` versions plus custom fork patches.

### 2.3 Estimated `craft-ui` Migration Scope (For Future Reference)
- **Manifest & patches**: `app/Cargo.toml` (`egui`/`eframe` upgrade, `[patch.crates-io]` fork entries if targeting `storytold/craft-libs`, `edition = "2024"` / `resolver = "3"`).
- **Entrypoint & screenshot capture**: `app/src/main.rs` and `app/src/app.rs` (`ViewportCommand::Screenshot(UserData)` API changes in egui 0.30+, `NativeOptions`, shell lifecycle).
- **Theme & painting**: `app/src/theme.rs`, `app/src/ui/tree_panel.rs`, `app/src/ui/library_view.rs`, `app/src/ui/photo_viewer.rs`, `app/src/ui/folder_manager.rs` (`Rounding` -> `CornerRadius`, `Frame` constructors, `Margin` integer types, custom painted tree rows/filmstrip/canvas).
- **Estimated effort**: Dedicated multi-session milestone after P0/P1 browsing and editing features stabilize.

---

## 3. Per-Library Evaluation

### 1. `craft-atomic` — **Near-Term Adoption (Recommended First Step)**
- **Availability**: Released on crates.io (`1.4.7`), zero `egui` dependency, tiny platform footprint.
- **What it replaces / improves in PicCraft**:
  - `app/src/disk_cache.rs`: `save_jpeg_atomic()` and `save_disk_index()` currently hand-roll `.tmp` write + `remove_file` + `rename` without `sync_all`/`F_FULLFSYNC`, without Windows antivirus/indexer rename retries (`RenameRetry`), and without orphaned `.tmp` cleanup on startup (`sweep_temp_files`).
  - `app/src/model.rs`: `AppConfig::save()` currently uses plain `std::fs::write()` (truncates `watchedfolders.json` in place, risking config loss on crash).
  - Future P0/P1 writers (`albums.json`, `.piccraft.json`) will also need crash-safe replacement.
- **Integration style**: **Wrap behind a thin PicCraft helper** (`app/src/atomic_io.rs`) exposing `write_bytes_atomic`, `write_with_atomic`, and `sweep_stale_temps` so PicCraft controls error mapping and can swap or test filesystem behavior cleanly.

### 2. `craft-browse` — **Audit & Defer (Study for Design Guidance Now)**
- **Availability**: **Not released on crates.io** (`main`-only `0.1.0`).
- **Core vs. UI separation**:
  - **Non-UI core** (`default-features = false`, zero `egui`):
    - `places`: `Place`, `Places`, `Directories` trait, `SystemDirectories`, `FolderCache` (lazy directory listings + standard folders/volumes).
    - `links`: `LinkMonitor`, `LinkChange` (uses `craft-platform::watch::FileWatch` + `craft-host::queue::JobQueue`).
    - `thumbs`: `FileThumbKey`, `ThumbDecoder`, `DecodeRequest`, `ThumbStore`, `StoreKey` (pure traits/types for app-supplied decoding & caching).
  - **UI layer** (`features = ["ui"]`): `FileThumbSource`, tile grid, media bin, places tree, compare tile, relink — **coupled to `craft-ui` and forked `egui 0.37`**.
- **Why defer instead of adopting now**:
  - Not yet published in a pinned release.
  - Even without `ui`, it transitively pulls in 6 internal ArtCraft runtime crates (`craft-host`, `craft-platform`, `craft-settings`, `craft-theme`, `craft-i18n`, `craft-docpath`), requiring PicCraft to adopt `craft-host`'s job runner/wake loop.
  - PicCraft already has working, unit-tested shared-parent `build_folder_tree()`, `FolderWatchService`, and browsing-first `DiskCache` + `PriorityWorkQueue`.
- **Integration style**: **Study for design guidance now** (e.g., separating `ThumbStore` / `ThumbDecoder` traits and `Directories` testability); if adopted after a pinned release, **wrap non-UI core only** (`default-features = false`) behind a PicCraft adapter—never adopt the `ui` feature until/unless `craft-ui` is adopted.

### 3. `craft-cms` — **Postpone Until Color Management Milestone (P1/P2)**
- *Added on 2026-12-29; see the review at the top.*
- **Availability**: Released on crates.io (`1.4.7`), pure Rust ICC v2/v4 (`Profile`, `Transform`, `Builtin` sRGB/Display P3/Adobe RGB/ProPhoto, `Lut3d`, `proof`, `GamutCheck`), depends only on `rayon` (zero `egui`).
- **Prerequisite**: P0 EXIF/metadata reader + ICC profile extraction from JPEG/PNG/TIFF/WebP headers + color-managed preview/viewer rendering pipeline.
- **Integration style**: **Wrap behind a PicCraft color-management adapter** so preview generation (`disk_cache.rs`) and Photo Viewer rendering convert source ICC -> display space cleanly without leaking ICC internals across UI code.

### 4. `craft-crs` — **Postpone Until RAW & XMP Adjustment Milestone (P2)**
- **Availability**: **Not published on crates.io** (`main`-only `0.1.0`; depends on `craft-metadata`, `craft-xml`, `thiserror`).
- **Scope**: Reads/writes Adobe Camera Raw `crs:` XMP packets/sidecars (`Settings::parse`, `Settings::to_xmp`, crop, tone curves, numeric adjustments).
- **Prerequisite**: P1 non-destructive edit pipeline (`.piccraft.json`), P2 RAW decoding, and a pinned/published release of `craft-crs` + `craft-metadata`.
- **Integration style**: **Wrap behind a PicCraft edit-interop translator** (mapping `crs:` XMP values to/from PicCraft's native `.piccraft.json` edit model rather than tying PicCraft's document schema to Adobe's namespace).

### 5. `craft-ui` — **Postpone Until Deliberate UI Migration Milestone (P3)**
- **Availability**: `1.4.7` on crates.io (`egui ^0.36.2`) and `0.1.0` on `main` (forked `egui 0.37` + forked `winit`).
- **Prerequisite**: Intentional decision to upgrade PicCraft from upstream `egui 0.29` and adopt ArtCraft's design system/shell conventions.
- **Integration style**: **Study for design guidance only** until a dedicated migration milestone is approved.

### 6. `craft-settings` — **Audit & Defer (User Preferences Only)**
- **Availability**: Released on crates.io (`1.4.7`), depends on `craft-atomic`, `dirs 7`, `serde`, `toml_edit 0.25`.
- **Why defer & scope boundary**:
  - `craft-settings` is opinionated around **hand-editable `config.toml`** (`toml_edit::DocumentMut` preserving comments, backups, recovery, and migrations).
  - PicCraft's existing configuration is `watchedfolders.json` (which must remain unchanged without an explicit migration decision), and `STORAGE_DESIGN.md` intentionally uses versioned JSON for `library-index.json`, `albums.json`, and per-folder `.piccraft.json`.
  - **Rule**: Never use `craft-settings` for the Thumbnail cache, generated library indexes, or per-folder `.piccraft.json` sidecars. Evaluate it separately ONLY if PicCraft later adds a dedicated user-editable preferences file (e.g., `config.toml` for shortcuts, appearance, and export presets).
- **Integration style**: **Wrap behind PicCraft's preferences store** if adopted later (P1/P2), keeping `watchedfolders.json` separate or migrating only with an explicit user decision.

---

## 4. Concrete PicCraft Files & APIs Affected by Near-Term Integration

### Smallest Safe First Integration Step: `craft-atomic = "1.4.7"`

| PicCraft File | Current Code / API | Proposed Change |
|---|---|---|
| `app/Cargo.toml` | No atomic-write crate | Add `craft-atomic = "1.4.7"` (pinned crates.io release). |
| `app/src/atomic_io.rs` *(new, ~40 lines)* | N/A | Thin wrapper exposing `write_bytes(path, bytes)`, `write_with(path, f)`, and `sweep_temp_files(dir, max_age)` delegating to `craft_atomic`. |
| `app/src/disk_cache.rs` | `save_jpeg_atomic()` (lines ~424–449), `save_disk_index()` (lines ~463–474), `DiskCache::new()` | Replace manual `.tmp` + `remove_file` + `rename` with `atomic_io::write_with` / `atomic_io::write_bytes`; sweep stale temp files in `cache_dir`, `thumbs/`, and `previews/` on startup. |
| `app/src/model.rs` | `AppConfig::save()` (lines ~199–208, plain `fs::write`) | Replace `fs::write` with `atomic_io::write_bytes` so `watchedfolders.json` is crash-safe while keeping its exact path, filename, and `"version": 1` JSON schema unchanged. |
| Unit tests (`disk_cache.rs`, `model.rs`) | Existing 16 tests | Add crash-safety / temp-sweep tests verifying existing files survive failed writes and orphaned temp files are cleaned on startup. |

**Why this is the ideal first step**:
- Uses an **officially released, pinned crates.io version (`1.4.7`)**—no unstable git branch dependency.
- **Zero `egui` impact**, zero UI churn, and zero coupling to ArtCraft's document/shell architecture.
- Immediately hardens every current and future persistent file (`watchedfolders.json`, `library-index.json`, the persistent Thumbnail cache, and upcoming `albums.json` / `.piccraft.json`).
