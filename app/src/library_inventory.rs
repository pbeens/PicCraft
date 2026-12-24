//! Fast, versioned snapshot of the photo paths and lightweight file metadata found by a scan.
//! Thumbnail pixels and embedded metadata remain in the existing image cache.

use crate::model::{AppConfig, PhotoItem, PhotoSource};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const INVENTORY_FILE: &str = "library-inventory.json";
const INVENTORY_VERSION: u32 = 2;

/// Whether a scoped scan found the same file set and file signatures as the in-memory snapshot.
/// Dimensions are ignored because a directory scan intentionally leaves them lazy; unchanged
/// entries should retain any dimensions learned during an earlier decode.
pub fn same_scan_entries(existing: &[PhotoItem], scanned: &[PhotoItem]) -> bool {
    if existing.len() != scanned.len() {
        return false;
    }
    let by_key: HashMap<String, &PhotoItem> = scanned
        .iter()
        .map(|photo| (crate::model::canonical_folder_key(&photo.key), photo))
        .collect();
    existing.iter().all(|old| {
        by_key
            .get(&crate::model::canonical_folder_key(&old.key))
            .is_some_and(|new| {
                old.filename == new.filename
                    && crate::model::canonical_folder_key(&old.folder_key)
                        == crate::model::canonical_folder_key(&new.folder_key)
                    && old.folder_name == new.folder_name
                    && old.file_size == new.file_size
                    && old.modified_secs == new.modified_secs
                    && old.format_label == new.format_label
            })
    })
}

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

/// Replaces one folder subtree in an existing full inventory after a scoped folder scan.
/// Returns `false` when no compatible full-library inventory exists yet.
pub fn replace_folder(
    cache_dir: &Path,
    scan_settings: &str,
    folder_key: &str,
    replacement: &[PhotoItem],
) -> Result<bool, String> {
    let Some(mut photos) = load(cache_dir, scan_settings) else {
        return Ok(false);
    };
    photos.retain(|photo| !crate::model::folder_key_is_within(&photo.folder_key, folder_key));
    let mut known: std::collections::HashSet<String> =
        photos.iter().map(|photo| photo.key.clone()).collect();
    photos.extend(
        replacement
            .iter()
            .filter(|photo| known.insert(photo.key.clone()))
            .cloned(),
    );
    save(cache_dir, scan_settings, &photos)?;
    Ok(true)
}

/// Loads only a complete snapshot made with the current scan settings.
pub fn load(cache_dir: &Path, scan_settings: &str) -> Option<Vec<PhotoItem>> {
    let bytes = std::fs::read(cache_dir.join(INVENTORY_FILE)).ok()?;
    let inventory: InventoryFile = serde_json::from_slice(&bytes).ok()?;
    if inventory.version != INVENTORY_VERSION || inventory.scan_settings != scan_settings {
        return None;
    }
    Some(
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
    )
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
