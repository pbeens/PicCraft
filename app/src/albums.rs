//! Virtual albums: named groups of photos that can span folders without copying or moving files.
//!
//! Albums are saved in one versioned, portable JSON file (`albums.json`) beside the app config.
//! Photos are referenced by their full path, the same key PicCraft uses everywhere else.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const ALBUMS_FILE_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Album {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub created_secs: i64,
    /// When photos were last added or removed, or the album was renamed. Newest first in pick lists.
    #[serde(default)]
    pub modified_secs: i64,
    /// Shown in the Inspector's "Add to Albums" panel for one-click adding.
    #[serde(default)]
    pub pinned: bool,
    /// Photo keys (full paths) in the order they were added.
    #[serde(default)]
    pub photos: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct AlbumsFile {
    version: u32,
    #[serde(default)]
    albums: Vec<Album>,
}

/// Sidebar view of an album.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlbumSummary {
    pub id: String,
    pub name: String,
    pub count: usize,
    pub pinned: bool,
    pub modified_secs: i64,
}

#[derive(Default)]
pub struct AlbumStore {
    albums: Vec<Album>,
    path: Option<PathBuf>,
    /// Bumped on every change so cached views know to refresh.
    pub generation: u64,
    dirty: bool,
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl AlbumStore {
    pub fn default_path() -> Option<PathBuf> {
        directories::ProjectDirs::from("com", "PicCraft", "PicCraft")
            .map(|dirs| dirs.config_dir().join("albums.json"))
    }

    /// Loads albums from the default location; a missing or unreadable file gives an empty store.
    pub fn load() -> Self {
        Self::load_from(Self::default_path())
    }

    pub fn load_from(path: Option<PathBuf>) -> Self {
        let albums = path
            .as_deref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|raw| serde_json::from_str::<AlbumsFile>(&raw).ok())
            .map(|f| f.albums)
            .unwrap_or_default();
        Self {
            albums,
            path,
            generation: 1,
            dirty: false,
        }
    }

    /// Whether to list the album while only `dir` is being shown: all its photos are inside
    /// `dir`, or it is still empty and was created at or after `since`.
    pub fn belongs_to(&self, id: &str, dir: &std::path::Path, since: i64) -> bool {
        self.albums.iter().any(|a| {
            a.id == id
                && if a.photos.is_empty() {
                    a.created_secs >= since
                } else {
                    a.photos.iter().all(|p| std::path::Path::new(p).starts_with(dir))
                }
        })
    }

    pub fn summaries(&self) -> Vec<AlbumSummary> {
        let mut v: Vec<AlbumSummary> = self
            .albums
            .iter()
            .map(|a| AlbumSummary {
                id: a.id.clone(),
                name: a.name.clone(),
                count: a.photos.len(),
                pinned: a.pinned,
                modified_secs: a.modified_secs.max(a.created_secs),
            })
            .collect();
        v.sort_by_key(|a| a.name.to_lowercase());
        v
    }

    /// Albums with the most recently created or changed one first (for pick lists).
    pub fn recent_summaries(&self) -> Vec<AlbumSummary> {
        let mut v = self.summaries();
        v.sort_by(|a, b| {
            b.modified_secs
                .cmp(&a.modified_secs)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        v
    }

    pub fn set_pinned(&mut self, id: &str, pinned: bool) {
        if let Some(a) = self.albums.iter_mut().find(|a| a.id == id) {
            if a.pinned != pinned {
                a.pinned = pinned;
                self.touch();
            }
        }
    }

    pub fn name_of(&self, id: &str) -> Option<&str> {
        self.albums.iter().find(|a| a.id == id).map(|a| a.name.as_str())
    }

    pub fn photo_set(&self, id: &str) -> Option<HashSet<&str>> {
        self.albums
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.photos.iter().map(|s| s.as_str()).collect())
    }

    #[cfg(test)]
    pub fn contains(&self, id: &str, photo_key: &str) -> bool {
        self.albums
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.photos.iter().any(|p| p == photo_key))
            .unwrap_or(false)
    }

    /// Trims, rejects empty or duplicate names (case-insensitive).
    pub fn validate_name(&self, name: &str, except_id: Option<&str>) -> Result<String, String> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err("Please enter an album name.".to_string());
        }
        let lower = name.to_lowercase();
        if self
            .albums
            .iter()
            .any(|a| a.name.to_lowercase() == lower && Some(a.id.as_str()) != except_id)
        {
            return Err(format!("An album named \"{}\" already exists.", name));
        }
        Ok(name)
    }

    pub fn create(&mut self, name: &str) -> Result<String, String> {
        let name = self.validate_name(name, None)?;
        let mut n = now_secs();
        let mut id = format!("album-{}", n);
        while self.albums.iter().any(|a| a.id == id) {
            n += 1;
            id = format!("album-{}", n);
        }
        self.albums.push(Album {
            id: id.clone(),
            name,
            created_secs: now_secs(),
            modified_secs: now_secs(),
            pinned: false,
            photos: Vec::new(),
        });
        self.touch();
        Ok(id)
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<(), String> {
        let name = self.validate_name(name, Some(id))?;
        let Some(a) = self.albums.iter_mut().find(|a| a.id == id) else {
            return Err("That album no longer exists.".to_string());
        };
        a.name = name;
        a.modified_secs = now_secs();
        self.touch();
        Ok(())
    }

    pub fn delete(&mut self, id: &str) -> bool {
        let before = self.albums.len();
        self.albums.retain(|a| a.id != id);
        let changed = self.albums.len() != before;
        if changed {
            self.touch();
        }
        changed
    }

    /// Adds photos that are not already in the album. Returns how many were new.
    pub fn add_photos(&mut self, id: &str, keys: &[String]) -> usize {
        let Some(a) = self.albums.iter_mut().find(|a| a.id == id) else {
            return 0;
        };
        let mut have: HashSet<String> = a.photos.iter().cloned().collect();
        let mut added = 0;
        for k in keys {
            if have.insert(k.clone()) {
                a.photos.push(k.clone());
                added += 1;
            }
        }
        if added > 0 {
            if let Some(a) = self.albums.iter_mut().find(|a| a.id == id) {
                a.modified_secs = now_secs();
            }
            self.touch();
        }
        added
    }

    /// Removes photos from one album (the files are never touched). Returns how many were removed.
    pub fn remove_photos(&mut self, id: &str, keys: &[String]) -> usize {
        let drop: HashSet<&str> = keys.iter().map(|s| s.as_str()).collect();
        let Some(a) = self.albums.iter_mut().find(|a| a.id == id) else {
            return 0;
        };
        let before = a.photos.len();
        a.photos.retain(|p| !drop.contains(p.as_str()));
        let removed = before - a.photos.len();
        if removed > 0 {
            if let Some(a) = self.albums.iter_mut().find(|a| a.id == id) {
                a.modified_secs = now_secs();
            }
            self.touch();
        }
        removed
    }

    /// Keeps album membership when a photo is moved or renamed on disk.
    pub fn retarget_photo(&mut self, old_key: &str, new_key: &str) {
        let mut changed = false;
        for a in &mut self.albums {
            for p in &mut a.photos {
                if p == old_key {
                    *p = new_key.to_string();
                    changed = true;
                }
            }
            if changed {
                let mut seen = HashSet::new();
                a.photos.retain(|p| seen.insert(p.clone()));
            }
        }
        if changed {
            self.touch();
        }
    }

    /// Drops photos from every album, for example after they were moved to the Trash.
    pub fn forget_photos(&mut self, keys: &HashSet<String>) {
        let mut changed = false;
        for a in &mut self.albums {
            let before = a.photos.len();
            a.photos.retain(|p| !keys.contains(p));
            changed |= a.photos.len() != before;
        }
        if changed {
            self.touch();
        }
    }

    fn touch(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.dirty = true;
    }

    #[cfg(test)]
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Writes the file if anything changed. Uses a temp file and rename so a crash cannot leave a
    /// half-written `albums.json`.
    pub fn save_if_dirty(&mut self) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        let Some(path) = self.path.clone() else {
            self.dirty = false;
            return Ok(());
        };
        write_albums_file(&path, &self.albums)?;
        self.dirty = false;
        Ok(())
    }
}

fn write_albums_file(path: &Path, albums: &[Album]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {}", dir.display(), e))?;
    }
    let file = AlbumsFile {
        version: ALBUMS_FILE_VERSION,
        albums: albums.to_vec(),
    };
    let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("Could not save albums: {}", e))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Could not save albums: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_albums_of_the_shown_folder_are_listed() {
        let mut store = AlbumStore::load_from(None);
        let dir = std::path::Path::new("/demo");
        let demo = store.create("Demo").unwrap();
        let mine = store.create("Mine").unwrap();
        let empty = store.create("New").unwrap();
        store.add_photos(&demo, &["/demo/a.jpg".to_string()]);
        store.add_photos(&mine, &["/demo/a.jpg".to_string(), "/home/b.jpg".to_string()]);
        assert!(store.belongs_to(&demo, dir, i64::MAX));
        assert!(!store.belongs_to(&mine, dir, 0));
        assert!(store.belongs_to(&empty, dir, 0));
        assert!(!store.belongs_to(&empty, dir, i64::MAX));
    }

    fn store() -> AlbumStore {
        AlbumStore::load_from(None)
    }

    #[test]
    fn albums_are_created_renamed_and_deleted_with_unique_names() {
        let mut s = store();
        let a = s.create("Trip").unwrap();
        assert!(s.create("trip").is_err(), "names are unique ignoring case");
        assert!(s.create("   ").is_err());
        let b = s.create("Family").unwrap();
        assert!(s.rename(&b, "Trip").is_err());
        s.rename(&b, "Family 2026").unwrap();
        let names: Vec<_> = s.summaries().into_iter().map(|x| x.name).collect();
        assert_eq!(names, vec!["Family 2026", "Trip"]);
        assert!(s.delete(&a));
        assert!(!s.delete(&a));
    }

    #[test]
    fn photos_join_once_leave_cleanly_and_follow_moves() {
        let mut s = store();
        let id = s.create("Best").unwrap();
        let keys = vec!["/a/1.jpg".to_string(), "/b/2.jpg".to_string(), "/a/1.jpg".to_string()];
        assert_eq!(s.add_photos(&id, &keys), 2, "duplicates are ignored");
        assert_eq!(s.add_photos(&id, &keys), 0);
        s.retarget_photo("/a/1.jpg", "/c/1.jpg");
        assert!(s.contains(&id, "/c/1.jpg"));
        assert!(!s.contains(&id, "/a/1.jpg"));
        assert_eq!(s.remove_photos(&id, &["/b/2.jpg".to_string()]), 1);
        let gone: HashSet<String> = ["/c/1.jpg".to_string()].into_iter().collect();
        s.forget_photos(&gone);
        assert_eq!(s.summaries()[0].count, 0);
    }

    #[test]
    fn recent_albums_list_newest_first_and_pins_round_trip() {
        let mut s = store();
        let a = s.create("Alpha").unwrap();
        let b = s.create("Beta").unwrap();
        // Force distinct times without sleeping.
        for al in s.albums.iter_mut() {
            al.modified_secs = if al.id == a { 100 } else { 50 };
            al.created_secs = 10;
        }
        let names: Vec<_> = s.recent_summaries().into_iter().map(|x| x.name).collect();
        assert_eq!(names, vec!["Alpha", "Beta"]);
        s.set_pinned(&b, true);
        let pinned: Vec<_> = s.summaries().into_iter().filter(|x| x.pinned).map(|x| x.name).collect();
        assert_eq!(pinned, vec!["Beta"]);
    }

    #[test]
    fn albums_round_trip_through_a_versioned_json_file() {
        let dir = std::env::temp_dir().join(format!("piccraft_albums_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("albums.json");
        let mut s = AlbumStore::load_from(Some(path.clone()));
        let id = s.create("Holiday").unwrap();
        s.add_photos(&id, &["/p/one.jpg".to_string(), "/p/two.jpg".to_string()]);
        assert!(s.is_dirty());
        s.save_if_dirty().unwrap();
        assert!(!s.is_dirty());
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(raw.contains("\"version\": 1"));
        let loaded = AlbumStore::load_from(Some(path));
        assert_eq!(loaded.summaries().len(), 1);
        assert!(loaded.contains(&id, "/p/two.jpg"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
