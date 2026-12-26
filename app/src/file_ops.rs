use crate::model::{canonical_folder_key, normalize_folder_key};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Conflict resolution policy when dragging/moving photos into a folder that already contains
/// a file with the same name. PicCraft NEVER overwrites an existing file silently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveConflictPolicy {
    /// Leave the conflicting source photo untouched in its original folder.
    Skip,
    /// Generate a unique non-conflicting filename (e.g. `IMG_001 (1).jpg`).
    RenameAutomatically,
    /// Abort the entire move batch without moving any files.
    CancelAll,
}

impl MoveConflictPolicy {
    pub fn label(self) -> &'static str {
        match self {
            MoveConflictPolicy::Skip => "Skip conflicting files",
            MoveConflictPolicy::RenameAutomatically => "Rename automatically (keep both)",
            MoveConflictPolicy::CancelAll => "Cancel entire move if any conflict exists",
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct PlannedPhotoMove {
    pub source_key: String,
    pub source_path: PathBuf,
    pub source_filename: String,
    pub dest_path: PathBuf,
    pub dest_filename: String,
    pub was_renamed: bool,
    pub conflict_skipped: bool,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct MovePlan {
    pub destination_dir: PathBuf,
    pub items: Vec<PlannedPhotoMove>,
    pub conflict_count: usize,
    pub same_folder_skipped: usize,
}

#[derive(Debug, Clone)]
pub struct CompletedPhotoMove {
    pub old_key: String,
    pub old_path: PathBuf,
    pub new_path: PathBuf,
    pub old_filename: String,
    pub new_filename: String,
}

#[derive(Debug, Clone, Default)]
pub struct MoveBatchReport {
    pub succeeded: Vec<CompletedPhotoMove>,
    pub skipped: Vec<(PathBuf, String)>,
    pub failed: Vec<(PathBuf, String)>,
}

/// Validates a user-entered single folder name for cross-platform safety (Windows, macOS, Linux).
pub fn validate_folder_name(raw: &str) -> Result<String, String> {
    validate_name(raw, "Folder name")
}

/// Checks a folder or file name typed by the user. `what` starts the message, as in "Folder name".
fn validate_name(raw: &str, what: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(format!("{what} cannot be empty."));
    }
    if trimmed == "." || trimmed == ".." {
        return Err(format!("{what} cannot be '.' or '..'."));
    }
    if trimmed.ends_with('.') {
        return Err(format!("{what} cannot end with a dot."));
    }
    for ch in trimmed.chars() {
        if ch.is_control()
            || matches!(
                ch,
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
            )
        {
            return Err(format!(
                "{what} contains an invalid character ('{}').",
                ch
            ));
        }
    }
    // Reject Windows reserved device names regardless of extension (e.g., CON, NUL.txt, COM1).
    let stem = trimmed.split('.').next().unwrap_or(trimmed).to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) {
        return Err(format!("\"{}\" is a reserved system name.", trimmed));
    }
    Ok(trimmed.to_string())
}

/// Computes and validates the exact filesystem path for a new sibling folder beside `reference_folder`.
pub fn plan_new_sibling_folder(reference_folder: &Path, name: &str) -> Result<PathBuf, String> {
    let clean = validate_folder_name(name)?;
    let parent = reference_folder
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| {
            format!(
                "Cannot create a sibling folder beside root path \"{}\".",
                reference_folder.display()
            )
        })?;
    check_new_folder_target(parent, &clean)
}

/// Computes and validates the exact filesystem path for a new child subfolder inside `parent_folder`.
pub fn plan_new_subfolder(parent_folder: &Path, name: &str) -> Result<PathBuf, String> {
    let clean = validate_folder_name(name)?;
    check_new_folder_target(parent_folder, &clean)
}

/// Computes and validates the exact filesystem path for renaming `folder` in place.
pub fn plan_rename_folder(folder: &Path, new_name: &str) -> Result<PathBuf, String> {
    let clean = validate_folder_name(new_name)?;
    if !folder.is_dir() {
        return Err(format!("Folder does not exist: {}", folder.display()));
    }
    let parent = folder
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| format!("Cannot rename root folder \"{}\".", folder.display()))?;
    let target = parent.join(&clean);
    let current_name = folder
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    if current_name == clean {
        return Err("Enter a different name to rename this folder.".to_string());
    }
    // Allow case-only rename of the same folder on Windows, but block collisions with other entries.
    let case_only_self = current_name.eq_ignore_ascii_case(&clean);
    if !case_only_self && path_collides_in_dir(parent, &clean) {
        return Err(format!(
            "A file or folder named \"{}\" already exists in {}.",
            clean,
            parent.display()
        ));
    }
    Ok(target)
}

fn check_new_folder_target(parent: &Path, clean_name: &str) -> Result<PathBuf, String> {
    if !parent.is_dir() {
        return Err(format!(
            "Parent directory does not exist: {}",
            parent.display()
        ));
    }
    if path_collides_in_dir(parent, clean_name) {
        return Err(format!(
            "A file or folder named \"{}\" already exists in {}.",
            clean_name,
            parent.display()
        ));
    }
    Ok(parent.join(clean_name))
}

fn path_collides_in_dir(parent: &Path, name: &str) -> bool {
    let direct = parent.join(name);
    if direct.exists() {
        return true;
    }
    // Case-insensitive collision guard so Windows/macOS users get an immediate clear message.
    if let Ok(entries) = fs::read_dir(parent) {
        for entry in entries.flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(name)
            {
                return true;
            }
        }
    }
    false
}

/// Creates a real directory on disk after validating parent existence, name, duplicates, and permissions.
pub fn create_disk_folder(target: &Path) -> Result<PathBuf, String> {
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| "Invalid folder path.".to_string())?;
    let clean = validate_folder_name(&name)?;
    let parent = target
        .parent()
        .ok_or_else(|| "Folder path has no parent directory.".to_string())?;
    let verified = check_new_folder_target(parent, &clean)?;

    fs::create_dir(&verified).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => format!(
            "Permission denied creating folder \"{}\" in {}.",
            clean,
            parent.display()
        ),
        std::io::ErrorKind::AlreadyExists => {
            format!("Folder \"{}\" already exists.", verified.display())
        }
        _ => format!("Failed to create folder \"{}\": {}", verified.display(), e),
    })?;
    Ok(verified)
}

/// Renames a real directory on disk safely, handling permission and collision errors clearly.
pub fn rename_disk_folder(source: &Path, new_name: &str) -> Result<PathBuf, String> {
    let target = plan_rename_folder(source, new_name)?;
    fs::rename(source, &target).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => format!(
            "Permission denied renaming \"{}\" to \"{}\".",
            source.display(),
            target.display()
        ),
        std::io::ErrorKind::AlreadyExists => {
            format!("Target \"{}\" already exists.", target.display())
        }
        _ => format!("Failed to rename folder: {}", e),
    })?;
    Ok(target)
}

/// Generates a non-conflicting filename in `dest_dir` (`stem (1).ext`, `stem (2).ext`, ...)
/// avoiding both existing files on disk and filenames already reserved in `reserved_lower`.
fn allocate_unique_filename(
    dest_dir: &Path,
    original_filename: &str,
    reserved_lower: &HashSet<String>,
) -> String {
    let p = Path::new(original_filename);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| original_filename.to_string());
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();

    for idx in 1..=10_000usize {
        let candidate = format!("{} ({}){}", stem, idx, ext);
        let lower = candidate.to_lowercase();
        if !reserved_lower.contains(&lower) && !dest_dir.join(&candidate).exists() {
            return candidate;
        }
    }
    format!(
        "{} ({}){}",
        stem,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(99999),
        ext
    )
}

/// Phase 1 of the transactional move workflow: validates all sources and destination, resolves
/// duplicate filename conflicts according to `policy`, and returns a complete plan before any
/// filesystem mutation occurs.
pub fn plan_photo_moves(
    sources: &[(String, PathBuf)],
    destination_dir: &Path,
    policy: MoveConflictPolicy,
) -> Result<MovePlan, String> {
    if !destination_dir.is_dir() {
        return Err(format!(
            "Destination folder does not exist: {}",
            destination_dir.display()
        ));
    }
    let dest_canon = canonical_folder_key(&normalize_folder_key(destination_dir));

    // Seed case-insensitive set of filenames already present in destination_dir.
    let mut occupied_lower: HashSet<String> = HashSet::new();
    if let Ok(entries) = fs::read_dir(destination_dir) {
        for entry in entries.flatten() {
            occupied_lower.insert(entry.file_name().to_string_lossy().to_lowercase());
        }
    }

    let mut items = Vec::with_capacity(sources.len());
    let mut conflict_count = 0usize;
    let mut same_folder_skipped = 0usize;

    for (key, src_path) in sources {
        let Some(src_parent) = src_path.parent() else {
            return Err(format!("Invalid source file path: {}", src_path.display()));
        };
        let src_canon = canonical_folder_key(&normalize_folder_key(src_parent));
        if src_canon == dest_canon {
            same_folder_skipped += 1;
            continue;
        }
        let fname = src_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .ok_or_else(|| format!("Source path has no filename: {}", src_path.display()))?;
        let lower = fname.to_lowercase();
        let has_conflict = occupied_lower.contains(&lower) || destination_dir.join(&fname).exists();

        if has_conflict {
            conflict_count += 1;
            match policy {
                MoveConflictPolicy::CancelAll => {
                    return Err(format!(
                        "Move cancelled: \"{}\" already exists in {}.",
                        fname,
                        destination_dir.display()
                    ));
                }
                MoveConflictPolicy::Skip => {
                    items.push(PlannedPhotoMove {
                        source_key: key.clone(),
                        source_path: src_path.clone(),
                        source_filename: fname.clone(),
                        dest_path: destination_dir.join(&fname),
                        dest_filename: fname,
                        was_renamed: false,
                        conflict_skipped: true,
                    });
                }
                MoveConflictPolicy::RenameAutomatically => {
                    let unique = allocate_unique_filename(destination_dir, &fname, &occupied_lower);
                    occupied_lower.insert(unique.to_lowercase());
                    items.push(PlannedPhotoMove {
                        source_key: key.clone(),
                        source_path: src_path.clone(),
                        source_filename: fname,
                        dest_path: destination_dir.join(&unique),
                        dest_filename: unique,
                        was_renamed: true,
                        conflict_skipped: false,
                    });
                }
            }
        } else {
            occupied_lower.insert(lower);
            items.push(PlannedPhotoMove {
                source_key: key.clone(),
                source_path: src_path.clone(),
                source_filename: fname.clone(),
                dest_path: destination_dir.join(&fname),
                dest_filename: fname,
                was_renamed: false,
                conflict_skipped: false,
            });
        }
    }

    Ok(MovePlan {
        destination_dir: destination_dir.to_path_buf(),
        items,
        conflict_count,
        same_folder_skipped,
    })
}

/// The end of a RAW's name that stays when its pair is renamed: its extension, with the `_dng`
/// that some people add before it when the JPEG does not have that too.
fn raw_ending(raw: &str, jpeg: &str) -> String {
    let stem_len = |name: &str| name.rfind('.').unwrap_or(name.len());
    let marked = |stem: &str| stem.to_lowercase().ends_with("_dng");
    let mut cut = stem_len(raw);
    if marked(&raw[..cut]) && !marked(&jpeg[..stem_len(jpeg)]) {
        cut -= "_dng".len();
    }
    raw[cut..].to_string()
}

/// Makes both files of each RAW/JPEG pair, given as (JPEG, RAW) keys, meet the same fate in a move:
/// if one is skipped, so is the other, and if one needs a new name, both get the same one.
/// Otherwise the two would part, and could each pair up with a stranger in the new folder.
pub fn keep_pairs_together(plan: &mut MovePlan, pairs: &[(String, String)]) {
    if pairs.is_empty() || plan.conflict_count == 0 {
        return;
    }
    let position: HashMap<String, usize> =
        plan.items.iter().enumerate().map(|(i, it)| (it.source_key.clone(), i)).collect();
    let mut planned: HashSet<String> =
        plan.items.iter().map(|it| it.dest_filename.to_lowercase()).collect();
    for (jpeg, raw) in pairs {
        let (Some(&j), Some(&r)) = (position.get(jpeg), position.get(raw)) else {
            continue;
        };
        if plan.items[j].conflict_skipped || plan.items[r].conflict_skipped {
            plan.items[j].conflict_skipped = true;
            plan.items[r].conflict_skipped = true;
        } else if plan.items[j].was_renamed || plan.items[r].was_renamed {
            let jpeg_name = plan.items[j].source_filename.clone();
            let (stem, jpeg_ending) = jpeg_name.split_at(jpeg_name.rfind('.').unwrap_or(jpeg_name.len()));
            let raw_ending = raw_ending(&plan.items[r].source_filename, &jpeg_name);
            let free = (1..=10_000usize)
                .map(|n| [jpeg_ending, &raw_ending].map(|ending| format!("{stem} ({n}){ending}")))
                .find(|names| {
                    names.iter().all(|name| {
                        !planned.contains(&name.to_lowercase()) && !plan.destination_dir.join(name).exists()
                    })
                });
            for (i, name) in [j, r].into_iter().zip(free.into_iter().flatten()) {
                planned.insert(name.to_lowercase());
                let item = &mut plan.items[i];
                item.dest_path = plan.destination_dir.join(&name);
                item.dest_filename = name;
                item.was_renamed = true;
            }
        }
    }
}

/// Adds the RAW of each RAW/JPEG pair to a rename, under the new name of its JPEG, so that the two
/// stay a pair. `raws` holds the RAWs by the key of their JPEG.
pub fn rename_raws_too(
    items: &mut Vec<PlannedPhotoMove>,
    raws: &HashMap<String, (String, PathBuf)>,
    names_in_use: &FolderNames,
) -> Result<(), String> {
    for i in 0..items.len() {
        let jpeg = &items[i];
        let Some((key, path)) = raws.get(&jpeg.source_key) else {
            continue;
        };
        let (Some(folder), Some(old_name)) = (path.parent(), path.file_name()) else {
            return Err(format!("Cannot rename {}.", path.display()));
        };
        let old_name = old_name.to_string_lossy().to_string();
        let stem = &jpeg.dest_filename[..jpeg.dest_filename.rfind('.').unwrap_or(jpeg.dest_filename.len())];
        let new_name = format!("{stem}{}", raw_ending(&old_name, &jpeg.source_filename));
        if new_name.to_lowercase() != old_name.to_lowercase() && names_in_use.contains(folder, &new_name) {
            return Err(format!("\"{new_name}\" already exists in this folder. Choose another name."));
        }
        items.push(PlannedPhotoMove {
            source_key: key.clone(),
            source_path: path.clone(),
            dest_path: folder.join(&new_name),
            was_renamed: new_name != old_name,
            source_filename: old_name,
            dest_filename: new_name,
            conflict_skipped: false,
        });
    }
    Ok(())
}

/// The lowercased names of everything in a set of folders, for spotting names already in use.
#[derive(Debug, Clone, Default)]
pub struct FolderNames(HashMap<PathBuf, HashSet<String>>);

impl FolderNames {
    /// Lists the folders that contain `files`.
    pub fn read<'a>(files: impl Iterator<Item = &'a Path>) -> Self {
        let mut folders = HashMap::new();
        for folder in files.filter_map(Path::parent) {
            folders.entry(folder.to_path_buf()).or_insert_with(|| {
                fs::read_dir(folder)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().to_lowercase())
                    .collect()
            });
        }
        Self(folders)
    }

    fn contains(&self, folder: &Path, name: &str) -> bool {
        self.0.get(folder).is_some_and(|names| names.contains(&name.to_lowercase()))
    }
}

/// Plans new names for `photos` in the folders they are in, keeping each extension. One photo gets
/// `name` itself; several get `name 001`, `name 002` and so on, in the order given. Fails if a name
/// is already in use, so no file is ever replaced.
pub fn plan_photo_renames(
    photos: &[(String, PathBuf)],
    name: &str,
    names_in_use: &FolderNames,
) -> Result<Vec<PlannedPhotoMove>, String> {
    let digits = photos.len().to_string().len().max(3);
    let mut items = Vec::with_capacity(photos.len());
    for (i, (key, path)) in photos.iter().enumerate() {
        let (Some(folder), Some(old_name)) = (path.parent(), path.file_name()) else {
            return Err(format!("Cannot rename {}.", path.display()));
        };
        let old_name = old_name.to_string_lossy().to_string();
        let extension = path
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        // Accept a name typed with its extension.
        let mut stem = name.trim();
        if let Some(cut) = stem.len().checked_sub(extension.len()) {
            if cut > 0 && stem.is_char_boundary(cut) && stem[cut..].eq_ignore_ascii_case(&extension) {
                stem = &stem[..cut];
            }
        }
        let stem = validate_name(stem, "The name")?;
        let new_name = if photos.len() == 1 {
            format!("{stem}{extension}")
        } else {
            format!("{stem} {:0digits$}{extension}", i + 1)
        };
        // Changing only capital letters is not a clash: the name belongs to this same photo.
        let own_name = new_name.to_lowercase() == old_name.to_lowercase();
        if !own_name && names_in_use.contains(folder, &new_name) {
            return Err(format!("\"{new_name}\" already exists in this folder. Choose another name."));
        }
        items.push(PlannedPhotoMove {
            source_key: key.clone(),
            source_path: path.clone(),
            dest_path: folder.join(&new_name),
            was_renamed: new_name != old_name,
            source_filename: old_name,
            dest_filename: new_name,
            conflict_skipped: false,
        });
    }
    if items.iter().all(|it| !it.was_renamed) {
        return Err("Enter a different name.".to_string());
    }
    Ok(items)
}

/// Whether `dst` is `src` itself with different capital letters, on a drive that ignores case.
fn is_case_only_rename(src: &Path, dst: &Path) -> bool {
    let lower = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
    src != dst
        && src.parent() == dst.parent()
        && lower(src) == lower(dst)
        && matches!((fs::canonicalize(src), fs::canonicalize(dst)), (Ok(a), Ok(b)) if a == b)
}

/// Moves a single file on disk without ever overwriting `dst`, preserving file contents and
/// modification timestamp (using atomic `fs::rename` on same volume, or verified copy + mtime
/// preservation + atomic rename + verified source removal across volumes).
pub fn move_file_preserving_timestamps(src: &Path, dst: &Path) -> Result<(), String> {
    if !src.is_file() {
        return Err(format!("Source file not found: {}", src.display()));
    }
    if dst.exists() && !is_case_only_rename(src, dst) {
        return Err(format!(
            "Refusing to overwrite existing destination file: {}",
            dst.display()
        ));
    }
    let src_meta = fs::metadata(src)
        .map_err(|e| format!("Could not read metadata for {}: {}", src.display(), e))?;
    let expected_len = src_meta.len();
    let orig_mtime = src_meta.modified().ok();

    // Fast atomic same-filesystem move (preserves contents & timestamps automatically).
    match fs::rename(src, dst) {
        Ok(()) => return Ok(()),
        Err(rename_err) => {
            // Only fall back to cross-volume copy+verify if destination parent is writable.
            let Some(dst_parent) = dst.parent() else {
                return Err(format!("Invalid destination path: {}", dst.display()));
            };
            let tmp_name = format!(
                ".piccraft_move_{}_{}.tmp",
                std::process::id(),
                dst.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "file".to_string())
            );
            let tmp_path = dst_parent.join(tmp_name);
            let copied = match fs::copy(src, &tmp_path) {
                Ok(n) => n,
                Err(_) => {
                    let _ = fs::remove_file(&tmp_path);
                    return Err(format!(
                        "Could not move {} to {}: {}",
                        src.display(),
                        dst.display(),
                        rename_err
                    ));
                }
            };
            if copied != expected_len {
                let _ = fs::remove_file(&tmp_path);
                return Err(format!(
                    "Copied size mismatch for {} (expected {} bytes, wrote {}). Source untouched.",
                    src.display(),
                    expected_len,
                    copied
                ));
            }
            if let Some(mtime) = orig_mtime {
                if let Ok(f) = fs::OpenOptions::new().write(true).open(&tmp_path) {
                    let _ = f.set_modified(mtime);
                }
            }
            if dst.exists() {
                let _ = fs::remove_file(&tmp_path);
                return Err(format!(
                    "Destination appeared concurrently; refusing to overwrite {}",
                    dst.display()
                ));
            }
            if let Err(e) = fs::rename(&tmp_path, dst) {
                let _ = fs::remove_file(&tmp_path);
                return Err(format!(
                    "Failed to finalize move to {}: {}",
                    dst.display(),
                    e
                ));
            }
            // Verify destination size before deleting source!
            let dst_len = fs::metadata(dst).map(|m| m.len()).unwrap_or(0);
            if dst_len != expected_len {
                let _ = fs::remove_file(dst);
                return Err(format!(
                    "Destination verification failed for {}; source preserved.",
                    dst.display()
                ));
            }
            if let Err(e) = fs::remove_file(src) {
                // Destination succeeded, but source could not be removed — roll back destination so
                // we never leave mysterious duplicates without reporting cleanly.
                let _ = fs::remove_file(dst);
                return Err(format!(
                    "Could not remove source file {} after copy (rolled back cleanly): {}",
                    src.display(),
                    e
                ));
            }
        }
    }
    Ok(())
}

/// Takes a moved photo's `.xmp` files along: `photo.jpg.xmp`, and `photo.xmp` when it belongs to
/// this photo. A `photo.xmp` that a file left behind also uses is copied instead. Nothing
/// is ever replaced. An edited photo's original in `.PicCraft` goes along too. Returns what could
/// not be taken.
fn move_sidecars(old: &Path, new: &Path) -> Vec<(PathBuf, String)> {
    let mut problems = crate::saved_edits::move_along(old, new);
    use crate::file_meta::{
        bare_sidecar_for, full_name_xmp, has_raw_sibling, named_type, shares_sidecar,
    };

    let full = full_name_xmp(old);
    if full.is_file() {
        let target = full_name_xmp(new);
        if let Err(reason) = place_sidecar(&full, &target, false) {
            problems.push((full, format!("The photo moved without its .xmp file: {reason}")));
        }
    }

    let usual_old = old.with_extension("xmp");
    let owned = bare_sidecar_for(old);
    // An unmarked `photo.xmp` beside a RAW of the same name is taken to be both files'.
    let with_raw = owned.is_none()
        && usual_old.is_file()
        && has_raw_sibling(old)
        && named_type(&usual_old).is_none();
    if let Some(bare) = owned.or_else(|| with_raw.then_some(usual_old)) {
        let shared = with_raw || shares_sidecar(old, &bare, &[]);
        let usual = new.with_extension("xmp");
        let target = if usual.exists() {
            if same_contents(&bare, &usual) { usual } else { full_name_xmp(new) }
        } else if named_type(&bare).is_some() || !has_raw_sibling(new) {
            usual
        } else {
            // Beside a RAW, an unmarked `photo.xmp` would be taken for the RAW's.
            full_name_xmp(new)
        };
        if let Err(reason) = place_sidecar(&bare, &target, shared) {
            problems.push((bare, format!("The photo moved without its .xmp file: {reason}")));
        }
    }
    problems
}

fn place_sidecar(from: &Path, to: &Path, keep: bool) -> Result<(), String> {
    if from == to {
        return Ok(());
    }
    // Already there, as when undoing the move of a photo whose sidecar was copied.
    if !is_case_only_rename(from, to) && same_contents(from, to) {
        if keep {
            return Ok(());
        }
        return fs::remove_file(from).map_err(|e| e.to_string());
    }
    if !keep {
        return move_file_preserving_timestamps(from, to);
    }
    if to.exists() {
        return Err(format!("{} already exists", to.display()));
    }
    fs::copy(from, to).map(|_| ()).map_err(|e| e.to_string())
}

fn same_contents(a: &Path, b: &Path) -> bool {
    matches!((fs::read(a), fs::read(b)), (Ok(a), Ok(b)) if a == b)
}

/// Phase 2 of the transactional move workflow: executes each planned file move in order,
/// reporting every succeeded, skipped, and failed file cleanly.
pub fn execute_photo_move_batch(plan: &MovePlan) -> MoveBatchReport {
    let mut report = MoveBatchReport::default();
    for item in &plan.items {
        if item.conflict_skipped {
            report.skipped.push((
                item.source_path.clone(),
                format!("Skipped (\"{}\" already exists)", item.source_filename),
            ));
            continue;
        }
        match move_file_preserving_timestamps(&item.source_path, &item.dest_path) {
            Ok(()) => {
                report.failed.extend(move_sidecars(&item.source_path, &item.dest_path));
                report.succeeded.push(CompletedPhotoMove {
                    old_key: item.source_key.clone(),
                    old_path: item.source_path.clone(),
                    new_path: item.dest_path.clone(),
                    old_filename: item.source_filename.clone(),
                    new_filename: item.dest_filename.clone(),
                });
            }
            Err(err) => {
                report.failed.push((item.source_path.clone(), err));
            }
        }
    }
    report
}

/// Reverses the most recent completed move batch safely (never overwriting newly created files).
pub fn undo_photo_move_batch(moves: &[CompletedPhotoMove]) -> MoveBatchReport {
    let mut report = MoveBatchReport::default();
    for mv in moves.iter().rev() {
        if let Some(orig_parent) = mv.old_path.parent() {
            if !orig_parent.is_dir() {
                if let Err(e) = fs::create_dir_all(orig_parent) {
                    report.failed.push((
                        mv.new_path.clone(),
                        format!(
                            "Could not restore original folder {}: {}",
                            orig_parent.display(),
                            e
                        ),
                    ));
                    continue;
                }
            }
        }
        match move_file_preserving_timestamps(&mv.new_path, &mv.old_path) {
            Ok(()) => {
                report.failed.extend(move_sidecars(&mv.new_path, &mv.old_path));
                report.succeeded.push(CompletedPhotoMove {
                    old_key: mv.new_path.to_string_lossy().to_string(),
                    old_path: mv.new_path.clone(),
                    new_path: mv.old_path.clone(),
                    old_filename: mv.new_filename.clone(),
                    new_filename: mv.old_filename.clone(),
                });
            }
            Err(err) => {
                report.failed.push((mv.new_path.clone(), err));
            }
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidecars_go_with_their_photo_and_a_shared_one_is_copied() {
        let dir = temp_dir("xmp");
        let other = dir.join("other");
        fs::create_dir_all(&other).unwrap();
        for name in ["a.jpg", "a.jpg.xmp", "a.png", "a.xmp"] {
            fs::write(dir.join(name), name).unwrap();
        }
        // a.png also reads a.xmp, so moving a.jpg leaves it a copy.
        fs::rename(dir.join("a.jpg"), other.join("b.jpg")).unwrap();
        assert!(move_sidecars(&dir.join("a.jpg"), &other.join("b.jpg")).is_empty());
        assert!(other.join("b.jpg.xmp").is_file() && !dir.join("a.jpg.xmp").exists());
        assert!(other.join("b.xmp").is_file() && dir.join("a.xmp").is_file(), "copied");

        // Undone: nothing is left behind or doubled.
        fs::rename(other.join("b.jpg"), dir.join("a.jpg")).unwrap();
        assert!(move_sidecars(&other.join("b.jpg"), &dir.join("a.jpg")).is_empty());
        assert!(dir.join("a.jpg.xmp").is_file() && dir.join("a.xmp").is_file());
        assert!(!other.join("b.xmp").exists() && !other.join("b.jpg.xmp").exists());

        // Someone else's b.xmp is never replaced.
        fs::write(other.join("b.xmp"), "theirs").unwrap();
        fs::remove_file(dir.join("a.jpg.xmp")).unwrap();
        fs::rename(dir.join("a.png"), other.join("b.png")).unwrap();
        assert!(move_sidecars(&dir.join("a.png"), &other.join("b.png")).is_empty());
        assert_eq!(fs::read_to_string(other.join("b.xmp")).unwrap(), "theirs");
        assert!(other.join("b.png.xmp").is_file());

        // A RAW's and a JPEG's: the JPEG gets a copy, and undoing removes it again.
        for name in ["r.jpg", "r.nef", "r.xmp"] {
            fs::write(dir.join(name), "r").unwrap();
        }
        fs::rename(dir.join("r.jpg"), other.join("r.jpg")).unwrap();
        assert!(move_sidecars(&dir.join("r.jpg"), &other.join("r.jpg")).is_empty());
        assert!(dir.join("r.xmp").is_file() && other.join("r.xmp").is_file());
        fs::rename(other.join("r.jpg"), dir.join("r.jpg")).unwrap();
        assert!(move_sidecars(&other.join("r.jpg"), &dir.join("r.jpg")).is_empty());
        assert!(!other.join("r.xmp").exists() && !dir.join("r.jpg.xmp").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn renaming_photos_keeps_extensions_numbers_batches_and_never_replaces_a_file() {
        let dir = temp_dir("rename");
        let other = dir.join("other");
        fs::create_dir_all(&other).unwrap();
        let photo = |path: PathBuf, bytes: &[u8]| {
            fs::write(&path, bytes).unwrap();
            (path.to_string_lossy().to_string(), path)
        };
        let a = photo(dir.join("a.JPG"), b"a");
        let b = photo(other.join("b.png"), b"b");
        photo(dir.join("Taken.jpg"), b"taken");
        let both = [a.clone(), b.clone()];
        let in_use = FolderNames::read(both.iter().map(|(_, p)| p.as_path()));
        let names = |photos: &[(String, PathBuf)], name: &str| {
            plan_photo_renames(photos, name, &in_use)
                .map(|items| items.into_iter().map(|i| i.dest_filename).collect::<Vec<_>>())
        };
        let one = std::slice::from_ref(&a);

        assert_eq!(names(one, " Lake ").unwrap(), ["Lake.JPG"]);
        assert_eq!(names(one, "Lake.jpg").unwrap(), ["Lake.JPG"]);
        assert_eq!(names(one, "v1.2").unwrap(), ["v1.2.JPG"]);
        assert_eq!(names(one, "A").unwrap(), ["A.JPG"]);
        assert_eq!(names(&both, "Trip").unwrap(), ["Trip 001.JPG", "Trip 002.png"]);
        for bad in ["a", "", "  ", "x/y", "what?", "CON", "TAKEN"] {
            assert!(names(one, bad).is_err(), "{bad:?} must be refused");
        }

        let run = |photos: &[(String, PathBuf)], name: &str| {
            let items = plan_photo_renames(photos, name, &in_use).unwrap();
            execute_photo_move_batch(&MovePlan {
                destination_dir: dir.clone(),
                items,
                conflict_count: 0,
                same_folder_skipped: 0,
            })
        };
        // Changing only the capitals works, and so does undoing it.
        let report = run(one, "A");
        assert_eq!(report.succeeded.len(), 1, "{:?}", report.failed);
        let on_disk = || -> Vec<String> {
            let mut v: Vec<String> = fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
                .collect();
            v.sort();
            v
        };
        assert_eq!(on_disk(), ["A.JPG", "Taken.jpg", "other"]);
        assert!(undo_photo_move_batch(&report.succeeded).failed.is_empty());
        assert_eq!(on_disk(), ["Taken.jpg", "a.JPG", "other"]);

        // A file that appeared after the window opened is not replaced either.
        fs::write(dir.join("Late.JPG"), b"late").unwrap();
        let report = run(one, "Late");
        assert_eq!(report.failed.len(), 1);
        assert_eq!(fs::read(dir.join("Late.JPG")).unwrap(), b"late");
        assert_eq!(fs::read(&a.1).unwrap(), b"a");
        let _ = fs::remove_dir_all(&dir);
    }

    /// A new name for one file of a pair must be free for both, or they would part.
    #[test]
    fn a_pair_keeps_one_name_when_moved_or_renamed() {
        let dir = temp_dir("pair_names");
        let dest = dir.join("dest");
        fs::create_dir_all(&dest).unwrap();
        let file = |path: PathBuf| {
            fs::write(&path, b"x").unwrap();
            (path.to_string_lossy().to_string(), path)
        };
        for taken in ["a.jpg", "a (1).NEF", "b.dng"] {
            file(dest.join(taken));
        }
        let sources = ["a.JPG", "a.NEF", "b.jpg", "b_dng.dng", "c.jpg", "c.NEF"].map(|n| file(dir.join(n)));
        let key = |i: usize| sources[i].0.clone();
        let pairs = [(key(0), key(1)), (key(2), key(3)), (key(4), key(5))];
        let names = |policy| {
            let mut plan = plan_photo_moves(&sources, &dest, policy).unwrap();
            keep_pairs_together(&mut plan, &pairs);
            plan.items.iter().filter(|i| !i.conflict_skipped).map(|i| {
                assert_eq!(i.dest_path, dest.join(&i.dest_filename));
                i.dest_filename.clone()
            }).collect::<Vec<_>>()
        };
        assert_eq!(
            names(MoveConflictPolicy::RenameAutomatically),
            ["a (2).JPG", "a (2).NEF", "b.jpg", "b_dng.dng", "c.jpg", "c.NEF"]
        );
        assert_eq!(names(MoveConflictPolicy::Skip), ["b.jpg", "b_dng.dng", "c.jpg", "c.NEF"]);

        file(dir.join("Taken.NEF"));
        let in_use = FolderNames::read(sources.iter().map(|(_, p)| p.as_path()));
        let raws = HashMap::from([(key(0), sources[1].clone()), (key(2), sources[3].clone())]);
        let rename = |photos: &[(String, PathBuf)], name: &str| {
            let mut items = plan_photo_renames(photos, name, &in_use)?;
            rename_raws_too(&mut items, &raws, &in_use)?;
            Ok::<_, String>(items.into_iter().map(|i| i.dest_filename).collect::<Vec<_>>())
        };
        assert_eq!(
            rename(&[sources[0].clone(), sources[2].clone()], "Lake").unwrap(),
            ["Lake 001.JPG", "Lake 002.jpg", "Lake 001.NEF", "Lake 002_dng.dng"]
        );
        assert_eq!(rename(&sources[..1], "A").unwrap(), ["A.JPG", "A.NEF"]);
        assert!(rename(&sources[..1], "Taken").is_err(), "the RAW's new name is in use");
        let _ = fs::remove_dir_all(dir);
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "piccraft_file_ops_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn validates_folder_names_and_creates_sibling_subfolder_and_renames() {
        assert!(validate_folder_name("").is_err());
        assert!(validate_folder_name("   ").is_err());
        assert!(validate_folder_name(".").is_err());
        assert!(validate_folder_name("..").is_err());
        assert!(validate_folder_name("bad/name").is_err());
        assert!(validate_folder_name("bad\\name").is_err());
        assert!(validate_folder_name("bad:name").is_err());
        assert!(validate_folder_name("bad*name").is_err());
        assert!(validate_folder_name("trailing.").is_err());
        assert!(validate_folder_name("CON").is_err());
        assert!(validate_folder_name("nul.txt").is_err());
        assert_eq!(validate_folder_name("  Summer 2026  ").unwrap(), "Summer 2026");

        let root = temp_dir("folders");
        let base = root.join("Trips");
        fs::create_dir_all(&base).unwrap();

        // Sibling ("New Folder")
        let sib_plan = plan_new_sibling_folder(&base, "Family").unwrap();
        assert_eq!(sib_plan, root.join("Family"));
        let created_sib = create_disk_folder(&sib_plan).unwrap();
        assert!(created_sib.is_dir());

        // Duplicate rejection (case-insensitive)
        assert!(plan_new_sibling_folder(&base, "family").is_err());

        // Subfolder ("New Subfolder")
        let sub_plan = plan_new_subfolder(&base, "Niagara").unwrap();
        assert_eq!(sub_plan, base.join("Niagara"));
        let created_sub = create_disk_folder(&sub_plan).unwrap();
        assert!(created_sub.is_dir());
        assert!(plan_new_subfolder(&base, "Niagara").is_err());

        // Rename folder
        let renamed = rename_disk_folder(&created_sub, "Niagara Falls").unwrap();
        assert!(renamed.is_dir());
        assert!(!created_sub.exists());
        assert_eq!(renamed, base.join("Niagara Falls"));

        // Invalid parent / permission failure surface clean error
        let missing_parent = root.join("does_not_exist");
        assert!(plan_new_subfolder(&missing_parent, "Child").is_err());
        // Attempting to create a folder inside a regular file fails cleanly with an OS error.
        let blocker_file = root.join("not_a_dir.txt");
        fs::write(&blocker_file, b"hello").unwrap();
        assert!(plan_new_subfolder(&blocker_file, "Child").is_err());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn move_batch_handles_conflicts_partial_failure_cancellation_and_undo() {
        let root = temp_dir("moves");
        let src_dir = root.join("Source");
        let dst_dir = root.join("Dest");
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();

        let p1 = src_dir.join("a.jpg");
        let p2 = src_dir.join("dup.jpg");
        let p_missing = src_dir.join("missing.jpg");
        let existing_dup = dst_dir.join("dup.jpg");
        fs::write(&p1, b"photo-a-bytes").unwrap();
        fs::write(&p2, b"photo-dup-source").unwrap();
        fs::write(&existing_dup, b"existing-dest-bytes").unwrap();

        // 1. CancelAll aborts before moving anything.
        let sources = vec![
            (p1.to_string_lossy().to_string(), p1.clone()),
            (p2.to_string_lossy().to_string(), p2.clone()),
        ];
        assert!(plan_photo_moves(&sources, &dst_dir, MoveConflictPolicy::CancelAll).is_err());
        assert!(p1.is_file() && p2.is_file());

        // 2. Skip policy skips dup.jpg and never overwrites existing destination.
        let skip_plan = plan_photo_moves(&sources, &dst_dir, MoveConflictPolicy::Skip).unwrap();
        assert_eq!(skip_plan.conflict_count, 1);
        let skip_rep = execute_photo_move_batch(&skip_plan);
        assert_eq!(skip_rep.succeeded.len(), 1);
        assert_eq!(skip_rep.skipped.len(), 1);
        assert!(skip_rep.failed.is_empty());
        assert!(dst_dir.join("a.jpg").is_file());
        assert!(!p1.exists());
        assert!(p2.is_file());
        assert_eq!(fs::read(&existing_dup).unwrap(), b"existing-dest-bytes");

        // 3. Undo restores a.jpg back to Source cleanly.
        let undo_rep = undo_photo_move_batch(&skip_rep.succeeded);
        assert_eq!(undo_rep.succeeded.len(), 1);
        assert!(p1.is_file());
        assert!(!dst_dir.join("a.jpg").exists());

        // 4. RenameAutomatically keeps existing destination untouched and creates `dup (1).jpg`,
        //    while partial failure on a missing source reports cleanly without losing successful moves.
        let sources_partial = vec![
            (p1.to_string_lossy().to_string(), p1.clone()),
            (p2.to_string_lossy().to_string(), p2.clone()),
            (p_missing.to_string_lossy().to_string(), p_missing.clone()),
        ];
        let auto_plan = plan_photo_moves(
            &sources_partial,
            &dst_dir,
            MoveConflictPolicy::RenameAutomatically,
        )
        .unwrap();
        let auto_rep = execute_photo_move_batch(&auto_plan);
        assert_eq!(auto_rep.succeeded.len(), 2);
        assert_eq!(auto_rep.failed.len(), 1);
        assert_eq!(fs::read(&existing_dup).unwrap(), b"existing-dest-bytes");
        assert_eq!(fs::read(dst_dir.join("dup (1).jpg")).unwrap(), b"photo-dup-source");
        assert_eq!(fs::read(dst_dir.join("a.jpg")).unwrap(), b"photo-a-bytes");

        // 5. Undo reverses both renamed and non-renamed files back to their exact original names!
        let undo_auto = undo_photo_move_batch(&auto_rep.succeeded);
        assert_eq!(undo_auto.succeeded.len(), 2);
        assert_eq!(fs::read(&p1).unwrap(), b"photo-a-bytes");
        assert_eq!(fs::read(&p2).unwrap(), b"photo-dup-source");
        assert!(!dst_dir.join("dup (1).jpg").exists());
        assert_eq!(fs::read(&existing_dup).unwrap(), b"existing-dest-bytes");

        let _ = fs::remove_dir_all(&root);
    }
}
