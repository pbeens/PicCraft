//! Reads the start of a photo, plus the camera details a TIFF-style file (TIFF, DNG and most RAWs)
//! keeps further in. Such a file starts with a pointer to its index, which can be anywhere: Pixel
//! phones write it after the picture, at the very end.
//!
//! Only the index and the small blocks it points to are read, never the picture. They are added
//! after the start, and the pointers in the returned copy are changed to match.

use std::io::{Read, Seek, SeekFrom};

/// The largest block fetched for one tag. An XMP packet can be large; the rest are tiny.
const MAX_BLOCK_BYTES: u64 = 4 * 1024 * 1024;
/// Everything fetched for one photo.
const MAX_FETCHED_BYTES: usize = 8 * 1024 * 1024;
const MAX_ENTRIES: usize = 512;
const EXIF_IFD: u16 = 0x8769;
const GPS_IFD: u16 = 0x8825;

/// The first `limit` bytes of `file`, with a TIFF's metadata from beyond them. `None` when the
/// file can't be read. A damaged index leaves out what it can't point to.
pub fn read<R: Read + Seek>(file: &mut R, limit: u64) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(0)).ok()?;
    let mut bytes = Vec::new();
    file.by_ref().take(limit).read_to_end(&mut bytes).ok()?;
    let little = match bytes.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return Some(bytes),
    };
    // 43 is BigTIFF, whose index has another layout. A short file has been read whole.
    if (bytes.len() as u64) < limit || bytes.len() < 8 || u16_at(&bytes, 2, little) == Some(43) {
        return Some(bytes);
    }
    let mut head = Head { file, start: bytes.len(), bytes, little };
    head.follow_index(4, true);
    Some(head.bytes)
}

fn u16_at(bytes: &[u8], at: usize, little: bool) -> Option<u16> {
    let b = bytes.get(at..at + 2)?.try_into().ok()?;
    Some(if little { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
}

struct Head<'a, R> {
    file: &'a mut R,
    bytes: Vec<u8>,
    /// Where the start of the file ends and the fetched blocks begin.
    start: usize,
    little: bool,
}

impl<R: Read + Seek> Head<'_, R> {
    fn u32_at(&self, at: usize) -> Option<u32> {
        let b = self.bytes.get(at..at + 4)?.try_into().ok()?;
        Some(if self.little { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
    }

    fn set_u32(&mut self, at: usize, value: u32) {
        let b = if self.little { value.to_le_bytes() } else { value.to_be_bytes() };
        self.bytes[at..at + 4].copy_from_slice(&b);
    }

    /// Makes the pointer at `pointer` lead to its `len` bytes in `self.bytes`, fetching them if
    /// they are beyond the start. Returns where they are.
    fn fetch(&mut self, pointer: usize, len: u64) -> Option<usize> {
        let offset = self.u32_at(pointer)? as u64;
        if offset + len <= self.start as u64 {
            return Some(offset as usize);
        }
        if len > MAX_BLOCK_BYTES || self.bytes.len() - self.start + len as usize > MAX_FETCHED_BYTES {
            return None;
        }
        self.file.seek(SeekFrom::Start(offset)).ok()?;
        let mut block = Vec::new();
        self.file.by_ref().take(len).read_to_end(&mut block).ok()?;
        if block.len() as u64 != len {
            return None;
        }
        if self.bytes.len() % 2 == 1 {
            self.bytes.push(0);
        }
        let at = self.bytes.len();
        self.bytes.extend(block);
        self.set_u32(pointer, at as u32);
        Some(at)
    }

    /// Fetches the index that `pointer` leads to and the blocks its entries point to, with the
    /// camera and GPS indexes when it is the file's first.
    fn follow_index(&mut self, pointer: usize, first: bool) -> Option<()> {
        let offset = self.u32_at(pointer)? as u64;
        let count = if offset + 2 <= self.start as u64 {
            u16_at(&self.bytes, offset as usize, self.little)?
        } else {
            self.file.seek(SeekFrom::Start(offset)).ok()?;
            let mut b = [0u8; 2];
            self.file.read_exact(&mut b).ok()?;
            u16_at(&b, 0, self.little)?
        } as usize;
        if count == 0 || count > MAX_ENTRIES {
            return None;
        }
        let index = self.fetch(pointer, 2 + count as u64 * 12)?;
        if index >= self.start {
            // The pointer to a next index, which isn't wanted.
            self.bytes.extend([0; 4]);
        }
        for entry in (0..count).map(|i| index + 2 + i * 12) {
            let tag = u16_at(&self.bytes, entry, self.little)?;
            let size: u64 = match u16_at(&self.bytes, entry + 2, self.little)? {
                1 | 2 | 6 | 7 => 1,
                3 | 8 => 2,
                4 | 9 | 11 | 13 => 4,
                5 | 10 | 12 => 8,
                _ => continue,
            };
            let len = size * self.u32_at(entry + 4)? as u64;
            if first && matches!(tag, EXIF_IFD | GPS_IFD) {
                self.follow_index(entry + 8, false);
            } else if len > 4 {
                self.fetch(entry + 8, len);
            }
        }
        Some(())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::Cursor;

    /// `tiff` with its index, and all it points to, after `gap` bytes of picture, as Pixel phones
    /// write DNGs.
    pub fn index_at_the_end(tiff: &[u8], gap: usize) -> Vec<u8> {
        let little = tiff.starts_with(b"II");
        let u32_at = |b: &[u8], at: usize| {
            let v = b[at..at + 4].try_into().unwrap();
            if little { u32::from_le_bytes(v) } else { u32::from_be_bytes(v) }
        };
        let mut out = tiff[..8].to_vec();
        out.resize(8 + gap, 0x55);
        out.extend_from_slice(&tiff[8..]);
        let shift = |b: &mut Vec<u8>, at: usize| {
            let v = u32_at(b, at) + gap as u32;
            b[at..at + 4].copy_from_slice(&if little { v.to_le_bytes() } else { v.to_be_bytes() });
            v as usize
        };
        let mut indexes = vec![shift(&mut out, 4)];
        while let Some(index) = indexes.pop() {
            for i in 0..u16_at(&out, index, little).unwrap() as usize {
                let entry = index + 2 + i * 12;
                let tag = u16_at(&out, entry, little).unwrap();
                let size = [0, 1, 1, 2, 4, 8, 1, 1, 2, 4, 8, 4, 8][u16_at(&out, entry + 2, little).unwrap() as usize];
                if matches!(tag, EXIF_IFD | GPS_IFD) {
                    indexes.push(shift(&mut out, entry + 8));
                } else if size * u32_at(&out, entry + 4) > 4 {
                    shift(&mut out, entry + 8);
                }
            }
        }
        out
    }

    fn sample() -> craft_metadata::Metadata {
        craft_metadata::Metadata {
            make: Some("Google".into()),
            model: Some("Pixel 6 Pro".into()),
            f_number: Some(1.85),
            focal_length: Some(6.81),
            exposure_time: Some(1.0 / 500.0),
            iso: Some(44),
            gps: Some(craft_metadata::Gps { latitude: 43.6532, longitude: -79.3832, altitude: None }),
            ..Default::default()
        }
    }

    #[test]
    fn finds_an_index_at_the_end_of_the_file() {
        let tiff = craft_metadata::write_exif(&sample());
        let whole = craft_metadata::extract(&tiff);
        assert_eq!(whole.iso, Some(44), "the sample itself can be read");
        let file = index_at_the_end(&tiff, 100_000);
        assert_eq!(craft_metadata::extract(&file[..4096]).iso, None, "the start alone says nothing");
        let head = read(&mut Cursor::new(&file), 4096).unwrap();
        assert!(head.len() < 8192, "the picture isn't read: {}", head.len());
        assert_eq!(craft_metadata::extract(&head), whole);
    }

    #[test]
    fn leaves_other_files_and_short_ones_as_they_are() {
        let tiff = craft_metadata::write_exif(&sample());
        assert_eq!(read(&mut Cursor::new(&tiff), 1 << 20).unwrap(), tiff);
        let jpeg = [&[0xFF, 0xD8][..], &[7; 9000]].concat();
        assert_eq!(read(&mut Cursor::new(&jpeg), 4096).unwrap(), jpeg[..4096]);
    }

    /// Cut-off or nonsense files must neither fail nor read endlessly.
    #[test]
    fn survives_damaged_files() {
        let file = index_at_the_end(&craft_metadata::write_exif(&sample()), 10_000);
        for cut in (9_000..file.len()).step_by(7) {
            let head = read(&mut Cursor::new(&file[..cut]), 4096).unwrap();
            craft_metadata::extract(&head);
        }
        for value in [0u8, 1, 0x7F, 0xFF] {
            let mut bad = file.clone();
            let start = 10_008.min(bad.len());
            bad[start..].iter_mut().step_by(3).for_each(|b| *b = value);
            assert!(read(&mut Cursor::new(&bad), 4096).unwrap().len() <= 4096 + MAX_FETCHED_BYTES + 4096);
        }
    }

    /// Prints what PicCraft reads from the files in `PICCRAFT_RAW_SAMPLES`, without changing them.
    #[test]
    #[ignore]
    fn inspect_details_of_samples() {
        for path in std::env::split_paths(&std::env::var_os("PICCRAFT_RAW_SAMPLES").unwrap()) {
            let started = std::time::Instant::now();
            let details = crate::photo_details::read(&path);
            let took = started.elapsed();
            let meta = crate::embedded_keywords::extract_embedded_metadata(&path);
            println!("{}: line={:?} lens={:?} gps={} date={:?} camera={:?} orientation={:?} keywords={} in {took:?}",
                path.file_name().unwrap().to_string_lossy(), details.camera_line, details.lens, details.gps.is_some(),
                meta.date_taken, meta.camera, meta.exif_orientation, meta.keywords.len());
        }
    }
}
