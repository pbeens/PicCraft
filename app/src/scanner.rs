use crate::model::{folder_keys_equal, normalize_folder_key, PhotoItem, PhotoSource, WatchMode, WatchedFolder};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant, UNIX_EPOCH};
use walkdir::WalkDir;

/// A folder name PicCraft ignores unless the user turns that off.
pub struct BuiltInIgnored {
    pub name: &'static str,
    /// What such folders hold, for the Ignored Folders window.
    pub holds: &'static str,
}

/// Folder names ignored to begin with. They started as Picasa 3's list (`runtime/filters.txt`),
/// plus version-control and developer dependency folders, which hold thousands of tool images
/// that are never part of a photo library and make scans very slow.
pub const BUILT_IN_IGNORED: &[BuiltInIgnored] = &[
    BuiltInIgnored { name: ".picasaoriginals", holds: "Picasa's copies of photos before editing" },
    BuiltInIgnored { name: "originals", holds: "The same copies, from older versions of Picasa" },
    BuiltInIgnored { name: "windows", holds: "Windows system files" },
    BuiltInIgnored { name: "winnt", holds: "Windows system files (old versions)" },
    BuiltInIgnored { name: "program files", holds: "Installed programs" },
    BuiltInIgnored { name: ".tmp", holds: "Temporary files" },
    BuiltInIgnored { name: ".temp", holds: "Temporary files" },
    BuiltInIgnored { name: ".git", holds: "Software project history" },
    BuiltInIgnored { name: "node_modules", holds: "Software project parts (JavaScript)" },
    BuiltInIgnored { name: ".venv", holds: "Software project parts (Python)" },
    BuiltInIgnored { name: "venv", holds: "Software project parts (Python)" },
    BuiltInIgnored { name: "site-packages", holds: "Software project parts (Python)" },
];

/// Windows' own folders, which are always ignored.
const ALWAYS_IGNORED: &[&str] = &["$recycle.bin", "system volume information"];

/// The user's changes to the ignored folder names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IgnoreRules {
    /// Names the user added; `*` stands for any characters.
    pub added: Vec<String>,
    /// Built-in names the user wants scanned after all.
    pub allowed: Vec<String>,
}

impl IgnoreRules {
    const fn none() -> Self {
        Self { added: Vec::new(), allowed: Vec::new() }
    }

    /// Whether a folder called `name` is ignored. Upper and lower case are the same.
    pub fn ignores(&self, name: &str) -> bool {
        let lower = name.to_lowercase();
        if ALWAYS_IGNORED.contains(&lower.as_str()) {
            return true;
        }
        if BUILT_IN_IGNORED.iter().any(|b| b.name == lower)
            && !self.allowed.iter().any(|a| a.to_lowercase() == lower)
        {
            return true;
        }
        self.added.iter().any(|p| matches_pattern(&p.to_lowercase(), &lower))
    }
}

/// Whether the whole of `name` matches `pattern`, where `*` stands for any characters.
fn matches_pattern(pattern: &str, name: &str) -> bool {
    let Some((first, rest)) = pattern.split_once('*') else {
        return pattern == name;
    };
    let Some(mut left) = name.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<&str> = rest.split('*').collect();
    let last = parts.pop().unwrap_or_default();
    for part in parts {
        match left.find(part) {
            Some(at) => left = &left[at + part.len()..],
            None => return false,
        }
    }
    left.ends_with(last)
}

static IGNORE_RULES: RwLock<IgnoreRules> = RwLock::new(IgnoreRules::none());

/// Sets the ignored folder names that scans and the file watcher use from now on.
pub fn set_ignore_rules(rules: IgnoreRules) {
    *IGNORE_RULES.write().unwrap_or_else(|e| e.into_inner()) = rules;
}

/// Supported raster photo extensions matching Picasa 3's `options.fen` File Types tab, plus
/// HEIC photos (`heic.rs`) and Snagit captures (`snagit.rs`), which are only read.
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "bmp", "gif", "webp", "tif", "tiff", "tga",
    "heic", "heif", "snagx",
];

/// Whether PicCraft treats this file as a photo, going by its name. The `._` files that Macs leave
/// on other drives have a photo's name but hold only Finder details, so they are never photos.
pub fn is_supported_image(path: &Path) -> bool {
    if path.file_name().is_some_and(|name| name.as_encoded_bytes().starts_with(b"._")) {
        return false;
    }
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            let lower = ext.to_ascii_lowercase();
            SUPPORTED_EXTENSIONS.contains(&lower.as_str())
        })
        .unwrap_or(false)
}

pub const RAW_EXTENSIONS: &[&str] = &[
    "DNG", "NEF", "NRW", "CR2", "CR3", "CRW", "ARW", "RW2", "RAF", "ORF",
    "PEF", "SRW", "3FR", "FFF", "MRW", "ERF", "MEF", "KDC", "DCR",
];

pub fn raw_format(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?;
    RAW_EXTENSIONS.iter().copied().find(|fmt| fmt.eq_ignore_ascii_case(ext))
}

pub fn is_raw_extension(path: &Path) -> bool {
    raw_format(path).is_some()
}

/// Collects only RAW-extension paths in an enrolled folder for the combined scan's initial
/// candidate count. The returned list is reused for decoding, avoiding a second directory walk.
pub fn collect_raw_folder_paths(folder: &Path, cancel: &AtomicBool) -> Vec<PathBuf> {
    WalkDir::new(folder)
        .follow_links(false)
        .into_iter()
        // Before the filter, so that it also stops where there are no RAW files.
        .take_while(|_| !cancel.load(Ordering::Acquire))
        .flatten()
        .filter(|entry| entry.file_type().is_file() && is_raw_extension(entry.path()))
        .map(|entry| entry.into_path())
        .collect()
}

pub fn scan_raw_paths_with_progress(
    files: &[PathBuf],
    folder: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize, usize),
) -> Vec<PhotoItem> {
    let mut found = Vec::new();
    let total = files.len();
    progress(0, total);
    for (index, path) in files.iter().enumerate() {
        if cancel.load(Ordering::Acquire) { break; }
        if let Ok(bytes) = std::fs::read(path) {
            if let Some(format) = craft_raw::probe(&bytes).filter(|f| f.is_supported()) {
                let parent = path.parent().unwrap_or(folder);
                let meta = std::fs::metadata(path).ok();
                found.push(PhotoItem {
                    key: path.to_string_lossy().to_string(),
                    source: PhotoSource::Disk(path.clone()),
                    filename: path.file_name().unwrap_or_default().to_string_lossy().to_string(),
                    folder_key: normalize_folder_key(parent),
                    folder_name: parent.file_name().unwrap_or_default().to_string_lossy().to_string(),
                    file_size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
                    modified_secs: meta.as_ref().map(modified_secs_of).unwrap_or(0),
                    format_label: format!("{:?}", format).to_uppercase(),
                    dimensions: None,
                });
            }
        }
        progress(index + 1, total);
    }
    found
}

static SCAN_INSIDE_APP_BUNDLES: AtomicBool = AtomicBool::new(false);

/// Sets whether scans (and the file watcher) look inside macOS application bundles (`*.app`).
/// Off by default: apps hold thousands of their own icons and resources, never your photos.
pub fn set_scan_inside_app_bundles(enabled: bool) {
    SCAN_INSIDE_APP_BUNDLES.store(enabled, Ordering::Relaxed);
}

/// Whether `name` is an application bundle folder that should be skipped right now.
fn is_skipped_app_bundle(name: &str) -> bool {
    !SCAN_INSIDE_APP_BUNDLES.load(Ordering::Relaxed) && name.to_ascii_lowercase().ends_with(".app")
}

/// Opt-in diagnostics: set the environment variable `PICCRAFT_TRACE=1` to print library
/// preparation events (scan starts/finishes, watcher triggers, banner changes) to stderr.
pub fn trace_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("PICCRAFT_TRACE").is_some())
}

/// Prints a timestamped trace line (seconds since first use) when tracing is enabled.
pub fn trace(msg: impl FnOnce() -> String) {
    if !trace_enabled() {
        return;
    }
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let start = START.get_or_init(std::time::Instant::now);
    eprintln!("[trace {:8.2}s] {}", start.elapsed().as_secs_f64(), msg());
}

/// Standard marker file (https://bford.info/cachedir/) that Cargo, and many other tools, put in
/// folders holding regenerable build or cache output. Such folders never hold your photos.
const CACHEDIR_TAG: &str = "CACHEDIR.TAG";

/// True when `dir` is marked as a tool cache folder (for example a Rust `target` folder).
fn is_tool_cache_dir(dir: &Path) -> bool {
    dir.join(CACHEDIR_TAG).is_file()
}

/// True when `path` is inside a tool cache folder, checking a limited number of ancestors.
fn is_inside_tool_cache_dir(path: &Path) -> bool {
    path.ancestors().skip(1).take(10).any(is_tool_cache_dir)
}

/// Version-control and dependency folders, whose constant changes the watcher ignores anywhere.
fn is_dependency_dir_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        ".git" | "node_modules" | ".venv" | "venv" | "site-packages"
    )
}

/// Whether folders called `name` are ignored, wherever they are in a watched folder.
pub fn is_excluded_dir(name: &str) -> bool {
    // Originals of edited photos, whatever the person's own list says.
    name.eq_ignore_ascii_case(crate::saved_edits::FOLDER) || IGNORE_RULES.read().unwrap_or_else(|e| e.into_inner()).ignores(name)
}

/// Incremental messages sent by background folder scans so Tree View counts update
/// immediately as folders are enumerated instead of staying at `0` until all folders finish.
pub enum ScanMessage {
    Batch(Vec<PhotoItem>),
    Progress {
        stage: String,
        processed: usize,
        total: usize,
        sampled_at: Instant,
        remaining: Option<std::time::Duration>,
    },
    /// Sent just before `Finished`: the folders on disk that hold no photos.
    EmptyFolders(Vec<PathBuf>),
    Finished(Vec<PhotoItem>),
    /// A scan of one folder: its photos, how many RAW files are on disk, and its empty subfolders.
    FolderFinished { photos: Vec<PhotoItem>, raw_files: usize, empty_folders: Vec<PathBuf> },
}

/// Scans all watched folders on disk (and optionally appends the built-in sample gallery)
/// without opening image files for header decoding, keeping directory counts fast.
pub fn scan_library(watched: &[WatchedFolder]) -> Vec<PhotoItem> {
    scan_library_streaming(watched, |_| {})
}

/// Same fast metadata-only scan as `scan_library`, invoking `on_batch` incrementally as
/// photos are discovered (every ~250 items and after each watched root).
pub fn scan_library_streaming<F>(
    watched: &[WatchedFolder],
    on_batch: F,
) -> Vec<PhotoItem>
where
    F: FnMut(Vec<PhotoItem>),
{
    let never_cancel = AtomicBool::new(false);
    scan_library_streaming_cancellable(watched, &never_cancel, on_batch)
}

/// Cancellable variant of `scan_library_streaming` that exits promptly if `cancel` is set
/// (e.g. when the user closes PicCraft while startup scanning is still running).
pub fn scan_library_streaming_cancellable<F>(
    watched: &[WatchedFolder],
    cancel: &AtomicBool,
    on_batch: F,
) -> Vec<PhotoItem>
where
    F: FnMut(Vec<PhotoItem>),
{
    scan_library_streaming_cancellable_with_progress(watched, cancel, on_batch, |_, _, _| {})
}

/// Like `scan_library_streaming_cancellable`, also reporting exact file progress and its start
/// time after collecting candidate paths, so a blocking scan dialog can show an ETA.
pub fn scan_library_streaming_cancellable_with_progress<F, P>(
    watched: &[WatchedFolder],
    cancel: &AtomicBool,
    mut on_batch: F,
    mut on_progress: P,
) -> Vec<PhotoItem>
where
    F: FnMut(Vec<PhotoItem>),
    P: FnMut(usize, usize, Instant),
{
    let (paths, root_ends) = collect_supported_scan_files(watched, cancel);
    let mut boundaries = root_ends.into_iter().peekable();
    if cancel.load(Ordering::Acquire) { return Vec::new(); }
    let total = paths.len();
    let started_at = Instant::now();
    on_progress(0, total, started_at);
    let mut photos = Vec::new();
    let mut batch = Vec::new();
    const BATCH_FLUSH_SIZE: usize = 250;
    for (index, path) in paths.into_iter().enumerate() {
        if index.is_multiple_of(64) && cancel.load(Ordering::Acquire) {
            if !batch.is_empty() { on_batch(batch); }
            return photos;
        }
        let meta = std::fs::metadata(&path).ok();
        let item = scanned_photo(path, meta);
        photos.push(item.clone());
        batch.push(item);
        on_progress(index + 1, total, started_at);
        let end_of_root = boundaries.next_if_eq(&(index + 1)).is_some();
        if end_of_root || batch.len() >= BATCH_FLUSH_SIZE {
            on_batch(std::mem::take(&mut batch));
        }
    }
    if !batch.is_empty() { on_batch(batch); }
    photos
}

pub(crate) fn scanned_photo(path: PathBuf, meta: Option<std::fs::Metadata>) -> PhotoItem {
    let filename = path.file_name().map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "Untitled".to_string());
    let parent = path.parent().unwrap_or(Path::new(""));
    let folder_key = normalize_folder_key(parent);
    let folder_name = parent.file_name().map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| folder_key.clone());

    let file_size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let modified_secs = meta.as_ref().map(modified_secs_of).unwrap_or(0);
    let format_label = path.extension().and_then(|e| e.to_str())
        .map(|s| s.to_ascii_uppercase()).unwrap_or_else(|| "IMG".to_string());
    PhotoItem {
        key: path.to_string_lossy().to_string(),
        source: PhotoSource::Disk(path),
        filename,
        folder_key,
        folder_name,
        file_size,
        modified_secs,
        format_label,
        dimensions: None,
    }
}

/// Resolve the final state of a debounced batch. Missing files are removals. A new
/// directory may have arrived populated, so walk only that directory, never its parent.
#[derive(Default)]
pub struct WatchChanges {
    pub files: HashMap<String, Option<PhotoItem>>,
    pub sidecars: Vec<PathBuf>,
    pub xmp: Vec<PathBuf>,
}

pub fn watch_changes(paths: Vec<PathBuf>, watched: &[WatchedFolder]) -> WatchChanges {
    let scopes: Vec<WatchScope> = watched.iter()
        .filter(|wf| wf.mode == WatchMode::ScanAlways)
        .map(|wf| (normalize_folder_key(&wf.path),
            wf.excluded.iter().map(|p| normalize_folder_key(p)).collect()))
        .collect();
    let mut changes = WatchChanges::default();
    let allowed = |path: &Path| {
        let key = normalize_folder_key(path);
        scopes.iter().any(|(root, _)| crate::model::folder_key_is_within(&key, root))
            && !path_is_excluded_in_every_scope(&key, &scopes)
            && !is_inside_tool_cache_dir(path)
            && !path.components().any(|c| c.as_os_str().to_str().is_some_and(is_skipped_app_bundle))
    };
    for path in paths {
        if !allowed(&path) { continue; }
        if is_piccraft_sidecar(&path) {
            if let Some(parent) = path.parent() { changes.sidecars.push(parent.to_owned()); }
        } else if is_xmp(&path) {
            changes.xmp.push(path);
        } else {
            match std::fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_dir() => {
                    if path.file_name().and_then(|n| n.to_str()).is_some_and(is_excluded_dir)
                        || is_tool_cache_dir(&path) { continue; }
                    // Ignore registration events for the watched root itself.
                    if scopes.iter().any(|(root, _)| folder_keys_equal(root, &normalize_folder_key(&path))) {
                        continue;
                    }
                    let local = WatchedFolder { path, mode: WatchMode::ScanAlways,
                        hidden: false, excluded: Vec::new() };
                    for item in scan_library(&[local]) {
                        if allowed(Path::new(&item.key)) {
                            changes.files.insert(item.key.clone(), Some(item));
                        }
                    }
                }
                Ok(meta) if meta.is_file() && is_supported_image(&path) => {
                    let photo = scanned_photo(path, Some(meta));
                    changes.files.insert(photo.key.clone(), Some(photo));
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound && (is_supported_image(&path) || is_raw_extension(&path)) => {
                    changes.files.insert(path.to_string_lossy().into_owned(), None);
                }
                _ => {} // A sharing or permission error does not mean the file was removed.
            }
        }
    }
    changes
}

fn collect_supported_scan_files(watched: &[WatchedFolder], cancel: &AtomicBool) -> (Vec<PathBuf>, Vec<usize>) {
    let mut root_ends = Vec::new();
    let mut paths = Vec::new();
    let mut seen_keys = std::collections::HashSet::new();
    for wf in watched {
        if cancel.load(Ordering::Acquire) { break; }
        if !wf.path.exists() { continue; }
        let user_excluded: Vec<String> = wf.excluded.iter().map(|p| normalize_folder_key(p)).collect();
        let excluded_names: Vec<String> = wf.excluded.iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
            .collect();
        let excluded_files: Vec<String> = wf.excluded.iter()
            .filter(|p| p.is_file())
            .map(|p| normalize_folder_key(p))
            .collect();
        let walker = WalkDir::new(&wf.path)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                if entry.depth() == 0 || !entry.file_type().is_dir() { return true; }
                if let Some(name) = entry.file_name().to_str() {
                    if is_excluded_dir(name) || is_skipped_app_bundle(name) || is_tool_cache_dir(entry.path()) {
                        return false;
                    }
                }
                if !user_excluded.is_empty() {
                    let name_matches = entry.file_name().to_str()
                        .map(|n| excluded_names.iter().any(|ex| *ex == n.to_lowercase()))
                        .unwrap_or(true);
                    if name_matches {
                        let key = normalize_folder_key(entry.path());
                        if user_excluded.iter().any(|ex| folder_keys_equal(&key, ex)) { return false; }
                    }
                }
                true
            });
        for entry in walker.flatten() {
            if cancel.load(Ordering::Acquire) { return (paths, root_ends); }
            if !entry.file_type().is_file() || !is_supported_image(entry.path()) { continue; }
            let key = entry.path().to_string_lossy().to_string();
            if excluded_files.iter().any(|ex| folder_keys_equal(&normalize_folder_key(entry.path()), ex)) { continue; }
            if seen_keys.insert(key) { paths.push(entry.into_path()); }
        }
        if paths.len() > root_ends.last().copied().unwrap_or(0) {
            root_ends.push(paths.len());
        }
    }
    (paths, root_ends)
}

/// File names that the OS, other apps, or PicCraft itself touch constantly and that never
/// change what the library should show. Changes to these must not trigger a rescan.
fn is_ignorable_watch_file_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == ".ds_store"
        || lower == "thumbs.db"
        || lower == "desktop.ini"
        || lower == ".picasa.ini"
        || lower == ".localized"
        || lower.starts_with("._")
        || lower.starts_with(".~")
        || lower.starts_with("~$")
        || lower.ends_with(".tmp")
        || lower.ends_with(".part")
        || lower.ends_with(".crdownload")
}

/// Decides whether a filesystem event can change the set of photos/folders PicCraft shows.
///
/// Ignored: access and metadata-only changes (reading a photo updates its access time),
/// housekeeping files such as `.DS_Store` or `.picasa.ini`, and anything inside a
/// folder the user excluded. Relevant: supported image files being created, removed,
/// renamed, or rewritten, and folders (paths without an extension) being created, removed,
/// or renamed.
pub fn is_relevant_watch_event(event: &Event, scopes: &[WatchScope]) -> bool {
    use notify::event::ModifyKind;
    use notify::EventKind;

    let is_structural = match event.kind {
        EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_)) => true,
        EventKind::Modify(ModifyKind::Metadata(_)) | EventKind::Access(_) => return false,
        EventKind::Modify(_) => false,
        _ => return false,
    };

    event.paths.iter().any(|path| {
        // Changes inside skipped developer folders (.venv, node_modules, ...) never matter.
        if path.components().any(|c| {
            c.as_os_str()
                .to_str()
                .map(|n| n.eq_ignore_ascii_case(crate::saved_edits::FOLDER) || (is_dependency_dir_name(n) && is_excluded_dir(n)) || is_skipped_app_bundle(n))
                .unwrap_or(false)
        }) {
            return false;
        }
        // Build output (Cargo `target`, and any folder marked with CACHEDIR.TAG) churns constantly
        // while developers compile inside a watched folder; it never holds photos.
        if is_inside_tool_cache_dir(path) || (path.is_dir() && is_tool_cache_dir(path)) {
            return false;
        }
        if !scopes.is_empty() {
            let key = normalize_folder_key(path);
            if path_is_excluded_in_every_scope(&key, scopes) {
                return false;
            }
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            return false;
        };
        if is_ignorable_watch_file_name(name) {
            return false;
        }
        if path.extension().is_some() {
            is_supported_image(path) || is_xmp(path) || is_piccraft_sidecar(path)
                // A lost RAW can unpair an indexed JPEG. Never enroll a new RAW here.
                || (matches!(event.kind, EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_)))
                    && is_raw_extension(path))
        } else {
            // A path without an extension is either a folder or an extension-less file (lock
            // files, caches, shell history...). Only a folder that now exists can add photos, so
            // check for that; otherwise busy home folders would trigger endless full rescans.
            let creates_or_renames = matches!(
                event.kind,
                EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(_))
            );
            is_structural && creates_or_renames && !is_excluded_dir(name) && path.is_dir()
        }
    })
}

pub fn is_xmp(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("xmp"))
}

pub fn is_piccraft_sidecar(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(crate::tags::SIDECAR_FILENAME))
}

/// One live-watched folder (its key) with the sub-folders excluded from it.
pub type WatchScope = (String, Vec<String>);

/// A path is excluded only when every watched folder that contains it excludes it. Another
/// watched folder's exclusions (for example a home folder skipping `Library`) must not hide
/// photos that live inside a different watched folder nested under that excluded path.
fn path_is_excluded_in_every_scope(key: &str, scopes: &[WatchScope]) -> bool {
    let mut contained = false;
    for (root, excluded) in scopes {
        if !crate::model::folder_key_is_within(key, root) {
            continue;
        }
        contained = true;
        // The scan never enters a folder with an ignored name below the watched folder.
        let below = key.get(root.len()..).unwrap_or_default();
        let folders = below.rsplit_once(['/', '\\']).map_or("", |(folders, _)| folders);
        let ignored_by_name = folders.split(['/', '\\']).any(|n| !n.is_empty() && is_excluded_dir(n));
        if !ignored_by_name && !excluded.iter().any(|ex| crate::model::folder_key_is_within(key, ex)) {
            return false;
        }
    }
    contained
}

/// How PicCraft's own file operation leaves a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnChange {
    /// The file was moved away.
    Gone,
    /// The file is here, with this size and modified time.
    File { size: u64, modified_secs: i64 },
    /// PicCraft made this empty folder.
    NewFolder,
}

/// How long PicCraft's own changes are remembered; their events can arrive late.
const OWN_CHANGE_KEPT: Duration = Duration::from_secs(120);

/// PicCraft's own recent file operations, so that the watcher does not mistake them for changes
/// made by another program. A path counts only while it is just as PicCraft left it.
#[derive(Default)]
struct OwnChanges(HashMap<String, (OwnChange, Instant)>);

impl OwnChanges {
    fn add(&mut self, changes: impl IntoIterator<Item = (PathBuf, OwnChange)>) {
        let now = Instant::now();
        self.0.retain(|_, (_, at)| now.duration_since(*at) < OWN_CHANGE_KEPT);
        for (path, change) in changes {
            self.0.insert(crate::model::canonical_folder_key(&path.to_string_lossy()), (change, now));
        }
    }

    fn explains(&self, event: &Event) -> bool {
        if self.0.is_empty() || event.paths.is_empty() {
            return false;
        }
        event.paths.iter().all(|path| {
            let key = crate::model::canonical_folder_key(&path.to_string_lossy());
            let Some((change, at)) = self.0.get(&key) else {
                return false;
            };
            if at.elapsed() >= OWN_CHANGE_KEPT {
                return false;
            }
            match *change {
                OwnChange::Gone => !path.exists(),
                OwnChange::File { size, modified_secs } => std::fs::metadata(path).is_ok_and(|m| {
                    m.is_file() && m.len() == size && modified_secs_of(&m) == modified_secs
                }),
                OwnChange::NewFolder => {
                    std::fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_none())
                }
            }
        })
    }
}

fn modified_secs_of(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Manages a `notify` filesystem watcher over all `WatchMode::ScanAlways` folders.
pub struct FolderWatchService {
    watcher: Option<RecommendedWatcher>,
    watched_paths: Vec<PathBuf>,
    excluded_keys: Arc<RwLock<Vec<WatchScope>>>,
    own_changes: Arc<Mutex<OwnChanges>>,
    /// The paths a change was reported for; an empty list asks for a full rescan.
    pub event_rx: Receiver<Vec<PathBuf>>,
    event_tx: Sender<Vec<PathBuf>>,
}

impl FolderWatchService {
    /// `repaint` wakes the window when a relevant change arrives. An idle egui window draws no
    /// frames, so without it the change would sit unread until the next mouse move.
    pub fn new(repaint: Option<egui::Context>) -> Self {
        let (event_tx, event_rx) = mpsc::channel();
        let tx_clone = event_tx.clone();
        let excluded_keys: Arc<RwLock<Vec<WatchScope>>> = Arc::new(RwLock::new(Vec::new()));
        let excluded_for_cb = Arc::clone(&excluded_keys);
        let own_changes: Arc<Mutex<OwnChanges>> = Arc::default();
        let own_for_cb = Arc::clone(&own_changes);
        let watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(event) = res {
                let relevant = match excluded_for_cb.read() {
                    Ok(ex) => is_relevant_watch_event(&event, &ex),
                    Err(_) => true,
                };
                let own = relevant && own_for_cb.lock().is_ok_and(|own| own.explains(&event));
                if relevant && !own {
                    trace(|| {
                        format!(
                            "watcher event {:?} {:?}",
                            event.kind,
                            event.paths.iter().take(2).collect::<Vec<_>>()
                        )
                    });
                    let _ = tx_clone.send(event.paths.clone());
                    if let Some(ctx) = &repaint {
                        ctx.request_repaint();
                    }
                }
            }
        })
        .ok();

        Self {
            watcher,
            watched_paths: Vec::new(),
            excluded_keys,
            own_changes,
            event_rx,
            event_tx,
        }
    }

    /// Tells the watcher about changes PicCraft is about to make itself, or has just made, so
    /// they don't cause a rescan.
    pub fn expect_own_changes(&self, changes: impl IntoIterator<Item = (PathBuf, OwnChange)>) {
        if let Ok(mut own) = self.own_changes.lock() {
            own.add(changes);
        }
    }

    pub fn sync_watched_folders(&mut self, folders: &[WatchedFolder]) {
        let _step = crate::freeze_log::step("starting to watch folders for changes");
        let Some(watcher) = self.watcher.as_mut() else {
            return;
        };

        if let Ok(mut ex) = self.excluded_keys.write() {
            *ex = folders
                .iter()
                .filter(|wf| wf.mode == WatchMode::ScanAlways)
                .map(|wf| {
                    (
                        normalize_folder_key(&wf.path),
                        wf.excluded.iter().map(|p| normalize_folder_key(p)).collect(),
                    )
                })
                .collect();
        }

        for old in self.watched_paths.drain(..) {
            let _ = watcher.unwatch(&old);
        }

        for wf in folders {
            if wf.mode == WatchMode::ScanAlways && wf.path.exists() {
                if watcher.watch(&wf.path, RecursiveMode::Recursive).is_ok() {
                    self.watched_paths.push(wf.path.clone());
                }
            }
        }
    }

    pub fn active_watch_count(&self) -> usize {
        self.watched_paths.len()
    }

    #[allow(dead_code)]
    pub fn trigger_manual_signal(&self) {
        let _ = self.event_tx.send(Vec::new());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn folders_marked_with_cachedir_tag_are_skipped_by_scan_and_watcher() {
        let root = std::env::temp_dir().join(format!("piccraft_cachedir_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let build = root.join("project").join("target").join("debug");
        fs::create_dir_all(&build).unwrap();
        fs::write(root.join("project").join("target").join(CACHEDIR_TAG), b"Signature: 8a477f597d28d172789f06886806bc55").unwrap();
        fs::write(build.join("generated.png"), b"stub").unwrap();
        fs::write(root.join("project").join("photo.jpg"), b"stub").unwrap();
        let wf = WatchedFolder { path: root.clone(), mode: WatchMode::ScanAlways, excluded: Vec::new(), hidden: false };
        let names: Vec<String> = scan_library(std::slice::from_ref(&wf))
            .into_iter()
            .map(|p| p.filename)
            .collect();
        assert_eq!(names, vec!["photo.jpg".to_string()]);

        let in_build = Event::new(notify::EventKind::Create(notify::event::CreateKind::File))
            .add_path(build.join("generated.png"));
        assert!(!is_relevant_watch_event(&in_build, &[]));
        let new_dir = Event::new(notify::EventKind::Create(notify::event::CreateKind::Folder))
            .add_path(build.clone());
        assert!(!is_relevant_watch_event(&new_dir, &[]));
        let real = Event::new(notify::EventKind::Create(notify::event::CreateKind::File))
            .add_path(root.join("project").join("photo.jpg"));
        assert!(is_relevant_watch_event(&real, &[]));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn app_bundles_are_skipped_unless_the_option_is_on() {
        let root = std::env::temp_dir().join(format!("piccraft_app_bundle_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let bundle = root.join("Tool.app").join("Contents").join("Resources");
        fs::create_dir_all(&bundle).unwrap();
        fs::write(bundle.join("icon.png"), b"stub").unwrap();
        fs::write(root.join("holiday.jpg"), b"stub").unwrap();
        let wf = WatchedFolder {
            path: root.clone(),
            mode: WatchMode::ScanAlways,
            excluded: Vec::new(),
            hidden: false,
        };

        set_scan_inside_app_bundles(false);
        let names: Vec<String> = scan_library(std::slice::from_ref(&wf))
            .into_iter()
            .map(|p| p.filename)
            .collect();
        assert_eq!(names, vec!["holiday.jpg".to_string()]);
        let inside = Event::new(notify::EventKind::Create(notify::event::CreateKind::File))
            .add_path(bundle.join("icon.png"));
        assert!(!is_relevant_watch_event(&inside, &[]));

        set_scan_inside_app_bundles(true);
        let mut names: Vec<String> = scan_library(std::slice::from_ref(&wf))
            .into_iter()
            .map(|p| p.filename)
            .collect();
        names.sort();
        assert_eq!(names, vec!["holiday.jpg".to_string(), "icon.png".to_string()]);
        assert!(is_relevant_watch_event(&inside, &[]));

        set_scan_inside_app_bundles(false);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn developer_dependency_folders_are_skipped_by_scan_and_watcher() {
        use notify::event::{CreateKind, Event, EventKind};
        for name in [".venv", "VENV", "Site-Packages", "node_modules", ".git"] {
            assert!(is_excluded_dir(name), "{name} should be skipped");
        }
        for name in [".tmp", ".TEMP"] {
            assert!(is_excluded_dir(name), "{name} should be skipped");
        }
        // Plain temp/tmp folders are ordinary folders (people keep photos in them on purpose).
        for name in ["tmp", "Temp", "TEMP2"] {
            assert!(!is_excluded_dir(name), "{name} should be scanned like any folder");
        }
        assert!(!is_excluded_dir("Vacation 2024"));

        let in_venv = Event::new(EventKind::Create(CreateKind::File))
            .add_path(PathBuf::from("/data/proj/.venv/lib/site-packages/x/icon.png"));
        assert!(!is_relevant_watch_event(&in_venv, &[]));
        let photo = Event::new(EventKind::Create(CreateKind::File))
            .add_path(PathBuf::from("/data/Photos/IMG_1.jpg"));
        assert!(is_relevant_watch_event(&photo, &[]));
    }

    #[test]
    fn ignored_names_match_whole_names_with_wildcards_in_any_case() {
        let rules = IgnoreRules {
            added: vec!["_Thumbnails".into(), "*_thumbs".into(), "old*copy*".into()],
            allowed: vec!["venv".into(), "$recycle.bin".into()],
        };
        for name in ["_thumbnails", "_THUMBNAILS", "2024_thumbs", "_thumbs", "Old photo copy 2", "oldcopy", ".git", ".PicasaOriginals", "Originals", "$RECYCLE.BIN"] {
            assert!(rules.ignores(name), "{name} should be ignored");
        }
        for name in ["my_thumbnails", "_thumbnails2", "2024_thumbs_b", "copy of old", "venv", "Originals 2024", "windows 95"] {
            assert!(!rules.ignores(name), "{name} should be scanned");
        }
        // The text before and after a `*` may not overlap.
        assert!(!matches_pattern("ab*ba", "aba"));
        assert!(matches_pattern("a*b*c", "aXbXbc"));
        assert!(matches_pattern("*é", "café"));
    }

    #[test]
    fn added_names_apply_to_the_scan_and_the_watcher_but_not_to_the_watched_folder_itself() {
        use notify::event::{CreateKind, Event, EventKind};
        let root = std::env::temp_dir().join(format!("pc-ignoretest-root-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for folder in ["pc-ignoretest-sub", "Originals", ".picasaoriginals"] {
            fs::create_dir_all(root.join(folder)).unwrap();
            fs::write(root.join(folder).join(format!("{folder}.jpg")), b"stub").unwrap();
        }
        // What a Mac leaves beside a photo is not a photo.
        fs::write(root.join("._pc-ignoretest-photo.jpg"), b"stub").unwrap();
        // A photo whose own name matches is not a folder, so it stays.
        fs::write(root.join("pc-ignoretest-photo.jpg"), b"stub").unwrap();
        let wf = WatchedFolder { path: root.clone(), mode: WatchMode::ScanAlways, excluded: Vec::new(), hidden: false };
        let scan = || {
            let mut names: Vec<String> =
                scan_library(std::slice::from_ref(&wf)).into_iter().map(|p| p.filename).collect();
            names.sort();
            names
        };
        let scopes: Vec<WatchScope> = vec![(normalize_folder_key(&root), Vec::new())];
        let relevant = |p: PathBuf| {
            is_relevant_watch_event(&Event::new(EventKind::Create(CreateKind::File)).add_path(p), &scopes)
        };
        let inside = root.join("pc-ignoretest-sub").join("a.jpg");

        // Picasa's copies from before editing, old and new, are left out to begin with.
        assert_eq!(scan(), ["pc-ignoretest-photo.jpg", "pc-ignoretest-sub.jpg"]);
        assert!(relevant(inside.clone()));

        set_ignore_rules(IgnoreRules { added: vec!["pc-ignoretest-*".into()], allowed: Vec::new() });
        assert_eq!(scan(), ["pc-ignoretest-photo.jpg"]);
        assert!(!relevant(inside.clone()));
        assert!(relevant(root.join("pc-ignoretest-photo.jpg")));
        assert!(!relevant(root.join(".picasaoriginals").join("b.jpg")));

        // Unticking `originals` brings those photos back.
        set_ignore_rules(IgnoreRules { added: Vec::new(), allowed: vec!["originals".into()] });
        assert_eq!(scan(), ["Originals.jpg", "pc-ignoretest-photo.jpg", "pc-ignoretest-sub.jpg"]);

        set_ignore_rules(IgnoreRules::default());
        assert_eq!(scan().len(), 2);
        assert!(relevant(inside));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn own_moves_are_recognised_only_while_the_files_are_as_piccraft_left_them() {
        use notify::event::{CreateKind, RemoveKind};
        use notify::EventKind;
        let root = std::env::temp_dir().join(format!("piccraft_own_changes_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("new")).unwrap();
        let (old, new) = (root.join("a.jpg"), root.join("new").join("a.jpg"));
        fs::write(&new, b"photo").unwrap();
        let meta = fs::metadata(&new).unwrap();
        let mut own = OwnChanges::default();
        let removed = Event::new(EventKind::Remove(RemoveKind::Any)).add_path(old.clone());
        let created = Event::new(EventKind::Create(CreateKind::Any)).add_path(new.clone());
        assert!(!own.explains(&created), "nothing is expected yet");

        own.add([
            (old.clone(), OwnChange::Gone),
            (new.clone(), OwnChange::File { size: 5, modified_secs: modified_secs_of(&meta) }),
            (root.join("empty"), OwnChange::NewFolder),
        ]);
        assert!(own.explains(&removed) && own.explains(&created));
        let other = created.clone().add_path(root.join("other.jpg"));
        assert!(!own.explains(&other), "another program's file in the same event");

        // Another program changes the moved photo, or puts one back at the old place.
        fs::write(&new, b"edited photo").unwrap();
        fs::write(&old, b"x").unwrap();
        assert!(!own.explains(&created) && !own.explains(&removed));

        let folder = Event::new(EventKind::Create(CreateKind::Any)).add_path(root.join("empty"));
        fs::create_dir(root.join("empty")).unwrap();
        assert!(own.explains(&folder));
        fs::write(root.join("empty").join("b.jpg"), b"x").unwrap();
        assert!(!own.explains(&folder));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_live_watcher_stays_quiet_for_piccrafts_own_moves_and_new_folders() {
        let root = std::env::temp_dir().join(format!("piccraft_own_moves_live_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("from")).unwrap();
        let root = root.canonicalize().map(|p| PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\"))).unwrap();
        for i in 0..40 {
            fs::write(root.join("from").join(format!("{i}.jpg")), b"photo").unwrap();
        }
        std::thread::sleep(Duration::from_millis(300));
        let mut service = FolderWatchService::new(None);
        service.sync_watched_folders(&[WatchedFolder {
            path: root.clone(),
            mode: WatchMode::ScanAlways,
            excluded: Vec::new(),
            hidden: false,
        }]);
        let heard = |wait: u64| {
            std::thread::sleep(Duration::from_millis(wait));
            service.event_rx.try_iter().count()
        };
        heard(1500); // Events from before watching started.

        let to = root.join("new folder");
        service.expect_own_changes([(to.clone(), OwnChange::NewFolder)]);
        fs::create_dir(&to).unwrap();
        assert_eq!(heard(800), 0, "PicCraft's own new folder");

        let pairs: Vec<(PathBuf, PathBuf)> = (0..40)
            .map(|i| format!("{i}.jpg"))
            .map(|name| (root.join("from").join(&name), to.join(&name)))
            .collect();
        service.expect_own_changes(pairs.iter().flat_map(|(from, to)| {
            let meta = fs::metadata(from).unwrap();
            let file = OwnChange::File { size: meta.len(), modified_secs: modified_secs_of(&meta) };
            [(from.clone(), OwnChange::Gone), (to.clone(), file)]
        }));
        for (from, to) in &pairs {
            fs::rename(from, to).unwrap();
        }
        assert_eq!(heard(1500), 0, "PicCraft's own moves");

        fs::write(root.join("from").join("new from a camera.jpg"), b"photo").unwrap();
        assert!(heard(1500) > 0, "a photo added by another program");
        drop(service);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn one_watched_folders_exclusions_do_not_hide_photos_in_another() {
        use notify::event::{CreateKind, Event, EventKind};
        let scopes: Vec<WatchScope> = vec![
            ("/Users/me".to_string(), vec!["/Users/me/Library".to_string()]),
            ("/Users/me/Library/CloudStorage/OneDrive/Show".to_string(), Vec::new()),
            ("/Volumes/Disk".to_string(), vec!["/Volumes/Disk/Skip".to_string()]),
        ];
        let ev = |p: &str| Event::new(EventKind::Create(CreateKind::File)).add_path(PathBuf::from(p));
        // Inside its own watched folder, nested under another folder's excluded Library.
        assert!(is_relevant_watch_event(&ev("/Users/me/Library/CloudStorage/OneDrive/Show/ep/a.jpg"), &scopes));
        // Excluded by the only watched folder that contains it.
        assert!(!is_relevant_watch_event(&ev("/Users/me/Library/Other/b.jpg"), &scopes));
        assert!(!is_relevant_watch_event(&ev("/Volumes/Disk/Skip/c.jpg"), &scopes));
        assert!(is_relevant_watch_event(&ev("/Volumes/Disk/Keep/c.jpg"), &scopes));
    }

    use super::*;
    use std::fs;

    #[test]
    fn streaming_scan_enumerates_without_reading_image_headers_and_emits_batches() {
        let root = std::env::temp_dir().join(format!(
            "piccraft_stream_scan_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let dir_a = root.join("FolderA");
        let dir_b = root.join("FolderB");
        fs::create_dir_all(&dir_a).unwrap();
        fs::create_dir_all(&dir_b).unwrap();

        // Create tiny dummy .jpg files (not valid image headers) to prove scanning does NOT
        // stall opening/decoding headers during directory enumeration.
        fs::write(dir_a.join("a1.jpg"), b"stub").unwrap();
        fs::write(dir_a.join("a2.jpg"), b"stub").unwrap();
        fs::write(dir_b.join("b1.png"), b"stub").unwrap();
        fs::write(dir_b.join("notes.txt"), b"ignore").unwrap();

        let watched = vec![
            WatchedFolder {
                path: dir_a.clone(),
                mode: WatchMode::ScanAlways,
                excluded: Vec::new(),
            hidden: false,
            },
            WatchedFolder {
                path: dir_b.clone(),
                mode: WatchMode::ScanAlways,
                excluded: Vec::new(),
            hidden: false,
            },
        ];

        let mut batches = Vec::new();
        let all = scan_library_streaming(&watched, |batch| {
            batches.push(batch.len());
        });

        assert_eq!(all.len(), 3, "must index only supported image extensions");
        assert_eq!(batches, vec![2, 1], "must flush incrementally per watched folder");
        assert!(
            all.iter().all(|p| p.dimensions.is_none()),
            "directory scan must leave image dimensions lazy instead of opening files"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn watcher_ignores_housekeeping_metadata_and_excluded_events_but_keeps_real_changes() {
        use notify::event::{AccessKind, CreateKind, DataChange, MetadataKind, ModifyKind, RemoveKind, RenameMode};
        use notify::EventKind;
        let ev = |kind: EventKind, p: &str| Event::new(kind).add_path(PathBuf::from(p));
        let none: Vec<WatchScope> = Vec::new();

        // Real library changes
        assert!(is_relevant_watch_event(&ev(EventKind::Create(CreateKind::File), "/p/a.jpg"), &none));
        assert!(is_relevant_watch_event(&ev(EventKind::Remove(RemoveKind::File), "/p/a.PNG"), &none));
        assert!(is_relevant_watch_event(&ev(EventKind::Modify(ModifyKind::Data(DataChange::Content)), "/p/a.jpg"), &none));
        assert!(is_relevant_watch_event(&ev(EventKind::Modify(ModifyKind::Name(RenameMode::Both)), "/p/a.jpg"), &none));
        let real_dir = std::env::temp_dir().join(format!("piccraft_watch_dir_{}", std::process::id()));
        fs::create_dir_all(&real_dir).unwrap();
        assert!(is_relevant_watch_event(&ev(EventKind::Create(CreateKind::Folder), real_dir.to_str().unwrap()), &none));
        let _ = fs::remove_dir_all(&real_dir);
        // Extension-less files and vanished paths are not folders and must not trigger a rescan.
        assert!(!is_relevant_watch_event(&ev(EventKind::Create(CreateKind::File), "/p/lockfile"), &none));
        assert!(!is_relevant_watch_event(&ev(EventKind::Remove(RemoveKind::Folder), "/p/Gone"), &none));

        // Noise that used to trigger endless rescans
        assert!(!is_relevant_watch_event(&ev(EventKind::Access(AccessKind::Any), "/p/a.jpg"), &none));
        assert!(!is_relevant_watch_event(&ev(EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any)), "/p/a.jpg"), &none));
        assert!(!is_relevant_watch_event(&ev(EventKind::Create(CreateKind::File), "/p/.DS_Store"), &none));
        // PicCraft sidecars are relevant metadata changes, but are handled by background sidecar
        // hydration rather than a photo-library rescan.
        assert!(is_relevant_watch_event(&ev(EventKind::Modify(ModifyKind::Any), "/p/.piccraft.json"), &none));
        assert!(!is_relevant_watch_event(&ev(EventKind::Modify(ModifyKind::Any), "/p/Thumbs.db"), &none));
        assert!(!is_relevant_watch_event(&ev(EventKind::Create(CreateKind::File), "/p/notes.txt"), &none));
        assert!(!is_relevant_watch_event(&ev(EventKind::Modify(ModifyKind::Any), "/p/SubFolder"), &none));

        // Excluded folders never trigger rescans
        let excluded: Vec<WatchScope> = vec![(normalize_folder_key(Path::new("/p")), vec![normalize_folder_key(Path::new("/p/bad"))])];
        assert!(!is_relevant_watch_event(&ev(EventKind::Create(CreateKind::File), "/p/bad/x.jpg"), &excluded));
        assert!(is_relevant_watch_event(&ev(EventKind::Create(CreateKind::File), "/p/good/x.jpg"), &excluded));
    }

    #[test]
    fn scan_skips_user_excluded_folders_but_keeps_siblings() {
        let root = std::env::temp_dir().join(format!("piccraft_exclude_scan_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let good = root.join("Good");
        let bad = root.join("Corrupt");
        let bad_inner = bad.join("Nested");
        fs::create_dir_all(&good).unwrap();
        fs::create_dir_all(&bad_inner).unwrap();
        fs::write(good.join("ok.jpg"), b"stub").unwrap();
        fs::write(bad.join("x.jpg"), b"stub").unwrap();
        fs::write(bad_inner.join("y.jpg"), b"stub").unwrap();
        fs::write(root.join("top.jpg"), b"stub").unwrap();

        let mut wf = WatchedFolder {
            path: root.clone(),
            mode: WatchMode::ScanAlways,
            excluded: Vec::new(),
            hidden: false,
        };
        assert_eq!(scan_library(&[wf.clone()]).len(), 4);
        wf.excluded.push(bad.clone());
        let names: Vec<String> = scan_library(&[wf]).into_iter().map(|p| p.filename).collect();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&"ok.jpg".to_string()) && names.contains(&"top.jpg".to_string()));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn excluded_single_files_are_skipped_but_siblings_are_kept() {
        let root = std::env::temp_dir().join(format!("piccraft_excl_file_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        for name in ["keep.jpg", "hide.jpg"] {
            std::fs::write(root.join(name), b"x").unwrap();
        }
        let mut wf = WatchedFolder { path: root.clone(), mode: WatchMode::ScanAlways, excluded: Vec::new(), hidden: false };
        let mut list = vec![wf.clone()];
        crate::model::exclude_folder_from_watch_list(
            &mut list,
            &root.join("hide.jpg").to_string_lossy(),
        )
        .unwrap();
        wf = list.remove(0);
        assert_eq!(wf.excluded.len(), 1);
        let photos = scan_library(&[wf]);
        let names: Vec<&str> = photos.iter().map(|p| p.filename.as_str()).collect();
        assert_eq!(names, vec!["keep.jpg"]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
