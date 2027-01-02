use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WatchMode {
    /// Actively monitors the folder and its subfolders for new/changed photos.
    ScanAlways,
    /// Scans the folder once when added or manually refreshed.
    ScanOnce,
}

impl WatchMode {
    pub fn label(self) -> &'static str {
        match self {
            WatchMode::ScanAlways => "Scan Always",
            WatchMode::ScanOnce => "Scan Once",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchedFolder {
    pub path: PathBuf,
    pub mode: WatchMode,
    /// Subfolders of `path` that PicCraft must not scan or show. Backward-compatible:
    /// older `watchedfolders.json` files simply omit this field.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub excluded: Vec<PathBuf>,
    /// Hidden folders are still scanned (per `mode`) and their thumbnails are cached, but
    /// they and their photos stay out of the folder tree, grid, and search until shown again.
    /// Backward-compatible: omitted from `watchedfolders.json` unless `true`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

impl WatchedFolder {
    /// Returns `true` if `folder` is one of this root's excluded folders or lies inside one.
    pub fn is_excluded(&self, folder: &Path) -> bool {
        if self.excluded.is_empty() {
            return false;
        }
        let key = normalize_folder_key(folder);
        self.excluded
            .iter()
            .any(|ex| folder_key_is_within(&key, &normalize_folder_key(ex)))
    }
}

/// Decides whether a photo folder belongs to a hidden watched root. The deepest watched root
/// containing the folder decides, so a visible root nested inside a hidden one stays visible
/// and a hidden root nested inside a visible one is hidden.
#[derive(Debug, Clone, Default)]
pub struct HiddenRootFilter {
    /// (canonical root key, hidden), deepest roots first. Empty when nothing is hidden.
    roots: Vec<(String, bool)>,
}

impl HiddenRootFilter {
    pub fn new(watched: &[WatchedFolder]) -> Self {
        if !watched.iter().any(|wf| wf.hidden) {
            return Self::default();
        }
        let mut roots: Vec<(String, bool)> = watched
            .iter()
            .map(|wf| (canonical_folder_key(&normalize_folder_key(&wf.path)), wf.hidden))
            .collect();
        roots.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
        Self { roots }
    }

    /// `true` when no watched root is hidden (every photo is visible).
    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    /// `canon_folder` must come from `canonical_folder_key`.
    pub fn is_hidden_canon(&self, canon_folder: &str) -> bool {
        self.roots
            .iter()
            .find(|(root, _)| canonical_key_is_within(canon_folder, root))
            .map(|(_, hidden)| *hidden)
            .unwrap_or(false)
    }

    pub fn is_hidden_folder(&self, folder_key: &str) -> bool {
        !self.is_empty() && self.is_hidden_canon(&canonical_folder_key(folder_key))
    }
}

/// Splits scanned photos into (visible, hidden) using the watched roots' `hidden` flags.
pub fn partition_hidden_photos(
    photos: Vec<PhotoItem>,
    watched: &[WatchedFolder],
) -> (Vec<PhotoItem>, Vec<PhotoItem>) {
    let filter = HiddenRootFilter::new(watched);
    if filter.is_empty() {
        return (photos, Vec::new());
    }
    photos
        .into_iter()
        .partition(|p| !filter.is_hidden_canon(&canonical_folder_key(&p.folder_key)))
}

/// Quick filter for Watch List views: every space-separated word in `query` must appear in the
/// folder's full path (case-insensitive). An empty query matches everything.
pub fn watched_folder_matches_filter(wf: &WatchedFolder, query: &str) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    let path = wf.path.to_string_lossy().to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|word| path.contains(word))
}

/// The watched roots that should appear in the folder tree.
pub fn visible_watched_folders(watched: &[WatchedFolder]) -> Vec<WatchedFolder> {
    watched.iter().filter(|wf| !wf.hidden).cloned().collect()
}

/// Excludes `folder_key` from the watched root that contains it (the deepest such root).
/// Returns the root's display path on success. The root itself cannot be excluded (remove it
/// from the Watch List instead), and folders outside every watched root are rejected.
pub fn exclude_folder_from_watch_list(
    watched: &mut [WatchedFolder],
    folder_key: &str,
) -> Result<String, String> {
    let norm = normalize_folder_key_str(folder_key);
    let mut best: Option<(usize, usize)> = None;
    for (idx, wf) in watched.iter().enumerate() {
        let root_key = normalize_folder_key(&wf.path);
        if folder_keys_equal(&root_key, &norm) {
            return Err(
                "This is a watched root folder. Use Remove from Watch List instead.".to_string(),
            );
        }
        if folder_key_is_within(&norm, &root_key) {
            let depth = root_key.len();
            if best.map(|(_, d)| depth > d).unwrap_or(true) {
                best = Some((idx, depth));
            }
        }
    }
    let Some((idx, _)) = best else {
        return Err("This folder is not inside a watched folder, so there is nothing to exclude.".to_string());
    };
    let wf = &mut watched[idx];
    if wf.is_excluded(Path::new(&norm)) {
        return Err("This folder is already excluded.".to_string());
    }
    // Drop narrower exclusions that the new one now covers.
    wf.excluded
        .retain(|ex| !folder_key_is_within(&normalize_folder_key(ex), &norm));
    wf.excluded.push(PathBuf::from(norm));
    Ok(wf.path.display().to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TreeViewMode {
    /// Full nested filesystem hierarchy grouping watched folders under shared
    /// ancestor directories (Picasa: Tree View / ID_VIEW_ALL).
    TreeView,
    /// Flat list of individual folders containing photos or watched roots
    /// (Picasa: Flat Folder View / ID_VIEW_FOLDERS).
    FlatFolderView,
    /// Compact tree rooted directly at explicitly watched folders without
    /// synthesizing shared parent directories (Picasa: Simplified Tree View / ID_VIEW_WATCHED).
    SimplifiedTreeView,
}

impl TreeViewMode {
    pub fn label(self) -> &'static str {
        match self {
            TreeViewMode::TreeView => "Tree View",
            TreeViewMode::FlatFolderView => "Flat Folder View",
            TreeViewMode::SimplifiedTreeView => "Simplified Tree",
        }
    }
}

/// The smallest and largest interface sizes, in percent.
pub const INTERFACE_SIZES: std::ops::RangeInclusive<u16> = 50..=300;

fn default_interface_size() -> u16 {
    100
}

fn is_default_interface_size(size: &u16) -> bool {
    *size == default_interface_size()
}

/// Which caption, stars or flag to keep when PicCraft's and the file's were both changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FileChoice {
    #[default]
    Ask,
    KeepPicCraft,
    UseFile,
}

impl FileChoice {
    pub fn is_ask(&self) -> bool {
        *self == Self::Ask
    }
}

/// Which website opens when the person clicks a photo's GPS position in the Inspector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MapService {
    /// OpenStreetMap, on its Shortbread layer, whose labels are sharper and easier to read.
    #[default]
    OpenStreetMap,
    GoogleMaps,
}

impl MapService {
    pub const ALL: [MapService; 2] = [MapService::OpenStreetMap, MapService::GoogleMaps];

    pub fn label(self) -> &'static str {
        match self {
            MapService::OpenStreetMap => "OpenStreetMap",
            MapService::GoogleMaps => "Google Maps",
        }
    }
}

/// What happens to a NEF after PicCraft made a DNG of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ConvertedNef {
    #[default]
    Keep,
    /// The hidden `.PicCraft` folder, which holds untouched originals.
    PicCraftFolder,
    Trash,
}

impl ConvertedNef {
    pub const ALL: [ConvertedNef; 3] = [ConvertedNef::Keep, ConvertedNef::PicCraftFolder, ConvertedNef::Trash];

    pub fn label(self) -> &'static str {
        match self {
            ConvertedNef::Keep => "Keep it in the same folder",
            ConvertedNef::PicCraftFolder => "Move it to PicCraft's folder for originals",
            ConvertedNef::Trash if cfg!(target_os = "windows") => "Move it to the Recycle Bin",
            ConvertedNef::Trash => "Move it to the Trash",
        }
    }

    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// How folders are ordered in the sidebar (Tree, Simplified and Flat views).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FolderSort {
    #[default]
    Name,
    /// Total size of the photos in the folder (including subfolders in tree views).
    Size,
    ImageCount,
    /// Most recently modified photo in the folder (including subfolders in tree views).
    LastEdited,
}

impl FolderSort {
    pub const ALL: [FolderSort; 4] = [
        FolderSort::Name,
        FolderSort::Size,
        FolderSort::ImageCount,
        FolderSort::LastEdited,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FolderSort::Name => "Folder name",
            FolderSort::Size => "Size on disk (largest first)",
            FolderSort::ImageCount => "Number of images (most first)",
            FolderSort::LastEdited => "Last edited (newest first)",
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct FolderStats {
    bytes: u64,
    count: usize,
    newest: i64,
}

impl FolderStats {
    fn add(&mut self, other: FolderStats) {
        self.bytes = self.bytes.saturating_add(other.bytes);
        self.count += other.count;
        self.newest = self.newest.max(other.newest);
    }
}

fn folder_order(
    sort: FolderSort,
    reverse: bool,
    a: (&str, FolderStats),
    b: (&str, FolderStats),
) -> std::cmp::Ordering {
    let by_name = a.0.to_lowercase().cmp(&b.0.to_lowercase()).then_with(|| a.0.cmp(b.0));
    let field = match sort {
        FolderSort::Name => by_name,
        FolderSort::Size => b.1.bytes.cmp(&a.1.bytes),
        FolderSort::ImageCount => b.1.count.cmp(&a.1.count),
        FolderSort::LastEdited => b.1.newest.cmp(&a.1.newest),
    };
    let field = if reverse { field.reverse() } else { field };
    field.then(by_name)
}

fn sort_folder_level(
    nodes: &mut Vec<FolderNode>,
    direct: &HashMap<String, FolderStats>,
    sort: FolderSort,
    reverse: bool,
) -> FolderStats {
    let mut items: Vec<(FolderNode, FolderStats)> = std::mem::take(nodes)
        .into_iter()
        .map(|mut node| {
            let mut st = direct
                .get(&canonical_folder_key(&node.key))
                .copied()
                .unwrap_or_default();
            st.add(sort_folder_level(&mut node.children, direct, sort, reverse));
            (node, st)
        })
        .collect();
    let mut total = FolderStats::default();
    for (_, st) in &items {
        total.add(*st);
    }
    items.sort_by(|a, b| folder_order(sort, reverse, (&a.0.name, a.1), (&b.0.name, b.1)));
    *nodes = items.into_iter().map(|(n, _)| n).collect();
    total
}

/// Reorders the sidebar folder tree and flat folder list by `sort` (optionally reversed).
/// In tree views each folder's size, image count and last-edited time include its subfolders.
pub fn sort_folder_views(
    roots: &mut Vec<FolderNode>,
    flat: &mut [FlatFolderEntry],
    photos: &[PhotoItem],
    sort: FolderSort,
    reverse: bool,
) {
    let mut direct: HashMap<String, FolderStats> = HashMap::new();
    if matches!(sort, FolderSort::Name | FolderSort::ImageCount) {
        for folder in flat.iter() {
            direct.entry(canonical_folder_key(&folder.key)).or_default().count = folder.photo_count;
        }
    } else {
        for p in photos {
            let st = direct
                .entry(canonical_folder_key(&p.folder_key))
                .or_default();
            st.bytes = st.bytes.saturating_add(p.file_size);
            st.count += 1;
            st.newest = st.newest.max(p.modified_secs);
        }
    }
    sort_folder_level(roots, &direct, sort, reverse);
    flat.sort_by(|a, b| {
        let sa = direct.get(&canonical_folder_key(&a.key)).copied().unwrap_or_default();
        let sb = direct.get(&canonical_folder_key(&b.key)).copied().unwrap_or_default();
        folder_order(sort, reverse, (&a.name, sa), (&b.name, sb))
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortField {
    Name,
    Date,
    Size,
    /// Star rating, highest first. Applied after the normal filter/sort (see
    /// `PicCraftApp::apply_marks_filter`); ties keep name order.
    Rating,
    /// By each photo's first tag, A to Z; photos with no tag come last. Applied after the normal
    /// filter/sort, like `Rating`.
    TagsAlpha,
    /// By how many photos share the photo's most-used tag, most first; untagged photos come last.
    TagsPopular,
}

impl SortField {
    pub fn label(self) -> &'static str {
        match self {
            SortField::Name => "Name",
            SortField::Date => "Date",
            SortField::Size => "Size",
            SortField::Rating => "Rating",
            SortField::TagsAlpha => "Tags (A-Z)",
            SortField::TagsPopular => "Tags (most used)",
        }
    }

    /// The sort the generic filter/search engine performs. Rating is layered on top afterwards,
    /// so the engine sorts by name and the rating pass keeps that order for equal ratings.
    pub fn underlying(self) -> SortField {
        match self {
            SortField::Rating | SortField::TagsAlpha | SortField::TagsPopular => SortField::Name,
            other => other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Library,
    Viewer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhotoSource {
    Disk(PathBuf),
}

#[derive(Debug, Clone)]
pub struct PhotoItem {
    /// Unique stable key (full disk path or virtual sample key).
    pub key: String,
    pub source: PhotoSource,
    pub filename: String,
    /// Canonical-ish folder key that this photo belongs to.
    pub folder_key: String,
    /// Display name of the immediate folder.
    pub folder_name: String,
    pub file_size: u64,
    /// Unix timestamp in seconds (modified time).
    pub modified_secs: i64,
    pub format_label: String,
    pub dimensions: Option<(u32, u32)>,
}

impl PhotoItem {
    pub fn display_size(&self) -> String {
        format_bytes(self.file_size)
    }

    pub fn display_date(&self) -> String {
        match local_time(self.modified_secs) {
            Some(local) => local.strftime("%Y-%m-%d %H:%M").to_string(),
            None => "Unknown".to_string(),
        }
    }
}

/// Unix seconds as the time on this computer's clock. `None` if it is too far off to be a date.
pub fn local_time(secs: i64) -> Option<jiff::ZonedDateTime> {
    Some(jiff::Timestamp::from_second(secs).ok()?.to_zoned_datetime(jiff::tz::TimeZone::system()))
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= 100.0 * MB {
        format!("{:.0} MB", b / MB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

#[derive(Debug, Clone)]
pub struct FolderNode {
    pub key: String,
    pub name: String,
    pub full_path_display: String,
    pub direct_photo_count: usize,
    pub total_photo_count: usize,
    pub watch_mode: Option<WatchMode>,
    pub children: Vec<FolderNode>,
}

#[derive(Debug, Clone)]
pub struct FlatFolderEntry {
    pub key: String,
    pub name: String,
    pub full_path_display: String,
    pub photo_count: usize,
    pub watch_mode: Option<WatchMode>,
}

/// A user-configured application that can open one or more selected photos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenWithApp {
    pub name: String,
    pub path: PathBuf,
}

/// Independently toggled search fields shown in the search-box options pop-up and
/// persisted across sessions in `watchedfolders.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SearchOptions {
    #[serde(default = "default_true")]
    pub file_name: bool,
    #[serde(default = "default_true")]
    pub folder_name: bool,
    #[serde(default = "default_true")]
    pub full_folder_path: bool,
    #[serde(default = "default_true")]
    pub tags_keywords: bool,
    #[serde(default = "default_true")]
    pub people: bool,
    /// Photo captions (the free-text Caption box in the Inspector).
    #[serde(default = "default_true")]
    pub captions: bool,
    /// Alt text from the folder's `.piccraft.json` sidecar. Off by default so ordinary
    /// searches retain their historical scope; `alt:` always searches it explicitly.
    #[serde(default)]
    pub alt_text: bool,
    #[serde(default)]
    pub file_type: bool,
    #[serde(default)]
    pub date_metadata: bool,
    /// When false (default), File name / Folder name / Full folder path use substring matching
    /// while Tags & People use token-boundary matching. When true, requires exact matches.
    #[serde(default)]
    pub exact_match: bool,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            file_name: true,
            folder_name: true,
            full_folder_path: true,
            tags_keywords: true,
            people: true,
            captions: true,
            alt_text: false,
            file_type: false,
            date_metadata: false,
            exact_match: false,
        }
    }
}

impl SearchOptions {
    pub fn none() -> Self {
        Self {
            file_name: false,
            folder_name: false,
            full_folder_path: false,
            tags_keywords: false,
            people: false,
            captions: false,
            alt_text: false,
            file_type: false,
            date_metadata: false,
            exact_match: false,
        }
    }

    pub fn all() -> Self {
        Self {
            file_name: true,
            folder_name: true,
            full_folder_path: true,
            tags_keywords: true,
            people: true,
            captions: true,
            alt_text: true,
            file_type: true,
            date_metadata: true,
            exact_match: false,
        }
    }

    pub fn any_enabled(&self) -> bool {
        self.file_name
            || self.folder_name
            || self.full_folder_path
            || self.tags_keywords
            || self.people
            || self.captions
            || self.alt_text
            || self.file_type
            || self.date_metadata
    }

    pub fn enabled_field_labels(&self) -> Vec<&'static str> {
        let mut out = Vec::with_capacity(9);
        if self.file_name {
            out.push("File name");
        }
        if self.folder_name {
            out.push("Folder name");
        }
        if self.full_folder_path {
            out.push("Full folder path");
        }
        if self.tags_keywords {
            out.push("Tags/keywords");
        }
        if self.people {
            out.push("People");
        }
        if self.captions {
            out.push("Captions");
        }
        if self.alt_text {
            out.push("Alt text");
        }
        if self.file_type {
            out.push("File type");
        }
        if self.date_metadata {
            out.push("Date");
        }
        out
    }

    /// Compact short labels for the visible toolbar scope indicator.
    pub fn short_field_labels(&self) -> Vec<&'static str> {
        let mut out = Vec::with_capacity(9);
        if self.file_name {
            out.push("Name");
        }
        if self.folder_name {
            out.push("Folder");
        }
        if self.full_folder_path {
            out.push("Path");
        }
        if self.tags_keywords {
            out.push("Tags");
        }
        if self.people {
            out.push("People");
        }
        if self.captions {
            out.push("Captions");
        }
        if self.alt_text {
            out.push("Alt text");
        }
        if self.file_type {
            out.push("Type");
        }
        if self.date_metadata {
            out.push("Date");
        }
        out
    }

    /// Compact toolbar indicator making the active search scope immediately obvious.
    /// Never displays "Default" once the user customizes any toggle.
    pub fn compact_scope_label(&self) -> String {
        if *self == Self::default() {
            return "Default (6)".to_string();
        }
        let labels = self.short_field_labels();
        let base = match labels.len() {
            0 => "None (0)".to_string(),
            1 => labels[0].to_string(),
            2 => format!("{}, {}", labels[0], labels[1]),
            3 => format!("{}, {}, {}", labels[0], labels[1], labels[2]),
            9 => "All (9)".to_string(),
            n => format!("{}, {} +{}", labels[0], labels[1], n - 2),
        };
        if self.exact_match {
            format!("{} [Exact]", base)
        } else {
            base
        }
    }

    pub fn searched_fields_sentence(&self) -> String {
        let labels = self.enabled_field_labels();
        if labels.is_empty() {
            "no fields (all search fields are disabled)".to_string()
        } else if self.exact_match {
            format!("{} (Exact Match)", labels.join(", "))
        } else {
            labels.join(", ")
        }
    }
}

/// Controls which folders appear in the sidebar folder tree while a search query is active.
/// Strictly separate from `SearchOptions`: changing this setting never alters the search query,
/// matching fields, or photo search result set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SearchFolderVisibility {
    /// Default: show only folders containing photos that match the active search (while always
    /// keeping the selected folder, newly created folders, and drag-and-drop targets visible).
    #[default]
    MatchingFoldersOnly,
    /// Show every watched/known folder in the tree while still filtering the photo grid to
    /// matching results, displaying `(match/total)` counts and clearly marking empty folders.
    ShowAllFolders,
    /// Keep the selected folder visible and show its complete subtree (including empty and
    /// zero-match subfolders) alongside any other folders matching the active search.
    ShowSelectedAndDescendants,
}

impl SearchFolderVisibility {
    pub fn label(self) -> &'static str {
        match self {
            SearchFolderVisibility::MatchingFoldersOnly => "Matching folders only",
            SearchFolderVisibility::ShowAllFolders => "Show all folders",
            SearchFolderVisibility::ShowSelectedAndDescendants => {
                "Show selected folder and descendants"
            }
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            SearchFolderVisibility::MatchingFoldersOnly => "Matching only",
            SearchFolderVisibility::ShowAllFolders => "All folders",
            SearchFolderVisibility::ShowSelectedAndDescendants => "Selected subtree",
        }
    }

    pub fn tooltip(self) -> &'static str {
        match self {
            SearchFolderVisibility::MatchingFoldersOnly => {
                "Show only folders containing matching photos (always keeps the selected folder, newly created folders, and drag-and-drop targets visible)."
            }
            SearchFolderVisibility::ShowAllFolders => {
                "Show the complete folder tree while keeping the photo grid filtered to search matches, displaying both matching and total photo counts."
            }
            SearchFolderVisibility::ShowSelectedAndDescendants => {
                "Keep the selected folder visible and expanded with its complete subtree, including empty folders and folders with zero matches."
            }
        }
    }

    pub fn next(self) -> Self {
        match self {
            SearchFolderVisibility::MatchingFoldersOnly => SearchFolderVisibility::ShowAllFolders,
            SearchFolderVisibility::ShowAllFolders => {
                SearchFolderVisibility::ShowSelectedAndDescendants
            }
            SearchFolderVisibility::ShowSelectedAndDescendants => {
                SearchFolderVisibility::MatchingFoldersOnly
            }
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default = "default_config_version")]
    pub version: u32,
    pub watched_folders: Vec<WatchedFolder>,
    /// Folders where the user explicitly opted into RAW discovery. Other watched folders remain RAW-free.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub raw_scan_folders: Vec<PathBuf>,
    /// Use camera-embedded JPEG previews for RAW files instead of developing sensor data.
    #[serde(default)]
    pub use_embedded_raw_previews: bool,
    #[serde(default)]
    pub pair_raw_jpeg: bool,
    /// View > Show Versions is off, so virtual versions are not listed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_versions: bool,
    #[serde(default)]
    pub embedded_nef: bool,
    /// Per-extension choices override the earlier global and NEF-only preferences.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub raw_camera_previews: BTreeMap<String, bool>,
    /// What was last chosen for a NEF that was converted to DNG.
    #[serde(default, skip_serializing_if = "ConvertedNef::is_default")]
    pub converted_nef: ConvertedNef,
    /// Do that every time, without asking.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub converted_nef_always: bool,
    /// Don't say that the edits of a RAW are kept in PicCraft only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_kept_note: bool,
    pub show_sample_gallery: bool,
    /// Show nothing but the Sample Gallery, for demonstrations. Omitted when off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sample_gallery_only: bool,
    #[serde(default = "default_preview_max_edge")]
    pub preview_max_edge: u32,
    /// Folder holding the thumbnail and preview cache; `None` means the system default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_dir: Option<PathBuf>,
    /// List sidebar tags A to Z instead of most used first. Omitted when off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sidebar_tags_alphabetical: bool,
    #[serde(default = "default_sidebar_tags_height")]
    pub sidebar_tags_height: f32,
    /// Height of the sidebar Albums list in pixels; 0 means fit the albums (up to five rows).
    #[serde(default)]
    pub sidebar_albums_height: f32,
    #[serde(default = "default_sidebar_watch_list_height")]
    pub sidebar_watch_list_height: f32,
    #[serde(default = "default_true")]
    pub sidebar_folders_expanded: bool,
    #[serde(default = "default_true")]
    pub sidebar_tags_expanded: bool,
    #[serde(default = "default_true")]
    pub sidebar_watch_list_expanded: bool,
    #[serde(default = "default_true")]
    pub left_panel_open: bool,
    // Remembered collapsible right inspector panel state & individual section states
    #[serde(default = "default_true")]
    pub right_panel_open: bool,
    #[serde(default = "default_right_panel_width")]
    pub right_panel_width: f32,
    #[serde(default = "default_true")]
    pub right_info_expanded: bool,
    #[serde(default = "default_true")]
    pub right_tags_expanded: bool,
    #[serde(default = "default_true")]
    pub right_recs_expanded: bool,
    #[serde(default = "default_right_info_height")]
    pub right_info_height: f32,
    #[serde(default = "default_right_recs_height")]
    pub right_recs_height: f32,
    // Remembered window position, size, and last library view position
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_y: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_height: Option<f32>,
    #[serde(default)]
    pub window_maximized: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_selected_folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_tree_mode: Option<TreeViewMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_sort_field: Option<SortField>,
    #[serde(default)]
    pub last_sort_reverse: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_thumb_slider: Option<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub last_expanded_folders: Vec<String>,
    /// Search Options pop-up toggles. Never saved: every session starts with the defaults.
    #[serde(skip)]
    pub search_options: SearchOptions,
    // Persisted sidebar folder-tree visibility mode during active search (strictly separate from SearchOptions)
    #[serde(default)]
    pub search_folder_visibility: SearchFolderVisibility,
    // Persisted Photo Viewer bottom filmstrip height (clamped safely on restore)
    #[serde(default = "default_filmstrip_height")]
    pub filmstrip_height: f32,
    /// Photo Viewer: move to the next photo after rating or flagging one.
    #[serde(default)]
    pub viewer_auto_advance: bool,
    /// Move photos dragged onto a watched folder immediately, without the confirmation dialog.
    #[serde(default)]
    pub auto_confirm_moves: bool,
    /// Ask before moving photos to the Trash / Recycle Bin. On by default; omitted when on.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub confirm_delete: bool,
    /// The folder, inside each photo's own folder, that exported copies are saved in, and any
    /// extra names the user has added. Omitted until changed from `exports`.
    #[serde(default, skip_serializing_if = "crate::export::ExportFolders::is_default")]
    pub export_folders: crate::export::ExportFolders,
    /// Show only the photos directly in the selected folder, not those in its subfolders
    /// ("Include subfolders" is unticked). Omitted when off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub this_folder_only: bool,
    /// While subfolders are included, show each folder's photos under its own heading instead of
    /// sorting them all together. Omitted when off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub group_by_folder: bool,
    /// Sidebar folder ordering; defaults keep the original name order.
    #[serde(default)]
    pub folder_sort: FolderSort,
    #[serde(default)]
    pub folder_sort_reverse: bool,
    /// When false (default), scans skip the contents of macOS application bundles (`*.app`).
    #[serde(default)]
    pub scan_inside_app_bundles: bool,
    /// Folder names ignored wherever they are in the watched folders; `*` stands for any
    /// characters. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignored_folder_names: Vec<String>,
    /// Names PicCraft ignores to begin with that the user wants scanned. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scanned_folder_names: Vec<String>,
    /// When true, photos that are too large to decode safely (large TIFF scans and the like) are not
    /// counted or listed as failed files. They are still skipped; nothing about the files changes.
    #[serde(default)]
    pub ignore_large_images: bool,
    /// Ask GitHub once at launch whether a newer PicCraft exists (Help menu switch; on by default).
    #[serde(default = "default_true")]
    pub check_updates_on_startup: bool,
    /// What to do when a photo's caption, stars or flag was changed both in PicCraft and in its file.
    #[serde(default, skip_serializing_if = "FileChoice::is_ask")]
    pub file_conflicts: FileChoice,
    /// How large everything is drawn, in percent (View > Interface Size, or Ctrl and + or -).
    #[serde(default = "default_interface_size", skip_serializing_if = "is_default_interface_size")]
    pub interface_size: u16,
    /// The folder the cache was last backed up to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_folder: Option<PathBuf>,
    /// Where a photo's GPS position opens (Tools menu; OpenStreetMap by default).
    #[serde(default)]
    pub map_service: MapService,
    /// Show a map in the Inspector. Off until the person turns it on, because it asks OpenStreetMap
    /// for the area around the photo.
    #[serde(default)]
    pub show_map: bool,
    /// Most disk space (in MB) the viewer previews may use; the least recently viewed are removed
    /// automatically when it is exceeded. `0` means unlimited. Thumbnails are never removed.
    #[serde(default = "default_preview_cache_limit_mb")]
    pub preview_cache_limit_mb: u64,
    // Optional fallback preparation mode (`Tools -> Performance -> Finish library preparation before browsing`).
    // Disabled by default so normal browsing stays available with adaptive throttling and manual Pause Caching.
    #[serde(default)]
    pub finish_prep_before_browsing: bool,
    // Configurable startup grace period (seconds, default 3.0s) after the first usable UI frame
    // before background thumbnail caching begins so window painting, clicks, and browsing stay instant.
    #[serde(default = "default_startup_grace_secs")]
    pub startup_grace_period_secs: f32,
    /// Applications shown in photo context menus under Open with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open_with_apps: Vec<OpenWithApp>,
    /// What was chosen for the last import from a camera or memory card. Omitted until then.
    #[serde(default, skip_serializing_if = "crate::import::Choices::is_default")]
    pub import: crate::import::Choices,
}

fn default_true() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

fn default_preview_cache_limit_mb() -> u64 {
    1024
}

fn default_config_version() -> u32 {
    1
}

fn default_preview_max_edge() -> u32 {
    crate::disk_cache::DEFAULT_PREVIEW_MAX_EDGE
}

pub fn default_sidebar_tags_height() -> f32 {
    112.0
}

pub fn default_sidebar_watch_list_height() -> f32 {
    72.0
}

pub fn default_right_panel_width() -> f32 {
    286.0
}

pub fn default_right_info_height() -> f32 {
    180.0
}

pub fn default_right_recs_height() -> f32 {
    120.0
}

pub fn default_filmstrip_height() -> f32 {
    96.0
}

pub fn default_startup_grace_secs() -> f32 {
    3.0
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: default_config_version(),
            watched_folders: Vec::new(),
            raw_scan_folders: Vec::new(),
            use_embedded_raw_previews: false,
            pair_raw_jpeg: false,
            hide_versions: false,
            embedded_nef: false,
            raw_camera_previews: BTreeMap::new(),
            converted_nef: ConvertedNef::Keep,
            converted_nef_always: false,
            hide_kept_note: false,
            show_sample_gallery: true,
            sample_gallery_only: false,
            preview_max_edge: default_preview_max_edge(),
            cache_dir: None,
            sidebar_tags_alphabetical: false,
            sidebar_tags_height: default_sidebar_tags_height(),
            sidebar_albums_height: 0.0,
            sidebar_watch_list_height: default_sidebar_watch_list_height(),
            sidebar_folders_expanded: true,
            sidebar_tags_expanded: true,
            sidebar_watch_list_expanded: true,
            left_panel_open: true,
            right_panel_open: true,
            right_panel_width: default_right_panel_width(),
            right_info_expanded: true,
            right_tags_expanded: true,
            right_recs_expanded: true,
            right_info_height: default_right_info_height(),
            right_recs_height: default_right_recs_height(),
            window_x: None,
            window_y: None,
            window_width: None,
            window_height: None,
            window_maximized: false,
            last_selected_folder: None,
            last_tree_mode: None,
            last_sort_field: None,
            last_sort_reverse: false,
            last_thumb_slider: None,
            last_expanded_folders: Vec::new(),
            search_options: SearchOptions::default(),
            search_folder_visibility: SearchFolderVisibility::default(),
            filmstrip_height: default_filmstrip_height(),
            viewer_auto_advance: false,
            auto_confirm_moves: false,
            export_folders: Default::default(),
            confirm_delete: true,
            this_folder_only: false,
            group_by_folder: false,
            folder_sort: FolderSort::Name,
            folder_sort_reverse: false,
            scan_inside_app_bundles: false,
            ignored_folder_names: Vec::new(),
            scanned_folder_names: Vec::new(),
            ignore_large_images: false,
            check_updates_on_startup: true,
            file_conflicts: FileChoice::Ask,
            interface_size: default_interface_size(),
            backup_folder: None,
            map_service: MapService::OpenStreetMap,
            show_map: false,
            preview_cache_limit_mb: default_preview_cache_limit_mb(),
            finish_prep_before_browsing: false,
            startup_grace_period_secs: default_startup_grace_secs(),
            open_with_apps: Vec::new(),
            import: Default::default(),
        }
    }
}

impl AppConfig {
    /// Whether the selected folder's view includes photos in its subfolders.
    pub fn include_subfolders(&self) -> bool {
        !self.this_folder_only
    }

    /// The ignored folder names as the scanner uses them.
    pub fn ignore_rules(&self) -> crate::scanner::IgnoreRules {
        crate::scanner::IgnoreRules {
            added: self.ignored_folder_names.clone(),
            allowed: self.scanned_folder_names.clone(),
        }
    }

    /// Returns the sanitized startup grace period before background thumbnail caching begins.
    pub fn startup_grace_duration(&self) -> std::time::Duration {
        let secs = if self.startup_grace_period_secs.is_finite() {
            self.startup_grace_period_secs.clamp(0.0, 15.0)
        } else {
            default_startup_grace_secs()
        };
        std::time::Duration::from_secs_f32(secs)
    }

    /// Returns sanitized `(optional_position, inner_size, maximized)` for viewport startup,
    /// filtering out minimized/sentinel Windows coordinates (like `-32000`).
    pub fn sanitized_window_geometry(&self) -> (Option<[f32; 2]>, [f32; 2], bool) {
        let w = self
            .window_width
            .filter(|v| v.is_finite() && *v >= 840.0 && *v <= 7680.0)
            .unwrap_or(1240.0);
        let h = self
            .window_height
            .filter(|v| v.is_finite() && *v >= 560.0 && *v <= 4320.0)
            .unwrap_or(800.0);
        let pos = match (self.window_x, self.window_y) {
            (Some(x), Some(y))
                if x.is_finite()
                    && y.is_finite()
                    && (-4000.0..=10000.0).contains(&x)
                    && (-2000.0..=6000.0).contains(&y) =>
            {
                Some([x, y])
            }
            _ => None,
        };
        (pos, [w, h], self.window_maximized)
    }

    pub fn config_path() -> Option<PathBuf> {
        directories::ProjectDirs::from("com", "PicCraft", "PicCraft")
            .map(|dirs| dirs.config_dir().join("watchedfolders.json"))
    }

    pub fn load() -> Self {
        if let Some(path) = Self::config_path() {
            if let Ok(raw) = std::fs::read_to_string(&path) {
                if let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw) {
                    return cfg;
                }
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        if let Some(path) = Self::config_path() {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string_pretty(self) {
                let _ = craft_atomic::atomic_write(&path, json.as_bytes());
            }
        }
    }
}

/// Parsed, separator-normalized representation of a filesystem path.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedPath {
    /// Root prefix, e.g. `"D:"`, `"\\\\server\\share"`, `"/"`, or `""` for relative paths.
    root: String,
    /// Preferred separator for rebuilding display paths (`'\\'` for Windows/UNC, `'/'` otherwise).
    sep: char,
    /// Whether path segments should be compared case-insensitively.
    case_insensitive: bool,
    /// Non-empty path components below `root`.
    components: Vec<String>,
}

impl ParsedPath {
    fn parse(raw: &str) -> Self {
        let trimmed = raw.trim();
        let bytes = trimmed.as_bytes();

        // 1. UNC path: \\server\share\... or //server/share/...
        if trimmed.starts_with("\\\\") || trimmed.starts_with("//") {
            let rest = trimmed.trim_start_matches(['\\', '/']);
            let mut parts = rest.split(['\\', '/']).filter(|s| !s.is_empty());
            let server = parts.next().unwrap_or("");
            let share = parts.next().unwrap_or("");
            let root = if !server.is_empty() && !share.is_empty() {
                format!("\\\\{}\\{}", server, share)
            } else if !server.is_empty() {
                format!("\\\\{}", server)
            } else {
                "\\\\".to_string()
            };
            let components: Vec<String> = parts.map(|s| s.to_string()).collect();
            return Self {
                root,
                sep: '\\',
                case_insensitive: true,
                components,
            };
        }

        // 2. Windows drive path: C:\... or C:/... or C:
        if bytes.len() >= 2
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes.len() == 2 || bytes[2] == b'\\' || bytes[2] == b'/')
        {
            let drive = (bytes[0] as char).to_ascii_uppercase();
            let root = format!("{}:", drive);
            let rest = &trimmed[2..];
            let components: Vec<String> = rest
                .split(['\\', '/'])
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect();
            return Self {
                root,
                sep: '\\',
                case_insensitive: true,
                components,
            };
        }

        // 3. POSIX absolute path: /...
        if trimmed.starts_with('/') || trimmed.starts_with('\\') {
            let sep = if cfg!(windows) && trimmed.starts_with('\\') {
                '\\'
            } else {
                '/'
            };
            let components: Vec<String> = trimmed
                .split(['\\', '/'])
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect();
            return Self {
                root: sep.to_string(),
                sep,
                case_insensitive: cfg!(windows),
                components,
            };
        }

        // 4. Relative path fallback
        let sep = if cfg!(windows) || trimmed.contains('\\') {
            '\\'
        } else {
            '/'
        };
        let components: Vec<String> = trimmed
            .split(['\\', '/'])
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect();
        Self {
            root: String::new(),
            sep,
            case_insensitive: cfg!(windows),
            components,
        }
    }

    fn is_windows_drive(&self) -> bool {
        let b = self.root.as_bytes();
        b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
    }

    /// Reconstructs the normalized display/filesystem path string up to `depth` components
    /// (`depth == 0` yields the root itself, e.g. `"D:\\"` or `"/"`).
    fn path_at_depth(&self, depth: usize) -> String {
        let take = depth.min(self.components.len());
        if take == 0 {
            if self.is_windows_drive() {
                return format!("{}{}", self.root, self.sep);
            }
            return self.root.clone();
        }
        let joined = self.components[..take].join(&self.sep.to_string());
        if self.root.is_empty() {
            joined
        } else if self.root == "/" || self.root == "\\" {
            format!("{}{}", self.root, joined)
        } else {
            format!("{}{}{}", self.root, self.sep, joined)
        }
    }

    fn full_display_path(&self) -> String {
        self.path_at_depth(self.components.len())
    }

    fn match_token(&self, s: &str) -> String {
        if self.case_insensitive {
            s.to_lowercase()
        } else {
            s.to_string()
        }
    }

    fn canonical_key(&self) -> String {
        let full = self.full_display_path();
        if self.case_insensitive {
            full.to_lowercase()
        } else {
            full
        }
    }
}

/// Normalizes a filesystem path string for consistent folder keys (handles both `\` and `/`
/// and strips trailing separators while preserving drive/root prefixes).
pub fn normalize_folder_key(path: &Path) -> String {
    normalize_folder_key_str(&path.to_string_lossy())
}

/// Normalizes a folder key string.
pub fn normalize_folder_key_str(raw: &str) -> String {
    ParsedPath::parse(raw).full_display_path()
}

/// Returns a canonical comparison key for lookups, selection matching, and expand/collapse state.
/// On Windows (and for Windows drive/UNC paths), comparison is case-insensitive.
pub fn canonical_folder_key(raw: &str) -> String {
    thread_local! {
        /// The last folder asked about and its answer. Going through a library asks about the same
        /// folder for one photo after another.
        static LAST: std::cell::RefCell<(String, String)> = const { std::cell::RefCell::new((String::new(), String::new())) };
    }
    LAST.with_borrow_mut(|(asked, answer)| {
        if asked != raw || raw.is_empty() {
            *answer = ParsedPath::parse(raw).canonical_key();
            raw.clone_into(asked);
        }
        answer.clone()
    })
}

/// Checks whether two folder keys represent the same folder after path/case normalization.
pub fn folder_keys_equal(a: &str, b: &str) -> bool {
    canonical_folder_key(a) == canonical_folder_key(b)
}

/// Whether a photo in folder `cand_canon` belongs to the view of folder `folder_canon`: in the folder
/// itself, or anywhere below it when `include_subfolders` is on.
pub fn canonical_key_in_view(cand_canon: &str, folder_canon: &str, include_subfolders: bool) -> bool {
    if include_subfolders {
        canonical_key_is_within(cand_canon, folder_canon)
    } else {
        cand_canon == folder_canon
    }
}

/// One folder's run of photos in a list grouped by folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderSection {
    pub title: String,
    pub count: usize,
}

/// Canonical keys of every folder in the tree, from top to bottom as the sidebar lists them.
pub fn tree_folder_order(roots: &[FolderNode]) -> Vec<String> {
    let mut out = Vec::new();
    for node in roots {
        out.push(canonical_folder_key(&node.key));
        out.extend(tree_folder_order(&node.children));
    }
    out
}

/// Regroups `indices` so each folder's photos are together, keeping their order within a folder.
/// The selected folder comes first, then the rest in `folder_order`, then any it does not list, by
/// path. Returns one section per folder, or none when every photo is directly in the selected
/// folder, where a heading would only repeat its name.
pub fn group_indices_by_folder(
    indices: &mut Vec<usize>,
    photos: &[PhotoItem],
    photo_canon_folders: &[String],
    selected_folder_key: &str,
    folder_order: &[String],
) -> Vec<FolderSection> {
    let selected = canonical_folder_key(selected_folder_key);
    let mut by_folder: HashMap<String, Vec<usize>> = HashMap::new();
    for &i in indices.iter() {
        match photo_canon_folders.get(i) {
            Some(canon) => match by_folder.get_mut(canon) {
                Some(list) => list.push(i),
                None => {
                    by_folder.insert(canon.clone(), vec![i]);
                }
            },
            None => by_folder
                .entry(canonical_folder_key(&photos[i].folder_key))
                .or_default()
                .push(i),
        }
    }
    if by_folder.keys().all(|k| *k == selected) {
        return Vec::new();
    }
    let rank: HashMap<&str, usize> =
        folder_order.iter().enumerate().map(|(n, k)| (k.as_str(), n)).collect();
    let mut groups: Vec<(String, Vec<usize>)> = by_folder.into_iter().collect();
    groups.sort_by_cached_key(|(canon, _)| {
        let place = rank.get(canon.as_str()).copied().unwrap_or(usize::MAX);
        (*canon != selected, place, canon.clone())
    });

    indices.clear();
    let mut sections = Vec::with_capacity(groups.len());
    for (_, list) in groups {
        sections.push(FolderSection {
            title: section_title(&photos[list[0]].folder_key, selected_folder_key),
            count: list.len(),
        });
        indices.extend(list);
    }
    sections
}

/// The path of `folder_key` below `selected_folder_key`, such as `Day 1 › Beach`. The selected
/// folder itself goes by its own name.
fn section_title(folder_key: &str, selected_folder_key: &str) -> String {
    let parts = |key: &str| -> Vec<String> {
        key.split(['\\', '/']).filter(|p| !p.is_empty()).map(str::to_string).collect()
    };
    let folder = parts(folder_key);
    let below = folder.get(parts(selected_folder_key).len()..).unwrap_or_default();
    if below.is_empty() {
        folder.last().cloned().unwrap_or_else(|| folder_key.to_string())
    } else {
        below.join(" \u{203A} ")
    }
}

/// Fast, zero-allocation exact path-boundary check operating on pre-canonicalized keys
/// produced by `canonical_folder_key(...)`.
#[inline]
pub fn canonical_key_is_within(cand_canon: &str, anc_canon: &str) -> bool {
    if cand_canon == anc_canon {
        return true;
    }
    if !cand_canon.starts_with(anc_canon) {
        return false;
    }
    if anc_canon.ends_with('\\') || anc_canon.ends_with('/') {
        return true;
    }
    matches!(
        cand_canon.as_bytes().get(anc_canon.len()),
        Some(b'\\') | Some(b'/')
    )
}

/// Returns true if `candidate_folder_key` is equal to `ancestor_folder_key` or is a
/// descendant subfolder inside it, strictly following filesystem path component boundaries.
pub fn folder_key_is_within(candidate_folder_key: &str, ancestor_folder_key: &str) -> bool {
    let cand = ParsedPath::parse(candidate_folder_key);
    let anc = ParsedPath::parse(ancestor_folder_key);
    if cand.match_token(&cand.root) != anc.match_token(&anc.root) {
        return false;
    }
    if cand.components.len() < anc.components.len() {
        return false;
    }
    for (c, a) in cand.components.iter().zip(anc.components.iter()) {
        if cand.match_token(c) != anc.match_token(a) {
            return false;
        }
    }
    true
}

/// Internal trie node used to build the shared-ancestor folder hierarchy in Tree View.
struct PathTrieNode {
    /// Original-cased display path for this node (e.g. `D:\Pictures` or `D:\Pictures\1973xx Scanned`).
    display_path: String,
    /// Single segment display label (e.g. `Pictures` or `D:\`).
    segment_name: String,
    direct_photo_count: usize,
    watch_mode: Option<WatchMode>,
    /// Children keyed by normalized comparison token (case-insensitive on Windows).
    children: BTreeMap<String, PathTrieNode>,
}

impl PathTrieNode {
    fn new(display_path: String, segment_name: String) -> Self {
        Self {
            display_path,
            segment_name,
            direct_photo_count: 0,
            watch_mode: None,
            children: BTreeMap::new(),
        }
    }

    fn insert_path(
        roots: &mut BTreeMap<String, PathTrieNode>,
        parsed: &ParsedPath,
        watch_mode: Option<WatchMode>,
        add_direct_photos: usize,
    ) {
        let root_display = parsed.path_at_depth(0);
        let root_token = parsed.match_token(&parsed.root);
        let root_node = roots
            .entry(root_token)
            .or_insert_with(|| PathTrieNode::new(root_display.clone(), root_display));

        let mut cur = root_node;
        for seg in &parsed.components {
            let seg_token = parsed.match_token(seg);
            let node_path = if cur.display_path.is_empty() {
                seg.clone()
            } else if cur.display_path.ends_with(parsed.sep) {
                format!("{}{}", cur.display_path, seg)
            } else {
                format!("{}{}{}", cur.display_path, parsed.sep, seg)
            };
            cur = cur
                .children
                .entry(seg_token)
                .or_insert_with(|| PathTrieNode::new(node_path, seg.clone()));
        }

        if let Some(mode) = watch_mode {
            cur.watch_mode = Some(mode);
        }
        cur.direct_photo_count += add_direct_photos;
    }

    /// Converts a top-level drive/root trie node into a `FolderNode`, collapsing any leading
    /// chain of single-child, non-watched, photo-less ancestor directories so the tree starts
    /// at the deepest shared ancestor (e.g. `D:\Pictures` instead of `D:\ -> Pictures`).
    fn into_compacted_root(mut self) -> FolderNode {
        while self.watch_mode.is_none()
            && self.direct_photo_count == 0
            && self.children.len() == 1
        {
            let (_, child) = self.children.into_iter().next().unwrap();
            self = child;
        }
        let root_label = self.display_path.clone();
        let mut node = self.into_folder_node(Some(root_label));
        recompute_totals(&mut node);
        node
    }

    fn into_folder_node(self, override_name: Option<String>) -> FolderNode {
        let mut children: Vec<FolderNode> = self
            .children
            .into_values()
            .map(|c| c.into_folder_node(None))
            .collect();
        children.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.name.cmp(&b.name))
        });

        FolderNode {
            key: self.display_path.clone(),
            name: override_name.unwrap_or(self.segment_name),
            full_path_display: self.display_path,
            direct_photo_count: self.direct_photo_count,
            total_photo_count: self.direct_photo_count,
            watch_mode: self.watch_mode,
            children,
        }
    }
}

/// Builds a hierarchical folder tree from watched roots and discovered photos.
///
/// - In **Tree View** (`simplified == false`), builds a normalized path trie across all watched
///   folders and discovered photo folders so sibling and nested watched folders are grouped under
///   their shared filesystem ancestors without duplicating parents or falsely marking shared
///   ancestors as watched.
/// - In **Simplified Tree View** (`simplified == true`), intentionally displays each explicitly
///   watched folder directly as a top-level root (using its folder name) without synthesizing
///   unwatched shared parent directories.
#[allow(dead_code)]
pub fn build_folder_tree(
    watched: &[WatchedFolder],
    photos: &[PhotoItem],
    simplified: bool,
) -> Vec<FolderNode> {
    build_folder_tree_with_extra_folders(watched, photos, &[], simplified)
}

/// Same as `build_folder_tree`, plus explicitly preserves `extra_folders` (such as newly created
/// empty folders or subfolders inside a watched tree) so they appear immediately with a 0-photo count.
pub fn build_folder_tree_with_extra_folders(
    watched: &[WatchedFolder],
    photos: &[PhotoItem],
    extra_folders: &[PathBuf],
    simplified: bool,
) -> Vec<FolderNode> {
    // Aggregate direct photo counts using canonical keys while retaining a representative path.
    let mut disk_counts: BTreeMap<String, (String, usize)> = BTreeMap::new();

    for p in photos {
        let norm = normalize_folder_key_str(&p.folder_key);
        let canon = canonical_folder_key(&norm);
        let entry = disk_counts.entry(canon).or_insert_with(|| (norm, 0));
        entry.1 += 1;
    }

    for extra in extra_folders {
        let norm = normalize_folder_key(extra);
        if norm.is_empty() {
            continue;
        }
        let canon = canonical_folder_key(&norm);
        disk_counts.entry(canon).or_insert_with(|| (norm, 0));
    }

    tree_from_counts(watched, disk_counts, simplified)
}

/// The flat sidebar already stores direct counts. A watcher change only needs
/// to propagate those counts through folder ancestors, without reparsing every photo.
pub fn tree_from_flat(watched: &[WatchedFolder], flat: &[FlatFolderEntry], simplified: bool) -> Vec<FolderNode> {
    let counts = flat.iter().map(|f| (canonical_folder_key(&f.key), (f.key.clone(), f.photo_count))).collect();
    tree_from_counts(watched, counts, simplified)
}

fn tree_from_counts(watched: &[WatchedFolder], disk_counts: BTreeMap<String, (String, usize)>, simplified: bool) -> Vec<FolderNode> {
    let mut roots: Vec<FolderNode> = Vec::new();

    if !simplified {
        // Full Tree View: build a single normalized filesystem trie from all watched folders
        // and all discovered disk photo folders.
        let mut trie_roots: BTreeMap<String, PathTrieNode> = BTreeMap::new();

        for wf in watched {
            let parsed = ParsedPath::parse(&wf.path.to_string_lossy());
            PathTrieNode::insert_path(&mut trie_roots, &parsed, Some(wf.mode), 0);
        }

        for (display_path, count) in disk_counts.values() {
            let parsed = ParsedPath::parse(display_path);
            PathTrieNode::insert_path(&mut trie_roots, &parsed, None, *count);
        }

        // The bare POSIX filesystem root "/" is never a useful sidebar entry: when watched
        // folders live under different top-level directories (for example /Users/me and
        // /Volumes/Photos), list each as its own root instead of nesting them all under "/".
        let mut disk_roots: Vec<FolderNode> = Vec::new();
        for root in trie_roots.into_values() {
            if root.watch_mode.is_none()
                && root.direct_photo_count == 0
                && root.display_path == "/"
            {
                disk_roots.extend(root.children.into_values().map(|c| c.into_compacted_root()));
            } else {
                disk_roots.push(root.into_compacted_root());
            }
        }
        disk_roots.sort_by(|a, b| a.key.to_lowercase().cmp(&b.key.to_lowercase()));
        roots.extend(disk_roots);
    } else {
        // Simplified Tree View: intentionally list each watched root directly (deduplicated
        // by canonical path) without synthesizing unwatched shared ancestors.
        let mut dedup_watched: Vec<(String, ParsedPath, WatchMode)> = Vec::new();
        for wf in watched {
            let parsed = ParsedPath::parse(&wf.path.to_string_lossy());
            let canon = parsed.canonical_key();
            if let Some(existing) = dedup_watched.iter_mut().find(|(c, _, _)| c == &canon) {
                existing.2 = wf.mode;
            } else {
                dedup_watched.push((canon, parsed, wf.mode));
            }
        }

        for (root_canon, root_parsed, mode) in dedup_watched {
            let root_key = root_parsed.full_display_path();
            let root_name = root_parsed
                .components
                .last()
                .cloned()
                .unwrap_or_else(|| root_key.clone());
            let direct = disk_counts.get(&root_canon).map(|(_, c)| *c).unwrap_or(0);

            let mut root_node = FolderNode {
                key: root_key.clone(),
                name: root_name,
                full_path_display: root_key.clone(),
                direct_photo_count: direct,
                total_photo_count: 0,
                watch_mode: Some(mode),
                children: Vec::new(),
            };

            // Comparing the ready-made keys matters: with 100 watched folders and 7,000 folders of
            // photos, reading every path again for each pair took over a second after each delete.
            let mut child_folders: Vec<(&String, usize)> = disk_counts
                .iter()
                .filter(|(canon, _)| {
                    **canon != root_canon && canonical_key_is_within(canon, &root_canon)
                })
                .map(|(_, (disp, count))| (disp, *count))
                .collect();
            child_folders.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));

            let mut listed = HashSet::new();
            for (folder_disp, count) in child_folders {
                let child_parsed = ParsedPath::parse(folder_disp);
                let rel_parts = &child_parsed.components[root_parsed.components.len()..];
                insert_path_parts(&mut root_node, &root_parsed, rel_parts, count, &mut listed);
            }

            recompute_totals(&mut root_node);
            roots.push(root_node);
        }
    }

    roots
}

fn insert_path_parts(
    parent: &mut FolderNode,
    root_parsed: &ParsedPath,
    parts: &[String],
    count: usize,
    // Canonical keys of the folders already in the tree, so that a new one needs no search.
    listed: &mut HashSet<String>,
) {
    if parts.is_empty() {
        return;
    }
    let sep = root_parsed.sep;
    let next_key = if parent.key.ends_with(sep) {
        format!("{}{}", parent.key, parts[0])
    } else {
        format!("{}{}{}", parent.key, sep, parts[0])
    };
    // Folders arrive in order, so the one wanted is nearly always the last.
    let pos = if listed.insert(canonical_folder_key(&next_key)) {
        None
    } else {
        parent.children.iter().rposition(|c| folder_keys_equal(&c.key, &next_key))
    };

    let idx = if let Some(i) = pos {
        i
    } else {
        parent.children.push(FolderNode {
            key: next_key.clone(),
            name: parts[0].clone(),
            full_path_display: next_key.clone(),
            direct_photo_count: 0,
            total_photo_count: 0,
            watch_mode: None,
            children: Vec::new(),
        });
        parent.children.len() - 1
    };

    if parts.len() == 1 {
        parent.children[idx].direct_photo_count += count;
    } else {
        insert_path_parts(&mut parent.children[idx], root_parsed, &parts[1..], count, listed);
    }
}

fn recompute_totals(node: &mut FolderNode) -> usize {
    let mut total = node.direct_photo_count;
    for child in &mut node.children {
        total += recompute_totals(child);
    }
    node.total_photo_count = total;
    total
}

/// Builds the flat folder list (all folders that directly contain at least 1 photo,
/// plus any watched roots even if currently empty).
#[allow(dead_code)]
pub fn build_flat_folders(
    watched: &[WatchedFolder],
    photos: &[PhotoItem],
) -> Vec<FlatFolderEntry> {
    build_flat_folders_with_extra(watched, photos, &[])
}

/// Same as `build_flat_folders`, plus includes `extra_folders` (such as newly created empty folders).
pub fn build_flat_folders_with_extra(
    watched: &[WatchedFolder],
    photos: &[PhotoItem],
    extra_folders: &[PathBuf],
) -> Vec<FlatFolderEntry> {
    let mut map: BTreeMap<String, FlatFolderEntry> = BTreeMap::new();

    for wf in watched {
        let key = normalize_folder_key(&wf.path);
        let canon = canonical_folder_key(&key);
        let parsed = ParsedPath::parse(&key);
        let name = parsed
            .components
            .last()
            .cloned()
            .unwrap_or_else(|| key.clone());
        map.insert(
            canon,
            FlatFolderEntry {
                key: key.clone(),
                name,
                full_path_display: key,
                photo_count: 0,
                watch_mode: Some(wf.mode),
            },
        );
    }

    for extra in extra_folders {
        let key = normalize_folder_key(extra);
        if key.is_empty() {
            continue;
        }
        let canon = canonical_folder_key(&key);
        let parsed = ParsedPath::parse(&key);
        let name = parsed
            .components
            .last()
            .cloned()
            .unwrap_or_else(|| key.clone());
        map.entry(canon).or_insert_with(|| FlatFolderEntry {
            key: key.clone(),
            name,
            full_path_display: key,
            photo_count: 0,
            watch_mode: None,
        });
    }

    for p in photos {
        let norm_key = normalize_folder_key_str(&p.folder_key);
        let canon = canonical_folder_key(&norm_key);
        let entry = map.entry(canon).or_insert_with(|| {
            FlatFolderEntry {
                key: norm_key.clone(),
                name: p.folder_name.clone(),
                full_path_display: norm_key.clone(),
                photo_count: 0,
                watch_mode: None,
            }
        });
        entry.photo_count += 1;
    }

    let mut list: Vec<FlatFolderEntry> = map.into_values().collect();
    list.sort_by_key(|entry| entry.name.to_lowercase());
    list
}

/// Adds or updates multiple watched folders in one batch, deduplicating case-insensitively
/// on Windows (and across slash/trailing-separator variants). Returns normalized keys for
/// all processed folders in insertion order. Folders already on the list take the new `mode`
/// and `hidden` setting, so adding a folder again (for example to show it) updates it.
pub fn merge_watched_folders(
    watched: &mut Vec<WatchedFolder>,
    paths: Vec<PathBuf>,
    mode: WatchMode,
    hidden: bool,
) -> Vec<String> {
    let mut processed = Vec::new();
    let mut seen_batch = std::collections::HashSet::new();

    for path in paths {
        let norm = normalize_folder_key(&path);
        if norm.is_empty() {
            continue;
        }
        let canon = canonical_folder_key(&norm);
        if !seen_batch.insert(canon) {
            continue;
        }
        if let Some(existing) = watched
            .iter_mut()
            .find(|wf| folder_keys_equal(&normalize_folder_key(&wf.path), &norm))
        {
            existing.mode = mode;
            existing.hidden = hidden;
            processed.push(normalize_folder_key(&existing.path));
        } else {
            watched.push(WatchedFolder { path, mode, excluded: Vec::new(), hidden });
            processed.push(norm);
        }
    }

    processed
}

/// A folder that was already in the Watch List when it was added again, with the settings
/// it had before, so the status bar can say what changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaddedFolder {
    pub name: String,
    pub mode: WatchMode,
    pub hidden: bool,
}

/// Finds which of `paths` are already watched, before `merge_watched_folders` changes them.
pub fn find_readded_folders(watched: &[WatchedFolder], paths: &[PathBuf]) -> Vec<ReaddedFolder> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for path in paths {
        let norm = normalize_folder_key(path);
        if norm.is_empty() || !seen.insert(canonical_folder_key(&norm)) {
            continue;
        }
        if let Some(existing) = watched
            .iter()
            .find(|wf| folder_keys_equal(&normalize_folder_key(&wf.path), &norm))
        {
            let name = existing
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| existing.path.display().to_string());
            out.push(ReaddedFolder { name, mode: existing.mode, hidden: existing.hidden });
        }
    }
    out
}

/// Status-bar text after adding folders to the Watch List with `mode` and `hidden`.
/// `new_count` folders were new and `readded` were already listed. Returns `None` when every
/// folder was new and visible, because selecting the new folder already shows what happened.
pub fn watch_list_add_message(
    new_count: usize,
    readded: &[ReaddedFolder],
    mode: WatchMode,
    hidden: bool,
) -> Option<String> {
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    if readded.is_empty() {
        return hidden.then(|| {
            format!(
                "Added {} hidden folder{}. Thumbnails will be prepared in the background.",
                new_count,
                plural(new_count)
            )
        });
    }

    let shown = readded.iter().filter(|r| r.hidden && !hidden).count();
    let now_hidden = readded.iter().filter(|r| !r.hidden && hidden).count();
    let switched = readded.iter().filter(|r| r.mode != mode).count();

    if new_count == 0 && readded.len() == 1 {
        let r = &readded[0];
        let mut changes = Vec::new();
        if shown > 0 {
            changes.push("shown again".to_string());
        }
        if now_hidden > 0 {
            changes.push("now hidden (its thumbnails are still prepared)".to_string());
        }
        if switched > 0 {
            changes.push(format!("switched to {}", mode.label()));
        }
        return Some(if changes.is_empty() {
            format!("\"{}\" is already in the Watch List. Nothing changed.", r.name)
        } else {
            format!("\"{}\" was already in the Watch List: {}.", r.name, changes.join(" and "))
        });
    }

    let mut msg = String::new();
    if new_count > 0 {
        msg.push_str(&format!(
            "Added {} new{} folder{}. ",
            new_count,
            if hidden { " hidden" } else { "" },
            plural(new_count)
        ));
    }
    let n = readded.len();
    msg.push_str(&format!(
        "{} folder{} {} already in the Watch List",
        n,
        plural(n),
        if n == 1 { "was" } else { "were" }
    ));
    let mut changes = Vec::new();
    if shown > 0 {
        changes.push(format!("{} shown again", shown));
    }
    if now_hidden > 0 {
        changes.push(format!("{} now hidden", now_hidden));
    }
    if switched > 0 {
        changes.push(format!("{} switched to {}", switched, mode.label()));
    }
    if changes.is_empty() {
        msg.push_str(" (no changes).");
    } else {
        msg.push_str(&format!(" ({}).", changes.join(", ")));
    }
    Some(msg)
}

/// Returns the deepest common ancestor folder key shared by `keys` (or the sole key if
/// `keys.len() == 1`). Returns `None` if `keys` is empty or only shares a bare drive/root
/// or spans different drives.
pub fn common_ancestor_key(keys: &[String]) -> Option<String> {
    if keys.is_empty() {
        return None;
    }
    if keys.len() == 1 {
        return Some(normalize_folder_key_str(&keys[0]));
    }
    let parsed: Vec<ParsedPath> = keys.iter().map(|k| ParsedPath::parse(k)).collect();
    let first = &parsed[0];
    let root_tok = first.match_token(&first.root);
    if !parsed.iter().all(|p| p.match_token(&p.root) == root_tok) {
        return None;
    }

    let min_len = parsed.iter().map(|p| p.components.len()).min().unwrap_or(0);
    let mut common_depth = 0;
    for i in 0..min_len {
        let tok = first.match_token(&first.components[i]);
        if parsed.iter().all(|p| p.match_token(&p.components[i]) == tok) {
            common_depth = i + 1;
        } else {
            break;
        }
    }

    if common_depth == 0 {
        None
    } else {
        Some(first.path_at_depth(common_depth))
    }
}

/// Looks up a folder node's display key in `roots` matching `target_key` (normalized/case-insensitive).
pub fn find_matching_tree_key(roots: &[FolderNode], target_key: &str) -> Option<String> {
    for node in roots {
        if folder_keys_equal(&node.key, target_key) {
            return Some(node.key.clone());
        }
        if let Some(found) = find_matching_tree_key(&node.children, target_key) {
            return Some(found);
        }
    }
    None
}

/// Automatically expands every ancestor folder leading to `target_key` so a newly created
/// folder or subfolder is immediately visible in the folder tree.
/// Returns `true` if `target_key` was found in `roots`.
pub fn expand_ancestors_of_folder(
    roots: &[FolderNode],
    target_key: &str,
    expanded_keys: &mut std::collections::HashSet<String>,
) -> bool {
    let target_canon = canonical_folder_key(target_key);
    fn walk(
        node: &FolderNode,
        target_canon: &str,
        expanded_keys: &mut std::collections::HashSet<String>,
    ) -> bool {
        let node_canon = canonical_folder_key(&node.key);
        if node_canon == target_canon {
            return true;
        }
        for child in &node.children {
            if walk(child, target_canon, expanded_keys) {
                expanded_keys.insert(node_canon);
                return true;
            }
        }
        false
    }
    for root in roots {
        if walk(root, &target_canon, expanded_keys) {
            return true;
        }
    }
    false
}

/// Updates expand/collapse and selection state after rebuilding `tree_roots`:
/// - Existing nodes preserve the user's expand/collapse choice (`expanded_keys` stores canonical keys).
/// - Newly discovered top-level roots and synthesized unwatched parent folders auto-expand once
///   so watched children are immediately visible.
/// - `selected_folder_key` is preserved (and normalized to the matching node's key if present).
pub fn reconcile_tree_state(
    roots: &[FolderNode],
    expanded_keys: &mut std::collections::HashSet<String>,
    known_keys: &mut std::collections::HashSet<String>,
    selected_folder_key: &mut Option<String>,
) {
    fn visit(
        node: &FolderNode,
        depth: usize,
        expanded_keys: &mut std::collections::HashSet<String>,
        known_keys: &mut std::collections::HashSet<String>,
    ) {
        let canon = canonical_folder_key(&node.key);
        let is_new = known_keys.insert(canon.clone());
        // Auto-expand newly appearing roots or synthesized unwatched ancestors with children.
        if is_new && !node.children.is_empty() && (depth == 0 || node.watch_mode.is_none()) {
            expanded_keys.insert(canon);
        }
        for child in &node.children {
            visit(child, depth + 1, expanded_keys, known_keys);
        }
    }

    for root in roots {
        visit(root, 0, expanded_keys, known_keys);
    }

    if let Some(sel) = selected_folder_key.as_deref() {
        if let Some(matched) = find_matching_tree_key(roots, sel) {
            *selected_folder_key = Some(matched);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn folders_sort_by_name_size_count_and_last_edited_including_subfolders() {
        fn photo(folder: &str, name: &str, size: u64, mtime: i64) -> PhotoItem {
            PhotoItem {
                key: format!("{folder}/{name}"),
                source: PhotoSource::Disk(PathBuf::from(format!("{folder}/{name}"))),
                filename: name.to_string(),
                folder_key: folder.to_string(),
                folder_name: folder.rsplit('/').next().unwrap().to_string(),
                file_size: size,
                modified_secs: mtime,
                format_label: "JPG".into(),
                dimensions: None,
            }
        }
        let photos = vec![
            photo("/p/Alpha", "a1.jpg", 100, 50),
            photo("/p/Bravo", "b1.jpg", 900, 10),
            photo("/p/Charlie", "c1.jpg", 10, 99),
            photo("/p/Charlie", "c2.jpg", 10, 98),
            photo("/p/Charlie", "c3.jpg", 10, 97),
            photo("/p/Alpha/Sub", "s1.jpg", 5000, 200),
        ];
        let watched = vec![make_watched("/p", WatchMode::ScanAlways)];
        let names = |roots: &[FolderNode]| -> Vec<String> {
            roots[0].children.iter().map(|c| c.name.clone()).collect()
        };
        let build = |sort: FolderSort, rev: bool| {
            let mut roots = build_folder_tree_with_extra_folders(&watched, &photos, &[], false);
            let mut flat = build_flat_folders_with_extra(&watched, &photos, &[]);
            sort_folder_views(&mut roots, &mut flat, &photos, sort, rev);
            (roots, flat)
        };
        // Alpha includes its subfolder: 5100 bytes, 2 images, newest 200.
        assert_eq!(names(&build(FolderSort::Name, false).0), ["Alpha", "Bravo", "Charlie"]);
        assert_eq!(names(&build(FolderSort::Name, true).0), ["Charlie", "Bravo", "Alpha"]);
        assert_eq!(names(&build(FolderSort::Size, false).0), ["Alpha", "Bravo", "Charlie"]);
        assert_eq!(names(&build(FolderSort::ImageCount, false).0), ["Charlie", "Alpha", "Bravo"]);
        assert_eq!(names(&build(FolderSort::LastEdited, false).0), ["Alpha", "Charlie", "Bravo"]);
        assert_eq!(names(&build(FolderSort::LastEdited, true).0), ["Bravo", "Charlie", "Alpha"]);
        // Flat view counts only a folder's own photos: Bravo 900 bytes beats Alpha's 100.
        let flat_sizes: Vec<String> = build(FolderSort::Size, false)
            .1
            .into_iter()
            .map(|f| f.name)
            .collect();
        assert_eq!(flat_sizes[0], "Sub");
        assert_eq!(flat_sizes[1], "Bravo");
    }

    #[test]
    fn posix_watched_folders_under_different_top_level_dirs_are_separate_roots() {
        let watched = vec![
            make_watched("/Volumes/SSD-2TB", WatchMode::ScanAlways),
            make_watched("/Users/someone", WatchMode::ScanAlways),
        ];
        let tree = build_folder_tree_with_extra_folders(&watched, &[], &[], false);
        let keys: Vec<&str> = tree.iter().map(|n| n.key.as_str()).collect();
        assert_eq!(keys, vec!["/Users/someone", "/Volumes/SSD-2TB"], "no bare '/' root");
        assert!(tree.iter().all(|n| n.watch_mode.is_some()));
    }

    #[test]
    fn exclude_folder_targets_deepest_root_and_rejects_invalid_requests() {
        let mut watched = vec![make_watched("/pics", WatchMode::ScanAlways)];
        assert!(exclude_folder_from_watch_list(&mut watched, "/pics/bad").is_ok());
        assert!(watched[0].is_excluded(Path::new("/pics/bad")));
        assert!(watched[0].is_excluded(Path::new("/pics/bad/inner")));
        assert!(!watched[0].is_excluded(Path::new("/pics/badge")));
        assert!(!watched[0].is_excluded(Path::new("/pics/good")));
        // Already covered, the root itself, and outside folders are all rejected.
        assert!(exclude_folder_from_watch_list(&mut watched, "/pics/bad/inner").is_err());
        assert!(exclude_folder_from_watch_list(&mut watched, "/pics").is_err());
        assert!(exclude_folder_from_watch_list(&mut watched, "/other").is_err());
        // A parent exclusion absorbs narrower ones.
        exclude_folder_from_watch_list(&mut watched, "/pics/a/b").unwrap();
        exclude_folder_from_watch_list(&mut watched, "/pics/a").unwrap();
        assert_eq!(watched[0].excluded.len(), 2);
    }

    #[test]
    fn watched_folder_json_is_backward_compatible_with_exclusions() {
        let old: WatchedFolder = serde_json::from_str(r#"{"path":"/pics","mode":"ScanAlways"}"#).unwrap();
        assert!(old.excluded.is_empty());
        let json = serde_json::to_string(&old).unwrap();
        assert!(!json.contains("excluded"), "empty exclusions must not change the file format");
        let mut with = old.clone();
        with.excluded.push(PathBuf::from("/pics/bad"));
        let round: WatchedFolder = serde_json::from_str(&serde_json::to_string(&with).unwrap()).unwrap();
        assert_eq!(round.excluded, vec![PathBuf::from("/pics/bad")]);
    }

    #[test]
    fn hidden_flag_is_backward_compatible() {
        let old: WatchedFolder = serde_json::from_str(r#"{"path":"/pics","mode":"ScanOnce"}"#).unwrap();
        assert!(!old.hidden);
        let json = serde_json::to_string(&old).unwrap();
        assert!(!json.contains("hidden"), "visible folders must not change the file format");
        let mut h = old.clone();
        h.hidden = true;
        let round: WatchedFolder = serde_json::from_str(&serde_json::to_string(&h).unwrap()).unwrap();
        assert!(round.hidden);
    }

    #[test]
    fn hidden_roots_partition_photos_by_deepest_root() {
        let mut outer = make_watched(r"D:\Pictures", WatchMode::ScanAlways);
        outer.hidden = true;
        let inner = make_watched(r"D:\Pictures\Show", WatchMode::ScanAlways);
        let mut nested_hidden = make_watched(r"D:\Visible\Secret", WatchMode::ScanOnce);
        nested_hidden.hidden = true;
        let visible_root = make_watched(r"D:\Visible", WatchMode::ScanAlways);
        let watched = vec![outer, inner, visible_root, nested_hidden];

        let photos = vec![
            make_photo(r"D:\Pictures\2015", "a.jpg"),
            make_photo(r"D:\Pictures\Show\x", "b.jpg"),
            make_photo(r"D:\Visible", "c.jpg"),
            make_photo(r"D:\Visible\Secret\deep", "d.jpg"),
            make_photo(r"D:\PicturesOther", "e.jpg"),
        ];
        let (visible, hidden) = partition_hidden_photos(photos, &watched);
        let names = |v: &[PhotoItem]| v.iter().map(|p| p.filename.clone()).collect::<Vec<_>>();
        assert_eq!(names(&visible), vec!["b.jpg", "c.jpg", "e.jpg"]);
        assert_eq!(names(&hidden), vec!["a.jpg", "d.jpg"]);

        let shown = visible_watched_folders(&watched);
        assert_eq!(shown.len(), 2);
        assert!(shown.iter().all(|wf| !wf.hidden));
    }

    #[test]
    fn watch_list_filter_matches_all_words_case_insensitively() {
        let wf = make_watched(r"D:\Pictures\1975xx Scanned", WatchMode::ScanOnce);
        assert!(watched_folder_matches_filter(&wf, ""));
        assert!(watched_folder_matches_filter(&wf, "1975"));
        assert!(watched_folder_matches_filter(&wf, "  scanned 1975 "));
        assert!(watched_folder_matches_filter(&wf, "PICTURES"));
        assert!(!watched_folder_matches_filter(&wf, "1973"));
        assert!(!watched_folder_matches_filter(&wf, "1975 doug"));
    }

    #[test]
    fn no_hidden_roots_keeps_every_photo_visible() {
        let watched = vec![make_watched(r"D:\Pictures", WatchMode::ScanAlways)];
        let photos = vec![make_photo(r"D:\Pictures", "a.jpg")];
        let (visible, hidden) = partition_hidden_photos(photos, &watched);
        assert_eq!(visible.len(), 1);
        assert!(hidden.is_empty());
        assert!(HiddenRootFilter::new(&watched).is_empty());
    }

    #[test]
    fn readding_a_watched_folder_says_what_changed() {
        let mut hidden_one = make_watched("D:/Pictures/1975", WatchMode::ScanAlways);
        hidden_one.hidden = true;
        let watched = vec![hidden_one, make_watched("D:/Pictures/2017", WatchMode::ScanAlways)];

        let readded = find_readded_folders(
            &watched,
            &[PathBuf::from("D:/Pictures/1975"), PathBuf::from("D:/Pictures/New")],
        );
        assert_eq!(
            readded,
            vec![ReaddedFolder { name: "1975".into(), mode: WatchMode::ScanAlways, hidden: true }]
        );

        // One hidden folder added again, visible: it is shown again.
        assert_eq!(
            watch_list_add_message(0, &readded, WatchMode::ScanAlways, false).as_deref(),
            Some("\"1975\" was already in the Watch List: shown again.")
        );
        // Same folder, also switching mode.
        assert_eq!(
            watch_list_add_message(0, &readded, WatchMode::ScanOnce, false).as_deref(),
            Some("\"1975\" was already in the Watch List: shown again and switched to Scan Once.")
        );
        // Same settings as before: nothing changed.
        assert_eq!(
            watch_list_add_message(0, &readded, WatchMode::ScanAlways, true).as_deref(),
            Some("\"1975\" is already in the Watch List. Nothing changed.")
        );
        // A mix of new and existing folders.
        assert_eq!(
            watch_list_add_message(1, &readded, WatchMode::ScanAlways, false).as_deref(),
            Some("Added 1 new folder. 1 folder was already in the Watch List (1 shown again).")
        );
        // Only new, visible folders: no message, as before.
        assert_eq!(watch_list_add_message(2, &[], WatchMode::ScanAlways, false), None);
        assert_eq!(
            watch_list_add_message(2, &[], WatchMode::ScanAlways, true).as_deref(),
            Some("Added 2 hidden folders. Thumbnails will be prepared in the background.")
        );
    }

    fn make_watched(path: &str, mode: WatchMode) -> WatchedFolder {
        WatchedFolder {
            path: PathBuf::from(path),
            mode,
            excluded: Vec::new(),
            hidden: false,
        }
    }

    fn make_photo(folder: &str, filename: &str) -> PhotoItem {
        let norm = normalize_folder_key_str(folder);
        let folder_name = ParsedPath::parse(&norm)
            .components
            .last()
            .cloned()
            .unwrap_or_else(|| norm.clone());
        let key = format!("{}\\{}", norm, filename);
        PhotoItem {
            key: key.clone(),
            source: PhotoSource::Disk(PathBuf::from(key)),
            filename: filename.to_string(),
            folder_key: folder.to_string(),
            folder_name,
            file_size: 1024,
            modified_secs: 1_700_000_000,
            format_label: "JPG".to_string(),
            dimensions: Some((800, 600)),
        }
    }

    #[test]
    fn groups_two_watched_sibling_folders_under_shared_parent() {
        let watched = vec![
            make_watched(r"D:\Pictures\1973xx Scanned", WatchMode::ScanAlways),
            make_watched(r"D:\Pictures\1975xx Scanned", WatchMode::ScanOnce),
        ];
        let photos = vec![
            make_photo(r"D:\Pictures\1973xx Scanned", "a.jpg"),
            make_photo(r"D:\Pictures\1973xx Scanned\Roll1", "b.jpg"),
            make_photo(r"D:\Pictures\1975xx Scanned", "c.jpg"),
            make_photo(r"D:\Pictures\1975xx Scanned", "d.jpg"),
        ];

        let roots = build_folder_tree(&watched, &photos, false);
        assert_eq!(roots.len(), 1);

        let parent = &roots[0];
        assert_eq!(parent.name, r"D:\Pictures");
        assert_eq!(parent.key, r"D:\Pictures");
        assert_eq!(parent.watch_mode, None, "shared parent must not appear watched");
        assert_eq!(parent.direct_photo_count, 0);
        assert_eq!(parent.total_photo_count, 4);
        assert_eq!(parent.children.len(), 2);

        let c1 = &parent.children[0];
        assert_eq!(c1.name, "1973xx Scanned");
        assert_eq!(c1.key, r"D:\Pictures\1973xx Scanned");
        assert_eq!(c1.watch_mode, Some(WatchMode::ScanAlways));
        assert_eq!(c1.direct_photo_count, 1);
        assert_eq!(c1.total_photo_count, 2);
        assert_eq!(c1.children.len(), 1);
        assert_eq!(c1.children[0].name, "Roll1");
        assert_eq!(c1.children[0].watch_mode, None);
        assert_eq!(c1.children[0].direct_photo_count, 1);
        assert_eq!(c1.children[0].total_photo_count, 1);

        let c2 = &parent.children[1];
        assert_eq!(c2.name, "1975xx Scanned");
        assert_eq!(c2.key, r"D:\Pictures\1975xx Scanned");
        assert_eq!(c2.watch_mode, Some(WatchMode::ScanOnce));
        assert_eq!(c2.direct_photo_count, 2);
        assert_eq!(c2.total_photo_count, 2);

        // Selecting shared parent includes all descendant photos; selecting child filters only that subtree.
        let parent_matches: Vec<_> = photos
            .iter()
            .filter(|p| folder_key_is_within(&p.folder_key, &parent.key))
            .collect();
        assert_eq!(parent_matches.len(), 4);

        let child_matches: Vec<_> = photos
            .iter()
            .filter(|p| folder_key_is_within(&p.folder_key, &c1.key))
            .collect();
        assert_eq!(child_matches.len(), 2);
    }

    #[test]
    fn handles_nested_watched_folders_with_unwatched_intermediate() {
        let watched = vec![
            make_watched(r"D:\Pictures", WatchMode::ScanAlways),
            make_watched(r"D:\Pictures\Scanned\1973", WatchMode::ScanOnce),
        ];
        let photos = vec![
            make_photo(r"D:\Pictures", "root.jpg"),
            make_photo(r"D:\Pictures\Scanned\1973", "old.jpg"),
        ];

        let roots = build_folder_tree(&watched, &photos, false);
        assert_eq!(roots.len(), 1);
        let root = &roots[0];
        assert_eq!(root.key, r"D:\Pictures");
        assert_eq!(root.watch_mode, Some(WatchMode::ScanAlways));
        assert_eq!(root.direct_photo_count, 1);
        assert_eq!(root.total_photo_count, 2);
        assert_eq!(root.children.len(), 1);

        let mid = &root.children[0];
        assert_eq!(mid.name, "Scanned");
        assert_eq!(mid.watch_mode, None);
        assert_eq!(mid.direct_photo_count, 0);
        assert_eq!(mid.total_photo_count, 1);
        assert_eq!(mid.children.len(), 1);

        let leaf = &mid.children[0];
        assert_eq!(leaf.name, "1973");
        assert_eq!(leaf.watch_mode, Some(WatchMode::ScanOnce));
        assert_eq!(leaf.direct_photo_count, 1);
        assert_eq!(leaf.total_photo_count, 1);
    }

    #[test]
    fn groups_paths_differing_only_by_case() {
        let watched = vec![
            make_watched(r"D:\Pictures\1973xx Scanned", WatchMode::ScanAlways),
            make_watched(r"d:\pictures\1975xx scanned", WatchMode::ScanAlways),
            make_watched(r"d:\PICTURES\1973xx scanned", WatchMode::ScanOnce),
        ];
        let photos = vec![
            make_photo(r"d:\PICTURES\1973xx SCANNED", "one.jpg"),
            make_photo(r"D:\pictures\1975xx Scanned", "two.jpg"),
        ];

        let roots = build_folder_tree(&watched, &photos, false);
        assert_eq!(roots.len(), 1);
        let parent = &roots[0];
        assert_eq!(parent.key, r"D:\Pictures");
        assert_eq!(parent.children.len(), 2);
        assert_eq!(parent.total_photo_count, 2);
        assert_eq!(parent.children[0].direct_photo_count, 1);
        assert_eq!(parent.children[1].direct_photo_count, 1);
        assert!(folder_key_is_within(
            r"d:\PICTURES\1973xx SCANNED",
            &parent.key
        ));
    }

    #[test]
    fn normalizes_trailing_separators_and_mixed_slashes() {
        let watched = vec![
            make_watched(r"D:\Pictures\1973xx Scanned\", WatchMode::ScanAlways),
            make_watched("D:/Pictures/1975xx Scanned///", WatchMode::ScanAlways),
        ];
        let photos = vec![
            make_photo("d:/pictures/1973xx scanned/", "p1.jpg"),
            make_photo(r"D:\Pictures\1975xx Scanned\", "p2.jpg"),
        ];

        let roots = build_folder_tree(&watched, &photos, false);
        assert_eq!(roots.len(), 1);
        assert_eq!(roots[0].key, r"D:\Pictures");
        assert_eq!(roots[0].total_photo_count, 2);
        assert_eq!(roots[0].children.len(), 2);
        assert_eq!(roots[0].children[0].key, r"D:\Pictures\1973xx Scanned");
        assert_eq!(roots[0].children[1].key, r"D:\Pictures\1975xx Scanned");
        assert_eq!(normalize_folder_key(Path::new(r"D:\")), r"D:\");
        assert_eq!(normalize_folder_key(Path::new("D:/")), r"D:\");
    }

    #[test]
    fn watched_parent_plus_watched_child_keeps_both_modes_without_duplication() {
        let watched = vec![
            make_watched(r"D:\Pictures", WatchMode::ScanAlways),
            make_watched(r"D:\Pictures\1973xx Scanned", WatchMode::ScanOnce),
        ];
        let photos = vec![
            make_photo(r"D:\Pictures", "cover.jpg"),
            make_photo(r"D:\Pictures\1973xx Scanned", "scan1.jpg"),
            make_photo(r"D:\Pictures\1973xx Scanned", "scan2.jpg"),
        ];

        let roots = build_folder_tree(&watched, &photos, false);
        assert_eq!(roots.len(), 1);
        let parent = &roots[0];
        assert_eq!(parent.key, r"D:\Pictures");
        assert_eq!(parent.watch_mode, Some(WatchMode::ScanAlways));
        assert_eq!(parent.direct_photo_count, 1);
        assert_eq!(parent.total_photo_count, 3);
        assert_eq!(parent.children.len(), 1);

        let child = &parent.children[0];
        assert_eq!(child.name, "1973xx Scanned");
        assert_eq!(child.watch_mode, Some(WatchMode::ScanOnce));
        assert_eq!(child.direct_photo_count, 2);
        assert_eq!(child.total_photo_count, 2);
    }

    #[test]
    fn does_not_merge_unrelated_folders_with_similar_names() {
        let watched = vec![
            make_watched(r"D:\Pictures\1973", WatchMode::ScanAlways),
            make_watched(r"D:\Pictures_Backup\1973", WatchMode::ScanAlways),
            make_watched(r"C:\Pictures\1973", WatchMode::ScanAlways),
        ];
        let photos = vec![
            make_photo(r"D:\Pictures\1973", "a.jpg"),
            make_photo(r"D:\Pictures_Backup\1973", "b.jpg"),
            make_photo(r"C:\Pictures\1973", "c.jpg"),
        ];

        let roots = build_folder_tree(&watched, &photos, false);
        assert_eq!(roots.len(), 2, "C: and D: must stay distinct roots");
        assert_eq!(roots[0].key, r"C:\Pictures\1973");
        assert_eq!(roots[1].key, r"D:\");
        assert_eq!(roots[1].watch_mode, None);
        assert_eq!(roots[1].children.len(), 2);
        assert_eq!(roots[1].children[0].name, "Pictures");
        assert_eq!(roots[1].children[1].name, "Pictures_Backup");

        assert!(!folder_key_is_within(
            r"D:\Pictures_Backup\1973",
            r"D:\Pictures"
        ));
    }

    #[test]
    fn flat_and_simplified_modes_keep_expected_behavior() {
        let watched = vec![
            make_watched(r"D:\Pictures\1973xx Scanned", WatchMode::ScanAlways),
            make_watched(r"D:\Pictures\1975xx Scanned", WatchMode::ScanAlways),
        ];
        let photos = vec![
            make_photo(r"D:\Pictures\1973xx Scanned", "a.jpg"),
            make_photo(r"D:\Pictures\1975xx Scanned", "b.jpg"),
        ];

        // Flat View lists individual folders without synthesizing D:\Pictures.
        let flat = build_flat_folders(&watched, &photos);
        assert_eq!(flat.len(), 2);
        assert!(flat.iter().all(|f| f.key != r"D:\Pictures"));

        // Simplified Tree View keeps watched roots directly without synthesizing D:\Pictures.
        let simplified = build_folder_tree(&watched, &photos, true);
        assert_eq!(simplified.len(), 2);
        assert_eq!(simplified[0].name, "1973xx Scanned");
        assert_eq!(simplified[1].name, "1975xx Scanned");
    }

    #[test]
    fn preserves_expand_collapse_and_selection_across_tree_rebuilds() {
        let watched = vec![
            make_watched(r"D:\Pictures\1973xx Scanned", WatchMode::ScanAlways),
            make_watched(r"D:\Pictures\1975xx Scanned", WatchMode::ScanAlways),
        ];
        let photos = vec![
            make_photo(r"D:\Pictures\1973xx Scanned", "a.jpg"),
            make_photo(r"D:\Pictures\1975xx Scanned", "b.jpg"),
        ];

        let mut expanded = HashSet::new();
        let mut known = HashSet::new();
        let mut selected = Some(r"d:/pictures/1973xx scanned/".to_string());

        let roots1 = build_folder_tree(&watched, &photos, false);
        reconcile_tree_state(&roots1, &mut expanded, &mut known, &mut selected);

        let parent_canon = canonical_folder_key(r"D:\Pictures");
        assert!(expanded.contains(&parent_canon), "new shared parent should auto-expand");
        assert_eq!(selected.as_deref(), Some(r"D:\Pictures\1973xx Scanned"));

        // User collapses the shared parent; subsequent rebuild must preserve that collapse.
        expanded.remove(&parent_canon);
        let roots2 = build_folder_tree(&watched, &photos, false);
        reconcile_tree_state(&roots2, &mut expanded, &mut known, &mut selected);

        assert!(!expanded.contains(&parent_canon), "user collapse must be preserved");
        assert_eq!(selected.as_deref(), Some(r"D:\Pictures\1973xx Scanned"));
    }

    #[test]
    fn merges_multiple_selected_watched_folders_and_finds_common_ancestor() {
        let mut watched = vec![make_watched(
            r"D:\Pictures\1973xx Scanned",
            WatchMode::ScanOnce,
        )];

        let added = merge_watched_folders(
            &mut watched,
            vec![
                PathBuf::from(r"d:/pictures/1973xx scanned/"),
                PathBuf::from(r"D:\Pictures\1975xx Scanned"),
                PathBuf::from(r"D:\Pictures\1975xx Scanned\"),
                PathBuf::from(r"D:\Pictures\1978xx Scanned"),
            ],
            WatchMode::ScanAlways,
            false,
        );

        assert_eq!(added.len(), 3);
        assert_eq!(watched.len(), 3, "duplicates differing by case/slash must merge");
        assert_eq!(
            watched[0].mode,
            WatchMode::ScanAlways,
            "existing watched folder should update to new mode"
        );
        assert_eq!(
            common_ancestor_key(&added).as_deref(),
            Some(r"D:\Pictures")
        );

        let cross_drive = vec![
            r"C:\Photos\Trip".to_string(),
            r"D:\Photos\Trip".to_string(),
        ];
        assert_eq!(common_ancestor_key(&cross_drive), None);
    }

    #[test]
    fn window_geometry_sanitizes_minimized_sentinels_and_preserves_valid_position() {
        let mut cfg = AppConfig::default();
        cfg.window_x = Some(180.0);
        cfg.window_y = Some(95.0);
        cfg.window_width = Some(1440.0);
        cfg.window_height = Some(900.0);
        cfg.window_maximized = false;
        assert_eq!(
            cfg.sanitized_window_geometry(),
            (Some([180.0, 95.0]), [1440.0, 900.0], false)
        );

        // Windows minimized sentinel coordinates (-32000, -32000) must be ignored safely.
        cfg.window_x = Some(-32000.0);
        cfg.window_y = Some(-32000.0);
        cfg.window_width = Some(100.0); // below minimum
        cfg.window_height = Some(f32::NAN);
        assert_eq!(
            cfg.sanitized_window_geometry(),
            (None, [1240.0, 800.0], false)
        );
    }

    #[test]
    fn canonical_key_is_within_enforces_exact_path_boundaries_zero_alloc() {
        let anc = canonical_folder_key(r"D:\Pictures\1973");
        assert!(canonical_key_is_within(
            &canonical_folder_key(r"d:/pictures/1973/"),
            &anc
        ));
        assert!(canonical_key_is_within(
            &canonical_folder_key(r"D:\Pictures\1973\Roll1"),
            &anc
        ));
        assert!(!canonical_key_is_within(
            &canonical_folder_key(r"D:\Pictures\19730"),
            &anc
        ));
        assert!(canonical_key_is_within(
            &canonical_folder_key(r"D:\Pictures\1973"),
            &canonical_folder_key(r"D:\")
        ));
    }

    #[test]
    fn grouping_by_folder_follows_the_sidebar_and_keeps_the_sort_order_inside_each_folder() {
        let photo = |folder: &str, file: &str| PhotoItem {
            key: format!("{folder}\\{file}"),
            source: PhotoSource::Disk(PathBuf::from(format!("{folder}/{file}"))),
            filename: file.to_string(),
            folder_key: folder.to_string(),
            folder_name: String::new(),
            file_size: 1,
            modified_secs: 1,
            format_label: "JPG".to_string(),
            dimensions: None,
        };
        let photos = vec![
            photo(r"D:\Pics\Trip\Day 2", "a.jpg"),
            photo(r"D:\Pics\Trip", "b.jpg"),
            photo(r"D:\Pics\Trip\Day 1\Beach", "c.jpg"),
            photo(r"D:\Pics\Trip\day 2", "d.jpg"),
            photo(r"D:\Pics\Trip\Day 1", "e.jpg"),
            photo(r"D:\Pics\Trip\New", "f.jpg"),
        ];
        let canons: Vec<String> =
            photos.iter().map(|p| canonical_folder_key(&p.folder_key)).collect();
        // The sidebar lists Day 2 above Day 1 (reversed) and does not know about New yet.
        let order: Vec<String> = [
            r"D:\Pics",
            r"D:\Pics\Trip",
            r"D:\Pics\Trip\Day 2",
            r"D:\Pics\Trip\Day 1",
            r"D:\Pics\Trip\Day 1\Beach",
        ]
        .iter()
        .map(|k| canonical_folder_key(k))
        .collect();

        // Sorted by name, reversed.
        let mut indices = vec![5, 4, 3, 2, 1, 0];
        let sections =
            group_indices_by_folder(&mut indices, &photos, &canons, r"D:\Pics\Trip", &order);
        assert_eq!(indices, vec![1, 3, 0, 4, 2, 5]);
        let found: Vec<(&str, usize)> =
            sections.iter().map(|s| (s.title.as_str(), s.count)).collect();
        assert_eq!(
            found,
            vec![
                ("Trip", 1),
                ("day 2", 2),
                ("Day 1", 1),
                ("Day 1 \u{203A} Beach", 1),
                ("New", 1),
            ]
        );

        // No headings when there is nothing to tell apart.
        let mut own = vec![1];
        assert!(group_indices_by_folder(&mut own, &photos, &canons, r"D:\Pics\Trip", &order)
            .is_empty());
        assert_eq!(own, vec![1]);
        // A single subfolder still gets one: its photos are not directly in the selected folder.
        let mut below = vec![4];
        assert_eq!(
            group_indices_by_folder(&mut below, &photos, &canons, r"D:\Pics\Trip", &order).len(),
            1
        );
    }

    #[test]
    fn right_panel_state_persists_and_defaults_cleanly_for_legacy_configs() {
        // Legacy watchedfolders.json without right_panel_* fields must deserialize with safe defaults.
        let legacy = r#"{"version": 1, "watched_folders": [], "show_sample_gallery": true}"#;
        let parsed: AppConfig = serde_json::from_str(legacy).unwrap();
        assert!(parsed.right_panel_open);
        assert!(parsed.right_info_expanded);
        assert!(parsed.right_tags_expanded);
        assert!(parsed.right_recs_expanded);
        assert!(parsed.export_folders.is_default());
        assert_eq!(parsed.export_folders.current(), "exports");
        assert!(!parsed.this_folder_only);
        assert!(!parsed.group_by_folder);
        assert!(!serde_json::to_string(&parsed).unwrap().contains("group_by_folder"));
        assert!(!serde_json::to_string(&parsed).unwrap().contains("this_folder_only"));
        assert!(!serde_json::to_string(&parsed).unwrap().contains("export_folders"));
        assert_eq!(parsed.right_panel_width, default_right_panel_width());

        // Round-trip persisted collapsed/minimized state preserves exact choices.
        let mut cfg = AppConfig::default();
        cfg.right_panel_open = false;
        cfg.right_panel_width = 330.0;
        cfg.right_info_expanded = false;
        cfg.right_tags_expanded = true;
        cfg.right_recs_expanded = false;
        cfg.right_info_height = 220.0;
        cfg.right_recs_height = 95.0;

        let json = serde_json::to_string(&cfg).unwrap();
        let reloaded: AppConfig = serde_json::from_str(&json).unwrap();
        assert!(!reloaded.right_panel_open);
        assert_eq!(reloaded.right_panel_width, 330.0);
        assert!(!reloaded.right_info_expanded);
        assert!(reloaded.right_tags_expanded);
        assert!(!reloaded.right_recs_expanded);
        assert_eq!(reloaded.right_info_height, 220.0);
        assert_eq!(reloaded.right_recs_height, 95.0);
    }
    #[test]
    fn confirm_before_delete_is_on_by_default_and_remembers_being_turned_off() {
        let cfg = AppConfig::default();
        assert!(cfg.confirm_delete);
        assert!(!serde_json::to_string(&cfg).unwrap().contains("confirm_delete"));
        let old: AppConfig = serde_json::from_str(r#"{"version": 1, "watched_folders": [], "show_sample_gallery": true}"#).unwrap();
        assert!(old.confirm_delete, "a config from an older version still asks first");
        let mut off = AppConfig::default();
        off.confirm_delete = false;
        let back: AppConfig = serde_json::from_str(&serde_json::to_string(&off).unwrap()).unwrap();
        assert!(!back.confirm_delete);
    }

    #[test]
    fn open_with_apps_round_trip_and_legacy_configs_default_to_empty() {
        let legacy: AppConfig =
            serde_json::from_str(r#"{"version": 1, "watched_folders": [], "show_sample_gallery": true}"#)
                .unwrap();
        assert!(legacy.open_with_apps.is_empty());

        let mut cfg = AppConfig::default();
        cfg.open_with_apps.push(OpenWithApp {
            name: "Fiji".to_string(),
            path: PathBuf::from(r"C:\Fiji\ImageJ-win64.exe"),
        });
        let reloaded: AppConfig = serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(reloaded.open_with_apps, cfg.open_with_apps);
    }

}
