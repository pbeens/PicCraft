use crate::model::{normalize_folder_key, PhotoItem, PhotoSource, WatchMode, WatchedFolder};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

/// Default excluded folder names sourced from Picasa 3's `runtime/filters.txt`
/// (`DirectoryFilters`), plus safety skips for hidden VCS folders.
pub const EXCLUDED_DIR_NAMES: &[&str] = &[
    "windows",
    "winnt",
    "temp",
    "program files",
    "originals",
    ".git",
    "node_modules",
    "$recycle.bin",
    "system volume information",
];

/// Supported raster photo extensions matching Picasa 3's `options.fen` File Types tab.
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "bmp", "gif", "webp", "tif", "tiff", "tga",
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
pub fn scan_library(watched: &[WatchedFolder], include_samples: bool) -> Vec<PhotoItem> {
    scan_library_streaming(watched, include_samples, |_| {})
}

/// Same fast metadata-only scan as `scan_library`, invoking `on_batch` incrementally as
/// photos are discovered (every ~250 items and after each watched root).
pub fn scan_library_streaming<F>(
    watched: &[WatchedFolder],
    include_samples: bool,
    on_batch: F,
) -> Vec<PhotoItem>
where
    F: FnMut(Vec<PhotoItem>),
{
    let never_cancel = AtomicBool::new(false);
    scan_library_streaming_cancellable(watched, include_samples, &never_cancel, on_batch)
}

/// Cancellable variant of `scan_library_streaming` that exits promptly if `cancel` is set
/// (e.g. when the user closes PicCraft while startup scanning is still running).
pub fn scan_library_streaming_cancellable<F>(
    watched: &[WatchedFolder],
    include_samples: bool,
    cancel: &AtomicBool,
    mut on_batch: F,
) -> Vec<PhotoItem>
where
    F: FnMut(Vec<PhotoItem>),
{
    let mut photos = Vec::new();
    let mut batch = Vec::new();
    let mut seen_keys = std::collections::HashSet::new();

    if include_samples {
        for item in build_sample_photos() {
            seen_keys.insert(item.key.clone());
            photos.push(item);
        }
    }

    const BATCH_FLUSH_SIZE: usize = 250;

    for wf in watched {
        if cancel.load(Ordering::Acquire) {
            return photos;
        }
        if !wf.path.exists() {
            continue;
        }
        let root_path = wf.path.clone();
        let walker = WalkDir::new(&root_path)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                if entry.depth() == 0 {
                    return true;
                }
                if entry.file_type().is_dir() {
                    if let Some(name) = entry.file_name().to_str() {
                        if is_excluded_dir(name) {
                            return false;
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

/// Built-in procedural sample gallery (8 original generated images) so new users
/// can explore the Tree View, Thumbnail Grid, and Photo Viewer immediately.
pub fn build_sample_photos() -> Vec<PhotoItem> {
    let specs: &[(&str, &str, &str, u64, i64)] = &[
        (
            "Alpine_Sunrise.png",
            "sample://Sample Gallery/Landscapes",
            "Landscapes",
            482_140,
            1_732_001_200,
        ),
        (
            "Coastal_Horizon.png",
            "sample://Sample Gallery/Landscapes",
            "Landscapes",
            518_900,
            1_732_087_600,
        ),
        (
            "Desert_Dunes.png",
            "sample://Sample Gallery/Landscapes",
            "Landscapes",
            441_320,
            1_732_174_000,
        ),
        (
            "Evening_Fjord.png",
            "sample://Sample Gallery/Landscapes",
            "Landscapes",
            529_610,
            1_732_260_400,
        ),
        (
            "Atrium_Geometry.png",
            "sample://Sample Gallery/Architecture",
            "Architecture",
            395_800,
            1_732_346_800,
        ),
        (
            "Glass_Pavilion.png",
            "sample://Sample Gallery/Architecture",
            "Architecture",
            412_450,
            1_732_433_200,
        ),
        (
            "Warm_Spectrum.png",
            "sample://Sample Gallery/Color Studies",
            "Color Studies",
            364_200,
            1_732_519_600,
        ),
        (
            "Nordic_Palette.png",
            "sample://Sample Gallery/Color Studies",
            "Color Studies",
            378_900,
            1_732_606_000,
        ),
    ];

    specs
        .iter()
        .enumerate()
        .map(|(id, (filename, folder_key, folder_name, size, ts))| PhotoItem {
            key: format!("sample://{}/{}", folder_name, filename),
            source: PhotoSource::Sample {
                id,
                title: filename.trim_end_matches(".png").replace('_', " "),
                virtual_folder: (*folder_name).to_string(),
            },
            filename: (*filename).to_string(),
            folder_key: (*folder_key).to_string(),
            folder_name: (*folder_name).to_string(),
            file_size: *size,
            modified_secs: *ts,
            format_label: "PNG".to_string(),
            dimensions: Some((1280, 860)),
        })
        .collect()
}

/// Manages a `notify` filesystem watcher over all `WatchMode::ScanAlways` folders.
pub struct FolderWatchService {
    watcher: Option<RecommendedWatcher>,
    watched_paths: Vec<PathBuf>,
    pub event_rx: Receiver<()>,
    event_tx: Sender<()>,
}

impl FolderWatchService {
    pub fn new() -> Self {
        let (event_tx, event_rx) = mpsc::channel();
        let tx_clone = event_tx.clone();
        let watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(event) = res {
                let interesting = matches!(
                    event.kind,
                    notify::EventKind::Create(_)
                        | notify::EventKind::Remove(_)
                        | notify::EventKind::Modify(_)
                );
                if interesting {
                    let _ = tx_clone.send(());
                }
            }
        })
        .ok();

        Self {
            watcher,
            watched_paths: Vec::new(),
            event_rx,
            event_tx,
        }
    }

    pub fn sync_watched_folders(&mut self, folders: &[WatchedFolder]) {
        let Some(watcher) = self.watcher.as_mut() else {
            return;
        };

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
            },
            WatchedFolder {
                path: dir_b.clone(),
                mode: WatchMode::ScanAlways,
            },
        ];

        let mut batches = Vec::new();
        let all = scan_library_streaming(&watched, false, |batch| {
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
}
