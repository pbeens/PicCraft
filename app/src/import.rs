//! Importing photos from a memory card, a camera that shows up as a drive, or any folder.
//!
//! Nothing at the source is ever changed. Every copy is written under a temporary name, read back
//! and compared with what came off the card before it gets its own name, and no file is replaced.

use crate::disk_cache::fnv1a_64;
use crate::model::{canonical_folder_key, canonical_key_is_within, local_time, normalize_folder_key, PhotoItem};
use crate::scanner::{is_raw_extension, is_supported_image};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::hash::Hasher;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

/// How the folders for new photos are named. The added words go on the last folder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderStyle {
    #[default]
    YearMonthDay,
    YearDay,
    YearMonth,
    Day,
    OneFolder,
}

impl FolderStyle {
    pub const ALL: [Self; 5] = [Self::YearMonthDay, Self::YearDay, Self::YearMonth, Self::Day, Self::OneFolder];

    pub fn label(self) -> &'static str {
        match self {
            Self::YearMonthDay => "Year / Month / Day",
            Self::YearDay => "Year / Day",
            Self::YearMonth => "Year / Month",
            Self::Day => "Day",
            Self::OneFolder => "All in one folder",
        }
    }

    /// The folder for a photo taken at `taken` (`2027-01-01 14:30`), below the chosen one.
    pub fn folder(self, taken: &str, words: &str) -> PathBuf {
        let words = words.trim();
        let named = |date: &str| if words.is_empty() { date.to_owned() } else { format!("{date} {words}") };
        if self == Self::OneFolder {
            return PathBuf::from(words);
        }
        let (Some(year), Some(month), Some(day)) = (taken.get(..4), taken.get(..7), taken.get(..10)) else {
            return PathBuf::from(named("No date"));
        };
        match self {
            Self::YearMonthDay => Path::new(year).join(month).join(named(day)),
            Self::YearDay => Path::new(year).join(named(day)),
            Self::YearMonth => Path::new(year).join(named(month)),
            Self::Day | Self::OneFolder => PathBuf::from(named(day)),
        }
    }
}

/// The choices made for the last import, kept in the settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choices {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<PathBuf>,
    #[serde(default)]
    pub folders: FolderStyle,
    #[serde(default = "yes")]
    pub raw: bool,
}

fn yes() -> bool {
    true
}

impl Default for Choices {
    fn default() -> Self {
        Self { destination: None, folders: FolderStyle::default(), raw: true }
    }
}

impl Choices {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// A memory card, or a camera that shows up as a drive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub name: String,
    /// Its `DCIM` folder, where every camera puts its photos.
    pub photos: PathBuf,
    /// Cards are opened by themselves, but a hard drive that has a `DCIM` folder is only listed.
    pub removable: bool,
}

/// The cards among these drives, given as name, folder and whether it can be taken out.
fn cards_in(drives: impl IntoIterator<Item = (String, PathBuf, bool)>) -> Vec<Card> {
    let mut cards: Vec<Card> = drives.into_iter()
        .map(|(name, root, removable)| Card { name, photos: root.join("DCIM"), removable })
        .filter(|card| card.photos.is_dir())
        .collect();
    cards.sort_by_key(|card| !card.removable);
    cards
}

/// Looks for cards. A slow drive can take a while, so not on the window's thread.
#[cfg(windows)]
pub fn find_cards() -> Vec<Card> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn SetThreadErrorMode(mode: u32, old: *mut u32) -> i32;
        fn GetVolumeInformationW(root: *const u16, name: *mut u16, name_size: u32, serial: *mut u32,
            longest: *mut u32, flags: *mut u32, system: *mut u16, system_size: u32) -> i32;
    }
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    const FAIL_CRITICAL_ERRORS: u32 = 1;
    let mut old = 0;
    // Otherwise Windows can ask for a disk when a card reader is empty.
    unsafe { SetThreadErrorMode(FAIL_CRITICAL_ERRORS, &mut old) };
    let present = unsafe { GetLogicalDrives() };
    let drives = (0..26u8).filter(|i| present & (1 << i) != 0).filter_map(|i| {
        let letter = (b'A' + i) as char;
        let root = PathBuf::from(format!("{letter}:\\"));
        let wide: Vec<u16> = root.as_os_str().encode_wide().chain([0]).collect();
        let kind = unsafe { GetDriveTypeW(wide.as_ptr()) };
        // Network drives are left out, because one that is away takes long to answer.
        if kind != REMOVABLE && kind != FIXED { return None; }
        let mut name = [0u16; 261];
        let none = std::ptr::null_mut();
        let read = unsafe {
            GetVolumeInformationW(wide.as_ptr(), name.as_mut_ptr(), name.len() as u32, none, none, none, std::ptr::null_mut(), 0)
        };
        if read == 0 { return None; }
        let end = name.iter().position(|c| *c == 0).unwrap_or(0);
        let name = String::from_utf16_lossy(&name[..end]);
        let name = match name.trim() {
            "" if kind == REMOVABLE => "Memory card",
            "" => "Drive",
            name => name,
        };
        Some((format!("{name} ({letter}:)"), root, kind == REMOVABLE))
    });
    let cards = cards_in(drives.collect::<Vec<_>>());
    unsafe { SetThreadErrorMode(old, std::ptr::null_mut()) };
    cards
}

/// Looks for cards. A slow drive can take a while, so not on the window's thread.
#[cfg(not(windows))]
pub fn find_cards() -> Vec<Card> {
    let inside = |folder: &Path| -> Vec<PathBuf> {
        fs::read_dir(folder).into_iter().flatten().flatten()
            // On a Mac, the startup disk is a link here.
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path()).collect()
    };
    let mut roots = Vec::new();
    if cfg!(target_os = "macos") {
        roots = inside(Path::new("/Volumes"));
    } else {
        for base in ["/media", "/run/media"] {
            for folder in inside(Path::new(base)) {
                // Usually /media/<user>/<card>, but some systems leave out the user.
                roots.extend(inside(&folder));
                roots.push(folder);
            }
        }
        roots.extend(inside(Path::new("/mnt")));
    }
    cards_in(roots.into_iter().map(|root| (root.file_name().unwrap_or_default().to_string_lossy().into_owned(), root, true)))
}

/// One file at the source.
#[derive(Debug, Clone)]
pub struct SourceFile {
    pub path: PathBuf,
    pub size: u64,
    modified_secs: i64,
    pub raw: bool,
    /// When it was taken, if the file says so: `2027-01-01 14:30`.
    taken: Option<String>,
    /// The same file in the library.
    pub known: Option<PathBuf>,
}

impl SourceFile {
    pub fn name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }
}

/// A photo, with the RAW files that belong to it.
#[derive(Debug, Clone)]
pub struct Shot {
    /// The RAW files are last.
    files: Vec<SourceFile>,
    /// `2027-01-01 14:30`, or empty.
    pub taken: String,
}

impl Shot {
    /// The files to copy: RAW files only if they are wanted.
    pub fn files(&self, raw: bool) -> impl Iterator<Item = &SourceFile> {
        self.files.iter().filter(move |f| raw || !f.raw)
    }

    pub fn is_known(&self, raw: bool) -> bool {
        self.files(raw).all(|f| f.known.is_some())
    }

    /// The day it was taken, or empty.
    pub fn day(&self) -> &str {
        self.taken.get(..10).unwrap_or_default()
    }

    /// `IMG_1.JPG + NEF`.
    pub fn name(&self, raw: bool) -> String {
        let mut files = self.files(raw);
        let mut name = files.next().map(SourceFile::name).unwrap_or_default();
        for file in files {
            name.push_str(" + ");
            name.push_str(&file.path.extension().unwrap_or_default().to_string_lossy().to_uppercase());
        }
        name
    }
}

/// How much of a file is compared to tell whether it is already in the library.
const HEAD: u64 = 64 * 1024;
const TAIL: u64 = 16 * 1024;

/// A number for the start and end of a file. Photos of the same size that also share it are the
/// same photo: the start holds the camera's details, and the end holds picture data.
fn fingerprint(path: &Path) -> Option<u64> {
    let mut file = fs::File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    let mut bytes = Vec::new();
    (&mut file).take(HEAD).read_to_end(&mut bytes).ok()?;
    if size > HEAD {
        file.seek(SeekFrom::Start(size.saturating_sub(TAIL).max(HEAD))).ok()?;
        file.read_to_end(&mut bytes).ok()?;
    }
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    hash.write(&bytes);
    Some(hash.finish())
}

fn same_photo(a: &Path, b: &Path) -> bool {
    let size = |p: &Path| fs::metadata(p).ok().filter(|m| m.is_file()).map(|m| m.len());
    size(a).is_some_and(|s| size(b) == Some(s)) && fingerprint(a).is_some_and(|f| fingerprint(b) == Some(f))
}

/// The photos in the library, for finding those that were imported before.
struct Library {
    by_size: HashMap<u64, Vec<PathBuf>>,
    /// Only the names that are also at the source.
    by_name: HashMap<String, Vec<PathBuf>>,
    fingerprints: Mutex<HashMap<PathBuf, Option<u64>>>,
}

fn lower_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().to_lowercase()
}

impl Library {
    fn new(photos: Vec<(u64, PathBuf)>, source: &[PathBuf]) -> Self {
        let mut by_name: HashMap<String, Vec<PathBuf>> = source.iter().map(|p| (lower_name(p), Vec::new())).collect();
        let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
        for (size, path) in photos {
            if let Some(same) = by_name.get_mut(&lower_name(&path)) { same.push(path.clone()); }
            by_size.entry(size).or_default().push(path);
        }
        Self { by_size, by_name, fingerprints: Mutex::default() }
    }

    fn fingerprint(&self, path: &Path) -> Option<u64> {
        let kept = self.fingerprints.lock().unwrap_or_else(|e| e.into_inner()).get(path).copied();
        kept.unwrap_or_else(|| {
            let made = fingerprint(path);
            self.fingerprints.lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_owned(), made);
            made
        })
    }

    fn find(&self, file: &Path, size: u64, cancel: &AtomicBool) -> Option<PathBuf> {
        let none = Vec::new();
        let same_size = self.by_size.get(&size).unwrap_or(&none);
        let same_name = self.by_name.get(&lower_name(file)).unwrap_or(&none);
        if same_size.is_empty() && same_name.is_empty() { return None; }
        let mut own = None;
        let mut own = || *own.get_or_insert_with(|| fingerprint(file));
        // The name is nearly always the same, and then the others needn't be read.
        let name = lower_name(file);
        let (first, rest): (Vec<&PathBuf>, Vec<&PathBuf>) = same_size.iter().partition(|p| lower_name(p) == name);
        for photo in first {
            if own().is_some() && self.fingerprint(photo) == own() { return Some(photo.clone()); }
        }
        // A photo that was edited has another size, but its original is kept.
        for photo in same_name {
            let originals = [Some(crate::saved_edits::kept_path(photo)), crate::saved_edits::picasa_original(photo, photo)];
            if originals.into_iter().flatten().any(|o| same_photo(&o, file)) { return Some(photo.clone()); }
        }
        for photo in rest {
            if cancel.load(Ordering::Relaxed) { return None; }
            if own().is_some() && self.fingerprint(photo) == own() { return Some(photo.clone()); }
        }
        None
    }
}

/// The photos in a folder and its subfolders, newest day first. `library` holds the size and place
/// of every photo PicCraft lists. `progress` gets how many were read, and of how many.
pub fn read_source(source: &Path, library: Vec<(u64, PathBuf)>, cancel: &AtomicBool, progress: impl Fn(usize, usize) + Sync) -> Vec<Shot> {
    let hidden = |e: &walkdir::DirEntry| {
        let name = e.file_name().to_string_lossy();
        e.depth() > 0 && (name.starts_with('.') || name.eq_ignore_ascii_case("$RECYCLE.BIN") || name.eq_ignore_ascii_case("System Volume Information"))
    };
    let paths: Vec<PathBuf> = walkdir::WalkDir::new(source).into_iter()
        .filter_entry(|e| !hidden(e))
        .take_while(|_| !cancel.load(Ordering::Relaxed))
        .flatten()
        .filter(|e| e.file_type().is_file() && (is_supported_image(e.path()) || is_raw_extension(e.path())))
        .map(walkdir::DirEntry::into_path)
        .collect();
    let library = Library::new(library, &paths);
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let found = Mutex::new(Vec::with_capacity(paths.len()));
    progress(0, paths.len());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(path) = paths.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if cancel.load(Ordering::Relaxed) { return; }
                    if let Ok(meta) = fs::metadata(path) {
                        let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
                        let file = SourceFile {
                            path: path.clone(),
                            size: meta.len(),
                            modified_secs: modified.map_or(0, |d| d.as_secs() as i64),
                            raw: is_raw_extension(path),
                            taken: crate::embedded_keywords::extract_embedded_metadata(path).date_taken.filter(|d| is_date(d)),
                            known: library.find(path, meta.len(), cancel),
                        };
                        found.lock().unwrap_or_else(|e| e.into_inner()).push(file);
                    }
                    progress(done.fetch_add(1, Ordering::Relaxed) + 1, paths.len());
                }
            });
        }
    });
    if cancel.load(Ordering::Relaxed) { return Vec::new(); }
    group(found.into_inner().unwrap_or_else(|e| e.into_inner()))
}

fn is_date(taken: &str) -> bool {
    taken.get(..10).is_some_and(|d| d.parse::<jiff::civil::Date>().is_ok())
}

/// Puts each RAW with the photo of the same name, and sorts them.
fn group(mut files: Vec<SourceFile>) -> Vec<Shot> {
    let key = |f: &SourceFile| (f.path.parent().map(Path::to_owned), f.path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase());
    // JPEGs come first, so that a RAW goes with one of those if there is a choice.
    files.sort_by_cached_key(|f| (f.raw, !matches!(f.path.extension().and_then(|e| e.to_str()), Some(e) if e.eq_ignore_ascii_case("jpg")), f.path.clone()));
    let mut shots: Vec<Vec<SourceFile>> = Vec::new();
    let mut places = HashMap::new();
    for mut file in files {
        if !file.raw {
            places.entry(key(&file)).or_insert(shots.len());
            shots.push(vec![file]);
            continue;
        }
        let Some(&i) = places.get(&key(&file)) else {
            shots.push(vec![file]);
            continue;
        };
        // The library may not list this RAW, but it can still be beside its JPEG.
        if file.known.is_none() {
            let beside = shots[i][0].known.as_ref().map(|jpeg| jpeg.with_extension(file.path.extension().unwrap_or_default()));
            file.known = beside.filter(|p| same_photo(p, &file.path));
        }
        shots[i].push(file);
    }
    let mut shots: Vec<Shot> = shots.into_iter().map(|files| {
        let taken = files.iter().find_map(|f| f.taken.clone()).or_else(|| {
            let secs = files.iter().map(|f| f.modified_secs).filter(|s| *s > 0).min()?;
            Some(local_time(secs)?.strftime("%Y-%m-%d %H:%M").to_string())
        }).unwrap_or_default();
        Shot { files, taken }
    }).collect();
    shots.sort_by(|a, b| b.day().cmp(a.day()).then_with(|| a.taken.cmp(&b.taken)).then_with(|| a.files[0].path.cmp(&b.files[0].path)));
    shots
}

/// What an import did.
#[derive(Debug, Default)]
pub struct Report {
    /// The new files, as the library lists them.
    pub copied: Vec<PhotoItem>,
    /// Photos of which at least one file was copied. A RAW and its JPEG count as one.
    pub photos: usize,
    /// Photos that were in the folder already.
    pub already: usize,
    /// Name and reason.
    pub failed: Vec<(String, String)>,
    /// Why it ended before the last photo.
    pub ended: Option<String>,
}

enum Problem {
    Stopped,
    /// Going on would fail for every photo.
    End(String),
    File(String),
}

fn cannot(what: &str, e: &std::io::Error) -> Problem {
    if e.kind() == std::io::ErrorKind::StorageFull {
        Problem::End("There is no more room on the drive. Free some space, then try again.".into())
    } else {
        Problem::File(format!("{what}: {e}"))
    }
}

/// Copies the files of each shot. `progress` gets the number of photos finished and bytes copied.
pub fn copy_shots(
    shots: &[(Vec<SourceFile>, String)],
    destination: &Path,
    style: FolderStyle,
    words: &str,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize, u64),
) -> Report {
    let mut report = Report::default();
    let mut bytes = 0;
    for (i, (files, taken)) in shots.iter().enumerate() {
        let folder = destination.join(style.folder(taken, words));
        // `join` with nothing leaves a slash at the end, and then the photos would be listed twice.
        let folder = if folder.file_name().is_some() { folder.components().collect() } else { destination.to_owned() };
        let result = copy_shot(files, &folder, cancel, &mut report, &mut |more| {
            bytes += more;
            progress(i, bytes);
        });
        match result {
            Ok(()) => {}
            Err(Problem::Stopped) => report.ended = Some("You stopped the import.".into()),
            Err(Problem::End(reason)) => report.ended = Some(reason),
            Err(Problem::File(reason)) => {
                let name = files.first().map(SourceFile::name).unwrap_or_default();
                report.failed.push((name, reason));
            }
        }
        if report.ended.is_some() { break; }
        progress(i + 1, bytes);
    }
    report
}

fn copy_shot(files: &[SourceFile], folder: &Path, cancel: &AtomicBool, report: &mut Report, progress: &mut dyn FnMut(u64)) -> Result<(), Problem> {
    if cancel.load(Ordering::Relaxed) { return Err(Problem::Stopped); }
    fs::create_dir_all(folder).map_err(|e| cannot(&format!("Could not make the folder {}", folder.display()), &e))?;
    // A RAW and its JPEG get the same number, so that they stay a pair.
    let name = |file: &SourceFile, n: usize| {
        let stem = file.path.file_stem().unwrap_or_default().to_string_lossy();
        let ext = file.path.extension().unwrap_or_default().to_string_lossy();
        folder.join(if n == 0 { format!("{stem}.{ext}") } else { format!("{stem} ({n}).{ext}") })
    };
    let taken = |path: &Path| fs::symlink_metadata(path).is_ok();
    let Some(n) = (0..10_000).find(|&n| files.iter().all(|f| {
        let target = name(f, n);
        !taken(&target) || same_photo(&f.path, &target)
    })) else {
        return Err(Problem::File("There are too many files with this name.".into()));
    };
    let mut copied = false;
    let mut failed = false;
    for file in files {
        let target = name(file, n);
        if taken(&target) {
            progress(file.size);
            continue;
        }
        match copy_file(&file.path, &target, cancel, progress) {
            Ok(()) => {
                copied = true;
                report.copied.extend(listed(&target, file.raw));
            }
            Err(Problem::File(reason)) => {
                failed = true;
                report.failed.push((file.name(), reason));
            }
            Err(end) => {
                report.photos += usize::from(copied);
                return Err(end);
            }
        }
    }
    report.photos += usize::from(copied);
    report.already += usize::from(!copied && !failed);
    Ok(())
}

/// A new file as the library lists it. A RAW that PicCraft can't open isn't listed.
fn listed(path: &Path, raw: bool) -> Option<PhotoItem> {
    if raw {
        let folder = path.parent()?;
        return crate::scanner::scan_raw_paths_with_progress(&[path.to_owned()], folder, &AtomicBool::new(false), |_, _| {}).pop();
    }
    Some(crate::scanner::scanned_photo(path.to_owned(), fs::metadata(path).ok()))
}

/// Copies a file that PicCraft made to where it belongs, checked as an import is. It never
/// replaces a file.
pub(crate) fn copy_new(from: &Path, to: &Path) -> Result<(), String> {
    copy_as("dng", from, to, &AtomicBool::new(false), &mut |_| {}).map_err(|problem| match problem {
        Problem::Stopped => "It was stopped".to_string(),
        Problem::End(reason) | Problem::File(reason) => reason,
    })
}

fn copy_file(from: &Path, to: &Path, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Result<(), Problem> {
    copy_as("import", from, to, cancel, progress)
}

/// `job` keeps two jobs that run at the same time apart.
fn copy_as(job: &str, from: &Path, to: &Path, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Result<(), Problem> {
    let folder = to.parent().unwrap_or(Path::new(""));
    let temporary = folder.join(format!(".piccraft_{job}_{}.tmp", std::process::id()));
    let result = copy_and_check(from, &temporary, cancel, progress).and_then(|()| {
        // Renaming would replace a file that appeared in the meantime.
        if fs::symlink_metadata(to).is_ok() {
            return Err(Problem::File("A file with this name has just appeared.".into()));
        }
        fs::rename(&temporary, to).map_err(|e| cannot("Could not save the copy", &e))
    });
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// Where the checksum of a copy starts; each piece goes on from the one before.
const START: u64 = 0xcbf2_9ce4_8422_2325;

fn copy_and_check(from: &Path, to: &Path, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Result<(), Problem> {
    let lost = |e: std::io::Error| {
        if from.parent().is_some_and(Path::is_dir) {
            Problem::File(format!("Could not read it: {e}"))
        } else {
            Problem::End("The card or folder is no longer there. Put it back, then import again.".into())
        }
    };
    let mut source = fs::File::open(from).map_err(lost)?;
    let meta = source.metadata().map_err(lost)?;
    let mut copy = fs::File::create(to).map_err(|e| cannot("Could not save the copy", &e))?;
    let mut buffer = vec![0; 1024 * 1024];
    let mut read_hash = START;
    let mut size = 0;
    loop {
        if cancel.load(Ordering::Relaxed) { return Err(Problem::Stopped); }
        let n = source.read(&mut buffer).map_err(lost)?;
        if n == 0 { break; }
        copy.write_all(&buffer[..n]).map_err(|e| cannot("Could not save the copy", &e))?;
        read_hash = fnv1a_64(&buffer[..n], read_hash);
        size += n as u64;
        progress(n as u64);
    }
    // The card may be erased next, so the copy has to be on the drive and not only on its way.
    copy.sync_all().map_err(|e| cannot("Could not save the copy", &e))?;
    if let Ok(time) = meta.modified() { let _ = copy.set_modified(time); }
    drop(copy);

    let mut copy = fs::File::open(to).map_err(|e| cannot("Could not check the copy", &e))?;
    let mut copy_hash = START;
    let mut checked = 0;
    loop {
        if cancel.load(Ordering::Relaxed) { return Err(Problem::Stopped); }
        let n = copy.read(&mut buffer).map_err(|e| cannot("Could not check the copy", &e))?;
        if n == 0 { break; }
        copy_hash = fnv1a_64(&buffer[..n], copy_hash);
        checked += n as u64;
    }
    if size != meta.len() || checked != size || copy_hash != read_hash {
        return Err(Problem::File("The copy was not the same as the original, so it was removed.".into()));
    }
    Ok(())
}

/// Whether `folder` is `parent` or inside it.
pub fn is_within(folder: &Path, parent: &Path) -> bool {
    let key = |p: &Path| canonical_folder_key(&normalize_folder_key(p));
    canonical_key_is_within(&key(folder), &key(parent))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("piccraft_import_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Writes a file with the time it was last changed, which stands in for the date taken.
    fn put(path: &Path, content: &[u8], when: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
        let time: jiff::civil::DateTime = when.parse().unwrap();
        let time = time.to_zoned_datetime(jiff::tz::TimeZone::system()).unwrap();
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(time.timestamp().as_second() as u64);
        fs::File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
    }

    fn read(source: &Path, library: &[&Path]) -> Vec<Shot> {
        let library = library.iter().map(|p| (fs::metadata(p).unwrap().len(), p.to_path_buf())).collect();
        read_source(source, library, &AtomicBool::new(false), |_, _| {})
    }

    fn all(shots: &[Shot]) -> Vec<(Vec<SourceFile>, String)> {
        shots.iter().map(|s| (s.files(true).cloned().collect(), s.taken.clone())).collect()
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut files: Vec<String> = walkdir::WalkDir::new(dir).into_iter().flatten().filter(|e| e.file_type().is_file())
            .map(|e| e.path().strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/")).collect();
        files.sort();
        files
    }

    #[test]
    fn folders_are_named_by_date_with_the_words_on_the_last() {
        let name = |style: FolderStyle, words| style.folder("2027-01-02 14:30", words).to_string_lossy().replace('\\', "/");
        assert_eq!(FolderStyle::ALL.map(|s| name(s, " Birthday ")), [
            "2027/2027-01/2027-01-02 Birthday", "2027/2027-01-02 Birthday", "2027/2027-01 Birthday", "2027-01-02 Birthday", "Birthday",
        ]);
        assert_eq!(name(FolderStyle::default(), ""), "2027/2027-01/2027-01-02");
        assert_eq!(name(FolderStyle::OneFolder, ""), "");
        assert_eq!(FolderStyle::YearDay.folder("", "Birthday"), Path::new("No date Birthday"));
    }

    #[test]
    fn only_drives_with_a_dcim_folder_are_cards_and_removable_ones_come_first() {
        let dir = folder("cards");
        for d in ["disk/DCIM", "card/DCIM", "usb/Music"] { fs::create_dir_all(dir.join(d)).unwrap(); }
        let drives = [("disk", false), ("usb", true), ("card", true)].map(|(n, r)| (n.to_owned(), dir.join(n), r));
        let names: Vec<String> = cards_in(drives).into_iter().map(|c| c.name).collect();
        assert_eq!(names, ["card", "disk"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn photos_are_grouped_with_their_raws_and_hidden_and_other_files_are_left_out() {
        let dir = folder("read");
        for (name, when) in [
            ("100/IMG_1.JPG", "2027-01-01T10:00:00"), ("100/IMG_1.NEF", "2027-01-01T10:00:02"), ("100/IMG_2.NEF", "2027-01-01T09:00:00"),
            ("101/IMG_1.JPG", "2027-01-03T10:00:00"), ("100/CLIP.MP4", "2027-01-01T10:00:00"), ("100/._IMG_1.JPG", "2027-01-01T10:00:00"),
            (".Trashes/IMG_9.JPG", "2027-01-01T10:00:00"),
        ] { put(&dir.join(name), name.as_bytes(), when); }
        let shots = read(&dir, &[]);
        let seen: Vec<(&str, String)> = shots.iter().map(|s| (s.day(), s.name(true))).collect();
        assert_eq!(seen, [("2027-01-03", "IMG_1.JPG".into()), ("2027-01-01", "IMG_2.NEF".into()), ("2027-01-01", "IMG_1.JPG + NEF".into())]);
        assert_eq!(shots[2].name(false), "IMG_1.JPG");
        assert_eq!(shots[1].files(false).count(), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn photos_in_the_library_are_found_when_renamed_or_edited() {
        let dir = folder("known");
        let (card, library) = (dir.join("card"), dir.join("library"));
        let when = "2027-01-01T10:00:00";
        let long = |fill: u8| vec![fill; 100_000];
        for (name, fill) in [("A.JPG", 1), ("A.NEF", 2), ("B.JPG", 3), ("C.JPG", 4), ("D.JPG", 5)] { put(&card.join(name), &long(fill), when); }
        // Renamed, with its RAW beside it, which the library doesn't list.
        put(&library.join("Beach.JPG"), &long(1), when);
        put(&library.join("Beach.NEF"), &long(2), when);
        // Edited, so only the original kept beside it is the same.
        put(&library.join("B.JPG"), b"edited", when);
        put(&crate::saved_edits::kept_path(&library.join("B.JPG")), &long(3), when);
        // The same name and size, but another photo.
        let mut other = long(4);
        *other.last_mut().unwrap() = 9;
        put(&library.join("C.JPG"), &other, when);
        let listed = ["Beach.JPG", "B.JPG", "C.JPG"].map(|n| library.join(n));
        let shots = read(&card, &listed.iter().map(PathBuf::as_path).collect::<Vec<_>>());
        let known: Vec<(String, bool)> = shots.iter().map(|s| (s.name(true), s.is_known(true))).collect();
        assert_eq!(known, [("A.JPG + NEF".into(), true), ("B.JPG".into(), true), ("C.JPG".into(), false), ("D.JPG".into(), false)]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn copies_are_exact_and_replace_nothing_and_pairs_keep_one_name() {
        let dir = folder("copy");
        let (card, to) = (dir.join("card"), dir.join("photos"));
        put(&card.join("100/IMG_1.JPG"), b"jpeg one", "2027-01-01T10:00:00");
        put(&card.join("100/IMG_1.NEF"), b"raw one", "2027-01-01T10:00:00");
        put(&card.join("101/IMG_1.JPG"), b"another", "2027-01-01T11:00:00");
        put(&card.join("100/IMG_2.JPG"), b"next day", "2027-01-02T10:00:00");
        // Only the JPEG's name is taken, but its RAW gets the number too.
        let day = "2027/2027-01/2027-01-01 Party";
        put(&to.join(day).join("IMG_1.JPG"), b"was here", "2020-01-01T10:00:00");
        let shots = all(&read(&card, &[]));
        let go = |shots: &[(Vec<SourceFile>, String)]| copy_shots(shots, &to, FolderStyle::default(), "Party", &AtomicBool::new(false), |_, _| {});
        let report = go(&shots);
        assert_eq!((report.photos, report.already, report.failed.len()), (3, 0, 0));
        assert!(report.ended.is_none());
        let expected = [
            format!("{day}/IMG_1 (1).JPG"), format!("{day}/IMG_1 (1).NEF"), format!("{day}/IMG_1 (2).JPG"), format!("{day}/IMG_1.JPG"),
            "2027/2027-01/2027-01-02 Party/IMG_2.JPG".into(),
        ];
        assert_eq!(files_in(&to), expected);
        assert_eq!(fs::read(to.join(&expected[3])).unwrap(), b"was here");
        assert_eq!(fs::read(to.join(&expected[1])).unwrap(), b"raw one");
        let time = |p: PathBuf| fs::metadata(p).unwrap().modified().unwrap();
        assert_eq!(time(to.join(&expected[0])), time(card.join("100/IMG_1.JPG")));

        // A second time, everything is there already.
        let again = go(&shots);
        assert_eq!((again.photos, again.already), (0, 3));
        assert_eq!(files_in(&to), expected);
        // Nothing on the card changed.
        assert_eq!(files_in(&card), ["100/IMG_1.JPG", "100/IMG_1.NEF", "100/IMG_2.JPG", "101/IMG_1.JPG"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stopping_keeps_the_finished_copies_and_leaves_no_half_file() {
        let dir = folder("stop");
        let (card, to) = (dir.join("card"), dir.join("photos"));
        for i in 0..4 { put(&card.join(format!("IMG_{i}.JPG")), &vec![i; 3 * 1024 * 1024], "2027-01-01T10:00:00"); }
        let shots = all(&read(&card, &[]));
        let cancel = AtomicBool::new(false);
        let report = copy_shots(&shots, &to, FolderStyle::OneFolder, "", &cancel, |done, bytes| {
            if done == 2 && bytes > 7 * 1024 * 1024 { cancel.store(true, Ordering::Relaxed); }
        });
        assert_eq!((report.photos, report.ended.is_some()), (2, true));
        assert_eq!(files_in(&to), ["IMG_0.JPG", "IMG_1.JPG"]);
        assert_eq!(report.copied[0].key, to.join("IMG_0.JPG").to_string_lossy());

        // A card that was taken out ends it, instead of failing for every photo.
        fs::remove_dir_all(&card).unwrap();
        let report = copy_shots(&shots, &to, FolderStyle::Day, "", &AtomicBool::new(false), |_, _| {});
        assert!(report.ended.is_some_and(|why| why.contains("no longer there")) && report.failed.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_choices_are_read_back_and_left_out_until_changed() {
        assert!(Choices::default().is_default());
        let choices = Choices { destination: Some("D:\\Photos".into()), folders: FolderStyle::YearDay, raw: false };
        let json = serde_json::to_string(&choices).unwrap();
        assert!(json.contains("year_day"), "{json}");
        assert_eq!(serde_json::from_str::<Choices>(&json).unwrap(), choices);
        assert_eq!(serde_json::from_str::<Choices>("{}").unwrap(), Choices::default());
    }

    /// Lists the cards in this computer.
    #[test]
    #[ignore]
    fn real_cards() {
        println!("{:#?}", find_cards());
    }
}
