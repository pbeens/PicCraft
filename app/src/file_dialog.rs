//! The system's file and folder windows, always opened in front of PicCraft.
//!
//! PicCraft waits while one of these is open, so one hidden behind its window looks like a freeze.
//! Naming PicCraft's window as the owner keeps it in front.

use std::cell::RefCell;

thread_local! {
    /// Set only while PicCraft draws its window, which is when the owner's handles are valid.
    static OWNED: RefCell<Option<rfd::FileDialog>> = const { RefCell::new(None) };
}

/// Forgets the owner when the frame ends.
pub struct OwnerGuard(());

impl Drop for OwnerGuard {
    fn drop(&mut self) {
        OWNED.set(None);
    }
}

/// Makes PicCraft's window the owner of any file window opened while the guard is kept.
#[must_use]
pub fn owned_by(frame: &eframe::Frame) -> OwnerGuard {
    // On a Mac an owner turns the file window into a sheet, and it already opens in front.
    if !cfg!(target_os = "macos") {
        OWNED.set(Some(rfd::FileDialog::new().set_parent(frame)));
    }
    OwnerGuard(())
}

/// Use this, never `rfd::FileDialog::new()`, to open a file or folder window.
pub fn new() -> rfd::FileDialog {
    OWNED.with_borrow(|owned| owned.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    fn check(folder: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                check(&path, found);
            } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("file_dialog.rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                if text.contains("rfd::") { found.push(path.display().to_string()); }
            }
        }
    }

    #[test]
    fn every_file_window_has_piccraft_as_its_owner() {
        let mut found = Vec::new();
        check(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
        assert!(found.is_empty(), "use crate::file_dialog::new() in {found:?}");
    }
}
