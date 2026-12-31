//! What a photo's file and its `.xmp` sidecar say about it: keywords, caption, star rating and
//! Pick or Reject. PicCraft only reads them; nothing here changes a photo or a sidecar.
//!
//! A photo is reread only when its size or date, or its sidecar's, differs from last time. What was
//! read is remembered in `file-metadata.json` in the cache folder, which can be rebuilt at any
//! time from the files themselves.

use std::collections::HashMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::tags::PhotoFlag;

/// As much of a photo as is read: metadata sits at the start, except in some TIFFs, DNGs and RAWs
/// (see `tiff_head`).
const HEADER_BYTES: u64 = 2 * 1024 * 1024;
/// Sidecars larger than this are left alone.
const MAX_SIDECAR_BYTES: u64 = 4 * 1024 * 1024;
pub const STORE_NAME: &str = "file-metadata.json";
/// Version 3 has the DNGs of version 2 read again: it missed what some keep at the end of the file.
const STORE_VERSION: u32 = 3;
const RAW_EXTENSIONS: &[&str] =
    &["dng", "nef", "nrw", "cr2", "cr3", "arw", "orf", "rw2", "raf", "pef", "srw"];
const DYNAMIC_MEDIA_NS: &str = "http://ns.adobe.com/xmp/1.0/DynamicMedia/";

/// A file's size and modified time (nanoseconds since 1970).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub size: u64,
    pub modified_nanos: u64,
}

impl Stamp {
    pub fn of(path: &Path) -> Option<Stamp> {
        let meta = fs::metadata(path).ok().filter(|m| m.is_file())?;
        let modified_nanos = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos() as u64);
        Some(Stamp { size: meta.len(), modified_nanos })
    }

    /// Whole seconds, as `PhotoItem::modified_secs` counts them.
    pub fn modified_secs(&self) -> i64 {
        (self.modified_nanos / 1_000_000_000) as i64
    }
}

/// One thing both PicCraft and a file can say about a photo. An empty caption, `0` stars and
/// `PhotoFlag::None` mean nothing is said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Caption(String),
    Rating(u8),
    Flag(PhotoFlag),
}

impl Value {
    pub fn is_empty(&self) -> bool {
        match self {
            Value::Caption(text) => text.is_empty(),
            Value::Rating(stars) => *stars == 0,
            Value::Flag(flag) => flag.is_none(),
        }
    }
}

/// What was read from a photo and its sidecar the last time.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub photo: Stamp,
    /// `photo.jpg.xmp` and `photo.xmp` as they were, whether or not they belong to this photo,
    /// so that seeing whether anything changed never needs to open them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full_xmp: Option<Stamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bare_xmp: Option<Stamp>,
    /// Keywords from the photo and the sidecar together.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    /// The sidecar's keywords alone, to add to what a new thumbnail reads from the photo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sidecar_keywords: Vec<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rating: u8,
    #[serde(default, skip_serializing_if = "PhotoFlag::is_none")]
    pub flag: PhotoFlag,
    /// The file's caption: the sidecar's, else the photo's own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caption: String,
    /// The file's caption, stars and flag that PicCraft has already taken or turned down.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub settled_caption: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub settled_rating: u8,
    #[serde(default, skip_serializing_if = "PhotoFlag::is_none")]
    pub settled_flag: PhotoFlag,
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

impl Record {
    /// What the file says, each with what PicCraft last dealt with.
    pub fn values(&self) -> [(Value, Value); 3] {
        [
            (Value::Caption(self.caption.clone()), Value::Caption(self.settled_caption.clone())),
            (Value::Rating(self.rating), Value::Rating(self.settled_rating)),
            (Value::Flag(self.flag), Value::Flag(self.settled_flag)),
        ]
    }

    pub fn has_unsettled(&self) -> bool {
        self.values().iter().any(|(file, settled)| file != settled)
    }

    /// Takes over what was dealt with from the record read before this one.
    pub fn keep_settled(&mut self, before: &Record) {
        self.settled_caption = before.settled_caption.clone();
        self.settled_rating = before.settled_rating;
        self.settled_flag = before.settled_flag;
    }
}

#[derive(Serialize, Deserialize)]
struct StoreFile {
    version: u32,
    files: HashMap<String, Record>,
}

/// The records, by photo key.
#[derive(Default)]
pub struct Store {
    path: Option<PathBuf>,
    files: HashMap<String, Record>,
    dirty: bool,
}

impl Store {
    /// Reads the saved records from `cache_dir`, once. A missing or unreadable file starts empty.
    pub fn open(&mut self, cache_dir: &Path) {
        if self.path.is_some() {
            return;
        }
        let path = cache_dir.join(STORE_NAME);
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(saved) = serde_json::from_str::<StoreFile>(&text) {
                if saved.version == STORE_VERSION || saved.version == 2 {
                    for (key, mut record) in saved.files {
                        if saved.version == 2 && crate::disk_cache::is_dng(&key) {
                            // What was already dealt with is kept, so nothing is asked twice.
                            record.photo = Stamp::default();
                            self.dirty = true;
                        }
                        self.files.entry(key).or_insert(record);
                    }
                }
            }
        }
        self.path = Some(path);
    }

    pub fn get(&self, key: &str) -> Option<&Record> {
        self.files.get(key)
    }

    /// Whether the photo was read by a version that could miss things, and not since.
    pub fn needs_reread(&self, key: &str) -> bool {
        self.files.get(key).is_some_and(|r| r.photo == Stamp::default())
    }

    pub fn set(&mut self, key: String, record: Record) {
        if self.files.get(&key) != Some(&record) {
            self.files.insert(key, record);
            self.dirty = true;
        }
    }

    /// Notes that PicCraft has dealt with this value from the file, so it isn't asked about again.
    pub fn settle(&mut self, key: &str, value: &Value) {
        let Some(record) = self.files.get_mut(key) else {
            return;
        };
        let before = record.clone();
        match value {
            Value::Caption(text) => record.settled_caption = text.clone(),
            Value::Rating(stars) => record.settled_rating = *stars,
            Value::Flag(flag) => record.settled_flag = *flag,
        }
        self.dirty |= *record != before;
    }

    /// Takes the record of a moved or renamed photo to its new key.
    pub fn rekey(&mut self, old: &str, new: &str) {
        if let Some(record) = self.files.remove(old) {
            self.files.insert(new.to_string(), record);
            self.dirty = true;
        }
    }

    pub fn save(&mut self) {
        let Some(path) = self.path.as_ref().filter(|_| self.dirty) else {
            return;
        };
        let file = StoreFile { version: STORE_VERSION, files: self.files.clone() };
        if let Ok(json) = serde_json::to_string(&file) {
            if craft_atomic::atomic_write(path, json.as_bytes()).is_ok() {
                self.dirty = false;
            }
        }
    }
}

/// What to do about a value in a file.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    /// The file says nothing new.
    Nothing,
    /// Nothing to change in PicCraft; remember what the file says.
    Settle,
    /// Show the file's value.
    Take,
    /// Both changed and they differ.
    Ask,
}

/// Decides between PicCraft's value and the file's. `settled` is the file value PicCraft last
/// dealt with. Stars or a flag removed from the file are removed from PicCraft too if it hasn't
/// changed them; a removed caption leaves PicCraft's alone.
pub fn action(piccraft: &Value, settled: &Value, file: &Value) -> Action {
    if file == settled {
        Action::Nothing
    } else if file == piccraft {
        Action::Settle
    } else if piccraft == settled {
        if file.is_empty() && matches!(file, Value::Caption(_)) {
            Action::Settle
        } else {
            Action::Take
        }
    } else if file.is_empty() {
        Action::Settle
    } else {
        Action::Ask
    }
}

/// The `.xmp` file that belongs to `photo`, if there is one.
///
/// `photo.jpg.xmp` always belongs to `photo.jpg`. `photo.xmp` belongs to the file type it names
/// (`photoshop:SidecarForExtension`); naming none, it belongs to a RAW of the same name when
/// there is one, and otherwise to this photo.
pub fn sidecar_for(photo: &Path) -> Option<PathBuf> {
    let full = full_name_xmp(photo);
    if full.is_file() {
        return Some(full);
    }
    bare_sidecar_for(photo)
}

/// `photo.xmp`, if it belongs to `photo`.
pub fn bare_sidecar_for(photo: &Path) -> Option<PathBuf> {
    let bare = photo.with_extension("xmp");
    if !bare.is_file() {
        return None;
    }
    let extension = photo.extension()?.to_str()?;
    match named_type(&bare) {
        Some(named) => {
            let same = named.eq_ignore_ascii_case(extension)
                || (is_jpeg(&named) && is_jpeg(extension));
            same.then_some(bare)
        }
        None => {
            (!has_raw_sibling(photo)).then_some(bare)
        }
    }
}

/// The file type a sidecar says it is for.
pub fn named_type(sidecar: &Path) -> Option<String> {
    let data = read_packet(sidecar).and_then(|text| parse(&text))?;
    first(&data, "photoshop:SidecarForExtension")
}

/// Whether a RAW file of the same name sits beside `photo`.
pub fn has_raw_sibling(photo: &Path) -> bool {
    RAW_EXTENSIONS.iter().any(|raw| photo.with_extension(raw).is_file())
}

pub fn full_name_xmp(photo: &Path) -> PathBuf {
    let mut full = photo.as_os_str().to_owned();
    full.push(".xmp");
    PathBuf::from(full)
}

fn is_jpeg(extension: &str) -> bool {
    extension.eq_ignore_ascii_case("jpg") || extension.eq_ignore_ascii_case("jpeg")
}

fn read_packet(path: &Path) -> Option<String> {
    if fs::metadata(path).ok()?.len() > MAX_SIDECAR_BYTES {
        return None;
    }
    fs::read_to_string(path).ok()
}

fn parse(packet: &str) -> Option<craft_metadata::XmpData> {
    let extra = [craft_metadata::XmpNamespace { prefix: "xmpDM", uri: DYNAMIC_MEDIA_NS }];
    craft_metadata::parse_xmp_with(packet, &extra).ok()
}

fn first(data: &craft_metadata::XmpData, name: &str) -> Option<String> {
    data.properties.get(name)?.first().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Rating and flag as a packet states them: `None` for a part it leaves out. A rating of -1 is
/// the older way of saying rejected.
fn packet_marks(data: &craft_metadata::XmpData) -> (Option<u8>, Option<PhotoFlag>) {
    let rating = data.metadata.rating;
    let pick = first(data, "xmpDM:pick").and_then(|v| v.parse::<i8>().ok());
    let flag = match (pick, rating) {
        (Some(1), _) => Some(PhotoFlag::Picked),
        (Some(-1), _) | (_, Some(-1)) => Some(PhotoFlag::Rejected),
        (Some(_), _) => Some(PhotoFlag::None),
        (None, _) => None,
    };
    (rating.map(|r| r.clamp(0, 5) as u8), flag)
}

/// Reads a photo and its sidecar. `None` when the photo can't be read just now.
pub fn read(photo: &Path) -> Option<Record> {
    let stamp = Stamp::of(photo)?;
    let mut record = Record {
        photo: stamp,
        full_xmp: Stamp::of(&full_name_xmp(photo)),
        bare_xmp: Stamp::of(&photo.with_extension("xmp")),
        ..Record::default()
    };

    // A Snagit capture is a zip archive; only a sidecar can say anything about it.
    if !crate::snagit::is_snagx(photo) {
        let bytes = crate::tiff_head::read(&mut File::open(photo).ok()?, HEADER_BYTES)?;
        // Read as thumbnails do: a TIFF can keep its keywords far from the start.
        record.keywords = crate::embedded_keywords::extract_embedded_metadata(photo).keywords;
        let found = if crate::heic::is_heic(&bytes) {
            crate::heic::embedded(&fs::read(photo).ok()?)
        } else {
            craft_metadata::embedded(&bytes)
        };
        if let Some(data) = found.xmp.as_deref().and_then(parse) {
            let (rating, flag) = packet_marks(&data);
            record.rating = rating.unwrap_or(0);
            record.flag = flag.unwrap_or_default();
        }
        record.caption = crate::photo_details::read_stored(photo)
            .and_then(|d| d.file_caption().map(str::to_string))
            .unwrap_or_default();
    }

    if let Some(sidecar) = sidecar_for(photo) {
        if let Some(data) = read_packet(&sidecar).and_then(|text| parse(&text)) {
            record.sidecar_keywords = data
                .metadata
                .keywords
                .iter()
                .filter_map(|k| crate::tags::normalize_tag_text(k))
                .collect();
            add_missing(&mut record.keywords, &record.sidecar_keywords);
            // Where a program uses a sidecar, its values are newer than the photo's own.
            let (rating, flag) = packet_marks(&data);
            record.rating = rating.unwrap_or(record.rating);
            record.flag = flag.unwrap_or(record.flag);
            let said = crate::photo_details::StoredDetails::from_metadata(&data.metadata);
            if let Some(caption) = said.file_caption() {
                record.caption = caption.to_string();
            }
        }
    }
    Some(record)
}

/// Whether another photo of the same name, staying in `photo`'s folder, also reads `bare`.
/// `leaving` lists photos being removed at the same time.
pub fn shares_sidecar(photo: &Path, bare: &Path, leaving: &[PathBuf]) -> bool {
    let lower = |name: Option<&std::ffi::OsStr>| name.map(|n| n.to_string_lossy().to_lowercase());
    let Some(Ok(entries)) = photo.parent().map(fs::read_dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let other = entry.path();
        lower(other.file_stem()) == lower(photo.file_stem())
            && lower(other.file_name()) != lower(photo.file_name())
            && !leaving.contains(&other)
            && crate::scanner::is_supported_image(&other)
            && bare_sidecar_for(&other).as_deref() == Some(bare)
    })
}

/// The `.xmp` files that should go when `photo` is deleted along with the rest of `leaving`.
pub fn sidecars_to_delete(photo: &Path, leaving: &[PathBuf]) -> Vec<PathBuf> {
    let full = full_name_xmp(photo);
    let mut found: Vec<PathBuf> = full.is_file().then_some(full).into_iter().collect();
    if let Some(bare) = bare_sidecar_for(photo) {
        if !shares_sidecar(photo, &bare, leaving) {
            found.push(bare);
        }
    }
    found
}

/// Appends the words of `more` that `list` lacks, ignoring capitals.
pub fn add_missing(list: &mut Vec<String>, more: &[String]) {
    for word in more {
        if !list.iter().any(|have| have.to_lowercase() == word.to_lowercase()) {
            list.push(word.clone());
        }
    }
}

/// Whether `record` still describes the files on disk. Only looks at sizes and dates.
pub fn is_current(record: &Record, photo: &Path) -> bool {
    Stamp::of(photo) == Some(record.photo)
        && Stamp::of(&full_name_xmp(photo)) == record.full_xmp
        && Stamp::of(&photo.with_extension("xmp")) == record.bare_xmp
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("piccraft_meta_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn packet(attributes: &str, keyword: &str) -> String {
        format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about=""
 xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/"
 xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/" xmlns:xmpDM="{DYNAMIC_MEDIA_NS}" {attributes}>
<dc:subject><rdf:Bag><rdf:li>{keyword}</rdf:li></rdf:Bag></dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>"#
        )
    }

    #[test]
    fn a_bare_sidecar_belongs_to_the_type_it_names() {
        let dir = folder("names");
        for name in ["a.jpg", "a.nef", "a.xmp"] {
            fs::write(dir.join(name), "x").unwrap();
        }
        fs::write(dir.join("a.xmp"), packet(r#"photoshop:SidecarForExtension="NEF""#, "raw")).unwrap();
        assert_eq!(sidecar_for(&dir.join("a.jpg")), None, "the RAW's");

        fs::write(dir.join("a.xmp"), packet(r#"photoshop:SidecarForExtension="JPG""#, "jpg")).unwrap();
        assert_eq!(sidecar_for(&dir.join("a.jpg")), Some(dir.join("a.xmp")));

        fs::write(dir.join("a.xmp"), packet("", "unnamed")).unwrap();
        assert_eq!(sidecar_for(&dir.join("a.jpg")), None, "a RAW of the same name has it");
        fs::remove_file(dir.join("a.nef")).unwrap();
        assert_eq!(sidecar_for(&dir.join("a.jpg")), Some(dir.join("a.xmp")));

        fs::write(dir.join("a.jpg.xmp"), packet("", "own")).unwrap();
        assert_eq!(sidecar_for(&dir.join("a.jpg")), Some(dir.join("a.jpg.xmp")));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_sidecar_gives_keywords_stars_and_pick_and_changes_are_noticed() {
        let dir = folder("read");
        let photo = dir.join("p.jpg");
        fs::write(&photo, [0xFF, 0xD8, 0xFF, 0xD9]).unwrap();
        let before = read(&photo).unwrap();
        assert!(before.keywords.is_empty() && is_current(&before, &photo));

        let text = packet(r#"xmp:Rating="3" xmpDM:pick="1""#, "Airport");
        fs::write(dir.join("p.xmp"), text).unwrap();
        assert!(!is_current(&before, &photo), "a new sidecar is a change");
        let after = read(&photo).unwrap();
        assert_eq!(after.keywords, ["Airport"]);
        assert_eq!((after.rating, after.flag), (3, PhotoFlag::Picked));

        fs::write(dir.join("p.xmp"), packet(r#"xmp:Rating="-1""#, "Airport")).unwrap();
        let again = read(&photo).unwrap();
        assert_eq!((again.rating, again.flag), (0, PhotoFlag::Rejected));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn something_is_only_asked_about_when_both_sides_changed() {
        use Action::*;
        let words = |p: &str, s: &str, f: &str| {
            let v = |t: &str| Value::Caption(t.into());
            action(&v(p), &v(s), &v(f))
        };
        assert_eq!(words("", "", "Lake"), Take, "fills an empty one");
        assert_eq!(words("Lake", "Lake", "Dock"), Take, "only the file changed");
        assert_eq!(words("Mine", "Lake", "Lake"), Nothing, "only PicCraft changed");
        assert_eq!(words("", "Lake", "Lake"), Nothing, "cleared stays cleared");
        assert_eq!(words("Lake", "", "Lake"), Settle, "they agree");
        assert_eq!(words("Lake", "Lake", ""), Settle, "a removed caption is kept");
        assert_eq!(words("Mine", "Lake", "Dock"), Ask);
        assert_eq!(words("Mine", "", "Dock"), Ask, "first read, both have one");

        let stars = |p, s, f| action(&Value::Rating(p), &Value::Rating(s), &Value::Rating(f));
        assert_eq!(stars(0, 0, 3), Take);
        assert_eq!(stars(3, 3, 0), Take, "stars removed in the file");
        assert_eq!(stars(5, 3, 0), Settle);
        assert_eq!(stars(5, 3, 4), Ask);
        assert_eq!(stars(2, 0, 4), Ask);
    }

    #[test]
    fn a_shared_sidecar_stays_until_its_last_photo_goes() {
        let dir = folder("delete");
        for name in ["a.jpg", "a.png", "a.xmp", "a.jpg.xmp"] {
            fs::write(dir.join(name), "x").unwrap();
        }
        let (jpg, png) = (dir.join("a.jpg"), dir.join("a.png"));
        assert_eq!(sidecars_to_delete(&jpg, std::slice::from_ref(&jpg)), [dir.join("a.jpg.xmp")]);
        let both = [jpg.clone(), png.clone()];
        assert_eq!(sidecars_to_delete(&png, &both), [dir.join("a.xmp")]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn records_are_saved_and_read_back() {
        let dir = folder("store");
        let mut store = Store::default();
        store.open(&dir);
        let record = Record { keywords: vec!["Dog".into()], rating: 3, ..Record::default() };
        store.set("k".into(), record.clone());
        store.save();
        let mut again = Store::default();
        again.open(&dir);
        assert_eq!(again.get("k"), Some(&record));
        let _ = fs::remove_dir_all(dir);
    }
}
