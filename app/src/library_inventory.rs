//! Fast, versioned snapshot of the photo paths and lightweight file metadata found by a scan.
//! Thumbnail pixels and embedded metadata remain in the existing image cache.

use crate::model::{folder_key_is_within, normalize_folder_key, AppConfig, PhotoItem, PhotoSource, WatchedFolder};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const INVENTORY_FILE: &str = "library-inventory.json";
const INVENTORY_VERSION: u32 = 2;

#[derive(Serialize, Deserialize)]
struct InventoryFile {
    version: u32,
    scan_settings: String,
    photos: Vec<InventoryPhoto>,
}

#[derive(Serialize, Deserialize)]
struct InventoryPhoto {
    path: PathBuf,
    filename: String,
    folder_key: String,
    folder_name: String,
    file_size: u64,
    modified_secs: i64,
    format_label: String,
    dimensions: Option<(u32, u32)>,
}

/// Exact scan-relevant settings are stored with the inventory. A mismatch forces a full scan.
pub fn settings_key(config: &AppConfig) -> String {
    serde_json::to_string(&(
        &config.watched_folders,
        config.scan_inside_app_bundles,
        &config.ignored_folder_names,
        &config.scanned_folder_names,
        config.ignore_large_images,
    ))
    .unwrap_or_default()
}

/// Loads only a complete snapshot made with the current scan settings.
pub fn load(cache_dir: &Path, scan_settings: &str) -> Option<Vec<PhotoItem>> {
    load_any(cache_dir).filter(|(_, settings)| settings == scan_settings).map(|(photos, _)| photos)
}

/// The list to start with, and whether it was made with the current scan settings. If not, it is
/// the last list without the photos that are no longer in a watched folder. It still needs a full
/// scan, but the library isn't empty if that scan is stopped.
pub fn load_for_startup(cache_dir: &Path, scan_settings: &str, watched: &[WatchedFolder]) -> Option<(Vec<PhotoItem>, bool)> {
    let (mut photos, settings) = load_any(cache_dir)?;
    if settings == scan_settings {
        return Some((photos, true));
    }
    let mut folders: HashMap<String, bool> = HashMap::new();
    photos.retain(|photo| {
        if let Some(&keep) = folders.get(&photo.folder_key) { return keep; }
        let keep = watched.iter().any(|wf| {
            folder_key_is_within(&photo.folder_key, &normalize_folder_key(&wf.path))
                && !wf.is_excluded(Path::new(&photo.folder_key))
        });
        folders.insert(photo.folder_key.clone(), keep);
        keep
    });
    Some((photos, false))
}

/// The last saved list, and the scan settings it was made with.
fn load_any(cache_dir: &Path) -> Option<(Vec<PhotoItem>, String)> {
    let bytes = std::fs::read(cache_dir.join(INVENTORY_FILE)).ok()?;
    let inventory: InventoryFile = serde_json::from_slice(&bytes).ok()?;
    if inventory.version != INVENTORY_VERSION {
        return None;
    }
    Some((
        inventory
            .photos
            .into_iter()
            .map(|photo| PhotoItem {
                key: photo.path.to_string_lossy().into_owned(),
                source: PhotoSource::Disk(photo.path),
                filename: photo.filename,
                folder_key: photo.folder_key,
                folder_name: photo.folder_name,
                file_size: photo.file_size,
                modified_secs: photo.modified_secs,
                format_label: photo.format_label,
                dimensions: photo.dimensions,
            })
            .collect(),
        inventory.scan_settings,
    ))
}

/// Atomically saves the full result of a successful scan so later launches can display it first.
pub fn save(cache_dir: &Path, scan_settings: &str, photos: &[PhotoItem]) -> Result<(), String> {
    std::fs::create_dir_all(cache_dir).map_err(|e| e.to_string())?;
    let inventory = InventoryFile {
        version: INVENTORY_VERSION,
        scan_settings: scan_settings.to_owned(),
        photos: photos
            .iter()
            .filter_map(|photo| {
                let PhotoSource::Disk(path) = &photo.source;
                Some(InventoryPhoto {
                    path: path.clone(),
                    filename: photo.filename.clone(),
                    folder_key: photo.folder_key.clone(),
                    folder_name: photo.folder_name.clone(),
                    file_size: photo.file_size,
                    modified_secs: photo.modified_secs,
                    format_label: photo.format_label.clone(),
                    dimensions: photo.dimensions,
                })
            })
            .collect(),
    };
    let bytes = serde_json::to_vec(&inventory).map_err(|e| e.to_string())?;
    craft_atomic::atomic_write(&cache_dir.join(INVENTORY_FILE), &bytes).map_err(|e| e.to_string())
}

/// Serialize snapshot writes with the scan worker. Coalesce rapid watcher batches
/// so a burst of saves needs at most one pending rewrite of the existing JSON.
pub static WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub type Patch = HashMap<String, Option<PhotoItem>>;

pub fn patch_writer(dir: PathBuf, settings: String) -> std::sync::mpsc::Sender<Patch> {
    let (tx, rx) = std::sync::mpsc::channel::<Patch>();
    std::thread::spawn(move || {
        while let Ok(mut changes) = rx.recv() {
            // Merge closely spaced saves and deletes before opening the snapshot.
            if let Ok(more) = rx.recv_timeout(std::time::Duration::from_millis(750)) {
                changes.extend(more);
            }
            let _lock = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            for more in rx.try_iter() { changes.extend(more); }
            if let Err(err) = apply_patch(&dir, &settings, changes) {
                eprintln!("Could not update the saved inventory: {err}");
            }
        }
    });
    tx
}

pub(crate) fn apply_patch(dir: &Path, settings: &str, changes: Patch) -> Result<(), String> {
    let Some(mut photos) = load(dir, settings) else { return Ok(()) };
    photos.retain(|photo| !changes.contains_key(&photo.key));
    photos.extend(changes.into_values().flatten());
    save(dir, settings, &photos)
}

#[cfg(test)]
mod startup_tests {
    use super::*;
    use crate::model::WatchMode;

    /// With another Watch List than last time, the library used to start empty, and stayed empty
    /// when the scan was stopped.
    #[test]
    fn a_changed_watch_list_keeps_the_photos_still_watched() {
        let dir = std::env::temp_dir().join(format!("piccraft_startup_list_{}", std::process::id()));
        let folder = |path: &str, excluded: &[&str]| WatchedFolder {
            path: path.into(), mode: WatchMode::ScanAlways, hidden: false,
            excluded: excluded.iter().map(PathBuf::from).collect(),
        };
        let photos: Vec<PhotoItem> = ["C:/Pics/a.jpg", "C:/Pics/Sub/b.jpg", "C:/Pics/Skip/c.jpg", "C:/Gone/d.jpg"]
            .iter().map(|p| crate::scanner::scanned_photo(PathBuf::from(p), None)).collect();
        save(&dir, "before", &photos).unwrap();
        let (all, current) = load_for_startup(&dir, "before", &[]).unwrap();
        assert_eq!((all.len(), current), (4, true));
        let watched = [folder("C:/Pics", &["C:/Pics/Skip"]), folder("G:/New", &[])];
        let (kept, current) = load_for_startup(&dir, "after", &watched).unwrap();
        assert!(!current, "a full scan is still needed");
        assert_eq!(kept.iter().map(|p| p.filename.as_str()).collect::<Vec<_>>(), ["a.jpg", "b.jpg"]);
        assert!(load(&dir, "after").is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
