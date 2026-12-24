//! Display-only pairing. No directory reads and no changes to photo identities.
use crate::model::PhotoItem;
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Default)]
struct Group {
    raws: Vec<String>,
    jpegs: Vec<String>,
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
            } else if let Some(group) = self
                .folders
                .get_mut(&photo.folder_key)
                .and_then(|f| f.get_mut(&stem(&photo.filename)))
            {
                group.raws.retain(|k| k != &photo.key);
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

    pub fn project_indexed(
        &mut self,
        photos: &[PhotoItem],
        generation: u64,
        indices: &mut Vec<usize>,
        index: &HashMap<String, usize>,
    ) {
        if self.generation != Some(generation) {
            self.folders.clear();
            for p in photos {
                if crate::scanner::is_raw_extension(Path::new(&p.filename)) {
                    self.folders
                        .entry(p.folder_key.clone())
                        .or_default()
                        .entry(stem(&p.filename))
                        .or_default()
                        .raws
                        .push(p.key.clone());
                }
            }
            for p in photos {
                self.change_jpeg(p, true);
            }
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
        for group in self.folders.values().flat_map(|f| f.values()) {
            if let ([raw], [jpg]) = (&group.raws[..], &group.jpegs[..]) {
                let (Some(&r), Some(&j)) = (index.get(raw), index.get(jpg)) else {
                    continue;
                };
                if shown[r] && shown[j] {
                    self.visible.insert(jpg.clone(), raw.clone());
                    shown[r] = false;
                }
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

    pub fn trash_targets(&self, keys: &[String]) -> (Vec<String>, bool) {
        (
            self.targets(keys),
            keys.iter().any(|k| self.visible.contains_key(k)),
        )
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
        assert_eq!(all, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13]);
        assert_eq!(pairs.visible.len(), 2);
        let mut filtered = vec![1, 4, 6, 7, 8];
        pairs.project(&photos, 1, &mut filtered);
        assert_eq!(filtered, [1, 4, 6, 7, 8]);
        assert!(pairs.visible.is_empty());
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
