# PicCraft — Persistence & Storage Design (`STORAGE_DESIGN.md`)

This document defines PicCraft's cross-platform, JSON-based persistence architecture before implementing upcoming roadmap milestones (cache/index, favorites, virtual albums, and non-destructive photo edits).

---

## 1. Current State (Milestone 1)

PicCraft currently persists only one file:

- **Application configuration**: `watchedfolders.json` in the platform-native configuration directory returned by `directories::ProjectDirs::from("com", "PicCraft", "PicCraft").config_dir()`:
  - **Windows**: `%APPDATA%\PicCraft\PicCraft\config\watchedfolders.json`
  - **macOS**: `~/Library/Application Support/com.PicCraft.PicCraft/watchedfolders.json`
  - **Linux**: `$XDG_CONFIG_HOME/piccraft/watchedfolders.json` (or `~/.config/piccraft/watchedfolders.json`)

**Design decision**: Keep `watchedfolders.json` in its existing location and filename—do not migrate or rename it unless a future breaking requirement justifies a migration. Add a backward-compatible `"version": 1` field so existing files without `version` continue loading seamlessly.

PicCraft also persists a regenerable **Thumbnail cache** (`thumbs/`, `previews/`, and `library-index.json`) inside `ProjectDirs::cache_dir()`, whose on-disk size is tracked separately from in-memory GPU textures. No per-folder sidecars (`.piccraft.ini` or `.piccraft.json`) or virtual album stores are implemented yet.

---

## 2. Why JSON Instead of INI

All future PicCraft persistent metadata uses **versioned JSON** rather than INI:

- Structured, nested data (edit stacks, crop rectangles, tag arrays, album ordering) maps naturally to JSON without ad-hoc escaping rules.
- Every file carries an explicit top-level `"version": <integer>` field for safe forward/backward schema evolution.
- PicCraft already depends on `serde` and `serde_json`, requiring no new parser dependencies.
- UTF-8 encoding is guaranteed across Windows, macOS, and Linux, avoiding legacy ANSI/codepage ambiguity in filenames, captions, and tags.

---

## 3. Storage Categories & Directory Separation

PicCraft strictly separates four persistence categories using OS-native `ProjectDirs` locations and portable folder-local sidecars:

| Category | File / Location | Platform Base | Regenerable? | Owning Milestone |
|---|---|---|---|---|
| **1. Application Configuration** | `watchedfolders.json` | `ProjectDirs::config_dir()` | No (user settings) | **Milestone 1 (Implemented)** |
| **2. Thumbnail cache & Index Data** | `library-index.json` + `thumbs/<hash>.jpg` + `previews/<hash>.jpg` | `ProjectDirs::cache_dir()` | **Yes** (safe to wipe anytime) | **P0 — Item 1 (Implemented)** & **Item 2 (EXIF)** |
| **3. Virtual Album & Tag Vocabulary Data** | `albums.json`, `tags.json` | `ProjectDirs::data_local_dir()` | No (user collections & tag registry) | **P1 — Item 7 (`albums.json`)**, **Item 12 (`tags.json`, Implemented)** |
| **4. Per-Folder Metadata & Photo-Edit Sidecars** | `<photo_folder>/.piccraft.json` | Inside each photo folder | No (travels with photos) | **P0 — Item 3 (stars)**, **P1 — Items 8–10, 12 (edits, tags, captions)** |

---

## 4. Portable Path Rules (Windows, macOS, Linux)

To keep libraries portable when folders are moved, synced, or accessed across operating systems:

1. **OS-native absolute paths belong only in `watchedfolders.json` (and cache keys)**:
   - Watched roots are stored as user-selected root paths per machine.
   - Future schema extensions can assign each watched root an optional stable UUID (`root_id`) so albums remain valid even if a watched drive letter or mount point changes.
2. **Relative paths inside JSON always use POSIX forward slashes (`/`)**:
   - In `library-index.json` and `albums.json`, paths relative to a watched root are normalized to `/` (for example, `"2026/Trips/Alpine_Sunrise.png"`), never Windows backslashes (`\`).
   - On load, PicCraft joins relative segments with `std::path::PathBuf::push` so native separators are reconstructed cleanly on every OS.
3. **Per-folder sidecars use bare filenames only**:
   - Keys inside `<folder>/.piccraft.json` are bare filenames (for example, `"Alpine_Sunrise.png"`) with **no directory prefix or separators**. Moving or copying the entire folder to another drive or OS preserves every star, caption, tag, and non-destructive edit automatically.
4. **Atomic writes**:
   - Future writers should serialize to a temporary sibling file (e.g., `<file>.tmp`) and atomically replace the target file to avoid partial/corrupted JSON on crashes.

---

## 5. Proposed Versioned JSON Schemas

### 5.1 Application Configuration — `watchedfolders.json` (Implemented, Milestone 1)

Owned by **Milestone 1** (extended in future milestones only with backward-compatible `#[serde(default)]` fields):

```json
{
  "version": 1,
  "watched_folders": [
    {
      "path": "C:/Users/Alice/Pictures",
      "mode": "ScanAlways"
    }
  ],
  "show_sample_gallery": true
}
```

### 5.2 Cache & Index Data — `cache_dir()/library-index.json` (Planned: P0 Items 1–2)

Owned by **P0 (Persistent Thumbnail & Metadata Cache / EXIF Reader)**. Strictly a derived cache—if missing, corrupted, or version-mismatched, PicCraft deletes and rebuilds it cleanly from disk.

```json
{
  "version": 1,
  "entries": {
    "root_a/2026/Alpine_Sunrise.png": {
      "file_size": 482140,
      "modified_secs": 1732001200,
      "dimensions": [1280, 860],
      "orientation": 1,
      "thumb_file": "thumbs/9f8e7d6c5b4a.jpg",
      "exif": {
        "camera_make": "Fujifilm",
        "camera_model": "X-T5",
        "taken_at": "2026-06-14T06:42:10Z",
        "iso": 160
      }
    }
  }
}
```

### 5.3 Virtual Album Data — `data_local_dir()/albums.json` (Planned: P1 Item 7)

Owned by **P1 (Virtual Albums & Collections)**. Groups photos across multiple watched folders without duplicating image files on disk.

```json
{
  "version": 1,
  "albums": [
    {
      "id": "alb_01j9x...",
      "name": "Summer Favorites",
      "description": "Best shots from the coast and mountains",
      "created_at": "2026-12-09T14:00:00Z",
      "updated_at": "2026-12-09T14:05:00Z",
      "items": [
        {
          "root_hint": "Pictures",
          "relative_path": "2026/Trips/Alpine_Sunrise.png"
        }
      ]
    }
  ]
}
```

### 5.4 Per-Folder Metadata & Non-Destructive Edit Sidecar — `<folder>/.piccraft.json` (Planned: P0 Item 3 & P1 Items 8–10, 12)

Owned incrementally by:
- **P0 Item 3 (Starred Photos)**: creates `.piccraft.json` lazily (only when a user stars a photo in that folder) with `"starred": true`.
- **P1 Items 8–10 & 12 (Sidecar Edits, Basic Fixes, Tuning, Tags & Captions)**: adds `"caption"`, `"tags"`, and `"edits"` fields under the same per-photo entry.

```json
{
  "version": 1,
  "folder": {
    "description": "Autumn weekend hike"
  },
  "photos": {
    "Alpine_Sunrise.png": {
      "starred": true,
      "caption": "First light over the ridge",
      "tags": ["mountains", "sunrise"],
      "edits": {
        "rotation_steps": 0,
        "straighten_deg": -0.8,
        "crop": { "x": 0.05, "y": 0.05, "w": 0.90, "h": 0.90 },
        "tuning": {
          "fill_light": 0.15,
          "highlights": -0.10,
          "shadows": 0.20,
          "temperature": 0.05,
          "saturation": 0.08
        }
      }
    }
  }
}
```

**Lazy creation rule**: PicCraft never writes `.piccraft.json` into a folder just for browsing or viewing; a sidecar is created only when the user explicitly modifies metadata or edits a photo in that folder, and removed cleanly if all edits/metadata are reverted to empty defaults.

---

## 6. Milestone Ownership Summary

| Milestone | Persistence Responsibility |
|---|---|
| **Milestone 1 (Current)** | Owns `watchedfolders.json` (app configuration, `"version": 1`). |
| **P0 — Cache & EXIF (Items 1–2)** | Introduces `cache_dir()/library-index.json` and `cache_dir()/thumbs/` cache. |
| **P0 — Favorites (Item 3)** | Introduces lazy `<folder>/.piccraft.json` sidecar with `"version": 1` and `"starred"` flags. |
| **P1 — Virtual Albums (Item 7)** | Introduces `data_local_dir()/albums.json` with `"version": 1` and portable relative photo references. |
| **P1 — Non-Destructive Edits & Tags (Items 8–10, 12)** | Extends `<folder>/.piccraft.json` with `"edits"`, `"tags"`, and `"caption"` fields (preserving `"version": 1` backward compatibility). |
| **P2 — Effects & Duplicates (Items 13, 15)** | Extends `"edits"` in `.piccraft.json` for creative filters and stores content/perceptual hashes inside `cache_dir()/library-index.json`. |
