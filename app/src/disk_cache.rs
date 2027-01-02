use crate::color_profile::ToSrgb;
use crate::diagnostics::ContentionMetrics;
use crate::model::{canonical_folder_key, canonical_key_is_within, PhotoItem, PhotoSource};
use egui::ColorImage;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufWriter, Cursor};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

/// Precomputed per-photo lookup record so switching folders across 50,000+ photos
/// recomputes exact ready/remaining counts in <1 ms with zero heap allocations.
pub struct IndexedPhotoFast {
    pub photo_key: String,
    pub canon_folder_key: String,
    pub thumb_hash: String,
}

pub const DEFAULT_THUMB_MAX_EDGE: u32 = 320;
pub const DEFAULT_PREVIEW_MAX_EDGE: u32 = 2048;
pub const PREVIEW_EDGE_PRESETS: &[u32] = &[1600, 2048, 3072];

/// Safe upper bounds for decoding untrusted/very large images without exhausting memory.
pub const MAX_SAFE_IMAGE_PIXELS: u64 = 1_000_000_000; // 1,000 MP
pub const MAX_SAFE_EDGE_DIMENSION: u32 = 100_000;
/// The least memory one unpacked picture may use, on a computer with little memory or where its
/// size can't be found. See `decode_budget`.
pub const MAX_SAFE_DECODE_BYTES: u64 = 512 * 1024 * 1024; // 512 MiB
/// The most memory one unpacked picture may use on any computer.
const MOST_DECODE_BYTES: u64 = 4 * 1024 * 1024 * 1024; // 4 GiB
/// Pictures needing more than this are unpacked one at a time.
const LARGE_DECODE_BYTES: u64 = 256 * 1024 * 1024;
/// The most pixels of an original sent to the graphics card; a bigger one is shown reduced.
const MAX_SHOWN_PIXELS: u64 = 120_000_000;
/// The longest side the graphics card takes, once the window is open. See `set_max_texture_side`.
static MAX_TEXTURE_SIDE: AtomicU32 = AtomicU32::new(8192);
/// Held while a large picture is unpacked, so two can't fill the memory between them.
static LARGE_DECODE: Mutex<()> = Mutex::new(());

/// The memory one unpacked picture may use: an eighth of the computer's, within limits. Unpacking
/// can briefly take twice that.
pub fn decode_budget() -> u64 {
    static BUDGET: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *BUDGET.get_or_init(|| budget_for(crate::platform::total_memory_bytes()))
}

fn budget_for(total_memory: Option<u64>) -> u64 {
    total_memory.map_or(MAX_SAFE_DECODE_BYTES, |m| (m / 8).clamp(MAX_SAFE_DECODE_BYTES, MOST_DECODE_BYTES))
}

/// Tells the cache the longest side a texture can have.
pub fn set_max_texture_side(side: usize) {
    MAX_TEXTURE_SIDE.store(u32::try_from(side).unwrap_or(u32::MAX).max(1024), Ordering::Relaxed);
}

/// Reduces an original that is too big for the graphics card; others are returned as they are.
fn fit_for_screen(img: DynamicImage, max_side: u32) -> DynamicImage {
    let (w, h) = (img.width(), img.height());
    let by_side = max_side as f64 / w.max(h) as f64;
    let by_pixels = (MAX_SHOWN_PIXELS as f64 / (w as f64 * h as f64)).sqrt();
    let scale = by_side.min(by_pixels);
    if scale >= 1.0 {
        return img;
    }
    let side = |n: u32| ((n as f64 * scale) as u32).max(1);
    img.thumbnail_exact(side(w), side(h))
}

/// Waits for any other large picture to be unpacked. Small pictures don't wait.
fn large_decode_turn(bytes: u64) -> Option<std::sync::MutexGuard<'static, ()>> {
    (bytes > LARGE_DECODE_BYTES).then(|| LARGE_DECODE.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Image resolution tier requested from the pipeline.
///
/// Ordinary library browsing uses `Thumbnail`, ordinary Photo Viewer browsing uses `Preview`,
/// and `Original` is strictly reserved for explicit full-resolution inspection, editing, or export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImageTier {
    /// Small grid/filmstrip thumbnail (default <= 320 px long edge), cached on disk.
    Thumbnail,
    /// Medium-resolution viewer preview (configurable long edge, e.g. 2048 or 3072 px), cached on disk.
    Preview,
    /// Full-resolution source image, loaded ONLY on explicit user inspection, editing, or export.
    Original,
}

impl ImageTier {
    pub fn as_tag(self) -> &'static str {
        match self {
            ImageTier::Thumbnail => "thumb",
            ImageTier::Preview => "preview",
            ImageTier::Original => "original",
        }
    }
}

/// Lightweight immutable snapshot of a photo needed by worker threads.
#[derive(Debug, Clone)]
pub struct PhotoDescriptor {
    #[allow(dead_code)]
    pub key: String,
    pub folder_key: String,
    pub source: PhotoSource,
    pub file_size: u64,
    pub modified_secs: i64,
}

impl PhotoDescriptor {
    /// The name of the virtual version this is, if it is one.
    fn version(&self) -> Option<&str> {
        let PhotoSource::Disk(path) = &self.source;
        crate::versions::in_key(&self.key, path)
    }

    pub fn from_item(item: &PhotoItem) -> Self {
        Self {
            key: item.key.clone(),
            folder_key: item.folder_key.clone(),
            source: item.source.clone(),
            file_size: item.file_size,
            modified_secs: item.modified_secs,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskCacheEntry {
    pub source_id: String,
    pub file_size: u64,
    pub modified_secs: i64,
    pub tier: String,
    pub max_edge: u32,
    pub rel_path: String,
    pub original_dims: Option<(u32, u32)>,
    pub cached_dims: (u32, u32),
    /// Read-only embedded XMP/IPTC/EXIF keywords extracted during thumbnail/preview generation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub embedded_keywords: Vec<String>,
    #[serde(default)]
    pub embedded_scanned: bool,
    /// Read-only imported people/person names (MWG-RS Face regions, MPReg, Iptc4xmpExt:PersonInImage,
    /// Picasa `.picasa.ini` `[Contacts2]`). Face coordinates are never stored.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub imported_people: Vec<String>,
    /// Distinct metadata sources that contributed `imported_people` (for diagnostics).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub people_sources: Vec<String>,
    #[serde(default)]
    pub people_scanned: bool,
    /// The date read from inside the photo (EXIF Date Taken, else the XMP created date), as
    /// `YYYY-MM-DD` or `YYYY-MM-DD HH:MM`. `None` with `taken_scanned` set means the photo has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taken: Option<String>,
    /// True once the photo's header has been read for `taken`. Older indexes lack it, which is
    /// what triggers the one-time date scan after updating.
    #[serde(default)]
    pub taken_scanned: bool,
    /// Camera details, position, title and caption read from inside the photo with
    /// `craft-metadata`. `None` with `details_scanned` set means the photo has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<crate::photo_details::StoredDetails>,
    /// True once the photo has been read for `details`. Older indexes lack it, which is what
    /// triggers the one-time scan after updating; new thumbnails leave it false for the same pass.
    #[serde(default)]
    pub details_scanned: bool,
    /// Read by a version that missed what some DNGs keep at the end of the file, so everything is
    /// read from the photo once more (see `reread_photo`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reread: bool,
    /// The picture was made with the photo's color profile, or the photo was checked and needs none.
    /// Older indexes lack it, so the photo is checked when its picture is next shown.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub colors_checked: bool,
}

/// How each photo in the details scan ended, counted for the log (diagnostics; no names kept).
static DETAILS_SCAN_RESULTS: std::sync::Mutex<std::collections::BTreeMap<&'static str, usize>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

fn count_details_result(result: &'static str) {
    if let Ok(mut map) = DETAILS_SCAN_RESULTS.lock() {
        *map.entry(result).or_insert(0) += 1;
    }
}

/// The details scan's results so far, as `stored 120, not a file 3`, and starts the count again.
pub fn take_details_scan_results() -> String {
    let Ok(mut map) = DETAILS_SCAN_RESULTS.lock() else {
        return String::new();
    };
    let text = map.iter().map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", ");
    map.clear();
    text
}

/// What reading one photo in the background pass found for the app to take in.
#[derive(Debug, Default)]
pub struct BackfillOutcome {
    /// People's names and where they came from, when the photo has any.
    pub people: Option<(Vec<String>, Vec<String>)>,
    /// A caption from the file that PicCraft should now show (see `read_details_for_photo`).
    pub file_caption: Option<String>,
    /// The photo's keywords, when a second reading found others than the first.
    pub keywords: Option<Vec<String>>,
}

/// A source file that could not be decoded or read. The size and modified-time signature lets
/// PicCraft skip unchanged failures without permanently blacklisting a file that may later be
/// repaired or replaced.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UnreadableFileRecord {
    pub path: String,
    pub file_size: u64,
    pub modified_secs: i64,
    pub reason: String,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub last_attempt_secs: i64,
}

impl UnreadableFileRecord {
    /// True when the file failed only because it is bigger than PicCraft's safe decode limits
    /// (pixel count, edge length, or memory), not because it is damaged.
    pub fn is_too_large(&self) -> bool {
        is_too_large_reason(&self.reason)
    }

    /// True for a failure that may not happen again: the file went over the lower size limits of
    /// earlier versions, or was not looked into for the kind of picture it is.
    fn deserves_another_try(&self) -> bool {
        self.reason.starts_with("Image too large to decode safely")
            || self.reason.ends_with("The image format could not be determined")
            || self.reason == OLD_HEIC_REASON
    }

    /// True when the file has no contents at all. Also recognises records saved by earlier
    /// versions, which kept the decoder's own message.
    pub fn is_empty_file(&self) -> bool {
        self.reason == EMPTY_FILE_REASON
            || (self.file_size == 0 && !self.reason.starts_with("Unable to"))
    }

    /// What to show in the Failed Files list: just the cause when it is known, otherwise the
    /// decoder's message and the number of attempts.
    pub fn display_reason(&self) -> String {
        if self.is_empty_file() {
            return EMPTY_FILE_REASON.to_string();
        }
        if self.is_too_large() {
            // Earlier versions added the decoder's own wording after the closing bracket.
            return match self.reason.split_once("): ") {
                Some((cause, _)) => format!("{cause})"),
                None => self.reason.clone(),
            };
        }
        format!(
            "{} — {} attempt{}",
            self.reason,
            self.attempts,
            if self.attempts == 1 { "" } else { "s" }
        )
    }
}

/// Failure reason for a file with no contents, such as one left behind by disk corruption.
pub const EMPTY_FILE_REASON: &str = "Empty file (0 bytes)";
const HEIC_REASON: &str = "This is a kind of HEIC photo that PicCraft can't open, or it is damaged";
/// Until Beta 13, no HEIC photo could be opened.
const OLD_HEIC_REASON: &str = "This is a HEIC photo, which PicCraft can't open yet";
const UNKNOWN_FORMAT_REASON: &str = "Not a kind of picture PicCraft can open";
/// Put before the reason when a file that failed earlier is skipped.
const PREVIOUSLY_FAILED: &str = "Previously failed: ";

fn is_too_large_reason(reason: &str) -> bool {
    reason.starts_with("Too large") || reason.starts_with("Image too large") || reason.contains("memory limit")
}

/// The reason without the note that it was found earlier.
pub fn failure_detail(reason: &str) -> &str {
    reason.strip_prefix(PREVIOUSLY_FAILED).unwrap_or(reason)
}

/// Why a photo can't be shown, in a few words that fit where its thumbnail would be.
pub fn failure_label(reason: &str) -> &'static str {
    let reason = failure_detail(reason);
    let says = |text: &str| reason.contains(text);
    if reason == EMPTY_FILE_REASON || says("expected 2 but found 0") {
        "Empty file"
    } else if is_too_large_reason(reason) || says("capture is too large") {
        "Too large to preview"
    } else if reason == HEIC_REASON {
        "Can't read this HEIC photo"
    } else if says("edits of this version") || says("This version was edited") {
        "Can't read this version's edits"
    } else if says("no finished picture") {
        "No picture in this Snagit file"
    } else if says("Snagit") {
        "Can't read this Snagit file"
    } else if reason == UNKNOWN_FORMAT_REASON || says("format could not be determined") {
        "Not a supported picture"
    } else if says("Unable to") {
        "Can't open this file"
    } else {
        "Damaged or unsupported file"
    }
}

/// Layout version 1 = legacy flat `thumbs/<hash>.jpg` & `previews/<hash>.jpg`.
pub const CACHE_LAYOUT_VERSION_FLAT: u32 = 1;
/// Layout version 2 = hash-sharded `thumbs/<xx>/<hash>.jpg` & `previews/<xx>/<hash>.jpg`.
pub const CACHE_LAYOUT_VERSION_SHARDED: u32 = 2;
pub const LAYOUT_STATE_FILENAME: &str = "layout-state.json";

/// Resumable state of the non-destructive flat -> hash-sharded cache layout migration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CacheLayoutMigrationState {
    #[default]
    NotStarted,
    InProgress,
    Complete,
    Interrupted,
}

impl CacheLayoutMigrationState {
    pub fn label(self) -> &'static str {
        match self {
            CacheLayoutMigrationState::NotStarted => "Not started",
            CacheLayoutMigrationState::InProgress => "In progress",
            CacheLayoutMigrationState::Complete => "Complete",
            CacheLayoutMigrationState::Interrupted => "Previously interrupted",
        }
    }
}

/// Small, crash-safe checkpoint file (`cache/layout-state.json`) persisted atomically so
/// cache reorganization can checkpoint progress without rewriting the multi-megabyte
/// `library-index.json` every batch, and cleanly detect interrupted migrations on next launch.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheLayoutStateFile {
    #[serde(default = "default_layout_state_file_version")]
    pub version: u32,
    #[serde(default = "default_layout_version")]
    pub layout_version: u32,
    #[serde(default)]
    pub migration_state: CacheLayoutMigrationState,
    #[serde(default)]
    pub total_files: usize,
    #[serde(default)]
    pub processed_files: usize,
    #[serde(default)]
    pub moved_files: usize,
    #[serde(default)]
    pub duplicates_resolved: usize,
    #[serde(default)]
    pub corrupt_removed: usize,
    #[serde(default)]
    pub failed_files: usize,
    #[serde(default)]
    pub remaining_files: usize,
}

fn default_layout_state_file_version() -> u32 {
    1
}

/// Live snapshot of cache layout & flat -> sharded reorganization status for UI banners,
/// Cache Maintenance dialogs, and automated tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheMigrationStatus {
    pub layout_version: u32,
    pub state: CacheLayoutMigrationState,
    pub total_files: usize,
    pub processed_files: usize,
    pub moved_files: usize,
    pub duplicates_resolved: usize,
    pub corrupt_removed: usize,
    pub failed_files: usize,
    pub remaining_files: usize,
    pub deferred_by_user: bool,
    pub last_error: Option<String>,
}

impl Default for CacheMigrationStatus {
    fn default() -> Self {
        Self {
            layout_version: CACHE_LAYOUT_VERSION_SHARDED,
            state: CacheLayoutMigrationState::Complete,
            total_files: 0,
            processed_files: 0,
            moved_files: 0,
            duplicates_resolved: 0,
            corrupt_removed: 0,
            failed_files: 0,
            remaining_files: 0,
            deferred_by_user: false,
            last_error: None,
        }
    }
}

impl CacheMigrationStatus {

    #[cfg(test)]
    fn to_state_file(&self) -> CacheLayoutStateFile {
        CacheLayoutStateFile {
            version: default_layout_state_file_version(),
            layout_version: self.layout_version,
            migration_state: self.state,
            total_files: self.total_files,
            processed_files: self.processed_files,
            moved_files: self.moved_files,
            duplicates_resolved: self.duplicates_resolved,
            corrupt_removed: self.corrupt_removed,
            failed_files: self.failed_files,
            remaining_files: self.remaining_files,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskCacheIndex {
    #[serde(default = "default_index_version")]
    pub version: u32,
    #[serde(default = "default_layout_version")]
    pub layout_version: u32,
    #[serde(default)]
    pub layout_migration_state: CacheLayoutMigrationState,
    #[serde(default)]
    pub entries: HashMap<String, DiskCacheEntry>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub unreadable_files: HashMap<String, UnreadableFileRecord>,
    /// When each viewer preview (index key) was last opened, in Unix seconds. Used to trim the
    /// least recently viewed previews first. Optional: older indexes simply omit it.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub preview_last_used: HashMap<String, i64>,
}

/// Version 7 marks the DNGs of older indexes to be read once more (see `DiskCacheEntry::reread`).
pub const CURRENT_CACHE_INDEX_VERSION: u32 = 7;
/// v3/v4 caches already have oriented thumbnails; migrate v3/v4 -> v5 in place without deleting thumbnails.
const MIN_MIGRATABLE_CACHE_INDEX_VERSION: u32 = 3;

fn default_index_version() -> u32 {
    CURRENT_CACHE_INDEX_VERSION
}

fn default_layout_version() -> u32 {
    CACHE_LAYOUT_VERSION_SHARDED
}

impl Default for DiskCacheIndex {
    fn default() -> Self {
        Self {
            version: default_index_version(),
            layout_version: default_layout_version(),
            layout_migration_state: CacheLayoutMigrationState::Complete,
            entries: HashMap::new(),
            unreadable_files: HashMap::new(),
            preview_last_used: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CacheConfig {
    /// Root cache directory (e.g. OS cache dir from `ProjectDirs::cache_dir()`).
    /// `None` disables disk persistence (used in headless screenshot checks).
    pub cache_dir: Option<PathBuf>,
    pub thumb_max_edge: u32,
    pub preview_max_edge: u32,
    /// Use the camera-rendered JPEG embedded in a RAW file instead of developing its sensor data.
    pub camera_previews: crate::raw_settings::CameraPreviews,
    /// Read the file itself, even when it has saved edits that are kept beside it.
    pub original: bool,
    /// Leave the photo in the colors of its own profile, for editing. Otherwise it is made sRGB.
    pub own_colors: bool,
    pub max_source_pixels: u64,
    pub max_decode_bytes: u64,
}

impl CacheConfig {
    pub fn default_os_cache(preview_max_edge: u32) -> Self {
        let cache_dir = directories::ProjectDirs::from("com", "PicCraft", "PicCraft")
            .map(|dirs| dirs.cache_dir().to_path_buf());
        Self {
            cache_dir,
            thumb_max_edge: DEFAULT_THUMB_MAX_EDGE,
            preview_max_edge: preview_max_edge.clamp(640, 4096),
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: decode_budget(),
        }
    }

    /// Like `default_os_cache`, but uses the user's chosen folder when there is one.
    pub fn for_location(preview_max_edge: u32, custom: Option<&Path>) -> Self {
        let mut cfg = Self::default_os_cache(preview_max_edge);
        if let Some(dir) = custom {
            cfg.cache_dir = Some(dir.to_path_buf());
        }
        cfg
    }

    pub fn in_memory_only(preview_max_edge: u32) -> Self {
        Self {
            cache_dir: None,
            thumb_max_edge: DEFAULT_THUMB_MAX_EDGE,
            preview_max_edge: preview_max_edge.clamp(640, 4096),
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: decode_budget(),
        }
    }

    pub fn max_edge_for_tier(&self, tier: ImageTier) -> Option<u32> {
        match tier {
            ImageTier::Thumbnail => Some(self.thumb_max_edge),
            ImageTier::Preview => Some(self.preview_max_edge),
            ImageTier::Original => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    UnsupportedOrCorrupt(String),
    TooLarge(String),
    Io(String),
    PreviouslyUnreadable(String),
}

impl DecodeError {
    pub fn message(&self) -> &str {
        match self {
            DecodeError::UnsupportedOrCorrupt(s)
            | DecodeError::TooLarge(s)
            | DecodeError::Io(s)
            | DecodeError::PreviouslyUnreadable(s) => s,
        }
    }
}

/// A RAW developed for Review RAW/JPEG Pairs.
pub struct DevelopedRaw {
    pub image: ColorImage,
    /// Full size, as displayed.
    pub dims: (u32, u32),
    /// The sensor data can't be developed, so this is the camera's embedded picture.
    pub camera_picture: bool,
}

pub struct DecodedArtifact {
    pub image: Option<ColorImage>,
    pub original_dims: Option<(u32, u32)>,
    #[allow(dead_code)]
    pub output_dims: (u32, u32),
    #[allow(dead_code)]
    pub was_disk_hit: bool,
    /// True only when a `Thumbnail` artifact was newly written to the persistent disk cache
    /// (not previously present on disk), enabling exact monotonic remaining-count tracking.
    pub newly_cached_thumb: bool,
    /// Read-only embedded keywords discovered from XMP/IPTC/EXIF metadata (or cached index).
    pub embedded_keywords: Option<Vec<String>>,
    /// Read-only imported people names + source identifiers discovered from XMP face/person tags
    /// or Picasa `.picasa.ini` `[Contacts2]` (kept separate from ordinary embedded keywords).
    pub imported_people: Option<(Vec<String>, Vec<String>)>,
    /// A caption read from the file of a photo seen for the first time (see
    /// `read_details_for_photo`), for the app to store.
    pub file_caption: Option<String>,
}

/// Deterministic, restart-stable 128-bit hex hash (dual FNV-1a with distinct seeds)
/// encoding source identity, file size, modified timestamp, tier, and target long-edge.
pub fn compute_cache_key(
    photo: &PhotoDescriptor,
    tier: ImageTier,
    max_edge: u32,
) -> String {
    let source_id = match &photo.source {
        PhotoSource::Disk(p) => canonical_folder_key(&p.to_string_lossy()),
    };
    // Only the RAW viewer tier changed. Keep existing grid and ordinary photo cache keys.
    let version = if tier == ImageTier::Preview && crate::scanner::is_raw_extension(Path::new(&source_id)) {
        "raw-preview-v4"
    } else { "v3" };
    let mut payload = format!(
        "{version}|{}|{}|{}|{}|{}",
        source_id,
        photo.file_size,
        photo.modified_secs,
        tier.as_tag(),
        max_edge
    );
    // Its picture is another one, though its file is the same.
    if let Some(name) = photo.version() { payload.push_str(&format!("|version {}", name.to_lowercase())); }
    let h1 = fnv1a_64(payload.as_bytes(), 0xcbf29ce484222325);
    let h2 = fnv1a_64(payload.as_bytes(), 0x84222325cbf29ce4 ^ 0x9e3779b97f4a7c15);
    format!("{:016x}{:016x}", h1, h2)
}

pub(crate) fn fnv1a_64(bytes: &[u8], seed: u64) -> u64 {
    let mut hash = seed;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Derives the 2-character lowercase hexadecimal shard directory (`00`..`ff`, max 256 directories)
/// strictly from the first two hex characters of the existing cache hash.
pub fn shard_prefix_for_hash(hash: &str) -> String {
    let bytes = hash.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_hexdigit() && bytes[1].is_ascii_hexdigit() {
        let mut s = String::with_capacity(2);
        s.push((bytes[0] as char).to_ascii_lowercase());
        s.push((bytes[1] as char).to_ascii_lowercase());
        s
    } else {
        "00".to_string()
    }
}

/// Returns true iff `name` is a valid 2-character hexadecimal shard directory (`00`..`ff`).
pub fn is_valid_shard_dir_name(name: &str) -> bool {
    name.len() == 2 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn tier_subdir(tier: ImageTier) -> Option<&'static str> {
    match tier {
        ImageTier::Thumbnail => Some("thumbs"),
        ImageTier::Preview => Some("previews"),
        ImageTier::Original => None,
    }
}

/// Relative index path for the hash-sharded cache layout: `<subdir>/<xx>/<hash>.jpg`.
pub fn sharded_rel_path(subdir: &str, hash: &str) -> String {
    format!("{}/{}/{}.jpg", subdir, shard_prefix_for_hash(hash), hash)
}

/// Relative index path for the legacy flat cache layout: `<subdir>/<hash>.jpg`.
#[allow(dead_code)]
pub fn legacy_flat_rel_path(subdir: &str, hash: &str) -> String {
    format!("{}/{}.jpg", subdir, hash)
}

/// Absolute disk path for the hash-sharded layout: `<cache_dir>/<subdir>/<xx>/<hash>.jpg`.
pub fn sharded_artifact_path(cache_dir: &Path, subdir: &str, hash: &str) -> PathBuf {
    cache_dir
        .join(subdir)
        .join(shard_prefix_for_hash(hash))
        .join(format!("{}.jpg", hash))
}

/// Absolute disk path for the legacy flat layout: `<cache_dir>/<subdir>/<hash>.jpg`.
pub fn legacy_flat_artifact_path(cache_dir: &Path, subdir: &str, hash: &str) -> PathBuf {
    cache_dir.join(subdir).join(format!("{}.jpg", hash))
}

/// Dual-layout cache lookup: checks the hash-sharded path first, then falls back to the legacy
/// flat path so existing flat caches remain 100% usable before and during migration.
pub fn resolve_existing_artifact_path(
    cache_dir: &Path,
    subdir: &str,
    hash: &str,
) -> Option<PathBuf> {
    let sharded = sharded_artifact_path(cache_dir, subdir, hash);
    if sharded.is_file() {
        return Some(sharded);
    }
    let flat = legacy_flat_artifact_path(cache_dir, subdir, hash);
    if flat.is_file() {
        return Some(flat);
    }
    None
}

/// Lightweight validation for cached JPEG artifacts (non-empty file with valid JPEG SOI header
/// `0xFF 0xD8`), avoiding full pixel decode overhead during large-cache reorganization while
/// reliably catching 0-byte or corrupt files.
#[cfg(test)]
pub fn is_valid_jpeg_cache_file(path: &Path) -> bool {
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let Ok(meta) = f.metadata() else {
        return false;
    };
    if !meta.is_file() || meta.len() < 4 {
        return false;
    }
    use std::io::Read;
    let mut header = [0u8; 2];
    if f.read_exact(&mut header).is_err() {
        return false;
    }
    header == [0xFF, 0xD8]
}

pub fn read_layout_state_file(cache_dir: &Path) -> Option<CacheLayoutStateFile> {
    let path = cache_dir.join(LAYOUT_STATE_FILENAME);
    let raw = fs::read_to_string(&path).ok()?;
    serde_json::from_str::<CacheLayoutStateFile>(&raw).ok()
}

#[cfg(test)]
pub fn write_layout_state_file_atomic(
    cache_dir: &Path,
    state: &CacheLayoutStateFile,
) -> std::io::Result<()> {
    fs::create_dir_all(cache_dir)?;
    let target = cache_dir.join(LAYOUT_STATE_FILENAME);
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
    craft_atomic::atomic_write(&target, json.as_bytes())
}

/// Determines the startup layout migration state from the on-disk checkpoint (if any) and the
/// actual count of remaining legacy flat `.jpg` files found in `thumbs/` and `previews/`.
fn resolve_initial_migration_status(
    cache_dir: &Path,
    legacy_flat_count: usize,
) -> CacheMigrationStatus {
    let saved = read_layout_state_file(cache_dir);
    if legacy_flat_count == 0 {
        let (moved, dups, corrupt) = saved
            .as_ref()
            .map(|s| (s.moved_files, s.duplicates_resolved, s.corrupt_removed))
            .unwrap_or((0, 0, 0));
        let processed = saved.as_ref().map(|s| s.processed_files).unwrap_or(0);
        let total = saved.as_ref().map(|s| s.total_files).unwrap_or(processed);
        return CacheMigrationStatus {
            layout_version: CACHE_LAYOUT_VERSION_SHARDED,
            state: CacheLayoutMigrationState::Complete,
            total_files: total,
            processed_files: processed,
            moved_files: moved,
            duplicates_resolved: dups,
            corrupt_removed: corrupt,
            failed_files: 0,
            remaining_files: 0,
            deferred_by_user: false,
            last_error: None,
        };
    }

    if let Some(prev) = saved {
        if matches!(
            prev.migration_state,
            CacheLayoutMigrationState::InProgress | CacheLayoutMigrationState::Interrupted
        ) {
            let total = prev
                .total_files
                .max(prev.processed_files.saturating_add(legacy_flat_count));
            return CacheMigrationStatus {
                layout_version: CACHE_LAYOUT_VERSION_FLAT,
                state: CacheLayoutMigrationState::Interrupted,
                total_files: total,
                processed_files: prev.processed_files,
                moved_files: prev.moved_files,
                duplicates_resolved: prev.duplicates_resolved,
                corrupt_removed: prev.corrupt_removed,
                failed_files: 0,
                remaining_files: legacy_flat_count,
                deferred_by_user: false,
                last_error: None,
            };
        }
    }

    CacheMigrationStatus {
        layout_version: CACHE_LAYOUT_VERSION_FLAT,
        state: CacheLayoutMigrationState::NotStarted,
        total_files: legacy_flat_count,
        processed_files: 0,
        moved_files: 0,
        duplicates_resolved: 0,
        corrupt_removed: 0,
        failed_files: 0,
        remaining_files: legacy_flat_count,
        deferred_by_user: false,
        last_error: None,
    }
}

/// Thread-safe persistent disk cache storing thumbnails and medium-resolution previews
/// strictly separated from original photo sources.
pub struct DiskCache {
    config: Mutex<CacheConfig>,
    index: RwLock<DiskCacheIndex>,
    /// In-memory set of thumbnail cache-key hashes currently on disk (`thumbs/<hash>.jpg`),
    /// populated once at startup and kept in sync on writes/removals/clears for O(1) remaining counts.
    cached_thumb_hashes: Mutex<HashSet<String>>,
    /// In-memory set of preview cache-key hashes currently on disk (`previews/<hash>.jpg`)
    /// so UI-thread `is_likely_disk_hit(..., Preview)` never acquires `index`.
    cached_preview_hashes: Mutex<HashSet<String>>,
    /// Cached read-only Picasa `.picasa.ini` / `Picasa.ini` rotations and `[Contacts2]` people
    /// per folder so a folder with thousands of photos parses `.picasa.ini` at most once.
    picasa_folder_cache: Mutex<HashMap<PathBuf, Arc<crate::embedded_keywords::PicasaIniFolderData>>>,
    dirty_writes: AtomicUsize,
    index_save: Mutex<()>,
    /// The one-time date scan: photos it started with, and photos still to read.
    date_scan_total: AtomicUsize,
    date_scan_left: AtomicUsize,
    /// Previews opened since the last idle commit (index key -> Unix seconds). Kept in memory only;
    /// `commit_preview_touches` merges it into the index when the app is idle or closing.
    preview_touched: Mutex<HashMap<String, i64>>,
    last_index_flush: Mutex<Instant>,
    pause_index_flushes: AtomicBool,
    /// True once `library-index.json` and `thumbs/`/`previews/` startup scan have finished.
    /// When `false` (async deferred startup in progress), `flush_index()` is a no-op so closing
    /// the app mid-startup can NEVER overwrite the on-disk index with incomplete data.
    initialized: Arc<AtomicBool>,
    init_cancel: Arc<AtomicBool>,
    init_duration_us: Arc<AtomicU64>,
    /// Live flat -> hash-sharded reorganization status & cooperative cancellation/running flags.
    migration_status: Mutex<CacheMigrationStatus>,
    migration_cancel: Arc<AtomicBool>,
    migration_running: Arc<AtomicBool>,
    /// Persistent on-disk byte total of PicCraft-owned files inside `cache_dir`
    /// (`thumbs/*.jpg`, `thumbs/<xx>/*.jpg`, `previews/*.jpg`, `previews/<xx>/*.jpg`,
    /// and `library-index.json`), maintained incrementally on writes/removals/clears without
    /// scanning the directory every UI frame. Completely separate from in-memory / GPU texture memory.
    disk_bytes: AtomicU64,
    pub disk_hits: AtomicUsize,
    pub source_decodes: AtomicUsize,
    pub original_tier_loads: AtomicUsize,
    pub contention: Arc<ContentionMetrics>,
}

impl DiskCache {
    pub fn new(config: CacheConfig) -> Self {
        Self::new_with_metrics(config, ContentionMetrics::new())
    }

    pub fn new_with_metrics(config: CacheConfig, contention: Arc<ContentionMetrics>) -> Self {
        let t0 = Instant::now();
        let index = config
            .cache_dir
            .as_deref()
            .map(load_or_reset_disk_index)
            .unwrap_or_default();
        let (initial_bytes, thumb_hashes, preview_hashes, legacy_flat_count) = config
            .cache_dir
            .as_deref()
            .map(|d| scan_owned_disk_cache_cancellable(d, None))
            .unwrap_or_else(|| (0, HashSet::new(), HashSet::new(), 0));
        let initial_migration = config
            .cache_dir
            .as_deref()
            .map(|d| resolve_initial_migration_status(d, legacy_flat_count))
            .unwrap_or_default();

        Self {
            config: Mutex::new(config),
            index: RwLock::new(index),
            cached_thumb_hashes: Mutex::new(thumb_hashes),
            cached_preview_hashes: Mutex::new(preview_hashes),
            picasa_folder_cache: Mutex::new(HashMap::new()),
            dirty_writes: AtomicUsize::new(0),
            index_save: Mutex::new(()),
            date_scan_total: AtomicUsize::new(0),
            date_scan_left: AtomicUsize::new(0),
            preview_touched: Mutex::new(HashMap::new()),
            last_index_flush: Mutex::new(Instant::now()),
            pause_index_flushes: AtomicBool::new(false),
            initialized: Arc::new(AtomicBool::new(true)),
            init_cancel: Arc::new(AtomicBool::new(false)),
            init_duration_us: Arc::new(AtomicU64::new(t0.elapsed().as_micros() as u64)),
            migration_status: Mutex::new(initial_migration),
            migration_cancel: Arc::new(AtomicBool::new(false)),
            migration_running: Arc::new(AtomicBool::new(false)),
            disk_bytes: AtomicU64::new(initial_bytes),
            disk_hits: AtomicUsize::new(0),
            source_decodes: AtomicUsize::new(0),
            original_tier_loads: AtomicUsize::new(0),
            contention,
        }
    }

    /// Creates a `DiskCache` handle in <1 ms on the UI thread WITHOUT synchronously parsing
    /// `library-index.json` or walking `thumbs/` on disk. Call `run_deferred_init()` from a
    /// background thread after the first UI frame paints so window startup never blocks.
    pub fn new_deferred(config: CacheConfig, contention: Arc<ContentionMetrics>) -> Self {
        let immediately_ready = config.cache_dir.is_none();
        Self {
            config: Mutex::new(config),
            index: RwLock::new(DiskCacheIndex::default()),
            cached_thumb_hashes: Mutex::new(HashSet::new()),
            cached_preview_hashes: Mutex::new(HashSet::new()),
            picasa_folder_cache: Mutex::new(HashMap::new()),
            dirty_writes: AtomicUsize::new(0),
            index_save: Mutex::new(()),
            date_scan_total: AtomicUsize::new(0),
            date_scan_left: AtomicUsize::new(0),
            preview_touched: Mutex::new(HashMap::new()),
            last_index_flush: Mutex::new(Instant::now()),
            pause_index_flushes: AtomicBool::new(false),
            initialized: Arc::new(AtomicBool::new(immediately_ready)),
            init_cancel: Arc::new(AtomicBool::new(false)),
            init_duration_us: Arc::new(AtomicU64::new(0)),
            migration_status: Mutex::new(CacheMigrationStatus::default()),
            migration_cancel: Arc::new(AtomicBool::new(false)),
            migration_running: Arc::new(AtomicBool::new(false)),
            disk_bytes: AtomicU64::new(0),
            disk_hits: AtomicUsize::new(0),
            source_decodes: AtomicUsize::new(0),
            original_tier_loads: AtomicUsize::new(0),
            contention,
        }
    }

    /// Returns true once persistent cache index and file hashes have finished loading.
    pub fn is_initialized(&self) -> bool {
        self.initialized.load(Ordering::Acquire)
    }

    /// Returns the measured duration of persistent cache initialization in milliseconds once complete.
    pub fn init_duration_ms(&self) -> Option<f64> {
        if self.is_initialized() {
            Some(self.init_duration_us.load(Ordering::Relaxed) as f64 / 1000.0)
        } else {
            None
        }
    }

    /// Signals any in-progress background cache initialization to abort cleanly on shutdown.
    pub fn cancel_init(&self) {
        self.init_cancel.store(true, Ordering::Release);
    }

    fn unreadable_key(path: &Path) -> String {
        canonical_folder_key(&path.to_string_lossy())
    }

    fn source_path_for(photo: &PhotoDescriptor) -> Option<&Path> {
        match &photo.source {
            PhotoSource::Disk(path) => Some(path.as_path()),
        }
    }

    /// Returns a persistent failure only when the source file still has the same signature.
    pub fn unreadable_failure_for(&self, photo: &PhotoDescriptor) -> Option<UnreadableFileRecord> {
        let path = Self::source_path_for(photo)?;
        let key = Self::unreadable_key(path);
        let idx = self.index.read().ok()?;
        let record = idx.unreadable_files.get(&key)?;
        (record.file_size == photo.file_size && record.modified_secs == photo.modified_secs)
            .then(|| record.clone())
    }

    /// Records a failed source read/decode without modifying the original file.
    pub fn record_unreadable_failure(&self, photo: &PhotoDescriptor, reason: &str) {
        // The file itself may be fine.
        if photo.version().is_some() { return; }
        let Some(path) = Self::source_path_for(photo) else {
            return;
        };
        let key = Self::unreadable_key(path);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or_default();
        if let Ok(mut idx) = self.index.write() {
            let attempts = idx
                .unreadable_files
                .get(&key)
                .filter(|r| {
                    r.file_size == photo.file_size && r.modified_secs == photo.modified_secs
                })
                .map(|r| r.attempts.saturating_add(1))
                .unwrap_or(1);
            idx.unreadable_files.insert(
                key,
                UnreadableFileRecord {
                    path: path.to_string_lossy().into_owned(),
                    file_size: photo.file_size,
                    modified_secs: photo.modified_secs,
                    reason: reason.to_string(),
                    attempts,
                    last_attempt_secs: now,
                },
            );
            self.dirty_writes.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Clears one failure record so the next scheduled request retries the source.
    pub fn clear_unreadable_failure(&self, path: &Path) {
        let key = Self::unreadable_key(path);
        if let Ok(mut idx) = self.index.write() {
            if idx.unreadable_files.remove(&key).is_some() {
                self.dirty_writes.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// Forgets the failures in `folder` and the folders inside it, so those files are tried again.
    pub fn clear_unreadable_failures_in(&self, folder: &str) {
        let folder = canonical_folder_key(folder);
        if let Ok(mut idx) = self.index.write() {
            let before = idx.unreadable_files.len();
            idx.unreadable_files.retain(|path, _| !canonical_key_is_within(path, &folder));
            if idx.unreadable_files.len() != before {
                self.dirty_writes.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// The photos in `indexed` that failed before and haven't changed since. They are not waiting
    /// for a thumbnail: none will be made until the file changes or the person asks for a retry.
    pub fn known_failed_thumbs<'a>(
        &self,
        indexed: impl Iterator<Item = &'a IndexedPhotoFast>,
    ) -> HashSet<String> {
        let edge = self.config.lock().map(|c| c.thumb_max_edge).unwrap_or(DEFAULT_THUMB_MAX_EDGE);
        let failed: HashSet<String> = self
            .unreadable_files()
            .into_iter()
            .map(|r| {
                let photo = PhotoDescriptor {
                    key: r.path.clone(),
                    folder_key: String::new(),
                    source: PhotoSource::Disk(PathBuf::from(r.path)),
                    file_size: r.file_size,
                    modified_secs: r.modified_secs,
                };
                compute_cache_key(&photo, ImageTier::Thumbnail, edge)
            })
            .collect();
        if failed.is_empty() {
            return HashSet::new();
        }
        indexed
            .filter(|p| failed.contains(&p.thumb_hash) && !self.has_thumb_hash(&p.thumb_hash))
            .map(|p| p.photo_key.clone())
            .collect()
    }

    /// Whether the thumbnail with this precomputed hash is in the cache.
    pub fn has_thumb_hash(&self, hash: &str) -> bool {
        self.cached_thumb_hashes.lock().map(|h| h.contains(hash)).unwrap_or(false)
    }

    pub fn clear_all_unreadable_failures(&self) {
        if let Ok(mut idx) = self.index.write() {
            if !idx.unreadable_files.is_empty() {
                idx.unreadable_files.clear();
                self.dirty_writes.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// `(all failed files, of which too large to decode safely)`; cheap, no cloning.
    pub fn unreadable_counts(&self) -> (usize, usize) {
        self.index
            .read()
            .map(|idx| {
                let total = idx.unreadable_files.len();
                let large = idx.unreadable_files.values().filter(|r| r.is_too_large()).count();
                (total, large)
            })
            .unwrap_or((0, 0))
    }

    pub fn unreadable_files(&self) -> Vec<UnreadableFileRecord> {
        let mut records = self
            .index
            .read()
            .map(|idx| idx.unreadable_files.values().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        records.sort_by_key(|r| r.path.to_ascii_lowercase());
        records
    }

    /// Performs persistent disk-cache initialization off the UI thread (`library-index.json` load
    /// + owned cache file scan), merging cleanly with any visible thumbnails already decoded
    /// while startup was running. Returns `true` if initialization completed (false if cancelled).
    pub fn run_deferred_init(&self) -> bool {
        if self.is_initialized() {
            return true;
        }
        let Some(root) = self.cache_dir() else {
            self.initialized.store(true, Ordering::Release);
            return true;
        };
        if self.init_cancel.load(Ordering::Acquire) {
            return false;
        }
        let t0 = Instant::now();
        // Staging files left by a save that was cut off.
        let _ = craft_atomic::sweep_temp_files(&root, Duration::from_secs(3600));
        let loaded_index = load_or_reset_disk_index(&root);
        if self.init_cancel.load(Ordering::Acquire) {
            return false;
        }
        let (scanned_bytes, thumb_hashes, preview_hashes, legacy_flat_count) =
            scan_owned_disk_cache_cancellable(&root, Some(&self.init_cancel));
        if self.init_cancel.load(Ordering::Acquire) {
            return false;
        }
        let initial_migration = resolve_initial_migration_status(&root, legacy_flat_count);

        if let Ok(mut idx) = self.index.write() {
            // Merge loaded entries while preserving any fresher entries written by fast-lane visible loads.
            // Every field is named, so one added later can't be left behind here and then lost when
            // the index is saved.
            let DiskCacheIndex {
                version,
                layout_version: _,
                layout_migration_state: _,
                entries,
                unreadable_files,
                preview_last_used,
            } = loaded_index;
            for (k, v) in entries {
                idx.entries.entry(k).or_insert(v);
            }
            for (k, v) in unreadable_files {
                // Forget files that no longer count as photos, such as a Mac's `._` files.
                if crate::scanner::is_supported_image(Path::new(&v.path)) && !v.deserves_another_try() {
                    idx.unreadable_files.entry(k).or_insert(v);
                }
            }
            for (k, v) in preview_last_used {
                idx.preview_last_used.entry(k).or_insert(v);
            }
            idx.version = version;
            idx.layout_version = initial_migration.layout_version;
            idx.layout_migration_state = initial_migration.state;
        }
        if let Ok(mut ms) = self.migration_status.lock() {
            *ms = initial_migration;
        }
        if let Ok(mut hashes) = self.cached_thumb_hashes.lock() {
            hashes.extend(thumb_hashes);
        }
        if let Ok(mut hashes) = self.cached_preview_hashes.lock() {
            hashes.extend(preview_hashes);
        }
        self.disk_bytes.store(scanned_bytes, Ordering::Relaxed);
        self.init_duration_us
            .store(t0.elapsed().as_micros() as u64, Ordering::Relaxed);
        self.initialized.store(true, Ordering::Release);
        true
    }

    #[cfg(test)]
    pub fn migration_status(&self) -> CacheMigrationStatus {
        self.migration_status
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    /// Waits briefly for a cancelled migration worker to exit cleanly during shutdown or Rebuild Cache.
    pub fn wait_for_migration_stop(&self, timeout: Duration) {
        self.migration_cancel.store(true, Ordering::Release);
        let deadline = Instant::now() + timeout;
        while self.migration_running.load(Ordering::Acquire) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Executes the non-destructive, resumable, crash-safe flat -> hash-sharded migration.
    ///
    /// - Moves `thumbs/<hash>.jpg` -> `thumbs/<xx>/<hash>.jpg` and `previews/<hash>.jpg` -> `previews/<xx>/<hash>.jpg`
    ///   strictly using the first two hex characters of the existing cache hash.
    /// - Never overwrites a valid sharded destination file; deduplicates valid duplicates cleanly,
    ///   replaces corrupt destination files atomically, removes corrupt flat files safely, and
    ///   leaves source files intact if a filesystem move fails.
    /// - Yields cooperatively whenever `yield_flag` is set (user interaction / visible thumbnails)
    ///   and checkpoints progress to `layout-state.json` so interruption or crash resumes cleanly.
    #[cfg(test)]
    pub fn run_layout_migration(
        &self,
        cancel: &AtomicBool,
        yield_flag: Option<&AtomicBool>,
        throttle_between_batches: bool,
        on_progress: Option<&dyn Fn(&CacheMigrationStatus)>,
    ) -> CacheMigrationStatus {
        let Some(root) = self.cache_dir() else {
            return CacheMigrationStatus::default();
        };
        if self
            .migration_running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return self.migration_status();
        }
        self.migration_cancel.store(false, Ordering::Release);

        // Guard ensuring `migration_running` always resets even on early return.
        struct RunningGuard<'a>(&'a AtomicBool);
        impl Drop for RunningGuard<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        let _guard = RunningGuard(&self.migration_running);

        // 1. Collect remaining legacy flat `.jpg` files in `thumbs/` and `previews/` (top-level only).
        let mut flat_items: Vec<(&'static str, String, PathBuf)> = Vec::new();
        for subdir in ["thumbs", "previews"] {
            if cancel.load(Ordering::Acquire) || self.migration_cancel.load(Ordering::Acquire) {
                break;
            }
            let dir_path = root.join(subdir);
            let Ok(entries) = fs::read_dir(&dir_path) else {
                continue;
            };
            for entry in entries.flatten() {
                if cancel.load(Ordering::Acquire) || self.migration_cancel.load(Ordering::Acquire) {
                    break;
                }
                let path = entry.path();
                let Ok(ft) = entry.file_type() else {
                    continue;
                };
                if !ft.is_file() {
                    continue;
                }
                let is_jpg = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|ext| ext.eq_ignore_ascii_case("jpg"))
                    .unwrap_or(false);
                if !is_jpg {
                    continue;
                }
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    if !stem.is_empty() {
                        flat_items.push((subdir, stem.to_string(), path));
                    }
                }
            }
        }

        let mut status = self.migration_status();
        status.deferred_by_user = false;
        status.last_error = None;
        status.failed_files = 0;

        if cancel.load(Ordering::Acquire) || self.migration_cancel.load(Ordering::Acquire) {
            status.remaining_files = flat_items.len();
            if status.remaining_files > 0 {
                status.state = CacheLayoutMigrationState::Interrupted;
                status.layout_version = CACHE_LAYOUT_VERSION_FLAT;
            }
            let _ = write_layout_state_file_atomic(&root, &status.to_state_file());
            if let Ok(mut ms) = self.migration_status.lock() {
                *ms = status.clone();
            }
            return status;
        }

        if flat_items.is_empty() {
            status.state = CacheLayoutMigrationState::Complete;
            status.layout_version = CACHE_LAYOUT_VERSION_SHARDED;
            status.remaining_files = 0;
            let updated_index = self.normalize_index_paths_to_sharded(&root);
            let _ = write_layout_state_file_atomic(&root, &status.to_state_file());
            if let Ok(mut ms) = self.migration_status.lock() {
                *ms = status.clone();
            }
            if updated_index {
                self.flush_index();
            }
            if let Some(cb) = on_progress {
                cb(&status);
            }
            return status;
        }

        // Preserve cumulative progress across interrupted/resumed runs.
        status.state = CacheLayoutMigrationState::InProgress;
        status.layout_version = CACHE_LAYOUT_VERSION_FLAT;
        status.remaining_files = flat_items.len();
        status.total_files = status
            .total_files
            .max(status.processed_files.saturating_add(flat_items.len()));
        let _ = write_layout_state_file_atomic(&root, &status.to_state_file());
        if let Ok(mut ms) = self.migration_status.lock() {
            *ms = status.clone();
        }
        if let Some(cb) = on_progress {
            cb(&status);
        }

        let mut created_shard_dirs: HashSet<(&'static str, String)> = HashSet::with_capacity(512);
        let mut pending_index_updates: Vec<(String, String)> = Vec::with_capacity(128);
        let mut cancelled_mid_run = false;

        for (i, (subdir, hash, src_path)) in flat_items.iter().enumerate() {
            if cancel.load(Ordering::Acquire) || self.migration_cancel.load(Ordering::Acquire) {
                cancelled_mid_run = true;
                break;
            }
            // Yield cooperatively whenever user interaction or visible thumbnail loads are active.
            if let Some(yf) = yield_flag {
                while yf.load(Ordering::Acquire) {
                    if cancel.load(Ordering::Acquire)
                        || self.migration_cancel.load(Ordering::Acquire)
                    {
                        cancelled_mid_run = true;
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(30));
                }
                if cancelled_mid_run {
                    break;
                }
            }

            let shard = shard_prefix_for_hash(hash);
            let dest_dir = root.join(subdir).join(&shard);
            if !created_shard_dirs.contains(&(*subdir, shard.clone())) {
                if let Err(e) = fs::create_dir_all(&dest_dir) {
                    status.failed_files += 1;
                    status.last_error = Some(format!(
                        "Could not create shard directory {}: {}",
                        dest_dir.display(),
                        e
                    ));
                    continue;
                }
                created_shard_dirs.insert((*subdir, shard.clone()));
            }
            let dest_path = dest_dir.join(format!("{}.jpg", hash));
            let new_rel = sharded_rel_path(subdir, hash);

            if !src_path.is_file() {
                // Already moved or removed concurrently.
                status.remaining_files = status.remaining_files.saturating_sub(1);
                continue;
            }

            let src_len = fs::metadata(src_path).map(|m| m.len()).unwrap_or(0);
            let src_valid = is_valid_jpeg_cache_file(src_path);

            if dest_path.is_file() {
                let dest_valid = is_valid_jpeg_cache_file(&dest_path);
                if dest_valid {
                    // Deterministic rule: never overwrite a valid sharded destination file;
                    // safely remove the redundant legacy flat duplicate.
                    if fs::remove_file(src_path).is_ok() {
                        self.apply_disk_byte_delta(src_len, 0);
                        status.duplicates_resolved += 1;
                        status.processed_files += 1;
                        status.remaining_files = status.remaining_files.saturating_sub(1);
                        pending_index_updates.push((hash.clone(), new_rel));
                    } else {
                        status.failed_files += 1;
                    }
                } else if src_valid {
                    // Destination is corrupt/0-byte while source is valid: safely swap without
                    // risking loss of source if rename fails.
                    let dest_len = fs::metadata(&dest_path).map(|m| m.len()).unwrap_or(0);
                    let corrupt_bak = dest_path.with_extension("jpg.corrupt.tmp");
                    let _ = fs::remove_file(&corrupt_bak);
                    if fs::rename(&dest_path, &corrupt_bak).is_ok() {
                        match fs::rename(src_path, &dest_path) {
                            Ok(()) => {
                                let _ = fs::remove_file(&corrupt_bak);
                                self.apply_disk_byte_delta(dest_len, 0);
                                status.moved_files += 1;
                                status.processed_files += 1;
                                status.remaining_files = status.remaining_files.saturating_sub(1);
                                pending_index_updates.push((hash.clone(), new_rel));
                            }
                            Err(e) => {
                                // Restore backup and leave source intact.
                                let _ = fs::rename(&corrupt_bak, &dest_path);
                                status.failed_files += 1;
                                status.last_error = Some(format!(
                                    "Could not replace corrupt cache file {}: {}",
                                    dest_path.display(),
                                    e
                                ));
                            }
                        }
                    } else {
                        status.failed_files += 1;
                    }
                } else {
                    // Both source and destination are corrupt/0-byte: remove both so PicCraft
                    // regenerates a clean sharded artifact on demand.
                    let dest_len = fs::metadata(&dest_path).map(|m| m.len()).unwrap_or(0);
                    let mut removed_any = false;
                    if fs::remove_file(src_path).is_ok() {
                        self.apply_disk_byte_delta(src_len, 0);
                        removed_any = true;
                    }
                    if fs::remove_file(&dest_path).is_ok() {
                        self.apply_disk_byte_delta(dest_len, 0);
                    }
                    if removed_any {
                        self.remove_hash_from_memory(subdir, hash);
                        status.corrupt_removed += 1;
                        status.processed_files += 1;
                        status.remaining_files = status.remaining_files.saturating_sub(1);
                    } else {
                        status.failed_files += 1;
                    }
                }
            } else if !src_valid {
                // Corrupt or 0-byte legacy flat file: remove safely rather than migrating garbage.
                if fs::remove_file(src_path).is_ok() {
                    self.apply_disk_byte_delta(src_len, 0);
                    self.remove_hash_from_memory(subdir, hash);
                    status.corrupt_removed += 1;
                    status.processed_files += 1;
                    status.remaining_files = status.remaining_files.saturating_sub(1);
                } else {
                    status.failed_files += 1;
                }
            } else {
                // Fast, same-volume atomic rename; leaves source completely intact on error.
                match fs::rename(src_path, &dest_path) {
                    Ok(()) => {
                        status.moved_files += 1;
                        status.processed_files += 1;
                        status.remaining_files = status.remaining_files.saturating_sub(1);
                        pending_index_updates.push((hash.clone(), new_rel));
                    }
                    Err(e) => {
                        status.failed_files += 1;
                        status.last_error = Some(format!(
                            "Could not move {}: {}",
                            src_path.display(),
                            e
                        ));
                    }
                }
            }

            if pending_index_updates.len() >= 128 {
                self.apply_index_rel_path_updates(&mut pending_index_updates);
            }
            if (i + 1) % 64 == 0 {
                if let Ok(mut ms) = self.migration_status.lock() {
                    *ms = status.clone();
                }
                if let Some(cb) = on_progress {
                    cb(&status);
                }
                if throttle_between_batches {
                    std::thread::sleep(Duration::from_millis(1));
                } else {
                    std::thread::yield_now();
                }
            }
            if (i + 1) % 500 == 0 {
                let _ = write_layout_state_file_atomic(&root, &status.to_state_file());
            }
        }

        let mut index_dirty = !pending_index_updates.is_empty();
        self.apply_index_rel_path_updates(&mut pending_index_updates);

        if cancelled_mid_run || status.remaining_files > 0 || status.failed_files > 0 {
            status.state = CacheLayoutMigrationState::Interrupted;
            status.layout_version = CACHE_LAYOUT_VERSION_FLAT;
            if let Ok(mut idx) = self.index.write() {
                idx.layout_version = CACHE_LAYOUT_VERSION_FLAT;
                idx.layout_migration_state = CacheLayoutMigrationState::Interrupted;
            }
        } else {
            status.state = CacheLayoutMigrationState::Complete;
            status.layout_version = CACHE_LAYOUT_VERSION_SHARDED;
            status.remaining_files = 0;
            if self.normalize_index_paths_to_sharded(&root) {
                index_dirty = true;
            }
        }

        let _ = write_layout_state_file_atomic(&root, &status.to_state_file());
        if let Ok(mut ms) = self.migration_status.lock() {
            let deferred = ms.deferred_by_user;
            *ms = status.clone();
            ms.deferred_by_user = deferred;
        }
        if index_dirty && self.is_initialized() {
            self.flush_index();
        }
        if let Some(cb) = on_progress {
            cb(&status);
        }
        status
    }

    #[cfg(test)]
    fn remove_hash_from_memory(&self, subdir: &str, hash: &str) {
        if subdir == "thumbs" {
            if let Ok(mut h) = self.cached_thumb_hashes.lock() {
                h.remove(hash);
            }
        } else if subdir == "previews" {
            if let Ok(mut h) = self.cached_preview_hashes.lock() {
                h.remove(hash);
            }
        }
    }

    #[cfg(test)]
    fn apply_index_rel_path_updates(&self, updates: &mut Vec<(String, String)>) {
        if updates.is_empty() {
            return;
        }
        if let Ok(mut idx) = self.index.write() {
            for (hash, new_rel) in updates.drain(..) {
                if let Some(entry) = idx.entries.get_mut(&hash) {
                    entry.rel_path = new_rel;
                }
            }
        } else {
            updates.clear();
        }
    }

    #[cfg(test)]
    fn normalize_index_paths_to_sharded(&self, root: &Path) -> bool {
        let mut changed = false;
        if let Ok(mut idx) = self.index.write() {
            if idx.layout_version != CACHE_LAYOUT_VERSION_SHARDED
                || idx.layout_migration_state != CacheLayoutMigrationState::Complete
            {
                idx.layout_version = CACHE_LAYOUT_VERSION_SHARDED;
                idx.layout_migration_state = CacheLayoutMigrationState::Complete;
                changed = true;
            }
            for (hash, entry) in idx.entries.iter_mut() {
                let subdir = if entry.tier == "preview" {
                    "previews"
                } else {
                    "thumbs"
                };
                let expected = sharded_rel_path(subdir, hash);
                if entry.rel_path != expected
                    && sharded_artifact_path(root, subdir, hash).is_file()
                {
                    entry.rel_path = expected;
                    changed = true;
                }
            }
        }
        changed
    }

    /// Defers periodic background `library-index.json` serialization/writes during active UI interaction.
    pub fn set_index_flushes_paused(&self, paused: bool) {
        self.pause_index_flushes.store(paused, Ordering::Relaxed);
    }

    /// Loads (or returns cached) read-only `.picasa.ini` / `Picasa.ini` data for `folder`.
    fn picasa_folder_data_for(
        &self,
        folder: &Path,
    ) -> Arc<crate::embedded_keywords::PicasaIniFolderData> {
        if let Ok(guard) = self.picasa_folder_cache.lock() {
            if let Some(cached) = guard.get(folder) {
                return Arc::clone(cached);
            }
        }
        let loaded = Arc::new(crate::embedded_keywords::load_picasa_ini_folder(folder));
        if let Ok(mut guard) = self.picasa_folder_cache.lock() {
            guard.insert(folder.to_path_buf(), Arc::clone(&loaded));
        }
        loaded
    }

    /// Reads Picasa's notes again the next time they are needed.
    pub fn forget_picasa_notes(&self) {
        if let Ok(mut cache) = self.picasa_folder_cache.lock() { cache.clear(); }
    }

    /// Returns any read-only Picasa `.picasa.ini` 90° CW rotation steps (0..=3) for `source_path`.
    pub fn picasa_rotation_steps_for(&self, source_path: &Path) -> u8 {
        let Some(parent) = source_path.parent() else {
            return 0;
        };
        let Some(fname) = source_path
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
        else {
            return 0;
        };
        let folder_data = self.picasa_folder_data_for(parent);
        folder_data.rotations.get(&fname).copied().unwrap_or(0)
    }

    /// Develops a RAW from its sensor data, whatever RAW Settings says, about `edge` pixels across
    /// or at full size when `edge` is 0. The result isn't kept in the cache.
    pub fn develop_raw(&self, path: &Path, edge: u32) -> Result<DevelopedRaw, String> {
        let mut cfg = CacheConfig::default_os_cache(DEFAULT_PREVIEW_MAX_EDGE);
        cfg.preview_max_edge = edge;
        cfg.original = true;
        let camera_picture = fs::read(path)
            .is_ok_and(|bytes| nef_preview_only(path, craft_raw::probe_info(&bytes).as_ref().err()));
        let (img, dims) = decode_source_safely(path, &cfg, self.picasa_rotation_steps_for(path))
            .map_err(|e| e.message().to_owned())?;
        let img = fit_for_screen(img, MAX_TEXTURE_SIDE.load(Ordering::Relaxed));
        Ok(DevelopedRaw { image: dynamic_to_color_image(img), dims, camera_picture })
    }

    /// Size of the photo at `source_path` as it is displayed, read from the file's header without
    /// decoding any pixels. For photos whose size the cache index does not know.
    pub fn read_original_dims(
        &self,
        source_path: &Path,
        meta: &crate::embedded_keywords::EmbeddedPhotoMetadata,
    ) -> Option<(u32, u32)> {
        // Its edits can crop or frame it. Its thumbnail reports the size it then has.
        if crate::saved_edits::own_look(source_path, 0).is_some() { return None; }
        if let Some(finished) = crate::saved_edits::stand_in(source_path) {
            let (w, h) = image::image_dimensions(finished).ok()?;
            return Some(if self.picasa_rotation_steps_for(source_path) % 2 == 1 { (h, w) } else { (w, h) });
        }
        // A RAW's header gives the size of the tiny picture inside it. Its thumbnail reports the
        // real one.
        if crate::scanner::is_raw_extension(source_path) {
            return None;
        }
        let (mut decoder_size, mut turned) = if crate::snagit::is_snagx(source_path) {
            let bytes = crate::snagit::read_picture(source_path).ok()?;
            let reader = ImageReader::with_format(Cursor::new(&bytes), image::ImageFormat::Png);
            (reader.into_dimensions().ok()?, false)
        } else {
            let mut decoder = ImageReader::open(source_path)
                .ok()?
                .with_guessed_format()
                .ok()?
                .into_decoder()
                .ok()?;
            let orientation = resolve_orientation(meta, decoder.orientation().ok());
            let turned = matches!(
                orientation,
                Orientation::Rotate90
                    | Orientation::Rotate270
                    | Orientation::Rotate90FlipH
                    | Orientation::Rotate270FlipH
            );
            (decoder.dimensions(), turned)
        };
        turned ^= self.picasa_rotation_steps_for(source_path) % 2 == 1;
        if turned {
            decoder_size = (decoder_size.1, decoder_size.0);
        }
        Some(decoder_size)
    }

    /// Returns any read-only Picasa `.picasa.ini` `[Contacts2]` people names & sources for `source_path`.
    fn picasa_people_for(&self, source_path: &Path) -> (Vec<String>, Vec<String>) {
        let Some(parent) = source_path.parent() else {
            return (Vec::new(), Vec::new());
        };
        let Some(fname) = source_path
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
        else {
            return (Vec::new(), Vec::new());
        };
        let folder_data = self.picasa_folder_data_for(parent);
        let people = folder_data
            .people_by_file
            .get(&fname)
            .cloned()
            .unwrap_or_default();
        let sources = folder_data
            .sources_by_file
            .get(&fname)
            .cloned()
            .unwrap_or_default();
        (people, sources)
    }

    /// Returns already-indexed read-only imported people for `photos` from `library-index.json`
    /// in pure memory (zero file opens) so previously indexed libraries populate people tags on startup.
    pub fn indexed_imported_people(
        &self,
        photos: &[PhotoItem],
    ) -> Vec<(String, Vec<String>, Vec<String>)> {
        let thumb_edge = self
            .config
            .lock()
            .map(|c| c.thumb_max_edge)
            .unwrap_or(DEFAULT_THUMB_MAX_EDGE);
        let Ok(idx) = self.index.read() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for photo in photos {
            let desc = PhotoDescriptor::from_item(photo);
            let hash = compute_cache_key(&desc, ImageTier::Thumbnail, thumb_edge);
            if let Some(entry) = idx.entries.get(&hash) {
                if !entry.imported_people.is_empty() {
                    out.push((
                        photo.key.clone(),
                        entry.imported_people.clone(),
                        entry.people_sources.clone(),
                    ));
                }
            }
        }
        out
    }

    /// Lightweight off-UI-thread header-only + `.picasa.ini` people backfill for migrated v3 -> v4
    /// entries (`people_scanned == false`) without decoding pixels or regenerating thumbnails.
    /// Returns `Some((people, sources))` if the photo was newly scanned and had people metadata.
    pub fn backfill_people_for_photo(&self, photo: &PhotoItem) -> BackfillOutcome {
        let PhotoSource::Disk(source_path) = &photo.source;
        let thumb_edge = self
            .config
            .lock()
            .map(|c| c.thumb_max_edge)
            .unwrap_or(DEFAULT_THUMB_MAX_EDGE);
        let desc = PhotoDescriptor::from_item(photo);
        let hash = compute_cache_key(&desc, ImageTier::Thumbnail, thumb_edge);

        let (needs_scan, needs_date, needs_details) = self
            .index
            .read()
            .ok()
            .and_then(|idx| {
                idx.entries.get(&hash).map(|e| {
                    (!e.people_scanned || !e.taken_scanned, !e.taken_scanned, !e.details_scanned)
                })
            })
            .unwrap_or((true, false, false));
        if !needs_scan && !needs_details {
            count_details_result("nothing needed");
            return BackfillOutcome::default();
        }
        if needs_date || needs_details {
            let _ = self.date_scan_left.try_update(Ordering::Relaxed, Ordering::Relaxed, |v| {
                Some(v.saturating_sub(1))
            });
        }
        if !source_path.is_file() {
            count_details_result("not a file");
            return BackfillOutcome::default();
        }
        let file_caption = if needs_details { self.read_details_for_photo(photo) } else { None };
        if !needs_scan {
            return BackfillOutcome { file_caption, ..Default::default() };
        }
        let meta = crate::embedded_keywords::extract_embedded_metadata(source_path);
        let (ini_people, ini_sources) = self.picasa_people_for(source_path);
        let (merged_people, merged_sources) = merge_people_and_sources(
            meta.people,
            meta.people_sources,
            ini_people,
            ini_sources,
        );

        let mut updated_entry = false;
        if let Ok(mut idx) = self.index.write() {
            if let Some(entry) = idx.entries.get_mut(&hash) {
                entry.imported_people = merged_people.clone();
                entry.people_sources = merged_sources.clone();
                entry.people_scanned = true;
                entry.taken = meta.date_taken.clone();
                entry.taken_scanned = true;
                if !entry.embedded_scanned && !meta.keywords.is_empty() {
                    entry.embedded_keywords = meta.keywords;
                    entry.embedded_scanned = true;
                }
                updated_entry = true;
            }
        }
        if updated_entry {
            let writes = self.dirty_writes.fetch_add(1, Ordering::Relaxed) + 1;
            let should_flush = !self.pause_index_flushes.load(Ordering::Relaxed)
                && writes % 250 == 0
                && self
                    .last_index_flush
                    .lock()
                    .map(|last| last.elapsed() >= Duration::from_secs(20))
                    .unwrap_or(false);
            if should_flush {
                self.flush_index();
            }
        }
        BackfillOutcome {
            people: (!merged_people.is_empty()).then_some((merged_people, merged_sources)),
            file_caption,
            keywords: None,
        }
    }

    /// The photos an earlier version read incompletely, which `reread_photo` puts right. Pure
    /// memory, no file access.
    pub fn photos_to_reread(&self, photos: &[PhotoItem]) -> Vec<PhotoItem> {
        // Only DNGs are ever marked, so nothing is worked out for the rest of a large library.
        let hashes: Vec<(&PhotoItem, String)> = photos
            .iter()
            .filter(|p| is_dng(&p.key))
            .map(|p| (p, self.thumbnail_hash(p)))
            .collect();
        let Ok(idx) = self.index.read() else {
            return Vec::new();
        };
        hashes
            .into_iter()
            .filter(|(_, hash)| idx.entries.get(hash).is_some_and(|e| e.reread))
            .map(|(photo, _)| photo.clone())
            .collect()
    }

    /// Reads a photo's keywords, people, date and camera details again. A photo that can't be
    /// opened, such as one on a drive that isn't connected, stays marked for the next start.
    pub fn reread_photo(&self, photo: &PhotoItem) -> BackfillOutcome {
        let PhotoSource::Disk(path) = &photo.source;
        if fs::File::open(path).is_err() {
            return BackfillOutcome::default();
        }
        let file_caption = self.read_details_for_photo(photo);
        let meta = crate::embedded_keywords::extract_embedded_metadata(path);
        let (ini_people, ini_sources) = self.picasa_people_for(path);
        let (people, sources) =
            merge_people_and_sources(meta.people, meta.people_sources, ini_people, ini_sources);
        let hash = self.thumbnail_hash(photo);
        let mut keywords = None;
        if let Ok(mut idx) = self.index.write() {
            if let Some(entry) = idx.entries.get_mut(&hash) {
                if entry.embedded_keywords != meta.keywords {
                    entry.embedded_keywords = meta.keywords.clone();
                    keywords = Some(meta.keywords);
                }
                entry.embedded_scanned = true;
                entry.imported_people = people.clone();
                entry.people_sources = sources.clone();
                entry.people_scanned = true;
                entry.taken = meta.date_taken;
                entry.taken_scanned = true;
                entry.reread = false;
            }
        }
        self.note_index_write();
        BackfillOutcome {
            people: (!people.is_empty()).then_some((people, sources)),
            file_caption,
            keywords,
        }
    }

    /// Reads `photo`'s camera details, position, title and caption into its index entry, and
    /// returns the caption PicCraft should take from the file: when the photo is read for the
    /// first time, or when the file's caption differs from the one read last time (another
    /// program changed it). A caption edited in PicCraft is kept until the file's caption changes.
    /// Returns `None` for a photo with no cache entry yet; its thumbnail's entry is read later.
    pub fn read_details_for_photo(&self, photo: &PhotoItem) -> Option<String> {
        let PhotoSource::Disk(source_path) = &photo.source;
        let hash = self.thumbnail_hash(photo);
        let (was_scanned, before) = {
            let Ok(idx) = self.index.read() else {
                count_details_result("index locked");
                return None;
            };
            let Some(e) = idx.entries.get(&hash) else {
                count_details_result("no index entry");
                return None;
            };
            (e.details_scanned, e.details.as_ref().and_then(|d| d.file_caption().map(str::to_string)))
        };
        let Some(details) = crate::photo_details::read_stored(source_path) else {
            count_details_result("could not read");
            return None;
        };
        let now = details.file_caption().map(str::to_string);
        let mut stored = false;
        if let Ok(mut idx) = self.index.write() {
            if let Some(entry) = idx.entries.get_mut(&hash) {
                let details = (!details.is_empty()).then_some(details);
                if !entry.details_scanned || entry.details != details {
                    entry.details = details;
                    entry.details_scanned = true;
                    stored = true;
                }
                count_details_result(if stored { "stored" } else { "already stored" });
            } else {
                count_details_result("entry gone before saving");
            }
        }
        if stored {
            self.note_index_write();
        }
        now.filter(|caption| !was_scanned || before.as_deref() != Some(caption.as_str()))
    }

    /// The thumbnail-tier cache key, which every per-photo index record lives under.
    fn thumbnail_hash(&self, photo: &PhotoItem) -> String {
        let thumb_edge = self
            .config
            .lock()
            .map(|c| c.thumb_max_edge)
            .unwrap_or(DEFAULT_THUMB_MAX_EDGE);
        compute_cache_key(&PhotoDescriptor::from_item(photo), ImageTier::Thumbnail, thumb_edge)
    }

    /// Counts a change to the index and saves it now and then (every 250 changes, at most every
    /// 20 seconds), so a long pass doesn't lose much if PicCraft is closed.
    fn note_index_write(&self) {
        let writes = self.dirty_writes.fetch_add(1, Ordering::Relaxed) + 1;
        let should_flush = !self.pause_index_flushes.load(Ordering::Relaxed)
            && writes % 250 == 0
            && self
                .last_index_flush
                .lock()
                .map(|last| last.elapsed() >= Duration::from_secs(20))
                .unwrap_or(false);
        if should_flush {
            self.flush_index();
        }
    }

    /// Returns the subset of disk `photos` that already have a cached thumbnail entry in
    /// `library-index.json` whose `people_scanned` flag is still `false` (e.g., migrated v3 -> v4
    /// entries). Runs in pure memory with zero filesystem I/O.
    pub fn photos_needing_people_backfill(&self, photos: &[PhotoItem]) -> Vec<PhotoItem> {
        let thumb_edge = self
            .config
            .lock()
            .map(|c| c.thumb_max_edge)
            .unwrap_or(DEFAULT_THUMB_MAX_EDGE);
        let Ok(idx) = self.index.read() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for photo in photos {
            let desc = PhotoDescriptor::from_item(photo);
            let hash = compute_cache_key(&desc, ImageTier::Thumbnail, thumb_edge);
            if let Some(entry) = idx.entries.get(&hash) {
                if !entry.people_scanned || !entry.taken_scanned || !entry.details_scanned {
                    out.push(photo.clone());
                }
            }
        }
        out
    }

    /// How many cached photos still have to be read for their date (the one-time date scan).
    /// Pure memory, no file access.
    pub fn count_taken_unscanned(&self, photos: &[PhotoItem]) -> usize {
        let thumb_edge = self
            .config
            .lock()
            .map(|c| c.thumb_max_edge)
            .unwrap_or(DEFAULT_THUMB_MAX_EDGE);
        let Ok(idx) = self.index.read() else {
            return 0;
        };
        photos
            .iter()
            .filter(|photo| {
                let desc = PhotoDescriptor::from_item(photo);
                let hash = compute_cache_key(&desc, ImageTier::Thumbnail, thumb_edge);
                idx.entries.get(&hash).is_some_and(|e| !e.taken_scanned || !e.details_scanned)
            })
            .count()
    }

    /// Starts counting the one-time date scan: `photos` still have to be read.
    pub fn begin_date_scan(&self, photos: usize) {
        self.date_scan_total.store(photos, Ordering::Relaxed);
        self.date_scan_left.store(photos, Ordering::Relaxed);
    }

    /// `(left, total)` while the one-time date scan has photos to read, else `None`.
    pub fn date_scan(&self) -> Option<(usize, usize)> {
        let left = self.date_scan_left.load(Ordering::Relaxed);
        let total = self.date_scan_total.load(Ordering::Relaxed);
        (left > 0).then_some((left, total))
    }

    /// Stops the date scan's count (the scan was cancelled or finished early).
    pub fn end_date_scan(&self) {
        self.date_scan_left.store(0, Ordering::Relaxed);
    }

    /// The date read from inside each photo, indexed like `photos`; `None` where the photo has
    /// none or has not been read yet. Pure memory, no file access.
    pub fn taken_dates(&self, photos: &[PhotoItem]) -> Vec<Option<String>> {
        let thumb_edge = self
            .config
            .lock()
            .map(|c| c.thumb_max_edge)
            .unwrap_or(DEFAULT_THUMB_MAX_EDGE);
        let Ok(idx) = self.index.read() else {
            return vec![None; photos.len()];
        };
        photos
            .iter()
            .map(|photo| {
                let desc = PhotoDescriptor::from_item(photo);
                let hash = compute_cache_key(&desc, ImageTier::Thumbnail, thumb_edge);
                idx.entries.get(&hash).and_then(|e| e.taken.clone())
            })
            .collect()
    }

    /// Flushes `library-index.json` if there are dirty writes and index flushes are not paused.
    pub fn flush_index_if_dirty(&self) {
        if self.dirty_writes.load(Ordering::Relaxed) > 0
            && !self.pause_index_flushes.load(Ordering::Relaxed)
        {
            self.flush_index();
        }
    }

    /// Returns already-indexed read-only embedded keywords for `photos` from `library-index.json`
    /// in pure memory (zero file opens) so previously indexed libraries populate tags on startup.
    pub fn indexed_embedded_keywords(&self, photos: &[PhotoItem]) -> Vec<(String, Vec<String>)> {
        let thumb_edge = self
            .config
            .lock()
            .map(|c| c.thumb_max_edge)
            .unwrap_or(DEFAULT_THUMB_MAX_EDGE);
        let Ok(idx) = self.index.read() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for photo in photos {
            let desc = PhotoDescriptor::from_item(photo);
            let hash = compute_cache_key(&desc, ImageTier::Thumbnail, thumb_edge);
            if let Some(entry) = idx.entries.get(&hash) {
                if !entry.embedded_keywords.is_empty() {
                    out.push((photo.key.clone(), entry.embedded_keywords.clone()));
                }
            }
        }
        out
    }

    /// Precomputes canonical folder keys and thumbnail cache hashes once per library scan
    /// so subsequent folder clicks compute exact counts across 50,000+ photos in <1 ms.
    pub fn build_fast_photo_index(&self, photos: &[PhotoItem]) -> Vec<IndexedPhotoFast> {
        let thumb_edge = self
            .config
            .lock()
            .map(|c| c.thumb_max_edge)
            .unwrap_or(DEFAULT_THUMB_MAX_EDGE);
        let mut out = Vec::with_capacity(photos.len());
        for photo in photos {
            let desc = PhotoDescriptor::from_item(photo);
            out.push(IndexedPhotoFast {
                photo_key: photo.key.clone(),
                canon_folder_key: canonical_folder_key(&photo.folder_key),
                thumb_hash: compute_cache_key(&desc, ImageTier::Thumbnail, thumb_edge),
            });
        }
        out
    }

    /// Zero-allocation remaining/ready count over a precomputed `IndexedPhotoFast` slice.
    pub fn count_thumb_cache_totals_fast(
        &self,
        indexed: &[IndexedPhotoFast],
        selected_folder: Option<&str>,
        failed_photo_keys: &HashSet<String>,
    ) -> (usize, usize, usize) {
        if self.cache_dir().is_none() {
            return (0, 0, 0);
        }
        let hashes = match self.cached_thumb_hashes.lock() {
            Ok(g) => g,
            Err(_) => return (0, 0, 0),
        };
        let sel_canon = selected_folder.map(canonical_folder_key);

        let mut ready_total = 0usize;
        let mut rem_selected = 0usize;
        let mut rem_total = 0usize;
        for entry in indexed {
            if failed_photo_keys.contains(&entry.photo_key) {
                continue;
            }
            if hashes.contains(&entry.thumb_hash) {
                ready_total += 1;
            } else {
                rem_total += 1;
                if let Some(sel) = sel_canon.as_deref() {
                    if canonical_key_is_within(&entry.canon_folder_key, sel) {
                        rem_selected += 1;
                    }
                }
            }
        }
        (ready_total, rem_selected, rem_total)
    }

    /// Counts unique library thumbnail readiness across `photos` (excluding built-in samples)
    /// against `cached_thumb_hashes`, returning `(ready_total, remaining_in_selected, remaining_total)`.
    /// Pure in-memory lookup — zero filesystem syscalls.
    /// Invariant: `ready_total + remaining_total + failed_in_library == total_disk_photos`.
    #[allow(dead_code)]
    pub fn count_thumb_cache_totals(
        &self,
        photos: &[PhotoItem],
        selected_folder: Option<&str>,
        failed_photo_keys: &HashSet<String>,
    ) -> (usize, usize, usize) {
        if self.cache_dir().is_none() {
            return (0, 0, 0);
        }
        let thumb_edge = self
            .config
            .lock()
            .map(|c| c.thumb_max_edge)
            .unwrap_or(DEFAULT_THUMB_MAX_EDGE);
        let hashes = match self.cached_thumb_hashes.lock() {
            Ok(g) => g,
            Err(_) => return (0, 0, 0),
        };

        let mut ready_total = 0usize;
        let mut rem_selected = 0usize;
        let mut rem_total = 0usize;
        for photo in photos {
            if failed_photo_keys.contains(&photo.key) {
                continue;
            }
            let desc = PhotoDescriptor::from_item(photo);
            let hash = compute_cache_key(&desc, ImageTier::Thumbnail, thumb_edge);
            if hashes.contains(&hash) {
                ready_total += 1;
            } else {
                rem_total += 1;
                if let Some(sel) = selected_folder {
                    if crate::model::folder_key_is_within(&photo.folder_key, sel) {
                        rem_selected += 1;
                    }
                }
            }
        }
        (ready_total, rem_selected, rem_total)
    }

    /// Returns the total bytes of PicCraft-owned files in the persistent disk cache,
    /// or `None` when persistent disk caching is disabled (never returns a fabricated value).
    pub fn persistent_disk_bytes(&self) -> Option<u64> {
        self.cache_dir()?;
        Some(self.disk_bytes.load(Ordering::Relaxed))
    }

    /// Recomputes owned disk-cache size from disk (intended only for explicit/debounced
    /// reconciliation, never per UI frame).
    #[allow(dead_code)]
    pub fn refresh_disk_bytes(&self) -> Option<u64> {
        let dir = self.cache_dir()?;
        let measured = measure_owned_disk_cache_bytes(&dir);
        self.disk_bytes.store(measured, Ordering::Relaxed);
        Some(measured)
    }

    fn apply_disk_byte_delta(&self, old_bytes: u64, new_bytes: u64) {
        if new_bytes == old_bytes {
            return;
        }
        let mut cur = self.disk_bytes.load(Ordering::Relaxed);
        loop {
            let updated = if new_bytes >= old_bytes {
                cur.saturating_add(new_bytes - old_bytes)
            } else {
                cur.saturating_sub(old_bytes - new_bytes)
            };
            match self.disk_bytes.compare_exchange_weak(
                cur,
                updated,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => cur = actual,
            }
        }
    }

    pub fn set_preview_max_edge(&self, edge: u32) {
        if let Ok(mut cfg) = self.config.lock() {
            cfg.preview_max_edge = edge.clamp(640, 4096);
        }
    }

    pub fn set_camera_previews(&self, prefs: crate::raw_settings::CameraPreviews) {
        if let Ok(mut cfg) = self.config.lock() {
            cfg.camera_previews = prefs;
        }
    }

    pub fn preview_max_edge(&self) -> u32 {
        self.config
            .lock()
            .map(|c| c.preview_max_edge)
            .unwrap_or(DEFAULT_PREVIEW_MAX_EDGE)
    }

    #[cfg(test)]
    pub fn use_cache_dir_for_test(&self, dir: &Path) {
        self.config.lock().unwrap().cache_dir = Some(dir.to_path_buf());
    }

    pub fn cache_dir(&self) -> Option<PathBuf> {
        self.config.lock().ok().and_then(|c| c.cache_dir.clone())
    }

    /// Returns the canonical hash-sharded disk path for writing a thumbnail or preview artifact:
    /// `<cache_dir>/<thumbs|previews>/<xx>/<hash>.jpg`.
    #[allow(dead_code)]
    pub fn artifact_path_for(
        &self,
        photo: &PhotoDescriptor,
        tier: ImageTier,
    ) -> Option<(String, PathBuf, u32)> {
        let cfg = self.config.lock().ok()?.clone();
        let max_edge = cfg.max_edge_for_tier(tier)?;
        let root = cfg.cache_dir?;
        let subdir = tier_subdir(tier)?;
        let hash = compute_cache_key(photo, tier, max_edge);
        let path = sharded_artifact_path(&root, subdir, &hash);
        Some((hash, path, max_edge))
    }

    /// Dual-layout lookup for an already-cached artifact on disk (sharded path first,
    /// legacy flat path fallback).
    #[allow(dead_code)]
    pub fn existing_artifact_path_for(
        &self,
        photo: &PhotoDescriptor,
        tier: ImageTier,
    ) -> Option<(String, PathBuf, u32)> {
        let cfg = self.config.lock().ok()?.clone();
        let max_edge = cfg.max_edge_for_tier(tier)?;
        let root = cfg.cache_dir?;
        let subdir = tier_subdir(tier)?;
        let hash = compute_cache_key(photo, tier, max_edge);
        let path = resolve_existing_artifact_path(&root, subdir, &hash)?;
        Some((hash, path, max_edge))
    }

    /// Fast O(1) in-memory check whether a thumbnail is already known to exist in the
    /// persistent disk cache (zero filesystem syscalls). Used to route cached thumbnail
    /// loads to the dedicated fast-lane cache-hit workers so they never wait behind slow
    /// background thumbnail generation of large originals.
    pub fn is_likely_disk_hit(&self, photo: &PhotoDescriptor, tier: ImageTier) -> bool {
        if tier == ImageTier::Original {
            return false;
        }
        let Ok(cfg) = self.config.lock() else {
            return false;
        };
        if cfg.cache_dir.is_none() {
            return false;
        }
        let Some(max_edge) = cfg.max_edge_for_tier(tier) else {
            return false;
        };
        let hash = compute_cache_key(photo, tier, max_edge);
        drop(cfg);

        match tier {
            ImageTier::Thumbnail => {
                let t0 = Instant::now();
                let hit = self
                    .cached_thumb_hashes
                    .lock()
                    .map(|h| h.contains(&hash))
                    .unwrap_or(false);
                self.contention.record_hashes_lock_wait(t0.elapsed());
                hit
            }
            ImageTier::Preview => {
                let t0 = Instant::now();
                let hit = self
                    .cached_preview_hashes
                    .lock()
                    .map(|h| h.contains(&hash))
                    .unwrap_or(false);
                self.contention.record_hashes_lock_wait(t0.elapsed());
                hit
            }
            ImageTier::Original => false,
        }
    }

    /// Fast non-decoding check whether a valid cached artifact already exists on disk
    /// in either the sharded layout or the legacy flat layout.
    pub fn has_cached_artifact(&self, photo: &PhotoDescriptor, tier: ImageTier) -> bool {
        if tier == ImageTier::Original {
            return false;
        }
        if self.is_likely_disk_hit(photo, tier) {
            return true;
        }
        self.existing_artifact_path_for(photo, tier).is_some()
    }

    /// The whole original with every pixel, even past what the graphics card takes in one piece.
    /// `camera` is as in `raw_start`, or `None` for what RAW Settings says. It is in the photo's own
    /// colors, and what turns them into the screen's comes with it.
    pub fn full_picture(&self, photo: &PhotoDescriptor, rotation_steps: u8, camera: Option<bool>) -> Result<(image::RgbImage, Option<Arc<ToSrgb>>), DecodeError> {
        let mut cfg = self.config.lock().map_err(|_| DecodeError::Io("Cache lock poisoned".into()))?.clone();
        cfg.preview_max_edge = 0;
        cfg.original = true;
        cfg.own_colors = true;
        cfg.camera_previews = cfg.camera_previews.starting_from(camera);
        let PhotoSource::Disk(path) = &photo.source;
        let (img, _) = decode_source_safely(path, &cfg, self.picasa_rotation_steps_for(path))?;
        let img = apply_rotation(img, rotation_steps);
        let img = if img.color().has_alpha() {
            // As the preview shows it.
            let shown = dynamic_to_color_image(img);
            let [w, h] = shown.size.map(|v| v as u32);
            image::RgbImage::from_fn(w, h, |x, y| {
                let [r, g, b, _] = shown.pixels[y as usize * w as usize + x as usize].to_array();
                image::Rgb([r, g, b])
            })
        } else {
            img.into_rgb8()
        };
        Ok((img, own_colors(path)))
    }

    /// Whether RAW Settings shows the camera's picture for files like this one.
    pub fn shows_camera_picture(&self, path: &Path) -> bool {
        self.config.lock().is_ok_and(|cfg| cfg.camera_previews.enabled(path))
    }

    /// The original at preview size, without any edits saved for it. A RAW comes from the camera's
    /// own picture or from the sensor data, whatever RAW Settings says. Nothing is cached. Where the one asked for can't be had it is the other.
    /// Also returns the size of the whole picture, and whether it is the camera's. It is in the photo's
    /// own colors (see `own_colors`).
    pub fn raw_start(&self, photo: &PhotoDescriptor, rotation_steps: u8, camera: Option<bool>) -> Result<(ColorImage, (u32, u32), bool), DecodeError> {
        let mut cfg = self.config.lock().map_err(|_| DecodeError::Io("Cache lock poisoned".into()))?.clone();
        cfg.original = true;
        cfg.own_colors = true;
        cfg.camera_previews = cfg.camera_previews.starting_from(camera);
        // The grid's size would settle for its small picture.
        cfg.thumb_max_edge = u32::MAX;
        let PhotoSource::Disk(path) = &photo.source;
        let (mut img, dims, from_camera) = decode_source(path, &cfg, self.picasa_rotation_steps_for(path))?;
        let edge = cfg.preview_max_edge;
        if edge > 0 && img.width().max(img.height()) > edge {
            img = img.resize(edge, edge, image::imageops::FilterType::Lanczos3);
        }
        Ok((dynamic_to_color_image(apply_rotation(img, rotation_steps)), dims, from_camera))
    }

    /// A RAW cleaned by `raw_denoise`, turned as the photo is shown and made this size.
    pub fn clean_copy(&self, photo: &PhotoDescriptor, rotation_steps: u8, clean: &image::RgbImage, [w, h]: [usize; 2]) -> ColorImage {
        let steps = self.clean_turn(photo, rotation_steps);
        // Made smaller before it is turned, so the full-size copy is soon gone.
        let (across, down) = if steps % 2 == 1 { (h as u32, w as u32) } else { (w as u32, h as u32) };
        let small = DynamicImage::ImageRgb8(clean.clone()).resize_exact(across, down, image::imageops::FilterType::Lanczos3);
        dynamic_to_color_image(apply_rotation(small, steps))
    }

    /// Quarter turns from a RAW cleaned by `raw_denoise` to the way the photo is shown.
    pub fn clean_turn(&self, photo: &PhotoDescriptor, rotation_steps: u8) -> u8 {
        let PhotoSource::Disk(path) = &photo.source;
        (self.picasa_rotation_steps_for(path) + rotation_steps) % 4
    }

    /// Loads a thumbnail, medium preview, or (explicitly requested) original image.
    ///
    /// - For `Thumbnail` and `Preview`, always checks the persistent disk cache first.
    ///   On a cache hit, reads ONLY the cached artifact and never opens the original source.
    /// - When `need_pixels` is `false` (background warming), skips converting/returning a
    ///   `ColorImage` if the disk artifact already exists or once it has been written to disk.
    pub fn load_or_generate(
        &self,
        photo: &PhotoDescriptor,
        tier: ImageTier,
        rotation_steps: u8,
        need_pixels: bool,
    ) -> Result<DecodedArtifact, DecodeError> {
        let mut found = self.load_or_generate_any(photo, tier, rotation_steps, need_pixels)?;
        if photo.version().is_some() {
            // What the file says is known from the photo itself, and a version has its own caption.
            (found.embedded_keywords, found.imported_people, found.file_caption) = (None, None, None);
        }
        Ok(found)
    }

    /// Whether a cached picture was made without the photo's color profile and looks different with it.
    /// A photo that doesn't need it is checked only once. One that can't be reached is checked later.
    fn needs_its_colors(&self, hash: &str, photo: &Path) -> bool {
        // One that isn't in the index stays as it is, as there is nowhere to remember the answer.
        if !self.index.read().is_ok_and(|idx| idx.entries.get(hash).is_some_and(|e| !e.colors_checked)) { return false; }
        let shown = crate::saved_edits::stand_in(photo);
        let shown = shown.as_deref().unwrap_or(photo);
        if !shown.is_file() { return false; }
        if crate::color_profile::of_file(shown).is_some_and(|icc| ToSrgb::of(&icc).is_some()) { return true; }
        if let Ok(mut idx) = self.index.write() {
            if let Some(entry) = idx.entries.get_mut(hash) { entry.colors_checked = true; }
        }
        self.note_index_write();
        false
    }

    /// Draws a virtual version, or a photo that isn't written to, from the original and the edits in
    /// `.piccraft.json`, turned as if PicCraft had not turned it. `None` for a photo without such edits.
    fn draw_edited(&self, photo: &PhotoDescriptor, path: &Path, edge: u32, tier: ImageTier, cfg: &CacheConfig, picasa_steps: u8) -> Option<Result<(DynamicImage, (u32, u32)), DecodeError>> {
        let look = match photo.version() {
            Some(name) => crate::tags::saved_version_edits(path, name)
                .and_then(|edits| crate::saved_edits::version_look(path, edits.as_ref(), picasa_steps)),
            None => Ok(crate::saved_edits::own_look(path, picasa_steps)?),
        };
        let draw = || {
            let mut look = look?;
            // It takes long, and can't be seen at this size.
            if tier == ImageTier::Thumbnail { look.edits.raw_denoise = 0.0; }
            let draw = |edge| crate::export::version_picture(&look, edge, &cfg.camera_previews);
            // Some photos are too large to edit at full size, which this is still sharp enough for.
            if tier == ImageTier::Original { draw(edge).or_else(|_| draw(8000)) } else { draw(edge) }
        };
        Some(draw().map_err(DecodeError::UnsupportedOrCorrupt))
    }

    fn load_or_generate_any(
        &self,
        photo: &PhotoDescriptor,
        tier: ImageTier,
        rotation_steps: u8,
        need_pixels: bool,
    ) -> Result<DecodedArtifact, DecodeError> {
        let cfg = self
            .config
            .lock()
            .map_err(|_| DecodeError::Io("Cache lock poisoned".into()))?
            .clone();

        let PhotoSource::Disk(source_path) = &photo.source;

        // Avoid repeatedly decoding an unchanged source that has already failed. Explicit
        // original inspection remains an unconditional retry path.
        if tier != ImageTier::Original && photo.version().is_none() {
            if let Some(record) = self.unreadable_failure_for(photo) {
                return Err(DecodeError::PreviouslyUnreadable(format!(
                    "{PREVIOUSLY_FAILED}{}",
                    record.reason
                )));
            }
        }

        // 2. Explicit Original tier — NEVER cached in preview dirs, strictly counted separately.
        if tier == ImageTier::Original {
            self.original_tier_loads.fetch_add(1, Ordering::Relaxed);
            self.source_decodes.fetch_add(1, Ordering::Relaxed);
            let picasa_steps = self.picasa_rotation_steps_for(source_path);
            let mut raw_cfg = cfg.clone();
            raw_cfg.preview_max_edge = 0; // Original requires full resolution.
            let (mut img, orig_dims) = match self.draw_edited(photo, source_path, crate::export::FULL_SIZE, tier, &cfg, picasa_steps) {
                Some(drawn) => drawn?,
                None => decode_source_safely(source_path, &raw_cfg, picasa_steps)?,
            };
            if need_pixels {
                img = fit_for_screen(img, MAX_TEXTURE_SIDE.load(Ordering::Relaxed));
            }
            img = apply_rotation(img, rotation_steps);
            let out_dims = (img.width(), img.height());
            let color_img = if need_pixels {
                Some(dynamic_to_color_image(img))
            } else {
                None
            };
            return Ok(DecodedArtifact {
                image: color_img,
                original_dims: Some(orig_dims),
                output_dims: out_dims,
                was_disk_hit: false,
                newly_cached_thumb: false,
                embedded_keywords: None,
                imported_people: None,
                file_caption: None,
            });
        }

        // 3. Browsing tiers (Thumbnail / Preview): try persistent disk cache FIRST!
        //    Dual-layout lookup checks the hash-sharded path first, then falls back to legacy flat.
        let max_edge = cfg.max_edge_for_tier(tier).unwrap_or(DEFAULT_THUMB_MAX_EDGE);
        let cache_lookup = cfg.cache_dir.as_ref().map(|root| {
            let hash = compute_cache_key(photo, tier, max_edge);
            let subdir = if tier == ImageTier::Thumbnail {
                "thumbs"
            } else {
                "previews"
            };
            let sharded_path = sharded_artifact_path(root, subdir, &hash);
            let existing_path = resolve_existing_artifact_path(root, subdir, &hash);
            (hash, subdir, sharded_path, existing_path, max_edge)
        });

        // One made before PicCraft read color profiles is made again if its photo has one that matters.
        let outdated = need_pixels && cache_lookup.as_ref()
            .is_some_and(|(hash, _, _, existing, _)| existing.is_some() && self.needs_its_colors(hash, source_path));
        if let Some((hash, _subdir, sharded_path, existing_opt, _)) = cache_lookup.as_ref().filter(|_| !outdated) {
            if let Some(cache_path) = existing_opt.as_ref() {
                if tier == ImageTier::Preview {
                    self.touch_preview(hash);
                }
                if !need_pixels {
                    self.disk_hits.fetch_add(1, Ordering::Relaxed);
                    let (indexed_orig_dims, cached_dims, cached_kw, cached_people) = self
                        .index
                        .read()
                        .ok()
                        .and_then(|idx| {
                            idx.entries.get(hash).map(|e| {
                                (
                                    e.original_dims,
                                    e.cached_dims,
                                    if e.embedded_scanned {
                                        Some(e.embedded_keywords.clone())
                                    } else {
                                        None
                                    },
                                    if e.people_scanned {
                                        Some((e.imported_people.clone(), e.people_sources.clone()))
                                    } else {
                                        None
                                    },
                                )
                            })
                        })
                        .unwrap_or((None, (max_edge, max_edge), None, None));
                    return Ok(DecodedArtifact {
                        image: None,
                        original_dims: indexed_orig_dims,
                        output_dims: cached_dims,
                        was_disk_hit: true,
                        newly_cached_thumb: false,
                        embedded_keywords: cached_kw,
                        imported_people: cached_people,
                        file_caption: None,
                    });
                }

                // Decode the small cached JPEG directly without holding any mutex!
                // If concurrent migration moved the legacy flat file to `sharded_path` right
                // between lookup and open, transparently retry `sharded_path` once.
                let t_thumb = Instant::now();
                let decoded_cached = decode_cached_file(cache_path, &cfg).or_else(|err| {
                    if cache_path != sharded_path && sharded_path.is_file() {
                        decode_cached_file(sharded_path, &cfg)
                    } else {
                        Err(err)
                    }
                });
                if let Ok(cached_img) = decoded_cached {
                    let td = t_thumb.elapsed();
                    self.contention.record_disk_read(td);
                    self.contention.record_cached_thumb_decode(td);
                    self.disk_hits.fetch_add(1, Ordering::Relaxed);
                    let rotated = apply_rotation(cached_img, rotation_steps);
                    let out_dims = (rotated.width(), rotated.height());
                    let (indexed_orig_dims, mut cached_kw, mut cached_people) = self
                        .index
                        .try_read()
                        .ok()
                        .and_then(|idx| {
                            idx.entries.get(hash).map(|e| {
                                (
                                    e.original_dims,
                                    if e.embedded_scanned {
                                        Some(e.embedded_keywords.clone())
                                    } else {
                                        None
                                    },
                                    if e.people_scanned {
                                        Some((e.imported_people.clone(), e.people_sources.clone()))
                                    } else {
                                        None
                                    },
                                )
                            })
                        })
                        .unwrap_or((None, None, None));
                    // One-time lightweight header backfill if this cached artifact was created
                    // before embedded keyword / people extraction existed (never decodes pixels).
                    if (cached_kw.is_none() || cached_people.is_none()) && source_path.is_file() {
                        let meta = crate::embedded_keywords::extract_embedded_metadata(source_path);
                        let (ini_p, ini_s) = self.picasa_people_for(source_path);
                        let (merged_p, merged_s) =
                            merge_people_and_sources(meta.people, meta.people_sources, ini_p, ini_s);
                        if let Ok(mut idx) = self.index.try_write() {
                            if let Some(entry) = idx.entries.get_mut(hash) {
                                if !entry.embedded_scanned {
                                    entry.embedded_keywords = meta.keywords.clone();
                                    entry.embedded_scanned = true;
                                }
                                if !entry.people_scanned {
                                    entry.imported_people = merged_p.clone();
                                    entry.people_sources = merged_s.clone();
                                    entry.people_scanned = true;
                                }
                                if !entry.taken_scanned {
                                    entry.taken = meta.date_taken.clone();
                                    entry.taken_scanned = true;
                                }
                            }
                        }
                        if cached_kw.is_none() {
                            cached_kw = Some(meta.keywords);
                        }
                        if cached_people.is_none() {
                            cached_people = Some((merged_p, merged_s));
                        }
                    }
                    return Ok(DecodedArtifact {
                        image: Some(dynamic_to_color_image(rotated)),
                        original_dims: indexed_orig_dims,
                        output_dims: out_dims,
                        was_disk_hit: true,
                        newly_cached_thumb: false,
                        embedded_keywords: cached_kw,
                        imported_people: cached_people,
                        file_caption: None,
                    });
                }
                // Corrupt cached artifact: remove it, deduct its size, and regenerate safely
                // into the sharded layout.
                let removed_len = fs::metadata(cache_path).map(|m| m.len()).unwrap_or(0);
                if fs::remove_file(cache_path).is_ok() {
                    self.apply_disk_byte_delta(removed_len, 0);
                    if tier == ImageTier::Thumbnail {
                        if let Ok(mut hashes) = self.cached_thumb_hashes.lock() {
                            hashes.remove(hash);
                        }
                    } else if tier == ImageTier::Preview {
                        if let Ok(mut hashes) = self.cached_preview_hashes.lock() {
                            hashes.remove(hash);
                        }
                    }
                }
            }
        }

        // 4. Cache miss: read the source file ONCE, extract read-only embedded keywords + people
        //    + EXIF/XMP orientation (+ read-only .picasa.ini rotation & Contacts2 people), downscale, and persist.
        self.source_decodes.fetch_add(1, Ordering::Relaxed);
        let picasa_steps = self.picasa_rotation_steps_for(source_path);
        let (ini_people, ini_sources) = self.picasa_people_for(source_path);
        let t_src = Instant::now();
        let mut decode_cfg = cfg.clone();
        decode_cfg.preview_max_edge = max_edge;
        let (decoded, orig_dims, embedded_keywords, xmp_people, xmp_people_sources, taken) = match self.draw_edited(photo, source_path, max_edge, tier, &cfg, picasa_steps) {
            Some(drawn) => {
                let (image, dims) = drawn?;
                let meta = if crate::snagit::is_snagx(source_path) { Default::default() } else { crate::embedded_keywords::extract_embedded_metadata(source_path) };
                (image, dims, meta.keywords, meta.people, meta.people_sources, meta.date_taken)
            }
            None => decode_source_with_keywords(source_path, &decode_cfg, picasa_steps)?,
        };
        if photo.version().is_none() { self.clear_unreadable_failure(source_path); }
        self.contention.record_source_decode(t_src.elapsed());
        let (imported_people, people_sources) =
            merge_people_and_sources(xmp_people, xmp_people_sources, ini_people, ini_sources);
        let resized = if decoded.width() > max_edge || decoded.height() > max_edge {
            if tier == ImageTier::Thumbnail {
                // Fast, crisp area-averaging downscaler built specifically for thumbnails (~3-5x faster).
                decoded.thumbnail(max_edge, max_edge)
            } else {
                decoded.resize(max_edge, max_edge, FilterType::Triangle)
            }
        } else {
            decoded
        };
        let cached_dims = (resized.width(), resized.height());

        let mut newly_cached_thumb = false;
        // A caption in the file of a photo seen for the first time, for the app to store.
        let mut file_caption: Option<String> = None;
        if let Some((hash, subdir, sharded_path, _, _)) = cache_lookup {
            let quality = match tier {
                ImageTier::Thumbnail => 84,
                ImageTier::Preview => 90,
                ImageTier::Original => 95,
            };
            // Always write newly generated thumbnails & previews into the hash-sharded layout!
            let t_wr = Instant::now();
            if let Ok((old_len, new_len)) = save_jpeg_atomic(&resized, &sharded_path, quality) {
                self.contention.record_disk_write(t_wr.elapsed());
                self.apply_disk_byte_delta(old_len, new_len);
                if tier == ImageTier::Thumbnail {
                    if let Ok(mut hashes) = self.cached_thumb_hashes.lock() {
                        newly_cached_thumb = hashes.insert(hash.clone());
                    }
                } else if tier == ImageTier::Preview {
                    if let Ok(mut hashes) = self.cached_preview_hashes.lock() {
                        hashes.insert(hash.clone());
                    }
                }
                if let Some(root) = &cfg.cache_dir {
                    let rel_path = sharded_rel_path(subdir, &hash);
                    // Camera details, position and caption, read for the thumbnail's entry from
                    // the start of the file (just read, so the system has it in memory). A photo
                    // already read keeps what was read, so a rebuilt thumbnail doesn't bring its
                    // file's caption back over one edited in PicCraft.
                    let (details, details_scanned) = if tier == ImageTier::Thumbnail {
                        let known = self.index.read().ok().and_then(|idx| {
                            idx.entries
                                .get(&hash)
                                .filter(|e| e.details_scanned && !e.reread)
                                .map(|e| e.details.clone())
                        });
                        match known {
                            Some(details) => (details, true),
                            None => match crate::photo_details::read_stored(source_path) {
                                Some(read) => {
                                    file_caption = read.file_caption().map(str::to_string);
                                    ((!read.is_empty()).then_some(read), true)
                                }
                                None => (None, false),
                            },
                        }
                    } else {
                        (None, false)
                    };
                    let entry = DiskCacheEntry {
                        source_id: canonical_folder_key(&source_path.to_string_lossy()),
                        file_size: photo.file_size,
                        modified_secs: photo.modified_secs,
                        tier: tier.as_tag().to_string(),
                        max_edge,
                        rel_path,
                        original_dims: Some(orig_dims),
                        cached_dims,
                        embedded_keywords: embedded_keywords.clone(),
                        embedded_scanned: true,
                        imported_people: imported_people.clone(),
                        people_sources: people_sources.clone(),
                        people_scanned: true,
                        taken: taken.clone(),
                        taken_scanned: true,
                        details,
                        details_scanned,
                        reread: false,
                        colors_checked: true,
                    };
                    // Time-debounced compact JSON flush (at most once every 15s during bulk caching,
                    // plus first 2 writes and always on Drop) so 30,000+ photos never rewrite megabytes
                    // of pretty JSON every few thumbnails.
                    let writes = self.dirty_writes.fetch_add(1, Ordering::Relaxed) + 1;
                    let should_flush = if self.pause_index_flushes.load(Ordering::Relaxed) {
                        false
                    } else if writes <= 2 {
                        true
                    } else if let Ok(mut last) = self.last_index_flush.try_lock() {
                        if last.elapsed() >= Duration::from_secs(15) {
                            *last = Instant::now();
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    };
                    // Hold the exclusive write lock ONLY for the single O(1) HashMap insert (~microseconds).
                    let t_wlock = Instant::now();
                    if let Ok(mut idx) = self.index.write() {
                        self.contention.record_index_lock_wait(t_wlock.elapsed());
                        let t_hold = Instant::now();
                        if tier == ImageTier::Preview {
                            idx.preview_last_used.insert(hash.clone(), unix_now_secs());
                        }
                        idx.entries.insert(hash, entry);
                        self.contention.record_index_lock_hold(t_hold.elapsed());
                    }
                    // Serialize under a shared READ lock so concurrent fast-lane readers are never blocked!
                    let (snapshot_to_flush, ser_dur) = if should_flush {
                        let t_rlock = Instant::now();
                        if let Ok(idx) = self.index.read() {
                            self.contention.record_index_lock_wait(t_rlock.elapsed());
                            let t_ser = Instant::now();
                            let res = serde_json::to_string(&*idx).ok();
                            (res, t_ser.elapsed())
                        } else {
                            (None, Duration::ZERO)
                        }
                    } else {
                        (None, Duration::ZERO)
                    };
                    if let Some(json) = snapshot_to_flush {
                        let t_iw = Instant::now();
                        if let Ok((old_idx_len, new_idx_len)) = write_index_json_atomic(root, &json)
                        {
                            self.apply_disk_byte_delta(old_idx_len, new_idx_len);
                        }
                        self.contention.record_index_flush(ser_dur, t_iw.elapsed());
                    }
                }
            }
        }

        if !need_pixels {
            return Ok(DecodedArtifact {
                image: None,
                original_dims: Some(orig_dims),
                output_dims: cached_dims,
                was_disk_hit: false,
                newly_cached_thumb,
                embedded_keywords: Some(embedded_keywords),
                imported_people: Some((imported_people, people_sources)),
                file_caption: file_caption.clone(),
            });
        }

        let rotated = apply_rotation(resized, rotation_steps);
        let out_dims = (rotated.width(), rotated.height());
        Ok(DecodedArtifact {
            image: Some(dynamic_to_color_image(rotated)),
            original_dims: Some(orig_dims),
            output_dims: out_dims,
            was_disk_hit: false,
            newly_cached_thumb,
            embedded_keywords: Some(embedded_keywords),
            imported_people: Some((imported_people, people_sources)),
            file_caption: file_caption.clone(),
        })
    }

    pub fn flush_index(&self) {
        let _step = crate::freeze_log::step("saving the thumbnail index");
        if !self.is_initialized() {
            // Never overwrite on-disk `library-index.json` if startup cache init has not completed.
            return;
        }
        // One save at a time, so that an older copy never replaces a newer one.
        let _turn = self.index_save.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(root) = self.cache_dir() {
            let t_lock = Instant::now();
            let (json, ser_dur) = match self.index.read() {
                Ok(idx) => {
                    self.contention.record_index_lock_wait(t_lock.elapsed());
                    let t_hold = Instant::now();
                    let j = serde_json::to_string(&*idx).ok();
                    let d = t_hold.elapsed();
                    self.contention.record_index_lock_hold(d);
                    (j, d)
                }
                Err(_) => (None, Duration::ZERO),
            };
            if let Some(json) = json {
                let t_wr = Instant::now();
                if let Ok((old_len, new_len)) = write_index_json_atomic(&root, &json) {
                    self.apply_disk_byte_delta(old_len, new_len);
                }
                self.contention.record_index_flush(ser_dur, t_wr.elapsed());
            }
        }
    }

    /// Returns a cloned snapshot of the current `DiskCacheIndex` under a shared read lock
    /// so Cache Maintenance statistics and verification can inspect it off the UI thread.
    pub fn index_snapshot(&self) -> DiskCacheIndex {
        self.index
            .read()
            .map(|g| (*g).clone())
            .unwrap_or_default()
    }

    /// Adjusts the tracked persistent on-disk byte counter after safe orphan cleanup removes
    /// unreferenced files from `thumbs/` or `previews/`.
    pub fn subtract_disk_bytes(&self, removed_bytes: u64) {
        if removed_bytes > 0 {
            self.apply_disk_byte_delta(removed_bytes, 0);
        }
    }

    /// Removes persisted thumbnail and preview files ONLY for `photos`, updating owned disk
    /// byte totals, the in-memory thumbnail hash set, and `library-index.json` cleanly without
    /// touching unrelated cached folders. Returns the number of cached files removed.
    pub fn invalidate_photos(&self, photos: &[&PhotoItem]) -> usize {
        let (removed, index_changed) = self.drop_photos(photos);
        if index_changed {
            self.flush_index();
        }
        removed
    }

    /// `invalidate_photos` without saving the index, which takes half a second in a large library.
    /// Also says whether the index needs saving.
    pub fn drop_photos(&self, photos: &[&PhotoItem]) -> (usize, bool) {
        if photos.is_empty() {
            return (0, false);
        }
        let cfg = match self.config.lock() {
            Ok(g) => g.clone(),
            Err(_) => return (0, false),
        };
        let Some(root) = cfg.cache_dir.as_ref() else {
            return (0, false);
        };

        let mut removed_files = 0usize;
        let mut removed_thumb_hashes: Vec<String> = Vec::new();
        let mut removed_index_keys: Vec<String> = Vec::new();

        for photo in photos {
            let desc = PhotoDescriptor::from_item(photo);
            // Asking for a new thumbnail also tries a file that failed before.
            if let Some(path) = Self::source_path_for(&desc) {
                self.clear_unreadable_failure(path);
            }
            for (tier, subdir, edge) in [
                (ImageTier::Thumbnail, "thumbs", cfg.thumb_max_edge),
                (ImageTier::Preview, "previews", cfg.preview_max_edge),
            ] {
                let hash = compute_cache_key(&desc, tier, edge);
                // Remove from BOTH sharded and legacy flat locations so targeted refresh never
                // leaves a stale artifact behind during or after migration.
                for path in [
                    sharded_artifact_path(root, subdir, &hash),
                    legacy_flat_artifact_path(root, subdir, &hash),
                ] {
                    if path.is_file() {
                        let old_len = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                        if fs::remove_file(&path).is_ok() {
                            self.apply_disk_byte_delta(old_len, 0);
                            removed_files += 1;
                        }
                    }
                }
                if tier == ImageTier::Thumbnail {
                    removed_thumb_hashes.push(hash.clone());
                }
                removed_index_keys.push(hash);
            }
        }

        if let Ok(mut hashes) = self.cached_thumb_hashes.lock() {
            for h in &removed_thumb_hashes {
                hashes.remove(h);
            }
        }
        if let Ok(mut hashes) = self.cached_preview_hashes.lock() {
            for h in &removed_index_keys {
                hashes.remove(h);
            }
        }
        if let Ok(mut rots) = self.picasa_folder_cache.lock() {
            rots.clear();
        }
        let mut index_changed = false;
        if let Ok(mut idx) = self.index.write() {
            for k in &removed_index_keys {
                if idx.entries.remove(k).is_some() {
                    index_changed = true;
                }
            }
        }
        (removed_files, index_changed)
    }

    /// Carries the cached pictures and index entries of moved or renamed photos, given as
    /// `(before, after)`, to their new paths, so nothing has to be made or read again. The index
    /// is changed in memory only; the caller saves it.
    pub fn retarget_photos(&self, moves: &[(PhotoItem, PhotoItem)]) {
        let Some(cfg) = self.config.lock().ok().map(|g| g.clone()) else {
            return;
        };
        let Some(root) = cfg.cache_dir.as_ref() else {
            return;
        };
        if let Ok(mut cache) = self.picasa_folder_cache.lock() {
            cache.clear();
        }
        // Picasa's own rotation is drawn into the thumbnail and does not follow the file, so a
        // photo that gains or loses it needs a new one.
        let turns = |photo: &PhotoItem| {
            let PhotoSource::Disk(path) = &photo.source;
            self.picasa_rotation_steps_for(path)
        };
        let (keep, redo): (Vec<_>, Vec<_>) =
            moves.iter().partition(|(before, after)| turns(before) == turns(after));
        if !redo.is_empty() {
            self.invalidate_photos(&redo.iter().map(|(before, _)| before).collect::<Vec<_>>());
        }

        for (tier, subdir, edge, known) in [
            (ImageTier::Thumbnail, "thumbs", cfg.thumb_max_edge, &self.cached_thumb_hashes),
            (ImageTier::Preview, "previews", cfg.preview_max_edge, &self.cached_preview_hashes),
        ] {
            let mut renamed: Vec<(String, String, &PhotoItem)> = Vec::new();
            for (before, after) in &keep {
                let old = compute_cache_key(&PhotoDescriptor::from_item(before), tier, edge);
                let new = compute_cache_key(&PhotoDescriptor::from_item(after), tier, edge);
                if old == new {
                    continue;
                }
                let Some(from) = resolve_existing_artifact_path(root, subdir, &old) else {
                    continue;
                };
                let to = sharded_artifact_path(root, subdir, &new);
                let moved = to.parent().is_some_and(|dir| fs::create_dir_all(dir).is_ok())
                    && fs::rename(&from, &to).is_ok();
                if moved {
                    renamed.push((old, new, after));
                }
            }
            if let Ok(mut hashes) = known.lock() {
                for (old, new, _) in &renamed {
                    hashes.remove(old);
                    hashes.insert(new.clone());
                }
            }
            if let Ok(mut idx) = self.index.write() {
                for (old, new, after) in &renamed {
                    if let Some(used) = idx.preview_last_used.remove(old) {
                        idx.preview_last_used.insert(new.clone(), used);
                    }
                    if let Some(mut entry) = idx.entries.remove(old) {
                        let PhotoSource::Disk(path) = &after.source;
                        entry.source_id = canonical_folder_key(&path.to_string_lossy());
                        entry.rel_path = sharded_rel_path(subdir, new);
                        idx.entries.insert(new.clone(), entry);
                    }
                }
            }
            self.dirty_writes.fetch_add(renamed.len(), Ordering::Relaxed);
        }
    }

    /// Remembers that a preview was just opened. Memory only (one small map insert), so it is safe
    /// on any thread; the index is updated later by `commit_preview_touches`.
    pub fn touch_preview(&self, key: &str) {
        if let Ok(mut map) = self.preview_touched.lock() {
            map.insert(key.to_string(), unix_now_secs());
        }
    }

    /// Number of previews opened since the last commit (decides whether an idle write is needed).
    pub fn pending_preview_touches(&self) -> usize {
        self.preview_touched.lock().map(|m| m.len()).unwrap_or(0)
    }

    /// Index key of `photo`'s viewer preview at the current preview size.
    pub fn preview_key_for(&self, photo: &PhotoDescriptor) -> Option<String> {
        let edge = self.config.lock().ok()?.max_edge_for_tier(ImageTier::Preview)?;
        Some(compute_cache_key(photo, ImageTier::Preview, edge))
    }

    /// Moves the in-memory "last opened" times into the index and saves it. Called when the app is
    /// idle and on exit, never per photo.
    pub fn commit_preview_touches(&self) {
        if self.record_preview_touches() {
            self.flush_index();
        }
    }

    /// Moves pending "last opened" preview times into the in-memory index without writing it.
    /// Returns `true` if anything changed (the caller is then responsible for flushing).
    pub fn record_preview_touches(&self) -> bool {
        let drained: HashMap<String, i64> = match self.preview_touched.lock() {
            Ok(mut m) => std::mem::take(&mut *m),
            Err(_) => return false,
        };
        if drained.is_empty() {
            return false;
        }
        let mut changed = false;
        if let Ok(mut idx) = self.index.write() {
            for (k, t) in drained {
                if idx.entries.contains_key(&k) {
                    idx.preview_last_used.insert(k, t);
                    changed = true;
                }
            }
        }
        changed
    }

    /// Keeps the viewer previews under `limit_bytes` by removing the least recently opened ones
    /// first, down to 80% of the limit so it does not trim again a moment later. Thumbnails are
    /// never touched. `protect` lists preview keys that must stay (the photo being viewed).
    /// Returns `(previews removed, bytes freed)`.
    pub fn trim_previews(&self, limit_bytes: u64, protect: &HashSet<String>) -> (usize, u64) {
        let Some(root) = self.cache_dir() else {
            return (0, 0);
        };
        self.commit_preview_touches();
        let candidates: Vec<PreviewTrimCandidate> = match self.index.read() {
            Ok(idx) => idx
                .entries
                .iter()
                .filter(|(_, e)| e.tier == "preview" && e.rel_path.starts_with("previews/"))
                .map(|(k, e)| {
                    let meta = fs::metadata(root.join(&e.rel_path)).ok();
                    let bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                    // Previews saved before "last opened" was recorded fall back to the file's own time.
                    let last_used = idx.preview_last_used.get(k).copied().unwrap_or_else(|| {
                        meta.and_then(|m| m.modified().ok())
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|d| d.as_secs() as i64)
                            .unwrap_or(0)
                    });
                    PreviewTrimCandidate {
                        key: k.clone(),
                        rel_path: e.rel_path.clone(),
                        bytes,
                        last_used,
                    }
                })
                .collect(),
            Err(_) => return (0, 0),
        };
        let victims = plan_preview_trim(&candidates, limit_bytes, protect);
        if victims.is_empty() {
            return (0, 0);
        }
        self.remove_cache_entries(&victims)
    }

    /// Removes specific cached files (`(index key, path relative to the cache directory)`),
    /// their index entries, and their in-memory hash records. Only files strictly inside
    /// `thumbs/` or `previews/` are ever deleted. Returns `(files removed, bytes freed)`.
    pub fn remove_cache_entries(&self, items: &[(String, String)]) -> (usize, u64) {
        let Some(root) = self.cache_dir() else {
            return (0, 0);
        };
        let mut removed = 0usize;
        let mut freed = 0u64;
        let mut keys: Vec<&String> = Vec::with_capacity(items.len());
        for (key, rel) in items {
            let safe = (rel.starts_with("thumbs/") || rel.starts_with("previews/"))
                && !rel.contains("..")
                && !rel.starts_with('/');
            if !safe {
                continue;
            }
            let path = root.join(rel);
            let len = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let gone = match fs::remove_file(&path) {
                Ok(()) => true,
                Err(e) => e.kind() == std::io::ErrorKind::NotFound,
            };
            if gone {
                if len > 0 {
                    removed += 1;
                    freed += len;
                    self.apply_disk_byte_delta(len, 0);
                }
                keys.push(key);
            }
        }
        if let Ok(mut hashes) = self.cached_thumb_hashes.lock() {
            for k in &keys {
                hashes.remove(k.as_str());
            }
        }
        if let Ok(mut hashes) = self.cached_preview_hashes.lock() {
            for k in &keys {
                hashes.remove(k.as_str());
            }
        }
        let mut changed = false;
        if let Ok(mut idx) = self.index.write() {
            for k in &keys {
                if idx.entries.remove(k.as_str()).is_some() {
                    changed = true;
                }
                idx.preview_last_used.remove(k.as_str());
            }
        }
        if changed {
            self.flush_index();
        }
        (removed, freed)
    }

    pub fn clear_disk_cache(&self) {
        self.wait_for_migration_stop(Duration::from_secs(2));
        if let Some(root) = self.cache_dir() {
            let _ = fs::remove_dir_all(root.join("thumbs"));
            let _ = fs::remove_dir_all(root.join("previews"));
            let _ = fs::remove_dir_all(root.join("map"));
            let _ = fs::remove_file(root.join("library-index.json"));
            let _ = fs::remove_file(root.join("library-index.json.tmp"));
            let _ = fs::remove_file(root.join(LAYOUT_STATE_FILENAME));
            self.disk_bytes.store(0, Ordering::Relaxed);
        }
        if let Ok(mut hashes) = self.cached_thumb_hashes.lock() {
            hashes.clear();
        }
        if let Ok(mut hashes) = self.cached_preview_hashes.lock() {
            hashes.clear();
        }
        if let Ok(mut rots) = self.picasa_folder_cache.lock() {
            rots.clear();
        }
        if let Ok(mut idx) = self.index.write() {
            idx.entries.clear();
            idx.version = CURRENT_CACHE_INDEX_VERSION;
            idx.layout_version = CACHE_LAYOUT_VERSION_SHARDED;
            idx.layout_migration_state = CacheLayoutMigrationState::Complete;
        }
        if let Ok(mut ms) = self.migration_status.lock() {
            *ms = CacheMigrationStatus::default();
        }
    }
}

/// Scans PicCraft-owned persistent cache files inside `cache_dir` ONCE at startup across BOTH
/// the legacy flat layout (`thumbs/<hash>.jpg`, `previews/<hash>.jpg`) AND the hash-sharded
/// layout (`thumbs/<xx>/<hash>.jpg`, `previews/<xx>/<hash>.jpg`), returning
/// `(owned_bytes, cached_thumb_hashes, cached_preview_hashes, legacy_flat_count)`.
/// Checks `cancel` periodically so closing the app mid-startup aborts immediately.
fn scan_owned_disk_cache_cancellable(
    cache_dir: &Path,
    cancel: Option<&AtomicBool>,
) -> (u64, HashSet<String>, HashSet<String>, usize) {
    let mut total: u64 = 0;
    let mut thumb_hashes = HashSet::new();
    let mut preview_hashes = HashSet::new();
    let mut legacy_flat_count = 0usize;

    if let Ok(meta) = fs::metadata(cache_dir.join("library-index.json")) {
        if meta.is_file() {
            total = total.saturating_add(meta.len());
        }
    }

    let mut visited = 0usize;
    for subdir in ["thumbs", "previews"] {
        if cancel.map(|c| c.load(Ordering::Acquire)).unwrap_or(false) {
            return (0, HashSet::new(), HashSet::new(), 0);
        }
        let dir_path = cache_dir.join(subdir);
        if let Ok(entries) = fs::read_dir(dir_path) {
            for entry in entries.flatten() {
                visited += 1;
                if visited.is_multiple_of(256)
                    && cancel.map(|c| c.load(Ordering::Acquire)).unwrap_or(false)
                {
                    return (0, HashSet::new(), HashSet::new(), 0);
                }
                let path = entry.path();
                let Ok(ft) = entry.file_type() else {
                    continue;
                };
                if ft.is_file() {
                    let is_owned_jpg = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|ext| ext.eq_ignore_ascii_case("jpg"))
                        .unwrap_or(false);
                    if is_owned_jpg {
                        if let Ok(meta) = entry.metadata() {
                            if meta.is_file() {
                                total = total.saturating_add(meta.len());
                                legacy_flat_count += 1;
                                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                                    if subdir == "thumbs" {
                                        thumb_hashes.insert(stem.to_string());
                                    } else {
                                        preview_hashes.insert(stem.to_string());
                                    }
                                }
                            }
                        }
                    }
                } else if ft.is_dir() {
                    // Only descend into valid 2-hex-char shard subdirectories (`00`..`ff`).
                    let dir_name = entry.file_name();
                    let Some(name_str) = dir_name.to_str() else {
                        continue;
                    };
                    if !is_valid_shard_dir_name(name_str) {
                        continue;
                    }
                    if let Ok(shard_entries) = fs::read_dir(&path) {
                        for se in shard_entries.flatten() {
                            visited += 1;
                            if visited.is_multiple_of(256)
                                && cancel.map(|c| c.load(Ordering::Acquire)).unwrap_or(false)
                            {
                                return (0, HashSet::new(), HashSet::new(), 0);
                            }
                            let spath = se.path();
                            let is_owned_jpg = spath
                                .extension()
                                .and_then(|e| e.to_str())
                                .map(|ext| ext.eq_ignore_ascii_case("jpg"))
                                .unwrap_or(false);
                            if is_owned_jpg {
                                if let Ok(meta) = se.metadata() {
                                    if meta.is_file() {
                                        total = total.saturating_add(meta.len());
                                        if let Some(stem) =
                                            spath.file_stem().and_then(|s| s.to_str())
                                        {
                                            if subdir == "thumbs" {
                                                thumb_hashes.insert(stem.to_string());
                                            } else {
                                                preview_hashes.insert(stem.to_string());
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    (total, thumb_hashes, preview_hashes, legacy_flat_count)
}

/// Counts total bytes of PicCraft-owned persistent cache files inside `cache_dir` ONLY across
/// both legacy flat (`thumbs/*.jpg`, `previews/*.jpg`) and sharded (`thumbs/<xx>/*.jpg`,
/// `previews/<xx>/*.jpg`) layouts plus `library-index.json`.
/// Unrelated files or subdirectories placed in `cache_dir` are ignored.
pub fn measure_owned_disk_cache_bytes(cache_dir: &Path) -> u64 {
    scan_owned_disk_cache_cancellable(cache_dir, None).0
}

fn unix_now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// One cached preview considered for trimming.
#[derive(Debug, Clone)]
pub struct PreviewTrimCandidate {
    pub key: String,
    pub rel_path: String,
    pub bytes: u64,
    pub last_used: i64,
}

/// Decides which previews to remove: nothing while the total is within `limit_bytes`; otherwise the
/// least recently opened first (skipping `protect`) until the total is at or below 80% of the limit.
pub fn plan_preview_trim(
    candidates: &[PreviewTrimCandidate],
    limit_bytes: u64,
    protect: &HashSet<String>,
) -> Vec<(String, String)> {
    let total: u64 = candidates.iter().map(|c| c.bytes).sum();
    if limit_bytes == 0 || total <= limit_bytes {
        return Vec::new();
    }
    let target = limit_bytes / 10 * 8;
    let mut order: Vec<&PreviewTrimCandidate> = candidates
        .iter()
        .filter(|c| !protect.contains(&c.key))
        .collect();
    order.sort_by_key(|c| (c.last_used, c.key.clone()));
    let mut remaining = total;
    let mut out = Vec::new();
    for c in order {
        if remaining <= target {
            break;
        }
        remaining = remaining.saturating_sub(c.bytes);
        out.push((c.key.clone(), c.rel_path.clone()));
    }
    out
}

fn decode_limits(cfg: &CacheConfig) -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SAFE_EDGE_DIMENSION);
    limits.max_image_height = Some(MAX_SAFE_EDGE_DIMENSION);
    limits.max_alloc = Some(cfg.max_decode_bytes);
    limits
}

/// Resolves the best orientation from our tolerant EXIF/XMP header parser plus the image
/// decoder's own orientation fallback.
fn resolve_orientation(
    meta: &crate::embedded_keywords::EmbeddedPhotoMetadata,
    decoder_orientation: Option<Orientation>,
) -> Orientation {
    if let Some(code) = meta.orientation {
        if let Some(orient) = Orientation::from_exif(code) {
            return orient;
        }
    }
    decoder_orientation.unwrap_or(Orientation::NoTransforms)
}

/// Reads a source photo ONCE into memory (for files <= 64 MiB), extracting read-only embedded
/// keywords & EXIF/XMP orientation, checking decompression-bomb dimension limits, and decoding
/// with full orientation (+ optional read-only `.picasa.ini` rotation) from the same byte buffer.
/// Merges and case-insensitively deduplicates imported people names and their source labels
/// across XMP metadata and `.picasa.ini` `[Contacts2]`.
fn merge_people_and_sources(
    mut p1: Vec<String>,
    mut s1: Vec<String>,
    p2: Vec<String>,
    s2: Vec<String>,
) -> (Vec<String>, Vec<String>) {
    p1.extend(p2);
    s1.extend(s2);
    let mut seen_names = HashSet::new();
    let mut out_names = Vec::new();
    for raw in p1 {
        if let Some(norm) = crate::tags::normalize_tag_text(&raw) {
            if let Some(ck) = crate::tags::canonical_tag_key(&norm) {
                if seen_names.insert(ck) {
                    out_names.push(norm);
                }
            }
        }
    }
    let mut seen_src = HashSet::new();
    let mut out_src = Vec::new();
    for src in s1 {
        if seen_src.insert(src.clone()) {
            out_src.push(src);
        }
    }
    (out_names, out_src)
}

/// Pixels, original size, keywords, people, people sources, and the date read from the header.
type DecodedSource = (DynamicImage, (u32, u32), Vec<String>, Vec<String>, Vec<String>, Option<String>);

fn decode_source_with_keywords(
    path: &Path,
    cfg: &CacheConfig,
    picasa_steps: u8,
) -> Result<DecodedSource, DecodeError> {
    if crate::saved_edits::stand_in(path).is_some() {
        // The edits change the picture, not what the file says about it.
        let meta = if crate::snagit::is_snagx(path) { Default::default() } else { crate::embedded_keywords::extract_embedded_metadata(path) };
        let (img, dims) = decode_source_safely(path, cfg, picasa_steps)?;
        return Ok((img, dims, meta.keywords, meta.people, meta.people_sources, meta.date_taken));
    }
    // A Snagit capture is an archive: no embedded keywords or people to read from it.
    if crate::snagit::is_snagx(path) {
        let (img, dims) = decode_source_safely(path, cfg, picasa_steps)?;
        return Ok((img, dims, Vec::new(), Vec::new(), Vec::new(), None));
    }
    // DNG/NEF containers can look like ordinary TIFFs to `image` and contain a tiny preview IFD.
    // Route RAWs through the sensor-aware loader before the generic small-file fast path.
    if craft_raw::probe(&file_start(path)).is_some() || crate::scanner::is_raw_extension(path) {
        let meta = crate::embedded_keywords::extract_embedded_metadata(path);
        let (img, dims) = decode_source_safely(path, cfg, picasa_steps)?;
        return Ok((img, dims, meta.keywords, meta.people, meta.people_sources, meta.date_taken));
    }
    const SINGLE_READ_MAX_BYTES: u64 = 64 * 1024 * 1024;
    let file_len = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if file_len > 0 && file_len <= SINGLE_READ_MAX_BYTES {
        let bytes =
            fs::read(path).map_err(|e| DecodeError::Io(format!("Unable to read file: {}", e)))?;
        let meta = crate::embedded_keywords::extract_embedded_metadata_from_bytes(&bytes);

        let dim_reader = ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .map_err(|e| DecodeError::UnsupportedOrCorrupt(format!("Unsupported format: {}", e)))?;
        let (w, h) = dim_reader.into_dimensions().map_err(|e| header_error(&bytes, e))?;
        validate_dimensions(w, h, cfg)?;

        let mut reader = ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .map_err(|e| DecodeError::UnsupportedOrCorrupt(format!("Unsupported format: {}", e)))?;
        reader.limits(decode_limits(cfg));

        let mut decoder = reader.into_decoder().map_err(|e| classify_decode_error(e, cfg))?;
        let orientation = resolve_orientation(&meta, decoder.orientation().ok());
        let mut img = decode_for_screen(decoder, cfg)?;
        img.apply_orientation(orientation);
        if picasa_steps % 4 != 0 {
            img = apply_rotation(img, picasa_steps);
        }
        let oriented_dims = (img.width(), img.height());
        return Ok((
            img,
            oriented_dims,
            meta.keywords,
            meta.people,
            meta.people_sources,
            meta.date_taken,
        ));
    }

    let meta = crate::embedded_keywords::extract_embedded_metadata(path);
    let (img, dims) = decode_source_safely(path, cfg, picasa_steps)?;
    Ok((img, dims, meta.keywords, meta.people, meta.people_sources, meta.date_taken))
}

/// Turns an `image` decode error into a `DecodeError`. Hitting the decoder's own memory or size
/// limits means the picture is simply too big for PicCraft's safe decode budget (common for large
/// TIFF scans and 16-bit files), so it is reported as `TooLarge` instead of "corrupt".
fn classify_decode_error(e: image::ImageError, cfg: &CacheConfig) -> DecodeError {
    match e {
        image::ImageError::Limits(_) => DecodeError::TooLarge(format!(
            "Too large to preview: unpacking it takes more than the {} PicCraft uses for one picture on this computer",
            memory_text(cfg.max_decode_bytes)
        )),
        other => DecodeError::UnsupportedOrCorrupt(format!("Corrupt or unsupported image: {}", other)),
    }
}

/// `1.5 GB` or `512 MB`.
fn memory_text(bytes: u64) -> String {
    const GB: u64 = 1024 * 1024 * 1024;
    if bytes >= GB {
        format!("{:.1} GB", bytes as f64 / GB as f64)
    } else {
        format!("{} MB", bytes / (1024 * 1024))
    }
}

/// Unpacks a picture within the memory limit, one at a time if it is large.
fn decode_pixels(decoder: impl ImageDecoder, cfg: &CacheConfig) -> Result<DynamicImage, DecodeError> {
    let needed = decoder.total_bytes();
    if needed > cfg.max_decode_bytes {
        return Err(DecodeError::TooLarge(format!(
            "Too large to preview: it unpacks to {}, and PicCraft's limit on this computer is {}",
            memory_text(needed),
            memory_text(cfg.max_decode_bytes)
        )));
    }
    let _turn = large_decode_turn(needed);
    DynamicImage::from_decoder(decoder).map_err(|e| classify_decode_error(e, cfg))
}

/// The same in the colors of the screen, unless the photo's own are wanted.
fn decode_for_screen(mut decoder: impl ImageDecoder, cfg: &CacheConfig) -> Result<DynamicImage, DecodeError> {
    if cfg.own_colors && decoder.color_type().has_color() {
        return decode_pixels(decoder, cfg);
    }
    // Asked for after the size is checked, because a HEIC photo is unpacked to answer.
    let icc = if decoder.total_bytes() <= cfg.max_decode_bytes { decoder.icc_profile().ok().flatten() } else { None };
    Ok(crate::color_profile::to_srgb(decode_pixels(decoder, cfg)?, icc.as_deref()))
}

/// The first bytes of a file, which show what kind it is.
pub(crate) fn file_start(path: &Path) -> Vec<u8> {
    use std::io::Read;
    let mut start = Vec::new();
    if let Ok(file) = fs::File::open(path) {
        let _ = file.take(12).read_to_end(&mut start);
    }
    start
}

/// Explains why a picture's header couldn't be read. Phones and apps sometimes save HEIC photos
/// under a JPG name, so that is named.
fn header_error(start: &[u8], e: image::ImageError) -> DecodeError {
    let heic = crate::heic::is_heic(start);
    let text = e.to_string();
    DecodeError::UnsupportedOrCorrupt(if heic {
        HEIC_REASON.into()
    } else if text.ends_with("format could not be determined") {
        UNKNOWN_FORMAT_REASON.into()
    } else {
        format!("Unsupported or corrupt image: {text}")
    })
}

fn validate_dimensions(w: u32, h: u32, cfg: &CacheConfig) -> Result<(), DecodeError> {
    let pixels = (w as u64).saturating_mul(h as u64);
    if w == 0 || h == 0 {
        return Err(DecodeError::UnsupportedOrCorrupt(
            "Image has zero dimensions".into(),
        ));
    }
    if w > MAX_SAFE_EDGE_DIMENSION || h > MAX_SAFE_EDGE_DIMENSION || pixels > cfg.max_source_pixels
    {
        return Err(DecodeError::TooLarge(format!(
            "Too large to preview ({}x{}, {:.1} MP)",
            w,
            h,
            pixels as f64 / 1_000_000.0
        )));
    }
    Ok(())
}

/// Safely reads image dimensions from header first to guard against decompression bombs,
/// then decodes within bounded memory limits and applies EXIF/XMP + read-only `.picasa.ini` orientation.
fn decode_source_safely(
    path: &Path,
    cfg: &CacheConfig,
    picasa_steps: u8,
) -> Result<(DynamicImage, (u32, u32)), DecodeError> {
    decode_source(path, cfg, picasa_steps).map(|(img, dims, _)| (img, dims))
}

/// The picture, the photo's full size, and whether it is the picture a camera stored in a RAW.
fn decode_source(
    path: &Path,
    cfg: &CacheConfig,
    picasa_steps: u8,
) -> Result<(DynamicImage, (u32, u32), bool), DecodeError> {
    if fs::metadata(path).is_ok_and(|m| m.len() == 0) {
        return Err(DecodeError::UnsupportedOrCorrupt(EMPTY_FILE_REASON.into()));
    }
    if let Some(finished) = (!cfg.original).then(|| crate::saved_edits::stand_in(path)).flatten() {
        return decode_source(&finished, &CacheConfig { original: true, ..cfg.clone() }, picasa_steps);
    }
    if crate::snagit::is_snagx(path) {
        return decode_snagit(path, cfg, picasa_steps).map(|(img, dims)| (img, dims, false));
    }
    let start = file_start(path);
    if craft_raw::probe(&start).is_some() || crate::scanner::is_raw_extension(path) {
        let bytes = fs::read(path).map_err(|e| DecodeError::Io(format!("Unable to open RAW file: {e}")))?;
        let probe = craft_raw::probe_info(&bytes);
        let preview_only = nef_preview_only(path, probe.as_ref().err());
        let info = probe.ok();
        let mut developed_dims = info.as_ref().map(|info| {
            let (mut w, mut h) = info.developed_size();
            if matches!(info.orientation, craft_raw::Orientation::Rotate90 | craft_raw::Orientation::Rotate270 | craft_raw::Orientation::Transpose | craft_raw::Orientation::Transverse) {
                std::mem::swap(&mut w, &mut h);
            }
            if picasa_steps % 2 == 1 { std::mem::swap(&mut w, &mut h); }
            (w.min(u32::MAX as usize) as u32, h.min(u32::MAX as usize) as u32)
        });
        let mut camera = (preview_only || cfg.camera_previews.enabled(path))
            .then(|| embedded_raw_image(&bytes, cfg)).flatten();
        if let Some(img) = &mut camera {
            if let Some(info) = &info {
                img.apply_orientation(Orientation::from_exif(info.orientation.to_exif() as u8)
                    .unwrap_or(Orientation::NoTransforms));
            } else if preview_only {
                // HE/HE-star has no sensor geometry in this decoder. Use the camera
                // rendering for zoom, even while decoding only its small grid copy.
                let meta = crate::embedded_keywords::extract_embedded_metadata_from_bytes(&bytes);
                img.apply_orientation(resolve_orientation(&meta, None));
                let mut dims = if cfg.preview_max_edge == cfg.thumb_max_edge {
                    camera_preview_dims(&bytes, &meta).unwrap_or((img.width(), img.height()))
                } else {
                    (img.width(), img.height())
                };
                if picasa_steps % 2 == 1 { dims = (dims.1, dims.0); }
                developed_dims = Some(dims);
            }
        }
        let camera_size = camera.as_ref().map(|im| (im.width(), im.height()));
        // Chosen for this photo: any picture but a mere thumbnail will do.
        let chosen = cfg.camera_previews.camera_chosen() && camera_size.is_some_and(|(w, h)| {
            w.max(h) >= developed_dims.map_or(LEAST_CAMERA_PICTURE, |(a, b)| LEAST_CAMERA_PICTURE.min(a.max(b)))
        });
        let sufficient = chosen || camera_size.is_some_and(|size| {
            cfg.preview_max_edge == cfg.thumb_max_edge || preview_sufficient(size, cfg.preview_max_edge, developed_dims)
        });
        let (img, source) = match camera {
            Some(img) if preview_only || sufficient => (img, "embedded"),
            fallback => match develop_raw_preview(&bytes, cfg.preview_max_edge) {
                Ok(img) => (img, "sensor"),
                Err(err) => (fallback.ok_or(err)?, "limited embedded"),
            },
        };
        crate::scanner::trace(|| format!(
            "RAW {} target={} (0=original) developed={developed_dims:?} embedded={camera_size:?} source={source} decoded={}x{}",
            path.display(), cfg.preview_max_edge, img.width(), img.height()));
        validate_dimensions(img.width(), img.height(), cfg)?;
        let rotated = if picasa_steps % 4 == 0 { img } else { apply_rotation(img, picasa_steps) };
        let dims = if (source == "limited embedded" && cfg.preview_max_edge == 0) || (chosen && source == "embedded") {
            (rotated.width(), rotated.height())
        } else {
            developed_dims.unwrap_or((rotated.width(), rotated.height()))
        };
        return Ok((rotated, dims, source != "sensor"));
    }
    let meta = crate::embedded_keywords::extract_embedded_metadata(path);
    let reader = ImageReader::open(path)
        .map_err(|e| DecodeError::Io(format!("Unable to open file: {}", e)))?
        .with_guessed_format()
        .map_err(|e| DecodeError::UnsupportedOrCorrupt(format!("Unsupported format: {}", e)))?;

    let (w, h) = reader.into_dimensions().map_err(|e| header_error(&file_start(path), e))?;
    validate_dimensions(w, h, cfg)?;

    let mut reader = ImageReader::open(path)
        .map_err(|e| DecodeError::Io(format!("Unable to reopen file: {}", e)))?
        .with_guessed_format()
        .map_err(|e| DecodeError::UnsupportedOrCorrupt(format!("Unsupported format: {}", e)))?;
    reader.limits(decode_limits(cfg));

    let mut decoder = reader.into_decoder().map_err(|e| classify_decode_error(e, cfg))?;
    let orientation = resolve_orientation(&meta, decoder.orientation().ok());

    let mut img = decode_for_screen(decoder, cfg)?;
    img.apply_orientation(orientation);
    if picasa_steps % 4 != 0 {
        img = apply_rotation(img, picasa_steps);
    }
    let oriented_dims = (img.width(), img.height());

    Ok((img, oriented_dims, false))
}

/// The shortest a camera's picture can be, along its longest side, to be edited in place of the RAW.
const LEAST_CAMERA_PICTURE: u32 = 1000;

/// Whether PicCraft can read the sensor data of a RAW.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SensorData {
    Readable,
    /// Nikon's High Efficiency compression. Converted to DNG, it can be read.
    HighEfficiency,
    Unreadable,
}

/// How craft-raw names Nikon's High Efficiency compression.
const HIGH_EFFICIENCY: &str = "Nikon High Efficiency NEF";

/// Reads the whole file, so not for the window's own thread.
pub(crate) fn sensor_data(path: &Path) -> SensorData {
    let Ok(bytes) = fs::read(path) else { return SensorData::Unreadable };
    match craft_raw::probe_info(&bytes) {
        Ok(_) => SensorData::Readable,
        Err(craft_raw::RawError::Unsupported(why)) if why.starts_with(HIGH_EFFICIENCY) => SensorData::HighEfficiency,
        Err(_) => SensorData::Unreadable,
    }
}

fn nef_preview_only(path: &Path, error: Option<&craft_raw::RawError>) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("nef"))
        && matches!(error, Some(craft_raw::RawError::Unsupported(_)))
}

pub(crate) fn camera_preview_dims(
    bytes: &[u8],
    meta: &crate::embedded_keywords::EmbeddedPhotoMetadata,
) -> Option<(u32, u32)> {
    let data = craft_raw::embedded_jpeg_preview(bytes)?;
    let (w, h) = ImageReader::with_format(Cursor::new(data), image::ImageFormat::Jpeg)
        .into_dimensions().ok()?;
    Some(match meta.orientation {
        Some(5..=8) => (h, w),
        _ => (w, h),
    })
}

// Header-only checks on the in-container previews. Never open a same-stem file.
// craft-raw can rank TIFF candidates by compressed bytes. Asking for the next
// covering edge also finds a larger, more efficiently compressed camera JPEG.
fn embedded_raw_image(bytes: &[u8], cfg: &CacheConfig) -> Option<DynamicImage> {
    let grid = cfg.preview_max_edge == cfg.thumb_max_edge;
    let mut edge = if grid { cfg.thumb_max_edge } else { 1 };
    let mut candidates = Vec::new();
    for _ in 0..8 {
        let Some(data) = craft_raw::embedded_jpeg_preview_covering(bytes, edge) else { break };
        let Ok((w, h)) = ImageReader::new(Cursor::new(&data)).with_guessed_format().ok()?.into_dimensions()
            else { break };
        if !candidates.is_empty() && w.max(h) < edge { break; }
        edge = w.max(h).saturating_add(1);
        if validate_dimensions(w, h, cfg).is_ok() {
            candidates.push((w, h, data));
        }
        if grid { break; }
    }
    let decode = |data: Vec<u8>| {
        let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
        reader.limits(decode_limits(cfg));
        let decoder = reader.into_decoder().ok()?;
        let (w, h) = decoder.dimensions();
        validate_dimensions(w, h, cfg).ok()?;
        // A RAW is always edited and exported in sRGB, like its developed picture.
        decode_for_screen(decoder, &CacheConfig { own_colors: false, ..cfg.clone() }).ok()
    };
    candidates.sort_by_key(|(w, h, _)| u64::from(*w) * u64::from(*h));
    crate::scanner::trace(|| format!("RAW embedded candidates {:?}",
        candidates.iter().map(|(w,h,_)| (*w,*h)).collect::<Vec<_>>()));
    candidates.into_iter().rev().find_map(|(_, _, data)| decode(data))
        .or_else(|| craft_raw::embedded_preview(bytes).and_then(decode))
}

fn preview_sufficient(size: (u32, u32), target: u32, developed: Option<(u32, u32)>) -> bool {
    let (w, h) = size;
    if target > 0 {
        return w.max(h) >= target.min(developed.map_or(target, |(a,b)| a.max(b)));
    }
    // At 1:1 avoid substituting a downscaled or differently cropped image.
    developed.is_some_and(|(a,b)| (w == a && h == b) || (w == b && h == a))
}

/// Develops a RAW from sensor data, following LightCraft's sensor → white balance → camera matrix
/// path. Small tiers use CFA binning directly, while Original uses full AHD demosaicing.
fn develop_raw_preview(bytes: &[u8], target_edge: u32) -> Result<DynamicImage, DecodeError> {
    use craft_develop::sensor::RawDevelopExt;
    let raw = craft_raw::decode(bytes)
        .map_err(|e| DecodeError::UnsupportedOrCorrupt(format!("Unable to decode RAW sensor data: {e}")))?;
    // Choose the largest supported block that still supplies the requested pixels.
    // Rounding every Bayer request up to a multiple of six halved some viewer previews.
    let crop = raw.crop.clipped(raw.active_area.width, raw.active_area.height);
    let edge = crop.width.max(crop.height);
    let factor = if target_edge == 0 { 1 } else {
        (2..=(edge / target_edge as usize).min(128)).rev()
            .find(|&k| raw.can_bin(k)).unwrap_or(1)
    };
    let developed = if target_edge > 0 && factor > 1 {
        raw.develop_binned(factor, 0.99).ok().flatten()
    } else {
        None
    };
    let image = match developed {
        Some(image) => image,
        None => raw.develop(craft_develop::sensor::Method::Ahd)
            .map_err(|e| DecodeError::UnsupportedOrCorrupt(format!("Unable to develop RAW sensor data: {e}")))?,
    };
    Ok(DynamicImage::ImageRgb8(raw_colors(&raw, image)))
}

/// A RAW at full size with its noise taken out of the sensor data. See `raw_denoise`.
pub(crate) fn develop_raw_clean(bytes: &[u8], progress: &crate::raw_denoise::Progress) -> Result<image::RgbImage, String> {
    let raw = craft_raw::decode(bytes).map_err(|e| format!("Unable to decode RAW sensor data: {e}"))?;
    let image = crate::raw_denoise::develop(&raw, progress)?;
    Ok(raw_colors(&raw, image))
}

/// From the sensor's own red, green and blue to the screen's, with the camera's white balance, upright.
fn raw_colors(raw: &craft_raw::RawImage, image: craft_develop::raster::Rgb32f) -> image::RgbImage {
    let white = craft_develop::sensor::color::as_shot_white_xy(raw);
    let transform = craft_develop::sensor::color::camera_transform(raw, white);
    let wb = transform.wb;
    let matrix = transform.matrix;
    let gain = 2.0f32.powf(transform.baseline_exposure as f32);
    let convert = |p: [f32; 3]| {
        let v = matrix.apply([
            (p[0] * wb[0]) as f64,
            (p[1] * wb[1]) as f64,
            (p[2] * wb[2]) as f64,
        ]);
        let r2020 = v[0] as f32 * gain;
        let g2020 = v[1] as f32 * gain;
        let b2020 = v[2] as f32 * gain;
        let linear: [f32; 3] = [
            1.6605 * r2020 - 0.5876 * g2020 - 0.0728 * b2020,
            -0.1246 * r2020 + 1.1329 * g2020 - 0.0083 * b2020,
            -0.0182 * r2020 - 0.1006 * g2020 + 1.1187 * b2020,
        ];
        linear.map(|c| {
            let c = c.max(0.0);
            if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
        })
    };
    // Straight to the finished picture: another one like `image` would be 12 bytes a pixel.
    let mut rgb = image::RgbImage::new(image.width as u32, image.height as u32);
    for (out, p) in rgb.pixels_mut().zip(&image.data) {
        *out = image::Rgb(convert(*p).map(|c| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8));
    }
    drop(image);
    let mut img = DynamicImage::ImageRgb8(rgb);
    img.apply_orientation(
        image::metadata::Orientation::from_exif(raw.orientation.to_exif() as u8)
            .unwrap_or(image::metadata::Orientation::NoTransforms),
    );
    img.into_rgb8()
}

/// A full-resolution photo, turned upright, with what an exported copy should carry over.
pub(crate) struct ExportSource {
    pub image: DynamicImage,
    pub format: Option<image::ImageFormat>,
    pub icc_profile: Option<Vec<u8>>,
    pub exif: Option<Vec<u8>>,
    pub xmp: Option<Vec<u8>>,
    /// Photoshop resource blocks holding the IPTC data of a JPEG.
    pub iptc: Option<Vec<u8>>,
    /// Keywords and people's names found inside the file.
    pub embedded_tags: Vec<String>,
    /// The picture is the one a camera stored in a RAW.
    pub from_camera: bool,
    /// Its size when it isn't made smaller.
    pub full_size: (u32, u32),
}

/// A small picture of a file that isn't in the library, such as one on a memory card. A RAW gives the
/// picture its camera made, which is much quicker than developing it.
pub(crate) fn small_picture(path: &Path, edge: u32) -> Option<DynamicImage> {
    let cfg = CacheConfig {
        thumb_max_edge: edge,
        preview_max_edge: edge,
        original: true,
        camera_previews: crate::raw_settings::CameraPreviews::default().starting_from(Some(true)),
        ..CacheConfig::default_os_cache(DEFAULT_PREVIEW_MAX_EDGE)
    };
    decode_source(path, &cfg, 0).ok().map(|(img, ..)| img.thumbnail(edge, edge))
}

/// Decodes a photo at full resolution for export, within the same safety limits as the viewer.
/// EXIF/XMP orientation is applied; Picasa and PicCraft rotation are left to the caller.
/// `edge` is the longest side the caller needs (0 for all of it). Only RAW files use it.
pub(crate) fn decode_source_for_export(
    path: &Path,
    edge: u32,
    camera_previews: &crate::raw_settings::CameraPreviews,
) -> Result<ExportSource, DecodeError> {
    let finished = crate::saved_edits::stand_in(path);
    decode_original_for_export(finished.as_deref().unwrap_or(path), edge, camera_previews)
}

/// The same without any edits saved for the photo.
pub(crate) fn decode_original_for_export(
    path: &Path,
    edge: u32,
    camera_previews: &crate::raw_settings::CameraPreviews,
) -> Result<ExportSource, DecodeError> {
    let cfg = &CacheConfig::default_os_cache(DEFAULT_PREVIEW_MAX_EDGE);
    if crate::scanner::is_raw_extension(path) {
        // The ordinary decoder would find only the tiny thumbnail stored in the file.
        let cfg = CacheConfig {
            preview_max_edge: edge,
            original: true,
            thumb_max_edge: u32::MAX, // never settle for the grid's small picture
            camera_previews: camera_previews.clone(),
            ..cfg.clone()
        };
        let (image, full_size, from_camera) = decode_source(path, &cfg, 0)?;
        let bytes = fs::read(path).map_err(|e| DecodeError::Io(format!("Unable to read file: {}", e)))?;
        let meta = crate::embedded_keywords::extract_embedded_metadata_from_bytes(&bytes);
        let mut embedded_tags = meta.keywords;
        embedded_tags.extend(meta.people);
        // The sizes describe the sensor, not the copy.
        let mut details = craft_metadata::extract(&bytes);
        (details.width, details.height) = (None, None);
        return Ok(ExportSource {
            image,
            format: None,
            icc_profile: None,
            exif: Some(craft_metadata::write_exif(&details)),
            xmp: None,
            iptc: None,
            embedded_tags,
            from_camera,
            full_size,
        });
    }
    let bytes = if crate::snagit::is_snagx(path) {
        crate::snagit::read_picture(path).map_err(DecodeError::UnsupportedOrCorrupt)?
    } else {
        fs::read(path).map_err(|e| DecodeError::Io(format!("Unable to read file: {}", e)))?
    };
    if bytes.is_empty() {
        return Err(DecodeError::UnsupportedOrCorrupt(EMPTY_FILE_REASON.into()));
    }
    let meta = crate::embedded_keywords::extract_embedded_metadata_from_bytes(&bytes);
    let mut reader = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| DecodeError::UnsupportedOrCorrupt(format!("Unsupported format: {}", e)))?;
    reader.limits(decode_limits(cfg));
    let format = reader.format();
    let mut decoder = reader.into_decoder().map_err(|e| classify_decode_error(e, cfg))?;
    let (w, h) = decoder.dimensions();
    validate_dimensions(w, h, cfg)?;
    let orientation = resolve_orientation(&meta, decoder.orientation().ok());
    let icc_profile = decoder.icc_profile().ok().flatten();
    let exif = decoder.exif_metadata().ok().flatten();
    let xmp = decoder.xmp_metadata().ok().flatten();
    let iptc = decoder.iptc_metadata().ok().flatten().filter(|b| b.starts_with(b"8BIM"));
    let mut image = decode_pixels(decoder, cfg)?;
    image.apply_orientation(orientation);
    let mut embedded_tags = meta.keywords;
    embedded_tags.extend(meta.people);
    let full_size = (image.width(), image.height());
    Ok(ExportSource { image, format, icc_profile, exif, xmp, iptc, embedded_tags, from_camera: false, full_size })
}

/// Decodes the finished (annotated) picture of a Snagit capture, within the usual limits.
fn decode_snagit(
    path: &Path,
    cfg: &CacheConfig,
    picasa_steps: u8,
) -> Result<(DynamicImage, (u32, u32)), DecodeError> {
    let bytes = crate::snagit::read_picture(path).map_err(DecodeError::UnsupportedOrCorrupt)?;
    let png = || ImageReader::with_format(Cursor::new(&bytes), image::ImageFormat::Png);
    let (w, h) = png().into_dimensions().map_err(|e| classify_decode_error(e, cfg))?;
    validate_dimensions(w, h, cfg)?;
    let mut reader = png();
    reader.limits(decode_limits(cfg));
    let mut img = decode_for_screen(reader.into_decoder().map_err(|e| classify_decode_error(e, cfg))?, cfg)?;
    if picasa_steps % 4 != 0 {
        img = apply_rotation(img, picasa_steps);
    }
    let dims = (img.width(), img.height());
    Ok((img, dims))
}

fn decode_cached_file(path: &Path, cfg: &CacheConfig) -> Result<DynamicImage, DecodeError> {
    let mut decoder = ImageReader::open(path)
        .map_err(|e| DecodeError::Io(e.to_string()))?
        .with_guessed_format()
        .map_err(|e| DecodeError::UnsupportedOrCorrupt(e.to_string()))?;
    decoder.limits(decode_limits(cfg));
    decoder
        .decode()
        .map_err(|e| DecodeError::UnsupportedOrCorrupt(e.to_string()))
}

/// What turns the colors a photo is edited in into the screen's, unless they are the same. A black and
/// white photo can be given color, so it is edited in the screen's.
pub fn own_colors(path: &Path) -> Option<Arc<ToSrgb>> {
    crate::color_profile::of_file(path).and_then(|icc| ToSrgb::of(&icc)).filter(|c| !c.is_gray())
}

/// Converts to RGB for JPEG output. Images with transparency are composited over a light
/// neutral background instead of simply dropping alpha (which turns transparent areas black).
pub(crate) fn flatten_onto_light_background(img: &DynamicImage) -> image::RgbImage {
    if !img.color().has_alpha() {
        return img.to_rgb8();
    }
    const BG: u32 = 0xF0;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut out = image::RgbImage::new(w, h);
    for (src, dst) in rgba.pixels().zip(out.pixels_mut()) {
        let a = src[3] as u32;
        let blend = |c: u8| ((c as u32 * a + BG * (255 - a) + 127) / 255) as u8;
        *dst = image::Rgb([blend(src[0]), blend(src[1]), blend(src[2])]);
    }
    out
}

fn save_jpeg_atomic(
    img: &DynamicImage,
    target_path: &Path,
    quality: u8,
) -> std::io::Result<(u64, u64)> {
    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let old_len = fs::metadata(target_path).map(|m| m.len()).unwrap_or(0);
    let tmp_path = target_path.with_extension("jpg.tmp");
    {
        let file = fs::File::create(&tmp_path)?;
        let writer = BufWriter::new(file);
        let rgb = flatten_onto_light_background(img);
        let mut encoder = JpegEncoder::new_with_quality(writer, quality);
        encoder
            .encode(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
    }
    let new_len = fs::metadata(&tmp_path).map(|m| m.len()).unwrap_or(0);
    // Atomic replacement (on Windows rename fails if destination already exists; remove first safely).
    if target_path.exists() {
        let _ = fs::remove_file(target_path);
    }
    match fs::rename(&tmp_path, target_path) {
        Ok(()) => Ok((old_len, new_len)),
        Err(e) => {
            let _ = fs::remove_file(&tmp_path);
            Err(e)
        }
    }
}

/// Loads `library-index.json` in a single read & typed parse. If an older cache schema
/// (e.g. v1 before EXIF auto-orientation) is detected, cleanly wipes the regenerable cache
/// directories once so stale sideways thumbnails do not linger.
fn load_or_reset_disk_index(cache_dir: &Path) -> DiskCacheIndex {
    let idx_path = cache_dir.join("library-index.json");
    let Ok(raw) = fs::read_to_string(&idx_path) else {
        return DiskCacheIndex::default();
    };
    match serde_json::from_str::<DiskCacheIndex>(&raw) {
        Ok(mut idx) if idx.version >= CURRENT_CACHE_INDEX_VERSION => {
            retry_high_efficiency_nefs(&mut idx);
            idx
        }
        Ok(mut idx) if idx.version >= MIN_MIGRATABLE_CACHE_INDEX_VERSION => {
            // Non-destructive backward-compatible v3 -> v4 migration:
            // preserves all existing oriented thumbnails/previews on disk while marking
            // migrated entries `people_scanned = false` for lightweight off-UI-thread backfill.
            for entry in idx.entries.values_mut() {
                entry.reread = is_dng(&entry.source_id) && entry.tier == ImageTier::Thumbnail.as_tag();
            }
            retry_high_efficiency_nefs(&mut idx);
            idx.version = CURRENT_CACHE_INDEX_VERSION;
            idx
        }
        Ok(_) => {
            wipe_stale_cache_dir(cache_dir, &idx_path);
            DiskCacheIndex::default()
        }
        Err(_) => {
            // Fallback for older/incompatible JSON formats: inspect only `"version"`.
            let version = serde_json::from_str::<serde_json::Value>(&raw)
                .ok()
                .and_then(|v| v.get("version").and_then(|n| n.as_u64()))
                .unwrap_or(0) as u32;
            if version < MIN_MIGRATABLE_CACHE_INDEX_VERSION {
                wipe_stale_cache_dir(cache_dir, &idx_path);
            }
            DiskCacheIndex::default()
        }
    }
}

/// Older builds remembered unsupported Nikon sensor compression as a permanent thumbnail failure.
/// Retries just those entries via the preview.
fn retry_high_efficiency_nefs(idx: &mut DiskCacheIndex) {
    idx.unreadable_files.retain(|_, r| {
        !(r.reason.contains(HIGH_EFFICIENCY)
            && Path::new(&r.path).extension().is_some_and(|e| e.eq_ignore_ascii_case("nef")))
    });
}

/// Whether a path or photo key names a DNG.
pub fn is_dng(path: &str) -> bool {
    Path::new(path).extension().is_some_and(|e| e.eq_ignore_ascii_case("dng"))
}

fn wipe_stale_cache_dir(cache_dir: &Path, idx_path: &Path) {
    let _ = fs::remove_dir_all(cache_dir.join("thumbs"));
    let _ = fs::remove_dir_all(cache_dir.join("previews"));
    let _ = fs::remove_file(idx_path);
    let _ = fs::remove_file(cache_dir.join("library-index.json.tmp"));
}

fn write_index_json_atomic(cache_dir: &Path, json: &str) -> std::io::Result<(u64, u64)> {
    fs::create_dir_all(cache_dir)?;
    let target = cache_dir.join("library-index.json");
    let old_len = fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
    craft_atomic::atomic_write(&target, json.as_bytes())?;
    Ok((old_len, json.len() as u64))
}

pub(crate) fn apply_rotation(img: DynamicImage, rotation_steps: u8) -> DynamicImage {
    match rotation_steps % 4 {
        1 => img.rotate90(),
        2 => img.rotate180(),
        3 => img.rotate270(),
        _ => img,
    }
}

fn dynamic_to_color_image(img: DynamicImage) -> ColorImage {
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, &rgba.into_raw())
}

#[cfg(test)]
mod tests {
    #[test]
    fn snagit_capture_shows_only_the_finished_picture() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("piccraft_snagx_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let png = |w, h, rgb| {
            let mut out = Cursor::new(Vec::new());
            DynamicImage::ImageRgb8(image::RgbImage::from_pixel(w, h, image::Rgb(rgb)))
                .write_to(&mut out, image::ImageFormat::Png)
                .unwrap();
            out.into_inner()
        };
        let write = |name: &str, entries: &[(&str, Vec<u8>)]| {
            let path = dir.join(name);
            let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
            for (entry, bytes) in entries {
                zip.start_file(*entry, zip::write::SimpleFileOptions::default()).unwrap();
                zip.write_all(bytes).unwrap();
            }
            zip.finish().unwrap();
            path
        };
        let original = ("0a1b2c3d.png", png(40, 30, [0, 0, 255]));
        let finished = ("thumbnail.png", png(48, 36, [255, 0, 0]));
        let cfg = CacheConfig::default_os_cache(1600);

        let good = write("good.snagx", &[original.clone(), finished]);
        assert!(crate::scanner::is_supported_image(&good));
        let (img, dims) = decode_source_safely(&good, &cfg, 0).unwrap();
        assert_eq!(dims, (48, 36));
        assert_eq!(img.to_rgb8().get_pixel(0, 0).0, [255, 0, 0]);
        assert_eq!(decode_source_with_keywords(&good, &cfg, 1).unwrap().1, (36, 48));
        // Exported copies show the finished picture too.
        let exported = decode_source_for_export(&good, 0, &Default::default()).unwrap();
        assert_eq!(exported.format, Some(image::ImageFormat::Png));
        assert_eq!(exported.image.to_rgb8().dimensions(), (48, 36));
        assert_eq!(exported.image.to_rgb8().get_pixel(0, 0).0, [255, 0, 0]);

        // Without the finished picture it fails: the unannotated original is never shown.
        let missing = write("missing.snagx", &[original]);
        assert!(decode_source_safely(&missing, &cfg, 0).is_err());
        assert!(decode_source_with_keywords(&missing, &cfg, 0).is_err());
        assert!(decode_source_for_export(&missing, 0, &Default::default()).is_err());

        let junk = dir.join("junk.snagx");
        fs::write(&junk, b"not an archive").unwrap();
        assert!(decode_source_safely(&junk, &cfg, 0).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    /// Manual check against real captures: prints counts only, never names or pictures.
    #[test]
    #[ignore]
    fn zz_snagit_folder_probe() {
        let Ok(root) = std::env::var("PICCRAFT_SNAGX_DIR") else { return };
        let cfg = CacheConfig::default_os_cache(1600);
        let (mut ok, mut failed) = (0, std::collections::BTreeMap::new());
        for e in walkdir::WalkDir::new(root).into_iter().flatten() {
            if !crate::snagit::is_snagx(e.path()) || !e.file_type().is_file() {
                continue;
            }
            match decode_source_safely(e.path(), &cfg, 0) {
                Ok(_) => ok += 1,
                Err(err) => *failed.entry(format!("{err:?}")).or_insert(0) += 1,
            }
        }
        println!("PROBE decoded={ok} failed={failed:?}");
    }

    #[test]
    fn transparent_pixels_flatten_to_light_background_not_black() {
        let mut img = image::RgbaImage::new(2, 1);
        img.put_pixel(0, 0, image::Rgba([0, 0, 0, 0])); // fully transparent black
        img.put_pixel(1, 0, image::Rgba([200, 10, 10, 255])); // opaque red stays
        let out = flatten_onto_light_background(&DynamicImage::ImageRgba8(img));
        assert_eq!(out.get_pixel(0, 0).0, [0xF0, 0xF0, 0xF0]);
        assert_eq!(out.get_pixel(1, 0).0, [200, 10, 10]);
        let opaque = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(1, 1, image::Rgb([1, 2, 3])));
        assert_eq!(flatten_onto_light_background(&opaque).get_pixel(0, 0).0, [1, 2, 3]);
    }

    use super::*;
    use crate::ui::photo_viewer::ViewerState;
    use std::sync::atomic::AtomicU64;

    static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

    #[test]
    fn original_dims_come_from_the_header_without_an_index_entry() {
        let dir = temp_test_dir("header_dims");
        let path = dir.join("wide.png");
        image::RgbImage::new(30, 20).save(&path).unwrap();
        let cache = DiskCache::new(CacheConfig {
            cache_dir: Some(dir.join("cache")),
            ..CacheConfig::default_os_cache(DEFAULT_PREVIEW_MAX_EDGE)
        });
        let meta = crate::embedded_keywords::extract_embedded_metadata(&path);
        assert_eq!(cache.read_original_dims(&path, &meta), Some((30, 20)));
        assert_eq!(cache.read_original_dims(&dir.join("gone.png"), &meta), None);
        let _ = fs::remove_dir_all(dir);
    }

    fn temp_test_dir(tag: &str) -> PathBuf {
        let id = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "piccraft_cache_test_{}_{}_{}",
            tag,
            std::process::id(),
            id
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_test_png(path: &Path, w: u32, h: u32, color: [u8; 4]) -> PhotoDescriptor {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba(color));
        img.save(path).unwrap();
        let meta = fs::metadata(path).unwrap();
        PhotoDescriptor {
            key: path.to_string_lossy().to_string(),
            folder_key: path
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default(),
            source: PhotoSource::Disk(path.to_path_buf()),
            file_size: meta.len(),
            modified_secs: 1_733_000_000,
        }
    }

    #[test]
    fn disk_cache_hit_serves_persisted_preview_without_redecoding_original() {
        let root = temp_test_dir("hit");
        let src_dir = root.join("originals");
        let cache_dir = root.join("cache");
        fs::create_dir_all(&src_dir).unwrap();

        let src_path = src_dir.join("photo.png");
        let desc = write_test_png(&src_path, 1600, 1000, [40, 120, 200, 255]);

        let cfg = CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir.clone()),
            thumb_max_edge: 320,
            preview_max_edge: 1024,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        };

        let cache1 = DiskCache::new(cfg.clone());
        let first = cache1
            .load_or_generate(&desc, ImageTier::Preview, 0, true)
            .unwrap();
        assert!(!first.was_disk_hit);
        assert_eq!(first.output_dims, (1024, 640));
        assert_eq!(cache1.source_decodes.load(Ordering::Relaxed), 1);
        assert_eq!(cache1.disk_hits.load(Ordering::Relaxed), 0);
        cache1.flush_index();

        // Confirm preview is persisted strictly inside cache_dir, separate from source_dir.
        let (_, cached_file, _) = cache1.artifact_path_for(&desc, ImageTier::Preview).unwrap();
        assert!(cached_file.starts_with(&cache_dir));
        assert!(!cached_file.starts_with(&src_dir));
        assert!(cached_file.is_file());
        assert!(cache_dir.join("library-index.json").is_file());

        // New DiskCache instance simulates app restart: must hit disk without decoding original.
        let cache2 = DiskCache::new(cfg);
        let second = cache2
            .load_or_generate(&desc, ImageTier::Preview, 0, true)
            .unwrap();
        assert!(second.was_disk_hit);
        assert_eq!(second.output_dims, (1024, 640));
        assert_eq!(cache2.disk_hits.load(Ordering::Relaxed), 1);
        assert_eq!(cache2.source_decodes.load(Ordering::Relaxed), 0);
        assert_eq!(cache2.original_tier_loads.load(Ordering::Relaxed), 0);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cache_invalidates_on_file_change_and_preview_limit_change() {
        let root = temp_test_dir("invalidate");
        let src_path = root.join("scene.png");
        let cache_dir = root.join("cache");

        let desc_v1 = write_test_png(&src_path, 3200, 2000, [20, 80, 140, 255]);
        let cfg = CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir.clone()),
            thumb_max_edge: 320,
            preview_max_edge: 2048,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        };
        let cache = DiskCache::new(cfg);

        let r1 = cache
            .load_or_generate(&desc_v1, ImageTier::Preview, 0, true)
            .unwrap();
        assert!(!r1.was_disk_hit);
        assert_eq!(r1.output_dims, (2048, 1280));
        let key_v1 = compute_cache_key(&desc_v1, ImageTier::Preview, 2048);

        // Simulate modified file (new modified_secs / size) -> must invalidate old cache key.
        let mut desc_v2 = write_test_png(&src_path, 3200, 2000, [220, 90, 30, 255]);
        desc_v2.modified_secs = desc_v1.modified_secs + 60;
        let key_v2 = compute_cache_key(&desc_v2, ImageTier::Preview, 2048);
        assert_ne!(key_v1, key_v2);

        let r2 = cache
            .load_or_generate(&desc_v2, ImageTier::Preview, 0, true)
            .unwrap();
        assert!(!r2.was_disk_hit, "changed file must miss old cached preview");

        // Changing configurable preview long-edge limit from 2048 -> 3072 invalidates old preview.
        cache.set_preview_max_edge(3072);
        let key_3072 = compute_cache_key(&desc_v2, ImageTier::Preview, 3072);
        assert_ne!(key_v2, key_3072);

        let r3 = cache
            .load_or_generate(&desc_v2, ImageTier::Preview, 0, true)
            .unwrap();
        assert!(!r3.was_disk_hit);
        assert_eq!(r3.output_dims, (3072, 1920));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn large_image_downscales_safely_and_enforces_pixel_limit() {
        let root = temp_test_dir("large");
        let src_path = root.join("panorama.png");
        let cache_dir = root.join("cache");

        // 3600x2400 (8.64 MP) image
        let desc = write_test_png(&src_path, 3600, 2400, [90, 140, 110, 255]);

        let cache = DiskCache::new(CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir.clone()),
            thumb_max_edge: 320,
            preview_max_edge: 2048,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        });

        let thumb = cache
            .load_or_generate(&desc, ImageTier::Thumbnail, 0, true)
            .unwrap();
        assert_eq!(thumb.original_dims, Some((3600, 2400)));
        assert!(thumb.output_dims.0 <= 320 && thumb.output_dims.1 <= 320);

        let preview = cache
            .load_or_generate(&desc, ImageTier::Preview, 0, true)
            .unwrap();
        assert_eq!(preview.original_dims, Some((3600, 2400)));
        assert_eq!(preview.output_dims, (2048, 1365));

        // Strict memory/pixel guard rejects images exceeding max_source_pixels before full decode.
        let strict_cache = DiskCache::new(CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: None,
            thumb_max_edge: 320,
            preview_max_edge: 2048,
            max_source_pixels: 1_000_000, // 1 MP guard
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        });
        let err = strict_cache
            .load_or_generate(&desc, ImageTier::Thumbnail, 0, true)
            .err()
            .expect("oversized image should be safely rejected by pixel limit");
        assert!(matches!(err, DecodeError::TooLarge(_)));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn handles_unsupported_and_corrupt_files_gracefully() {
        let root = temp_test_dir("corrupt");
        let cache_dir = root.join("cache");

        let corrupt_jpg = root.join("broken.jpg");
        fs::write(&corrupt_jpg, b"\xFF\xD8\xFFnot-a-valid-jpeg-payload").unwrap();
        let corrupt_desc = PhotoDescriptor {
            key: corrupt_jpg.to_string_lossy().to_string(),
            folder_key: root.to_string_lossy().to_string(),
            source: PhotoSource::Disk(corrupt_jpg.clone()),
            file_size: 27,
            modified_secs: 1_733_000_001,
        };

        let unsupported_file = root.join("notes.xyz");
        fs::write(&unsupported_file, b"plain text, not an image").unwrap();
        let unsup_desc = PhotoDescriptor {
            key: unsupported_file.to_string_lossy().to_string(),
            folder_key: root.to_string_lossy().to_string(),
            source: PhotoSource::Disk(unsupported_file.clone()),
            file_size: 24,
            modified_secs: 1_733_000_002,
        };

        let cache = DiskCache::new(CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir),
            thumb_max_edge: 320,
            preview_max_edge: 2048,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        });

        let r1 = cache.load_or_generate(&corrupt_desc, ImageTier::Thumbnail, 0, true);
        assert!(matches!(r1, Err(DecodeError::UnsupportedOrCorrupt(_))));

        let r2 = cache.load_or_generate(&unsup_desc, ImageTier::Preview, 0, true);
        assert!(matches!(r2, Err(DecodeError::UnsupportedOrCorrupt(_))));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn persists_unreadable_files_and_skips_unchanged_retries() {
        let root = temp_test_dir("unreadable_registry");
        let source_path = root.join("broken.jpg");
        fs::write(&source_path, b"not a real image").unwrap();
        let metadata = fs::metadata(&source_path).unwrap();
        let descriptor = PhotoDescriptor {
            key: source_path.to_string_lossy().to_string(),
            folder_key: root.to_string_lossy().to_string(),
            source: PhotoSource::Disk(source_path.clone()),
            file_size: metadata.len(),
            modified_secs: 1_733_000_003,
        };
        let config = CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(root.join("cache")),
            thumb_max_edge: 320,
            preview_max_edge: 2048,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        };

        let cache = DiskCache::new(config.clone());
        let first = cache.load_or_generate(&descriptor, ImageTier::Thumbnail, 0, true);
        assert!(matches!(first, Err(DecodeError::UnsupportedOrCorrupt(_))));
        assert_eq!(cache.source_decodes.load(Ordering::Relaxed), 1);
        // The image-loader worker records decode errors after receiving this result.
        cache.record_unreadable_failure(&descriptor, "Corrupt or unsupported image");
        assert_eq!(cache.unreadable_files().len(), 1);

        let skipped = cache.load_or_generate(&descriptor, ImageTier::Thumbnail, 0, true);
        assert!(matches!(skipped, Err(DecodeError::PreviouslyUnreadable(_))));
        assert_eq!(cache.source_decodes.load(Ordering::Relaxed), 1);

        cache.index.write().unwrap().preview_last_used.insert("viewed".into(), 1_733_000_000);
        // Recorded by an older version, which took a Mac's `._` files for photos.
        let mut mac_file = descriptor.clone();
        mac_file.source = PhotoSource::Disk(root.join("._broken.jpg"));
        cache.record_unreadable_failure(&mac_file, "Corrupt or unsupported image");
        cache.flush_index();

        // The way the app starts: the index is loaded in the background, then saved again.
        let started = DiskCache::new_deferred(config.clone(), Arc::new(ContentionMetrics::default()));
        assert!(started.run_deferred_init());
        assert_eq!(started.unreadable_files().len(), 1, "the failures are remembered");
        let skipped = started.load_or_generate(&descriptor, ImageTier::Thumbnail, 0, true);
        assert!(matches!(skipped, Err(DecodeError::PreviouslyUnreadable(_))));
        assert_eq!(started.source_decodes.load(Ordering::Relaxed), 0);
        assert_eq!(started.index_snapshot().preview_last_used.get("viewed"), Some(&1_733_000_000));
        started.flush_index();

        let reopened = DiskCache::new(config);
        assert_eq!(reopened.unreadable_files().len(), 1);
        let reopened_skip = reopened.load_or_generate(&descriptor, ImageTier::Preview, 0, true);
        assert!(matches!(reopened_skip, Err(DecodeError::PreviouslyUnreadable(_))));

        let mut changed_descriptor = descriptor.clone();
        changed_descriptor.modified_secs += 1;
        let retried = reopened.load_or_generate(&changed_descriptor, ImageTier::Thumbnail, 0, true);
        assert!(matches!(retried, Err(DecodeError::UnsupportedOrCorrupt(_))));
        reopened.record_unreadable_failure(&changed_descriptor, "Corrupt or unsupported image");
        assert_eq!(reopened.unreadable_files()[0].attempts, 1);

        reopened.clear_all_unreadable_failures();
        assert!(reopened.unreadable_files().is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn normal_viewer_uses_cached_preview_and_never_loads_original() {
        let root = temp_test_dir("viewer_no_orig");
        let src_path = root.join("hi_res.png");
        let cache_dir = root.join("cache");

        let desc = write_test_png(&src_path, 3200, 2400, [180, 120, 60, 255]);
        let cfg = CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir),
            thumb_max_edge: 320,
            preview_max_edge: 2048,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        };

        // Warm the preview cache (e.g. first visit or background preview generation).
        let warm = DiskCache::new(cfg.clone());
        let warmed = warm
            .load_or_generate(&desc, ImageTier::Preview, 0, false)
            .unwrap();
        assert_eq!(warmed.output_dims, (2048, 1536));
        assert_eq!(warm.original_tier_loads.load(Ordering::Relaxed), 0);

        // Remove the original file to PROVE ordinary viewer browsing never needs the original!
        fs::remove_file(&src_path).unwrap();

        let mut viewer = ViewerState::default();
        assert_eq!(viewer.active_tier(), ImageTier::Preview);

        let browse_cache = DiskCache::new(cfg);
        let viewed = browse_cache
            .load_or_generate(&desc, viewer.active_tier(), viewer.rotation_steps, true)
            .expect("normal viewer browsing must succeed purely from cached preview");
        assert!(viewed.was_disk_hit);
        assert_eq!(viewed.output_dims, (2048, 1536));
        assert_eq!(browse_cache.original_tier_loads.load(Ordering::Relaxed), 0);
        assert_eq!(browse_cache.source_decodes.load(Ordering::Relaxed), 0);

        // Switching photos resets inspect_original back to false (Preview tier).
        viewer.inspect_original = true;
        assert_eq!(viewer.active_tier(), ImageTier::Original);
        viewer.reset_view();
        assert_eq!(viewer.active_tier(), ImageTier::Preview);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn persistent_disk_bytes_tracks_owned_files_only_and_updates_on_write_and_clear() {
        let root = temp_test_dir("disk_bytes");
        let src_path = root.join("sample.png");
        let cache_dir = root.join("cache");
        fs::create_dir_all(&cache_dir).unwrap();

        // Place an unrelated file in cache_dir; it must NOT be counted as PicCraft's Thumbnail cache.
        let foreign_file = cache_dir.join("unrelated_notes.bin");
        fs::write(&foreign_file, vec![0xAAu8; 12_345]).unwrap();

        let desc = write_test_png(&src_path, 1600, 1200, [70, 130, 180, 255]);
        let cache = DiskCache::new(CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir.clone()),
            thumb_max_edge: 320,
            preview_max_edge: 1024,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        });

        assert_eq!(
            cache.persistent_disk_bytes(),
            Some(0),
            "unrelated files in cache_dir must not be counted"
        );

        // Generate thumbnail + preview -> tracked bytes must match exact on-disk owned bytes.
        cache
            .load_or_generate(&desc, ImageTier::Thumbnail, 0, true)
            .unwrap();
        cache
            .load_or_generate(&desc, ImageTier::Preview, 0, true)
            .unwrap();
        cache.flush_index();

        let measured = measure_owned_disk_cache_bytes(&cache_dir);
        assert!(measured > 0);
        assert_eq!(cache.persistent_disk_bytes(), Some(measured));

        // Corrupt a cached file and regenerate -> incremental delta must stay exact.
        let (_, thumb_path, _) = cache.artifact_path_for(&desc, ImageTier::Thumbnail).unwrap();
        let old_thumb_len = fs::metadata(&thumb_path).unwrap().len();
        fs::write(&thumb_path, b"corrupt").unwrap();
        cache.apply_disk_byte_delta(old_thumb_len, 7);
        cache
            .load_or_generate(&desc, ImageTier::Thumbnail, 0, true)
            .unwrap();
        assert_eq!(
            cache.persistent_disk_bytes(),
            Some(measure_owned_disk_cache_bytes(&cache_dir))
        );

        // Clearing the cache resets owned size to 0 while leaving unrelated files alone.
        cache.clear_disk_cache();
        assert_eq!(cache.persistent_disk_bytes(), Some(0));
        assert_eq!(measure_owned_disk_cache_bytes(&cache_dir), 0);
        assert!(foreign_file.is_file());

        // In-memory-only cache (no persistent disk dir) must return None (never fabricate a size).
        let mem_only = DiskCache::new(CacheConfig::in_memory_only(2048));
        assert_eq!(mem_only.persistent_disk_bytes(), None);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn remaining_uncached_count_is_exact_and_ignores_disk_hits() {
        let root = temp_test_dir("remaining_count");
        let dir_a = root.join("FolderA");
        let dir_b = root.join("FolderB");
        let cache_dir = root.join("cache");
        fs::create_dir_all(&dir_a).unwrap();
        fs::create_dir_all(&dir_b).unwrap();

        let p1 = dir_a.join("a1.png");
        let p2 = dir_a.join("a2.png");
        let p3 = dir_b.join("b1.png");
        let d1 = write_test_png(&p1, 400, 300, [10, 20, 30, 255]);
        let d2 = write_test_png(&p2, 400, 300, [40, 50, 60, 255]);
        let d3 = write_test_png(&p3, 400, 300, [70, 80, 90, 255]);

        let to_item = |d: &PhotoDescriptor, name: &str| PhotoItem {
            key: d.key.clone(),
            source: d.source.clone(),
            filename: name.to_string(),
            folder_key: d.folder_key.clone(),
            folder_name: "Folder".to_string(),
            file_size: d.file_size,
            modified_secs: d.modified_secs,
            format_label: "PNG".to_string(),
            dimensions: Some((400, 300)),
        };
        let items = vec![
            to_item(&d1, "a1.png"),
            to_item(&d2, "a2.png"),
            to_item(&d3, "b1.png"),
        ];

        let cache = DiskCache::new(CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir),
            thumb_max_edge: 320,
            preview_max_edge: 1024,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        });
        let failed = HashSet::new();

        assert_eq!(
            cache.count_thumb_cache_totals(&items, Some(&dir_a.to_string_lossy()), &failed),
            (0, 2, 3)
        );

        // First generation of d1 -> newly_cached_thumb == true -> ready=1, remaining=(1, 2), sum=3.
        let gen1 = cache
            .load_or_generate(&d1, ImageTier::Thumbnail, 0, true)
            .unwrap();
        assert!(gen1.newly_cached_thumb);
        assert_eq!(
            cache.count_thumb_cache_totals(&items, Some(&dir_a.to_string_lossy()), &failed),
            (1, 1, 2)
        );

        // Disk cache hit for d1 -> newly_cached_thumb == false -> ready stays 1, never inflated!
        let hit1 = cache
            .load_or_generate(&d1, ImageTier::Thumbnail, 0, true)
            .unwrap();
        assert!(hit1.was_disk_hit);
        assert!(!hit1.newly_cached_thumb);
        assert_eq!(
            cache.count_thumb_cache_totals(&items, Some(&dir_a.to_string_lossy()), &failed),
            (1, 1, 2)
        );

        // Generating a viewer Preview for d1 must also never inflate the unique thumbnail ready count!
        let prev1 = cache
            .load_or_generate(&d1, ImageTier::Preview, 0, true)
            .unwrap();
        assert!(!prev1.newly_cached_thumb);
        assert_eq!(
            cache.count_thumb_cache_totals(&items, Some(&dir_a.to_string_lossy()), &failed),
            (1, 1, 2)
        );

        // Clearing cache restores ready=0 and full remaining count (2, 3).
        cache.clear_disk_cache();
        assert_eq!(
            cache.count_thumb_cache_totals(&items, Some(&dir_a.to_string_lossy()), &failed),
            (0, 2, 3)
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn moved_photos_keep_their_thumbnails_previews_and_details() {
        let root = std::env::temp_dir().join(format!("piccraft_retarget_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (from, to) = (root.join("from"), root.join("to"));
        fs::create_dir_all(&from).unwrap();
        fs::create_dir_all(&to).unwrap();
        let old_path = from.join("a.png");
        image::RgbImage::new(400, 300).save(&old_path).unwrap();
        let item = |path: &Path| {
            let wf = crate::model::WatchedFolder {
                path: path.parent().unwrap().to_path_buf(),
                mode: crate::model::WatchMode::ScanAlways,
                excluded: Vec::new(),
                hidden: false,
            };
            crate::scanner::scan_library(&[wf]).remove(0)
        };
        let config = CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(root.join("cache")),
            thumb_max_edge: 320,
            preview_max_edge: 1024,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        };
        let cache = DiskCache::new(config.clone());
        let before = item(&old_path);
        let old = PhotoDescriptor::from_item(&before);
        for tier in [ImageTier::Thumbnail, ImageTier::Preview] {
            cache.load_or_generate(&old, tier, 0, true).unwrap();
        }
        let old_key = compute_cache_key(&old, ImageTier::Thumbnail, 320);
        cache.index.write().unwrap().entries.get_mut(&old_key).unwrap().taken = Some("2011-10-14".into());

        let new_path = to.join("b.png");
        fs::rename(&old_path, &new_path).unwrap();
        let after = item(&new_path);
        cache.retarget_photos(&[(before.clone(), after.clone())]);
        cache.flush_index();
        drop(cache);

        // Also after a restart, and for the rescan's own idea of the moved photo.
        let cache = DiskCache::new(config);
        let new = PhotoDescriptor::from_item(&after);
        for tier in [ImageTier::Thumbnail, ImageTier::Preview] {
            let art = cache.load_or_generate(&new, tier, 0, true).unwrap();
            assert!(art.was_disk_hit, "{tier:?} was made again");
            assert!(!cache.has_cached_artifact(&old, tier));
        }
        assert_eq!(cache.taken_dates(std::slice::from_ref(&after)), [Some("2011-10-14".to_string())]);
        assert!(!cache.index.read().unwrap().entries.contains_key(&old_key));
        assert_eq!(
            cache.count_thumb_cache_totals(&[after], None, &HashSet::new()),
            (1, 0, 0),
            "nothing is left to prepare"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn targeted_invalidation_removes_only_selected_photos_and_updates_bytes_and_totals() {
        let root = temp_test_dir("targeted_inv");
        let dir_a = root.join("FolderA");
        let dir_b = root.join("FolderB");
        let cache_dir = root.join("cache");
        fs::create_dir_all(&dir_a).unwrap();
        fs::create_dir_all(&dir_b).unwrap();

        let d1 = write_test_png(&dir_a.join("a1.png"), 400, 300, [10, 20, 30, 255]);
        let d2 = write_test_png(&dir_b.join("b1.png"), 400, 300, [70, 80, 90, 255]);
        let to_item = |d: &PhotoDescriptor, name: &str| PhotoItem {
            key: d.key.clone(),
            source: d.source.clone(),
            filename: name.to_string(),
            folder_key: d.folder_key.clone(),
            folder_name: "Folder".to_string(),
            file_size: d.file_size,
            modified_secs: d.modified_secs,
            format_label: "PNG".to_string(),
            dimensions: Some((400, 300)),
        };
        let i1 = to_item(&d1, "a1.png");
        let i2 = to_item(&d2, "b1.png");
        let items = vec![i1.clone(), i2.clone()];

        let cache = DiskCache::new(CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir),
            thumb_max_edge: 320,
            preview_max_edge: 1024,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        });
        cache.load_or_generate(&d1, ImageTier::Thumbnail, 0, false).unwrap();
        cache.load_or_generate(&d2, ImageTier::Thumbnail, 0, false).unwrap();
        let bytes_both = cache.persistent_disk_bytes().unwrap();
        assert_eq!(cache.count_thumb_cache_totals(&items, None, &HashSet::new()), (2, 0, 0));

        // Invalidate ONLY i1 (FolderA): i2 (FolderB) must remain cached and disk bytes must decrease.
        let removed = cache.invalidate_photos(&[&i1]);
        assert_eq!(removed, 1);
        assert!(cache.persistent_disk_bytes().unwrap() < bytes_both);
        assert!(!cache.has_cached_artifact(&d1, ImageTier::Thumbnail));
        assert!(cache.has_cached_artifact(&d2, ImageTier::Thumbnail));
        assert_eq!(cache.count_thumb_cache_totals(&items, None, &HashSet::new()), (1, 0, 1));

        let _ = fs::remove_dir_all(&root);
    }

    /// Encodes a JPEG and injects a valid APP1 EXIF Orientation tag (1..=8) right after SOI.
    fn write_test_jpeg_with_exif_orientation(
        path: &Path,
        w: u32,
        h: u32,
        orientation: u16,
    ) -> PhotoDescriptor {
        let mut rgb = image::RgbImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                // Distinct top-left red quadrant vs rest blue so 90° rotation is verifiable.
                let px = if x < w / 2 && y < h / 2 {
                    image::Rgb([230, 20, 20])
                } else {
                    image::Rgb([20, 40, 220])
                };
                rgb.put_pixel(x, y, px);
            }
        }
        let mut raw_jpeg = Vec::new();
        {
            let mut enc = JpegEncoder::new_with_quality(&mut raw_jpeg, 92);
            enc.encode(rgb.as_raw(), w, h, image::ExtendedColorType::Rgb8)
                .unwrap();
        }
        assert_eq!(&raw_jpeg[0..2], &[0xFF, 0xD8]);

        // Minimal valid Big-Endian TIFF/EXIF APP1 segment containing Orientation tag (0x0112).
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"MM"); // Big-endian
        tiff.extend_from_slice(&42u16.to_be_bytes()); // TIFF magic
        tiff.extend_from_slice(&8u32.to_be_bytes()); // Offset to IFD0
        tiff.extend_from_slice(&1u16.to_be_bytes()); // 1 IFD entry
        tiff.extend_from_slice(&0x0112u16.to_be_bytes()); // Tag: Orientation
        tiff.extend_from_slice(&3u16.to_be_bytes()); // Type: SHORT
        tiff.extend_from_slice(&1u32.to_be_bytes()); // Count: 1
        tiff.extend_from_slice(&orientation.to_be_bytes()); // Value
        tiff.extend_from_slice(&0u16.to_be_bytes()); // Padding
        tiff.extend_from_slice(&0u32.to_be_bytes()); // Next IFD offset = 0

        let mut app1_payload = Vec::new();
        app1_payload.extend_from_slice(b"Exif\0\0");
        app1_payload.extend_from_slice(&tiff);
        let seg_len = (app1_payload.len() + 2) as u16;

        let mut out = Vec::with_capacity(raw_jpeg.len() + app1_payload.len() + 4);
        out.extend_from_slice(&raw_jpeg[0..2]); // SOI
        out.extend_from_slice(&[0xFF, 0xE1]); // APP1 marker
        out.extend_from_slice(&seg_len.to_be_bytes());
        out.extend_from_slice(&app1_payload);
        out.extend_from_slice(&raw_jpeg[2..]);

        fs::write(path, &out).unwrap();
        let meta = fs::metadata(path).unwrap();
        let modified_secs = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        PhotoDescriptor {
            key: path.to_string_lossy().to_string(),
            folder_key: path.parent().unwrap().to_string_lossy().to_string(),
            source: PhotoSource::Disk(path.to_path_buf()),
            file_size: meta.len(),
            modified_secs,
        }
    }

    #[test]
    fn exif_orientation_rotates_thumbnails_previews_and_originals_upright() {
        let root = temp_test_dir("exif_orient");
        let cache_dir = root.join("cache");
        // Write a 400x200 landscape JPEG tagged with EXIF Orientation 6 (90° CW -> 200x400 portrait).
        let img_path = root.join("portrait_rot90.jpg");
        let desc = write_test_jpeg_with_exif_orientation(&img_path, 400, 200, 6);

        // Also seed a stale v1 library-index.json + dummy thumb to verify automatic v2 cache reset.
        fs::create_dir_all(cache_dir.join("thumbs")).unwrap();
        fs::write(cache_dir.join("thumbs").join("stale_v1.jpg"), b"old").unwrap();
        fs::write(
            cache_dir.join("library-index.json"),
            r#"{"version": 1, "entries": {}}"#,
        )
        .unwrap();

        let cache = DiskCache::new(CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir.clone()),
            thumb_max_edge: 320,
            preview_max_edge: 1024,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        });
        assert!(
            !cache_dir.join("thumbs").join("stale_v1.jpg").exists(),
            "stale v1 cache without EXIF orientation must be automatically cleared on v2 upgrade"
        );

        // Thumbnail: must be portrait (height > width, 160x320) and report oriented original_dims (200x400).
        let thumb = cache
            .load_or_generate(&desc, ImageTier::Thumbnail, 0, true)
            .unwrap();
        assert_eq!(thumb.original_dims, Some((200, 400)));
        let thumb_img = thumb.image.unwrap();
        assert_eq!(thumb_img.size, [160, 320]);
        // After 90° CW rotation, the red top-left quadrant moves to the top-right quadrant!
        let top_right = thumb_img.pixels[thumb_img.size[0] - 10];
        let bottom_left = thumb_img.pixels[(thumb_img.size[1] - 10) * thumb_img.size[0] + 10];
        assert!(
            top_right.r() > 150 && top_right.b() < 100,
            "top-right pixel should be red after 90° CW EXIF rotation (got {:?})",
            top_right
        );
        assert!(
            bottom_left.b() > 150 && bottom_left.r() < 100,
            "bottom-left pixel should be blue after 90° CW EXIF rotation (got {:?})",
            bottom_left
        );

        // Preview: must also be portrait (200x400).
        let prev = cache
            .load_or_generate(&desc, ImageTier::Preview, 0, true)
            .unwrap();
        assert_eq!(prev.output_dims, (200, 400));

        // Original inspection: must also be portrait (200x400).
        let orig = cache
            .load_or_generate(&desc, ImageTier::Original, 0, true)
            .unwrap();
        assert_eq!(orig.output_dims, (200, 400));

        // Read-only Picasa `.picasa.ini` rotation (`rotate=rotate(1)`) rotates un-tagged scans upright too!
        let scan_dir = root.join("scanned");
        fs::create_dir_all(&scan_dir).unwrap();
        let scan_path = scan_dir.join("scan_sideways.jpg");
        let scan_desc = write_test_jpeg_with_exif_orientation(&scan_path, 400, 200, 1);
        fs::write(
            scan_dir.join(".picasa.ini"),
            "[scan_sideways.jpg]\nrotate=rotate(1)\n",
        )
        .unwrap();
        let scan_thumb = cache
            .load_or_generate(&scan_desc, ImageTier::Thumbnail, 0, true)
            .unwrap();
        assert_eq!(
            scan_thumb.original_dims,
            Some((200, 400)),
            "read-only .picasa.ini rotate(1) must orient scanned photos upright"
        );
        assert_eq!(scan_thumb.image.unwrap().size, [160, 320]);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn captions_in_files_come_in_once_and_again_only_when_the_file_changes_them() {
        let root = temp_test_dir("file_captions");
        let photo_dir = root.join("photos");
        let cache_dir = root.join("cache");
        fs::create_dir_all(&photo_dir).unwrap();
        let jpg_path = photo_dir.join("party.jpg");
        write_test_jpeg_with_exif_orientation(&jpg_path, 320, 240, 1);
        let orig = fs::read(&jpg_path).unwrap();
        let xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:description><rdf:Alt><rdf:li xml:lang="x-default">Grandma's 80th birthday</rdf:li></rdf:Alt></dc:description></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let mut app1 = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
        app1.extend_from_slice(xmp);
        let mut with_xmp = orig[0..2].to_vec();
        with_xmp.extend_from_slice(&[0xFF, 0xE1]);
        with_xmp.extend_from_slice(&((app1.len() + 2) as u16).to_be_bytes());
        with_xmp.extend_from_slice(&app1);
        with_xmp.extend_from_slice(&orig[2..]);
        fs::write(&jpg_path, &with_xmp).unwrap();
        let meta = fs::metadata(&jpg_path).unwrap();
        let photo = PhotoItem {
            key: jpg_path.to_string_lossy().to_string(),
            source: PhotoSource::Disk(jpg_path.clone()),
            filename: "party.jpg".to_string(),
            folder_key: photo_dir.to_string_lossy().to_string(),
            folder_name: "photos".to_string(),
            file_size: meta.len(),
            modified_secs: 1_700_000_000,
            format_label: "JPG".to_string(),
            dimensions: Some((320, 240)),
        };
        let desc = PhotoDescriptor::from_item(&photo);
        let cfg = CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir.clone()),
            thumb_max_edge: 320,
            preview_max_edge: 1024,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        };
        let caption = Some("Grandma's 80th birthday".to_string());

        // A new thumbnail reads the details at once and hands over the caption.
        {
            let fresh = DiskCache::new(cfg.clone());
            let art = fresh.load_or_generate(&desc, ImageTier::Thumbnail, 0, false).unwrap();
            assert_eq!(art.file_caption, caption);
            assert_eq!(fresh.count_taken_unscanned(&[photo.clone()]), 0, "nothing left to scan");
            // Opening the folder again: the file's caption hasn't changed, so PicCraft's stays.
            assert_eq!(fresh.read_details_for_photo(&photo), None);
            fresh.flush_index();
        }

        // Another program changed the caption in the file since it was read.
        let index_path = cache_dir.join("library-index.json");
        let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&index_path).unwrap()).unwrap();
        for entry in json["entries"].as_object_mut().unwrap().values_mut() {
            if let Some(d) = entry.get_mut("details") {
                d["caption"] = serde_json::json!("An older caption");
            }
        }
        fs::write(&index_path, serde_json::to_vec(&json).unwrap()).unwrap();
        let changed = DiskCache::new(cfg.clone());
        assert_eq!(changed.read_details_for_photo(&photo), caption);
        assert_eq!(changed.read_details_for_photo(&photo), None, "only once");
        changed.flush_index();

        // A cache from before this update: the one-time scan reads the photo and the caption.
        let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&index_path).unwrap()).unwrap();
        for entry in json["entries"].as_object_mut().unwrap().values_mut() {
            let e = entry.as_object_mut().unwrap();
            e.remove("details");
            e.remove("details_scanned");
        }
        fs::write(&index_path, serde_json::to_vec(&json).unwrap()).unwrap();
        let old = DiskCache::new(cfg);
        assert_eq!(old.count_taken_unscanned(&[photo.clone()]), 1);
        let found = old.backfill_people_for_photo(&photo);
        assert_eq!(found.file_caption, caption);
        assert_eq!(old.count_taken_unscanned(&[photo.clone()]), 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn one_time_date_scan_reads_dates_into_an_old_cache_and_keeps_them() {
        let root = temp_test_dir("date_scan");
        let photo_dir = root.join("photos");
        let cache_dir = root.join("cache");
        fs::create_dir_all(&photo_dir).unwrap();

        // A JPEG whose only date is the XMP created date.
        let jpg_path = photo_dir.join("holiday.jpg");
        write_test_jpeg_with_exif_orientation(&jpg_path, 320, 240, 1);
        let orig = fs::read(&jpg_path).unwrap();
        let xmp = br#"<x:xmpmeta><rdf:RDF><rdf:Description photoshop:DateCreated="2019-07-04T18:45:00"/></rdf:RDF></x:xmpmeta>"#;
        let mut app1 = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
        app1.extend_from_slice(xmp);
        let mut with_xmp = orig[0..2].to_vec();
        with_xmp.extend_from_slice(&[0xFF, 0xE1]);
        with_xmp.extend_from_slice(&((app1.len() + 2) as u16).to_be_bytes());
        with_xmp.extend_from_slice(&app1);
        with_xmp.extend_from_slice(&orig[2..]);
        fs::write(&jpg_path, &with_xmp).unwrap();

        let meta = fs::metadata(&jpg_path).unwrap();
        let photo = PhotoItem {
            key: jpg_path.to_string_lossy().to_string(),
            source: PhotoSource::Disk(jpg_path.clone()),
            filename: "holiday.jpg".to_string(),
            folder_key: photo_dir.to_string_lossy().to_string(),
            folder_name: "photos".to_string(),
            file_size: meta.len(),
            modified_secs: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0),
            format_label: "JPG".to_string(),
            dimensions: Some((320, 240)),
        };
        let desc = PhotoDescriptor::from_item(&photo);
        let cfg = CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir.clone()),
            thumb_max_edge: 320,
            preview_max_edge: 1024,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        };

        // A new thumbnail records the date at once, so nothing is left to scan.
        {
            let fresh = DiskCache::new(cfg.clone());
            fresh.load_or_generate(&desc, ImageTier::Thumbnail, 0, false).unwrap();
            assert_eq!(fresh.count_taken_unscanned(&[photo.clone()]), 0);
            assert_eq!(
                fresh.taken_dates(&[photo.clone()]),
                vec![Some("2019-07-04 18:45".to_string())]
            );
            fresh.flush_index();
        }

        // Make it look like a cache from before this update: no dates saved.
        let index_path = cache_dir.join("library-index.json");
        let mut json: serde_json::Value =
            serde_json::from_slice(&fs::read(&index_path).unwrap()).unwrap();
        for entry in json["entries"].as_object_mut().unwrap().values_mut() {
            let e = entry.as_object_mut().unwrap();
            e.remove("taken");
            e.remove("taken_scanned");
        }
        fs::write(&index_path, serde_json::to_vec(&json).unwrap()).unwrap();

        // The scan finds the photo, reads its date once, and counts down to done.
        let old = DiskCache::new(cfg.clone());
        assert_eq!(old.count_taken_unscanned(&[photo.clone()]), 1);
        assert_eq!(old.taken_dates(&[photo.clone()]), vec![None]);
        old.begin_date_scan(1);
        assert_eq!(old.date_scan(), Some((1, 1)));
        assert_eq!(old.photos_needing_people_backfill(&[photo.clone()]).len(), 1);
        old.backfill_people_for_photo(&photo);
        assert_eq!(old.date_scan(), None);
        assert_eq!(
            old.taken_dates(&[photo.clone()]),
            vec![Some("2019-07-04 18:45".to_string())]
        );
        assert!(old.photos_needing_people_backfill(&[photo.clone()]).is_empty());
        old.flush_index();
        drop(old);

        // After a restart nothing is left to scan, so the banner never comes back.
        let restarted = DiskCache::new(cfg);
        assert_eq!(restarted.count_taken_unscanned(&[photo.clone()]), 0);
        assert!(restarted.photos_needing_people_backfill(&[photo.clone()]).is_empty());
        assert_eq!(
            restarted.taken_dates(&[photo]),
            vec![Some("2019-07-04 18:45".to_string())]
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn v3_to_v4_migration_preserves_existing_thumbnails_and_backfills_picasa_people() {
        let root = temp_test_dir("v3_v4_people_mig");
        let photo_dir = root.join("photos");
        let cache_dir = root.join("cache");
        fs::create_dir_all(&photo_dir).unwrap();

        // Build a valid JPEG with embedded XMP MWG-RS + Iptc4xmpExt:PersonInImage metadata.
        let jpg_path = photo_dir.join("reunion.jpg");
        let _base_desc = write_test_jpeg_with_exif_orientation(&jpg_path, 320, 240, 1);
        let orig_bytes = fs::read(&jpg_path).unwrap();
        let xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:mwg-rs="http://www.metadataworkinggroup.com/schemas/regions/" xmlns:Iptc4xmpExt="http://iptc.org/std/Iptc4xmpExt/2008-02-29/"><mwg-rs:Regions><mwg-rs:RegionList><rdf:Bag><rdf:li mwg-rs:Name="Peter Beens" mwg-rs:Type="Face"/></rdf:Bag></mwg-rs:RegionList></mwg-rs:Regions><Iptc4xmpExt:PersonInImage><rdf:Bag><rdf:li>Jodie Beens</rdf:li></rdf:Bag></Iptc4xmpExt:PersonInImage></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let mut app1 = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
        app1.extend_from_slice(xmp);
        let seg_len = (app1.len() + 2) as u16;
        let mut with_xmp = Vec::with_capacity(orig_bytes.len() + app1.len() + 4);
        with_xmp.extend_from_slice(&orig_bytes[0..2]);
        with_xmp.extend_from_slice(&[0xFF, 0xE1]);
        with_xmp.extend_from_slice(&seg_len.to_be_bytes());
        with_xmp.extend_from_slice(&app1);
        with_xmp.extend_from_slice(&orig_bytes[2..]);
        fs::write(&jpg_path, &with_xmp).unwrap();

        // Add a folder `.picasa.ini` containing a duplicate ("peter beens") + another person ("Alex").
        let ini_path = photo_dir.join(".picasa.ini");
        let ini_content = "[reunion.jpg]\nfaces=rect64(1111222233334444),aaaa1111bbbb2222;rect64(5555666677778888),cccc3333dddd4444\n[Contacts2]\naaaa1111bbbb2222=peter beens;;\ncccc3333dddd4444=Alex Rivera;;\n";
        fs::write(&ini_path, ini_content).unwrap();

        let meta = fs::metadata(&jpg_path).unwrap();
        let modified_secs = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let photo = PhotoItem {
            key: jpg_path.to_string_lossy().to_string(),
            source: PhotoSource::Disk(jpg_path.clone()),
            filename: "reunion.jpg".to_string(),
            folder_key: photo_dir.to_string_lossy().to_string(),
            folder_name: "photos".to_string(),
            file_size: meta.len(),
            modified_secs,
            format_label: "JPG".to_string(),
            dimensions: Some((320, 240)),
        };
        let desc = PhotoDescriptor::from_item(&photo);

        // 1. Seed a genuine v3 cache (thumbnail on disk + v3 library-index.json lacking people fields).
        let cfg = CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir.clone()),
            thumb_max_edge: 320,
            preview_max_edge: 1024,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        };
        {
            let first = DiskCache::new(cfg.clone());
            first.load_or_generate(&desc, ImageTier::Thumbnail, 0, false).unwrap();
            first.flush_index();
        }
        let (hash, thumb_path, _) = DiskCache::new(cfg.clone())
            .artifact_path_for(&desc, ImageTier::Thumbnail)
            .unwrap();
        let rel_path = format!("thumbs/{}.jpg", hash);
        assert!(thumb_path.is_file());
        let v3_json = format!(
            r#"{{"version":3,"entries":{{"{}":{{"source_id":"{}","file_size":{},"modified_secs":{},"tier":"thumb","max_edge":320,"rel_path":"{}","original_dims":[320,240],"cached_dims":[320,240],"embedded_keywords":[],"embedded_scanned":true}}}}}}"#,
            hash,
            canonical_folder_key(&jpg_path.to_string_lossy()).replace('\\', "\\\\"),
            photo.file_size,
            photo.modified_secs,
            rel_path
        );
        fs::write(cache_dir.join("library-index.json"), v3_json).unwrap();

        // 2. Open with v4 DiskCache: existing thumbnail MUST survive intact with zero re-decodes!
        let migrated = DiskCache::new(cfg.clone());
        assert!(
            thumb_path.is_file(),
            "v3 -> v4 migration must preserve existing cached thumbnail files"
        );
        assert!(migrated.has_cached_artifact(&desc, ImageTier::Thumbnail));
        assert_eq!(migrated.index.read().unwrap().version, CURRENT_CACHE_INDEX_VERSION);

        // 3. Backfill detects the migrated entry (`people_scanned == false`) and populates people
        //    without decoding image pixels or modifying source files.
        let todo = migrated.photos_needing_people_backfill(&[photo.clone()]);
        assert_eq!(todo.len(), 1);
        let (people, sources) = migrated
            .backfill_people_for_photo(&photo)
            .people
            .expect("migrated photo should backfill people from XMP + .picasa.ini");
        assert_eq!(people, vec!["Peter Beens", "Jodie Beens", "Alex Rivera"]);
        assert!(sources.contains(&crate::embedded_keywords::PEOPLE_SOURCE_XMP_MWG_RS.to_string()));
        assert!(sources.contains(&crate::embedded_keywords::PEOPLE_SOURCE_IPTC_PERSON.to_string()));
        assert!(sources.contains(&crate::embedded_keywords::PEOPLE_SOURCE_PICASA_INI.to_string()));
        assert_eq!(migrated.source_decodes.load(Ordering::Relaxed), 0);
        assert!(migrated.photos_needing_people_backfill(&[photo.clone()]).is_empty());
        migrated.flush_index();

        // 4. Subsequent startup reads people purely in-memory from v4 library-index.json.
        let restarted = DiskCache::new(cfg);
        assert!(restarted.photos_needing_people_backfill(&[photo.clone()]).is_empty());
        let indexed = restarted.indexed_imported_people(&[photo.clone()]);
        assert_eq!(indexed.len(), 1);
        assert_eq!(indexed[0].1, vec!["Peter Beens", "Jodie Beens", "Alex Rivera"]);
        // Source image and `.picasa.ini` remain 100% untouched (read-only).
        assert_eq!(fs::read(&jpg_path).unwrap(), with_xmp);
        assert_eq!(fs::read_to_string(&ini_path).unwrap(), ini_content);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn deferred_disk_cache_init_is_non_blocking_and_cancels_without_corrupting_index() {
        let root = std::env::temp_dir().join(format!(
            "piccraft_deferred_init_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let cache_dir = root.join("cache");
        let photo_dir = root.join("photos");
        fs::create_dir_all(&photo_dir).unwrap();

        let jpg_path = photo_dir.join("sunrise.jpg");
        let img = image::RgbaImage::from_fn(96, 64, |x, y| {
            image::Rgba([(x * 2) as u8, (y * 3) as u8, 120, 255])
        });
        image::DynamicImage::ImageRgba8(img)
            .to_rgb8()
            .save_with_format(&jpg_path, image::ImageFormat::Jpeg)
            .unwrap();
        let meta = fs::metadata(&jpg_path).unwrap();
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let photo = PhotoItem {
            key: jpg_path.to_string_lossy().to_string(),
            source: PhotoSource::Disk(jpg_path.clone()),
            filename: "sunrise.jpg".to_string(),
            folder_key: photo_dir.to_string_lossy().to_string(),
            folder_name: "photos".to_string(),
            file_size: meta.len(),
            modified_secs: mtime,
            format_label: "JPG".to_string(),
            dimensions: Some((96, 64)),
        };
        let desc = PhotoDescriptor::from_item(&photo);
        let cfg = CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir.clone()),
            thumb_max_edge: 320,
            preview_max_edge: 1024,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        };

        // 1. Seed a real persistent cache + library-index.json on disk.
        {
            let seeded = DiskCache::new(cfg.clone());
            seeded
                .load_or_generate(&desc, ImageTier::Thumbnail, 0, false)
                .unwrap();
            seeded.flush_index();
        }
        let index_path = cache_dir.join("library-index.json");
        let original_index_bytes = fs::read(&index_path).expect("library-index.json must exist");
        assert!(original_index_bytes.len() > 20);

        // 2. Closing/cancelling a deferred DiskCache BEFORE init completes MUST NOT hang or
        //    overwrite/corrupt the existing on-disk library-index.json!
        {
            let t0 = Instant::now();
            let deferred_cancel =
                DiskCache::new_deferred(cfg.clone(), Arc::new(ContentionMetrics::default()));
            assert!(
                t0.elapsed() < Duration::from_millis(100),
                "DiskCache::new_deferred must return immediately off-disk"
            );
            assert!(!deferred_cancel.is_initialized());
            deferred_cancel.cancel_init();
            assert!(!deferred_cancel.run_deferred_init());
            assert!(!deferred_cancel.is_initialized());
            deferred_cancel.flush_index();
        }
        assert_eq!(
            fs::read(&index_path).unwrap(),
            original_index_bytes,
            "Cancelling startup mid-init must never overwrite or corrupt library-index.json"
        );

        // 3. Normal async deferred init loads all cached thumbnails & index entries cleanly.
        let deferred =
            DiskCache::new_deferred(cfg.clone(), Arc::new(ContentionMetrics::default()));
        assert!(!deferred.is_initialized());
        assert!(deferred.run_deferred_init());
        assert!(deferred.is_initialized());
        assert!(deferred.init_duration_ms().is_some());
        assert!(deferred.has_cached_artifact(&desc, ImageTier::Thumbnail));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn sharded_layout_calculation_dual_lookup_new_writes_and_cache_key_stability() {
        // 1. Shard calculation derives strictly from first 2 hex characters (00..ff).
        assert_eq!(shard_prefix_for_hash("a1b2c3d4e5f6"), "a1");
        assert_eq!(shard_prefix_for_hash("FF00112233"), "ff");
        assert_eq!(shard_prefix_for_hash("09abcdef"), "09");
        assert_eq!(shard_prefix_for_hash("zz"), "00");
        assert!(is_valid_shard_dir_name("00"));
        assert!(is_valid_shard_dir_name("af"));
        assert!(is_valid_shard_dir_name("FF"));
        assert!(!is_valid_shard_dir_name("a"));
        assert!(!is_valid_shard_dir_name("abc"));
        assert!(!is_valid_shard_dir_name("gh"));

        let root = std::env::temp_dir().join(format!(
            "piccraft_sharded_dual_lookup_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let cache_dir = root.join("cache");
        let photo_dir = root.join("photos");
        fs::create_dir_all(&photo_dir).unwrap();

        let make_photo = |name: &str, r: u8| {
            let p = photo_dir.join(name);
            let img = image::RgbaImage::from_fn(120, 80, |x, y| {
                image::Rgba([r, (x * 2) as u8, (y * 3) as u8, 255])
            });
            image::DynamicImage::ImageRgba8(img)
                .to_rgb8()
                .save_with_format(&p, image::ImageFormat::Jpeg)
                .unwrap();
            let meta = fs::metadata(&p).unwrap();
            PhotoItem {
                key: p.to_string_lossy().to_string(),
                source: PhotoSource::Disk(p.clone()),
                filename: name.to_string(),
                folder_key: photo_dir.to_string_lossy().to_string(),
                folder_name: "photos".to_string(),
                file_size: meta.len(),
                modified_secs: 1_700_000_000,
                format_label: "JPG".to_string(),
                dimensions: Some((120, 80)),
            }
        };

        let p_new = make_photo("new_write.jpg", 200);
        let p_flat = make_photo("legacy_flat.jpg", 40);
        let desc_new = PhotoDescriptor::from_item(&p_new);
        let desc_flat = PhotoDescriptor::from_item(&p_flat);

        let cfg = CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir.clone()),
            thumb_max_edge: 320,
            preview_max_edge: 1024,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        };

        // 2. Cache key stays identical before and after sharding.
        let key_before_thumb = compute_cache_key(&desc_flat, ImageTier::Thumbnail, 320);
        let key_before_prev = compute_cache_key(&desc_flat, ImageTier::Preview, 1024);
        assert_eq!(key_before_thumb.len(), 32);
        assert_eq!(key_before_prev.len(), 32);

        // 3. New writes ALWAYS land in the hash-sharded path for both thumbs & previews.
        let dc = DiskCache::new(cfg.clone());
        let art_t = dc
            .load_or_generate(&desc_new, ImageTier::Thumbnail, 0, true)
            .unwrap();
        assert!(!art_t.was_disk_hit);
        let art_p = dc
            .load_or_generate(&desc_new, ImageTier::Preview, 0, true)
            .unwrap();
        assert!(!art_p.was_disk_hit);

        let new_thumb_hash = compute_cache_key(&desc_new, ImageTier::Thumbnail, 320);
        let new_prev_hash = compute_cache_key(&desc_new, ImageTier::Preview, 1024);
        let expected_sharded_t = sharded_artifact_path(&cache_dir, "thumbs", &new_thumb_hash);
        let expected_sharded_p = sharded_artifact_path(&cache_dir, "previews", &new_prev_hash);
        assert!(expected_sharded_t.is_file());
        assert!(expected_sharded_p.is_file());
        assert!(!legacy_flat_artifact_path(&cache_dir, "thumbs", &new_thumb_hash).exists());
        assert!(!legacy_flat_artifact_path(&cache_dir, "previews", &new_prev_hash).exists());
        {
            let idx = dc.index.read().unwrap();
            assert_eq!(
                idx.entries.get(&new_thumb_hash).unwrap().rel_path,
                sharded_rel_path("thumbs", &new_thumb_hash)
            );
            assert_eq!(
                idx.entries.get(&new_prev_hash).unwrap().rel_path,
                sharded_rel_path("previews", &new_prev_hash)
            );
        }

        // 4. Seed a legacy flat thumbnail & preview directly on disk, open a fresh DiskCache,
        //    and verify dual-layout lookup serves BOTH from disk with ZERO source decodes.
        let flat_t_path = legacy_flat_artifact_path(&cache_dir, "thumbs", &key_before_thumb);
        let flat_p_path = legacy_flat_artifact_path(&cache_dir, "previews", &key_before_prev);
        fs::create_dir_all(cache_dir.join("thumbs")).unwrap();
        fs::create_dir_all(cache_dir.join("previews")).unwrap();
        fs::copy(&expected_sharded_t, &flat_t_path).unwrap();
        fs::copy(&expected_sharded_p, &flat_p_path).unwrap();

        let dc2 = DiskCache::new(cfg.clone());
        assert_eq!(dc2.migration_status().state, CacheLayoutMigrationState::NotStarted);
        assert_eq!(dc2.migration_status().remaining_files, 2);
        assert!(dc2.has_cached_artifact(&desc_flat, ImageTier::Thumbnail));
        assert!(dc2.has_cached_artifact(&desc_flat, ImageTier::Preview));
        assert_eq!(
            resolve_existing_artifact_path(&cache_dir, "thumbs", &key_before_thumb),
            Some(flat_t_path.clone())
        );
        let hit_t = dc2
            .load_or_generate(&desc_flat, ImageTier::Thumbnail, 0, true)
            .unwrap();
        let hit_p = dc2
            .load_or_generate(&desc_flat, ImageTier::Preview, 0, true)
            .unwrap();
        assert!(hit_t.was_disk_hit);
        assert!(hit_p.was_disk_hit);
        assert_eq!(dc2.source_decodes.load(Ordering::Relaxed), 0);

        // 5. Sharded lookup takes priority when BOTH sharded and flat exist.
        let sharded_flat_t = sharded_artifact_path(&cache_dir, "thumbs", &key_before_thumb);
        fs::create_dir_all(sharded_flat_t.parent().unwrap()).unwrap();
        fs::copy(&expected_sharded_t, &sharded_flat_t).unwrap();
        assert_eq!(
            resolve_existing_artifact_path(&cache_dir, "thumbs", &key_before_thumb),
            Some(sharded_flat_t.clone())
        );

        // 6. Targeted invalidation cleans BOTH sharded and legacy flat paths.
        let removed = dc2.invalidate_photos(&[&p_flat]);
        assert!(removed >= 3); // sharded thumb + flat thumb + flat preview
        assert!(!sharded_flat_t.exists());
        assert!(!flat_t_path.exists());
        assert!(!flat_p_path.exists());
        assert_eq!(
            compute_cache_key(&desc_flat, ImageTier::Thumbnail, 320),
            key_before_thumb
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn migration_handles_interrupt_resume_duplicates_corrupt_missing_separate_dirs_and_size_accounting()
    {
        let root = std::env::temp_dir().join(format!(
            "piccraft_sharded_mig_rules_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let cache_dir = root.join("cache");
        let thumbs_dir = cache_dir.join("thumbs");
        let previews_dir = cache_dir.join("previews");
        fs::create_dir_all(&thumbs_dir).unwrap();
        fs::create_dir_all(&previews_dir).unwrap();

        // Produce one real small JPEG payload for valid test artifacts.
        let sample_img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(32, 24, |x, y| {
            image::Rgba([(x * 5) as u8, (y * 7) as u8, 160, 255])
        }));
        let mut valid_jpg_bytes = Vec::new();
        {
            let rgb = sample_img.to_rgb8();
            let mut enc = JpegEncoder::new_with_quality(&mut valid_jpg_bytes, 80);
            enc.encode(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
        }
        let mut valid_jpg_bytes_alt = Vec::new();
        {
            let rgb = image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(40, 24, |_, _| {
                image::Rgba([25, 180, 90, 255])
            }))
            .to_rgb8();
            let mut enc = JpegEncoder::new_with_quality(&mut valid_jpg_bytes_alt, 82);
            enc.encode(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
        }

        // Seed 200 valid flat thumbnails + 20 valid flat previews across distinct shards.
        let mut idx = DiskCacheIndex {
            version: 4,
            layout_version: CACHE_LAYOUT_VERSION_FLAT,
            layout_migration_state: CacheLayoutMigrationState::NotStarted,
            entries: HashMap::new(),
            unreadable_files: HashMap::new(),
            preview_last_used: HashMap::new(),
        };
        let mut thumb_hashes = Vec::new();
        for i in 0..200u32 {
            let h = format!("{:02x}{:030x}", (i % 256) as u8, i + 1);
            fs::write(thumbs_dir.join(format!("{}.jpg", h)), &valid_jpg_bytes).unwrap();
            idx.entries.insert(
                h.clone(),
                DiskCacheEntry {
                    source_id: format!("d:/p/t_{}.jpg", i),
                    file_size: 1000,
                    modified_secs: 10,
                    tier: "thumb".into(),
                    max_edge: 320,
                    rel_path: format!("thumbs/{}.jpg", h),
                    original_dims: Some((400, 300)),
                    cached_dims: (32, 24),
                    embedded_keywords: Vec::new(),
                    embedded_scanned: true,
                    imported_people: Vec::new(),
                    people_sources: Vec::new(),
                    people_scanned: true,
                    taken: None,
                    taken_scanned: true,
                    details: None,
                    details_scanned: false,
                    reread: false,
                    colors_checked: true,
                },
            );
            thumb_hashes.push(h);
        }
        let mut preview_hashes = Vec::new();
        for i in 0..20u32 {
            let h = format!("{:02x}f0{:028x}", ((i * 7) % 256) as u8, i + 1000);
            fs::write(previews_dir.join(format!("{}.jpg", h)), &valid_jpg_bytes).unwrap();
            idx.entries.insert(
                h.clone(),
                DiskCacheEntry {
                    source_id: format!("d:/p/p_{}.jpg", i),
                    file_size: 2000,
                    modified_secs: 20,
                    tier: "preview".into(),
                    max_edge: 2048,
                    rel_path: format!("previews/{}.jpg", h),
                    original_dims: Some((2000, 1500)),
                    cached_dims: (32, 24),
                    embedded_keywords: Vec::new(),
                    embedded_scanned: true,
                    imported_people: Vec::new(),
                    people_sources: Vec::new(),
                    people_scanned: true,
                    taken: None,
                    taken_scanned: true,
                    details: None,
                    details_scanned: false,
                    reread: false,
                    colors_checked: true,
                },
            );
            preview_hashes.push(h);
        }

        // Edge case A: Valid sharded destination ALREADY exists -> must NOT overwrite valid dest;
        // must remove redundant flat duplicate cleanly.
        let dup_hash = "ab000000000000000000000000000001";
        let dup_flat = legacy_flat_artifact_path(&cache_dir, "thumbs", dup_hash);
        let dup_sharded = sharded_artifact_path(&cache_dir, "thumbs", dup_hash);
        fs::create_dir_all(dup_sharded.parent().unwrap()).unwrap();
        fs::write(&dup_sharded, &valid_jpg_bytes_alt).unwrap();
        fs::write(&dup_flat, &valid_jpg_bytes).unwrap();

        // Edge case B: Corrupt (0-byte) sharded destination + valid flat source -> replace safely.
        let corrupt_dest_hash = "cd000000000000000000000000000002";
        let cd_flat = legacy_flat_artifact_path(&cache_dir, "thumbs", corrupt_dest_hash);
        let cd_sharded = sharded_artifact_path(&cache_dir, "thumbs", corrupt_dest_hash);
        fs::create_dir_all(cd_sharded.parent().unwrap()).unwrap();
        fs::write(&cd_sharded, b"").unwrap();
        fs::write(&cd_flat, &valid_jpg_bytes).unwrap();

        // Edge case C: Corrupt 0-byte flat file & non-JPEG garbage flat file -> remove safely.
        let zero_flat = legacy_flat_artifact_path(&cache_dir, "thumbs", "ef000000000000000000000000000003");
        let garbage_flat = legacy_flat_artifact_path(&cache_dir, "previews", "12000000000000000000000000000004");
        fs::write(&zero_flat, b"").unwrap();
        fs::write(&garbage_flat, b"NOT_A_VALID_JPEG_STREAM").unwrap();

        // Edge case D: Index entry whose file is completely missing on disk -> migration handles gracefully.
        idx.entries.insert(
            "99000000000000000000000000000005".into(),
            DiskCacheEntry {
                source_id: "d:/p/missing.jpg".into(),
                file_size: 100,
                modified_secs: 1,
                tier: "thumb".into(),
                max_edge: 320,
                rel_path: "thumbs/99000000000000000000000000000005.jpg".into(),
                original_dims: None,
                cached_dims: (32, 24),
                embedded_keywords: Vec::new(),
                embedded_scanned: true,
                imported_people: Vec::new(),
                people_sources: Vec::new(),
                people_scanned: true,
                taken: None,
                taken_scanned: true,
                details: None,
                details_scanned: false,
                reread: false,
                colors_checked: true,
            },
        );
        fs::write(
            cache_dir.join("library-index.json"),
            serde_json::to_string(&idx).unwrap(),
        )
        .unwrap();

        let cfg = CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir.clone()),
            thumb_max_edge: 320,
            preview_max_edge: 2048,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        };

        // 1. First launch detects NotStarted with all 224 legacy flat files counted & accurate disk_bytes.
        let dc1 = DiskCache::new(cfg.clone());
        assert_eq!(dc1.migration_status().state, CacheLayoutMigrationState::NotStarted);
        assert_eq!(dc1.migration_status().remaining_files, 224);
        assert_eq!(
            dc1.persistent_disk_bytes().unwrap(),
            measure_owned_disk_cache_bytes(&cache_dir)
        );

        // 2. Interrupt migration mid-way after the first progress batch (>= 64 files).
        let cancel = AtomicBool::new(false);
        let interrupt_cb = |st: &CacheMigrationStatus| {
            if st.processed_files >= 64 {
                cancel.store(true, Ordering::Release);
            }
        };
        let mid = dc1.run_layout_migration(&cancel, None, false, Some(&interrupt_cb));
        assert_eq!(mid.state, CacheLayoutMigrationState::Interrupted);
        assert!(mid.processed_files >= 64);
        assert!(mid.remaining_files > 0);
        assert_eq!(
            dc1.persistent_disk_bytes().unwrap(),
            measure_owned_disk_cache_bytes(&cache_dir)
        );

        // 3. Simulate app restart: fresh DiskCache detects Previously Interrupted and resumes!
        drop(dc1);
        let dc2 = DiskCache::new(cfg.clone());
        assert_eq!(
            dc2.migration_status().state,
            CacheLayoutMigrationState::Interrupted
        );
        assert_eq!(dc2.migration_status().remaining_files, mid.remaining_files);
        assert_eq!(
            dc2.persistent_disk_bytes().unwrap(),
            measure_owned_disk_cache_bytes(&cache_dir)
        );

        let no_cancel = AtomicBool::new(false);
        let done = dc2.run_layout_migration(&no_cancel, None, false, None);
        assert_eq!(done.state, CacheLayoutMigrationState::Complete);
        assert_eq!(done.layout_version, CACHE_LAYOUT_VERSION_SHARDED);
        assert_eq!(done.remaining_files, 0);
        assert_eq!(done.failed_files, 0);
        assert_eq!(done.duplicates_resolved, 1);
        assert_eq!(done.corrupt_removed, 2);

        // Verify valid sharded destination was NOT overwritten by the flat duplicate!
        assert!(!dup_flat.exists());
        assert_eq!(fs::read(&dup_sharded).unwrap(), valid_jpg_bytes_alt);
        // Verify corrupt sharded destination was atomically replaced with valid flat source!
        assert!(!cd_flat.exists());
        assert_eq!(fs::read(&cd_sharded).unwrap(), valid_jpg_bytes);
        // Verify corrupt flat files were removed safely rather than moved!
        assert!(!zero_flat.exists());
        assert!(!garbage_flat.exists());
        // Verify all 200 thumbs & 20 previews now live in their separate sharded dirs!
        for h in &thumb_hashes {
            assert!(sharded_artifact_path(&cache_dir, "thumbs", h).is_file());
            assert!(!legacy_flat_artifact_path(&cache_dir, "thumbs", h).exists());
        }
        for h in &preview_hashes {
            assert!(sharded_artifact_path(&cache_dir, "previews", h).is_file());
            assert!(!legacy_flat_artifact_path(&cache_dir, "previews", h).exists());
        }
        // Verify exact disk-byte accounting across the completed sharded cache + index!
        assert_eq!(
            dc2.persistent_disk_bytes().unwrap(),
            measure_owned_disk_cache_bytes(&cache_dir)
        );
        // Verify zero image decodes occurred during migration!
        assert_eq!(dc2.source_decodes.load(Ordering::Relaxed), 0);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn large_cache_20000_files_non_blocking_startup_interrupt_resume_and_zero_regeneration() {
        let root = std::env::temp_dir().join(format!(
            "piccraft_large_20k_mig_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let cache_dir = root.join("cache");
        let thumbs_dir = cache_dir.join("thumbs");
        let previews_dir = cache_dir.join("previews");
        let photo_dir = root.join("photos");
        fs::create_dir_all(&thumbs_dir).unwrap();
        fs::create_dir_all(&previews_dir).unwrap();
        fs::create_dir_all(&photo_dir).unwrap();

        // Create 2 real photos so we can verify browsing/decoding works before, during, and after
        // migration with ZERO source decodes.
        let make_real_photo = |name: &str| {
            let p = photo_dir.join(name);
            let img = image::RgbaImage::from_fn(48, 32, |x, y| {
                image::Rgba([(x * 4) as u8, (y * 6) as u8, 130, 255])
            });
            image::DynamicImage::ImageRgba8(img)
                .to_rgb8()
                .save_with_format(&p, image::ImageFormat::Jpeg)
                .unwrap();
            let meta = fs::metadata(&p).unwrap();
            PhotoItem {
                key: p.to_string_lossy().to_string(),
                source: PhotoSource::Disk(p.clone()),
                filename: name.to_string(),
                folder_key: photo_dir.to_string_lossy().to_string(),
                folder_name: "photos".to_string(),
                file_size: meta.len(),
                modified_secs: 1_700_000_123,
                format_label: "JPG".to_string(),
                dimensions: Some((48, 32)),
            }
        };
        let real_a = make_real_photo("browse_a.jpg");
        let real_b = make_real_photo("browse_b.jpg");
        let desc_a = PhotoDescriptor::from_item(&real_a);
        let desc_b = PhotoDescriptor::from_item(&real_b);
        let real_jpg_bytes = fs::read(photo_dir.join("browse_a.jpg")).unwrap();

        let hash_a = compute_cache_key(&desc_a, ImageTier::Thumbnail, 320);
        let hash_b = compute_cache_key(&desc_b, ImageTier::Thumbnail, 320);
        fs::write(thumbs_dir.join(format!("{}.jpg", hash_a)), &real_jpg_bytes).unwrap();
        fs::write(thumbs_dir.join(format!("{}.jpg", hash_b)), &real_jpg_bytes).unwrap();

        // Populate 20,000 total legacy flat cache files (19,800 thumbs + 200 previews) spanning
        // all 256 hex shards `00..ff`!
        const TOTAL_THUMBS: usize = 19_800;
        const TOTAL_PREVIEWS: usize = 200;
        let tiny_valid_jpeg: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0xFF, 0xD9];
        for i in 0..(TOTAL_THUMBS - 2) {
            let h = format!("{:02x}{:030x}", (i % 256) as u8, i + 10);
            fs::write(thumbs_dir.join(format!("{}.jpg", h)), tiny_valid_jpeg).unwrap();
        }
        for i in 0..TOTAL_PREVIEWS {
            let h = format!("{:02x}ee{:028x}", ((i * 5) % 256) as u8, i + 100_000);
            fs::write(previews_dir.join(format!("{}.jpg", h)), tiny_valid_jpeg).unwrap();
        }

        let cfg = CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(cache_dir.clone()),
            thumb_max_edge: 320,
            preview_max_edge: 2048,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        };

        // 1. Non-blocking deferred startup on a 20,000-file flat cache returns in < 50 ms!
        let t_deferred = Instant::now();
        let dc = DiskCache::new_deferred(cfg.clone(), Arc::new(ContentionMetrics::default()));
        let deferred_ms = t_deferred.elapsed().as_secs_f64() * 1000.0;
        assert!(
            deferred_ms < 50.0,
            "Deferred startup must never block UI thread (took {:.2} ms)",
            deferred_ms
        );

        let t_init = Instant::now();
        assert!(dc.run_deferred_init());
        let init_ms = t_init.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(dc.migration_status().state, CacheLayoutMigrationState::NotStarted);
        assert_eq!(dc.migration_status().remaining_files, TOTAL_THUMBS + TOTAL_PREVIEWS);

        // 2. Existing flat thumbnails are immediately usable BEFORE migration (0 source decodes).
        let before_a = dc.load_or_generate(&desc_a, ImageTier::Thumbnail, 0, true).unwrap();
        assert!(before_a.was_disk_hit);
        assert_eq!(dc.source_decodes.load(Ordering::Relaxed), 0);

        // 3. Interrupt mid-migration after ~5,000 files, confirm browsing works across mixed layout!
        let cancel = AtomicBool::new(false);
        let t_p1 = Instant::now();
        let mid = dc.run_layout_migration(
            &cancel,
            None,
            false,
            Some(&|st| {
                if st.processed_files >= 5_000 {
                    cancel.store(true, Ordering::Release);
                }
            }),
        );
        let p1_ms = t_p1.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(mid.state, CacheLayoutMigrationState::Interrupted);
        assert!(mid.processed_files >= 5_000);
        assert!(mid.remaining_files > 0);
        let mid_b = dc.load_or_generate(&desc_b, ImageTier::Thumbnail, 0, true).unwrap();
        assert!(mid_b.was_disk_hit);
        assert_eq!(dc.source_decodes.load(Ordering::Relaxed), 0);

        // 4. Restart a fresh DiskCache instance, confirm it detects Interrupted, and resume to 100%!
        drop(dc);
        let dc_resumed = DiskCache::new(cfg);
        assert_eq!(
            dc_resumed.migration_status().state,
            CacheLayoutMigrationState::Interrupted
        );
        let no_cancel = AtomicBool::new(false);
        let t_p2 = Instant::now();
        let final_st = dc_resumed.run_layout_migration(&no_cancel, None, false, None);
        let p2_ms = t_p2.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(final_st.state, CacheLayoutMigrationState::Complete);
        assert_eq!(final_st.layout_version, CACHE_LAYOUT_VERSION_SHARDED);
        assert_eq!(final_st.remaining_files, 0);
        assert_eq!(final_st.failed_files, 0);
        assert_eq!(final_st.moved_files, TOTAL_THUMBS + TOTAL_PREVIEWS);

        // Confirm <= 256 top-level shard dirs and 0 remaining legacy flat `.jpg` files.
        let mut top_dirs = 0usize;
        let mut flat_left = 0usize;
        for entry in fs::read_dir(&thumbs_dir).unwrap().flatten() {
            let ft = entry.file_type().unwrap();
            if ft.is_dir() {
                top_dirs += 1;
            } else if ft.is_file() {
                flat_left += 1;
            }
        }
        assert!(top_dirs <= 256 && top_dirs == 256);
        assert_eq!(flat_left, 0);

        // Confirm thumbnails remain usable after migration with ZERO source decodes!
        let after_a = dc_resumed
            .load_or_generate(&desc_a, ImageTier::Thumbnail, 0, true)
            .unwrap();
        let after_b = dc_resumed
            .load_or_generate(&desc_b, ImageTier::Thumbnail, 0, true)
            .unwrap();
        assert!(after_a.was_disk_hit);
        assert!(after_b.was_disk_hit);
        assert_eq!(dc_resumed.source_decodes.load(Ordering::Relaxed), 0);
        assert_eq!(
            dc_resumed.persistent_disk_bytes().unwrap(),
            measure_owned_disk_cache_bytes(&cache_dir)
        );

        println!(
            "[20K SHARD MIGRATION] deferred_open={:.2}ms | async_init={:.1}ms | part1(5k)={:.1}ms | part2(15k)={:.1}ms | shards={} | source_decodes=0",
            deferred_ms, init_ms, p1_ms, p2_ms, top_dirs
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn known_failures_show_only_their_cause() {
        let root = temp_test_dir("empty_file");
        let path = root.join("empty.jpg");
        fs::write(&path, b"").unwrap();
        let photo = PhotoDescriptor {
            key: path.to_string_lossy().to_string(),
            folder_key: root.to_string_lossy().to_string(),
            source: PhotoSource::Disk(path),
            file_size: 0,
            modified_secs: 1,
        };
        let cache = DiskCache::new(CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(root.join("cache")),
            thumb_max_edge: 320,
            preview_max_edge: 2048,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        });
        for tier in [ImageTier::Thumbnail, ImageTier::Preview, ImageTier::Original] {
            match cache.load_or_generate(&photo, tier, 0, true) {
                Err(e) => assert_eq!(e.message(), EMPTY_FILE_REASON),
                Ok(_) => panic!("an empty file cannot decode"),
            }
        }
        let _ = fs::remove_dir_all(&root);

        let mk = |file_size, reason: &str| UnreadableFileRecord {
            path: "x".into(),
            file_size,
            modified_secs: 1,
            reason: reason.into(),
            attempts: 2,
            last_attempt_secs: 0,
        };
        // Records saved by earlier versions are shortened too.
        let old = "Unsupported or corrupt image: Not enough bytes, expected 2 but found 0";
        assert_eq!(mk(0, old).display_reason(), EMPTY_FILE_REASON);
        assert_eq!(
            mk(9, "Image too large to decode safely (exceeds the 512 MB memory limit): Memory limit exceeded")
                .display_reason(),
            "Image too large to decode safely (exceeds the 512 MB memory limit)"
        );
        assert!(mk(9, old).display_reason().ends_with("2 attempts"));
        assert!(!mk(0, "Unable to open file: denied").is_empty_file());
    }

    #[test]
    fn the_memory_for_one_picture_depends_on_the_computer() {
        const GB: u64 = 1024 * 1024 * 1024;
        assert_eq!(budget_for(None), MAX_SAFE_DECODE_BYTES);
        assert_eq!(budget_for(Some(2 * GB)), MAX_SAFE_DECODE_BYTES);
        assert_eq!(budget_for(Some(16 * GB)), 2 * GB);
        assert_eq!(budget_for(Some(512 * GB)), 4 * GB);
        assert!(crate::platform::total_memory_bytes().is_some_and(|m| m > GB), "the computer's memory is found");
    }

    #[test]
    fn a_picture_over_the_memory_limit_says_so_and_others_are_reduced_for_the_screen() {
        let root = std::env::temp_dir().join(format!("piccraft_large_{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("scan.tif");
        DynamicImage::ImageRgb16(image::ImageBuffer::new(600, 400)).save(&path).unwrap();
        let mut cfg = CacheConfig::in_memory_only(1600);
        assert!(decode_source_safely(&path, &cfg, 0).is_ok());
        cfg.max_decode_bytes = 1_000_000; // It unpacks to 1.44 MB.
        for result in [
            decode_source_safely(&path, &cfg, 0).map(|_| ()),
            decode_source_with_keywords(&path, &cfg, 0).map(|_| ()),
        ] {
            let Err(DecodeError::TooLarge(reason)) = result else { panic!("expected TooLarge") };
            assert_eq!(failure_label(&reason), "Too large to preview");
        }
        let _ = fs::remove_dir_all(&root);

        let tall = fit_for_screen(DynamicImage::new_rgb8(100, 4000), 1000);
        assert_eq!((tall.width(), tall.height()), (25, 1000));
        let same = fit_for_screen(DynamicImage::new_rgb8(100, 1000), 1000);
        assert_eq!((same.width(), same.height()), (100, 1000));
    }

    /// Manual check on real pictures: list their paths in PICCRAFT_LARGE_PICTURES, one to a line.
    #[test]
    #[ignore]
    fn large_pictures_get_thumbnails() {
        for path in std::env::var("PICCRAFT_LARGE_PICTURES").unwrap().lines().filter(|l| !l.is_empty()) {
            let started = std::time::Instant::now();
            let cfg = CacheConfig::in_memory_only(2048);
            let result = decode_source_with_keywords(Path::new(path), &cfg, 0)
                .map(|(img, dims, ..)| (dims, img.thumbnail(320, 320).width()));
            println!("{:?} in {:.1} s", result.map_err(|e| e.message().to_string()), started.elapsed().as_secs_f32());
        }
    }

    #[test]
    fn a_damaged_heic_photo_named_jpg_is_called_heic() {
        crate::heic::register();
        let root = std::env::temp_dir().join(format!("piccraft_heic_{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        for (name, bytes, label) in [
            ("a.jpg", &b"\0\0\0\x18ftypheic\0\0\0\0mif1heic"[..], "Can't read this HEIC photo"),
            ("b.jpg", &b"these are words, not a picture"[..], "Damaged or unsupported file"),
        ] {
            let path = root.join(name);
            fs::write(&path, bytes).unwrap();
            let cfg = CacheConfig::in_memory_only(1600);
            for err in [
                decode_source_safely(&path, &cfg, 0).err().unwrap(),
                decode_source_with_keywords(&path, &cfg, 0).err().unwrap(),
            ] {
                let got = failure_label(err.message());
                assert!(got == label || (name == "b.jpg" && got == "Not a supported picture"), "{name}: {}", err.message());
            }
        }
        let _ = fs::remove_dir_all(&root);
    }

    /// As a phone held upright saves it: the file says to turn the picture, and so does the camera.
    #[test]
    fn a_heic_photo_is_turned_once_and_keeps_its_details() {
        crate::heic::register();
        let root = std::env::temp_dir().join(format!("piccraft_heic_ok_{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        // The second is a HEIC photo that a program named JPG.
        for name in ["IMG_1.HEIC", "IMG_2.jpg"] {
            let path = root.join(name);
            fs::write(&path, crate::heic::sample::photo()).unwrap();
            assert!(crate::scanner::is_supported_image(&path));
            let cfg = CacheConfig::in_memory_only(1600);
            let upright = |img: &DynamicImage| {
                let rgb = img.to_rgb8();
                rgb.dimensions() == (48, 64) && rgb.get_pixel(24, 10)[0] > 180 && rgb.get_pixel(24, 54)[0] < 60
            };
            let (img, dims) = decode_source_safely(&path, &cfg, 0).ok().unwrap();
            assert!(upright(&img) && dims == (48, 64));
            let (img, dims, _, _, _, taken) = decode_source_with_keywords(&path, &cfg, 0).ok().unwrap();
            assert!(upright(&img) && dims == (48, 64));
            assert_eq!(taken.as_deref(), Some("2025-07-01 18:30"));
            assert_eq!(crate::photo_details::read_stored(&path).unwrap().model.as_deref(), Some("iPhone 15"));

            let out = decode_original_for_export(&path, 0, &Default::default()).ok().unwrap();
            assert!(upright(&out.image) && out.format.is_none());
            assert_eq!(out.icc_profile, Some(crate::heic::sample::profile()));
            assert!(out.exif.is_some());
            assert!(!crate::saved_edits::saves_in_place(&path), "the HEIC file is never changed");
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn failures_under_the_old_limits_are_tried_again() {
        let mk = |reason: &str| UnreadableFileRecord {
            path: "x".into(),
            file_size: 1,
            modified_secs: 1,
            reason: reason.into(),
            attempts: 1,
            last_attempt_secs: 0,
        };
        assert!(mk("Image too large to decode safely (6472x22888, 148.1 MP)").deserves_another_try());
        assert!(!mk("Too large to preview (90000x90000, 8100.0 MP)").deserves_another_try());
        assert!(!mk(HEIC_REASON).deserves_another_try());
        assert!(mk(OLD_HEIC_REASON).deserves_another_try());
        assert!(!mk(EMPTY_FILE_REASON).deserves_another_try());
    }

    #[test]
    fn memory_limit_failures_count_as_too_large_not_corrupt() {
        use image::error::{LimitError, LimitErrorKind};
        let limit = image::ImageError::Limits(LimitError::from_kind(LimitErrorKind::InsufficientMemory));
        let cfg = CacheConfig::in_memory_only(1600);
        match classify_decode_error(limit, &cfg) {
            DecodeError::TooLarge(msg) => {
                assert!(is_too_large_reason(&msg));
                assert_eq!(failure_label(&format!("{PREVIOUSLY_FAILED}{msg}")), "Too large to preview");
            }
            other => panic!("expected TooLarge, got {:?}", other.message()),
        }
        let corrupt = image::ImageError::Unsupported(
            image::error::UnsupportedError::from_format_and_kind(
                image::error::ImageFormatHint::Unknown,
                image::error::UnsupportedErrorKind::Format(image::error::ImageFormatHint::Unknown),
            ),
        );
        assert!(matches!(classify_decode_error(corrupt, &cfg), DecodeError::UnsupportedOrCorrupt(_)));

        let mk = |reason: &str| UnreadableFileRecord {
            path: "x".into(),
            file_size: 1,
            modified_secs: 1,
            reason: reason.into(),
            attempts: 1,
            last_attempt_secs: 0,
        };
        assert!(mk("Image too large to decode safely (9000x9000, 81.0 MP)").is_too_large());
        assert!(!mk("Corrupt or unsupported image: bad header").is_too_large());
    }

    #[test]
    fn preview_trim_removes_least_recently_viewed_first_and_spares_protected() {
        let mk = |k: &str, bytes: u64, last: i64| PreviewTrimCandidate {
            key: k.into(),
            rel_path: format!("previews/aa/{k}.jpg"),
            bytes,
            last_used: last,
        };
        let c = vec![mk("old", 400, 10), mk("mid", 400, 20), mk("new", 400, 30), mk("open", 400, 1)];
        let none = HashSet::new();
        // Within the limit: nothing happens (and 0 means unlimited).
        assert!(plan_preview_trim(&c, 1600, &none).is_empty());
        assert!(plan_preview_trim(&c, 0, &none).is_empty());
        // Over the limit: trim to 80% of 1200 = 960, oldest first.
        let out = plan_preview_trim(&c, 1200, &none);
        let keys: Vec<&str> = out.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, vec!["open", "old"]);
        // A protected preview stays even though it is the oldest.
        let mut protect = HashSet::new();
        protect.insert("open".to_string());
        let keys: Vec<String> = plan_preview_trim(&c, 1200, &protect).into_iter().map(|(k, _)| k).collect();
        assert_eq!(keys, vec!["old".to_string(), "mid".to_string()]);
    }

    #[test]
    fn trim_previews_keeps_thumbnails_and_removes_the_least_recently_viewed_previews() {
        let root = std::env::temp_dir().join(format!("piccraft_trim_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("thumbs/aa")).unwrap();
        fs::create_dir_all(root.join("previews/bb")).unwrap();
        let mk = |rel: &str, tier: &str| DiskCacheEntry {
            source_id: format!("/lib/{rel}"),
            file_size: 1,
            modified_secs: 1,
            tier: tier.into(),
            max_edge: 1024,
            rel_path: rel.into(),
            original_dims: None,
            cached_dims: (10, 10),
            embedded_keywords: Vec::new(),
            embedded_scanned: false,
            imported_people: Vec::new(),
            people_sources: Vec::new(),
            people_scanned: false,
            taken: None,
            taken_scanned: false,
            details: None,
            details_scanned: false,
            reread: false,
            colors_checked: true,
        };
        let mut idx = DiskCacheIndex::default();
        for (key, rel, tier, last) in [
            ("t1", "thumbs/aa/t1.jpg", "thumb", 0i64),
            ("p_old", "previews/bb/p_old.jpg", "preview", 100),
            ("p_mid", "previews/bb/p_mid.jpg", "preview", 200),
            ("p_new", "previews/bb/p_new.jpg", "preview", 300),
        ] {
            fs::write(root.join(rel), vec![0u8; 1000]).unwrap();
            idx.entries.insert(key.into(), mk(rel, tier));
            if tier == "preview" {
                idx.preview_last_used.insert(key.into(), last);
            }
        }
        fs::write(root.join("library-index.json"), serde_json::to_string(&idx).unwrap()).unwrap();

        let dc = DiskCache::new(CacheConfig {
            camera_previews: Default::default(),
            original: false,
            own_colors: false,
            cache_dir: Some(root.clone()),
            thumb_max_edge: 320,
            preview_max_edge: 1024,
            max_source_pixels: MAX_SAFE_IMAGE_PIXELS,
            max_decode_bytes: MAX_SAFE_DECODE_BYTES,
        });
        // Opening the oldest preview just now makes it the newest, so a middle one goes first.
        dc.touch_preview("p_old");
        assert_eq!(dc.pending_preview_touches(), 1);
        // 3000 bytes of previews, limit 2500 -> trim to 2000: exactly one preview must go.
        let (removed, freed) = dc.trim_previews(2500, &HashSet::new());
        assert_eq!((removed, freed), (1, 1000));
        assert!(root.join("thumbs/aa/t1.jpg").is_file(), "thumbnails are never removed");
        assert!(!root.join("previews/bb/p_mid.jpg").exists());
        assert!(root.join("previews/bb/p_old.jpg").is_file());
        assert!(root.join("previews/bb/p_new.jpg").is_file());
        assert_eq!(dc.pending_preview_touches(), 0, "touches are committed before trimming");
        let _ = fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod raw_preview_tests {
    use super::*;

    // A little-endian TIFF with a linked IFD per camera JPEG, using the
    // JPEGInterchangeFormat offsets common in TIFF-based RAW containers.
    fn container(sizes: &[(u32, u32)]) -> Vec<u8> {
        let mut bytes = b"II*\0\x08\0\0\0".to_vec();
        let mut images = Vec::new();
        let base = 8 + sizes.len() * 30;
        for (i, &(w, h)) in sizes.iter().enumerate() {
            let mut jpg = Vec::new();
            image::codecs::jpeg::JpegEncoder::new(&mut jpg)
                .encode_image(&image::RgbImage::new(w, h)).unwrap();
            bytes.extend(2u16.to_le_bytes());
            for (tag, val) in [(513u16, base + images.len()), (514u16, jpg.len())] {
                bytes.extend(tag.to_le_bytes());
                bytes.extend(4u16.to_le_bytes());
                bytes.extend(1u32.to_le_bytes());
                bytes.extend((val as u32).to_le_bytes());
            }
            let next = if i + 1 == sizes.len() { 0 } else { 8 + 30 * (i + 1) };
            bytes.extend((next as u32).to_le_bytes());
            images.extend(jpg);
        }
        bytes.extend(images);
        bytes
    }

    #[test]
    fn unsupported_nikon_sensor_uses_camera_geometry_even_when_embedded_is_off() {
        let err = craft_raw::RawError::Unsupported("Nikon High Efficiency NEF".into());
        assert!(nef_preview_only(Path::new("photo.NEF"), Some(&err)));
        assert!(!nef_preview_only(Path::new("photo.NEF"), None));
        assert!(!nef_preview_only(Path::new("photo.DNG"), Some(&err)));
        let bytes = container(&[(640, 424), (1200, 800)]);
        let meta = crate::embedded_keywords::extract_embedded_metadata_from_bytes(&bytes);
        assert_eq!(camera_preview_dims(&bytes, &meta), Some((1200, 800)));
    }

    #[test]
    fn grid_uses_covering_preview_and_viewer_uses_largest() {
        let bytes = container(&[(160, 100), (400, 250), (800, 500), (1200, 750)]);
        let mut cfg = CacheConfig::in_memory_only(640);
        for (edge, expected) in [(320, 400), (640, 1200), (0, 1200)] {
            cfg.preview_max_edge = edge;
            assert_eq!(embedded_raw_image(&bytes, &cfg).unwrap().width(), expected);
        }
        assert!(preview_sufficient((6048,4024), 0, Some((6048,4024))));
        assert!(!preview_sufficient((2048,1365), 0, Some((6048,4024))));
    }

    #[test]
    fn tiny_preview_does_not_claim_sensor_resolution_or_use_a_companion() {
        let cfg = CacheConfig::in_memory_only(2048);
        assert!(embedded_raw_image(b"corrupt", &cfg).is_none());
        assert!(!preview_sufficient((160,120), 2048, Some((6048,4024))));
        let folder = std::env::temp_dir().join(format!("piccraft-preview-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("tiny.NEF");
        fs::write(&path, container(&[(160, 120)])).unwrap();
        image::RgbImage::new(800, 600).save(folder.join("tiny.jpg")).unwrap();
        let prefs = crate::raw_settings::CameraPreviews::from_config(&crate::model::AppConfig {
            embedded_nef: true, ..Default::default()
        });
        let original = CacheConfig { preview_max_edge: 0, camera_previews: prefs, ..cfg };
        let (image, dims) = decode_source_safely(&path, &original, 0).unwrap();
        assert_eq!((image.width(), image.height()), (160,120));
        assert_eq!(dims, (160,120));
        assert!(!original.camera_previews.enabled(Path::new("test.dng")));
        fs::remove_file(path).unwrap();
        fs::remove_file(folder.join("tiny.jpg")).unwrap();
        fs::remove_dir(folder).unwrap();
    }

    /// Read only explicitly supplied sample files. Never enumerate a library or write caches.
    #[test]
    #[ignore = "set PICCRAFT_RAW_SAMPLES to a platform-separated list of sample paths"]
    fn inspect_raw_samples() {
        let paths = std::env::var_os("PICCRAFT_RAW_SAMPLES").unwrap();
        for path in std::env::split_paths(&paths) {
            let bytes = fs::read(&path).unwrap();
            let dimensions = |data: Vec<u8>| ImageReader::new(Cursor::new(data))
                .with_guessed_format().unwrap().into_dimensions().ok();
            println!("format={:?}, sensor crop={:?}, embedded grid={:?}, covering 2048={:?}, default={:?}",
                craft_raw::probe(&bytes), craft_raw::probe_info(&bytes).map(|i| i.developed_size()),
                craft_raw::embedded_preview_covering(&bytes, 320).and_then(dimensions),
                craft_raw::embedded_preview_covering(&bytes, 2048).and_then(dimensions),
                craft_raw::embedded_preview(&bytes).and_then(dimensions));
            for edge in [320, 2048, 0] {
                for embedded in [true, false] {
                    let mut cfg = CacheConfig::in_memory_only(2048);
                    cfg.camera_previews = crate::raw_settings::CameraPreviews::from_config(
                        &crate::model::AppConfig { use_embedded_raw_previews: embedded, ..Default::default() });
                    cfg.preview_max_edge = edge;
                    let (im, dims) = decode_source_safely(&path, &cfg, 0).unwrap();
                    let small = im.thumbnail(160, 160).into_luma8();
                    let mean = small.iter().map(|&v| u64::from(v)).sum::<u64>() / small.len() as u64;
                    if let (Some(out), 320) = (std::env::var_os("PICCRAFT_RAW_OUT"), edge) {
                        let name = path.file_stem().unwrap().to_string_lossy();
                        small.save(Path::new(&out).join(format!("{name}-{}.png", if embedded { "camera" } else { "sensor" }))).unwrap();
                    }
                    println!("edge={edge} embedded={embedded} decoded={}x{} original={dims:?} mean luma={mean}", im.width(), im.height());
                }
            }
        }
    }
}
