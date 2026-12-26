//! Finds out whether a folder holds RAW files that PicCraft hasn't been asked to add.
//! It lists file names in the background and never opens a file.
use crate::model::{folder_key_is_within, normalize_folder_key};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

/// What the thumbnail header shows for RAW files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RawControl {
    /// Every RAW file is listed: the Pair RAW/JPEG checkbox.
    Pair,
    /// Some are listed, but others haven't been added, such as in a subfolder: both controls.
    PairAndScan,
    /// There are RAW files that haven't been added: a Scan for RAW button.
    Scan,
    /// Nothing to pair or scan: the checkbox, greyed out.
    Unavailable,
}

/// Enough for ordinary folders. A huge tree gives up rather than keep the disk busy.
const MOST_NAMES: usize = 20_000;

/// The folder, whether its subfolders are shown, and the folders already scanned for RAW.
type Key = (String, bool, Vec<PathBuf>);

#[derive(Default)]
pub struct RawProbe {
    key: Option<Key>,
    /// `None` while looking, or when the folder is too big or can't be read.
    pub found: Option<bool>,
    rx: Option<mpsc::Receiver<Option<bool>>>,
    cancel: Arc<AtomicBool>,
    again: bool,
}

impl RawProbe {
    /// Files may have been copied in by another program.
    pub fn look_again(&mut self) {
        self.again = true;
    }

    pub fn update(&mut self, key: Key, ctx: &egui::Context) {
        if let Some(Ok(found)) = self.rx.as_ref().map(|rx| rx.try_recv()) {
            self.found = found;
            self.rx = None;
        }
        let moved = self.key.as_ref() != Some(&key);
        if !moved && !self.again {
            return;
        }
        if moved {
            self.found = None;
        }
        self.again = false;
        self.cancel.store(true, Ordering::Release);
        self.cancel = Arc::default();
        self.key = Some(key.clone());
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let (cancel, ctx) = (Arc::clone(&self.cancel), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(has_unscanned_raw(&key, &cancel));
            ctx.request_repaint();
        });
    }
}

fn has_unscanned_raw((folder, subfolders, scanned): &Key, cancel: &AtomicBool) -> Option<bool> {
    let scanned: Vec<String> = scanned.iter().map(|p| normalize_folder_key(p)).collect();
    if scanned.iter().any(|s| folder_key_is_within(folder, s)) {
        return Some(false);
    }
    let names = walkdir::WalkDir::new(Path::new(folder))
        .max_depth(if *subfolders { usize::MAX } else { 1 })
        .sort_by_key(|e| e.file_type().is_dir());
    for (n, entry) in names.into_iter().enumerate() {
        if n >= MOST_NAMES || cancel.load(Ordering::Acquire) {
            return None;
        }
        let entry = entry.ok()?;
        if entry.file_type().is_file() && crate::scanner::is_raw_extension(entry.path()) {
            let parent = normalize_folder_key(entry.path().parent().unwrap_or(Path::new("")));
            if !scanned.iter().any(|s| folder_key_is_within(&parent, s)) {
                return Some(true);
            }
        }
    }
    Some(false)
}
