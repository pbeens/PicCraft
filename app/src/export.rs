//! Saves resized copies of photos. Originals and existing files are never changed or replaced.

use crate::tags::{canonical_tag_key, PhotoSidecarEntry};
use crate::disk_cache::{apply_rotation, decode_source_for_export, flatten_onto_light_background};
use image::codecs::{jpeg::JpegEncoder, png::PngEncoder};
use image::{imageops::FilterType, DynamicImage, ImageEncoder, ImageFormat};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Sizes offered in the export menus, as the length in pixels of the longest side.
pub const EXPORT_EDGES: &[u32] = &[640, 800, 1024, 1200, 1600, 1920, 2048, 2560, 3840];

/// Stands in for the size when a photo is exported at 100%: its own size, never shrunk.
pub const FULL_SIZE: u32 = 0;

/// The largest size that can be typed in. No photo is enlarged, so anything bigger than a
/// photo's own size only changes the file name.
pub const MAX_CUSTOM_EDGE: u32 = 30_000;

/// Reads a typed export size: a whole number of pixels, with or without `px` after it.
pub fn parse_edge(text: &str) -> Option<u32> {
    let text = text.trim().to_ascii_lowercase();
    let digits = text.strip_suffix("px").unwrap_or(&text).trim_end();
    digits.parse().ok().filter(|edge| (1..=MAX_CUSTOM_EDGE).contains(edge))
}

/// The folder exported copies go into, inside the photo's own folder, until the user picks another.
pub const DEFAULT_EXPORT_FOLDER: &str = "exports";

const JPEG_QUALITY: u8 = 90;
/// Quality for a full-size copy that has to be saved again (it was rotated), so it loses less.
const FULL_SIZE_JPEG_QUALITY: u8 = 95;

/// The folder names the user can save exports in, and the one in use. The built-in
/// `exports` is always on the list; `extra` holds any the user added (for example `Lightroom`).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ExportFolders {
    /// The name in use; empty means `exports`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub current: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<String>,
    /// Save copies in the photo's own folder, beside the original, instead of in a subfolder.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub beside: bool,
}

/// A change to the export folder list, made from a menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderChange {
    Use(String),
    /// Save copies beside the original, in the photo's own folder.
    Beside,
    Add(String),
    Remove(String),
}

impl ExportFolders {
    pub fn is_default(&self) -> bool {
        self.current.is_empty() && self.extra.is_empty() && !self.beside
    }

    /// The folder name to give `export_photos`: empty when copies go beside the original.
    pub fn target(&self) -> &str {
        if self.beside {
            ""
        } else {
            self.current()
        }
    }

    /// The folder name exports go into now.
    pub fn current(&self) -> &str {
        if self.current.is_empty() {
            DEFAULT_EXPORT_FOLDER
        } else {
            &self.current
        }
    }

    /// Every name offered: `exports` first, then the user's own.
    pub fn names(&self) -> Vec<String> {
        std::iter::once(DEFAULT_EXPORT_FOLDER.to_string())
            .chain(self.extra.iter().cloned())
            .collect()
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.names().iter().position(|n| n.eq_ignore_ascii_case(name))
    }

    /// Applies a change. A name that isn't a valid folder name is refused with a message.
    pub fn apply(&mut self, change: FolderChange) -> Result<(), String> {
        match change {
            FolderChange::Beside => self.beside = true,
            FolderChange::Use(name) => {
                self.beside = false;
                if let Some(i) = self.position(&name) {
                    let known = self.names().swap_remove(i);
                    self.current = if i == 0 { String::new() } else { known };
                }
            }
            FolderChange::Add(raw) => {
                let name = crate::file_ops::validate_folder_name(&raw)?;
                self.beside = false;
                match self.position(&name) {
                    Some(0) => self.current.clear(),
                    Some(i) => self.current = self.names().swap_remove(i),
                    None => {
                        self.extra.push(name.clone());
                        self.current = name;
                    }
                }
            }
            FolderChange::Remove(name) => {
                self.extra.retain(|n| !n.eq_ignore_ascii_case(&name));
                if self.current.eq_ignore_ascii_case(&name) {
                    self.current.clear();
                }
            }
        }
        Ok(())
    }
}

/// How many copies Finder is asked to select, since they all go on one command line.
const MAX_REVEALED: usize = 200;

/// A JPEG stores each metadata block in one segment, which cannot hold more than this.
const MAX_JPEG_BLOCK_BYTES: usize = 65_000;

pub struct ExportJob {
    pub path: PathBuf,
    /// Rotation saved in PicCraft, in 90-degree clockwise steps.
    pub rotation: u8,
    /// Tags, rating, caption and so on saved in PicCraft, to give to the copy.
    pub data: PhotoSidecarEntry,
    /// Keywords and people's names PicCraft imported for this photo, including from Picasa.
    pub imported: Vec<String>,
}

/// A saved copy and the data PicCraft should store for it.
pub type ExportedCopy = (PathBuf, PhotoSidecarEntry);

#[derive(Debug, Default)]
pub struct ExportReport {
    pub saved: Vec<PathBuf>,
    /// How many saved photos were already small enough, so were not resized.
    pub kept_small: usize,
    /// File name and reason.
    pub failed: Vec<(String, String)>,
}

impl ExportReport {
    /// Copies to show in File Explorer or Finder afterwards. Only the first folder's, so exporting
    /// photos from many folders opens one window rather than many.
    pub fn copies_to_reveal(&self) -> Vec<PathBuf> {
        let folder = self.saved.first().and_then(|p| p.parent());
        self.saved.iter().filter(|p| p.parent() == folder).take(MAX_REVEALED).cloned().collect()
    }

    /// One-line result for the status bar.
    pub fn summary(&self, edge: u32) -> String {
        let n = self.saved.len();
        let size = if edge == FULL_SIZE { "full size".to_string() } else { format!("{edge} px") };
        let mut out = format!("Exported {} photo{} at {}", n, if n == 1 { "" } else { "s" }, size);
        if let Some(folder) = self.saved.first().and_then(|p| p.parent()) {
            if self.saved.iter().all(|p| p.parent() == Some(folder)) {
                out.push_str(&format!(" to {}", folder.display()));
            } else {
                out.push_str(" to their own folders");
            }
        }
        out.push('.');
        if self.kept_small > 0 {
            out.push_str(&format!(" {} kept at original size (not enlarged).", self.kept_small));
        }
        if let Some((name, reason)) = self.failed.first() {
            out.push_str(&format!(" {} failed ({}: {}).", self.failed.len(), name, reason));
        }
        out
    }
}

/// Exports every job in order, calling `progress` with the number finished so far and, unless it
/// failed, the copy just saved. An empty `folder_name` saves each copy beside its original.
pub fn export_photos(
    jobs: &[ExportJob],
    edge: u32,
    folder_name: &str,
    mut progress: impl FnMut(usize, Option<ExportedCopy>),
) -> ExportReport {
    let mut report = ExportReport::default();
    let mut picasa = HashMap::new();
    for (i, job) in jobs.iter().enumerate() {
        let mut copy = None;
        match export_one(job, edge, folder_name, &mut picasa) {
            Ok((path, data, resized)) => {
                report.saved.push(path.clone());
                copy = Some((path, data));
                if !resized {
                    report.kept_small += 1;
                }
            }
            Err(reason) => {
                let name = job.path.file_name().unwrap_or_default().to_string_lossy().to_string();
                report.failed.push((name, reason));
            }
        }
        progress(i + 1, copy);
    }
    report
}

/// Returns the saved path, its PicCraft data, and whether the photo had to be made smaller.
fn export_one(
    job: &ExportJob,
    edge: u32,
    folder_name: &str,
    picasa: &mut HashMap<PathBuf, HashMap<String, u8>>,
) -> Result<(PathBuf, PhotoSidecarEntry, bool), String> {
    let folder = job.path.parent().ok_or("The photo has no folder")?;
    let picasa_steps = picasa
        .entry(folder.to_path_buf())
        .or_insert_with(|| crate::embedded_keywords::load_picasa_ini_folder(folder).rotations)
        .get(&job.path.file_name().unwrap_or_default().to_string_lossy().to_lowercase())
        .copied()
        .unwrap_or(0);

    // A photo already inside the export folder is saved beside itself, not in exports/exports.
    let in_export_folder = folder
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(folder_name));
    let dest = if in_export_folder || folder_name.is_empty() {
        folder.to_path_buf()
    } else {
        folder.join(folder_name)
    };
    let label = size_label(edge);

    // Full size with nothing to bake in (no rotation, no edits): the copy is the original file,
    // byte for byte, so nothing is lost. Snagit captures are archives and must be drawn out.
    let untouched = edge == FULL_SIZE
        && job.rotation % 4 == 0
        && picasa_steps % 4 == 0
        && !crate::snagit::is_snagx(&job.path);
    if untouched {
        let bytes = fs::read(&job.path).map_err(|e| format!("Could not read the photo: {e}"))?;
        let mut data = job.data.clone();
        keep_unembedded_tags(&mut data, job.imported.iter(), &bytes);
        fs::create_dir_all(&dest).map_err(|e| format!("Could not create {}: {}", dest.display(), e))?;
        let stem = job.path.file_stem().unwrap_or_default().to_string_lossy();
        let ext = job.path.extension().unwrap_or_default().to_string_lossy();
        let path = write_new_file(&dest, &format!("{stem}_{label}"), &ext, &bytes)
            .map_err(|e| format!("Could not save the file: {e}"))?;
        return Ok((path, data, true));
    }

    let source = decode_source_for_export(&job.path).map_err(|e| e.message().to_string())?;
    let mut img = apply_rotation(source.image, (picasa_steps % 4) + (job.rotation % 4));
    let resized = edge != FULL_SIZE && img.width().max(img.height()) > edge;
    if resized {
        img = img.resize(edge, edge, FilterType::Lanczos3);
    }

    let as_png = source.format == Some(ImageFormat::Png) || img.color().has_alpha();
    let quality = if edge == FULL_SIZE { FULL_SIZE_JPEG_QUALITY } else { JPEG_QUALITY };
    let bytes = encode(&img, as_png, quality, source.icc_profile, source.exif.and_then(upright_exif))?;
    let bytes = embed_text_metadata(bytes, as_png, source.xmp.map(upright_xmp), source.iptc.as_deref());

    let mut data = job.data.clone();
    let imported = job.imported.iter().chain(&source.embedded_tags);
    keep_unembedded_tags(&mut data, imported, &bytes);

    fs::create_dir_all(&dest).map_err(|e| format!("Could not create {}: {}", dest.display(), e))?;
    let (stem, ext) = export_name(&job.path, edge, as_png);
    let path = write_new_file(&dest, &stem, &ext, &bytes)
        .map_err(|e| format!("Could not save the file: {e}"))?;
    // A full-size copy was never "kept small", so it is not counted as one.
    Ok((path, data, resized || edge == FULL_SIZE))
}

/// Puts the photo itself on the clipboard, turned the way PicCraft shows it, ready to paste into
/// a document, email or editor.
pub fn copy_image_to_clipboard(path: &Path, rotation: u8) -> Result<(), String> {
    let folder = path.parent().ok_or("The photo has no folder")?;
    let picasa_steps = crate::embedded_keywords::load_picasa_ini_folder(folder)
        .rotations
        .get(&path.file_name().unwrap_or_default().to_string_lossy().to_lowercase())
        .copied()
        .unwrap_or(0);
    let source = decode_source_for_export(path).map_err(|e| e.message().to_string())?;
    let img = apply_rotation(source.image, (picasa_steps % 4) + (rotation % 4)).to_rgba8();
    let (width, height) = (img.width() as usize, img.height() as usize);
    let mut clipboard = arboard::Clipboard::new().map_err(|e| format!("Could not open the clipboard: {e}"))?;
    clipboard
        .set_image(arboard::ImageData { width, height, bytes: std::borrow::Cow::Owned(img.into_raw()) })
        .map_err(|e| format!("Could not copy the photo: {e}"))
}

/// The size as it ends a file name and appears in menus: `1200 px`, or `full size`.
pub fn size_label(edge: u32) -> String {
    if edge == FULL_SIZE {
        "full size".to_string()
    } else {
        format!("{edge} px")
    }
}

/// `IMG_1.JPG` at 1200 becomes `IMG_1_1200 px` and `JPG`. The extension is kept when it still
/// matches the saved format.
fn export_name(source: &Path, edge: u32, as_png: bool) -> (String, String) {
    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    let ext = source.extension().unwrap_or_default().to_string_lossy().to_string();
    let matches_format = match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => !as_png,
        "png" => as_png,
        _ => false,
    };
    let ext = if matches_format {
        ext
    } else if as_png {
        "png".to_string()
    } else {
        "jpg".to_string()
    };
    (format!("{}_{}", stem, size_label(edge)), ext)
}

/// Writes to the first free name (`name.jpg`, `name (1).jpg`, ...). `create_new` makes the check
/// and the creation one step, so an existing file can never be replaced.
fn write_new_file(dir: &Path, stem: &str, ext: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    for n in 0..10_000 {
        let name = if n == 0 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} ({n}).{ext}")
        };
        let path = dir.join(name);
        match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                if let Err(e) = file.write_all(bytes) {
                    drop(file);
                    let _ = fs::remove_file(&path);
                    return Err(e);
                }
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "too many files with the same name",
    ))
}

fn encode(
    img: &DynamicImage,
    as_png: bool,
    quality: u8,
    icc: Option<Vec<u8>>,
    exif: Option<Vec<u8>>,
) -> Result<Vec<u8>, String> {
    let gray = !img.color().has_color() && !img.color().has_alpha();
    let pixels = if gray {
        DynamicImage::ImageLuma8(img.to_luma8())
    } else if as_png && img.color().has_alpha() {
        DynamicImage::ImageRgba8(img.to_rgba8())
    } else {
        DynamicImage::ImageRgb8(flatten_onto_light_background(img))
    };
    // A profile only describes pixels of its own kind. CMYK photos are decoded to RGB, so their
    // profile no longer applies.
    let wanted: &[u8] = if gray { b"GRAY" } else { b"RGB " };
    let icc = icc.filter(|p| p.get(16..20) == Some(wanted));

    let mut out = Vec::new();
    let result = if as_png {
        let mut encoder = PngEncoder::new(&mut out);
        set_metadata(&mut encoder, icc, exif);
        pixels.write_with_encoder(encoder)
    } else {
        let mut encoder = JpegEncoder::new_with_quality(&mut out, quality);
        set_metadata(&mut encoder, icc, exif.filter(|e| e.len() <= MAX_JPEG_BLOCK_BYTES));
        pixels.write_with_encoder(encoder)
    };
    result.map_err(|e| format!("Could not create the image: {e}"))?;
    Ok(out)
}

fn set_metadata(encoder: &mut impl ImageEncoder, icc: Option<Vec<u8>>, exif: Option<Vec<u8>>) {
    if let Some(icc) = icc {
        let _ = encoder.set_icc_profile(icc);
    }
    if let Some(exif) = exif {
        let _ = encoder.set_exif_metadata(exif);
    }
}

/// Adds imported tags that did not make it into the exported file (names from Picasa's own files,
/// or data the new format can't hold) to the copy's PicCraft tags, unless they were hidden.
fn keep_unembedded_tags<'a>(
    data: &mut PhotoSidecarEntry,
    imported: impl Iterator<Item = &'a String>,
    file: &[u8],
) {
    let found = crate::embedded_keywords::extract_embedded_metadata_from_bytes(file);
    let mut seen: HashSet<String> = [&found.keywords, &found.people, &data.tags, &data.hidden_tags]
        .into_iter()
        .flatten()
        .filter_map(|t| canonical_tag_key(t))
        .collect();
    for tag in imported {
        if canonical_tag_key(tag).is_some_and(|key| seen.insert(key)) {
            data.tags.push(tag.clone());
        }
    }
}

/// Adds the original's XMP and IPTC blocks (keywords, people, descriptions, copyright) to an
/// encoded image, which the encoders can't do themselves.
fn embed_text_metadata(
    file: Vec<u8>,
    as_png: bool,
    xmp: Option<Vec<u8>>,
    iptc: Option<&[u8]>,
) -> Vec<u8> {
    let mut blocks = Vec::new();
    let at;
    if as_png {
        at = 33; // Right after the signature and the IHDR chunk.
        if let Some(xmp) = xmp {
            let mut chunk = b"iTXtXML:com.adobe.xmp\0\0\0\0\0".to_vec();
            chunk.extend_from_slice(&xmp);
            blocks.extend_from_slice(&((chunk.len() - 4) as u32).to_be_bytes());
            blocks.extend_from_slice(&chunk);
            blocks.extend_from_slice(&png_crc(&chunk).to_be_bytes());
        }
    } else {
        // After the JFIF and EXIF segments, which readers expect first.
        let mut pos = 2;
        while let Some(&[0xFF, 0xE0 | 0xE1, hi, lo]) = file.get(pos..pos + 4) {
            pos += 2 + u16::from_be_bytes([hi, lo]) as usize;
        }
        at = pos;
        let mut segment = |marker: u8, header: &[u8], body: &[u8]| {
            if header.len() + body.len() <= MAX_JPEG_BLOCK_BYTES {
                blocks.extend_from_slice(&[0xFF, marker]);
                blocks.extend_from_slice(&((header.len() + body.len() + 2) as u16).to_be_bytes());
                blocks.extend_from_slice(header);
                blocks.extend_from_slice(body);
            }
        };
        if let Some(xmp) = xmp {
            segment(0xE1, b"http://ns.adobe.com/xap/1.0/\0", &xmp);
        }
        if let Some(resource) = iptc.and_then(iptc_resource) {
            segment(0xED, b"Photoshop 3.0\0", resource);
        }
    }
    if blocks.is_empty() || at > file.len() {
        return file;
    }
    [&file[..at], &blocks, &file[at..]].concat()
}

/// Finds the IPTC entry among Photoshop resources. The others, such as an old thumbnail, describe
/// the original rather than the copy.
fn iptc_resource(resources: &[u8]) -> Option<&[u8]> {
    let mut rest = resources;
    loop {
        if rest.get(0..4)? != b"8BIM" {
            return None;
        }
        let id = u16::from_be_bytes([*rest.get(4)?, *rest.get(5)?]);
        let name_len = (*rest.get(6)? as usize + 2) & !1;
        let size_at = 6 + name_len;
        let size = u32::from_be_bytes(rest.get(size_at..size_at + 4)?.try_into().ok()?) as usize;
        let end = (size_at + 4).checked_add(size)?;
        if id == 0x0404 {
            return rest.get(..end);
        }
        rest = rest.get(end + (size & 1)..)?;
    }
}

/// Marks the photo as not rotated in its XMP block, without changing the block's length.
fn upright_xmp(mut xmp: Vec<u8>) -> Vec<u8> {
    const NAME: &[u8] = b"tiff:Orientation";
    let mut from = 0;
    while let Some(found) = xmp[from..].windows(NAME.len()).position(|w| w == NAME) {
        from += found + NAME.len();
        // `="6"` or `>6<`
        let value = xmp[from..]
            .iter()
            .position(|b| !matches!(b, b'=' | b'"' | b'\'' | b'>') && !b.is_ascii_whitespace());
        if let Some(digit) = value.and_then(|v| xmp.get_mut(from + v)) {
            if digit.is_ascii_digit() {
                *digit = b'1';
            }
        }
    }
    xmp
}

fn png_crc(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |crc, &byte| {
        (0..8).fold(crc ^ byte as u32, |c, _| (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg()))
    })
}

/// Prepares the original's EXIF block for the exported copy, whose pixels are already upright:
/// marks it as not rotated and disconnects the embedded thumbnail, which shows the old rotation.
/// Returns `None` if the block cannot be read, since keeping it could turn the photo twice.
fn upright_exif(mut exif: Vec<u8>) -> Option<Vec<u8>> {
    let little = match exif.get(0..4)? {
        [0x49, 0x49, 42, 0] => true,
        [0x4d, 0x4d, 0, 42] => false,
        _ => return None,
    };
    let u16_at = |data: &[u8], at: usize| -> Option<u16> {
        let b: [u8; 2] = data.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if little { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
    };
    let b: [u8; 4] = exif.get(4..8)?.try_into().ok()?;
    let ifd = if little { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } as usize;
    let entries = u16_at(&exif, ifd)? as usize;
    let first = ifd + 2;
    // Rewrite the whole entry (type SHORT, count 1, value 1): some programs store 0 or another type.
    let upright: [u8; 10] = if little {
        [3, 0, 1, 0, 0, 0, 1, 0, 0, 0]
    } else {
        [0, 3, 0, 0, 0, 1, 0, 1, 0, 0]
    };
    for entry in (0..entries).map(|i| first + i * 12) {
        if u16_at(&exif, entry) == Some(0x0112) {
            exif.get_mut(entry + 2..entry + 12)?.copy_from_slice(&upright);
        }
    }
    let next_ifd = first + entries * 12;
    if let Some(link) = exif.get_mut(next_ifd..next_ifd + 4) {
        link.fill(0);
    }
    Some(exif)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{metadata::Orientation, ImageDecoder, ImageReader, Rgb, RgbImage};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("piccraft_export_{}_{}", name, std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reads_a_typed_size_and_refuses_anything_else() {
        assert_eq!(parse_edge("1500"), Some(1500));
        assert_eq!(parse_edge(" 1500 PX "), Some(1500));
        assert_eq!(parse_edge("30000"), Some(MAX_CUSTOM_EDGE));
        // 0 stands for full size inside PicCraft, so it must never be accepted as typed.
        for bad in ["", "0", "-5", "12.5", "30001", "1500x1000", "px", "big"] {
            assert_eq!(parse_edge(bad), None, "{bad}");
        }
    }

    fn job(path: &Path, rotation: u8) -> ExportJob {
        ExportJob {
            path: path.to_path_buf(),
            rotation,
            data: PhotoSidecarEntry::default(),
            imported: Vec::new(),
        }
    }

    /// Little-endian EXIF with an orientation, and a link to a (pretend) thumbnail block.
    fn exif_with_orientation(code: u8) -> Vec<u8> {
        let mut e = vec![0x49, 0x49, 42, 0, 8, 0, 0, 0, 1, 0];
        e.extend([0x12, 0x01, 3, 0, 1, 0, 0, 0, code, 0, 0, 0]);
        e.extend([26, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        e
    }

    fn fake_icc(space: &[u8; 4]) -> Vec<u8> {
        let mut p = vec![0u8; 128];
        p[16..20].copy_from_slice(space);
        p
    }

    /// Landscape photo whose left half is red and right half is blue.
    fn write_photo(path: &Path, w: u32, h: u32, orientation: u8, icc: &[u8; 4]) {
        let img = RgbImage::from_fn(w, h, |x, _| if x < w / 2 { Rgb([250, 0, 0]) } else { Rgb([0, 0, 250]) });
        let mut out = Vec::new();
        let mut enc = JpegEncoder::new_with_quality(&mut out, 95);
        set_metadata(&mut enc, Some(fake_icc(icc)), Some(exif_with_orientation(orientation)));
        DynamicImage::ImageRgb8(img).write_with_encoder(enc).unwrap();
        fs::write(path, out).unwrap();
    }

    #[test]
    fn saves_copies_in_the_export_folder_inside_the_photos_folder() {
        let dir = TempDir::new("places");
        let src = dir.0.join("Beach.JPG");
        write_photo(&src, 1500, 1000, 1, b"RGB ");
        let before = fs::read(&src).unwrap();

        let first = export_photos(&[job(&src, 0)], 1200, "exports", |_, _| {});
        assert_eq!(first.saved, [dir.0.join("exports").join("Beach_1200 px.JPG")]);
        assert_eq!(image::image_dimensions(&first.saved[0]).unwrap(), (1200, 800));

        // Every size goes into the same folder, told apart by the end of the name.
        let second = export_photos(&[job(&src, 0)], 640, "exports", |_, _| {});
        assert_eq!(second.saved, [dir.0.join("exports").join("Beach_640 px.JPG")]);

        // Another folder name is made when the user has chosen one.
        let other = export_photos(&[job(&src, 0)], 640, "Lightroom", |_, _| {});
        assert_eq!(other.saved, [dir.0.join("Lightroom").join("Beach_640 px.JPG")]);

        // A photo already in the export folder is saved beside itself, not in exports/exports.
        let again = export_photos(&[job(&first.saved[0], 0)], 640, "Exports", |_, _| {});
        assert_eq!(again.saved, [dir.0.join("exports").join("Beach_1200 px_640 px.JPG")]);

        // Afterwards only the first folder is shown, however many the copies went to.
        let both = ExportReport {
            saved: [first.saved.clone(), other.saved.clone()].concat(),
            ..Default::default()
        };
        assert_eq!(both.copies_to_reveal(), first.saved);
        assert!(ExportReport::default().copies_to_reveal().is_empty());
        assert_eq!(fs::read(&src).unwrap(), before, "the original must not change");
    }

    #[test]
    fn full_size_copies_the_original_unless_it_has_to_be_rotated() {
        let dir = TempDir::new("full");
        let src = dir.0.join("a.jpg");
        write_photo(&src, 900, 600, 6, b"RGB ");
        let original = fs::read(&src).unwrap();

        // Nothing to bake in: the copy is the file itself, byte for byte.
        let report = export_photos(&[job(&src, 0)], FULL_SIZE, "exports", |_, _| {});
        assert_eq!(report.saved, [dir.0.join("exports").join("a_full size.jpg")]);
        assert_eq!(fs::read(&report.saved[0]).unwrap(), original);
        assert!(report.summary(FULL_SIZE).contains("at full size"));
        assert_eq!(report.kept_small, 0);

        // A name already in the folder is never replaced: the next copy is numbered.
        let again = export_photos(&[job(&src, 0)], FULL_SIZE, "exports", |_, _| {});
        assert_eq!(again.saved, [dir.0.join("exports").join("a_full size (1).jpg")]);
        let third = export_photos(&[job(&src, 0)], FULL_SIZE, "exports", |_, _| {});
        assert_eq!(third.saved, [dir.0.join("exports").join("a_full size (2).jpg")]);
        assert_eq!(fs::read(&report.saved[0]).unwrap(), original);

        // A rotation saved in PicCraft has to be baked in, so the copy is saved again, at its own
        // size. The photo is 900x600 turned by its camera (upright: 600x900), then turned once more.
        let rotated = export_photos(&[job(&src, 1)], FULL_SIZE, "exports", |_, _| {});
        assert_eq!(image::image_dimensions(&rotated.saved[0]).unwrap(), (900, 600));
        assert_eq!(rotated.kept_small, 0);
        assert_eq!(fs::read(&src).unwrap(), original, "the original must not change");
    }

    #[test]
    fn export_folder_list_adds_selects_and_removes_names() {
        let mut f = ExportFolders::default();
        assert_eq!(f.current(), "exports");
        assert!(f.is_default());
        f.apply(FolderChange::Add(" Lightroom ".into())).unwrap();
        assert_eq!(f.current(), "Lightroom");
        assert_eq!(f.names(), ["exports", "Lightroom"]);
        // A name already on the list is selected, not added twice.
        f.apply(FolderChange::Add("lightroom".into())).unwrap();
        assert_eq!(f.extra.len(), 1);
        f.apply(FolderChange::Use("Exports".into())).unwrap();
        assert_eq!(f.current(), "exports");
        assert!(f.apply(FolderChange::Add("a/b".into())).is_err());
        assert!(f.apply(FolderChange::Add("  ".into())).is_err());
        f.apply(FolderChange::Use("Lightroom".into())).unwrap();
        f.apply(FolderChange::Remove("Lightroom".into())).unwrap();
        assert!(f.is_default(), "removing the one in use goes back to exports");
        let json = serde_json::to_string(&f).unwrap();
        assert_eq!(json, "{}");
    }

    #[test]
    fn export_beside_the_original_numbers_repeats_and_keeps_the_choice() {
        let mut f = ExportFolders::default();
        f.apply(FolderChange::Beside).unwrap();
        assert!(f.beside && !f.is_default());
        assert_eq!(f.target(), "");
        let json = serde_json::to_string(&f).unwrap();
        assert_eq!(serde_json::from_str::<ExportFolders>(&json).unwrap(), f);
        // Picking a folder name again goes back to a subfolder.
        f.apply(FolderChange::Use("exports".into())).unwrap();
        assert!(!f.beside && f.is_default());
        assert_eq!(f.target(), "exports");

        let dir = TempDir::new("beside");
        let src = dir.0.join("a.jpg");
        write_photo(&src, 900, 600, 1, b"RGB ");
        let first = export_photos(&[job(&src, 0)], 640, "", |_, _| {});
        assert_eq!(first.saved, [dir.0.join("a_640 px.jpg")]);
        let again = export_photos(&[job(&src, 0)], 640, "", |_, _| {});
        assert_eq!(again.saved, [dir.0.join("a_640 px (1).jpg")]);
        let full = export_photos(&[job(&src, 0)], FULL_SIZE, "", |_, _| {});
        assert_eq!(full.saved, [dir.0.join("a_full size.jpg")]);
        assert!(src.is_file(), "the original stays");
        assert!(!dir.0.join("exports").exists());
    }

    #[test]
    fn never_replaces_an_existing_file() {
        let dir = TempDir::new("existing");
        let src = dir.0.join("a.jpg");
        write_photo(&src, 900, 600, 1, b"RGB ");
        fs::create_dir_all(dir.0.join("exports")).unwrap();
        let taken = dir.0.join("exports").join("a_640 px.jpg");
        fs::write(&taken, b"someone's file").unwrap();

        let report = export_photos(&[job(&src, 0)], 640, "exports", |_, _| {});
        assert_eq!(report.saved, [dir.0.join("exports").join("a_640 px (1).jpg")]);
        assert_eq!(fs::read(&taken).unwrap(), b"someone's file");
    }

    #[test]
    fn small_photos_are_not_enlarged() {
        let dir = TempDir::new("small");
        let src = dir.0.join("a.jpg");
        write_photo(&src, 300, 200, 1, b"RGB ");
        let report = export_photos(&[job(&src, 0)], 1200, "exports", |_, _| {});
        assert_eq!(image::image_dimensions(&report.saved[0]).unwrap(), (300, 200));
        assert!(report.summary(1200).contains("1 kept at original size"));
    }

    #[test]
    fn camera_and_saved_rotation_are_applied_once_and_metadata_is_kept() {
        let dir = TempDir::new("rotation");
        let src = dir.0.join("a.jpg");
        // 6 = the camera was turned; shown upright, red ends up at the top.
        write_photo(&src, 900, 600, 6, b"RGB ");

        let out = export_photos(&[job(&src, 0)], 600, "exports", |_, _| {}).saved.remove(0);
        let mut dec = ImageReader::open(&out).unwrap().into_decoder().unwrap();
        assert_eq!(dec.orientation().unwrap(), Orientation::NoTransforms);
        assert_eq!(dec.icc_profile().unwrap().unwrap(), fake_icc(b"RGB "));
        let exif = dec.exif_metadata().unwrap().unwrap();
        assert_eq!(exif[22..26], [0, 0, 0, 0], "the old thumbnail must be disconnected");
        let img = image::open(&out).unwrap().to_rgb8();
        assert_eq!(img.dimensions(), (400, 600));
        assert!(img.get_pixel(200, 50)[0] > 200, "red at the top");

        // A further half turn saved in PicCraft puts red at the bottom.
        let out = export_photos(&[job(&src, 2)], 600, "exports", |_, _| {}).saved.remove(0);
        let img = image::open(&out).unwrap().to_rgb8();
        assert_eq!(img.dimensions(), (400, 600));
        assert!(img.get_pixel(200, 550)[0] > 200, "red at the bottom");
    }

    #[test]
    fn formats_transparency_and_profiles_are_handled() {
        let dir = TempDir::new("formats");
        let clear = dir.0.join("logo.webp");
        image::RgbaImage::from_pixel(800, 400, image::Rgba([10, 20, 30, 0])).save(&clear).unwrap();
        let scan = dir.0.join("scan.tif");
        image::GrayImage::from_pixel(800, 400, image::Luma([90])).save(&scan).unwrap();
        let cmyk = dir.0.join("print.jpg");
        write_photo(&cmyk, 800, 400, 1, b"CMYK");

        let report = export_photos(&[job(&clear, 0), job(&scan, 0), job(&cmyk, 0)], 640, "exports", |_, _| {});
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert_eq!(report.saved[0], dir.0.join("exports").join("logo_640 px.png"));
        assert_eq!(image::open(&report.saved[0]).unwrap().to_rgba8().get_pixel(5, 5)[3], 0);
        assert_eq!(report.saved[1], dir.0.join("exports").join("scan_640 px.jpg"));
        assert_eq!(image::open(&report.saved[1]).unwrap().color(), image::ColorType::L8);
        let mut dec = ImageReader::open(&report.saved[2]).unwrap().into_decoder().unwrap();
        assert!(dec.icc_profile().unwrap().is_none());
    }

    #[test]
    fn one_bad_file_does_not_stop_the_rest() {
        let dir = TempDir::new("bad");
        let bad = dir.0.join("bad.jpg");
        fs::write(&bad, b"not a photo").unwrap();
        let good = dir.0.join("good.jpg");
        write_photo(&good, 900, 600, 1, b"RGB ");

        let mut seen = Vec::new();
        let report = export_photos(&[job(&bad, 0), job(&good, 0)], 640, "exports", |n, copy| seen.push((n, copy.is_some())));
        assert_eq!((report.saved.len(), report.failed.len()), (1, 1));
        assert_eq!(seen, [(1, false), (2, true)]);
        assert!(report.summary(640).contains("1 failed (bad.jpg:"));
    }

    const XMP: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF><rdf:Description tiff:Orientation="6">
        <dc:subject><rdf:Bag><rdf:li>Lake</rdf:li><rdf:li>Secret</rdf:li></rdf:Bag></dc:subject>
        <Iptc4xmpExt:PersonInImage><rdf:Bag><rdf:li>Ann Lee</rdf:li></rdf:Bag></Iptc4xmpExt:PersonInImage>
        </rdf:Description></rdf:RDF></x:xmpmeta>"#;

    /// Photoshop resources: an odd-sized one to skip, then IPTC with the keyword `Summer`.
    fn photoshop_resources() -> Vec<u8> {
        let mut r = b"8BIM\x04\x0c\0\0\0\0\0\x03abc\0".to_vec();
        r.extend_from_slice(b"8BIM\x04\x04\0\0\0\0\0\x0b\x1c\x02\x19\0\x06Summer\0");
        r
    }

    #[test]
    fn embedded_keywords_and_people_are_copied_and_the_rest_become_tags() {
        let dir = TempDir::new("embedded");
        let jpg = dir.0.join("a.jpg");
        write_photo(&jpg, 900, 600, 6, b"RGB ");
        let with_text = embed_text_metadata(
            fs::read(&jpg).unwrap(),
            false,
            Some(XMP.as_bytes().to_vec()),
            Some(&photoshop_resources()),
        );
        fs::write(&jpg, with_text).unwrap();
        let png = dir.0.join("b.png");
        image::RgbImage::from_pixel(800, 400, Rgb([9, 9, 9])).save(&png).unwrap();
        let with_text =
            embed_text_metadata(fs::read(&png).unwrap(), true, Some(XMP.as_bytes().to_vec()), None);
        fs::write(&png, with_text).unwrap();

        let mut jobs = [job(&jpg, 0), job(&png, 0)];
        for j in &mut jobs {
            j.data.tags = vec!["Mine".to_string()];
            j.data.hidden_tags = vec!["Secret".to_string(), "Gone".to_string()];
            j.imported = ["lake", "Picasa Friend", "Gone"].map(String::from).to_vec();
        }
        let mut copies = Vec::new();
        let report = export_photos(&jobs, 640, "exports", |_, c| copies.extend(c));
        assert!(report.failed.is_empty(), "{:?}", report.failed);

        for (i, (path, data)) in copies.iter().enumerate() {
            let meta = crate::embedded_keywords::extract_embedded_metadata(path);
            let expected: &[&str] = if i == 0 { &["Lake", "Secret", "Summer"] } else { &["Lake", "Secret"] };
            assert_eq!(meta.keywords, expected);
            assert_eq!(meta.people, ["Ann Lee"]);
            assert_eq!(meta.xmp_orientation, Some(1));
            assert_eq!(data.tags, ["Mine", "Picasa Friend"]);
            assert_eq!(data.hidden_tags, ["Secret", "Gone"]);
            assert_eq!(image::open(path).unwrap().width().max(image::open(path).unwrap().height()), 640);
        }
    }

    #[test]
    fn keywords_the_new_format_cannot_hold_become_tags() {
        let mut data = PhotoSidecarEntry::default();
        let huge = format!("{XMP}{}", " ".repeat(70_000));
        let jpeg = embed_text_metadata(vec![0xFF, 0xD8, 0xFF, 0xD9], false, Some(huge.into_bytes()), None);
        assert_eq!(jpeg.len(), 4, "too big for a JPEG segment");
        keep_unembedded_tags(&mut data, ["Lake".to_string()].iter(), &jpeg);
        assert_eq!(data.tags, ["Lake"]);
    }

    #[test]
    fn damaged_metadata_blocks_are_ignored() {
        assert!(iptc_resource(b"8BIM").is_none());
        assert!(iptc_resource(b"8BIM\x04\x04\0\0\xff\xff\xff\xff").is_none());
        assert_eq!(upright_xmp(b"tiff:Orientation".to_vec()), b"tiff:Orientation");
        assert_eq!(upright_xmp(b"<tiff:Orientation>8<".to_vec()), b"<tiff:Orientation>1<");
        assert_eq!(png_crc(b"IEND"), 0xAE42_6082);
    }

    #[test]
    fn unreadable_exif_is_dropped() {
        assert!(upright_exif(b"garbage".to_vec()).is_none());
        assert!(upright_exif(vec![0x49, 0x49, 42, 0, 0xFF, 0xFF, 0xFF, 0xFF]).is_none());
    }

    /// Some programs write 0 ("unknown"), which must not cost the photo its date and camera.
    #[test]
    fn exif_with_any_stored_orientation_is_kept() {
        for code in 0..=9 {
            let exif = upright_exif(exif_with_orientation(code)).expect("kept");
            assert_eq!(Orientation::from_exif_chunk(&exif), Some(Orientation::NoTransforms));
        }
        let mut big = vec![0x4d, 0x4d, 0, 42, 0, 0, 0, 8, 0, 1];
        big.extend([0x01, 0x12, 0, 4, 0, 0, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0]);
        let exif = upright_exif(big).expect("kept");
        assert_eq!(Orientation::from_exif_chunk(&exif), Some(Orientation::NoTransforms));
    }
}

#[cfg(test)]
mod clipboard_tests {
    /// Needs a desktop session with a clipboard, so it only runs on request.
    #[test]
    #[ignore]
    fn copies_a_photo_to_the_clipboard() {
        let dir = std::env::temp_dir().join("piccraft-clip-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.png");
        image::RgbaImage::from_pixel(8, 4, image::Rgba([200, 30, 30, 255])).save(&path).unwrap();
        super::copy_image_to_clipboard(&path, 0).unwrap();
    }
}
