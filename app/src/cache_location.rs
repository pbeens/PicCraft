//! Where the thumbnail and preview cache lives, and moving it to a new place.
//!
//! The cache is regenerable, so the choice is stored as one optional path in the settings file.
//! Moving copies every PicCraft-owned file first and only then removes the originals, so a
//! failure part-way leaves the old cache untouched.

use crate::cache_maintenance::collect_backup_files;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Folder created inside the folder the user picks, so a cache never mixes with other files.
pub const CACHE_FOLDER_NAME: &str = "PicCraft Cache";

/// The operating system's default cache folder for PicCraft.
pub fn default_cache_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("com", "PicCraft", "PicCraft")
        .map(|dirs| dirs.cache_dir().to_path_buf())
}

/// The folder the cache will really use for a folder the user picked: the pick itself if it
/// already is a cache, otherwise a `PicCraft Cache` folder inside it.
pub fn target_for_pick(picked: &Path) -> PathBuf {
    let is_cache = picked.join("library-index.json").is_file()
        || picked.file_name().map(|n| n == CACHE_FOLDER_NAME).unwrap_or(false);
    if is_cache {
        picked.to_path_buf()
    } else {
        picked.join(CACHE_FOLDER_NAME)
    }
}

fn is_inside(child: &Path, parent: &Path) -> bool {
    child.starts_with(parent)
}

/// True when `dir` is missing or holds nothing.
fn is_empty_or_missing(dir: &Path) -> bool {
    match fs::read_dir(dir) {
        Ok(mut it) => it.next().is_none(),
        Err(_) => !dir.exists(),
    }
}

/// Checks that `target` can receive the cache now in `current`. When `moving` is false the
/// target may already hold a cache to reuse; when true it must be empty.
pub fn check_target(current: Option<&Path>, target: &Path, moving: bool) -> Result<(), String> {
    if let Some(cur) = current {
        if cur == target {
            return Err("That is already the cache location.".into());
        }
        if is_inside(target, cur) || is_inside(cur, target) {
            return Err("Choose a folder that is not inside the current cache, or the other way round.".into());
        }
    }
    if moving && !is_empty_or_missing(target) {
        return Err("That folder already has files in it. Choose an empty folder.".into());
    }
    if target.exists() && !target.is_dir() {
        return Err("That path is not a folder.".into());
    }
    fs::create_dir_all(target).map_err(|e| format!("Cannot create the folder: {e}"))?;
    let probe = target.join(".piccraft-write-test");
    fs::write(&probe, b"x").map_err(|e| format!("Cannot write to that folder: {e}"))?;
    let _ = fs::remove_file(&probe);
    Ok(())
}

/// Moves every PicCraft-owned cache file from `src` to `dst`. `done` and `total` count bytes
/// for a progress bar. Returns the bytes moved.
pub fn move_cache(
    src: &Path,
    dst: &Path,
    done: &AtomicU64,
    total: &AtomicU64,
) -> Result<u64, String> {
    let files = collect_backup_files(src, true);
    total.store(files.iter().map(|f| f.2).sum(), Ordering::Release);
    done.store(0, Ordering::Release);
    let mut copied: Vec<PathBuf> = Vec::new();
    let mut moved = 0u64;
    for (rel, from, size) in &files {
        let to = dst.join(rel);
        let result = (|| -> Result<(), String> {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let n = fs::copy(from, &to).map_err(|e| e.to_string())?;
            if n != *size {
                return Err(format!("{rel}: copied {n} of {size} bytes"));
            }
            Ok(())
        })();
        if let Err(e) = result {
            let _ = fs::remove_file(&to);
            for p in &copied {
                let _ = fs::remove_file(p);
            }
            return Err(format!("Could not copy the cache: {e}. The old cache was left as it was."));
        }
        copied.push(to);
        moved += size;
        done.store(moved, Ordering::Release);
    }
    // Everything arrived: remove the originals, then any folders left empty.
    for (_, from, _) in &files {
        let _ = fs::remove_file(from);
    }
    for sub in ["thumbs", "previews"] {
        let dir = src.join(sub);
        if let Ok(entries) = fs::read_dir(&dir) {
            for e in entries.flatten() {
                let _ = fs::remove_dir(e.path());
            }
        }
        let _ = fs::remove_dir(&dir);
    }
    let _ = fs::remove_dir(src);
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("piccraft-cachemove-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn moving_copies_everything_then_removes_the_old_cache() {
        let root = scratch("move");
        let src = root.join("old");
        fs::create_dir_all(src.join("thumbs/ab")).unwrap();
        fs::create_dir_all(src.join("previews/cd")).unwrap();
        fs::write(src.join("library-index.json"), b"{}").unwrap();
        fs::write(src.join("thumbs/ab/one.jpg"), b"12345").unwrap();
        fs::write(src.join("previews/cd/two.jpg"), b"1234567").unwrap();
        let dst = root.join("new").join(CACHE_FOLDER_NAME);
        check_target(Some(&src), &dst, true).unwrap();
        let (done, total) = (AtomicU64::new(0), AtomicU64::new(0));
        let n = move_cache(&src, &dst, &done, &total).unwrap();
        assert_eq!(n, 14);
        assert_eq!(done.load(Ordering::Acquire), total.load(Ordering::Acquire));
        assert!(dst.join("thumbs/ab/one.jpg").is_file());
        assert!(dst.join("previews/cd/two.jpg").is_file());
        assert!(dst.join("library-index.json").is_file());
        assert!(!src.exists(), "the emptied old cache folder is removed");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn target_checks_refuse_bad_choices() {
        let root = scratch("check");
        let cur = root.join("cache");
        fs::create_dir_all(&cur).unwrap();
        assert!(check_target(Some(&cur), &cur, true).is_err());
        assert!(check_target(Some(&cur), &cur.join("inner"), true).is_err());
        let full = root.join("full");
        fs::create_dir_all(&full).unwrap();
        fs::write(full.join("x.txt"), b"x").unwrap();
        assert!(check_target(Some(&cur), &full, true).is_err());
        assert!(check_target(Some(&cur), &root.join("fresh"), true).is_ok());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn picking_a_folder_adds_a_cache_folder_unless_it_is_one() {
        let p = PathBuf::from("/Volumes/Big");
        assert_eq!(target_for_pick(&p), p.join(CACHE_FOLDER_NAME));
        let q = PathBuf::from("/Volumes/Big").join(CACHE_FOLDER_NAME);
        assert_eq!(target_for_pick(&q), q);
    }
}
