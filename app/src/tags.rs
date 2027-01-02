use crate::model::{
    canonical_folder_key, canonical_key_is_within, normalize_folder_key, PhotoItem, PhotoSource,
};
use serde::{Deserialize, Deserializer, Serialize};
use std::cell::{Cell, RefCell};
use std::time::{SystemTime, UNIX_EPOCH};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

pub const CURRENT_SIDECAR_VERSION: u32 = 1;
pub const CURRENT_TAG_REGISTRY_VERSION: u32 = 1;
pub const SIDECAR_FILENAME: &str = ".piccraft.json";
pub const TAG_REGISTRY_FILENAME: &str = "tags.json";

/// Returns the platform-native path for PicCraft's persistent keyword tag registry
/// (`ProjectDirs::data_local_dir()/tags.json`).
pub fn default_tag_registry_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("com", "PicCraft", "PicCraft")
        .map(|dirs| dirs.data_local_dir().join(TAG_REGISTRY_FILENAME))
}

/// Extracts the active trailing tag fragment being typed after the last `,` or `;`.
pub fn active_tag_fragment(raw: &str) -> &str {
    raw.rsplit([',', ';']).next().unwrap_or(raw).trim_start()
}

/// Replaces the active trailing tag fragment in `raw` with `chosen_tag`, preserving any
/// earlier comma/semicolon-separated tags cleanly.
pub fn replace_active_tag_fragment(raw: &str, chosen_tag: &str) -> String {
    if let Some(pos) = raw.rfind([',', ';']) {
        let prefix = raw[..pos].trim_end();
        if prefix.is_empty() {
            chosen_tag.to_string()
        } else {
            format!("{}, {}", prefix, chosen_tag)
        }
    } else {
        chosen_tag.to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagRegistryEntry {
    pub name: String,
    #[serde(default)]
    pub use_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagRegistryFile {
    #[serde(default = "default_tag_registry_version")]
    pub version: u32,
    #[serde(default)]
    pub tags: Vec<TagRegistryEntry>,
}

fn default_tag_registry_version() -> u32 {
    CURRENT_TAG_REGISTRY_VERSION
}

impl Default for TagRegistryFile {
    fn default() -> Self {
        Self {
            version: CURRENT_TAG_REGISTRY_VERSION,
            tags: Vec::new(),
        }
    }
}

/// Ranked autocomplete suggestion shown while typing into a tag input field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutocompleteSuggestion {
    pub display_name: String,
    pub canonical_key: String,
    pub photo_count: usize,
}


/// Normalizes a user-entered tag string by trimming outer whitespace and collapsing internal
/// runs of whitespace to single spaces. Returns `None` if nothing remains.
///
/// Invisible control characters are dropped: some programs end the keywords they write into photos
/// with a NUL, which made a second tag that looked the same as the first.
pub fn normalize_tag_text(raw: &str) -> Option<String> {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = true;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else if !ch.is_control() {
            out.push(ch);
            prev_space = false;
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Splits a lowercased string into alphanumeric tokens using whitespace, punctuation,
/// underscores, and hyphens (`!c.is_alphanumeric()`) as token boundaries.
pub fn split_search_tokens(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
}

/// Token-aware case-insensitive matcher for person names, tags, and keywords.
///
/// - When `exact_full == false` (default): matches when `needle_lower`'s tokens appear as a
///   contiguous sequence of whole tokens in `haystack_lower` (e.g. `andy` matches `andy`,
///   `andy smith`, `mary-andy`, `andy_01`, but NOT `randy`; `ann` does NOT match `joanne`;
///   `peter beens` matches the complete phrase `peter beens`).
/// - When `exact_full == true`: requires `haystack_lower`'s entire token sequence to equal
///   `needle_lower`'s tokens.
pub fn token_aware_matches(haystack_lower: &str, needle_lower: &str, exact_full: bool) -> bool {
    let mut needle_iter = split_search_tokens(needle_lower);
    let Some(first_needle) = needle_iter.next() else {
        let nt = needle_lower.trim();
        return !nt.is_empty() && haystack_lower.trim() == nt;
    };
    let rest_needle: Vec<&str> = needle_iter.collect();

    if exact_full {
        let mut h_iter = split_search_tokens(haystack_lower);
        if h_iter.next() != Some(first_needle) {
            return false;
        }
        for &n in &rest_needle {
            if h_iter.next() != Some(n) {
                return false;
            }
        }
        return h_iter.next().is_none();
    }

    // Fast path for single-token queries: zero heap allocations.
    if rest_needle.is_empty() {
        return split_search_tokens(haystack_lower).any(|tok| tok == first_needle);
    }

    let hay_tokens: Vec<&str> = split_search_tokens(haystack_lower).collect();
    let needle_len = 1 + rest_needle.len();
    if hay_tokens.len() < needle_len {
        return false;
    }
    hay_tokens
        .windows(needle_len)
        .any(|w| w[0] == first_needle && w[1..] == rest_needle[..])
}

/// Canonical case-insensitive key for tag comparison and deduplication.
pub fn canonical_tag_key(raw: &str) -> Option<String> {
    normalize_tag_text(raw).map(|s| s.to_lowercase())
}

/// Splits a comma/semicolon-separated tag input string into normalized, deduplicated tags
/// (preserving first-seen order and casing).
pub fn parse_tag_input(raw: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for part in raw.split([',', ';']) {
        if let Some(norm) = normalize_tag_text(part) {
            let key = norm.to_lowercase();
            if seen.insert(key) {
                out.push(norm);
            }
        }
    }
    out
}

fn default_sidecar_version() -> u32 {
    CURRENT_SIDECAR_VERSION
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero_u8(n: &u8) -> bool {
    *n == 0
}

/// Folder-level metadata inside `<folder>/.piccraft.json` (`STORAGE_DESIGN.md` §5.4).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FolderMetadata {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl FolderMetadata {
    pub fn is_empty(&self) -> bool {
        self.description.trim().is_empty() && self.extra.is_empty()
    }
}

/// Culling flag for a photo. Stored in the `.piccraft.json` sidecar (never in the image).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PhotoFlag {
    #[default]
    None,
    Picked,
    Rejected,
}

impl PhotoFlag {
    pub fn is_none(&self) -> bool {
        *self == PhotoFlag::None
    }
}

/// Highest star rating a photo can have.
pub const MAX_RATING: u8 = 5;

/// Which flag states the Library filter keeps.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FlagFilter {
    #[default]
    Any,
    Picked,
    Rejected,
    Unflagged,
    HideRejected,
}

impl FlagFilter {
    pub fn label(self) -> &'static str {
        match self {
            FlagFilter::Any => "Any flag",
            FlagFilter::Picked => "Picked",
            FlagFilter::Rejected => "Rejected",
            FlagFilter::Unflagged => "Unflagged",
            FlagFilter::HideRejected => "Hide rejected",
        }
    }
}

/// Library filter on star rating and pick/reject flag (session-only; never persisted).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MarksFilter {
    /// Keep photos rated at least this many stars (`0` = no rating requirement).
    pub min_rating: u8,
    /// With a rating chosen, keep only photos with exactly that many stars, not that many or more.
    /// With no rating chosen (`min_rating` 0) it means only photos that have no stars at all.
    pub exactly: bool,
    pub flag: FlagFilter,
}

impl MarksFilter {
    pub fn is_active(&self) -> bool {
        self.min_rating > 0 || self.exactly || self.flag != FlagFilter::Any
    }

    pub fn matches(&self, rating: u8, flag: PhotoFlag) -> bool {
        if self.exactly {
            // Exactly the chosen stars; with none chosen, only unrated photos.
            if rating != self.min_rating {
                return false;
            }
        } else if rating < self.min_rating {
            return false;
        }
        match self.flag {
            FlagFilter::Any => true,
            FlagFilter::Picked => flag == PhotoFlag::Picked,
            FlagFilter::Rejected => flag == PhotoFlag::Rejected,
            FlagFilter::Unflagged => flag == PhotoFlag::None,
            FlagFilter::HideRejected => flag != PhotoFlag::Rejected,
        }
    }

    /// Short description for the toolbar button, e.g. `3+ stars · Picked`.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.min_rating == 0 && self.exactly {
            parts.push("Unrated".to_string());
        }
        if self.min_rating > 0 {
            parts.push(if self.min_rating >= MAX_RATING {
                format!("{} stars", MAX_RATING)
            } else if self.exactly {
                format!("{} star{} only", self.min_rating, if self.min_rating == 1 { "" } else { "s" })
            } else {
                format!("{}+ stars", self.min_rating)
            });
        }
        if self.flag != FlagFilter::Any {
            parts.push(self.flag.label().to_string());
        }
        parts.join(" · ")
    }
}

/// Per-photo metadata entry keyed by bare filename inside `<folder>/.piccraft.json`.
/// Strictly stores PicCraft-managed metadata — never mutates original files or EXIF/IPTC/XMP.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PhotoSidecarEntry {
    #[serde(default, skip_serializing_if = "is_false")]
    pub starred: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caption: String,
    /// Description of the picture for people who can't see it. Any length; omitted when empty.
    #[serde(
        default,
        deserialize_with = "deserialize_alt_text",
        skip_serializing_if = "String::is_empty"
    )]
    pub alt_text: String,
    /// Star rating `1..=5`; `0` (the default) means unrated and is never written.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub rating: u8,
    /// Picked / rejected culling flag; omitted when unflagged.
    #[serde(default, skip_serializing_if = "PhotoFlag::is_none")]
    pub flag: PhotoFlag,
    /// User rotation in 90-degree clockwise steps (`1..=3`), applied on top of the photo's own
    /// EXIF/Picasa orientation. `0` (the default) is never written. The original file is untouched.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub rotation: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Embedded file keywords explicitly hidden/removed by the user in PicCraft without ever
    /// modifying the original image file or its embedded XMP/IPTC/EXIF metadata.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edits: Option<serde_json::Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

/// Accepts Strata's missing, null, empty and string alt-text forms without making an otherwise
/// valid sidecar unreadable. Non-string values are treated as missing rather than becoming a
/// persistent status field or leaking into search.
fn deserialize_alt_text<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(value.as_str().unwrap_or_default().to_string())
}

impl PhotoSidecarEntry {
    pub fn is_empty(&self) -> bool {
        !self.starred
            && self.rating == 0
            && self.flag.is_none()
            && self.rotation % 4 == 0
            && self.caption.trim().is_empty()
            && self.alt_text.trim().is_empty()
            && self.tags.is_empty()
            && self.hidden_tags.is_empty()
            && self.edits.is_none()
            && self.extra.is_empty()
    }

    /// This is a virtual version of a photo, not a photo.
    pub fn is_version(&self) -> bool {
        self.extra.get(crate::versions::ENTRY_FIELD).is_some_and(|v| v.is_string())
    }

    /// Deduplicates and normalizes tags in place (case-insensitive, whitespace-normalized).
    pub fn normalize_tags(&mut self) {
        let mut seen = HashSet::new();
        let mut cleaned = Vec::with_capacity(self.tags.len());
        for raw in &self.tags {
            if let Some(norm) = normalize_tag_text(raw) {
                let key = norm.to_lowercase();
                if seen.insert(key) {
                    cleaned.push(norm);
                }
            }
        }
        self.tags = cleaned;
    }
}

/// Versioned per-folder JSON sidecar (`<folder>/.piccraft.json`).
/// Uses bare filenames as keys under `photos` so folders remain 100% portable across drives and OSes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderSidecar {
    #[serde(default = "default_sidecar_version")]
    pub version: u32,
    #[serde(default, skip_serializing_if = "FolderMetadata::is_empty")]
    pub folder: FolderMetadata,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub photos: BTreeMap<String, PhotoSidecarEntry>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
    /// Transient case-insensitive filename lookup, never serialized. Negative entries prevent a
    /// sparse sidecar from scanning every existing entry for each photo without metadata.
    #[serde(skip)]
    casefolded_photo_keys: RefCell<HashMap<String, Option<String>>>,
    #[serde(skip)]
    casefolded_photo_keys_built: Cell<bool>,
}

impl Default for FolderSidecar {
    fn default() -> Self {
        Self {
            version: CURRENT_SIDECAR_VERSION,
            folder: FolderMetadata::default(),
            photos: BTreeMap::new(),
            extra: BTreeMap::new(),
            casefolded_photo_keys: RefCell::new(HashMap::new()),
            casefolded_photo_keys_built: Cell::new(false),
        }
    }
}

impl FolderSidecar {
    pub fn is_empty(&self) -> bool {
        self.folder.is_empty() && self.photos.is_empty() && self.extra.is_empty()
    }

    /// Sanitizes bare filename keys (never allowing directory separators inside sidecar keys)
    /// and deduplicates all photo tag lists.
    pub fn sanitize(&mut self) {
        self.casefolded_photo_keys.get_mut().clear();
        self.casefolded_photo_keys_built.set(false);
        let mut sanitized_photos = BTreeMap::new();
        for (raw_name, mut entry) in std::mem::take(&mut self.photos) {
            let bare = bare_filename_only(&raw_name);
            if bare.is_empty() {
                continue;
            }
            entry.normalize_tags();
            entry.rating = entry.rating.min(MAX_RATING);
            if entry.is_empty() {
                continue;
            }
            if let Some(existing) = sanitized_photos.get_mut(&bare) {
                merge_photo_entries(existing, entry);
            } else {
                sanitized_photos.insert(bare, entry);
            }
        }
        self.photos = sanitized_photos;
    }
}

fn bare_filename_only(raw: &str) -> String {
    raw.trim()
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

fn merge_photo_entries(target: &mut PhotoSidecarEntry, incoming: PhotoSidecarEntry) {
    target.starred = target.starred || incoming.starred;
    if target.rating == 0 {
        target.rating = incoming.rating;
    }
    if target.flag.is_none() {
        target.flag = incoming.flag;
    }
    if target.caption.is_empty() && !incoming.caption.is_empty() {
        target.caption = incoming.caption;
    }
    if target.alt_text.is_empty() {
        target.alt_text = incoming.alt_text;
    }
    if target.edits.is_none() && incoming.edits.is_some() {
        target.edits = incoming.edits;
    }
    for (k, v) in incoming.extra {
        target.extra.entry(k).or_insert(v);
    }
    let mut seen: HashSet<String> = target
        .tags
        .iter()
        .filter_map(|t| canonical_tag_key(t))
        .collect();
    for tag in incoming.tags {
        if let Some(norm) = normalize_tag_text(&tag) {
            if seen.insert(norm.to_lowercase()) {
                target.tags.push(norm);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidecarLoadOutcome {
    /// Loaded current schema cleanly.
    Loaded,
    /// Loaded and migrated from an older / unversioned schema to `CURRENT_SIDECAR_VERSION`.
    MigratedFrom(u32),
    /// Loaded best-effort from a newer schema version; preserve unknown fields and avoid downgrading.
    NewerVersion(u32),
}

/// Parses and migrates a `.piccraft.json` payload into the current `FolderSidecar` model.
///
/// Supported migrations:
/// - `version == 0` or missing `version`: supports legacy `{ "photos": { "img.jpg": ["tag"] } }`,
///   `{ "tags": { "img.jpg": ["tag"] } }`, or unversioned v1-shaped objects.
/// - `version == 1`: standard schema, preserving unknown fields for forward compatibility.
/// - `version > 1`: best-effort load preserving unknown fields and reporting `NewerVersion`.
pub fn parse_and_migrate_sidecar(raw: &str) -> Result<(FolderSidecar, SidecarLoadOutcome), String> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("Invalid JSON sidecar: {}", e))?;
    let Some(obj) = val.as_object() else {
        return Err("Sidecar root must be a JSON object".to_string());
    };

    let detected_version = obj
        .get("version")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32);

    match detected_version {
        Some(CURRENT_SIDECAR_VERSION) => {
            let mut sc: FolderSidecar = serde_json::from_value(val)
                .map_err(|e| format!("Malformed v1 sidecar: {}", e))?;
            sc.version = CURRENT_SIDECAR_VERSION;
            sc.sanitize();
            Ok((sc, SidecarLoadOutcome::Loaded))
        }
        None | Some(0) => {
            let mut sc = migrate_v0_value(obj);
            sc.version = CURRENT_SIDECAR_VERSION;
            sc.sanitize();
            Ok((sc, SidecarLoadOutcome::MigratedFrom(detected_version.unwrap_or(0))))
        }
        Some(newer) => {
            // Preserve unknown top-level and per-photo fields best-effort when reading a newer schema.
            let mut sc = match serde_json::from_value::<FolderSidecar>(val.clone()) {
                Ok(mut parsed) => {
                    parsed.version = newer;
                    parsed.sanitize();
                    parsed
                }
                Err(_) => {
                    let mut fallback = migrate_v0_value(obj);
                    fallback.version = newer;
                    fallback.sanitize();
                    fallback
                }
            };
            sc.version = newer;
            Ok((sc, SidecarLoadOutcome::NewerVersion(newer)))
        }
    }
}

fn migrate_v0_value(obj: &serde_json::Map<String, serde_json::Value>) -> FolderSidecar {
    let mut sc = FolderSidecar::default();

    if let Some(folder_val) = obj.get("folder") {
        if let Ok(fm) = serde_json::from_value::<FolderMetadata>(folder_val.clone()) {
            sc.folder = fm;
        }
    }

    // Legacy shape 1: { "photos": { "a.jpg": { ... } | ["tag1", "tag2"] } }
    if let Some(photos_obj) = obj.get("photos").and_then(|v| v.as_object()) {
        for (fname, entry_val) in photos_obj {
            let bare = bare_filename_only(fname);
            if bare.is_empty() {
                continue;
            }
            if let Some(arr) = entry_val.as_array() {
                let tags: Vec<String> = arr
                    .iter()
                    .filter_map(|v| v.as_str())
                    .filter_map(normalize_tag_text)
                    .collect();
                if !tags.is_empty() {
                    let entry = sc.photos.entry(bare).or_default();
                    entry.tags.extend(tags);
                }
            } else if let Ok(parsed) = serde_json::from_value::<PhotoSidecarEntry>(entry_val.clone())
            {
                let entry = sc.photos.entry(bare).or_default();
                merge_photo_entries(entry, parsed);
            }
        }
    }

    // Legacy shape 2: { "tags": { "a.jpg": ["tag1", "tag2"] } }
    if let Some(tags_obj) = obj.get("tags").and_then(|v| v.as_object()) {
        for (fname, arr_val) in tags_obj {
            let bare = bare_filename_only(fname);
            if bare.is_empty() {
                continue;
            }
            if let Some(arr) = arr_val.as_array() {
                let tags: Vec<String> = arr
                    .iter()
                    .filter_map(|v| v.as_str())
                    .filter_map(normalize_tag_text)
                    .collect();
                if !tags.is_empty() {
                    let entry = sc.photos.entry(bare).or_default();
                    entry.tags.extend(tags);
                }
            }
        }
    }

    // Preserve any unrecognized top-level keys.
    for (k, v) in obj {
        if !matches!(k.as_str(), "version" | "folder" | "photos" | "tags") {
            sc.extra.insert(k.clone(), v.clone());
        }
    }

    sc
}

/// Crash-safe file writer: a failed or interrupted save leaves the old file as it was.
pub fn atomic_write_text(target: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let result = craft_atomic::atomic_write(target, content.as_bytes());
    EDITS_READ.lock().unwrap_or_else(|e| e.into_inner()).forget(target);
    result
}

/// The edits read from `.piccraft.json` files for drawing photos that aren't written to. Many photos
/// of one folder are drawn one after another, and a large folder's file takes a while to read.
#[derive(Default)]
struct EditsRead {
    /// Goes up with every file PicCraft writes, as some disks don't tell two quick writes apart.
    writes: u64,
    /// The file, as it was when it was read, and the edits by photo.
    files: Vec<(PathBuf, crate::file_meta::Stamp, std::sync::Arc<HashMap<String, serde_json::Value>>)>,
}

impl EditsRead {
    const MOST: usize = 16;

    fn forget(&mut self, file: &Path) {
        self.writes += 1;
        self.files.retain(|(path, ..)| path != file);
    }
}

static EDITS_READ: std::sync::LazyLock<std::sync::Mutex<EditsRead>> = std::sync::LazyLock::new(Default::default);

/// The edits kept for a photo whose own file doesn't have them, from its folder's `.piccraft.json`.
pub fn edits_on_disk(photo: &Path) -> Option<serde_json::Value> {
    let (folder, name) = (photo.parent()?, photo.file_name()?.to_string_lossy());
    let file = folder.join(SIDECAR_FILENAME);
    let stamp = crate::file_meta::Stamp::of(&file)?;
    let read = || EDITS_READ.lock().unwrap_or_else(|e| e.into_inner());
    let (writes, known) = {
        let read = read();
        (read.writes, read.files.iter().find(|(path, seen, _)| *path == file && *seen == stamp).map(|(.., edits)| edits.clone()))
    };
    let edits = match known {
        Some(edits) => edits,
        None => {
            let (sidecar, _) = parse_and_migrate_sidecar(&fs::read_to_string(&file).ok()?).ok()?;
            let in_file = |edits: &serde_json::Value| edits.get("in_place").and_then(|v| v.as_bool()) == Some(true);
            let edits: std::sync::Arc<HashMap<String, serde_json::Value>> = std::sync::Arc::new(sidecar.photos.into_iter()
                .filter(|(_, entry)| !entry.is_version())
                .filter_map(|(name, entry)| Some((name, entry.edits.filter(|e| !in_file(e))?)))
                .collect());
            let mut read = read();
            if read.writes == writes {
                read.files.retain(|(path, ..)| *path != file);
                if read.files.len() >= EditsRead::MOST { read.files.remove(0); }
                read.files.push((file, stamp, edits.clone()));
            }
            edits
        }
    };
    edits.get(name.as_ref()).or_else(|| {
        let lower = name.to_lowercase();
        edits.iter().find(|(key, _)| key.to_lowercase() == lower).map(|(_, value)| value)
    }).cloned()
}

/// Summary entry for the sidebar tag browser and tag management actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagSummary {
    pub canonical_key: String,
    pub display_name: String,
    pub photo_count: usize,
    /// True when this keyword currently comes only from read-only embedded XMP/IPTC/EXIF metadata.
    pub is_embedded_only: bool,
}

/// Multi-photo tag state for explicit batch editing UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionTagState {
    pub canonical_key: String,
    pub display_name: String,
    pub applied_count: usize,
    pub total_selected: usize,
}

impl SelectionTagState {
    pub fn is_all(&self) -> bool {
        self.applied_count >= self.total_selected && self.total_selected > 0
    }
}

/// Source category for recommendations, keeping the engine extensible for future providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RecommendationSource {
    CoOccurrence,
    #[allow(dead_code)]
    EmbeddedMetadata,
    #[allow(dead_code)]
    AiAssisted,
}

/// Explainable recommended tag produced by the recommendation engine.
#[derive(Debug, Clone, PartialEq)]
pub struct TagRecommendation {
    pub tag: String,
    pub canonical_key: String,
    pub score: f64,
    pub reason: String,
    pub source: RecommendationSource,
    pub co_occurrence_count: usize,
    pub folder_match_count: usize,
}

/// Input context passed to any `TagRecommendationProvider`.
pub struct RecommendationContext<'a> {
    pub store: &'a TagStore,
    #[allow(dead_code)]
    pub library_photos: &'a [PhotoItem],
    /// Seed canonical tag keys currently present on the target photo(s).
    pub seed_tags: &'a [String],
    /// Tags already applied to ALL target photos (excluded from recommendations).
    pub excluded_tags: &'a HashSet<String>,
    /// Tags explicitly dismissed/hidden by the user.
    pub dismissed_tags: &'a HashSet<String>,
    /// Currently selected folder scope (if any) for local affinity boosting.
    pub selected_folder_key: Option<&'a str>,
    pub max_results: usize,
}

/// Extensible trait so future imported-metadata or AI-assisted recommenders can plug in
/// alongside the local statistical co-occurrence engine.
pub trait TagRecommendationProvider {
    #[allow(dead_code)]
    fn source(&self) -> RecommendationSource;
    #[allow(dead_code)]
    fn recommend(&self, ctx: &RecommendationContext<'_>) -> Vec<TagRecommendation>;
}

/// Local, explainable weighted tag co-occurrence recommender.
///
/// Combines:
/// - Smoothed Lift / Positive Pointwise Mutual Information (PPMI) so globally popular tags
///   with little real affinity to the current tag are suppressed;
/// - Conditional probability (confidence `co(s, c) / (count(s) + 1)`);
/// - Log support dampening (`0.5 + ln(1 + co(s, c))`);
/// - Selected-folder local affinity boost when a folder is selected.
pub struct CoOccurrenceRecommender;

impl TagRecommendationProvider for CoOccurrenceRecommender {
    fn source(&self) -> RecommendationSource {
        RecommendationSource::CoOccurrence
    }

    fn recommend(&self, ctx: &RecommendationContext<'_>) -> Vec<TagRecommendation> {
        if ctx.max_results == 0 || ctx.library_photos.is_empty() {
            return Vec::new();
        }

        // Build per-photo canonical tag sets across the current library once.
        let mut tagged_photo_count = 0usize;
        let mut tag_counts: HashMap<String, usize> = HashMap::new();
        let mut co_counts: HashMap<(String, String), usize> = HashMap::new();

        let mut folder_tagged_count = 0usize;
        let mut folder_tag_counts: HashMap<String, usize> = HashMap::new();
        let mut folder_co_counts: HashMap<(String, String), usize> = HashMap::new();

        let seed_set: HashSet<&str> = ctx.seed_tags.iter().map(|s| s.as_str()).collect();
        let sel_canon = ctx.selected_folder_key.map(canonical_folder_key);
        let mut folder_match_cache: HashMap<&str, bool> = HashMap::new();
        let mut canon_buf: Vec<String> = Vec::with_capacity(8);

        for photo in ctx.library_photos {
            if !ctx.store.photo_may_have_tags(photo) {
                continue;
            }
            let tags = ctx.store.all_effective_tags_for_photo(photo);
            if tags.is_empty() {
                continue;
            }
            canon_buf.clear();
            for t in &tags {
                if let Some(ck) = canonical_tag_key(t) {
                    canon_buf.push(ck);
                }
            }
            if canon_buf.is_empty() {
                continue;
            }

            tagged_photo_count += 1;
            let in_selected_folder = match sel_canon.as_deref() {
                Some(sc) => *folder_match_cache
                    .entry(photo.folder_key.as_str())
                    .or_insert_with(|| {
                        let pc = canonical_folder_key(&photo.folder_key);
                        canonical_key_is_within(&pc, sc)
                    }),
                None => false,
            };
            if in_selected_folder {
                folder_tagged_count += 1;
            }

            let mut has_seed = false;
            for t in &canon_buf {
                if let Some(cnt) = tag_counts.get_mut(t.as_str()) {
                    *cnt += 1;
                } else {
                    tag_counts.insert(t.clone(), 1);
                }
                if in_selected_folder {
                    if let Some(cnt) = folder_tag_counts.get_mut(t.as_str()) {
                        *cnt += 1;
                    } else {
                        folder_tag_counts.insert(t.clone(), 1);
                    }
                }
                if !has_seed && seed_set.contains(t.as_str()) {
                    has_seed = true;
                }
            }

            // Record co-occurrence pairs ONLY when this photo actually contains a seed tag.
            if has_seed {
                for s in &canon_buf {
                    if !seed_set.contains(s.as_str()) {
                        continue;
                    }
                    for c in &canon_buf {
                        if c == s {
                            continue;
                        }
                        *co_counts.entry((s.clone(), c.clone())).or_insert(0) += 1;
                        if in_selected_folder {
                            *folder_co_counts.entry((s.clone(), c.clone())).or_insert(0) += 1;
                        }
                    }
                }
            }
        }

        // Cold-start guard: need at least 2 tagged photos in the library to infer relationships.
        if tagged_photo_count < 2 {
            return Vec::new();
        }

        let n_lib = tagged_photo_count as f64;
        let mut results: Vec<TagRecommendation> = Vec::new();

        if !ctx.seed_tags.is_empty() {
            // Collect all candidate tags that co-occurred with at least one seed tag.
            let mut candidates: HashSet<String> = HashSet::new();
            for ((s, c), &cnt) in &co_counts {
                if cnt > 0
                    && seed_set.contains(s.as_str())
                    && !ctx.excluded_tags.contains(c)
                    && !ctx.dismissed_tags.contains(c)
                {
                    candidates.insert(c.clone());
                }
            }

            for cand in candidates {
                let n_c = *tag_counts.get(&cand).unwrap_or(&0) as f64;
                if n_c <= 0.0 {
                    continue;
                }
                // Smoothed background popularity: P_bg(c) = n_c / (N + 1).
                let p_bg = n_c / (n_lib + 1.0);

                let mut total_score = 0.0f64;
                let mut total_co = 0usize;
                let mut total_folder_co = 0usize;
                let mut best_seed_key: Option<String> = None;
                let mut best_seed_score = 0.0f64;
                let mut strong_seed_names: Vec<String> = Vec::new();

                for seed in ctx.seed_tags {
                    let co = *co_counts
                        .get(&(seed.clone(), cand.clone()))
                        .unwrap_or(&0);
                    if co == 0 {
                        continue;
                    }
                    let n_s = *tag_counts.get(seed).unwrap_or(&0) as f64;
                    if n_s <= 0.0 {
                        continue;
                    }

                    let p_c_given_s = (co as f64) / n_s;
                    let lift = p_c_given_s / p_bg;

                    // Suppress tags that are no more likely with `seed` than globally by chance.
                    if lift <= 1.05 {
                        continue;
                    }

                    let ppmi = lift.ln();
                    let confidence = (co as f64) / (n_s + 1.0);
                    let support_factor = 0.5 + (1.0 + co as f64).ln();
                    let mut pair_score = ppmi * confidence * support_factor;

                    // Selected-folder local affinity boost when practical.
                    let folder_co = *folder_co_counts
                        .get(&(seed.clone(), cand.clone()))
                        .unwrap_or(&0);
                    if folder_co > 0 {
                        let folder_s = *folder_tag_counts.get(seed).unwrap_or(&1) as f64;
                        let local_ratio = (folder_co as f64 / folder_s).min(1.0);
                        pair_score *= 1.0 + 0.45 * local_ratio;
                    }

                    total_score += pair_score;
                    total_co += co;
                    total_folder_co += folder_co;
                    if pair_score > best_seed_score {
                        best_seed_score = pair_score;
                        best_seed_key = Some(seed.clone());
                    }
                    if pair_score >= 0.20 {
                        strong_seed_names.push(ctx.store.display_name_for_key(seed));
                    }
                }

                // Minimum meaningful association threshold prevents noisy weak recommendations.
                if total_score < 0.08 {
                    continue;
                }

                let display_tag = ctx.store.display_name_for_key(&cand);
                let reason = if strong_seed_names.len() >= 2 {
                    format!(
                        "Often used with {} & {}",
                        strong_seed_names[0], strong_seed_names[1]
                    )
                } else if let Some(seed_k) = best_seed_key {
                    let seed_disp = ctx.store.display_name_for_key(&seed_k);
                    if total_folder_co > 0 && ctx.selected_folder_key.is_some() {
                        format!("Often used with {} in this folder", seed_disp)
                    } else {
                        format!("Often used with {}", seed_disp)
                    }
                } else {
                    "Related to current tags".to_string()
                };

                results.push(TagRecommendation {
                    tag: display_tag,
                    canonical_key: cand,
                    score: total_score,
                    reason,
                    source: RecommendationSource::CoOccurrence,
                    co_occurrence_count: total_co,
                    folder_match_count: total_folder_co,
                });
            }
        } else if ctx.selected_folder_key.is_some() && folder_tagged_count >= 2 {
            // Helpful local-context fallback when viewing an untagged photo inside a folder
            // where other photos already share distinctive folder tags (never purely global noise).
            let n_folder = folder_tagged_count as f64;
            for (cand, &f_cnt) in &folder_tag_counts {
                if f_cnt < 2
                    || ctx.excluded_tags.contains(cand)
                    || ctx.dismissed_tags.contains(cand)
                {
                    continue;
                }
                let n_c = *tag_counts.get(cand).unwrap_or(&f_cnt) as f64;
                let p_folder = (f_cnt as f64) / n_folder;
                let p_bg = n_c / (n_lib + 1.0);
                let lift = p_folder / p_bg;
                if lift <= 1.05 {
                    continue;
                }
                let score = lift.ln() * ((f_cnt as f64) / (n_folder + 1.0)) * (0.5 + (1.0 + f_cnt as f64).ln());
                if score < 0.08 {
                    continue;
                }
                results.push(TagRecommendation {
                    tag: ctx.store.display_name_for_key(cand),
                    canonical_key: cand.clone(),
                    score,
                    reason: format!("Frequently used in this folder ({} photos)", f_cnt),
                    source: RecommendationSource::CoOccurrence,
                    co_occurrence_count: 0,
                    folder_match_count: f_cnt,
                });
            }
        }

        results.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.co_occurrence_count.cmp(&a.co_occurrence_count))
                .then_with(|| a.canonical_key.cmp(&b.canonical_key))
        });
        results.truncate(ctx.max_results);
        results
    }
}

/// Precomputed tag co-occurrence index built once per `(photos_generation, tags_generation, folder)`
/// so clicking different thumbnails in a 56,000+ photo library produces identical weighted
/// recommendations in <0.5 ms instead of rescanning the entire library on every click.
#[derive(Default)]
pub struct CoOccurrenceIndex {
    tagged_photo_count: usize,
    tag_counts: HashMap<String, usize>,
    co_counts: HashMap<String, HashMap<String, usize>>,
    folder_tagged_count: usize,
    folder_tag_counts: HashMap<String, usize>,
    folder_co_counts: HashMap<String, HashMap<String, usize>>,
}

impl CoOccurrenceIndex {
    /// Builds the library-wide tag co-occurrence index ONCE per `(photos_generation, tags_generation)`.
    /// Folder-local affinity is updated independently via `update_selected_folder` so switching
    /// folders never rescans all 56,000+ photos.
    pub fn build_library(store: &TagStore, library_photos: &[PhotoItem]) -> Self {
        let mut idx = Self::default();
        let mut canon_buf: Vec<String> = Vec::with_capacity(8);

        for photo in library_photos {
            if !store.photo_may_have_tags(photo) {
                continue;
            }
            let tags = store.all_effective_tags_for_photo(photo);
            if tags.is_empty() {
                continue;
            }
            canon_buf.clear();
            for t in &tags {
                if let Some(ck) = canonical_tag_key(t) {
                    canon_buf.push(ck);
                }
            }
            if canon_buf.is_empty() {
                continue;
            }

            idx.tagged_photo_count += 1;
            for t in &canon_buf {
                if let Some(cnt) = idx.tag_counts.get_mut(t.as_str()) {
                    *cnt += 1;
                } else {
                    idx.tag_counts.insert(t.clone(), 1);
                }
            }

            let limit = canon_buf.len().min(24);
            for i in 0..limit {
                let s = &canon_buf[i];
                for j in 0..limit {
                    if i == j {
                        continue;
                    }
                    let c = &canon_buf[j];
                    let entry = idx.co_counts.entry(s.clone()).or_default();
                    if let Some(cnt) = entry.get_mut(c.as_str()) {
                        *cnt += 1;
                    } else {
                        entry.insert(c.clone(), 1);
                    }
                }
            }
        }
        idx
    }

    /// Updates ONLY the selected-folder local affinity stats by scanning only the photos
    /// belonging to the selected folder (e.g. 75 photos instead of 56,760).
    pub fn update_selected_folder<'a>(
        &mut self,
        store: &TagStore,
        folder_photos: impl IntoIterator<Item = &'a PhotoItem>,
    ) {
        self.folder_tagged_count = 0;
        self.folder_tag_counts.clear();
        self.folder_co_counts.clear();

        let mut canon_buf: Vec<String> = Vec::with_capacity(8);
        for photo in folder_photos {
            if !store.photo_may_have_tags(photo) {
                continue;
            }
            let tags = store.all_effective_tags_for_photo(photo);
            if tags.is_empty() {
                continue;
            }
            canon_buf.clear();
            for t in &tags {
                if let Some(ck) = canonical_tag_key(t) {
                    canon_buf.push(ck);
                }
            }
            if canon_buf.is_empty() {
                continue;
            }

            self.folder_tagged_count += 1;
            for t in &canon_buf {
                if let Some(cnt) = self.folder_tag_counts.get_mut(t.as_str()) {
                    *cnt += 1;
                } else {
                    self.folder_tag_counts.insert(t.clone(), 1);
                }
            }

            let limit = canon_buf.len().min(24);
            for i in 0..limit {
                let s = &canon_buf[i];
                for j in 0..limit {
                    if i == j {
                        continue;
                    }
                    let c = &canon_buf[j];
                    let fentry = self.folder_co_counts.entry(s.clone()).or_default();
                    if let Some(cnt) = fentry.get_mut(c.as_str()) {
                        *cnt += 1;
                    } else {
                        fentry.insert(c.clone(), 1);
                    }
                }
            }
        }
    }

    #[allow(dead_code)]
    pub fn recommend(&self, ctx: &RecommendationContext<'_>) -> Vec<TagRecommendation> {
        if ctx.max_results == 0 || self.tagged_photo_count < 2 {
            return Vec::new();
        }
        let n_lib = self.tagged_photo_count as f64;
        let mut results: Vec<TagRecommendation> = Vec::new();

        if !ctx.seed_tags.is_empty() {
            let mut candidates: HashSet<&str> = HashSet::new();
            for seed in ctx.seed_tags {
                if let Some(neighbors) = self.co_counts.get(seed) {
                    for (c, &cnt) in neighbors {
                        if cnt > 0
                            && !ctx.excluded_tags.contains(c)
                            && !ctx.dismissed_tags.contains(c)
                        {
                            candidates.insert(c.as_str());
                        }
                    }
                }
            }

            for cand in candidates {
                let n_c = *self.tag_counts.get(cand).unwrap_or(&0) as f64;
                if n_c <= 0.0 {
                    continue;
                }
                let p_bg = n_c / (n_lib + 1.0);
                let mut total_score = 0.0f64;
                let mut total_co = 0usize;
                let mut total_folder_co = 0usize;
                let mut best_seed_key: Option<&str> = None;
                let mut best_seed_score = 0.0f64;
                let mut strong_seed_names: Vec<String> = Vec::new();

                for seed in ctx.seed_tags {
                    let co = self
                        .co_counts
                        .get(seed)
                        .and_then(|m| m.get(cand))
                        .copied()
                        .unwrap_or(0);
                    if co == 0 {
                        continue;
                    }
                    let n_s = *self.tag_counts.get(seed).unwrap_or(&0) as f64;
                    if n_s <= 0.0 {
                        continue;
                    }
                    let p_c_given_s = (co as f64) / n_s;
                    let lift = p_c_given_s / p_bg;
                    if lift <= 1.05 {
                        continue;
                    }
                    let ppmi = lift.ln();
                    let confidence = (co as f64) / (n_s + 1.0);
                    let support_factor = 0.5 + (1.0 + co as f64).ln();
                    let mut pair_score = ppmi * confidence * support_factor;

                    let folder_co = self
                        .folder_co_counts
                        .get(seed)
                        .and_then(|m| m.get(cand))
                        .copied()
                        .unwrap_or(0);
                    if folder_co > 0 {
                        let folder_s = *self.folder_tag_counts.get(seed).unwrap_or(&1) as f64;
                        let local_ratio = (folder_co as f64 / folder_s).min(1.0);
                        pair_score *= 1.0 + 0.45 * local_ratio;
                    }

                    total_score += pair_score;
                    total_co += co;
                    total_folder_co += folder_co;
                    if pair_score > best_seed_score {
                        best_seed_score = pair_score;
                        best_seed_key = Some(seed.as_str());
                    }
                    if pair_score >= 0.20 {
                        strong_seed_names.push(ctx.store.display_name_for_key(seed));
                    }
                }

                if total_score < 0.08 {
                    continue;
                }
                let display_tag = ctx.store.display_name_for_key(cand);
                let reason = if strong_seed_names.len() >= 2 {
                    format!(
                        "Often used with {} & {}",
                        strong_seed_names[0], strong_seed_names[1]
                    )
                } else if let Some(seed_k) = best_seed_key {
                    let seed_disp = ctx.store.display_name_for_key(seed_k);
                    if total_folder_co > 0 && ctx.selected_folder_key.is_some() {
                        format!("Often used with {} in this folder", seed_disp)
                    } else {
                        format!("Often used with {}", seed_disp)
                    }
                } else {
                    "Related to current tags".to_string()
                };
                results.push(TagRecommendation {
                    tag: display_tag,
                    canonical_key: cand.to_string(),
                    score: total_score,
                    reason,
                    source: RecommendationSource::CoOccurrence,
                    co_occurrence_count: total_co,
                    folder_match_count: total_folder_co,
                });
            }
        } else if ctx.selected_folder_key.is_some() && self.folder_tagged_count >= 2 {
            let n_folder = self.folder_tagged_count as f64;
            for (cand, &f_cnt) in &self.folder_tag_counts {
                if f_cnt < 2
                    || ctx.excluded_tags.contains(cand)
                    || ctx.dismissed_tags.contains(cand)
                {
                    continue;
                }
                let n_c = *self.tag_counts.get(cand).unwrap_or(&f_cnt) as f64;
                let p_folder = (f_cnt as f64) / n_folder;
                let p_bg = n_c / (n_lib + 1.0);
                let lift = p_folder / p_bg;
                if lift <= 1.05 {
                    continue;
                }
                let score = lift.ln()
                    * ((f_cnt as f64) / (n_folder + 1.0))
                    * (0.5 + (1.0 + f_cnt as f64).ln());
                if score < 0.08 {
                    continue;
                }
                results.push(TagRecommendation {
                    tag: ctx.store.display_name_for_key(cand),
                    canonical_key: cand.clone(),
                    score,
                    reason: format!("Frequently used in this folder ({} photos)", f_cnt),
                    source: RecommendationSource::CoOccurrence,
                    co_occurrence_count: 0,
                    folder_match_count: f_cnt,
                });
            }
        }

        results.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.co_occurrence_count.cmp(&a.co_occurrence_count))
                .then_with(|| a.canonical_key.cmp(&b.canonical_key))
        });
        results.truncate(ctx.max_results);
        results
    }
}

/// Combines one or more `TagRecommendationProvider`s into a single deduplicated ranked list.
pub struct TagRecommendationEngine {
    providers: Vec<Box<dyn TagRecommendationProvider>>,
}

impl Default for TagRecommendationEngine {
    fn default() -> Self {
        Self {
            providers: vec![Box::new(CoOccurrenceRecommender)],
        }
    }
}

impl TagRecommendationEngine {
    #[allow(dead_code)]
    pub fn register_provider(&mut self, provider: Box<dyn TagRecommendationProvider>) {
        self.providers.push(provider);
    }

    #[allow(dead_code)]
    pub fn recommend(&self, ctx: &RecommendationContext<'_>) -> Vec<TagRecommendation> {
        let mut merged: HashMap<String, TagRecommendation> = HashMap::new();
        for provider in &self.providers {
            for rec in provider.recommend(ctx) {
                if ctx.excluded_tags.contains(&rec.canonical_key)
                    || ctx.dismissed_tags.contains(&rec.canonical_key)
                {
                    continue;
                }
                merged
                    .entry(rec.canonical_key.clone())
                    .and_modify(|existing| {
                        if rec.score > existing.score {
                            *existing = rec.clone();
                        }
                    })
                    .or_insert(rec);
            }
        }
        let mut out: Vec<TagRecommendation> = merged.into_values().collect();
        out.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.canonical_key.cmp(&b.canonical_key))
        });
        out.truncate(ctx.max_results);
        out
    }
}

#[derive(Clone)]
pub struct LoadedFolderSidecar {
    folder_path: PathBuf,
    sidecar: FolderSidecar,
    /// When true, the sidecar on disk had a newer schema version; do not downgrade its version field.
    newer_schema_version: Option<u32>,
}

/// Off-UI-thread preloaded `.piccraft.json` folder sidecars ready to be applied cleanly on the UI
/// thread without performing any synchronous filesystem reads during startup or post-scan hydration.
#[derive(Clone, Default)]
pub struct PreloadedSidecarBatch {
    pub loaded: HashMap<String, LoadedFolderSidecar>,
    pub malformed: Vec<(PathBuf, String)>,
    pub stamps: HashMap<String, Option<crate::file_meta::Stamp>>,
}

/// Scans and parses `<folder>/.piccraft.json` files for all unique disk folders in `photos` on a
/// background thread, checking `cancel` regularly so shutdown aborts immediately.
pub fn preload_sidecars_for_photos(
    photos: &[PhotoItem],
    cancel: &std::sync::atomic::AtomicBool,
) -> PreloadedSidecarBatch {
    let mut unique_folders: HashMap<String, PathBuf> = HashMap::new();
    for (idx, photo) in photos.iter().enumerate() {
        if idx & 255 == 0 && cancel.load(std::sync::atomic::Ordering::Acquire) {
            return PreloadedSidecarBatch::default();
        }
        let PhotoSource::Disk(path) = &photo.source;
        if let Some(parent) = path.parent() {
            let norm = normalize_folder_key(parent);
            let canon = canonical_folder_key(&norm);
            unique_folders
                .entry(canon)
                .or_insert_with(|| parent.to_path_buf());
        }
    }

    let mut batch = PreloadedSidecarBatch::default();
    for (canon, folder_path) in unique_folders {
        if cancel.load(std::sync::atomic::Ordering::Acquire) {
            return PreloadedSidecarBatch::default();
        }
        let sidecar_path = folder_path.join(SIDECAR_FILENAME);
        batch
            .stamps
            .insert(canon.clone(), crate::file_meta::Stamp::of(&sidecar_path));
        if !sidecar_path.is_file() {
            continue;
        }
        match fs::read_to_string(&sidecar_path) {
            Ok(raw) => match parse_and_migrate_sidecar(&raw) {
                Ok((sidecar, outcome)) => {
                    let newer_schema_version = match outcome {
                        SidecarLoadOutcome::NewerVersion(v) => Some(v),
                        _ => None,
                    };
                    batch.loaded.insert(
                        canon,
                        LoadedFolderSidecar {
                            folder_path,
                            sidecar,
                            newer_schema_version,
                        },
                    );
                }
                Err(err) => {
                    batch.malformed.push((sidecar_path, err));
                }
            },
            Err(err) => {
                batch
                    .malformed
                    .push((sidecar_path, format!("Read error: {}", err)));
            }
        }
    }
    batch
}

/// Aggregated diagnostic summary of read-only imported people metadata across the library
/// (deliberately contains counts and source attribution only — never private face coordinates).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PeopleImportStats {
    pub photos_with_people: usize,
    pub unique_people_names: usize,
    pub counts_by_source: Vec<(String, usize)>,
}

/// Central PicCraft tag store backed by lazy per-folder `.piccraft.json` sidecars for real
/// disk photos, an optional persistent `tags.json` vocabulary registry for instant
/// auto-completion across sessions, read-only embedded keywords, read-only imported people
/// metadata, and in-memory storage for built-in Sample Gallery photos.
#[derive(Clone)]
pub struct TagStore {
    /// Keyed by `canonical_folder_key(&folder_path)` for disk folders.
    folders: HashMap<String, LoadedFolderSidecar>,
    /// File stamps for loaded `.piccraft.json` files. This lets focus and watcher checks detect
    /// external sidecar edits without rereading JSON on every frame or every search.
    sidecar_stamps: HashMap<String, Option<crate::file_meta::Stamp>>,
    /// Increments whenever any rating or flag changes (used by the Library marks filter).
    pub marks_generation: u64,
    /// Read-only embedded XMP/IPTC/EXIF keywords extracted during thumbnail/preview generation
    /// (keyed by `PhotoItem::key`), strictly separate from PicCraft `.piccraft.json` tags.
    embedded_keywords: HashMap<String, Vec<String>>,
    /// Read-only imported people/person names (MWG-RS Face regions, MPReg, Iptc4xmpExt:PersonInImage,
    /// Picasa `.picasa.ini` `[Contacts2]`), kept distinct from ordinary embedded keywords and
    /// PicCraft-managed `.piccraft.json` sidecar tags.
    imported_people: HashMap<String, Vec<String>>,
    /// Metadata source labels per photo (`PhotoItem::key -> ["xmp-mwg-rs", ...]`) for diagnostics.
    people_sources: HashMap<String, Vec<String>>,
    /// Library-wide preferred display spelling (`canonical_key -> preferred_label`).
    preferred_names: HashMap<String, String>,
    /// Remembered usage counts from `tags.json` + session edits so autocomplete stays fast
    /// and accurate even before all folders are scanned or when an archive drive is offline.
    registry_counts: HashMap<String, usize>,
    /// Optional path to persistent `tags.json` vocabulary registry.
    registry_path: Option<PathBuf>,
    /// Folders where `.piccraft.json` was malformed on disk (recorded for diagnostics without crashing).
    pub malformed_sidecars: Vec<(PathBuf, String)>,
    /// Damaged sidecars renamed before a save, waiting to be reported to the user.
    pub set_aside_sidecars: Vec<PathBuf>,
    /// Increments on every tag mutation so UI caches invalidate immediately.
    pub generation: u64,
    /// Increments ONLY on explicit user edits or folder sidecar loads (not background
    /// embedded-keyword streaming) so heavy 56k co-occurrence indexes never rebuild mid-click.
    pub user_edit_generation: u64,
    /// Changes whenever `version_entries` may give something else.
    pub versions_generation: u64,
    registry_dirty: bool,
    /// When false (e.g. automated `--screenshot` mode), never write `.piccraft.json` or `tags.json` to disk.
    persist_to_disk: bool,
}

impl Default for TagStore {
    fn default() -> Self {
        Self::new(true)
    }
}

impl TagStore {
    pub fn new(persist_to_disk: bool) -> Self {
        Self::with_registry_path(persist_to_disk, None)
    }

    pub fn new_with_os_registry(persist_to_disk: bool) -> Self {
        let reg = if persist_to_disk {
            default_tag_registry_path()
        } else {
            None
        };
        Self::with_registry_path(persist_to_disk, reg)
    }

    #[cfg(test)]
    pub(crate) fn seed_alt_text_for_benchmark(
        &mut self,
        folder: &Path,
        entries: impl IntoIterator<Item = (String, String)>,
    ) {
        let canon = canonical_folder_key(&normalize_folder_key(folder));
        let mut sidecar = FolderSidecar::default();
        for (filename, alt_text) in entries {
            sidecar.photos.insert(
                filename,
                PhotoSidecarEntry {
                    alt_text,
                    ..PhotoSidecarEntry::default()
                },
            );
        }
        self.folders.insert(
            canon,
            LoadedFolderSidecar {
                folder_path: folder.to_path_buf(),
                sidecar,
                newer_schema_version: None,
            },
        );
    }

    pub fn with_registry_path(persist_to_disk: bool, registry_path: Option<PathBuf>) -> Self {
        let mut store = Self {
            folders: HashMap::new(),
            sidecar_stamps: HashMap::new(),
            marks_generation: 0,
            embedded_keywords: HashMap::new(),
            imported_people: HashMap::new(),
            people_sources: HashMap::new(),
            preferred_names: HashMap::new(),
            registry_counts: HashMap::new(),
            registry_path,
            malformed_sidecars: Vec::new(),
            set_aside_sidecars: Vec::new(),
            generation: 1,
            user_edit_generation: 1,
            versions_generation: 1,
            registry_dirty: false,
            persist_to_disk,
        };
        store.load_registry();
        store
    }

    fn load_registry(&mut self) {
        let Some(path) = self.registry_path.as_ref() else {
            return;
        };
        if !path.is_file() {
            return;
        }
        let Ok(raw) = fs::read_to_string(path) else {
            return;
        };
        let Ok(parsed) = serde_json::from_str::<TagRegistryFile>(&raw) else {
            return;
        };
        for entry in parsed.tags {
            if let Some(norm) = normalize_tag_text(&entry.name) {
                let ck = norm.to_lowercase();
                self.preferred_names.entry(ck.clone()).or_insert(norm);
                let count = self.registry_counts.entry(ck).or_insert(0);
                *count = (*count).max(entry.use_count);
            }
        }
    }

    fn save_registry(&self) {
        if !self.persist_to_disk {
            return;
        }
        let Some(path) = self.registry_path.as_ref() else {
            return;
        };
        let mut entries: Vec<TagRegistryEntry> = self
            .preferred_names
            .iter()
            .filter_map(|(ck, name)| {
                let count = *self.registry_counts.get(ck).unwrap_or(&0);
                Some(TagRegistryEntry {
                    name: name.clone(),
                    use_count: count,
                })
            })
            .collect();
        entries.sort_by(|a, b| {
            b.use_count
                .cmp(&a.use_count)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        let reg = TagRegistryFile {
            version: CURRENT_TAG_REGISTRY_VERSION,
            tags: entries,
        };
        if let Ok(json) = serde_json::to_string_pretty(&reg) {
            let _ = atomic_write_text(path, &json);
        }
    }

    /// Ultra-fast O(1) pre-check whether `photo` could possibly have any tags at all
    /// (zero allocations; lets recommendation loops skip untagged photos immediately).
    pub fn photo_may_have_tags(&self, photo: &PhotoItem) -> bool {
        if self.embedded_keywords.contains_key(photo.file_key())
            || self.imported_people.contains_key(photo.file_key())
        {
            return true;
        }
        match &photo.source {
            PhotoSource::Disk(_) => !self.folders.is_empty(),
        }
    }

    pub fn flush_registry_if_dirty(&mut self) {
        if self.registry_dirty {
            self.registry_dirty = false;
            self.save_registry();
        }
    }

    fn bump_user_generation(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.user_edit_generation = self.user_edit_generation.wrapping_add(1);
    }

    /// Registers a batch of read-only embedded XMP/IPTC/EXIF keywords discovered during
    /// thumbnail generation or loaded from `library-index.json`. Never modifies original files
    /// or `.piccraft.json` sidecars.
    pub fn set_embedded_keywords_batch(&mut self, batch: Vec<(String, Vec<String>)>) -> bool {
        let mut any_changed = false;
        let mut registry_dirty = false;
        for (photo_key, raw_list) in batch {
            let mut cleaned = Vec::new();
            let mut seen = HashSet::new();
            for raw in raw_list {
                if let Some(norm) = normalize_tag_text(&raw) {
                    let ck = norm.to_lowercase();
                    if seen.insert(ck.clone()) {
                        let is_new_vocab = !self.preferred_names.contains_key(&ck);
                        let disp = self
                            .preferred_names
                            .entry(ck.clone())
                            .or_insert(norm)
                            .clone();
                        if is_new_vocab {
                            registry_dirty = true;
                        }
                        self.registry_counts.entry(ck).or_insert(1);
                        cleaned.push(disp);
                    }
                }
            }
            if cleaned.is_empty() {
                continue;
            }
            let changed = self
                .embedded_keywords
                .get(&photo_key)
                .map(|prev| prev != &cleaned)
                .unwrap_or(true);
            if changed {
                self.embedded_keywords.insert(photo_key, cleaned);
                any_changed = true;
            }
        }
        if any_changed {
            self.generation = self.generation.wrapping_add(1);
            if registry_dirty {
                // Defer writing `tags.json` until idle/exit so background keyword batches never
                // stall the UI thread with synchronous disk writes during interactive clicks.
                self.registry_dirty = true;
            }
        }
        any_changed
    }

    /// Like `set_embedded_keywords_batch`, for files that were read again: a photo that no
    /// longer has any keywords loses the old ones.
    pub fn replace_embedded_keywords_batch(&mut self, batch: Vec<(String, Vec<String>)>) {
        let (empty, full): (Vec<_>, Vec<_>) = batch.into_iter().partition(|(_, k)| k.is_empty());
        for (key, _) in empty {
            if self.embedded_keywords.remove(&key).is_some() {
                self.generation = self.generation.wrapping_add(1);
            }
        }
        self.set_embedded_keywords_batch(full);
    }

    /// A photo's caption, stars and flag, reading its folder's `.piccraft.json` first if needed.
    pub fn file_comparable(&mut self, photo: &PhotoItem) -> (String, u8, PhotoFlag) {
        self.ensure_photo_sidecar_loaded(photo);
        let (rating, flag) = self.rating_and_flag(photo);
        (self.caption_for_photo(photo), rating, flag)
    }

    /// Takes stars and Pick or Reject from files (`None` leaves that one alone). Saves each
    /// folder's `.piccraft.json` once.
    pub fn set_file_marks_batch(&mut self, items: &[(PhotoItem, Option<u8>, Option<PhotoFlag>)]) {
        let mut folders = HashSet::new();
        for (photo, new_rating, new_flag) in items {
            self.ensure_photo_sidecar_loaded(photo);
            let (rating, flag) = self.rating_and_flag(photo);
            let wanted = (new_rating.map_or(rating, |r| r.min(MAX_RATING)), new_flag.unwrap_or(flag));
            if wanted == (rating, flag) {
                continue;
            }
            let PhotoSource::Disk(path) = &photo.source;
            let Some(parent) = path.parent() else {
                continue;
            };
            let canon = canonical_folder_key(&normalize_folder_key(parent));
            let loaded = self.folders.entry(canon.clone()).or_insert_with(|| LoadedFolderSidecar {
                folder_path: parent.to_path_buf(),
                sidecar: FolderSidecar::default(),
                newer_schema_version: None,
            });
            let name = resolve_or_insert_filename_key(&loaded.sidecar, &photo.filename);
            let entry = loaded.sidecar.photos.entry(name).or_default();
            (entry.rating, entry.flag) = wanted;
            folders.insert(canon);
        }
        if !folders.is_empty() {
            self.marks_generation = self.marks_generation.wrapping_add(1);
        }
        for canon in &folders {
            let _ = self.save_folder_sidecar(canon);
        }
    }

    /// Registers a batch of read-only imported people/person names (`(photo_key, names, sources)`)
    /// discovered from XMP face/person metadata or Picasa `.picasa.ini` `[Contacts2]`.
    /// Never modifies original photo files, `.picasa.ini`, or `.piccraft.json`.
    pub fn set_imported_people_batch(
        &mut self,
        batch: Vec<(String, Vec<String>, Vec<String>)>,
    ) -> bool {
        let mut any_changed = false;
        let mut registry_dirty = false;
        for (photo_key, raw_people, raw_sources) in batch {
            let mut cleaned = Vec::new();
            let mut seen = HashSet::new();
            for raw in raw_people {
                if let Some(norm) = normalize_tag_text(&raw) {
                    let ck = norm.to_lowercase();
                    if seen.insert(ck.clone()) {
                        let is_new_vocab = !self.preferred_names.contains_key(&ck);
                        let disp = self
                            .preferred_names
                            .entry(ck.clone())
                            .or_insert(norm)
                            .clone();
                        if is_new_vocab {
                            registry_dirty = true;
                        }
                        self.registry_counts.entry(ck).or_insert(1);
                        cleaned.push(disp);
                    }
                }
            }
            if cleaned.is_empty() {
                continue;
            }
            let people_changed = self
                .imported_people
                .get(&photo_key)
                .map(|prev| prev != &cleaned)
                .unwrap_or(true);
            if people_changed {
                self.imported_people.insert(photo_key.clone(), cleaned);
                any_changed = true;
            }
            if !raw_sources.is_empty() {
                let entry = self.people_sources.entry(photo_key).or_default();
                for s in raw_sources {
                    if !entry.contains(&s) {
                        entry.push(s);
                    }
                }
            }
        }
        if any_changed {
            self.generation = self.generation.wrapping_add(1);
            if registry_dirty {
                self.registry_dirty = true;
            }
        }
        any_changed
    }

    /// Returns read-only imported people names for `photo` (kept strictly separate from ordinary
    /// embedded keywords and PicCraft `.piccraft.json` sidecar tags).
    #[allow(dead_code)]
    pub fn imported_people_for_photo(&self, photo: &PhotoItem) -> Vec<String> {
        self.imported_people
            .get(photo.file_key())
            .cloned()
            .unwrap_or_default()
    }

    /// Returns diagnostic statistics on imported people metadata (photo count, unique names,
    /// and per-source counts — never exposes face coordinates).
    pub fn people_import_stats(&self) -> PeopleImportStats {
        let mut unique = HashSet::new();
        for names in self.imported_people.values() {
            for n in names {
                if let Some(ck) = canonical_tag_key(n) {
                    unique.insert(ck);
                }
            }
        }
        let mut src_counts: HashMap<String, usize> = HashMap::new();
        for sources in self.people_sources.values() {
            for s in sources {
                *src_counts.entry(s.clone()).or_insert(0) += 1;
            }
        }
        let mut counts_by_source: Vec<(String, usize)> = src_counts.into_iter().collect();
        counts_by_source.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        PeopleImportStats {
            photos_with_people: self.imported_people.len(),
            unique_people_names: unique.len(),
            counts_by_source,
        }
    }

    fn has_readonly_imported_tag(&self, photo_key: &str, target_ck: &str) -> bool {
        let in_emb = self
            .embedded_keywords
            .get(photo_key)
            .map(|list| {
                list.iter()
                    .any(|t| canonical_tag_key(t).as_deref() == Some(target_ck))
            })
            .unwrap_or(false);
        if in_emb {
            return true;
        }
        self.imported_people
            .get(photo_key)
            .map(|list| {
                list.iter()
                    .any(|t| canonical_tag_key(t).as_deref() == Some(target_ck))
            })
            .unwrap_or(false)
    }

    /// Returns ranked auto-completion suggestions for the active tag fragment being typed,
    /// combining the persistent `tags.json` vocabulary and live library tag counts.
    /// Prefix matches rank first, word-boundary matches second, and substring matches third,
    /// breaking ties by popularity then alphabetically.
    #[allow(dead_code)]
    pub fn autocomplete_tags(
        &self,
        raw_input: &str,
        live_photos: &[PhotoItem],
        excluded_tags: &HashSet<String>,
        max_results: usize,
    ) -> Vec<AutocompleteSuggestion> {
        if max_results == 0 || normalize_tag_text(active_tag_fragment(raw_input)).is_none() {
            return Vec::new();
        }
        let mut live_counts: HashMap<String, usize> = HashMap::new();
        for photo in live_photos {
            if !self.photo_may_have_tags(photo) {
                continue;
            }
            for tag in self.all_effective_tags_for_photo(photo) {
                if let Some(ck) = canonical_tag_key(&tag) {
                    *live_counts.entry(ck).or_insert(0) += 1;
                }
            }
        }
        self.autocomplete_tags_with_counts(raw_input, &live_counts, excluded_tags, max_results)
    }

    /// O(vocabulary_size) auto-completion using precomputed live tag counts (avoids rescanning
    /// tens of thousands of photos while typing in the tag box).
    pub fn autocomplete_tags_with_counts(
        &self,
        raw_input: &str,
        live_counts: &HashMap<String, usize>,
        excluded_tags: &HashSet<String>,
        max_results: usize,
    ) -> Vec<AutocompleteSuggestion> {
        if max_results == 0 {
            return Vec::new();
        }
        let frag_raw = active_tag_fragment(raw_input);
        let Some(frag_norm) = normalize_tag_text(frag_raw) else {
            return Vec::new();
        };
        let frag_lower = frag_norm.to_lowercase();

        let mut already_in_draft = HashSet::new();
        if let Some(pos) = raw_input.rfind([',', ';']) {
            for prior in parse_tag_input(&raw_input[..pos]) {
                already_in_draft.insert(prior.to_lowercase());
            }
        }

        let mut scored: Vec<(u8, usize, AutocompleteSuggestion)> = Vec::new();
        for (ck, disp) in &self.preferred_names {
            if excluded_tags.contains(ck) || already_in_draft.contains(ck) {
                continue;
            }
            if disp == &frag_norm {
                continue;
            }
            let tier = if ck.starts_with(&frag_lower) {
                0u8
            } else if ck
                .split(|c: char| !c.is_alphanumeric())
                .any(|w| w.starts_with(&frag_lower))
            {
                1u8
            } else if ck.contains(&frag_lower) {
                2u8
            } else {
                continue;
            };

            let live = *live_counts.get(ck).unwrap_or(&0);
            let reg = *self.registry_counts.get(ck).unwrap_or(&0);
            let rank_count = live.max(reg);
            scored.push((
                tier,
                rank_count,
                AutocompleteSuggestion {
                    display_name: disp.clone(),
                    canonical_key: ck.clone(),
                    photo_count: live,
                },
            ));
        }

        scored.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| a.2.canonical_key.cmp(&b.2.canonical_key))
        });
        scored
            .into_iter()
            .take(max_results)
            .map(|(_, _, s)| s)
            .collect()
    }

    /// Drops the loaded metadata for `root` and everything inside it, so it is read from disk
    /// again. Used after those files were rewritten outside the tag store.
    pub fn forget_folders_within(&mut self, root: &Path) {
        self.versions_generation += 1;
        let root = canonical_folder_key(&normalize_folder_key(root));
        self.folders
            .retain(|canon, _| !crate::model::canonical_key_is_within(canon, &root));
        self.sidecar_stamps
            .retain(|canon, _| !crate::model::canonical_key_is_within(canon, &root));
        self.generation = self.generation.wrapping_add(1);
        self.marks_generation = self.marks_generation.wrapping_add(1);
        self.bump_user_generation();
    }

    /// Drops the loaded metadata for every folder outside `root`, so renaming or deleting a tag
    /// in Sample Gallery Only mode cannot change the user's own photos.
    pub fn forget_folders_outside(&mut self, root: &Path) {
        self.versions_generation += 1;
        let root = canonical_folder_key(&normalize_folder_key(root));
        self.folders
            .retain(|canon, _| crate::model::canonical_key_is_within(canon, &root));
        self.sidecar_stamps
            .retain(|canon, _| crate::model::canonical_key_is_within(canon, &root));
        self.generation = self.generation.wrapping_add(1);
        self.marks_generation = self.marks_generation.wrapping_add(1);
        self.bump_user_generation();
    }

    /// Loads `<folder>/.piccraft.json` for every unique disk folder represented in `photos`.
    /// Existing loaded folders are reloaded cleanly from disk only if not already loaded, or
    /// refreshed when `force_reload` is true.
    pub fn load_for_photos(&mut self, photos: &[PhotoItem], force_reload: bool) {
        self.versions_generation += 1;
        let mut unique_folders: HashMap<String, PathBuf> = HashMap::new();
        for photo in photos {
            let PhotoSource::Disk(path) = &photo.source;
            if let Some(parent) = path.parent() {
                let norm = normalize_folder_key(parent);
                let canon = canonical_folder_key(&norm);
                unique_folders
                    .entry(canon)
                    .or_insert_with(|| parent.to_path_buf());
            }
        }

        if force_reload {
            self.malformed_sidecars.clear();
        }

        let mut loaded_any = false;
        for (canon, folder_path) in unique_folders {
            if !force_reload && self.folders.contains_key(&canon) {
                continue;
            }
            let sidecar_path = folder_path.join(SIDECAR_FILENAME);
            if !sidecar_path.is_file() {
                if force_reload {
                    self.folders.remove(&canon);
                }
                self.sidecar_stamps.insert(canon, None);
                continue;
            }
            match fs::read_to_string(&sidecar_path) {
                Ok(raw) => match parse_and_migrate_sidecar(&raw) {
                    Ok((sidecar, outcome)) => {
                        let newer_schema_version = match outcome {
                            SidecarLoadOutcome::NewerVersion(v) => Some(v),
                            _ => None,
                        };
                        for entry in sidecar.photos.values() {
                            for tag in &entry.tags {
                                if let Some(ck) = canonical_tag_key(tag) {
                                    self.preferred_names
                                        .entry(ck.clone())
                                        .or_insert_with(|| tag.clone());
                                    *self.registry_counts.entry(ck).or_insert(0) += 1;
                                }
                            }
                        }
                        self.folders.insert(
                            canon.clone(),
                            LoadedFolderSidecar {
                                folder_path,
                                sidecar,
                                newer_schema_version,
                            },
                        );
                        self.sidecar_stamps
                            .insert(canon.clone(), crate::file_meta::Stamp::of(&sidecar_path));
                        loaded_any = true;
                    }
                    Err(err) => {
                        self.malformed_sidecars.push((sidecar_path, err));
                    }
                },
                Err(err) => {
                    self.malformed_sidecars
                        .push((sidecar_path, format!("Read error: {}", err)));
                }
            }
        }

        if loaded_any || force_reload {
            if loaded_any {
                self.save_registry();
                self.registry_dirty = false;
            }
            self.bump_user_generation();
        }
    }

    /// Applies `.piccraft.json` sidecars previously parsed on a background worker thread without
    /// doing any disk I/O on the UI thread. Preserves any folder sidecars the user already edited
    /// in-memory during startup when `force_reload` is false.
    pub fn apply_preloaded_sidecars(&mut self, batch: PreloadedSidecarBatch, force_reload: bool) {
        self.versions_generation += 1;
        if force_reload {
            self.malformed_sidecars.clear();
        }
        self.malformed_sidecars.extend(batch.malformed);
        for (canon, stamp) in batch.stamps {
            self.sidecar_stamps.insert(canon, stamp);
        }
        let mut loaded_any = false;
        for (canon, loaded) in batch.loaded {
            if !force_reload && self.folders.contains_key(&canon) {
                continue;
            }
            for entry in loaded.sidecar.photos.values() {
                for tag in &entry.tags {
                    if let Some(ck) = canonical_tag_key(tag) {
                        self.preferred_names
                            .entry(ck.clone())
                            .or_insert_with(|| tag.clone());
                        *self.registry_counts.entry(ck).or_insert(0) += 1;
                    }
                }
            }
            let stamp = crate::file_meta::Stamp::of(&loaded.folder_path.join(SIDECAR_FILENAME));
            self.sidecar_stamps.insert(canon.clone(), stamp);
            self.folders.insert(canon, loaded);
            loaded_any = true;
        }
        if loaded_any || force_reload {
            // Loaded sidecars carry ratings and flags, so the Marks filter must look again.
            self.marks_generation = self.marks_generation.wrapping_add(1);
            if loaded_any {
                self.registry_dirty = true;
            }
            self.bump_user_generation();
        }
    }

    /// Returns true when a loaded folder's `.piccraft.json` has changed outside PicCraft. The
    /// comparison uses only file metadata; JSON is reread later by background hydration.
    pub fn sidecar_changed(&self, folder: &Path) -> bool {
        let canon = canonical_folder_key(&normalize_folder_key(folder));
        let Some(previous) = self.sidecar_stamps.get(&canon) else {
            return false;
        };
        let current = crate::file_meta::Stamp::of(&folder.join(SIDECAR_FILENAME));
        &current != previous
    }

    /// Drops exactly one loaded folder sidecar after an external edit. The next background
    /// hydration reloads it and bumps the normal search generation through the usual load path.
    pub fn forget_sidecar_folder(&mut self, folder: &Path) {
        self.versions_generation += 1;
        let canon = canonical_folder_key(&normalize_folder_key(folder));
        self.folders.remove(&canon);
        self.sidecar_stamps.remove(&canon);
        self.generation = self.generation.wrapping_add(1);
        self.marks_generation = self.marks_generation.wrapping_add(1);
        self.bump_user_generation();
    }

    /// Migrates a single moved photo's `.piccraft.json` sidecar entry (tags, hidden_tags,
    /// starred, caption, edits, extra fields) from `old_path`'s folder to `new_path`'s folder
    /// while preserving all unrelated entries in both sidecars, and relocates in-memory
    /// embedded keywords and imported people records cleanly.
    /// Call ONLY after the filesystem move succeeded.
    #[cfg(test)]
    pub fn migrate_moved_photo(&mut self, old_path: &Path, new_path: &Path) -> bool {
        self.migrate_moved_photos([(old_path, new_path)])
    }

    /// `migrate_moved_photo` for many photos, given as `(old, new)`, saving each folder once.
    pub fn migrate_moved_photos<'a>(
        &mut self,
        moves: impl IntoIterator<Item = (&'a Path, &'a Path)>,
    ) -> bool {
        let mut changed = false;
        let (mut gained, mut lost) = (HashSet::new(), HashSet::new());
        for (old_path, new_path) in moves {
            changed |= self.migrate_one(old_path, new_path, &mut gained, &mut lost);
        }
        // Folders that gained photos first: if this is cut short, the data is in both places.
        for canon in gained.iter().chain(lost.difference(&gained)) {
            let _ = self.save_folder_sidecar(canon);
        }
        if changed {
            self.bump_user_generation();
        }
        changed
    }

    fn migrate_one(
        &mut self,
        old_path: &Path,
        new_path: &Path,
        gained: &mut HashSet<String>,
        lost: &mut HashSet<String>,
    ) -> bool {
        let old_key = old_path.to_string_lossy().to_string();
        let new_key = new_path.to_string_lossy().to_string();
        let mut changed = false;

        if let Some(kw) = self.embedded_keywords.remove(&old_key) {
            self.embedded_keywords.insert(new_key.clone(), kw);
            changed = true;
        }
        if let Some(ppl) = self.imported_people.remove(&old_key) {
            self.imported_people.insert(new_key.clone(), ppl);
            changed = true;
        }
        if let Some(src) = self.people_sources.remove(&old_key) {
            self.people_sources.insert(new_key.clone(), src);
            changed = true;
        }

        let (Some(old_parent), Some(new_parent), Some(old_fname), Some(new_fname)) = (
            old_path.parent(),
            new_path.parent(),
            old_path.file_name().map(|n| n.to_string_lossy().to_string()),
            new_path.file_name().map(|n| n.to_string_lossy().to_string()),
        ) else {
            return changed;
        };

        let old_canon = canonical_folder_key(&normalize_folder_key(old_parent));
        let new_canon = canonical_folder_key(&normalize_folder_key(new_parent));

        // Ensure both source and destination sidecars are loaded from disk if present.
        self.ensure_folder_sidecar_loaded(old_parent, &old_canon);
        self.ensure_folder_sidecar_loaded(new_parent, &new_canon);

        let extracted = if let Some(src_loaded) = self.folders.get_mut(&old_canon) {
            if let Some(fname_key) = find_filename_key(&src_loaded.sidecar, &old_fname) {
                src_loaded.sidecar.photos.remove(&fname_key)
            } else {
                None
            }
        } else {
            None
        };
        // Its virtual versions go along. What another photo of the new name left behind goes.
        let same_photo = old_canon == new_canon && old_fname.to_lowercase() == new_fname.to_lowercase();
        let versions = self.take_versions(&old_canon, &old_fname);
        if !same_photo && !self.take_versions(&new_canon, &new_fname).is_empty() {
            gained.insert(new_canon.clone());
            changed = true;
        }
        if !versions.is_empty() {
            let loaded = self.folders.entry(new_canon.clone()).or_insert_with(|| LoadedFolderSidecar {
                folder_path: new_parent.to_path_buf(),
                sidecar: FolderSidecar::default(),
                newer_schema_version: None,
            });
            for (version, mut entry) in versions {
                entry.extra.insert(crate::versions::ENTRY_FIELD.into(), new_fname.clone().into());
                loaded.sidecar.photos.insert(crate::versions::join(&new_fname, &version), entry);
            }
            loaded.sidecar.sanitize();
            gained.insert(new_canon.clone());
            lost.insert(old_canon.clone());
            self.versions_generation += 1;
            changed = true;
        }

        if let Some(entry) = extracted {
            let dst_loaded = self.folders.entry(new_canon.clone()).or_insert_with(|| {
                LoadedFolderSidecar {
                    folder_path: new_parent.to_path_buf(),
                    sidecar: FolderSidecar::default(),
                    newer_schema_version: None,
                }
            });
            let dst_key = resolve_or_insert_filename_key(&dst_loaded.sidecar, &new_fname);
            dst_loaded.sidecar.photos.insert(dst_key, entry);

            gained.insert(new_canon);
            lost.insert(old_canon);
            changed = true;
        }
        changed
    }

    /// Everything PicCraft has saved for a photo, for giving to an upright copy of it, plus the
    /// keywords and people's names imported from its file or from Picasa.
    pub fn data_for_copy(&mut self, photo: &PhotoItem) -> (PhotoSidecarEntry, Vec<String>) {
        self.ensure_photo_sidecar_loaded(photo);
        let canon = canonical_folder_key(&photo.folder_key);
        let mut entry = self
            .folders
            .get(&canon)
            .and_then(|loaded| find_photo_entry(&loaded.sidecar, &photo.filename))
            .cloned()
            .unwrap_or_default();
        entry.rotation = 0; // The copy's pixels are already turned.
        entry.edits = None; // And they have the edits in them.
        entry.extra.remove(crate::versions::ENTRY_FIELD); // It is a photo of its own.
        let mut imported = self.embedded_keywords_for_photo(photo);
        imported.extend(self.imported_people_for_photo(photo));
        (entry, imported)
    }

    /// Saves `data_for_copy` entries for newly created files, writing each folder once.
    pub fn attach_copied_data(&mut self, copies: Vec<(PathBuf, PhotoSidecarEntry)>) {
        let mut touched: HashSet<String> = HashSet::new();
        for (path, entry) in copies {
            let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
                continue;
            };
            let name = name.to_string_lossy();
            let canon = canonical_folder_key(&normalize_folder_key(parent));
            self.ensure_folder_sidecar_loaded(parent, &canon);
            let loaded = self
                .folders
                .entry(canon.clone())
                .or_insert_with(|| LoadedFolderSidecar {
                    folder_path: parent.to_path_buf(),
                    sidecar: FolderSidecar::default(),
                    newer_schema_version: None,
                });
            // Replaces anything left from an earlier file of the same name.
            let key = resolve_or_insert_filename_key(&loaded.sidecar, &name);
            if entry.is_empty() {
                if loaded.sidecar.photos.remove(&key).is_none() {
                    continue;
                }
            } else {
                loaded.sidecar.photos.insert(key, entry);
            }
            touched.insert(canon);
        }
        if touched.is_empty() {
            return;
        }
        for canon in &touched {
            let _ = self.save_folder_sidecar(canon);
        }
        self.bump_user_generation();
    }

    pub(crate) fn ensure_photo_sidecar_loaded(&mut self, photo: &PhotoItem) {
        let PhotoSource::Disk(path) = &photo.source;
        if let Some(parent) = path.parent() {
            let canon = canonical_folder_key(&normalize_folder_key(parent));
            self.ensure_folder_sidecar_loaded(parent, &canon);
        }
    }

    /// Loads a folder's `.piccraft.json` if it isn't loaded yet. Every edit must do this first:
    /// saving rewrites the whole file, so editing an unloaded folder would erase what it holds.
    fn ensure_folder_sidecar_loaded(&mut self, folder_path: &Path, canon: &str) {
        if self.folders.contains_key(canon) {
            return;
        }
        let sidecar_path = folder_path.join(SIDECAR_FILENAME);
        if !sidecar_path.is_file() {
            return;
        }
        if let Ok(raw) = fs::read_to_string(&sidecar_path) {
            if let Ok((sidecar, outcome)) = parse_and_migrate_sidecar(&raw) {
                let newer_schema_version = match outcome {
                    SidecarLoadOutcome::NewerVersion(v) => Some(v),
                    _ => None,
                };
                self.folders.insert(
                    canon.to_string(),
                    LoadedFolderSidecar {
                        folder_path: folder_path.to_path_buf(),
                        sidecar,
                        newer_schema_version,
                    },
                );
                self.sidecar_stamps
                    .insert(canon.to_string(), crate::file_meta::Stamp::of(&sidecar_path));
                self.versions_generation += 1;
            }
        }
    }

    /// Remaps in-memory sidecar folder references and photo-keyed metadata after a folder on disk
    /// is renamed from `old_folder` to `new_folder`.
    pub fn remap_renamed_folder(&mut self, old_folder: &Path, new_folder: &Path) {
        self.versions_generation += 1;
        let old_norm = normalize_folder_key(old_folder);
        let old_canon = canonical_folder_key(&old_norm);

        let remap_path = |p: &Path| -> Option<PathBuf> {
            let p_norm = normalize_folder_key(p);
            let p_canon = canonical_folder_key(&p_norm);
            if p_canon == old_canon {
                return Some(new_folder.to_path_buf());
            }
            if let Some(rest) = p_canon
                .strip_prefix(&old_canon)
                .and_then(|r| r.strip_prefix('/'))
            {
                let mut out = new_folder.to_path_buf();
                for seg in rest.split('/') {
                    if !seg.is_empty() {
                        out.push(seg);
                    }
                }
                return Some(out);
            }
            None
        };

        let old_folders = std::mem::take(&mut self.folders);
        let old_stamps = std::mem::take(&mut self.sidecar_stamps);
        for (canon, mut loaded) in old_folders {
            if let Some(new_p) = remap_path(&loaded.folder_path) {
                let nc = canonical_folder_key(&normalize_folder_key(&new_p));
                loaded.folder_path = new_p;
                self.folders.insert(nc, loaded);
            } else {
                self.folders.insert(canon, loaded);
            }
        }
        for (canon, stamp) in old_stamps {
            let path = PathBuf::from(&canon.replace('/', std::path::MAIN_SEPARATOR_STR));
            let remapped = remap_path(&path)
                .map(|p| canonical_folder_key(&normalize_folder_key(&p)))
                .unwrap_or(canon);
            self.sidecar_stamps.insert(remapped, stamp);
        }

        let remap_key_map = |map: &mut HashMap<String, Vec<String>>| {
            let old_map = std::mem::take(map);
            for (k, v) in old_map {
                let p = PathBuf::from(&k);
                if let Some(new_p) = remap_path(&p) {
                    map.insert(new_p.to_string_lossy().to_string(), v);
                } else {
                    map.insert(k, v);
                }
            }
        };
        remap_key_map(&mut self.embedded_keywords);
        remap_key_map(&mut self.imported_people);
        remap_key_map(&mut self.people_sources);
        self.bump_user_generation();
    }

    pub fn display_name_for_key(&self, canonical_key: &str) -> String {
        self.preferred_names
            .get(canonical_key)
            .cloned()
            .unwrap_or_else(|| canonical_key.to_string())
    }

    /// Returns the PicCraft user-managed tags for `photo` (empty `Vec` if untagged).
    /// Fast-paths in O(1) with zero path parsing when no disk sidecars are loaded.
    /// Returns the photo's `(rating 0..=5, flag)`; `(0, None)` when unrated and unflagged.
    pub fn rating_and_flag(&self, photo: &PhotoItem) -> (u8, PhotoFlag) {
        match &photo.source {
            PhotoSource::Disk(_) => {
                if self.folders.is_empty() {
                    return (0, PhotoFlag::None);
                }
                let canon = canonical_folder_key(&photo.folder_key);
                self.folders
                    .get(&canon)
                    .and_then(|loaded| find_photo_entry(&loaded.sidecar, &photo.filename))
                    .map(|e| (e.rating.min(MAX_RATING), e.flag))
                    .unwrap_or((0, PhotoFlag::None))
            }
        }
    }

    /// Sets a photo's rating and/or flag (`None` leaves that part unchanged) and persists the
    /// folder sidecar. Returns `true` if anything changed. Does not touch tag indexes.
    pub fn set_rating_and_flag(
        &mut self,
        photo: &PhotoItem,
        rating: Option<u8>,
        flag: Option<PhotoFlag>,
    ) -> bool {
        self.ensure_photo_sidecar_loaded(photo);
        let (cur_rating, cur_flag) = self.rating_and_flag(photo);
        let new_rating = rating.map(|r| r.min(MAX_RATING)).unwrap_or(cur_rating);
        let new_flag = flag.unwrap_or(cur_flag);
        if (new_rating, new_flag) == (cur_rating, cur_flag) {
            return false;
        }
        self.marks_generation = self.marks_generation.wrapping_add(1);
        match &photo.source {
            PhotoSource::Disk(path) => {
                let Some(parent) = path.parent() else {
                    return false;
                };
                let canon = canonical_folder_key(&normalize_folder_key(parent));
                let loaded = self
                    .folders
                    .entry(canon.clone())
                    .or_insert_with(|| LoadedFolderSidecar {
                        folder_path: parent.to_path_buf(),
                        sidecar: FolderSidecar::default(),
                        newer_schema_version: None,
                    });
                let key_name = resolve_or_insert_filename_key(&loaded.sidecar, &photo.filename);
                let entry = loaded.sidecar.photos.entry(key_name).or_default();
                entry.rating = new_rating;
                entry.flag = new_flag;
                let _ = self.save_folder_sidecar(&canon);
            }
        }
        true
    }

    /// Returns the photo's saved rotation in 90-degree clockwise steps (`0..=3`).
    pub fn rotation_for_photo(&self, photo: &PhotoItem) -> u8 {
        match &photo.source {
            PhotoSource::Disk(_) => {
                if self.folders.is_empty() {
                    return 0;
                }
                let canon = canonical_folder_key(&photo.folder_key);
                self.folders
                    .get(&canon)
                    .and_then(|loaded| find_photo_entry(&loaded.sidecar, &photo.filename))
                    .map(|e| e.rotation % 4)
                    .unwrap_or(0)
            }
        }
    }

    /// Photos in loaded folders that have a saved rotation, as `(full path, steps)`.
    pub fn saved_rotations(&self) -> Vec<(String, u8)> {
        let mut out: Vec<(String, u8)> = Vec::new();
        for loaded in self.folders.values() {
            for (name, entry) in &loaded.sidecar.photos {
                if entry.rotation % 4 != 0 {
                    out.push((
                        loaded.folder_path.join(name).to_string_lossy().to_string(),
                        entry.rotation % 4,
                    ));
                }
            }
        }
        out
    }

    /// Saves a photo's rotation (`steps` is taken modulo 4) in its folder sidecar. Returns `true`
    /// if it changed. Never touches the original file, tag indexes, or search generations.
    pub fn set_rotation(&mut self, photo: &PhotoItem, steps: u8) -> bool {
        let steps = steps % 4;
        self.ensure_photo_sidecar_loaded(photo);
        if self.rotation_for_photo(photo) == steps {
            return false;
        }
        let path = match &photo.source {
            PhotoSource::Disk(path) => path,
        };
        let Some(parent) = path.parent() else {
            return false;
        };
        let canon = canonical_folder_key(&normalize_folder_key(parent));
        let loaded = self
            .folders
            .entry(canon.clone())
            .or_insert_with(|| LoadedFolderSidecar {
                folder_path: parent.to_path_buf(),
                sidecar: FolderSidecar::default(),
                newer_schema_version: None,
            });
        let key_name = resolve_or_insert_filename_key(&loaded.sidecar, &photo.filename);
        let entry = loaded.sidecar.photos.entry(key_name).or_default();
        entry.rotation = steps;
        let _ = self.save_folder_sidecar(&canon);
        true
    }

    /// The photo's saved edits, as `saved_edits.rs` stores them.
    pub fn edits_for_photo(&self, photo: &PhotoItem) -> Option<&serde_json::Value> {
        let loaded = self.folders.get(&canonical_folder_key(&photo.folder_key))?;
        find_photo_entry(&loaded.sidecar, &photo.filename)?.edits.as_ref()
    }

    /// Stores a photo's edits and its rotation together.
    pub fn set_edits(&mut self, photo: &PhotoItem, edits: serde_json::Value, rotation: u8) -> std::io::Result<()> {
        self.ensure_photo_sidecar_loaded(photo);
        let PhotoSource::Disk(path) = &photo.source;
        let Some(parent) = path.parent() else { return Ok(()) };
        let canon = canonical_folder_key(&normalize_folder_key(parent));
        let loaded = self.folders.entry(canon.clone()).or_insert_with(|| LoadedFolderSidecar {
            folder_path: parent.to_path_buf(),
            sidecar: FolderSidecar::default(),
            newer_schema_version: None,
        });
        let key = resolve_or_insert_filename_key(&loaded.sidecar, &photo.filename);
        let entry = loaded.sidecar.photos.entry(key).or_default();
        entry.edits = Some(edits);
        entry.rotation = rotation % 4;
        self.save_folder_sidecar(&canon)
    }

    /// Takes the entries of a photo's versions out of a loaded folder, with the versions' names.
    fn take_versions(&mut self, canon: &str, photo: &str) -> Vec<(String, PhotoSidecarEntry)> {
        let Some(loaded) = self.folders.get_mut(canon) else { return Vec::new() };
        let names: Vec<(String, String)> = loaded.sidecar.photos.iter()
            .filter(|(_, entry)| entry.is_version())
            .filter_map(|(name, _)| Some((name.clone(), crate::versions::part(name, photo)?.to_string())))
            .collect();
        if names.is_empty() { return Vec::new(); }
        let taken = names.into_iter()
            .filter_map(|(name, version)| Some((version, loaded.sidecar.photos.remove(&name)?)))
            .collect();
        loaded.sidecar.sanitize();
        self.versions_generation += 1;
        taken
    }

    /// Every virtual version in the loaded folders: the folder, the photo's name, the version's name
    /// and its edits. Its photo may be gone.
    pub fn version_entries(&self) -> impl Iterator<Item = (&Path, &str, &str, Option<&serde_json::Value>)> {
        self.folders.values().flat_map(|loaded| {
            loaded.sidecar.photos.iter().filter_map(|(name, entry)| {
                let photo = entry.extra.get(crate::versions::ENTRY_FIELD)?.as_str()?;
                Some((loaded.folder_path.as_path(), photo, crate::versions::part(name, photo)?, entry.edits.as_ref()))
            })
        })
    }

    /// Adds a version that starts with everything the photo has now. Returns its name: `wanted`, or
    /// the first number that is free.
    pub fn add_version(&mut self, photo: &PhotoItem, wanted: Option<&str>, edits: serde_json::Value) -> Result<String, String> {
        self.ensure_photo_sidecar_loaded(photo);
        let PhotoSource::Disk(path) = &photo.source;
        let parent = path.parent().ok_or("The photo has no folder")?;
        let canon = canonical_folder_key(&normalize_folder_key(parent));
        let base = photo.file_name().to_string();
        let taken = |version: &str| {
            let name = crate::versions::join(&base, version);
            self.folders.get(&canon).is_some_and(|l| find_photo_entry(&l.sidecar, &name).is_some()) || parent.join(name).exists()
        };
        let version = match wanted {
            Some(name) if taken(name) => return Err("The photo has a version with that name already.".into()),
            Some(name) => name.to_string(),
            None => (2..).map(|n| format!("version {n}")).find(|name| !taken(name)).unwrap_or_default(),
        };
        let loaded = self.folders.entry(canon.clone()).or_insert_with(|| LoadedFolderSidecar {
            folder_path: parent.to_path_buf(),
            sidecar: FolderSidecar::default(),
            newer_schema_version: None,
        });
        let mut entry = find_photo_entry(&loaded.sidecar, &photo.filename).cloned().unwrap_or_default();
        entry.edits = Some(edits);
        entry.extra.insert(crate::versions::ENTRY_FIELD.into(), base.clone().into());
        let name = crate::versions::join(&base, &version);
        loaded.sidecar.photos.insert(name.clone(), entry);
        loaded.sidecar.sanitize();
        if let Err(e) = self.save_folder_sidecar(&canon) {
            // Not saved, so it must not look as if it were.
            if let Some(loaded) = self.folders.get_mut(&canon) {
                loaded.sidecar.photos.remove(&name);
                loaded.sidecar.sanitize();
            }
            return Err(format!("The version could not be saved: {e}"));
        }
        self.versions_changed();
        Ok(version)
    }

    pub fn rename_version(&mut self, photo: &PhotoItem, name: &str) -> Result<(), String> {
        let canon = canonical_folder_key(&photo.folder_key);
        let new = crate::versions::join(photo.file_name(), name);
        let loaded = self.folders.get_mut(&canon).filter(|_| photo.is_version()).ok_or("The version is gone")?;
        let old = find_filename_key(&loaded.sidecar, &photo.filename).ok_or("The version is gone")?;
        // Changing only capitals is not a clash.
        if find_filename_key(&loaded.sidecar, &new).is_some_and(|k| k != old) { return Err("The photo has a version with that name already.".into()); }
        let mut swap = |from: &str, to: &str| {
            if let Some(entry) = loaded.sidecar.photos.remove(from) { loaded.sidecar.photos.insert(to.to_string(), entry); }
            loaded.sidecar.sanitize();
        };
        swap(&old, &new);
        if let Err(e) = self.save_folder_sidecar(&canon) {
            if let Some(loaded) = self.folders.get_mut(&canon) {
                if let Some(entry) = loaded.sidecar.photos.remove(&new) { loaded.sidecar.photos.insert(old, entry); }
                loaded.sidecar.sanitize();
            }
            return Err(format!("The new name could not be saved: {e}"));
        }
        self.versions_changed();
        Ok(())
    }

    /// Removes these versions and everything saved for them. Photos among them are left alone.
    /// Returns why a folder could not be saved, if one couldn't.
    pub fn remove_versions(&mut self, versions: &[PhotoItem]) -> Result<(), String> {
        let mut folders = HashSet::new();
        for photo in versions.iter().filter(|p| p.is_version()) {
            let canon = canonical_folder_key(&photo.folder_key);
            let Some(loaded) = self.folders.get_mut(&canon) else { continue };
            let Some(name) = find_filename_key(&loaded.sidecar, &photo.filename) else { continue };
            if !loaded.sidecar.photos.get(&name).is_some_and(PhotoSidecarEntry::is_version) { continue; }
            loaded.sidecar.photos.remove(&name);
            loaded.sidecar.sanitize();
            folders.insert(canon);
        }
        let mut result = Ok(());
        for canon in &folders {
            if let Err(e) = self.save_folder_sidecar(canon) { result = Err(e.to_string()); }
        }
        self.versions_changed();
        result
    }

    fn versions_changed(&mut self) {
        self.versions_generation += 1;
        self.marks_generation = self.marks_generation.wrapping_add(1);
        self.bump_user_generation();
    }

    /// Returns the photo's caption (empty when it has none).
    pub fn caption_for_photo(&self, photo: &PhotoItem) -> String {
        self.entry_text(photo, |e| &e.caption)
    }

    /// Sets (or, when blank, clears) a photo's caption and persists the folder sidecar.
    /// Returns `true` if the stored caption changed. Does not touch tag indexes.
    pub fn set_caption(&mut self, photo: &PhotoItem, caption: &str) -> bool {
        let changed = self.set_entry_text(photo, caption, |e| &mut e.caption);
        if changed {
            // Captions are searchable, so refresh the search snapshot (no tag-edit generation bump).
            self.generation = self.generation.wrapping_add(1);
        }
        changed
    }

    /// Returns the photo's alt text (empty when it has none).
    pub fn alt_text_for_photo(&self, photo: &PhotoItem) -> String {
        self.entry_text(photo, |e| &e.alt_text)
    }

    /// Sets (or, when blank, clears) a photo's alt text and persists the folder sidecar.
    /// Returns `true` if it changed. There is no length limit.
    pub fn set_alt_text(&mut self, photo: &PhotoItem, alt_text: &str) -> bool {
        let changed = self.set_entry_text(photo, alt_text, |e| &mut e.alt_text);
        if changed {
            // Alt text is searchable, but remains separate from ordinary tag generation.
            self.generation = self.generation.wrapping_add(1);
        }
        changed
    }

    fn entry_text(&self, photo: &PhotoItem, field: fn(&PhotoSidecarEntry) -> &String) -> String {
        match &photo.source {
            PhotoSource::Disk(_) => {
                if self.folders.is_empty() {
                    return String::new();
                }
                let canon = canonical_folder_key(&photo.folder_key);
                self.folders
                    .get(&canon)
                    .and_then(|loaded| find_photo_entry(&loaded.sidecar, &photo.filename))
                    .map(|e| field(e).clone())
                    .unwrap_or_default()
            }
        }
    }

    /// Stores trimmed text in one field of the photo's sidecar entry. Returns `true` if it changed.
    /// Stores captions read from the photos' own files, replacing what PicCraft had (decided by
    /// the owner, 2026-12-20; handling a caption changed in both places comes later). Saves each
    /// folder's `.piccraft.json` once. Returns how many captions changed.
    pub fn set_file_captions_batch(&mut self, items: &[(PhotoItem, String)]) -> usize {
        let mut folders = HashSet::new();
        let mut changed = 0;
        for (photo, caption) in items {
            if let Some(canon) = self.change_entry_text(photo, caption, |e| &mut e.caption) {
                folders.insert(canon);
                changed += 1;
            }
        }
        for canon in &folders {
            let _ = self.save_folder_sidecar(canon);
        }
        if changed > 0 {
            self.generation = self.generation.wrapping_add(1);
        }
        changed
    }

    fn set_entry_text(
        &mut self,
        photo: &PhotoItem,
        text: &str,
        field: fn(&mut PhotoSidecarEntry) -> &mut String,
    ) -> bool {
        match self.change_entry_text(photo, text, field) {
            Some(canon) => {
                let _ = self.save_folder_sidecar(&canon);
                true
            }
            None => false,
        }
    }

    /// Changes one text field in memory; returns the folder to save, or `None` if nothing changed.
    fn change_entry_text(
        &mut self,
        photo: &PhotoItem,
        text: &str,
        field: fn(&mut PhotoSidecarEntry) -> &mut String,
    ) -> Option<String> {
        let text = text.trim();
        self.ensure_photo_sidecar_loaded(photo);
        match &photo.source {
            PhotoSource::Disk(path) => {
                let parent = path.parent()?;
                let canon = canonical_folder_key(&normalize_folder_key(parent));
                let mut current = self
                    .folders
                    .get(&canon)
                    .and_then(|loaded| find_photo_entry(&loaded.sidecar, &photo.filename))
                    .cloned()
                    .unwrap_or_default();
                if field(&mut current).as_str() == text {
                    return None;
                }
                let loaded = self
                    .folders
                    .entry(canon.clone())
                    .or_insert_with(|| LoadedFolderSidecar {
                        folder_path: parent.to_path_buf(),
                        sidecar: FolderSidecar::default(),
                        newer_schema_version: None,
                    });
                let key_name = resolve_or_insert_filename_key(&loaded.sidecar, &photo.filename);
                let entry = loaded.sidecar.photos.entry(key_name).or_default();
                *field(entry) = text.to_string();
                Some(canon)
            }
        }
    }

    pub fn tags_for_photo(&self, photo: &PhotoItem) -> Vec<String> {
        match &photo.source {
            PhotoSource::Disk(_) => {
                if self.folders.is_empty() {
                    return Vec::new();
                }
                let canon = canonical_folder_key(&photo.folder_key);
                let Some(loaded) = self.folders.get(&canon) else {
                    return Vec::new();
                };
                find_photo_entry(&loaded.sidecar, &photo.filename)
                    .map(|e| e.tags.clone())
                    .unwrap_or_default()
            }
        }
    }

    /// Returns read-only embedded XMP/IPTC/EXIF keywords for `photo` (strictly separate from
    /// PicCraft's `.piccraft.json` tags).
    #[allow(dead_code)]
    pub fn embedded_keywords_for_photo(&self, photo: &PhotoItem) -> Vec<String> {
        self.embedded_keywords
            .get(photo.file_key())
            .cloned()
            .unwrap_or_default()
    }

    fn hidden_tag_keys_for_photo(&self, photo: &PhotoItem) -> HashSet<String> {
        if self.folders.is_empty() {
            return HashSet::new();
        }
        let canon = canonical_folder_key(&photo.folder_key);
        if let Some(loaded) = self.folders.get(&canon) {
            if let Some(entry) = find_photo_entry(&loaded.sidecar, &photo.filename) {
                return entry
                    .hidden_tags
                    .iter()
                    .filter_map(|t| canonical_tag_key(t))
                    .collect();
            }
        }
        HashSet::new()
    }

    /// Returns the unified deduplicated tag list for `photo` (user sidecar tags + ordinary
    /// embedded keywords + imported people names, minus any non-destructively suppressed `hidden_tags`).
    pub fn all_effective_tags_for_photo(&self, photo: &PhotoItem) -> Vec<String> {
        let mut out = self.tags_for_photo(photo);
        let mut seen: HashSet<String> = out.iter().filter_map(|t| canonical_tag_key(t)).collect();
        let emb_opt = self.embedded_keywords.get(photo.file_key());
        let ppl_opt = self.imported_people.get(photo.file_key());
        if emb_opt.is_some() || ppl_opt.is_some() {
            let hidden = self.hidden_tag_keys_for_photo(photo);
            if let Some(emb) = emb_opt {
                for kw in emb {
                    if let Some(ck) = canonical_tag_key(kw) {
                        if !hidden.contains(&ck) && seen.insert(ck) {
                            out.push(kw.clone());
                        }
                    }
                }
            }
            if let Some(ppl) = ppl_opt {
                for person in ppl {
                    if let Some(ck) = canonical_tag_key(person) {
                        if !hidden.contains(&ck) && seen.insert(ck) {
                            out.push(person.clone());
                        }
                    }
                }
            }
        }
        out
    }

    /// Returns ordinary tags for `photo` (PicCraft sidecar tags + ordinary embedded keywords,
    /// minus `hidden_tags`), excluding people-only imported names so Search Options can filter
    /// ordinary tags/keywords independently from People tags.
    pub fn ordinary_tags_for_photo(&self, photo: &PhotoItem) -> Vec<String> {
        let mut out = self.tags_for_photo(photo);
        let mut seen: HashSet<String> = out.iter().filter_map(|t| canonical_tag_key(t)).collect();
        if let Some(emb) = self.embedded_keywords.get(photo.file_key()) {
            let hidden = self.hidden_tag_keys_for_photo(photo);
            for kw in emb {
                if let Some(ck) = canonical_tag_key(kw) {
                    if !hidden.contains(&ck) && seen.insert(ck) {
                        out.push(kw.clone());
                    }
                }
            }
        }
        out
    }

    /// Returns effective imported people names for `photo` (minus any non-destructively suppressed
    /// `hidden_tags`) so Search Options can filter People independently from ordinary keywords.
    pub fn effective_people_for_photo(&self, photo: &PhotoItem) -> Vec<String> {
        let Some(ppl) = self.imported_people.get(photo.file_key()) else {
            return Vec::new();
        };
        let hidden = self.hidden_tag_keys_for_photo(photo);
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for person in ppl {
            if let Some(ck) = canonical_tag_key(person) {
                if !hidden.contains(&ck) && seen.insert(ck) {
                    out.push(person.clone());
                }
            }
        }
        out
    }

    pub fn photo_matches_ordinary_tag(
        &self,
        photo: &PhotoItem,
        query_lower: &str,
        exact_full: bool,
    ) -> bool {
        if query_lower.is_empty() {
            return false;
        }
        self.ordinary_tags_for_photo(photo)
            .iter()
            .any(|t| token_aware_matches(&t.to_lowercase(), query_lower, exact_full))
    }

    pub fn photo_matches_people(
        &self,
        photo: &PhotoItem,
        query_lower: &str,
        exact_full: bool,
    ) -> bool {
        if query_lower.is_empty() {
            return false;
        }
        self.effective_people_for_photo(photo)
            .iter()
            .any(|p| token_aware_matches(&p.to_lowercase(), query_lower, exact_full))
    }

    pub fn photo_has_tag(&self, photo: &PhotoItem, canonical_key: &str) -> bool {
        self.all_effective_tags_for_photo(photo)
            .iter()
            .any(|t| canonical_tag_key(t).as_deref() == Some(canonical_key))
    }

    /// Computes tag counts over the currently present library photos.
    pub fn summarize_tags(&self, photos: &[PhotoItem]) -> Vec<TagSummary> {
        self.summarize_tags_iter(photos.iter())
    }

    /// Computes tag counts over any iterator of photo references (e.g., active search results)
    /// without cloning `PhotoItem`s.
    pub fn summarize_tags_iter<'a, I>(&self, photos: I) -> Vec<TagSummary>
    where
        I: IntoIterator<Item = &'a PhotoItem>,
    {
        if self.folders.is_empty()
            && self.embedded_keywords.is_empty()
            && self.imported_people.is_empty()
        {
            return Vec::new();
        }
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut piccraft_keys: HashSet<String> = HashSet::new();
        let mut first_display: HashMap<String, String> = HashMap::new();
        let has_disk_sidecars = !self.folders.is_empty();
        let has_embedded = !self.embedded_keywords.is_empty();
        let has_people = !self.imported_people.is_empty();
        // Avoid repeated path normalization when thousands of photos live in the same folder.
        let mut folder_canon_cache: HashMap<&str, Option<&FolderSidecar>> = HashMap::new();

        for photo in photos {
            let mut per_photo_seen: HashSet<String> = HashSet::new();
            let mut hidden_keys: Option<HashSet<String>> = None;

            // 1. User sidecar / sample tags
            match &photo.source {
                PhotoSource::Disk(_) if has_disk_sidecars => {
                    let sidecar_opt = *folder_canon_cache
                        .entry(photo.folder_key.as_str())
                        .or_insert_with(|| {
                            let canon = canonical_folder_key(&photo.folder_key);
                            self.folders.get(&canon).map(|l| &l.sidecar)
                        });
                    if let Some(sidecar) = sidecar_opt {
                        if let Some(entry) = find_photo_entry(sidecar, &photo.filename) {
                            if !entry.hidden_tags.is_empty() {
                                hidden_keys = Some(
                                    entry
                                        .hidden_tags
                                        .iter()
                                        .filter_map(|t| canonical_tag_key(t))
                                        .collect(),
                                );
                            }
                            for tag in &entry.tags {
                                if let Some(ck) = canonical_tag_key(tag) {
                                    piccraft_keys.insert(ck.clone());
                                    if per_photo_seen.insert(ck.clone()) {
                                        *counts.entry(ck.clone()).or_insert(0) += 1;
                                        first_display.entry(ck).or_insert_with(|| tag.clone());
                                    }
                                }
                            }
                        }
                    }
                }
                _ => {}
            }

            // 2. Embedded keywords (excluding any non-destructively hidden tags)
            if has_embedded {
                if let Some(emb) = self.embedded_keywords.get(photo.file_key()) {
                    for kw in emb {
                        if let Some(ck) = canonical_tag_key(kw) {
                            if hidden_keys
                                .as_ref()
                                .map(|h| h.contains(&ck))
                                .unwrap_or(false)
                            {
                                continue;
                            }
                            if per_photo_seen.insert(ck.clone()) {
                                *counts.entry(ck.clone()).or_insert(0) += 1;
                                first_display.entry(ck).or_insert_with(|| kw.clone());
                            }
                        }
                    }
                }
            }

            // 3. Imported people names (deduplicated against sidecar tags & embedded keywords,
            //    excluding any non-destructively hidden tags)
            if has_people {
                if let Some(ppl) = self.imported_people.get(photo.file_key()) {
                    for person in ppl {
                        if let Some(ck) = canonical_tag_key(person) {
                            if hidden_keys
                                .as_ref()
                                .map(|h| h.contains(&ck))
                                .unwrap_or(false)
                            {
                                continue;
                            }
                            if per_photo_seen.insert(ck.clone()) {
                                *counts.entry(ck.clone()).or_insert(0) += 1;
                                first_display.entry(ck).or_insert_with(|| person.clone());
                            }
                        }
                    }
                }
            }
        }

        let mut list: Vec<TagSummary> = counts
            .into_iter()
            .map(|(canonical_key, photo_count)| {
                let display_name = self
                    .preferred_names
                    .get(&canonical_key)
                    .cloned()
                    .or_else(|| first_display.get(&canonical_key).cloned())
                    .unwrap_or_else(|| canonical_key.clone());
                let is_embedded_only = !piccraft_keys.contains(&canonical_key);
                TagSummary {
                    canonical_key,
                    display_name,
                    photo_count,
                    is_embedded_only,
                }
            })
            .collect();

        list.sort_by(|a, b| {
            b.photo_count
                .cmp(&a.photo_count)
                .then_with(|| a.canonical_key.cmp(&b.canonical_key))
        });
        list
    }

    /// Computes read-only embedded keyword coverage across a selection.
    #[allow(dead_code)]
    pub fn summarize_selection_embedded_keywords(
        &self,
        selected: &[&PhotoItem],
    ) -> Vec<SelectionTagState> {
        let total_selected = selected.len();
        if total_selected == 0 {
            return Vec::new();
        }
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut first_display: HashMap<String, String> = HashMap::new();
        for photo in selected {
            for kw in self.embedded_keywords_for_photo(photo) {
                if let Some(ck) = canonical_tag_key(&kw) {
                    *counts.entry(ck.clone()).or_insert(0) += 1;
                    first_display.entry(ck).or_insert(kw);
                }
            }
        }

        let mut out: Vec<SelectionTagState> = counts
            .into_iter()
            .map(|(canonical_key, applied_count)| {
                let display_name = self
                    .preferred_names
                    .get(&canonical_key)
                    .cloned()
                    .or_else(|| first_display.get(&canonical_key).cloned())
                    .unwrap_or_else(|| canonical_key.clone());
                SelectionTagState {
                    canonical_key,
                    display_name,
                    applied_count,
                    total_selected,
                }
            })
            .collect();

        out.sort_by(|a, b| {
            b.applied_count
                .cmp(&a.applied_count)
                .then_with(|| a.canonical_key.cmp(&b.canonical_key))
        });
        out
    }

    /// Computes unified tag coverage across a multi-photo (or single-photo) selection
    /// (combining sidecar tags and non-hidden embedded file keywords seamlessly).
    pub fn summarize_selection_tags(&self, selected: &[&PhotoItem]) -> Vec<SelectionTagState> {
        let total_selected = selected.len();
        if total_selected == 0 {
            return Vec::new();
        }
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut first_display: HashMap<String, String> = HashMap::new();
        for photo in selected {
            for tag in self.all_effective_tags_for_photo(photo) {
                if let Some(ck) = canonical_tag_key(&tag) {
                    *counts.entry(ck.clone()).or_insert(0) += 1;
                    first_display.entry(ck).or_insert(tag);
                }
            }
        }

        let mut out: Vec<SelectionTagState> = counts
            .into_iter()
            .map(|(canonical_key, applied_count)| {
                let display_name = self
                    .preferred_names
                    .get(&canonical_key)
                    .cloned()
                    .or_else(|| first_display.get(&canonical_key).cloned())
                    .unwrap_or_else(|| canonical_key.clone());
                SelectionTagState {
                    canonical_key,
                    display_name,
                    applied_count,
                    total_selected,
                }
            })
            .collect();

        out.sort_by(|a, b| {
            b.applied_count
                .cmp(&a.applied_count)
                .then_with(|| a.canonical_key.cmp(&b.canonical_key))
        });
        out
    }

    /// Adds one or more tags to one or more photos. Deduplicates case-insensitively and
    /// whitespace-insensitively, preserves preferred display spelling, and saves affected
    /// `.piccraft.json` sidecars atomically. Returns the number of photos modified.
    pub fn add_tags_to_photos(&mut self, photos: &[&PhotoItem], raw_tags: &[String]) -> usize {
        let mut normalized_tags: Vec<(String, String)> = Vec::new();
        let mut input_seen = HashSet::new();
        for raw in raw_tags {
            if let Some(norm) = normalize_tag_text(raw) {
                let ck = norm.to_lowercase();
                if input_seen.insert(ck.clone()) {
                    let display = self
                        .preferred_names
                        .entry(ck.clone())
                        .or_insert(norm)
                        .clone();
                    normalized_tags.push((ck, display));
                }
            }
        }
        if normalized_tags.is_empty() || photos.is_empty() {
            return 0;
        }

        let mut modified_photos = 0usize;
        let mut dirty_folders: HashSet<String> = HashSet::new();

        for photo in photos {
            match &photo.source {
                PhotoSource::Disk(path) => {
                    let Some(parent) = path.parent() else {
                        continue;
                    };
                    let canon = canonical_folder_key(&normalize_folder_key(parent));
                    self.ensure_folder_sidecar_loaded(parent, &canon);
                    let loaded = self.folders.entry(canon.clone()).or_insert_with(|| {
                        LoadedFolderSidecar {
                            folder_path: parent.to_path_buf(),
                            sidecar: FolderSidecar::default(),
                            newer_schema_version: None,
                        }
                    });
                    let key_name = resolve_or_insert_filename_key(&loaded.sidecar, &photo.filename);
                    let entry = loaded.sidecar.photos.entry(key_name).or_default();
                    let mut changed = false;
                    for (ck, disp) in &normalized_tags {
                        let before_hidden = entry.hidden_tags.len();
                        entry
                            .hidden_tags
                            .retain(|t| canonical_tag_key(t).as_deref() != Some(ck.as_str()));
                        if entry.hidden_tags.len() != before_hidden {
                            changed = true;
                        }
                        if !entry
                            .tags
                            .iter()
                            .any(|t| canonical_tag_key(t).as_deref() == Some(ck.as_str()))
                        {
                            entry.tags.push(disp.clone());
                            changed = true;
                        }
                    }
                    if changed {
                        modified_photos += 1;
                        dirty_folders.insert(canon);
                        for (ck, _) in &normalized_tags {
                            *self.registry_counts.entry(ck.clone()).or_insert(0) += 1;
                        }
                    }
                }
            }
        }

        if modified_photos > 0 {
            let any_disk_dirty = !dirty_folders.is_empty();
            for canon in dirty_folders {
                let _ = self.save_folder_sidecar(&canon);
            }
            if any_disk_dirty {
                self.save_registry();
                self.registry_dirty = false;
            }
            self.bump_user_generation();
        }
        modified_photos
    }

    /// Removes a tag (matched case-insensitively) from one or more photos and persists cleanly.
    /// Returns the number of photos modified.
    pub fn remove_tag_from_photos(&mut self, photos: &[&PhotoItem], tag_or_key: &str) -> usize {
        let Some(target_ck) = canonical_tag_key(tag_or_key) else {
            return 0;
        };
        let mut modified_photos = 0usize;
        let mut dirty_folders: HashSet<String> = HashSet::new();

        for photo in photos {
            match &photo.source {
                PhotoSource::Disk(path) => {
                    let Some(parent) = path.parent() else {
                        continue;
                    };
                    let has_embedded_match =
                        self.has_readonly_imported_tag(photo.file_key(), &target_ck);
                    let canon = canonical_folder_key(&normalize_folder_key(parent));
                    self.ensure_folder_sidecar_loaded(parent, &canon);
                    let mut changed = false;
                    if let Some(loaded) = self.folders.get_mut(&canon) {
                        if let Some(fname_key) =
                            find_filename_key(&loaded.sidecar, &photo.filename)
                        {
                            let mut remove_entry = false;
                            if let Some(entry) = loaded.sidecar.photos.get_mut(&fname_key) {
                                let before = entry.tags.len();
                                entry.tags.retain(|t| {
                                    canonical_tag_key(t).as_deref() != Some(target_ck.as_str())
                                });
                                if entry.tags.len() != before {
                                    changed = true;
                                }
                                if has_embedded_match
                                    && !entry.hidden_tags.iter().any(|t| {
                                        canonical_tag_key(t).as_deref() == Some(target_ck.as_str())
                                    })
                                {
                                    entry.hidden_tags.push(target_ck.clone());
                                    changed = true;
                                }
                                remove_entry = entry.is_empty();
                            }
                            if remove_entry {
                                loaded.sidecar.photos.remove(&fname_key);
                            }
                        } else if has_embedded_match {
                            let key_name =
                                resolve_or_insert_filename_key(&loaded.sidecar, &photo.filename);
                            let entry = loaded.sidecar.photos.entry(key_name).or_default();
                            entry.hidden_tags.push(target_ck.clone());
                            changed = true;
                        }
                    } else if has_embedded_match {
                        let loaded = self.folders.entry(canon.clone()).or_insert_with(|| {
                            LoadedFolderSidecar {
                                folder_path: parent.to_path_buf(),
                                sidecar: FolderSidecar::default(),
                                newer_schema_version: None,
                            }
                        });
                        let key_name =
                            resolve_or_insert_filename_key(&loaded.sidecar, &photo.filename);
                        let entry = loaded.sidecar.photos.entry(key_name).or_default();
                        entry.hidden_tags.push(target_ck.clone());
                        changed = true;
                    }
                    if changed {
                        modified_photos += 1;
                        dirty_folders.insert(canon);
                    }
                }
            }
        }

        if modified_photos > 0 {
            for canon in dirty_folders {
                let _ = self.save_folder_sidecar(&canon);
            }
            self.generation = self.generation.wrapping_add(1);
        }
        modified_photos
    }

    /// Renames a tag across the entire loaded library (including merging cleanly without
    /// duplicates if the new name already exists on a photo, or updating capitalization).
    /// Returns the number of photos updated.
    pub fn rename_tag_globally(&mut self, old_tag_or_key: &str, new_raw: &str) -> usize {
        let Some(old_ck) = canonical_tag_key(old_tag_or_key) else {
            return 0;
        };
        let Some(new_norm) = normalize_tag_text(new_raw) else {
            return 0;
        };
        let new_ck = new_norm.to_lowercase();

        // Update preferred display spelling and persisted registry right away.
        if old_ck != new_ck {
            self.preferred_names.remove(&old_ck);
            if let Some(old_cnt) = self.registry_counts.remove(&old_ck) {
                *self.registry_counts.entry(new_ck.clone()).or_insert(0) += old_cnt;
            }
        }
        self.preferred_names.insert(new_ck.clone(), new_norm.clone());

        let mut modified_photos = 0usize;
        let mut dirty_folders: Vec<String> = Vec::new();

        for (canon, loaded) in &mut self.folders {
            let mut folder_changed = false;
            for entry in loaded.sidecar.photos.values_mut() {
                if rename_in_tag_vec(&mut entry.tags, &old_ck, &new_ck, &new_norm) {
                    modified_photos += 1;
                    folder_changed = true;
                }
            }
            if folder_changed {
                dirty_folders.push(canon.clone());
            }
        }

        if modified_photos > 0 || old_ck == new_ck {
            for canon in dirty_folders {
                let _ = self.save_folder_sidecar(&canon);
            }
            self.save_registry();
            self.registry_dirty = false;
            self.bump_user_generation();
        }
        modified_photos
    }

    /// Renames a tag across the entire library including photos that carry it via embedded
    /// photo keywords (non-destructively hiding the old embedded keyword and adding the renamed
    /// tag in `.piccraft.json` without ever modifying original image files).
    pub fn rename_tag_across_library(
        &mut self,
        photos: &[PhotoItem],
        old_tag_or_key: &str,
        new_raw: &str,
    ) -> usize {
        let Some(old_ck) = canonical_tag_key(old_tag_or_key) else {
            return 0;
        };
        let Some(new_norm) = normalize_tag_text(new_raw) else {
            return 0;
        };
        let new_ck = new_norm.to_lowercase();

        let mut modified = self.rename_tag_globally(&old_ck, &new_norm);
        if old_ck == new_ck {
            return modified;
        }

        let mut dirty_folders: HashSet<String> = HashSet::new();
        for photo in photos {
            let PhotoSource::Disk(path) = &photo.source;
            let has_emb = self.has_readonly_imported_tag(photo.file_key(), &old_ck);
            if !has_emb {
                continue;
            }
            let Some(parent) = path.parent() else {
                continue;
            };
            let canon = canonical_folder_key(&normalize_folder_key(parent));
            self.ensure_folder_sidecar_loaded(parent, &canon);
            let loaded = self.folders.entry(canon.clone()).or_insert_with(|| {
                LoadedFolderSidecar {
                    folder_path: parent.to_path_buf(),
                    sidecar: FolderSidecar::default(),
                    newer_schema_version: None,
                }
            });
            let key_name = resolve_or_insert_filename_key(&loaded.sidecar, &photo.filename);
            let entry = loaded.sidecar.photos.entry(key_name).or_default();
            if entry
                .hidden_tags
                .iter()
                .any(|t| canonical_tag_key(t).as_deref() == Some(old_ck.as_str()))
            {
                continue;
            }
            entry.hidden_tags.push(old_ck.clone());
            entry
                .hidden_tags
                .retain(|t| canonical_tag_key(t).as_deref() != Some(new_ck.as_str()));
            if !entry
                .tags
                .iter()
                .any(|t| canonical_tag_key(t).as_deref() == Some(new_ck.as_str()))
            {
                entry.tags.push(new_norm.clone());
            }
            modified += 1;
            dirty_folders.insert(canon);
        }

        if !dirty_folders.is_empty() {
            for canon in dirty_folders {
                let _ = self.save_folder_sidecar(&canon);
            }
            self.save_registry();
            self.registry_dirty = false;
            self.bump_user_generation();
        }
        modified
    }

    /// Deletes a tag across the entire library including photos that carry it via embedded
    /// photo keywords (non-destructively hiding it in `.piccraft.json` without touching originals).
    pub fn delete_tag_across_library(&mut self, photos: &[PhotoItem], tag_or_key: &str) -> usize {
        let Some(target_ck) = canonical_tag_key(tag_or_key) else {
            return 0;
        };
        let mut modified = self.delete_tag_globally(&target_ck);

        let mut dirty_folders: HashSet<String> = HashSet::new();
        for photo in photos {
            let PhotoSource::Disk(path) = &photo.source;
            let has_emb = self.has_readonly_imported_tag(photo.file_key(), &target_ck);
            if !has_emb {
                continue;
            }
            let Some(parent) = path.parent() else {
                continue;
            };
            let canon = canonical_folder_key(&normalize_folder_key(parent));
            self.ensure_folder_sidecar_loaded(parent, &canon);
            let loaded = self.folders.entry(canon.clone()).or_insert_with(|| {
                LoadedFolderSidecar {
                    folder_path: parent.to_path_buf(),
                    sidecar: FolderSidecar::default(),
                    newer_schema_version: None,
                }
            });
            let key_name = resolve_or_insert_filename_key(&loaded.sidecar, &photo.filename);
            let entry = loaded.sidecar.photos.entry(key_name).or_default();
            if !entry
                .hidden_tags
                .iter()
                .any(|t| canonical_tag_key(t).as_deref() == Some(target_ck.as_str()))
            {
                entry.hidden_tags.push(target_ck.clone());
                modified += 1;
                dirty_folders.insert(canon);
            }
        }

        if !dirty_folders.is_empty() {
            for canon in dirty_folders {
                let _ = self.save_folder_sidecar(&canon);
            }
            self.save_registry();
            self.registry_dirty = false;
            self.bump_user_generation();
        }
        modified
    }

    /// Deletes a tag globally from all loaded photos and persists affected sidecars.
    /// Returns the number of photos modified.
    pub fn delete_tag_globally(&mut self, tag_or_key: &str) -> usize {
        let Some(target_ck) = canonical_tag_key(tag_or_key) else {
            return 0;
        };
        self.preferred_names.remove(&target_ck);
        self.registry_counts.remove(&target_ck);

        let mut modified_photos = 0usize;
        let mut dirty_folders: Vec<String> = Vec::new();

        for (canon, loaded) in &mut self.folders {
            let mut folder_changed = false;
            let mut empty_keys = Vec::new();
            for (fname, entry) in &mut loaded.sidecar.photos {
                let before = entry.tags.len();
                entry
                    .tags
                    .retain(|t| canonical_tag_key(t).as_deref() != Some(target_ck.as_str()));
                if entry.tags.len() != before {
                    modified_photos += 1;
                    folder_changed = true;
                    if entry.is_empty() {
                        empty_keys.push(fname.clone());
                    }
                }
            }
            for k in empty_keys {
                loaded.sidecar.photos.remove(&k);
            }
            if folder_changed {
                dirty_folders.push(canon.clone());
            }
        }

        if modified_photos > 0 {
            for canon in dirty_folders {
                let _ = self.save_folder_sidecar(&canon);
            }
            self.save_registry();
            self.registry_dirty = false;
            self.bump_user_generation();
        }
        modified_photos
    }

    /// Migrates a photo's sidecar metadata cleanly when a file is renamed or moved between
    /// folders, merging tags without clobbering if the destination already has metadata.
    #[allow(dead_code)]
    pub fn move_or_rename_photo_metadata(
        &mut self,
        old_folder: &Path,
        old_filename: &str,
        new_folder: &Path,
        new_filename: &str,
    ) -> bool {
        let old_canon = canonical_folder_key(&normalize_folder_key(old_folder));
        let new_canon = canonical_folder_key(&normalize_folder_key(new_folder));
        let new_bare = bare_filename_only(new_filename);
        if new_bare.is_empty() {
            return false;
        }

        self.ensure_folder_sidecar_loaded(old_folder, &old_canon);
        self.ensure_folder_sidecar_loaded(new_folder, &new_canon);
        let extracted = self.folders.get_mut(&old_canon).and_then(|loaded| {
            let key = find_filename_key(&loaded.sidecar, old_filename)?;
            loaded.sidecar.photos.remove(&key)
        });
        let Some(entry) = extracted else {
            return false;
        };

        let dest = self
            .folders
            .entry(new_canon.clone())
            .or_insert_with(|| LoadedFolderSidecar {
                folder_path: new_folder.to_path_buf(),
                sidecar: FolderSidecar::default(),
                newer_schema_version: None,
            });
        let dest_key = resolve_or_insert_filename_key(&dest.sidecar, &new_bare);
        if let Some(existing) = dest.sidecar.photos.get_mut(&dest_key) {
            merge_photo_entries(existing, entry);
        } else {
            dest.sidecar.photos.insert(dest_key, entry);
        }

        let _ = self.save_folder_sidecar(&old_canon);
        if new_canon != old_canon {
            let _ = self.save_folder_sidecar(&new_canon);
        }
        self.generation = self.generation.wrapping_add(1);
        true
    }

    fn save_folder_sidecar(&mut self, canon_folder: &str) -> std::io::Result<()> {
        if !self.persist_to_disk {
            return Ok(());
        }
        let Some(loaded) = self.folders.get_mut(canon_folder) else {
            return Ok(());
        };
        loaded.sidecar.sanitize();
        if let Some(newer_v) = loaded.newer_schema_version {
            loaded.sidecar.version = newer_v;
        } else {
            loaded.sidecar.version = CURRENT_SIDECAR_VERSION;
        }

        let sidecar_path = loaded.folder_path.join(SIDECAR_FILENAME);
        // If the file can't be kept, leave it alone rather than overwrite it.
        if let Some(kept) = set_aside_damaged_sidecar(&sidecar_path)? {
            self.set_aside_sidecars.push(kept);
        }
        if loaded.sidecar.is_empty() {
            if sidecar_path.exists() {
                let _ = fs::remove_file(&sidecar_path);
            }
            self.sidecar_stamps.insert(canon_folder.to_string(), None);
            return Ok(());
        }

        let json = serde_json::to_string_pretty(&loaded.sidecar)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let result = atomic_write_text(&sidecar_path, &json);
        if result.is_ok() {
            self.sidecar_stamps
                .insert(canon_folder.to_string(), crate::file_meta::Stamp::of(&sidecar_path));
        }
        result
    }
}

/// Renames a `.piccraft.json` that can't be read, so that saving doesn't destroy what it holds.
/// Returns the new name, or `None` when the file is missing, blank or readable.
fn set_aside_damaged_sidecar(path: &Path) -> std::io::Result<Option<PathBuf>> {
    if !path.is_file() {
        return Ok(None);
    }
    if let Ok(raw) = fs::read_to_string(path) {
        if raw.trim().is_empty() || parse_and_migrate_sidecar(&raw).is_ok() {
            return Ok(None);
        }
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut kept = path.with_file_name(format!("{SIDECAR_FILENAME}.damaged-{stamp}"));
    let mut n = 1;
    while kept.exists() {
        n += 1;
        kept = path.with_file_name(format!("{SIDECAR_FILENAME}.damaged-{stamp}-{n}"));
    }
    fs::rename(path, &kept)?;
    Ok(Some(kept))
}

fn rename_in_tag_vec(list: &mut Vec<String>, old_ck: &str, new_ck: &str, new_norm: &str) -> bool {
    let mut changed = false;
    let mut has_new_already = false;
    for t in list.iter() {
        if canonical_tag_key(t).as_deref() == Some(new_ck) {
            has_new_already = true;
            break;
        }
    }

    let mut out = Vec::with_capacity(list.len());
    let mut emitted_new = false;
    for t in list.iter() {
        let ck = canonical_tag_key(t);
        if ck.as_deref() == Some(old_ck) {
            if old_ck == new_ck {
                if t != new_norm {
                    changed = true;
                }
                if !emitted_new {
                    out.push(new_norm.to_string());
                    emitted_new = true;
                }
            } else {
                changed = true;
                if !has_new_already && !emitted_new {
                    out.push(new_norm.to_string());
                    emitted_new = true;
                }
            }
        } else if ck.as_deref() == Some(new_ck) {
            if t != new_norm {
                changed = true;
            }
            if !emitted_new {
                out.push(new_norm.to_string());
                emitted_new = true;
            }
        } else {
            out.push(t.clone());
        }
    }
    if changed {
        *list = out;
    }
    changed
}

/// A version's saved edits, read from the folder's file for drawing it in the background.
pub fn saved_version_edits(photo: &Path, version: &str) -> Result<Option<serde_json::Value>, String> {
    let (Some(folder), Some(name)) = (photo.parent(), photo.file_name()) else { return Ok(None) };
    let raw = fs::read_to_string(folder.join(SIDECAR_FILENAME)).map_err(|e| format!("The edits of this version could not be read: {e}"))?;
    let (sidecar, _) = parse_and_migrate_sidecar(&raw)?;
    let name = crate::versions::join(&name.to_string_lossy(), version);
    Ok(find_photo_entry(&sidecar, &name).and_then(|e| e.edits.clone()))
}

fn find_filename_key(sidecar: &FolderSidecar, filename: &str) -> Option<String> {
    let bare = bare_filename_only(filename);
    if sidecar.photos.contains_key(&bare) {
        return Some(bare);
    }
    find_casefolded_photo_key(sidecar, &bare)
}

fn resolve_or_insert_filename_key(sidecar: &FolderSidecar, filename: &str) -> String {
    find_filename_key(sidecar, filename).unwrap_or_else(|| bare_filename_only(filename))
}

fn find_photo_entry<'a>(sidecar: &'a FolderSidecar, filename: &str) -> Option<&'a PhotoSidecarEntry> {
    let bare = bare_filename_only(filename);
    if let Some(e) = sidecar.photos.get(&bare) {
        return Some(e);
    }
    find_casefolded_photo_key(sidecar, &bare).and_then(|key| sidecar.photos.get(&key))
}

fn find_casefolded_photo_key(sidecar: &FolderSidecar, bare: &str) -> Option<String> {
    let lower = bare.to_lowercase();
    if !sidecar.casefolded_photo_keys_built.get() {
        let mut lookup = sidecar.casefolded_photo_keys.borrow_mut();
        lookup.clear();
        for key in sidecar.photos.keys() {
            lookup.entry(key.to_lowercase()).or_insert_with(|| Some(key.clone()));
        }
        sidecar.casefolded_photo_keys_built.set(true);
    }
    sidecar
        .casefolded_photo_keys
        .borrow()
        .get(&lower)
        .cloned()
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("piccraft_tags_{}_{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn edits_are_stored_with_the_photo_but_not_given_to_copies() {
        let dir = temp_test_dir("edits");
        let (photo, other) = (make_disk_photo(&dir, "a.jpg"), dir.join("other"));
        let mut store = TagStore::new(true);
        let edits = serde_json::json!({"version": 1, "steps": []});
        store.set_edits(&photo, edits.clone(), 3).unwrap();
        let mut again = TagStore::new(true);
        again.ensure_photo_sidecar_loaded(&photo);
        assert_eq!((again.edits_for_photo(&photo), again.rotation_for_photo(&photo)), (Some(&edits), 3));
        assert!(again.data_for_copy(&photo).0.is_empty());
        let moved = make_disk_photo(&other, "b.jpg");
        again.migrate_moved_photos([(dir.join("a.jpg").as_path(), other.join("b.jpg").as_path())].into_iter());
        assert_eq!((again.edits_for_photo(&moved), again.edits_for_photo(&photo)), (Some(&edits), None));
        let _ = fs::remove_dir_all(&dir);
    }

    fn make_disk_photo(folder: &Path, filename: &str) -> PhotoItem {
        fs::create_dir_all(folder).unwrap();
        let full = folder.join(filename);
        if !full.exists() {
            fs::write(&full, b"original-image-bytes").unwrap();
        }
        let folder_key = normalize_folder_key(folder);
        let folder_name = folder
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Folder".to_string());
        PhotoItem {
            key: full.to_string_lossy().to_string(),
            source: PhotoSource::Disk(full),
            filename: filename.to_string(),
            folder_key,
            folder_name,
            file_size: 20,
            modified_secs: 1_733_000_000,
            format_label: "JPG".to_string(),
            dimensions: Some((1600, 1200)),
        }
    }

    fn recommend_for(
        store: &TagStore,
        photos: &[PhotoItem],
        target: &PhotoItem,
        selected_folder: Option<&str>,
        dismissed: &HashSet<String>,
    ) -> Vec<TagRecommendation> {
        let engine = TagRecommendationEngine::default();
        let seeds: Vec<String> = store
            .tags_for_photo(target)
            .iter()
            .filter_map(|t| canonical_tag_key(t))
            .collect();
        let excluded: HashSet<String> = seeds.iter().cloned().collect();
        let ctx = RecommendationContext {
            store,
            library_photos: photos,
            seed_tags: &seeds,
            excluded_tags: &excluded,
            dismissed_tags: dismissed,
            selected_folder_key: selected_folder,
            max_results: 8,
        };
        engine.recommend(&ctx)
    }

    #[test]
    fn case_and_whitespace_normalization_prevents_duplicates_and_preserves_display_spelling() {
        assert_eq!(
            normalize_tag_text("   Niagara   Falls \t "),
            Some("Niagara Falls".to_string())
        );
        assert_eq!(canonical_tag_key("  NIAGARA\tfalls "), Some("niagara falls".to_string()));
        assert_eq!(normalize_tag_text("   \t  "), None);
        // Keywords that end in a NUL are the same tag as those that don't.
        assert_eq!(normalize_tag_text("B&W\0"), Some("B&W".to_string()));
        assert_eq!(canonical_tag_key("B&W \0"), canonical_tag_key("b&w"));
        assert_eq!(normalize_tag_text("\0"), None);
        let mut store = TagStore::new_with_os_registry(false);
        store.set_embedded_keywords_batch(vec![(
            "photo".into(),
            vec!["B&W\0".into(), "B&W".into(), "HDR\0".into()],
        )]);
        assert_eq!(store.embedded_keywords["photo"], ["B&W", "HDR"]);
        assert_eq!(
            parse_tag_input("  Niagara Falls , niagara  falls; Ontario ,  "),
            vec!["Niagara Falls".to_string(), "Ontario".to_string()]
        );

        let dir = temp_test_dir("norm");
        let p1 = make_disk_photo(&dir, "p1.jpg");
        let mut store = TagStore::new(true);

        assert_eq!(
            store.add_tags_to_photos(&[&p1], &["  Niagara   Falls ".to_string()]),
            1
        );
        // Adding case/whitespace variants must be ignored as duplicates.
        assert_eq!(
            store.add_tags_to_photos(
                &[&p1],
                &["niagara falls".to_string(), "NIAGARA   FALLS".to_string(), "   ".to_string()]
            ),
            0
        );
        assert_eq!(store.tags_for_photo(&p1), vec!["Niagara Falls".to_string()]);

        // Original photo file bytes must never be touched.
        assert_eq!(fs::read(dir.join("p1.jpg")).unwrap(), b"original-image-bytes");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn alt_text_accepts_null_and_external_add_modify_remove_is_detected() {
        let dir = temp_test_dir("external_alt");
        let photo = make_disk_photo(&dir, "photo.jpg");
        let sidecar = dir.join(SIDECAR_FILENAME);
        let mut store = TagStore::new(false);
        store.load_for_photos(std::slice::from_ref(&photo), false);
        assert!(store.alt_text_for_photo(&photo).is_empty());

        fs::write(
            &sidecar,
            r#"{"version":1,"photos":{"photo.jpg":{"alt_text":"A red motorcycle"}}}"#,
        )
        .unwrap();
        assert!(store.sidecar_changed(&dir));
        store.forget_sidecar_folder(&dir);
        store.load_for_photos(std::slice::from_ref(&photo), false);
        assert_eq!(store.alt_text_for_photo(&photo), "A red motorcycle");

        fs::write(
            &sidecar,
            r#"{"version":1,"photos":{"photo.jpg":{"alt_text":"A blue car"}}}"#,
        )
        .unwrap();
        assert!(store.sidecar_changed(&dir));
        store.forget_sidecar_folder(&dir);
        store.load_for_photos(std::slice::from_ref(&photo), false);
        assert_eq!(store.alt_text_for_photo(&photo), "A blue car");

        fs::write(
            &sidecar,
            r#"{"version":1,"photos":{"photo.jpg":{"alt_text":null}}}"#,
        )
        .unwrap();
        assert!(store.sidecar_changed(&dir));
        store.forget_sidecar_folder(&dir);
        store.load_for_photos(std::slice::from_ref(&photo), false);
        assert!(store.alt_text_for_photo(&photo).is_empty());

        fs::write(
            &sidecar,
            r#"{"version":1,"photos":{"photo.jpg":{"alt_text":"   "}}}"#,
        )
        .unwrap();
        assert!(store.sidecar_changed(&dir));
        store.forget_sidecar_folder(&dir);
        store.load_for_photos(std::slice::from_ref(&photo), false);
        assert!(store.alt_text_for_photo(&photo).trim().is_empty());

        fs::remove_file(&sidecar).unwrap();
        assert!(store.sidecar_changed(&dir));
        store.forget_sidecar_folder(&dir);
        store.load_for_photos(std::slice::from_ref(&photo), false);
        assert!(store.alt_text_for_photo(&photo).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tag_crud_rename_merge_delete_and_multi_photo_updates() {
        let dir = temp_test_dir("crud_multi");
        let p1 = make_disk_photo(&dir, "a.jpg");
        let p2 = make_disk_photo(&dir, "b.jpg");
        let p3 = make_disk_photo(&dir, "c.jpg");
        let all = vec![p1.clone(), p2.clone(), p3.clone()];
        let mut store = TagStore::new(true);

        // Apply tags to multiple photos at once.
        assert_eq!(
            store.add_tags_to_photos(&[&p1, &p2], &["Niagara Falls".to_string(), "Trip".to_string()]),
            2
        );
        assert_eq!(
            store.add_tags_to_photos(&[&p2, &p3], &["Ontario".to_string()]),
            2
        );

        // Selection coverage distinguishes all vs partial tags.
        let sel_state = store.summarize_selection_tags(&[&p1, &p2, &p3]);
        let trip_st = sel_state.iter().find(|s| s.canonical_key == "trip").unwrap();
        assert_eq!(trip_st.applied_count, 2);
        assert_eq!(trip_st.total_selected, 3);
        assert!(!trip_st.is_all());

        // Rename tag globally into another existing tag merges cleanly without duplicates.
        let renamed = store.rename_tag_globally("trip", "Ontario");
        assert!(renamed >= 2);
        assert_eq!(
            store.tags_for_photo(&p2),
            vec!["Niagara Falls".to_string(), "Ontario".to_string()]
        );

        // Case-only rename updates preferred display spelling across photos.
        store.rename_tag_globally("ontario", "ONTARIO");
        assert!(store.tags_for_photo(&p1).contains(&"ONTARIO".to_string()));
        assert_eq!(store.display_name_for_key("ontario"), "ONTARIO");

        // Remove tag from subset of photos.
        assert_eq!(store.remove_tag_from_photos(&[&p1, &p2], "niagara falls"), 2);
        assert!(!store.photo_has_tag(&p1, "niagara falls"));

        // Global delete removes remaining tags and cleans up empty `.piccraft.json`.
        assert_eq!(store.delete_tag_globally("ontario"), 3);
        assert!(store.summarize_tags(&all).is_empty());
        assert!(
            !dir.join(SIDECAR_FILENAME).exists(),
            "empty sidecar must be removed cleanly"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_copy_gets_all_saved_data_except_rotation() {
        let root = temp_test_dir("copy_data");
        let photo = make_disk_photo(&root, "lake.jpg");
        let other = make_disk_photo(&root, "other.jpg");
        let mut store = TagStore::with_registry_path(true, None);
        store.add_tags_to_photos(&[&photo, &other], &["Lake".to_string()]);
        store.set_caption(&photo, "Grandma");
        store.set_alt_text(&photo, "A woman by a lake");
        store.set_rating_and_flag(&photo, Some(4), Some(PhotoFlag::Picked));
        store.set_rotation(&photo, 1);
        store.set_embedded_keywords_batch(vec![(photo.key.clone(), vec!["Summer".to_string()])]);

        let (entry, imported) = store.data_for_copy(&photo);
        assert_eq!(imported, ["Summer"]);
        let sub = root.join("1200 px");
        fs::create_dir_all(&sub).unwrap();
        let beside = make_disk_photo(&root, "lake_1200 px.jpg");
        let inside = make_disk_photo(&sub, "lake_1200 px.jpg");
        let to_path = |p: &PhotoItem| PathBuf::from(&p.key);
        store.attach_copied_data(vec![(to_path(&beside), entry.clone()), (to_path(&inside), entry)]);

        let mut reloaded = TagStore::with_registry_path(true, None);
        reloaded.load_for_photos(&[photo.clone(), other.clone(), beside.clone(), inside.clone()], true);
        for copy in [&beside, &inside] {
            assert_eq!(reloaded.tags_for_photo(copy), ["Lake"]);
            assert_eq!(reloaded.caption_for_photo(copy), "Grandma");
            assert_eq!(reloaded.alt_text_for_photo(copy), "A woman by a lake");
            assert_eq!(reloaded.rating_and_flag(copy), (4, PhotoFlag::Picked));
            assert_eq!(reloaded.rotation_for_photo(copy), 0);
        }
        assert_eq!(reloaded.rotation_for_photo(&photo), 1, "the original keeps its own data");
        assert!(reloaded.photo_has_tag(&other, "lake"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn long_alt_text_persists_beside_the_caption_and_clears_cleanly() {
        let root = temp_test_dir("alt_text");
        let photo = make_disk_photo(&root, "lake.jpg");
        let long = "An older woman stands by a lake.\n\nShe is \u{201C}waving\u{201D}. ".repeat(100);
        let long = long.trim();
        assert!(long.len() > 4000);

        let mut store = TagStore::with_registry_path(true, None);
        assert_eq!(store.alt_text_for_photo(&photo), "");
        assert!(store.set_caption(&photo, "Grandma"));
        assert!(store.set_alt_text(&photo, &format!("  {long}\n")));
        assert!(!store.set_alt_text(&photo, long), "same text is a no-op");

        let mut reloaded = TagStore::with_registry_path(true, None);
        reloaded.load_for_photos(&[photo.clone()], true);
        assert_eq!(reloaded.alt_text_for_photo(&photo), long);
        assert_eq!(reloaded.caption_for_photo(&photo), "Grandma");

        // Alt text alone is enough to keep the photo's entry.
        assert!(reloaded.set_caption(&photo, ""));
        assert_eq!(reloaded.alt_text_for_photo(&photo), long);
        assert!(reloaded.set_caption(&photo, "Grandma"));
        assert!(reloaded.set_alt_text(&photo, "  "));
        let raw = fs::read_to_string(root.join(SIDECAR_FILENAME)).unwrap();
        assert!(!raw.contains("alt_text"), "blank alt text must not be written");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn caption_persists_in_sidecar_trims_and_clears_cleanly() {
        let root = temp_test_dir("caption");
        let photo = make_disk_photo(&root, "IMG_20.jpg");
        let mut store = TagStore::new(true);
        assert_eq!(store.caption_for_photo(&photo), "");
        assert!(store.set_caption(&photo, "  Grandma at the lake  "));
        assert!(!store.set_caption(&photo, "Grandma at the lake"), "same text is a no-op");
        assert_eq!(store.caption_for_photo(&photo), "Grandma at the lake");
        store.add_tags_to_photos(&[&photo], &["Family".to_string()]);
        assert!(store.set_rating_and_flag(&photo, Some(3), None));

        let mut reloaded = TagStore::new(true);
        reloaded.load_for_photos(&[photo.clone()], true);
        assert_eq!(reloaded.caption_for_photo(&photo), "Grandma at the lake");
        assert_eq!(reloaded.rating_and_flag(&photo).0, 3);

        assert!(reloaded.set_caption(&photo, "   "));
        assert_eq!(reloaded.caption_for_photo(&photo), "");
        let raw = fs::read_to_string(root.join(SIDECAR_FILENAME)).unwrap();
        assert!(!raw.contains("caption"), "blank caption must not be written");
        assert_eq!(reloaded.tags_for_photo(&photo), vec!["Family".to_string()]);
    }

    #[test]
    fn rotation_and_marks_travel_with_a_photo_out_and_back() {
        let a = temp_test_dir("move_roundtrip_a");
        let b = temp_test_dir("move_roundtrip_b");
        let in_a = make_disk_photo(&a, "IMG_40.jpg");
        let mut store = TagStore::new(true);
        store.add_tags_to_photos(&[&in_a], &["Trip".to_string()]);
        assert!(store.set_caption(&in_a, "Lake"));
        assert!(store.set_rating_and_flag(&in_a, Some(4), None));

        // Out: A -> B
        let in_b = make_disk_photo(&b, "IMG_40.jpg");
        assert!(store.migrate_moved_photo(&a.join("IMG_40.jpg"), &b.join("IMG_40.jpg")));
        assert_eq!(store.caption_for_photo(&in_b), "Lake");
        assert_eq!(store.rating_and_flag(&in_b).0, 4);

        // Rotate while it lives in B, then bring it back: B -> A
        assert!(store.set_rotation(&in_b, 1));
        assert_eq!(store.rotation_for_photo(&in_b), 1);
        assert!(store.migrate_moved_photo(&b.join("IMG_40.jpg"), &a.join("IMG_40.jpg")));
        assert_eq!(store.rotation_for_photo(&in_a), 1, "rotation must follow the photo back");
        assert_eq!(store.caption_for_photo(&in_a), "Lake");
        assert_eq!(store.rating_and_flag(&in_a).0, 4);
        assert_eq!(store.tags_for_photo(&in_a), vec!["Trip".to_string()]);
        assert_eq!(store.rotation_for_photo(&in_b), 0);
        // The saved rotation list must now point at the photo's new location.
        let saved = store.saved_rotations();
        assert_eq!(saved.len(), 1);
        assert!(saved[0].0.starts_with(&*a.to_string_lossy()), "saved path is {}", saved[0].0);

        // And the files on disk agree after a fresh load.
        let mut fresh = TagStore::new(true);
        fresh.load_for_photos(&[in_a.clone()], true);
        assert_eq!(fresh.rotation_for_photo(&in_a), 1);
        assert_eq!(fresh.caption_for_photo(&in_a), "Lake");
    }

    #[test]
    fn rotation_persists_in_sidecar_wraps_and_clears_cleanly() {
        let root = temp_test_dir("rotation");
        let photo = make_disk_photo(&root, "IMG_30.jpg");
        let mut store = TagStore::new(true);
        assert_eq!(store.rotation_for_photo(&photo), 0);
        assert!(store.set_rotation(&photo, 1));
        assert!(!store.set_rotation(&photo, 5), "5 quarter turns is the same as 1");
        assert!(store.set_rotation(&photo, 7));
        assert_eq!(store.rotation_for_photo(&photo), 3);
        assert_eq!(store.saved_rotations().len(), 1);

        let mut reloaded = TagStore::new(true);
        reloaded.load_for_photos(&[photo.clone()], true);
        assert_eq!(reloaded.rotation_for_photo(&photo), 3);
        let raw = fs::read_to_string(root.join(SIDECAR_FILENAME)).unwrap();
        assert!(raw.contains("rotation"));

        assert!(reloaded.set_rotation(&photo, 0));
        assert_eq!(reloaded.rotation_for_photo(&photo), 0);
        assert!(reloaded.saved_rotations().is_empty());
        let raw = fs::read_to_string(root.join(SIDECAR_FILENAME)).unwrap_or_default();
        assert!(!raw.contains("rotation"), "zero rotation must not be written");
    }

    #[test]
    fn rating_and_flag_persist_in_sidecar_survive_reload_and_clear_cleanly() {
        let root = temp_test_dir("rating_flag");
        let photo = make_disk_photo(&root, "IMG_9.jpg");
        let other = make_disk_photo(&root, "IMG_10.jpg");

        let mut store = TagStore::new(true);
        assert_eq!(store.rating_and_flag(&photo), (0, PhotoFlag::None));
        assert!(store.set_rating_and_flag(&photo, Some(4), None));
        assert!(!store.set_rating_and_flag(&photo, Some(4), None), "no-op must report unchanged");
        assert!(store.set_rating_and_flag(&photo, None, Some(PhotoFlag::Picked)));
        assert!(store.set_rating_and_flag(&photo, Some(9), None), "ratings clamp to 5");
        assert_eq!(store.rating_and_flag(&photo), (5, PhotoFlag::Picked));
        assert_eq!(store.rating_and_flag(&other), (0, PhotoFlag::None));

        let raw = fs::read_to_string(root.join(SIDECAR_FILENAME)).unwrap();
        let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(json["photos"]["IMG_9.jpg"]["rating"], 5);
        assert_eq!(json["photos"]["IMG_9.jpg"]["flag"], "picked");

        let mut reloaded = TagStore::new(true);
        reloaded.load_for_photos(&[photo.clone()], true);
        assert_eq!(reloaded.rating_and_flag(&photo), (5, PhotoFlag::Picked));

        // Tags survive and clearing both fields removes the entry entirely.
        reloaded.add_tags_to_photos(&[&photo], &["Keep".to_string()]);
        assert!(reloaded.set_rating_and_flag(&photo, Some(0), Some(PhotoFlag::Rejected)));
        assert_eq!(reloaded.rating_and_flag(&photo), (0, PhotoFlag::Rejected));
        assert_eq!(reloaded.tags_for_photo(&photo), vec!["Keep".to_string()]);
        assert!(reloaded.set_rating_and_flag(&photo, None, Some(PhotoFlag::None)));
        let raw = fs::read_to_string(root.join(SIDECAR_FILENAME)).unwrap();
        assert!(!raw.contains("rating") && !raw.contains("flag"), "defaults must not be written");

        // Library filter semantics.
        let f = MarksFilter { min_rating: 3, exactly: false, flag: FlagFilter::HideRejected };
        assert!(f.is_active() && f.matches(4, PhotoFlag::None) && f.matches(3, PhotoFlag::Picked));
        assert!(!f.matches(2, PhotoFlag::None) && !f.matches(5, PhotoFlag::Rejected));
        assert!(!MarksFilter::default().is_active() && MarksFilter::default().matches(0, PhotoFlag::Rejected));
        let u = MarksFilter { min_rating: 0, exactly: false, flag: FlagFilter::Unflagged };
        assert!(u.matches(0, PhotoFlag::None) && !u.matches(0, PhotoFlag::Picked));
        assert_eq!(f.summary(), "3+ stars · Hide rejected");

        // Exactly one rating, and unrated only.
        let one = MarksFilter { min_rating: 1, exactly: true, flag: FlagFilter::Any };
        assert!(one.matches(1, PhotoFlag::None) && !one.matches(2, PhotoFlag::None) && !one.matches(0, PhotoFlag::None));
        assert_eq!(one.summary(), "1 star only");
        let unrated = MarksFilter { min_rating: 0, exactly: true, flag: FlagFilter::Any };
        assert!(unrated.is_active() && unrated.matches(0, PhotoFlag::Picked) && !unrated.matches(1, PhotoFlag::None));
        assert_eq!(unrated.summary(), "Unrated");

        // Older sidecars without the new fields load as unrated / unflagged.
        let legacy: PhotoSidecarEntry = serde_json::from_str(r#"{"tags":["A"]}"#).unwrap();
        assert_eq!((legacy.rating, legacy.flag), (0, PhotoFlag::None));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn persistence_reload_bare_filenames_and_survives_folder_move_and_duplicate_filenames() {
        let root = temp_test_dir("persist_move");
        let dir_a = root.join("FolderA");
        let dir_b = root.join("FolderB");

        // Duplicate bare filename `IMG_001.jpg` in two different folders.
        let pa = make_disk_photo(&dir_a, "IMG_001.jpg");
        let pb = make_disk_photo(&dir_b, "IMG_001.jpg");

        let mut store = TagStore::new(true);
        store.add_tags_to_photos(&[&pa], &["Niagara Falls".to_string()]);
        store.add_tags_to_photos(&[&pb], &["Grand Canyon".to_string()]);

        // Verify JSON contains version=1 and bare filenames only (no directory separators).
        let raw_a = fs::read_to_string(dir_a.join(SIDECAR_FILENAME)).unwrap();
        let json_a: serde_json::Value = serde_json::from_str(&raw_a).unwrap();
        assert_eq!(json_a["version"], 1);
        assert!(json_a["photos"].get("IMG_001.jpg").is_some());
        assert!(!raw_a.contains("FolderA"));

        // Simulate moving FolderA to a new location (e.g. another drive/OS): sidecar moves with it.
        let moved_dir = root.join("Archived").join("FolderA_Moved");
        fs::create_dir_all(moved_dir.parent().unwrap()).unwrap();
        fs::rename(&dir_a, &moved_dir).unwrap();
        let pa_moved = make_disk_photo(&moved_dir, "IMG_001.jpg");

        // Fresh TagStore simulating app restart + rescan.
        let mut reloaded = TagStore::new(true);
        reloaded.load_for_photos(&[pa_moved.clone(), pb.clone()], true);
        assert_eq!(reloaded.tags_for_photo(&pa_moved), vec!["Niagara Falls".to_string()]);
        assert_eq!(reloaded.tags_for_photo(&pb), vec!["Grand Canyon".to_string()]);

        // Explicit photo rename/move migration merges cleanly without clobbering destination.
        assert!(reloaded.move_or_rename_photo_metadata(
            &moved_dir,
            "IMG_001.jpg",
            &dir_b,
            "IMG_001.jpg"
        ));
        assert_eq!(
            reloaded.tags_for_photo(&pb),
            vec!["Grand Canyon".to_string(), "Niagara Falls".to_string()]
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn damaged_sidecar_is_kept_aside_before_saving() {
        let root = temp_test_dir("damaged_kept");
        let photo = make_disk_photo(&root, "one.jpg");
        let sidecar = root.join(SIDECAR_FILENAME);
        fs::write(&sidecar, "{ this is not valid json !!!").unwrap();

        let mut store = TagStore::new(true);
        store.add_tags_to_photos(&[&photo], &["New".to_string()]);

        assert_eq!(store.set_aside_sidecars.len(), 1);
        let kept = &store.set_aside_sidecars[0];
        assert_eq!(fs::read_to_string(kept).unwrap(), "{ this is not valid json !!!");
        assert!(fs::read_to_string(&sidecar).unwrap().contains("New"));

        // A readable file is simply updated.
        store.add_tags_to_photos(&[&photo], &["Second".to_string()]);
        assert_eq!(store.set_aside_sidecars.len(), 1);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn malformed_sidecars_and_missing_photos_handled_safely_without_data_loss() {
        let root = temp_test_dir("malformed_missing");
        let bad_dir = root.join("BadJson");
        let partial_dir = root.join("Partial");
        let p_bad = make_disk_photo(&bad_dir, "bad.jpg");
        let p_good = make_disk_photo(&partial_dir, "present.jpg");

        fs::write(bad_dir.join(SIDECAR_FILENAME), "{ this is not valid json !!!").unwrap();
        // Sidecar contains an entry for a missing/renamed photo (`gone.jpg`) and extra future fields.
        fs::write(
            partial_dir.join(SIDECAR_FILENAME),
            r#"{
                "version": 1,
                "photos": {
                    "present.jpg": { "tags": ["KeepMe"], "starred": true, "custom_future": 42 },
                    "gone.jpg": { "tags": ["OrphanTag"] }
                }
            }"#,
        )
        .unwrap();

        let items = vec![p_bad.clone(), p_good.clone()];
        let mut store = TagStore::new(true);
        store.load_for_photos(&items, true);

        // Malformed sidecar recorded safely without crashing.
        assert_eq!(store.malformed_sidecars.len(), 1);
        assert!(store.tags_for_photo(&p_bad).is_empty());

        // Active tag summary counts only currently present photos (`OrphanTag` excluded from active UI count).
        let summary = store.summarize_tags(&items);
        assert_eq!(summary.len(), 1);
        assert_eq!(summary[0].display_name, "KeepMe");

        // Editing `present.jpg` must preserve both `custom_future` and the missing `gone.jpg` entry!
        store.add_tags_to_photos(&[&p_good], &["AddedTag".to_string()]);
        let saved_raw = fs::read_to_string(partial_dir.join(SIDECAR_FILENAME)).unwrap();
        let saved: serde_json::Value = serde_json::from_str(&saved_raw).unwrap();
        assert_eq!(saved["photos"]["present.jpg"]["starred"], true);
        assert_eq!(saved["photos"]["present.jpg"]["custom_future"], 42);
        assert_eq!(saved["photos"]["gone.jpg"]["tags"][0], "OrphanTag");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn schema_migrations_upgrade_legacy_v0_and_preserve_future_versions() {
        // Legacy unversioned v0 with both `photos: { name: [tags] }` and `tags: { name: [tags] }`.
        let legacy_raw = r#"{
            "photos": {
                "sub/dir/legacy.jpg": ["  Niagara  Falls ", "niagara falls"]
            },
            "tags": {
                "legacy.jpg": ["Ontario"]
            }
        }"#;
        let (sc, outcome) = parse_and_migrate_sidecar(legacy_raw).unwrap();
        assert_eq!(outcome, SidecarLoadOutcome::MigratedFrom(0));
        assert_eq!(sc.version, CURRENT_SIDECAR_VERSION);
        assert_eq!(
            sc.photos.get("legacy.jpg").unwrap().tags,
            vec!["Niagara Falls".to_string(), "Ontario".to_string()]
        );

        // Future version 2 payload with unknown fields loads best-effort and preserves version + fields.
        let future_raw = r#"{
            "version": 2,
            "future_top_level": "keep",
            "photos": {
                "future.jpg": {
                    "tags": ["Waterfall"],
                    "ai_embeddings_v2": [0.1, 0.2]
                }
            }
        }"#;
        let (sc2, outcome2) = parse_and_migrate_sidecar(future_raw).unwrap();
        assert_eq!(outcome2, SidecarLoadOutcome::NewerVersion(2));
        assert_eq!(sc2.version, 2);
        assert_eq!(sc2.extra.get("future_top_level").unwrap(), "keep");
        assert!(sc2.photos.get("future.jpg").unwrap().extra.contains_key("ai_embeddings_v2"));
    }

    #[test]
    fn recommendations_prefer_strong_co_occurrence_over_global_popularity_and_update_live() {
        let root = temp_test_dir("rec_lift");
        let trip_dir = root.join("CanadaTrip");
        let other_dir = root.join("Everyday");

        let mut photos = Vec::new();
        let mut store = TagStore::new(false);

        // 5 photos of Niagara Falls (4 also tagged Ontario & Waterfall, 4 tagged Family).
        for i in 0..5 {
            let p = make_disk_photo(&trip_dir, &format!("nf_{}.jpg", i));
            let mut tags = vec!["Niagara Falls".to_string()];
            if i < 4 {
                tags.push("Ontario".to_string());
                tags.push("Waterfall".to_string());
                tags.push("Family".to_string());
            }
            store.add_tags_to_photos(&[&p], &tags);
            photos.push(p);
        }

        // 30 unrelated everyday photos, 29 of which have globally popular tag "Family"
        // (and 1 has "Ontario" alone).
        for i in 0..30 {
            let p = make_disk_photo(&other_dir, &format!("ev_{}.jpg", i));
            let mut tags = vec!["Everyday".to_string()];
            if i < 29 {
                tags.push("Family".to_string());
            }
            if i == 0 {
                tags.push("Ontario".to_string());
            }
            store.add_tags_to_photos(&[&p], &tags);
            photos.push(p);
        }

        // Target photo has ONLY "Niagara Falls".
        let target = make_disk_photo(&trip_dir, "nf_new.jpg");
        store.add_tags_to_photos(&[&target], &["Niagara Falls".to_string()]);
        photos.push(target.clone());

        let mut dismissed = HashSet::new();
        let recs = recommend_for(&store, &photos, &target, None, &dismissed);

        let rec_keys: Vec<&str> = recs.iter().map(|r| r.canonical_key.as_str()).collect();
        assert!(
            rec_keys.contains(&"waterfall") && rec_keys.contains(&"ontario"),
            "strongly associated tags must be recommended (got {:?})",
            rec_keys
        );
        assert!(
            !rec_keys.contains(&"family"),
            "globally ubiquitous tag with no excess lift over chance must NOT be recommended (got {:?})",
            rec_keys
        );
        assert!(
            recs[0].reason.contains("Niagara Falls"),
            "recommendation must include explainable reason (got {})",
            recs[0].reason
        );

        // Adding "Waterfall" immediately updates recommendations (removes Waterfall from list).
        store.add_tags_to_photos(&[&target], &["Waterfall".to_string()]);
        let recs_after_add = recommend_for(&store, &photos, &target, None, &dismissed);
        assert!(!recs_after_add.iter().any(|r| r.canonical_key == "waterfall"));
        assert!(recs_after_add.iter().any(|r| r.canonical_key == "ontario"));

        // Dismissing "Ontario" hides it without touching photos.
        dismissed.insert("ontario".to_string());
        let recs_dismissed = recommend_for(&store, &photos, &target, None, &dismissed);
        assert!(!recs_dismissed.iter().any(|r| r.canonical_key == "ontario"));

        // Removing "Waterfall" and clearing dismissed restores it again.
        dismissed.clear();
        store.remove_tag_from_photos(&[&target], "waterfall");
        let recs_after_remove = recommend_for(&store, &photos, &target, None, &dismissed);
        assert!(recs_after_remove.iter().any(|r| r.canonical_key == "waterfall"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn recommendations_handle_cold_start_selected_folder_scope_and_extensible_providers() {
        let root = temp_test_dir("rec_scope");
        let folder_winter = root.join("WinterTrip");
        let folder_summer = root.join("SummerTrip");

        // 1. Cold start: 0 or 1 tagged photo returns empty gracefully.
        let p_only = make_disk_photo(&folder_winter, "only.jpg");
        let mut store = TagStore::new(false);
        store.add_tags_to_photos(&[&p_only], &["Niagara Falls".to_string()]);
        let cold = recommend_for(&store, &[p_only.clone()], &p_only, None, &HashSet::new());
        assert!(cold.is_empty(), "cold-start library must return empty gracefully");

        // 2. Folder scope vs whole library: equal global co-occurrence with "Niagara Falls",
        //    but "Ice" occurs in WinterTrip while "Boat" occurs in SummerTrip.
        let mut photos = Vec::new();
        let mut store2 = TagStore::new(false);
        for i in 0..3 {
            let pw = make_disk_photo(&folder_winter, &format!("w_{}.jpg", i));
            store2.add_tags_to_photos(&[&pw], &["Niagara Falls".to_string(), "Ice".to_string()]);
            photos.push(pw);

            let ps = make_disk_photo(&folder_summer, &format!("s_{}.jpg", i));
            store2.add_tags_to_photos(&[&ps], &["Niagara Falls".to_string(), "Boat".to_string()]);
            photos.push(ps);
        }
        // Background noise photos so lift > 1.0.
        for i in 0..6 {
            let po = make_disk_photo(&root.join("Other"), &format!("o_{}.jpg", i));
            store2.add_tags_to_photos(&[&po], &["Other".to_string()]);
            photos.push(po);
        }

        let target_w = make_disk_photo(&folder_winter, "w_target.jpg");
        store2.add_tags_to_photos(&[&target_w], &["Niagara Falls".to_string()]);
        photos.push(target_w.clone());

        let winter_key = normalize_folder_key(&folder_winter);
        let scoped_recs = recommend_for(&store2, &photos, &target_w, Some(&winter_key), &HashSet::new());
        assert_eq!(
            scoped_recs[0].canonical_key, "ice",
            "selected folder affinity must boost local co-occurring tag 'Ice' above 'Boat'"
        );
        assert!(scoped_recs[0].reason.contains("in this folder"));

        // 3. Extensibility: custom provider plugs in cleanly alongside CoOccurrenceRecommender.
        struct MockFutureProvider;
        impl TagRecommendationProvider for MockFutureProvider {
            fn source(&self) -> RecommendationSource {
                RecommendationSource::AiAssisted
            }
            fn recommend(&self, _ctx: &RecommendationContext<'_>) -> Vec<TagRecommendation> {
                vec![TagRecommendation {
                    tag: "Rainbow".to_string(),
                    canonical_key: "rainbow".to_string(),
                    score: 99.0,
                    reason: "Suggested by future AI provider".to_string(),
                    source: RecommendationSource::AiAssisted,
                    co_occurrence_count: 0,
                    folder_match_count: 0,
                }]
            }
        }
        let mut engine = TagRecommendationEngine::default();
        engine.register_provider(Box::new(MockFutureProvider));
        let seeds = vec!["niagara falls".to_string()];
        let excluded: HashSet<String> = seeds.iter().cloned().collect();
        let dismissed = HashSet::new();
        let ctx = RecommendationContext {
            store: &store2,
            library_photos: &photos,
            seed_tags: &seeds,
            excluded_tags: &excluded,
            dismissed_tags: &dismissed,
            selected_folder_key: None,
            max_results: 5,
        };
        let combined = engine.recommend(&ctx);
        assert_eq!(combined[0].canonical_key, "rainbow");
        assert_eq!(combined[0].source, RecommendationSource::AiAssisted);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn tag_registry_persists_across_restarts_and_powers_ranked_autocomplete() {
        let root = temp_test_dir("registry_ac");
        let reg_path = root.join("tags.json");
        let dir_a = root.join("Trips");
        let p1 = make_disk_photo(&dir_a, "p1.jpg");
        let p2 = make_disk_photo(&dir_a, "p2.jpg");
        let p3 = make_disk_photo(&dir_a, "p3.jpg");

        {
            let mut store = TagStore::with_registry_path(true, Some(reg_path.clone()));
            store.add_tags_to_photos(
                &[&p1, &p2, &p3],
                &["Niagara Falls".to_string(), "Ontario".to_string()],
            );
            store.add_tags_to_photos(&[&p1], &["Night Sky".to_string(), "Fall Colors".to_string()]);
            store.add_tags_to_photos(&[&p2], &["Transylvania".to_string()]);
        }

        // Verify crash-safe versioned JSON written to tags.json.
        let raw = fs::read_to_string(&reg_path).unwrap();
        let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(json["version"], CURRENT_TAG_REGISTRY_VERSION);

        // Fresh TagStore with NO folders loaded yet still remembers all tags from tags.json!
        let mut reloaded = TagStore::with_registry_path(true, Some(reg_path.clone()));
        let empty_excl = HashSet::new();

        // Prefix matches ("Niagara Falls" > "Night Sky" by use_count) rank ahead of substring ("Transylvania")!
        let hits = reloaded.autocomplete_tags("ni", &[], &empty_excl, 6);
        let names: Vec<&str> = hits.iter().map(|s| s.display_name.as_str()).collect();
        assert_eq!(names, vec!["Niagara Falls", "Night Sky", "Transylvania"]);

        // Word-boundary prefix match ("fal") ranks "Fall Colors" (prefix) ahead of "Niagara Falls" (word boundary).
        let word_hits = reloaded.autocomplete_tags("fal", &[], &empty_excl, 6);
        let word_names: Vec<&str> = word_hits.iter().map(|s| s.display_name.as_str()).collect();
        assert_eq!(word_names, vec!["Fall Colors", "Niagara Falls"]);

        // Comma-separated active fragment excludes earlier draft tags and replaces only the active fragment.
        let multi_hits = reloaded.autocomplete_tags("Niagara Falls, ni", &[], &empty_excl, 6);
        let multi_names: Vec<&str> = multi_hits.iter().map(|s| s.display_name.as_str()).collect();
        assert_eq!(multi_names, vec!["Night Sky", "Transylvania"]);
        assert_eq!(
            replace_active_tag_fragment("Niagara Falls, ni", "Night Sky"),
            "Niagara Falls, Night Sky"
        );

        // Excluded tags already applied to the selected photo(s) are omitted.
        let mut excl = HashSet::new();
        excl.insert("niagara falls".to_string());
        let excl_hits = reloaded.autocomplete_tags("ni", &[], &excl, 6);
        let excl_names: Vec<&str> = excl_hits.iter().map(|s| s.display_name.as_str()).collect();
        assert_eq!(excl_names, vec!["Night Sky", "Transylvania"]);

        // Renaming and deleting update tags.json immediately.
        reloaded.rename_tag_globally("night sky", "Starry Night");
        assert!(reloaded
            .autocomplete_tags("star", &[], &empty_excl, 4)
            .iter()
            .any(|s| s.display_name == "Starry Night"));
        reloaded.delete_tag_globally("starry night");
        let after_del = TagStore::with_registry_path(true, Some(reg_path.clone()));
        assert!(after_del
            .autocomplete_tags("star", &[], &empty_excl, 4)
            .is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn embedded_keywords_populate_tags_and_search_while_staying_strictly_separate_from_sidecars() {
        let root = temp_test_dir("emb_sep");
        let p1 = make_disk_photo(&root, "falls.jpg");
        let p2 = make_disk_photo(&root, "lake.jpg");
        let photos = vec![p1.clone(), p2.clone()];

        let mut store = TagStore::new(true);
        assert!(store.set_embedded_keywords_batch(vec![
            (
                p1.key.clone(),
                vec!["Niagara Falls".to_string(), "Ontario".to_string()],
            ),
            (p2.key.clone(), vec!["Ontario".to_string()]),
        ]));

        // Must NOT create `.piccraft.json` for read-only embedded keywords!
        assert!(
            !root.join(SIDECAR_FILENAME).exists(),
            "embedded keywords must never write into .piccraft.json"
        );
        assert!(store.tags_for_photo(&p1).is_empty());
        assert_eq!(
            store.embedded_keywords_for_photo(&p1),
            vec!["Niagara Falls".to_string(), "Ontario".to_string()]
        );

        // Sidebar tag summary includes embedded keywords flagged as `is_embedded_only = true`.
        let summary = store.summarize_tags(&photos);
        let ont = summary.iter().find(|s| s.canonical_key == "ontario").unwrap();
        assert_eq!(ont.photo_count, 2);
        assert!(ont.is_embedded_only);
        assert!(store.photo_has_tag(&p1, "niagara falls"));

        // Adding a PicCraft tag with the same keyword marks it no longer embedded-only and avoids duplicates.
        store.add_tags_to_photos(&[&p1], &["Ontario".to_string()]);
        assert_eq!(
            store.all_effective_tags_for_photo(&p1),
            vec!["Ontario".to_string(), "Niagara Falls".to_string()]
        );
        let summary2 = store.summarize_tags(&photos);
        let ont2 = summary2.iter().find(|s| s.canonical_key == "ontario").unwrap();
        assert!(!ont2.is_embedded_only);
        assert_eq!(ont2.photo_count, 2, "must not double-count photo having both PicCraft + embedded tag");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn removing_or_renaming_embedded_tag_is_non_destructive_and_persists_across_reload() {
        let root = temp_test_dir("emb_hide_rename");
        let p1 = make_disk_photo(&root, "falls.jpg");
        let photos = vec![p1.clone()];

        let mut store = TagStore::new(true);
        store.set_embedded_keywords_batch(vec![(
            p1.key.clone(),
            vec!["18-200VR".to_string(), "D200".to_string()],
        )]);

        // Unified selection tags include embedded keywords directly without differentiation.
        let sel = store.summarize_selection_tags(&[&p1]);
        assert_eq!(sel.len(), 2);

        // Removing an embedded tag hides it non-destructively in `.piccraft.json`.
        assert_eq!(store.remove_tag_from_photos(&[&p1], "18-200vr"), 1);
        assert_eq!(store.all_effective_tags_for_photo(&p1), vec!["D200".to_string()]);
        assert_eq!(fs::read(root.join("falls.jpg")).unwrap(), b"original-image-bytes");

        // Reloading from disk preserves the suppression.
        let mut reloaded = TagStore::new(true);
        reloaded.load_for_photos(&photos, true);
        reloaded.set_embedded_keywords_batch(vec![(
            p1.key.clone(),
            vec!["18-200VR".to_string(), "D200".to_string()],
        )]);
        assert_eq!(reloaded.all_effective_tags_for_photo(&p1), vec!["D200".to_string()]);

        // Re-adding the hidden tag un-hides it cleanly.
        assert_eq!(reloaded.add_tags_to_photos(&[&p1], &["18-200VR".to_string()]), 1);
        assert!(reloaded.photo_has_tag(&p1, "18-200vr"));

        // Renaming an embedded tag across the library hides the old name and adds the new one.
        assert_eq!(reloaded.rename_tag_across_library(&photos, "d200", "Nikon D200"), 1);
        assert!(!reloaded.photo_has_tag(&p1, "d200"));
        assert!(reloaded.photo_has_tag(&p1, "nikon d200"));
        assert_eq!(fs::read(root.join("falls.jpg")).unwrap(), b"original-image-bytes");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn precomputed_co_occurrence_index_matches_full_recommender_results() {
        let root = temp_test_dir("co_idx_equiv");
        let trips = root.join("Trips");
        let home = root.join("Home");
        let p1 = make_disk_photo(&trips, "a.jpg");
        let p2 = make_disk_photo(&trips, "b.jpg");
        let p3 = make_disk_photo(&trips, "c.jpg");
        let p4 = make_disk_photo(&home, "d.jpg");
        let photos = vec![p1.clone(), p2.clone(), p3.clone(), p4.clone()];

        let mut store = TagStore::new(false);
        store.add_tags_to_photos(&[&p1, &p2, &p3], &["Niagara Falls".into(), "Canada".into()]);
        store.add_tags_to_photos(&[&p1, &p2], &["Waterfall".into()]);
        store.add_tags_to_photos(&[&p4], &["Family".into(), "Home".into()]);

        let seeds = vec!["niagara falls".to_string()];
        let excluded: HashSet<String> = ["niagara falls".to_string()].into_iter().collect();
        let dismissed = HashSet::new();
        let ctx = RecommendationContext {
            store: &store,
            library_photos: &photos,
            seed_tags: &seeds,
            excluded_tags: &excluded,
            dismissed_tags: &dismissed,
            selected_folder_key: Some(&p1.folder_key),
            max_results: 6,
        };

        let engine = TagRecommendationEngine::default();
        let expected = engine.recommend(&ctx);

        let mut idx = CoOccurrenceIndex::build_library(&store, &photos);
        let folder_iter = photos.iter().filter(|p| p.folder_key == p1.folder_key);
        idx.update_selected_folder(&store, folder_iter);
        let actual = idx.recommend(&ctx);

        assert_eq!(actual.len(), expected.len());
        for (a, e) in actual.iter().zip(expected.iter()) {
            assert_eq!(a.canonical_key, e.canonical_key);
            assert!((a.score - e.score).abs() < 1e-9);
            assert_eq!(a.co_occurrence_count, e.co_occurrence_count);
            assert_eq!(a.folder_match_count, e.folder_match_count);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn imported_people_unify_deduplicate_hide_rename_and_report_diagnostics() {
        let root = temp_test_dir("people_unify_non_destructive");
        let p1 = make_disk_photo(&root, "family_01.jpg");
        let p2 = make_disk_photo(&root, "family_02.jpg");
        let ini_path = root.join(".picasa.ini");
        let ini_bytes = b"[family_01.jpg]\nfaces=rect64(0102030405060708),1111222233334444\n[Contacts2]\n1111222233334444=Peter Beens;;\n";
        fs::write(&ini_path, ini_bytes).unwrap();
        let photos = vec![p1.clone(), p2.clone()];

        let mut store = TagStore::new(true);
        // Same name ("Peter Beens") appears in BOTH ordinary embedded keywords AND imported people!
        store.set_embedded_keywords_batch(vec![(
            p1.key.clone(),
            vec!["Niagara Falls".to_string(), "Peter Beens".to_string()],
        )]);
        store.set_imported_people_batch(vec![
            (
                p1.key.clone(),
                vec!["peter beens".to_string(), "Jodie Beens".to_string()],
                vec!["xmp-mwg-rs".to_string(), "picasa-ini-contacts2".to_string()],
            ),
            (
                p2.key.clone(),
                vec!["Jodie Beens".to_string()],
                vec!["iptc-person".to_string()],
            ),
        ]);

        // 1. Internal distinction preserved: embedded keywords vs imported people vs sidecars,
        //    while preferred display spelling ("Peter Beens") is preserved consistently.
        assert_eq!(store.embedded_keywords_for_photo(&p1), &["Niagara Falls", "Peter Beens"]);
        assert_eq!(store.imported_people_for_photo(&p1), &["Peter Beens", "Jodie Beens"]);
        assert!(store.tags_for_photo(&p1).is_empty(), "sidecar tags remain empty until user edits");

        // 2. Unified view deduplicates "Peter Beens" across embedded keyword & people sources.
        let eff1 = store.all_effective_tags_for_photo(&p1);
        assert_eq!(eff1.len(), 3, "duplicate across keyword + people must deduplicate (got {:?})", eff1);
        assert!(store.photo_has_tag(&p1, "peter beens"));
        assert!(store.photo_has_tag(&p1, "jodie beens"));
        assert!(store.photo_has_tag(&p1, "niagara falls"));

        // 3. Tag summaries & filtering include imported people cleanly.
        let summaries = store.summarize_tags(&photos);
        let jodie_summary = summaries
            .iter()
            .find(|s| s.canonical_key == "jodie beens")
            .expect("imported person must appear in sidebar tag summary");
        assert_eq!(jodie_summary.photo_count, 2);

        // 4. Diagnostics report exact photo count, unique people count, and source attribution.
        let stats = store.people_import_stats();
        assert_eq!(stats.photos_with_people, 2);
        assert_eq!(stats.unique_people_names, 2);
        let count_for = |src: &str| {
            stats
                .counts_by_source
                .iter()
                .find(|(s, _)| s == src)
                .map(|(_, c)| *c)
        };
        assert_eq!(count_for("xmp-mwg-rs"), Some(1));
        assert_eq!(count_for("picasa-ini-contacts2"), Some(1));
        assert_eq!(count_for("iptc-person"), Some(1));

        // 5. Removing an imported person tag hides it non-destructively in `.piccraft.json`.
        assert_eq!(store.remove_tag_from_photos(&[&p1], "jodie beens"), 1);
        assert!(!store.photo_has_tag(&p1, "jodie beens"));
        assert!(store.photo_has_tag(&p2, "jodie beens"));
        assert_eq!(fs::read(root.join("family_01.jpg")).unwrap(), b"original-image-bytes");
        assert_eq!(fs::read(&ini_path).unwrap(), ini_bytes);

        // 6. Renaming an imported person tag across the library hides old name & adds new sidecar tag.
        assert_eq!(store.rename_tag_across_library(&photos, "jodie beens", "Jodie B."), 1);
        assert!(!store.photo_has_tag(&p2, "jodie beens"));
        assert!(store.photo_has_tag(&p2, "jodie b."));

        // 7. Persists across restart/reload without ever mutating source image or `.picasa.ini`.
        let mut reloaded = TagStore::new(true);
        reloaded.load_for_photos(&photos, true);
        reloaded.set_imported_people_batch(vec![
            (
                p1.key.clone(),
                vec!["Peter Beens".to_string(), "Jodie Beens".to_string()],
                vec!["xmp-mwg-rs".to_string()],
            ),
            (
                p2.key.clone(),
                vec!["Jodie Beens".to_string()],
                vec!["iptc-person".to_string()],
            ),
        ]);
        assert!(!reloaded.photo_has_tag(&p1, "jodie beens"));
        assert!(!reloaded.photo_has_tag(&p2, "jodie beens"));
        assert!(reloaded.photo_has_tag(&p2, "jodie b."));
        assert_eq!(fs::read(root.join("family_01.jpg")).unwrap(), b"original-image-bytes");
        assert_eq!(fs::read(&ini_path).unwrap(), ini_bytes);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn editing_before_a_folder_is_loaded_keeps_its_saved_metadata() {
        let root = temp_test_dir("edit_before_load");
        let tagged = make_disk_photo(&root, "tagged.jpg");
        let edited = make_disk_photo(&root, "edited.jpg");
        let edits: [(&str, fn(&mut TagStore, &PhotoItem)); 6] = [
            ("tag", |s, p| {
                s.add_tags_to_photos(&[p], &["New".to_string()]);
            }),
            ("rating", |s, p| {
                s.set_rating_and_flag(p, Some(2), None);
            }),
            ("caption", |s, p| {
                s.set_caption(p, "Hello");
            }),
            ("alt text", |s, p| {
                s.set_alt_text(p, "Hello");
            }),
            ("rotation", |s, p| {
                s.set_rotation(p, 1);
            }),
            ("hide imported tag", |s, p| {
                s.set_embedded_keywords_batch(vec![(p.key.clone(), vec!["Lake".to_string()])]);
                s.remove_tag_from_photos(&[p], "lake");
            }),
        ];
        for (name, edit) in edits {
            let mut saved = TagStore::with_registry_path(true, None);
            saved.add_tags_to_photos(&[&tagged], &["Keep".to_string()]);
            saved.set_rating_and_flag(&edited, None, Some(PhotoFlag::Picked));

            // As at startup, or just after Sample Gallery Only is turned off: nothing loaded yet.
            let mut fresh = TagStore::with_registry_path(true, None);
            edit(&mut fresh, &edited);

            let mut reloaded = TagStore::with_registry_path(true, None);
            reloaded.load_for_photos(&[tagged.clone(), edited.clone()], true);
            assert!(reloaded.photo_has_tag(&tagged, "keep"), "{name} edit lost another photo's tag");
            assert_eq!(reloaded.rating_and_flag(&edited).1, PhotoFlag::Picked, "{name} edit lost the flag");
            let _ = fs::remove_file(root.join(SIDECAR_FILENAME));
        }
        let _ = fs::remove_dir_all(&root);
    }
}
