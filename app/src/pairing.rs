//! Display-only pairing. No directory reads and no changes to photo identities.
use crate::model::PhotoItem;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Shown when pointing at a pair's name.
pub const BOTH_FILES: &str = "This is a RAW/JPEG pair. Tags, ratings, flags, moving, renaming and deleting apply to both files.";

#[derive(Default)]
struct Group {
    raws: Vec<String>,
    /// `x_dng.dng` files, in the group for `x`. They are also in `raws` under their full name.
    marked_dngs: Vec<String>,
    jpegs: Vec<String>,
}

/// A JPEG's name with the type of the RAW it is paired with, if any: `IMG_1.JPG / NEF`.
pub fn pair_name(jpeg: &str, raw: Option<&str>) -> String {
    match raw.and_then(|raw| raw.rsplit_once('.')) {
        Some((_, ext)) => format!("{jpeg} / {}", ext.to_uppercase()),
        None => jpeg.to_string(),
    }
}

fn jpeg(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg"))
}

/// The part of the name that both files of a pair share.
fn stem(name: &str) -> String {
    let stem = name
        .rsplit_once('.')
        .map_or(name, |(s, _)| s)
        .to_lowercase();
    match pixel_base(&stem) {
        Some(base) => base.to_owned(),
        None => stem,
    }
}

/// The camera's name for a DNG that was given a `_dng` ending, so that exports made from it can be
/// told from the camera's JPEG: `IMG_1_dng.dng` belongs with `IMG_1.jpg`.
fn marked_dng_stem(name: &str) -> Option<String> {
    let lower = name.to_lowercase();
    let base = lower.strip_suffix("_dng.dng").filter(|b| !b.is_empty())?;
    Some(pixel_base(base).unwrap_or(base).to_owned())
}

/// Pixel phones number the two files of one shot: `PXL_1.RAW-01.COVER.jpg` and
/// `PXL_1.RAW-02.ORIGINAL.dng`. Returns `pxl_1` for both. Anything else after the number, such as
/// an edited copy's suffix, is left alone.
fn pixel_base(stem: &str) -> Option<&str> {
    let (base, rest) = stem.rsplit_once(".raw-")?;
    let mut parts = rest.split('.');
    let number = parts.next()?;
    let numbered = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
    (!base.is_empty() && numbered && parts.all(|p| matches!(p, "cover" | "original" | "mp")))
        .then_some(base)
}

/// The RAW of a photo. Of a NEF and the DNG made from it, that is the NEF, as it came from the
/// camera with the JPEG.
fn one_raw(raws: &[String]) -> Option<&String> {
    let is = |key: &str, kind: &str| Path::new(key).extension().is_some_and(|e| e.eq_ignore_ascii_case(kind));
    match raws {
        [raw] => Some(raw),
        [a, b] if is(a, "nef") && is(b, "dng") => Some(a),
        [a, b] if is(a, "dng") && is(b, "nef") => Some(b),
        _ => None,
    }
}

/// Each RAW with the one JPEG it belongs to, by key.
fn matched(folders: &HashMap<String, HashMap<String, Group>>) -> Vec<(&String, &String)> {
    let groups = || folders.values().flat_map(|f| f.values());
    // A `_dng.dng` goes with the camera's JPEG, unless a RAW with the JPEG's own name does.
    // Only when it has no such JPEG can it go with an export that shares its full name.
    let marked: Vec<(&String, &String)> = groups()
        .filter_map(|g| match (&g.raws[..], &g.marked_dngs[..], &g.jpegs[..]) {
            ([], [raw], [jpg]) => Some((raw, jpg)),
            _ => None,
        })
        .collect();
    let taken: HashSet<&String> = marked.iter().map(|(raw, _)| *raw).collect();
    let same_name = groups().filter_map(|g| match (one_raw(&g.raws), &g.jpegs[..]) {
        (Some(raw), [jpg]) if !taken.contains(raw) => Some((raw, jpg)),
        _ => None,
    });
    marked.iter().copied().chain(same_name).collect()
}

/// Every RAW/JPEG pair among `photos`, whatever is filtered or shown, as (RAW, JPEG).
pub fn find_pairs<'a>(photos: impl Iterator<Item = &'a PhotoItem> + Clone) -> Vec<(&'a PhotoItem, &'a PhotoItem)> {
    let mut pairs = Pairs::default();
    pairs.index_folders(photos.clone());
    let found = matched(&pairs.folders);
    let wanted: HashSet<&String> = found.iter().flat_map(|&(r, j)| [r, j]).collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let by_key: HashMap<&String, &PhotoItem> =
        photos.filter(|p| wanted.contains(&p.key)).map(|p| (&p.key, p)).collect();
    found.iter().filter_map(|(r, j)| Some((*by_key.get(r)?, *by_key.get(j)?))).collect()
}

#[derive(Default)]
pub struct Pairs {
    generation: Option<u64>,
    // Only retain candidate stems in folders with enrolled RAWs.
    folders: HashMap<String, HashMap<String, Group>>,
    pub visible: HashMap<String, String>,
}

impl Pairs {
    fn change_jpeg(&mut self, photo: &PhotoItem, add: bool) {
        let Some(folder) = self.folders.get_mut(&photo.folder_key) else {
            return;
        };
        if !jpeg(&photo.filename) {
            return;
        }
        if let Some(group) = folder.get_mut(&stem(&photo.filename)) {
            if add {
                group.jpegs.push(photo.key.clone());
            } else {
                group.jpegs.retain(|key| key != &photo.key);
            }
        }
    }

    // Ordinary watcher batches never enroll RAWs. Keep this index current without
    // rebuilding it for each export, screenshot or deletion.
    pub fn watched(&mut self, photo: &PhotoItem, add: bool) {
        if self.generation.is_none() {
            return;
        }
        if crate::scanner::is_raw_extension(Path::new(&photo.filename)) {
            if add {
                self.generation = None;
            } else if let Some(folder) = self.folders.get_mut(&photo.folder_key) {
                if let Some(group) = folder.get_mut(&stem(&photo.filename)) {
                    group.raws.retain(|k| k != &photo.key);
                }
                if let Some(group) = marked_dng_stem(&photo.filename).and_then(|s| folder.get_mut(&s)) {
                    group.marked_dngs.retain(|k| k != &photo.key);
                }
            }
        } else {
            self.change_jpeg(photo, add);
        }
    }

    pub fn advance(&mut self, old: u64) {
        if self.generation == Some(old) {
            self.generation = Some(old.wrapping_add(1));
        }
    }

    fn index_folders<'a>(&mut self, photos: impl Iterator<Item = &'a PhotoItem> + Clone) {
        self.folders.clear();
        for p in photos.clone() {
            if crate::scanner::is_raw_extension(Path::new(&p.filename)) {
                let folder = self.folders.entry(p.folder_key.clone()).or_default();
                folder.entry(stem(&p.filename)).or_default().raws.push(p.key.clone());
                if let Some(base) = marked_dng_stem(&p.filename) {
                    folder.entry(base).or_default().marked_dngs.push(p.key.clone());
                }
            }
        }
        if self.folders.is_empty() {
            return;
        }
        for p in photos {
            self.change_jpeg(p, true);
        }
    }

    pub fn project_indexed(
        &mut self,
        photos: &[PhotoItem],
        generation: u64,
        indices: &mut Vec<usize>,
        index: &HashMap<String, usize>,
    ) {
        if self.generation != Some(generation) {
            self.index_folders(photos.iter());
            self.generation = Some(generation);
        }
        self.visible.clear();
        // A filter or album that exposes just one member must never silently
        // include its hidden counterpart in a destructive action.
        if self.folders.is_empty() {
            return;
        }
        let mut shown = vec![false; photos.len()];
        for &i in indices.iter() {
            shown[i] = true;
        }
        for (raw, jpg) in matched(&self.folders) {
            let (Some(&r), Some(&j)) = (index.get(raw), index.get(jpg)) else {
                continue;
            };
            if shown[r] && shown[j] {
                self.visible.insert(jpg.clone(), raw.clone());
                shown[r] = false;
            }
        }
        indices.retain(|&i| shown[i]);
    }

    #[cfg(test)]
    fn project(&mut self, photos: &[PhotoItem], generation: u64, rows: &mut Vec<usize>) {
        let index = photos
            .iter()
            .enumerate()
            .map(|(i, p)| (p.key.clone(), i))
            .collect();
        self.project_indexed(photos, generation, rows, &index);
    }

    /// The name to show for a photo. A pair adds the RAW's type, as in `IMG_1.JPG / NEF`, to say
    /// that both files are meant.
    pub fn name_of(&self, photo: &PhotoItem) -> String {
        pair_name(&photo.filename, self.visible.get(&photo.key).map(String::as_str))
    }

    /// The other file of the pair that `key`, a JPEG or a RAW, belongs to.
    pub fn partner_of(&self, key: &str) -> Option<&str> {
        self.visible.get(key).map(String::as_str)
            .or_else(|| self.visible.iter().find(|(_, raw)| *raw == key).map(|(jpeg, _)| jpeg.as_str()))
    }

    pub fn trash_targets(&self, keys: &[String]) -> (Vec<String>, bool) {
        (
            self.targets(keys),
            keys.iter().any(|k| self.visible.contains_key(k)),
        )
    }

    /// The pairs among `keys`, as (JPEG, RAW).
    pub fn among(&self, keys: &[String]) -> Vec<(String, String)> {
        keys.iter()
            .filter_map(|key| Some((key.clone(), self.visible.get(key)?.clone())))
            .collect()
    }

    pub fn targets(&self, keys: &[String]) -> Vec<String> {
        if self.visible.is_empty() {
            return keys.to_vec();
        }
        let mut seen = HashSet::new();
        keys.iter()
            .flat_map(|key| std::iter::once(key).chain(self.visible.get(key)))
            .filter(|k| seen.insert(*k))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PhotoSource;
    use crate::tags::{PhotoFlag, TagStore};

    fn photo(key: &str) -> PhotoItem {
        let (folder, name) = key.rsplit_once('/').unwrap();
        PhotoItem {
            key: key.into(),
            filename: name.into(),
            folder_key: folder.into(),
            folder_name: folder.into(),
            source: PhotoSource::Disk(key.into()),
            file_size: 1,
            modified_secs: 1,
            dimensions: None,
            format_label: String::new(),
        }
    }

    #[test]
    fn same_folder_pairs_use_jpeg_and_preserve_unmatched_and_ambiguous_files() {
        let photos = [
            "A/a.1.NEF",
            "A/A.1.jpeg",
            "A/b.DNG",
            "B/b.jpg",
            "A/c.nef",
            "A/c.dng",
            "A/c.jpg",
            "A/d.cr3",
            "A/d.jpg",
            "A/d.JPEG",
            "A/e.arw",
            "A/e.png",
            "B/z.raf",
            "B/z.JPG",
        ]
        .map(photo);
        let mut pairs = Pairs::default();
        let mut all = (0..photos.len()).collect();
        pairs.project(&photos, 1, &mut all);
        // c.jpg goes with the camera's c.nef, and the DNG is a photo of its own.
        assert_eq!(all, [1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 13]);
        assert_eq!(pairs.visible.len(), 3);
        assert_eq!(pairs.visible["A/c.jpg"], "A/c.nef");
        let mut filtered = vec![1, 4, 6, 7, 8];
        pairs.project(&photos, 1, &mut filtered);
        assert_eq!(filtered, [1, 6, 7, 8]);
        assert_eq!(pairs.visible.len(), 1);
    }

    #[test]
    fn pixel_phone_names_pair_only_with_the_same_shot() {
        let photos = [
            "a/PXL_1.RAW-01.COVER.jpg",
            "a/PXL_1.RAW-02.ORIGINAL.dng",
            "a/PXL_2.RAW-01.MP.COVER.jpg",
            "a/PXL_2.RAW-02.ORIGINAL.dng",
            "a/PXL_3.RAW-01.COVER.jpg",
            "a/PXL_4.RAW-02.ORIGINAL.dng",
            "a/PXL_5.RAW-01.COVER-edit.jpg",
            "a/PXL_5.RAW-02.ORIGINAL.dng",
        ]
        .map(photo);
        let mut pairs = Pairs::default();
        let mut rows = (0..photos.len()).collect();
        pairs.project(&photos, 1, &mut rows);
        assert_eq!(rows, [0, 2, 4, 5, 6, 7]);
        assert_eq!(pairs.visible[&photos[0].key], photos[1].key);
    }

    #[test]
    fn dngs_named_with_a_dng_ending_pair_with_the_camera_jpeg() {
        let photos = [
            // The usual case, in any letter case.
            "a/D7000_1 20110805.JPG",
            "a/D7000_1 20110805_dng.dng",
            // The export stays on its own beside the camera's pair.
            "a/two.jpg",
            "a/two_DNG.DNG",
            "a/two_dng.jpg",
            // Only an export: it shares the DNG's full name.
            "a/export_dng.dng",
            "a/export_dng.jpg",
            // The camera's own RAW comes first.
            "a/both.jpg",
            "a/both.nef",
            "a/both_dng.dng",
            // Nothing else is trimmed.
            "a/three.jpg",
            "a/three_dng.nef",
            "a/four.jpg",
            "a/fourdng.dng",
            "a/PXL_1.RAW-01.COVER.jpg",
            "a/PXL_1.RAW-02.ORIGINAL_dng.dng",
            "b/five.jpg",
            "a/five_dng.dng",
        ]
        .map(photo);
        let mut pairs = Pairs::default();
        let mut rows = (0..photos.len()).collect();
        pairs.project(&photos, 1, &mut rows);
        let mut found: Vec<_> = pairs.visible.iter().map(|(j, r)| (j.as_str(), r.as_str())).collect();
        found.sort();
        assert_eq!(found, [
            ("a/D7000_1 20110805.JPG", "a/D7000_1 20110805_dng.dng"),
            ("a/PXL_1.RAW-01.COVER.jpg", "a/PXL_1.RAW-02.ORIGINAL_dng.dng"),
            ("a/both.jpg", "a/both.nef"),
            ("a/export_dng.jpg", "a/export_dng.dng"),
            ("a/two.jpg", "a/two_DNG.DNG"),
        ]);
        assert_eq!(rows, [0, 2, 4, 6, 7, 9, 10, 11, 12, 13, 14, 16, 17]);

        // Deleting the DNG leaves the JPEG on its own.
        pairs.watched(&photos[1], false);
        pairs.advance(1);
        let mut rows = vec![0, 2, 3];
        pairs.project(&photos, 2, &mut rows);
        assert_eq!(rows, [0, 2]);
        assert!(!pairs.visible.contains_key(&photos[0].key));
    }

    #[test]
    fn pairing_follows_local_saves_and_deletes() {
        let mut photos = vec![photo("a/x.nef")];
        let mut pairs = Pairs::default();
        pairs.project(&photos, 0, &mut vec![0]);
        for name in ["a/x.jpg", "a/x.jpeg"] {
            let added = photo(name);
            pairs.watched(&added, true);
            pairs.advance(photos.len() as u64 - 1);
            photos.push(added);
            let mut rows = (0..photos.len()).collect();
            pairs.project(&photos, photos.len() as u64 - 1, &mut rows);
            assert_eq!(pairs.visible.len(), usize::from(photos.len() == 2));
        }
        pairs.watched(&photos.pop().unwrap(), false);
        pairs.advance(2);
        let mut rows = vec![0, 1];
        pairs.project(&photos, 3, &mut rows);
        assert_eq!(rows, [1]);
    }

    #[test]
    fn pair_tags_ratings_flags_and_trash_share_exact_targets() {
        let photos = ["a/f.nef", "a/f.jpg", "a/g.jpg"].map(photo);
        let mut pairs = Pairs::default();
        let selection = [photos[1].key.clone()];
        assert_eq!(pairs.trash_targets(&selection), (selection.to_vec(), false));
        pairs.project(&photos, 1, &mut vec![0, 1, 2]);
        let (keys, confirm_pair) = pairs.trash_targets(&selection);
        assert!(confirm_pair);
        assert_eq!(keys, ["a/f.jpg", "a/f.nef"]);
        assert_eq!(pairs.targets(&keys), keys);
        let targets: Vec<_> = photos.iter().filter(|p| keys.contains(&p.key)).collect();
        let mut store = TagStore::new(false);
        store.add_tags_to_photos(&targets, &["Keeper".into()]);
        for photo in &targets {
            store.set_rating_and_flag(photo, Some(4), Some(PhotoFlag::Picked));
        }
        for p in &photos[..2] {
            assert!(store.photo_has_tag(p, "keeper"));
            assert_eq!(store.rating_and_flag(p), (4, PhotoFlag::Picked));
        }
        assert_eq!(store.remove_tag_from_photos(&targets, "keeper"), 2);
        assert!(!store.photo_has_tag(&photos[2], "keeper"));
        assert_eq!(store.rating_and_flag(&photos[2]), (0, PhotoFlag::None));
    }
}
