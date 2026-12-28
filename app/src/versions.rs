//! Virtual versions: more than one edited look of a photo, without more picture files.
//!
//! A version is listed like any other photo, but its picture file is that of the photo it was made
//! from, which is never written to for it. Its name is the photo's with a mark and its own name
//! after it, as in `IMG_1.jpg · version 2`. Its entry in `.piccraft.json` is under that name, so it
//! has its own edits, stars, flag, tags and captions. The format is in `STORAGE_DESIGN.md`.

use crate::model::{PhotoItem, PhotoSource};
use std::path::Path;

/// Between the photo's name and the version's.
const MARK: &str = " \u{b7} ";
/// In a version's entry: the name of the photo it belongs to.
pub const ENTRY_FIELD: &str = "version_of";
const LONGEST_NAME: usize = 60;

/// The name or key of a photo's version.
pub fn join(photo: &str, version: &str) -> String {
    format!("{photo}{MARK}{version}")
}

/// The version's own name, if `name` is that of a version of `photo`. Both are names or both keys.
pub fn part<'a>(name: &'a str, photo: &str) -> Option<&'a str> {
    let start = name.get(..photo.len())?;
    let same = start == photo || start.to_lowercase() == photo.to_lowercase();
    name[photo.len()..].strip_prefix(MARK).filter(|v| same && !v.is_empty())
}

/// `part` for a key and the photo's file.
pub fn in_key<'a>(key: &'a str, file: &Path) -> Option<&'a str> {
    part(key, &file.to_string_lossy())
}

/// Checks a name typed for a version.
pub fn check_name(typed: &str) -> Result<String, String> {
    // It ends up in the names of exported files.
    let name = crate::file_ops::validate_folder_name(typed).map_err(|e| e.replace("Folder name", "The name"))?;
    if name.chars().count() > LONGEST_NAME { return Err(format!("Use {LONGEST_NAME} characters or fewer.")); }
    Ok(name)
}

/// The version as it is listed beside its photo.
pub fn item(photo: &PhotoItem, version: &str) -> PhotoItem {
    PhotoItem {
        key: join(&photo.key, version),
        filename: join(&photo.filename, version),
        // A crop or frame gives it a size of its own.
        dimensions: None,
        ..photo.clone()
    }
}

impl PhotoItem {
    /// The version's own name, if this is a virtual version rather than a photo.
    pub fn version(&self) -> Option<&str> {
        // Asked of every photo in the library, and nearly always the answer.
        if !self.filename.contains(MARK) { return None; }
        let PhotoSource::Disk(path) = &self.source;
        part(&self.filename, &path.file_name()?.to_string_lossy())
    }

    pub fn is_version(&self) -> bool {
        self.version().is_some()
    }

    /// The name of the photo's file, for a version too.
    pub fn file_name(&self) -> &str {
        match self.version() {
            Some(version) => &self.filename[..self.filename.len() - MARK.len() - version.len()],
            None => &self.filename,
        }
    }

    /// The key of the photo itself, for a version too. What a file says is known under this key.
    pub fn file_key(&self) -> &str {
        match self.version() {
            Some(version) => &self.key[..self.key.len().saturating_sub(MARK.len() + version.len())],
            None => &self.key,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(name: &str) -> PhotoItem {
        let path = Path::new("/photos").join(name);
        PhotoItem {
            key: path.to_string_lossy().into_owned(), source: PhotoSource::Disk(path), filename: name.into(),
            folder_key: "/photos".into(), folder_name: "photos".into(), file_size: 5, modified_secs: 7,
            format_label: "JPEG".into(), dimensions: Some((4, 3)),
        }
    }

    #[test]
    fn a_version_is_told_from_a_photo_whatever_the_names_are() {
        // The third is a real file whose name has the mark in it.
        for name in ["IMG_1.jpg", "Jos\u{e9} \u{2603}.NEF", "Day 1 \u{b7} beach.jpg"] {
            let base = photo(name);
            assert!(!base.is_version(), "{name}");
            assert_eq!((base.file_key(), base.file_name()), (base.key.as_str(), name));
            let v = item(&base, "Black & white");
            assert_eq!(v.version(), Some("Black & white"));
            assert_eq!((v.file_key(), v.file_name()), (base.key.as_str(), name));
            assert_eq!((&v.source, v.file_size), (&base.source, 5));
            let PhotoSource::Disk(path) = &v.source;
            assert_eq!(in_key(&v.key, path), Some("Black & white"));
            assert_eq!(in_key(&base.key, path), None);
        }
        assert_eq!(part("IMG_10.jpg \u{b7} a", "IMG_1.jpg"), None);
        assert_eq!(part("img_1.JPG \u{b7} a", "IMG_1.jpg"), Some("a"));
        assert_eq!(part("IMG_1.jpg \u{b7} ", "IMG_1.jpg"), None);
    }

    #[test]
    fn a_name_must_be_usable_in_a_file_name() {
        assert_eq!(check_name("  Black and white ").unwrap(), "Black and white");
        for bad in ["", "  ", "a/b", "a:b", "x.", &"n".repeat(61)] { assert!(check_name(bad).is_err(), "{bad}"); }
    }
}
