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

`file-metadata.json` (version 3; version 2 is taken over, with its DNGs read again), also in the cache folder, remembers what each checked photo and its `.xmp` sidecar said (keywords, caption, rating, flag, sizes and dates) and which file caption was last dealt with, so only changed files are read again. It is safe to delete; see `app/src/file_meta.rs`.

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

Owned by **Milestone 1** (extended in future milestones only with backward-compatible `#[serde(default)]` fields, including `filmstrip_height` for the resizable Photo Viewer filmstrip). A folder sidecar that cannot be read is renamed to `.piccraft.json.damaged-<unix seconds>` before PicCraft writes a new one. `converted_nef` (`Keep`, `PicCraftFolder` or `Trash`) is the last choice for a NEF that was converted to DNG, and `converted_nef_always` says to do it without asking; both are left out while they have their defaults (`Keep` and `false`). `hide_kept_note` is `true` if the message about a RAW's edits was turned off, and is left out otherwise. The Search Options field toggles (`search_options`) are not saved; a value written by an earlier version is ignored. Each watched folder may carry an optional `excluded` list of subfolders that are not scanned or shown; it is omitted when empty, so older files load unchanged and files without exclusions are written byte-compatibly:

```json
{
  "version": 1,
  "watched_folders": [
    {
      "path": "C:/Users/Alice/Pictures",
      "mode": "ScanAlways",
      "excluded": ["C:/Users/Alice/Pictures/Corrupt Scans"]
    }
  ],
  "show_sample_gallery": true,
  "sample_gallery_only": false,
  "sidebar_tags_alphabetical": false
}
```

### 5.2 Cache & Index Data — `cache_dir()/library-index.json` (Implemented: `version: 5`, Hash-Sharded Layout `v2`)

Owned by **P0 (Persistent Thumbnail & Metadata Cache / EXIF & Picasa Metadata Reader)**. Strictly a derived, regenerable cache.

- **Current schema (`version: 5`, `layout_version: 2`)**: Each entry stores `source_id`, `file_size`, `modified_secs`, `tier`, `max_edge`, `rel_path`, `original_dims`, `cached_dims`, `embedded_keywords`, `embedded_scanned`, plus read-only Picasa/XMP people fields (`imported_people`, `people_sources`, `people_scanned`).
- **Hash-Sharded Disk Layout (`layout_version: 2`)**:
  - Thumbnails live at `cache_dir()/thumbs/<xx>/<full-hash>.jpg` and viewer previews live at `cache_dir()/previews/<xx>/<full-hash>.jpg`, where `<xx>` is strictly the first two lowercase hexadecimal characters (`00`..`ff`, max 256 shard directories per tier) of the unchanged cache hash (`compute_cache_key` is never altered).
  - **Non-destructive resumable migration (`layout-state.json`)**: Existing flat `v3`/`v4` caches (`thumbs/<hash>.jpg`, `previews/<hash>.jpg`) migrate in place off the UI thread after startup and grace period without wiping or regenerating valid artifacts. During transition, lookups check the sharded path first and fall back to the legacy flat path while all new writes use the sharded path. A compact atomic `cache_dir()/layout-state.json` checkpoints `not_started`, `in_progress`, `complete`, and `interrupted` so crashes or user-deferred runs resume cleanly.
- **`v6 -> v7` (Beta 12)**: marks each DNG thumbnail entry with `reread: true`, because earlier versions missed details stored at the end of the file. `reread_photo` reads keywords, people, date and details again, then removes the mark. Thumbnails are kept.
- **Non-destructive `v3/v4 -> v5` migration**: Upgrading from `version: 3` or `version: 4` to `version: 5` migrates `library-index.json` **in place** without deleting existing `thumbs/` or `previews/` files on disk (cache key hashes remain unchanged). Migrated v3 entries default to `people_scanned: false` and are backfilled once off the UI thread via lightweight header-only XMP + per-folder `.picasa.ini` reads (pausing immediately during user interaction) without re-decoding image pixels. Legacy `version < 3` caches (which lacked EXIF orientation support) still rebuild cleanly.
- **Supported read-only Picasa/XMP people formats**:
  - XMP MWG-RS face regions (`mwg-rs:RegionList` / `mwg-rs:Name` with `mwg-rs:Type="Face"`, source `"xmp-mwg-rs"`)
  - XMP Microsoft Photo regions (`MPReg:PersonDisplayName`, source `"xmp-mp"`)
  - IPTC Extension (`Iptc4xmpExt:PersonInImage` / `PersonName`, source `"iptc-person"`)
  - Picasa per-folder `.picasa.ini` / `Picasa.ini` `[Contacts2]` / `[Contacts]` + `faces=rect64(...),<contact_id>` (source `"picasa-ini-contacts2"`), with read-only fallback to Picasa's global `contacts.xml` (`"picasa-contacts-xml"`)
- **Privacy & unsupported formats**:
  - Face bounding-box coordinates (`mwg-rs:Area`, `MPReg:Rectangle`, `rect64(...)`) are intentionally discarded during parsing and never stored in `library-index.json` or exposed in diagnostics.
  - PicCraft never modifies original image files or `.picasa.ini` / `Picasa.ini` / `contacts.xml`; hiding or renaming imported people tags is persisted non-destructively via `hidden_tags` and `tags` in `<folder>/.piccraft.json`.
  - Intentionally not supported confidently: proprietary binary Picasa `.pmp` database files, multi-chunk Extended XMP (`http://ns.adobe.com/xmp/extension/` beyond the primary 64 KB APP1 packet), and heuristic guessing of person names from filenames or ordinary keywords.

```json
{
  "version": 4,
  "entries": {
    "9f8e7d6c5b4a1234": {
      "source_id": "d:/pictures/2026/reunion.jpg",
      "file_size": 482140,
      "modified_secs": 1732001200,
      "tier": "thumb",
      "max_edge": 320,
      "rel_path": "thumbs/9f8e7d6c5b4a1234.jpg",
      "original_dims": [4000, 3000],
      "cached_dims": [320, 240],
      "embedded_keywords": ["Niagara Falls"],
      "embedded_scanned": true,
      "imported_people": ["Peter Beens", "Jodie Beens"],
      "people_sources": ["xmp-mwg-rs", "picasa-ini-contacts2"],
      "people_scanned": true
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
- **Ratings & flags**: optional per-photo `"rating"` (integer 1–5, omitted when unrated) and `"flag"` (`"picked"` or `"rejected"`, omitted when unflagged). Older files without them load as unrated/unflagged; clearing both removes the fields (and the entry, if nothing else is stored).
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
      "rating": 4,
      "flag": "picked",
      "caption": "First light over the ridge",
      "tags": ["mountains", "sunrise"],
      "edits": { "version": 1, "...": "see below" }
    }
  }
}
```

**Saved edits (implemented in Beta 12, `saved_edits.rs`).** `"edits"` has its own version. A newer version than PicCraft knows is left alone, and that photo can't be saved.

| Field | Meaning |
|---|---|
| `version` | 1 |
| `in_place` | `true` if the photo's own file has the edits and `.PicCraft` has the original (JPEG and PNG); `false` if the file is never written to (RAW and other types). Since Beta 14 those edits are written down as they are made |
| `start` | The edits before the first step kept, omitted when there are none |
| `steps` | Up to 100 steps, each holding only the settings that changed from the one before |
| `at` | How many of the steps count; later ones were undone |
| `turned`, `shown` | Quarter turns when the photo was saved, so turning it afterwards still works |
| `file` | Size, modified time and hash of the photo as saved, to notice changes by other programs |
| `copy` | The same for the optional `_edited.jpg` of Betas 12 and 13. It is kept, but no longer written |
| `words` | The two lines on its frame when one of them is the photo's camera settings, for a picture that is drawn again later |

**Photos whose file is never written to** (RAW, HEIC, TIFF, GIF, BMP, WebP, TGA and Snagit) have only these steps since Beta 14. `disk_cache.rs` and `export.rs` draw them from the photo itself through `saved_edits::own_look`. For a RAW, every step says whether it starts from the camera's picture (`camera_start`), so RAW Settings can change without changing the photo.

**Virtual versions (implemented in Beta 12, `versions.rs`).** A version is one more entry in `photos`, with the same fields as a photo's. The sidecar's `version` stays 1.

- Its key is the photo's file name, ` · ` (a space, U+00B7 and a space) and the version's own name, as in `"IMG_1.jpg · version 2"`. A real file may have such a name too, so only `"version_of": "IMG_1.jpg"` makes the entry a version.
- Its `edits` always have `in_place: false`, no `copy`, and an empty `hash` in `file`. `words` holds the two lines on its frame when one of them is the photo's camera settings.
- It is drawn from the original in `.PicCraft`, or from the photo itself if there is none. No picture is saved for it except its thumbnail and preview in PicCraft's cache.
- An entry whose photo is missing is kept, so that a restored photo gets its versions back. **Clean Up JSON** offers to remove it.
- Beta 11 and earlier keep these entries when they save, but their **Clean Up JSON** takes them for leftovers.

**The hidden `.PicCraft` folder**, beside the photos, is never scanned or watched:

- `<name>` is the untouched original of a photo saved in place. Later saves never replace it.
- `<name>.edited.jpg` is the finished, full-size picture that Betas 12 and 13 made of a photo that isn't written to. None is made since Beta 14, and none is deleted unless its photo is. It is used only if the photo's steps are missing or can't be read, and its modified time matches the file's.
- `<name>.NEF` may also be a NEF that was converted to DNG, if the person chose to move it here. Only the DNG is then listed. If that name is taken, a number is added.
- `<stem> (earlier N).<ext>` is a version set aside because it differed from what was expected. PicCraft never deletes these.

A save makes and checks the original's copy first, writes the new picture to a temporary file, and only then replaces the photo. Moves, renames and deletions made in PicCraft take these files along.

**Lazy creation rule**: PicCraft never writes `.piccraft.json` into a folder just for browsing or viewing; a sidecar is created only when the user explicitly modifies metadata or edits a photo in that folder, and removed cleanly if all edits/metadata are reverted to empty defaults.

### 5.5 On-Disk Folder & Drag-Move Semantics (`file_ops.rs`)

- **Folder creation & rename (`New Folder`, `New Subfolder`, `Rename Folder`)**: Always operate on **real filesystem directories** after validating cross-platform naming rules (rejecting empty/reserved/illegal names and duplicates) and displaying the exact target path for explicit confirmation. PicCraft never silently creates virtual folders.
- **Drag photos into folders**: Dragging one or more thumbnails onto a folder in the sidebar **moves the actual photo files on disk**—it does not merely change PicCraft's view. Before any file moves:
  1. PicCraft shows an explicit confirmation dialog listing photo count, source folder(s), exact destination folder, conflict policy (`Rename automatically`, `Skip`, or `Cancel entire move` — never overwriting an existing file without explicit confirmation), and a Watch List option if the destination is unwatched.
  2. Moves execute transactionally: source `DiskCache` entries are invalidated first (so cached thumbnails can never map to the wrong source file), files move via atomic `fs::rename` (or verified copy + `set_modified` timestamp preservation + size verification before source removal across volumes), and `.piccraft.json` entries (including `tags`, `hidden_tags`, `starred`, `caption`, `edits`, and `extra` fields) plus in-memory imported people/keyword records migrate ONLY after the corresponding file move succeeds while preserving all unrelated photos in the source `.piccraft.json`.
  3. **Undo Move (`Ctrl+Z` / `Folder -> Undo Last Move`)** safely reverses the most recent completed move batch and restores migrated sidecar metadata without clobbering any newer files.

### 5.6 Cache Maintenance & Efficiency Investigation (`cache_maintenance.rs`)

- **Live 91k-photo cache measurement** (`C:\Users\Peter\AppData\Local\PicCraft\PicCraft\cache`, read-only audit):
  - Total: **1.88 GiB (2.01 GB)** across `90,831` thumbnails (`1.79 GiB`, **95.3%**, avg **20.6 KB/thumb** at `320 px` JPEG Q82), `184` on-demand viewer previews (`55.5 MB`, **2.9%**, avg **309 KB/preview** at `2048 px` JPEG Q88), and `library-index.json` (`34.6 MB`, **1.8%**).
  - Confirms **viewer previews are generated strictly on demand** (only 184 previews for 90,831 photos; unopened photos never generate previews).
- **Controlled quality/format/index benchmarks** (`cache_maintenance::tests::efficiency_investigation_benchmarks_quality_dimensions_and_index_speed`):
  - Thumbnails (2400×1600 textured photo): `320px @ Q82` = `6,077 B` (enc `32.5 ms`, dec `0.88 ms`); `320px @ Q75` = `5,243 B` (**-13.7%**); `320px @ Q70` = `4,980 B` (**-18.1%**); `256px @ Q80` = `4,245 B` (**-30.1%**); `image 0.25` pure-Rust `320px WebP` is **lossless-only** at `54,094 B` (**+790% larger** — ruled out without native `libwebp`).
  - Previews: `2048px @ Q88` = `795 KB`; `2048px @ Q82` = `605 KB` (**-23.8%**); `1600px @ Q82` = `342 KB` (**-57.0%**).
  - Compact `library-index.json` at `91,000` entries (with keywords + people): `27.78 MB`, serialize `1.02 s` (off-UI-thread under shared `RwLock` read), deserialize `0.68 s` (once at startup).
- **Chosen policy**: Keep the current `v4` JPEG cache format (`320 px` Q82 thumbnails, on-demand `2048 px` Q88 previews, compact `library-index.json`) so zero existing thumbnails or imported people/keyword metadata are invalidated. Provide safe **Open Cache Folder**, off-UI-thread CRC32-verified ZIP **Back Up Cache**, **Show Cache Statistics**, **Verify Cache**, **Remove Orphaned Cache Files** (removing only unreferenced files inside `thumbs/` and `previews/`), and explicitly confirmed **Rebuild Cache** under `Tools -> Cache Maintenance`. Future optional size-reduction knobs (opt-in Q75 for newly generated thumbnails and LRU eviction of unused `previews/` while preserving `thumbs/` and index metadata) are tracked in `app/tasks.md` without altering existing caches.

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
