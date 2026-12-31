//! The untouched photos that Picasa kept when it saved an edit, and Picasa's notes about them.
//!
//! PicCraft never saves an edit in these folders. It only takes a photo's files there along when
//! the photo is moved or renamed, and deletes them with it.

use super::{kept_path, same_bytes, saves_in_place, unused};
use crate::file_ops::move_file_preserving_timestamps;
use crate::platform::{hide_folder, is_hidden};
use std::fs;
use std::path::{Path, PathBuf};

const NOTES: [&str; 2] = [".picasa.ini", "Picasa.ini"];

/// Where Picasa keeps untouched photos: the newer folder and the older one.
const PICASA_FOLDERS: [&str; 2] = [".picasaoriginals", "Originals"];

/// Whether a file is in one of Picasa's folders for originals.
fn is_picasas(path: &Path) -> bool {
    path.parent().and_then(Path::file_name).is_some_and(|name| PICASA_FOLDERS.iter().any(|f| name.eq_ignore_ascii_case(f)))
}

/// The photo from before Picasa edited it, if Picasa kept it and it isn't the same as `now`.
///
/// Picasa gives the first original the photo's own name. When the photo is edited and saved again,
/// the one in between becomes `name.1.jpg`, so the photo's own name is always the untouched one.
pub fn picasa_original(photo: &Path, now: &Path) -> Option<PathBuf> {
    if is_picasas(photo) { return None; }
    let name = photo.file_name()?;
    PICASA_FOLDERS.iter().enumerate().map(|(i, folder)| (i, photo.with_file_name(folder).join(name))).find_map(|(i, kept)| {
        // Anyone can call a folder `Originals`. Picasa's lists the photo in its own notes.
        let found = kept.is_file() && (i == 0 || picasa_lists(&kept)) && saves_in_place(photo) && saves_in_place(&kept);
        (found && !same_bytes(&kept, now)).then_some(kept)
    })
}

fn picasa_lists(kept: &Path) -> bool {
    let section = format!("[{}]", kept.file_name().unwrap_or_default().to_string_lossy()).to_lowercase();
    NOTES.iter().filter_map(|ini| fs::read(kept.with_file_name(ini)).ok())
        .any(|bytes| String::from_utf8_lossy(&bytes).lines().any(|line| line.trim().to_lowercase() == section))
}

/// The name of a photo's restored original: `a_original.jpg`, then `a_original 2.jpg` and on.
fn restored_names(photo: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    let ext = photo.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (1..1000).map(move |n| {
        let number = if n == 1 { String::new() } else { format!(" {n}") };
        photo.with_file_name(format!("{}_original{number}{ext}", text(photo.file_stem())))
    })
}

/// Whether PicCraft or Picasa has an original for a photo of this name.
fn is_taken(photo: &Path) -> bool {
    kept_path(photo).exists() || !files_of(photo).is_empty()
}

/// The photo beside this one that `theirs` was restored as before, edited since or not.
pub fn restored(photo: &Path, theirs: &Path) -> Option<PathBuf> {
    restored_names(photo).take_while(|p| p.exists() || is_taken(p))
        .find(|p| p.is_file() && (same_bytes(p, theirs) || same_bytes(&kept_path(p), theirs)))
}

/// Copies Picasa's original beside the photo, as a photo of its own. Nothing is replaced, and
/// Picasa's file stays. Returns the photo, and whether it is new.
pub fn restore(photo: &Path, theirs: &Path) -> Result<(PathBuf, bool), String> {
    use std::io::Write;
    if let Some(there) = restored(photo, theirs) { return Ok((there, false)); }
    let bytes = fs::read(theirs).map_err(|e| format!("Could not read Picasa's original: {e}"))?;
    for path in restored_names(photo) {
        // What an earlier photo of that name left behind would be taken for this one's.
        if is_taken(&path) { continue; }
        let mut file = match fs::File::options().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Could not make {}: {e}", path.display())),
        };
        if let Err(e) = file.write_all(&bytes).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(format!("Could not write {}: {e}", path.display()));
        }
        // It is as old as the original.
        if let Ok(time) = fs::metadata(theirs).and_then(|m| m.modified()) { let _ = file.set_modified(time); }
        return Ok((path, true));
    }
    Err("Every name for it is taken".into())
}

fn text(name: Option<&std::ffi::OsStr>) -> String {
    name.unwrap_or_default().to_string_lossy().into_owned()
}

fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// The photo's original in one of Picasa's folders, then the numbered ones from later saves.
/// `now` is the photo's new place, if it has moved.
fn kept_in(folder: &str, photo: &Path, now: Option<&Path>) -> Vec<PathBuf> {
    let (dir, name) = (photo.with_file_name(folder), text(photo.file_name()));
    let main = dir.join(&name);
    if name.is_empty() || (folder != PICASA_FOLDERS[0] && !picasa_lists(&main)) { return Vec::new(); }
    let mut numbered: Vec<(u32, PathBuf)> = fs::read_dir(&dir).into_iter().flatten().flatten()
        .filter_map(|entry| Some((number(&text(Some(&entry.file_name())), photo)?, entry.path())))
        // `a.1.jpg` can also be the original of a photo with that very name.
        .filter(|(_, path)| {
            let beside = photo.with_file_name(path.file_name().unwrap_or_default());
            path.is_file() && (now == Some(beside.as_path()) || !beside.exists())
        }).collect();
    numbered.sort();
    Some(main).filter(|m| m.is_file()).into_iter().chain(numbered.into_iter().map(|(_, path)| path)).collect()
}

/// The 2 of `photo.2.jpg`, which Picasa wrote for `photo.jpg`.
fn number(name: &str, photo: &Path) -> Option<u32> {
    let (rest, ext) = name.rsplit_once('.')?;
    let (stem, n) = rest.rsplit_once('.')?;
    let ours = same_name(stem, &text(photo.file_stem())) && same_name(ext, &text(photo.extension()));
    n.parse().ok().filter(|_| ours && n.bytes().all(|b| b.is_ascii_digit()))
}

/// What Picasa kept of a photo.
pub fn files_of(photo: &Path) -> Vec<PathBuf> {
    if is_picasas(photo) { return Vec::new(); }
    PICASA_FOLDERS.iter().flat_map(|folder| kept_in(folder, photo, None)).collect()
}

/// Takes what Picasa kept of a moved photo along, with its notes. Returns what could not be taken.
pub fn move_along(old: &Path, new: &Path) -> Vec<(PathBuf, String)> {
    let (mut problems, mut placed) = (Vec::new(), None);
    if old == new || is_picasas(old) || is_picasas(new) { return problems; }
    for folder in PICASA_FOLDERS {
        let files = kept_in(folder, old, Some(new));
        let Some(first) = files.first().cloned() else { continue };
        if let Err(reason) = take(folder, &files, old, new, &mut placed) {
            problems.push((first, format!("The photo moved without the original that Picasa kept: {reason}")));
        }
    }
    problems
}

/// Which of Picasa's folders beside the new place to use. An older `Originals` stays one, unless
/// that would mix with someone's own folder of that name or with another photo's original.
fn folder_for(folder: &str, new: &Path) -> PathBuf {
    let usual = new.with_file_name(folder);
    let theirs = NOTES.iter().any(|ini| usual.join(ini).is_file());
    let taken = usual.join(new.file_name().unwrap_or_default()).exists();
    if folder == PICASA_FOLDERS[0] || !usual.exists() || (theirs && !taken) { usual } else { new.with_file_name(PICASA_FOLDERS[0]) }
}

/// Moves one photo's files between two of Picasa's folders. When something fails, all of it goes
/// back to how it was.
fn take(folder: &str, files: &[PathBuf], old: &Path, new: &Path, placed: &mut Option<PathBuf>) -> Result<(), String> {
    let from = old.with_file_name(folder);
    let within = old.parent() == new.parent();
    let to = if within { from.clone() } else { folder_for(folder, new) };
    let name = text(new.file_name());
    let main = to.join(&name);
    if placed.as_ref() == Some(&main) { return Err("another original with its name went along".into()); }

    // Where each file goes. Numbered ones take the next number that is free.
    let mut moves: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut last = 0;
    for file in files {
        let Some(n) = number(&text(file.file_name()), old).filter(|_| file.file_name() != old.file_name()) else {
            moves.push((file.clone(), main.clone()));
            continue;
        };
        let (stem, ext) = (text(new.file_stem()), text(file.extension()));
        let itself = |p: &Path| within && same_name(&text(p.file_name()), &text(file.file_name()));
        let (n, target) = (n.max(last + 1)..).map(|n| (n, to.join(format!("{stem}.{n}.{ext}"))))
            .find(|(_, p)| itself(p) || !(p.exists() || new.with_file_name(p.file_name().unwrap_or_default()).exists()))
            .ok_or("no number is free")?;
        last = n;
        moves.push((file.clone(), target));
    }
    let mut names: Vec<(String, String)> = moves.iter().map(|(a, b)| (text(a.file_name()), text(b.file_name()))).collect();
    // A note can be there without the file.
    if !files.iter().any(|f| f.file_name() == old.file_name()) { names.push((text(old.file_name()), name.clone())); }
    // The numbered ones go first, in case the photo's new name is one of theirs.
    moves.reverse();
    let is_ours = |p: &Path| within && files.iter().any(|f| same_name(&text(f.file_name()), &text(p.file_name())));
    // What another photo of that name left behind stays, under another name.
    let aside = (main.exists() && !is_ours(&main)).then(|| unused(&main));
    if let Some(aside) = &aside { moves.insert(0, (main.clone(), aside.clone())); }

    if !to.is_dir() {
        fs::create_dir_all(&to).map_err(|e| format!("Could not make the folder {}: {e}", to.display()))?;
        if is_hidden(&from) || from.file_name() != to.file_name() { hide_folder(&to); }
    }

    let rename = |section: &str| -> Option<String> {
        if within {
            if let Some((_, after)) = names.iter().find(|(before, _)| same_name(before, section)) { return Some(after.clone()); }
        }
        if same_name(section, &name) { return aside.as_ref().map(|p| text(p.file_name())); }
        // An old note about a file that is gone must not be taken for this one's.
        if names.iter().any(|(_, after)| same_name(after, section)) { None } else { Some(section.to_string()) }
    };
    let mut undo = Undo { folder: to.clone(), notes: Vec::new(), moved: Vec::new(), done: false };
    if within {
        for ini in NOTES.map(|ini| to.join(ini)) {
            let Some(before) = read(&ini)? else { continue };
            undo.write(&ini, Some(&before), edit(&before, rename), false)?;
        }
    } else {
        let mut ours: Vec<(String, Vec<u8>)> = Vec::new();
        let mut from_ini = None;
        for ini in NOTES {
            let Some(bytes) = read(&from.join(ini))? else { continue };
            for (before, after) in &names {
                // Both files can have a note. The one read first counts.
                if ours.iter().any(|(name, _)| name == after) { continue; }
                for body in bodies(&bytes, before) {
                    ours.push((after.clone(), body));
                    from_ini.get_or_insert(ini);
                }
            }
        }
        // The note goes in the file that is read first.
        let there = NOTES.into_iter().find(|ini| to.join(ini).is_file());
        for ini in NOTES.into_iter().filter(|ini| there.or(from_ini) == Some(*ini) || to.join(ini).is_file()) {
            let path = to.join(ini);
            let before = read(&path)?;
            let mut after = edit(before.as_deref().unwrap_or_default(), rename);
            if there.or(from_ini) == Some(ini) {
                for (name, body) in &ours {
                    if !after.is_empty() && !after.ends_with(b"\n") { after.extend(b"\r\n"); }
                    after.extend(format!("[{name}]\r\n").bytes());
                    after.extend(body);
                }
            }
            undo.write(&path, before.as_deref(), after, from_ini.is_some_and(|ini| is_hidden(&from.join(ini))))?;
        }
    }
    for (a, b) in moves {
        move_file_preserving_timestamps(&a, &b)?;
        undo.moved.push((a, b));
    }
    undo.done = true;
    *placed = Some(main);

    if !within {
        // A note that stays behind does no harm.
        let gone = |section: &str| (!names.iter().any(|(before, _)| same_name(before, section))).then(|| section.to_string());
        // Without a notes file, an older folder with files in it would no longer be known as Picasa's.
        let in_use = fs::read_dir(&from).is_ok_and(|mut files| files.any(|f| f.is_ok_and(|f| !NOTES.iter().any(|ini| f.file_name() == *ini))));
        for ini in NOTES.map(|ini| from.join(ini)) {
            if let Ok(Some(before)) = read(&ini) {
                let mut after = edit(&before, gone);
                if after == before { continue; }
                if in_use && after.is_empty() { after = b"[Picasa]\r\n".to_vec(); }
                let _ = write(&ini, &after, false);
            }
        }
        // Only goes when nothing is left in it.
        let _ = fs::remove_dir(&from);
    }
    Ok(())
}

/// Puts back what was done so far, unless all of it was done.
struct Undo {
    folder: PathBuf,
    notes: Vec<(PathBuf, Option<Vec<u8>>)>,
    moved: Vec<(PathBuf, PathBuf)>,
    done: bool,
}

impl Undo {
    fn write(&mut self, ini: &Path, before: Option<&[u8]>, after: Vec<u8>, hide: bool) -> Result<(), String> {
        if before.unwrap_or_default() == after { return Ok(()); }
        write(ini, &after, hide).map_err(|e| format!("Could not write {}: {e}", ini.display()))?;
        self.notes.push((ini.to_path_buf(), before.map(<[u8]>::to_vec)));
        Ok(())
    }
}

impl Drop for Undo {
    fn drop(&mut self) {
        if self.done { return; }
        for (a, b) in self.moved.iter().rev() { let _ = move_file_preserving_timestamps(b, a); }
        for (ini, before) in &self.notes { let _ = write(ini, before.as_deref().unwrap_or_default(), false); }
        let _ = fs::remove_dir(&self.folder);
    }
}

// ---------------------------------------------------------------- Picasa's notes

/// A notes file, or `None` if there is none. One that can't be read must not be written over.
fn read(ini: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(ini) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Could not read {}: {e}", ini.display())),
    }
}

/// Writes a notes file, still hidden if it was. One with nothing in it goes.
fn write(ini: &Path, bytes: &[u8], hide: bool) -> std::io::Result<()> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return if ini.exists() { fs::remove_file(ini) } else { Ok(()) };
    }
    let hide = hide || is_hidden(ini);
    craft_atomic::atomic_write(ini, bytes)?;
    if hide { hide_folder(ini); }
    Ok(())
}

/// The name in a line such as `[photo.jpg]`.
fn section(line: &[u8]) -> Option<String> {
    let line = String::from_utf8_lossy(line);
    let line = line.trim_start_matches('\u{feff}').trim();
    Some(line.strip_prefix('[')?.strip_suffix(']')?.to_string())
}

/// Gives sections other names, or leaves them out. Everything else stays as it is, byte for byte.
fn edit(bytes: &[u8], rename: impl Fn(&str) -> Option<String>) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut keep = true;
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        if let Some(name) = section(line) {
            let after = rename(&name);
            keep = after.is_some();
            if let Some(after) = after.filter(|after| *after != name) {
                let ending = if line.ends_with(b"\r\n") { "\r\n" } else if line.ends_with(b"\n") { "\n" } else { "" };
                out.extend(format!("[{after}]{ending}").bytes());
                continue;
            }
        }
        if keep { out.extend(line); }
    }
    out
}

/// What a notes file says about one file, without the line with its name. Some are listed twice.
fn bodies(bytes: &[u8], name: &str) -> Vec<Vec<u8>> {
    let (mut found, mut inside) = (Vec::<Vec<u8>>::new(), false);
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        if let Some(section) = section(line) {
            inside = same_name(&section, name);
            if inside { found.push(Vec::new()); }
        } else if let Some(body) = found.last_mut().filter(|_| inside) {
            body.extend(line);
        }
    }
    found
}
