use crate::model::{folder_keys_equal, normalize_folder_key, PhotoItem, PhotoSource, WatchMode, WatchedFolder};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

/// Default excluded folder names sourced from Picasa 3's `runtime/filters.txt`
/// (`DirectoryFilters`), plus safety skips for version-control and developer dependency
/// folders (virtual environments, package installs), which hold thousands of tool images
/// that are never part of a photo library and make scans very slow.
pub const EXCLUDED_DIR_NAMES: &[&str] = &[
    "windows",
    "winnt",
    ".tmp",
    ".temp",
    "program files",
    "originals",
    ".git",
    "node_modules",
    "$recycle.bin",
    "system volume information",
    ".venv",
    "venv",
    "site-packages",
];

/// Supported raster photo extensions matching Picasa 3's `options.fen` File Types tab, plus
/// Snagit captures (view only, see `snagit.rs`).
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "bmp", "gif", "webp", "tif", "tiff", "tga",
    "snagx",
];

pub fn is_supported_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            let lower = ext.to_ascii_lowercase();
            SUPPORTED_EXTENSIONS.contains(&lower.as_str())
        })
        .unwrap_or(false)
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

/// Version-control and dependency folders the scanner always skips.
fn is_dependency_dir_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        ".git" | "node_modules" | ".venv" | "venv" | "site-packages"
    )
}

pub fn is_excluded_dir(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    EXCLUDED_DIR_NAMES.contains(&lower.as_str())
}

/// Incremental messages sent by background folder scans so Tree View counts update
/// immediately as folders are enumerated instead of staying at `0` until all folders finish.
pub enum ScanMessage {
    Batch(Vec<PhotoItem>),
    Finished(Vec<PhotoItem>),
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
    mut on_batch: F,
) -> Vec<PhotoItem>
where
    F: FnMut(Vec<PhotoItem>),
{
    let mut photos = Vec::new();
    let mut batch = Vec::new();
    let mut seen_keys = std::collections::HashSet::new();

    const BATCH_FLUSH_SIZE: usize = 250;

    for wf in watched {
        if cancel.load(Ordering::Acquire) {
            return photos;
        }
        if !wf.path.exists() {
            continue;
        }
        let root_path = wf.path.clone();
        let user_excluded: Vec<String> = wf.excluded.iter().map(|p| normalize_folder_key(p)).collect();
        // Lower-cased final folder names of the exclusions: lets the walker skip the (allocating)
        // full-path comparison for the vast majority of directories on huge libraries.
        let excluded_names: Vec<String> = wf
            .excluded
            .iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
            .collect();
        // Single files the user excluded (the same saved list also holds excluded folders).
        let excluded_files: Vec<String> = wf
            .excluded
            .iter()
            .filter(|p| p.is_file())
            .map(|p| normalize_folder_key(p))
            .collect();
        let walker = WalkDir::new(&root_path)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                if entry.depth() == 0 {
                    return true;
                }
                if entry.file_type().is_dir() {
                    if let Some(name) = entry.file_name().to_str() {
                        if is_excluded_dir(name) || is_skipped_app_bundle(name) {
                            return false;
                        }
                        if is_tool_cache_dir(entry.path()) {
                            return false;
                        }
                    }
                    // Folders the user excluded from this watched root are never entered.
                    if !user_excluded.is_empty() {
                        let name_matches = entry
                            .file_name()
                            .to_str()
                            .map(|n| {
                                let lower = n.to_lowercase();
                                excluded_names.iter().any(|ex| *ex == lower)
                            })
                            .unwrap_or(true);
                        if name_matches {
                            let key = normalize_folder_key(entry.path());
                            if user_excluded.iter().any(|ex| folder_keys_equal(&key, ex)) {
                                return false;
                            }
                        }
                    }
                }
                true
            });

        let mut checked = 0usize;
        for entry in walker.flatten() {
            checked += 1;
            if checked.is_multiple_of(64) && cancel.load(Ordering::Acquire) {
                return photos;
            }
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            if !is_supported_image(path) {
                continue;
            }
            if !excluded_files.is_empty() {
                let file_key = normalize_folder_key(path);
                if excluded_files.iter().any(|ex| folder_keys_equal(&file_key, ex)) {
                    continue;
                }
            }
            let key = path.to_string_lossy().to_string();
            if !seen_keys.insert(key.clone()) {
                continue;
            }

            let filename = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "Untitled".to_string());
            let parent = path.parent().unwrap_or(&root_path);
            let folder_key = normalize_folder_key(parent);
            let folder_name = parent
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| folder_key.clone());

            let meta = entry.metadata().ok();
            let file_size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let modified_secs = meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);

            let format_label = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_uppercase())
                .unwrap_or_else(|| "IMG".to_string());

            // Do not open every file to parse image headers during directory scanning;
            // original dimensions are populated lazily from the Thumbnail cache index and decodes.
            let item = PhotoItem {
                key,
                source: PhotoSource::Disk(path.to_path_buf()),
                filename,
                folder_key,
                folder_name,
                file_size,
                modified_secs,
                format_label,
                dimensions: None,
            };
            photos.push(item.clone());
            batch.push(item);

            if batch.len() >= BATCH_FLUSH_SIZE {
                on_batch(std::mem::take(&mut batch));
            }
        }

        if !batch.is_empty() {
            on_batch(std::mem::take(&mut batch));
        }
    }

    photos
}

/// File names that the OS, other apps, or PicCraft itself touch constantly and that never
/// change what the library should show. Changes to these must not trigger a rescan.
fn is_ignorable_watch_file_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == ".ds_store"
        || lower == "thumbs.db"
        || lower == "desktop.ini"
        || lower == ".piccraft.json"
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
/// housekeeping files such as `.DS_Store` or PicCraft's own sidecars, and anything inside a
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
                .map(|n| is_dependency_dir_name(n) || is_skipped_app_bundle(n))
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
            is_supported_image(path)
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
        if !excluded.iter().any(|ex| crate::model::folder_key_is_within(key, ex)) {
            return false;
        }
    }
    contained
}

/// Manages a `notify` filesystem watcher over all `WatchMode::ScanAlways` folders.
pub struct FolderWatchService {
    watcher: Option<RecommendedWatcher>,
    watched_paths: Vec<PathBuf>,
    excluded_keys: Arc<RwLock<Vec<WatchScope>>>,
    pub event_rx: Receiver<()>,
    event_tx: Sender<()>,
}

impl FolderWatchService {
    /// `repaint` wakes the window when a relevant change arrives. An idle egui window draws no
    /// frames, so without it the change would sit unread until the next mouse move.
    pub fn new(repaint: Option<egui::Context>) -> Self {
        let (event_tx, event_rx) = mpsc::channel();
        let tx_clone = event_tx.clone();
        let excluded_keys: Arc<RwLock<Vec<WatchScope>>> = Arc::new(RwLock::new(Vec::new()));
        let excluded_for_cb = Arc::clone(&excluded_keys);
        let watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(event) = res {
                let relevant = match excluded_for_cb.read() {
                    Ok(ex) => is_relevant_watch_event(&event, &ex),
                    Err(_) => true,
                };
                if relevant {
                    trace(|| {
                        format!(
                            "watcher event {:?} {:?}",
                            event.kind,
                            event.paths.iter().take(2).collect::<Vec<_>>()
                        )
                    });
                    let _ = tx_clone.send(());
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
            event_rx,
            event_tx,
        }
    }

    pub fn sync_watched_folders(&mut self, folders: &[WatchedFolder]) {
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
        let _ = self.event_tx.send(());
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
        assert!(!is_relevant_watch_event(&ev(EventKind::Modify(ModifyKind::Any), "/p/.piccraft.json"), &none));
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
