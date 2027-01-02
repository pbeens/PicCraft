//! Saves resized copies of photos. Originals and existing files are never changed or replaced.

use crate::tags::{canonical_tag_key, PhotoSidecarEntry};
use crate::disk_cache::{apply_rotation, decode_original_for_export, decode_source_for_export, flatten_onto_light_background, ExportSource};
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
    /// Leave GPS positions and place names out of exported copies.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub remove_location: bool,
}

/// A change to the export folder list, made from a menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderChange {
    Use(String),
    /// Save copies beside the original, in the photo's own folder.
    Beside,
    Add(String),
    Remove(String),
    RemoveLocation(bool),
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
            FolderChange::RemoveLocation(remove) => self.remove_location = remove,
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
    /// What the edits are drawn on, when that isn't the photo's own file, and how many quarter turns
    /// bring it to the way the photo is shown.
    pub original: Option<(PathBuf, u8)>,
    /// Rotation saved in PicCraft, in 90-degree clockwise steps.
    pub rotation: u8,
    /// Tags, rating, caption and so on saved in PicCraft, to give to the copy.
    pub data: PhotoSidecarEntry,
    /// Keywords and people's names PicCraft imported for this photo, including from Picasa.
    pub imported: Vec<String>,
    /// Leave the GPS position and place names out of the copy.
    pub remove_location: bool,
    /// Which RAW formats are shown with the camera's own picture, so the copy looks the same.
    pub camera_previews: crate::raw_settings::CameraPreviews,
    /// The photo is this virtual version, whose edits and original are above.
    pub version: Option<ExportVersion>,
    /// Made in the Edit panel. The copy gets them, and the original never does.
    pub edits: Option<Box<crate::photo_edit::Edits>>,
}

/// What an exported copy of a virtual version needs besides the edits.
pub struct ExportVersion {
    pub name: String,
    /// Quarter turns clockwise for the finished picture.
    pub after: u8,
    /// Why it can't be drawn, if its edits can't be read. The plain photo must not go out instead.
    pub problem: Option<String>,
}

impl ExportJob {
    /// Makes the copy look like a version of the photo.
    pub fn as_version(mut self, name: &str, look: Result<crate::saved_edits::Look, String>) -> Self {
        let name = name.to_string();
        match look {
            Ok(look) => {
                self.version = Some(ExportVersion { name, after: look.after, problem: None });
                self.original = Some((look.original, look.turn));
                self.edits = Some(Box::new(look.edits));
            }
            Err(problem) => {
                self.version = Some(ExportVersion { name, after: 0, problem: Some(problem) });
                self.edits = Some(Box::default());
            }
        }
        self
    }

    /// How a photo that isn't written to looks with its saved edits, if nothing else was asked for.
    fn own_look(&self, turned: u8) -> Option<crate::saved_edits::Look> {
        if self.edits.is_some() || self.version.is_some() { return None; }
        crate::saved_edits::own_look(&self.path, turned)
    }

    /// The photo upright, with its longest side about `edge`, or as large as it is.
    fn picture(&self, edge: u32, turned: u8) -> Result<ExportSource, String> {
        if let Some(problem) = self.version.as_ref().and_then(|v| v.problem.clone()) { return Err(problem); }
        if let Some(look) = self.own_look(turned) {
            let mut source = edited(&look.original, look.turn, &look.edits, edge, &self.camera_previews)?;
            source.image = apply_rotation(source.image, look.after);
            return Ok(source);
        }
        let mut source = match (&self.edits, &self.original) {
            (Some(edits), Some((original, turn))) => edited(original, *turn, edits, edge, &self.camera_previews)?,
            (Some(edits), None) => edited(&self.path, turned, edits, edge, &self.camera_previews)?,
            (None, _) => {
                let mut source = decode_source_for_export(&self.path, edge, &self.camera_previews).map_err(|e| e.message().to_string())?;
                source.image = apply_rotation(source.image, turned);
                source
            }
        };
        if let Some(version) = &self.version { source.image = apply_rotation(source.image, version.after); }
        Ok(source)
    }
}

/// Draws a version, or a photo with edits that its file doesn't have, for the screen, with its longest side about `edge`. Also returns the size it has
/// when it isn't made smaller.
pub(crate) fn version_picture(
    look: &crate::saved_edits::Look,
    edge: u32,
    previews: &crate::raw_settings::CameraPreviews,
) -> Result<(DynamicImage, (u32, u32)), String> {
    let source = edited(&look.original, look.turn, &look.edits, edge, previews)?;
    let turn = |(w, h): (u32, u32), quarters: u8| if quarters % 2 == 1 { (h, w) } else { (w, h) };
    let (w, h) = edited_size(turn(source.full_size, look.turn), &look.edits);
    let image = crate::color_profile::to_srgb(source.image, source.icc_profile.as_deref());
    Ok((apply_rotation(image, look.after), turn((w as u32, h as u32), look.after)))
}

/// The size a photo of this size comes out at, with its crop and frame.
fn edited_size((w, h): (u32, u32), edits: &crate::photo_edit::Edits) -> (usize, usize) {
    let [x0, y0, x1, y1] = edits.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let part = |share: f32, side: u32| ((share * side as f32) as usize).max(1);
    let (w, h) = (part(x1 - x0, w), part(y1 - y0, h));
    edits.frame.as_ref().map_or((w, h), |f| crate::photo_edit::framed_size(w, h, f))
}

/// The most pixels that can be edited at full size. Each one needs about 50 bytes while it is worked on.
const MOST_EDITED_PIXELS: u64 = 64_000_000;

/// A saved copy and the data PicCraft should store for it.
pub type ExportedCopy = (PathBuf, PhotoSidecarEntry);

#[derive(Debug, Default)]
pub struct ExportReport {
    pub saved: Vec<PathBuf>,
    /// How many saved photos were already small enough, so were not resized.
    pub kept_small: usize,
    /// The copies were saved without location details.
    pub location_removed: bool,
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
        if self.location_removed && n > 0 {
            out.push_str(" Location details were left out.");
        }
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
    progress: impl FnMut(usize, Option<ExportedCopy>),
) -> ExportReport {
    export_photos_at(jobs, edge, folder_name, None, progress)
}

/// Exports into one explicit managed directory. Used by smart albums; unlike the normal export
/// menu this does not create a folder beside each source photo.
pub fn export_photos_to_directory(
    jobs: &[ExportJob],
    edge: u32,
    destination: &Path,
    progress: impl FnMut(usize, Option<ExportedCopy>),
) -> ExportReport {
    export_photos_at(jobs, edge, "", Some(destination), progress)
}

fn export_photos_at(
    jobs: &[ExportJob],
    edge: u32,
    folder_name: &str,
    destination: Option<&Path>,
    mut progress: impl FnMut(usize, Option<ExportedCopy>),
) -> ExportReport {
    let mut report = ExportReport {
        location_removed: jobs.iter().any(|job| job.remove_location),
        ..ExportReport::default()
    };
    let mut picasa = HashMap::new();
    for (i, job) in jobs.iter().enumerate() {
        let mut copy = None;
        match export_one(job, edge, folder_name, destination, &mut picasa) {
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
    destination: Option<&Path>,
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
    let dest = if let Some(destination) = destination {
        destination.to_path_buf()
    } else if in_export_folder || folder_name.is_empty() {
        folder.to_path_buf()
    } else {
        folder.join(folder_name)
    };
    let label = size_label(edge);

    // Saved edits that the file doesn't have are drawn. If they are missing, an earlier PicCraft may
    // have left a finished picture.
    let finished = if job.edits.is_none() { crate::saved_edits::stand_in(&job.path) } else { None };
    let read = finished.as_deref().unwrap_or(&job.path);

    // Full size with nothing to bake in (no rotation, no edits): the copy is the original file,
    // byte for byte, so nothing is lost. Snagit captures are archives and must be drawn out.
    // Removing the location needs a fresh copy too: the original bytes can hold it in places
    // PicCraft doesn't edit, such as a phone's motion-photo video.
    let untouched = edge == FULL_SIZE
        && job.edits.is_none()
        && job.own_look(0).is_none()
        && !job.remove_location
        && job.rotation % 4 == 0
        && picasa_steps % 4 == 0
        && !crate::snagit::is_snagx(read)
        // A copy is for sharing, and few programs open a RAW. Not all of them open a HEIC photo.
        && !crate::scanner::is_raw_extension(read)
        && !crate::heic::is_heic(&crate::disk_cache::file_start(read));
    if untouched {
        let bytes = fs::read(read).map_err(|e| format!("Could not read the photo: {e}"))?;
        let mut data = job.data.clone();
        keep_unembedded_tags(&mut data, job.imported.iter(), &bytes);
        fs::create_dir_all(&dest).map_err(|e| format!("Could not create {}: {}", dest.display(), e))?;
        let stem = job.path.file_stem().unwrap_or_default().to_string_lossy();
        let ext = read.extension().unwrap_or_default().to_string_lossy();
        let path = write_new_file(&dest, &format!("{stem}_{label}"), &ext, &bytes)
            .map_err(|e| format!("Could not save the file: {e}"))?;
        return Ok((path, data, true));
    }

    let turned = (picasa_steps % 4) + (job.rotation % 4);
    let source = job.picture(edge, turned)?;
    let mut img = source.image;
    let resized = edge != FULL_SIZE && img.width().max(img.height()) > edge;
    if resized {
        img = img.resize(edge, edge, FilterType::Lanczos3);
    }

    let as_png = source.format == Some(ImageFormat::Png) || img.color().has_alpha();
    let quality = if edge == FULL_SIZE { FULL_SIZE_JPEG_QUALITY } else { JPEG_QUALITY };
    // Only these three blocks reach the copy, so these are all that need cleaning.
    let mut exif = source.exif.and_then(upright_exif);
    let mut xmp = source.xmp.map(upright_xmp);
    let mut iptc = source.iptc;
    if job.remove_location {
        exif = exif.and_then(exif_without_location);
        xmp = xmp.and_then(xmp_without_location);
        iptc = iptc.as_deref().and_then(iptc_without_location);
    }
    let bytes = encode(&img, as_png, quality, source.icc_profile, exif)?;
    let bytes = embed_text_metadata(bytes, as_png, xmp, iptc.as_deref());

    let mut data = job.data.clone();
    let imported = job.imported.iter().chain(&source.embedded_tags);
    keep_unembedded_tags(&mut data, imported, &bytes);

    fs::create_dir_all(&dest).map_err(|e| format!("Could not create {}: {}", dest.display(), e))?;
    let (mut stem, ext) = export_name(&job.path, edge, as_png);
    if job.edits.is_some() {
        let name = job.path.file_stem().unwrap_or_default().to_string_lossy();
        stem = match &job.version {
            Some(version) => format!("{name} - {}_{}", version.name, size_label(edge)),
            None => format!("{name}_edited_{}", size_label(edge)),
        };
    }
    let path = write_new_file(&dest, &stem, &ext, &bytes)
        .map_err(|e| format!("Could not save the file: {e}"))?;
    // A full-size copy was never "kept small", so it is not counted as one.
    Ok((path, data, resized || edge == FULL_SIZE))
}

/// A photo as PicCraft shows it, for a collage or a web page: upright, with its longest side at most
/// `edge`. Its color profile comes with it, and nothing else about the photo.
pub(crate) fn picture_for_page(job: &ExportJob, edge: u32) -> Result<(DynamicImage, Option<Vec<u8>>), String> {
    let folder = job.path.parent().ok_or("The photo has no folder")?;
    let picasa_steps = crate::embedded_keywords::load_picasa_ini_folder(folder)
        .rotations
        .get(&job.path.file_name().unwrap_or_default().to_string_lossy().to_lowercase())
        .copied()
        .unwrap_or(0);
    let source = job.picture(edge, (picasa_steps % 4) + (job.rotation % 4))?;
    let mut img = source.image;
    if edge != FULL_SIZE && img.width().max(img.height()) > edge {
        img = img.resize(edge, edge, FilterType::Lanczos3);
    }
    Ok((img, source.icc_profile))
}

/// The original turned as it is shown, with the edits drawn at the size it is saved at.
fn edited(
    original: &Path,
    turn: u8,
    edits: &crate::photo_edit::Edits,
    edge: u32,
    previews: &crate::raw_settings::CameraPreviews,
) -> Result<ExportSource, String> {
    let denoise = edits.raw_denoise;
    // Cleaned at full size, so it is needed at that size to mix with.
    let read_edge = if denoise > 0.0 { FULL_SIZE } else { edge };
    let mut source = decode_original_for_export(original, read_edge, &previews.starting_from(edits.camera_start))
        .map_err(|e| e.message().to_string())?;
    if denoise > 0.0 && !source.from_camera && crate::scanner::is_raw_extension(original) {
        let clean = crate::raw_denoise::clean(original, &Default::default())?;
        source.image = DynamicImage::ImageRgb8(crate::raw_denoise::mix(source.image.into_rgb8(), &clean.image, denoise));
    }
    if !source.image.color().has_color() {
        // The finished picture has color, which a profile for black and white can't describe.
        source.image = crate::color_profile::to_srgb(source.image, source.icc_profile.take().as_deref());
    }
    source.image = apply_edits(apply_rotation(source.image, turn), edits, edge)?;
    Ok(source)
}

/// A file with the edits in it, at full size and with what the original says about the photo, turned
/// back by `back` quarters. A PNG stays one.
pub(crate) fn edited_file(
    original: &Path,
    turn: u8,
    edits: &crate::photo_edit::Edits,
    previews: &crate::raw_settings::CameraPreviews,
    back: u8,
) -> Result<Vec<u8>, String> {
    let source = edited(original, turn, edits, FULL_SIZE, previews)?;
    let as_png = source.format == Some(ImageFormat::Png);
    let exif = source.exif.and_then(upright_exif);
    let xmp = source.xmp.map(upright_xmp);
    let img = apply_rotation(source.image, (4 - back % 4) % 4);
    let bytes = encode(&img, as_png, FULL_SIZE_JPEG_QUALITY, source.icc_profile, exif)?;
    Ok(embed_text_metadata(bytes, as_png, xmp, source.iptc.as_deref()))
}

/// The whole edited picture, drawn again at the size it is saved at. It can come out a little larger
/// than `edge`, when a frame goes round it.
fn apply_edits(img: DynamicImage, edits: &crate::photo_edit::Edits, edge: u32) -> Result<DynamicImage, String> {
    use crate::photo_edit::Pixels;
    const TOO_LARGE: &str = "This photo is too large to edit at full size. Choose a size in pixels instead";
    let mut img = flatten_onto_light_background(&img);
    let [x0, y0, x1, y1] = edits.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let kept = ((x1 - x0) * img.width() as f32).max((y1 - y0) * img.height() as f32);
    let mut scale = 1.0;
    if edge != FULL_SIZE && kept > edge as f32 {
        // Made smaller first, which is much faster and gives the same look.
        let part = edge as f32 / kept;
        scale = part;
        let size = [img.width(), img.height()].map(|v| ((v as f32 * part).round() as u32).max(1));
        img = image::imageops::resize(&img, size[0], size[1], FilterType::Lanczos3);
    }
    if u64::from(img.width()) * u64::from(img.height()) > MOST_EDITED_PIXELS {
        return Err(TOO_LARGE.into());
    }
    // A print of another shape can be much larger than the photo on it.
    let (w, h) = edited_size((img.width(), img.height()), edits);
    if (w * h) as u64 > 2 * MOST_EDITED_PIXELS {
        return Err(TOO_LARGE.into());
    }
    let mut pixels = Pixels::from_image(&img);
    drop(img);
    if crate::noise_reduction::in_use(&edits.tune) {
        pixels = crate::noise_reduction::reduce_own(pixels, &edits.tune, scale, None);
    }
    let out = crate::photo_edit::render_own(pixels, edits);
    let mut picture = out.pixels;
    if let Some(frame) = &edits.frame {
        let all = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(picture.w as f32, picture.h as f32));
        if let Some(spot) = crate::ui::caption_fonts::Spot::on(frame, all, out.inner) {
            crate::ui::caption_fonts::stamp(&mut picture, spot, &frame.caption);
        }
    }
    let bytes = picture.to_rgb8().into_flattened();
    image::RgbImage::from_raw(picture.w as u32, picture.h as u32, bytes)
        .map(DynamicImage::ImageRgb8)
        .ok_or_else(|| "The edited picture could not be made".into())
}

/// Puts the photo itself on the clipboard, turned the way PicCraft shows it, ready to paste into
/// a document, email or editor.
pub fn copy_image_to_clipboard(job: &ExportJob) -> Result<(), String> {
    let (img, icc) = picture_for_page(job, FULL_SIZE)?;
    // The clipboard holds no profile.
    let img = crate::color_profile::to_srgb(img, icc.as_deref()).to_rgba8();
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
pub(crate) fn write_new_file(dir: &Path, stem: &str, ext: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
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

pub(crate) fn encode(
    img: &DynamicImage,
    as_png: bool,
    quality: u8,
    icc: Option<Vec<u8>>,
    exif: Option<Vec<u8>>,
) -> Result<Vec<u8>, String> {
    let gray = !img.color().has_color() && !img.color().has_alpha();
    let see_through = !img.color().has_color() && img.color().has_alpha();
    // Saved as RGB, so a profile for black and white can't go with it.
    let converted = see_through.then(|| crate::color_profile::to_srgb(img.clone(), icc.as_deref()));
    let img = converted.as_ref().unwrap_or(img);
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
pub(crate) fn keep_unembedded_tags<'a>(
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

/// Removes the GPS position from EXIF, and any XMP or IPTC block stored inside it, blanking the
/// bytes. `None`, dropping the whole block, when it can't be read well enough to be sure.
fn exif_without_location(mut exif: Vec<u8>) -> Option<Vec<u8>> {
    /// GPS, XMP, IPTC and Photoshop resources.
    const UNWANTED: [u16; 4] = [0x8825, 0x02BC, 0x83BB, 0x8649];
    let little = match exif.get(0..4)? {
        [0x49, 0x49, 42, 0] => true,
        [0x4D, 0x4D, 0, 42] => false,
        _ => return None,
    };
    let u16_at = |data: &[u8], at: usize| -> Option<u16> {
        let b: [u8; 2] = data.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if little { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
    };
    let u32_at = |data: &[u8], at: usize| -> Option<usize> {
        let b: [u8; 4] = data.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if little { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } as usize)
    };
    // Blanks what an entry points at, when its value is too long to sit in the entry.
    let blank_value = |data: &mut Vec<u8>, entry: usize| -> Option<()> {
        let size = match u16_at(data, entry + 2)? {
            1 | 2 | 6 | 7 => 1,
            3 | 8 => 2,
            4 | 9 | 11 => 4,
            5 | 10 | 12 => 8,
            _ => return None,
        };
        let length = u32_at(data, entry + 4)?.checked_mul(size)?;
        if length > 4 {
            let at = u32_at(data, entry + 8)?;
            data.get_mut(at..at.checked_add(length)?)?.fill(0);
        }
        Some(())
    };

    let ifd = u32_at(&exif, 4)?;
    let mut entries = u16_at(&exif, ifd)? as usize;
    let first = ifd.checked_add(2)?;
    let mut i = 0;
    while i < entries {
        let entry = first + i * 12;
        let tag = u16_at(&exif, entry)?;
        if !UNWANTED.contains(&tag) {
            i += 1;
            continue;
        }
        if tag == 0x8825 {
            let gps = u32_at(&exif, entry + 8)?;
            let count = u16_at(&exif, gps)? as usize;
            for j in 0..count {
                blank_value(&mut exif, gps + 2 + j * 12)?;
            }
            exif.get_mut(gps..gps + 2 + count * 12)?.fill(0);
        } else {
            blank_value(&mut exif, entry)?;
        }
        // Close the gap: the later entries and the link to the next block move up.
        let end = first + entries * 12 + 4;
        if end > exif.len() {
            return None;
        }
        exif.copy_within(entry + 12..end, entry);
        exif[end - 12..end].fill(0);
        entries -= 1;
        let count = entries as u16;
        let count = if little { count.to_le_bytes() } else { count.to_be_bytes() };
        exif.get_mut(ifd..ifd + 2)?.copy_from_slice(&count);
    }
    Some(exif)
}

/// Removes GPS and place names from an XMP packet, keeping the rest. `None`, dropping the whole
/// packet, when that can't be confirmed.
fn xmp_without_location(xmp: Vec<u8>) -> Option<Vec<u8>> {
    const LOCATION: &[&str] = &[
        "exif:GPS*",
        "exifEX:GPS*",
        "photoshop:City",
        "photoshop:State",
        "photoshop:Country",
        "Iptc4xmpCore:Location",
        "Iptc4xmpCore:CountryCode",
        "Iptc4xmpExt:LocationShown",
        "Iptc4xmpExt:LocationCreated",
    ];
    const NOTHING: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about=""/></rdf:RDF></x:xmpmeta>"#;
    let text = String::from_utf8(xmp).ok()?;
    let rules = craft_metadata::MergeRules { owned: LOCATION, ..Default::default() };
    let cleaned = craft_metadata::merge_xmp(&text, NOTHING, rules).ok()?;
    let left = craft_metadata::parse_xmp(&cleaned).ok()?;
    (!left.has_location_metadata()).then(|| cleaned.into_bytes())
}

/// Removes the place names from IPTC, given and returned as Photoshop resources. `None`,
/// dropping the block, when it can't be read.
fn iptc_without_location(resources: &[u8]) -> Option<Vec<u8>> {
    /// Content location code and name, city, sublocation, state, country code and country.
    const PLACES: [u8; 7] = [26, 27, 90, 92, 95, 100, 101];
    let resource = iptc_resource(resources)?;
    let data_at = 6 + ((*resource.get(6)? as usize + 2) & !1) + 4;
    let mut rest = resource.get(data_at..)?;
    let mut kept = Vec::new();
    while let [0x1C, record, dataset, high, low, ..] = *rest {
        let length = u16::from_be_bytes([high, low]);
        if length & 0x8000 != 0 {
            return None;
        }
        let end = 5 + length as usize;
        let whole = rest.get(..end)?;
        if record != 2 || !PLACES.contains(&dataset) {
            kept.extend_from_slice(whole);
        }
        rest = &rest[end..];
    }
    // Anything but padding here means the block wasn't understood.
    if rest.iter().any(|&b| b != 0) {
        return None;
    }
    let mut out = resource.get(..data_at - 4)?.to_vec();
    out.extend_from_slice(&(kept.len() as u32).to_be_bytes());
    out.extend_from_slice(&kept);
    if kept.len() % 2 == 1 {
        out.push(0);
    }
    Some(out)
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
pub(crate) mod tests {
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

    /// `small_dng` with a plain red picture of this size, like the one a camera stores in a RAW.
    pub(crate) fn dng_with_camera_picture(width: u16, height: u16, picture: (u32, u32)) -> Vec<u8> {
        let mut out = small_dng(width, height);
        let mut jpg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpg).encode_image(&RgbImage::from_pixel(picture.0, picture.1, Rgb([200, 40, 40]))).unwrap();
        while out.len() % 2 == 1 { out.push(0); }
        let (at, count) = (out.len() as u32, u16::from_le_bytes([out[8], out[9]]) as usize);
        let next = 10 + count * 12;
        out[next..next + 4].copy_from_slice(&at.to_le_bytes());
        out.extend(2u16.to_le_bytes());
        for (tag, value) in [(513u16, at + 30), (514, jpg.len() as u32)] {
            out.extend(tag.to_le_bytes());
            out.extend(4u16.to_le_bytes());
            out.extend(1u32.to_le_bytes());
            out.extend(value.to_le_bytes());
        }
        out.extend([0; 4]);
        out.extend(jpg);
        out
    }

    /// A NEF like the ones Nikon's High Efficiency setting makes: a red camera picture of this size,
    /// and sensor data that starts as JPEG XS does.
    pub(crate) fn high_efficiency_nef(picture: (u32, u32)) -> Vec<u8> {
        let mut jpg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpg).encode_image(&RgbImage::from_pixel(picture.0, picture.1, Rgb([200, 40, 40]))).unwrap();
        let mut strip = vec![0xff, 0x10, 0xff, 0x50, 0x00, 0x22];
        strip.resize(64, 0);
        // The header, then the two directories, then what they point to.
        let (first, second) = (8u32, 8 + 2 + 5 * 12 + 4);
        let make_at = second + 2 + 12 * 12 + 4;
        let (strip_at, jpg_at) = (make_at + 18, make_at + 18 + strip.len() as u32);
        let mut out = b"II\x2a\0".to_vec();
        out.extend(first.to_le_bytes());
        let mut directory = |entries: &[(u16, u16, u32, u32)]| {
            out.extend((entries.len() as u16).to_le_bytes());
            for (tag, kind, count, value) in entries {
                out.extend(tag.to_le_bytes());
                out.extend(kind.to_le_bytes());
                out.extend(count.to_le_bytes());
                out.extend(value.to_le_bytes());
            }
            out.extend([0; 4]);
        };
        let (width, height) = picture;
        directory(&[(271, 2, 18, make_at), (274, 3, 1, 1), (330, 4, 1, second), (513, 4, 1, jpg_at), (514, 4, 1, jpg.len() as u32)]);
        directory(&[
            (254, 4, 1, 0), (256, 4, 1, width), (257, 4, 1, height), (258, 3, 1, 14), (259, 3, 1, 34713), (262, 3, 1, 32803),
            (273, 4, 1, strip_at), (277, 3, 1, 1), (278, 4, 1, height), (279, 4, 1, strip.len() as u32),
            (33421, 3, 2, 0x0002_0002), (33422, 1, 4, u32::from_le_bytes([0, 1, 1, 2])),
        ]);
        out.extend(b"NIKON CORPORATION\0");
        out.extend(strip);
        out.extend(jpg);
        out
    }

    /// A small DNG: grey sensor data, stored sideways (orientation 6).
    fn small_dng(width: u16, height: u16) -> Vec<u8> {
        dng_of(width, height, &vec![20_000; width as usize * height as usize], 6)
    }

    /// A DNG from a Bayer sensor (RGGB) that saw this.
    pub(crate) fn dng_of(width: u16, height: u16, sensor: &[u16], orientation: u16) -> Vec<u8> {
        let pixels: Vec<u8> = sensor.iter().flat_map(|v| v.to_le_bytes()).collect();
        let short = |v: u16| (3u16, 1u32, [v.to_le_bytes(), [0, 0]].concat());
        let mut matrix = Vec::new();
        for n in [1i32, 0, 0, 0, 1, 0, 0, 0, 1] {
            matrix.extend(n.to_le_bytes());
            matrix.extend(1i32.to_le_bytes());
        }
        let neutral: Vec<u8> = [1u32; 6].iter().flat_map(|n| n.to_le_bytes()).collect();
        let entries: Vec<(u16, (u16, u32, Vec<u8>))> = vec![
            (254, (4, 1, vec![0; 4])),
            (256, short(width)),
            (257, short(height)),
            (258, short(16)),
            (259, short(1)),
            (262, short(32803)),
            (271, (2, 6, b"Nikon\0".to_vec())),
            (272, (2, 6, b"Zcam1\0".to_vec())),
            (273, (4, 1, Vec::new())), // where the pixels start, filled in below
            (274, short(orientation)),
            (277, short(1)),
            (278, short(height)),
            (279, (4, 1, (pixels.len() as u32).to_le_bytes().to_vec())),
            (306, (2, 20, b"2026:12:01 10:20:30\0".to_vec())),
            (33421, (3, 2, vec![2, 0, 2, 0])),
            (33422, (1, 4, vec![0, 1, 1, 2])),
            (50706, (1, 4, vec![1, 4, 0, 0])),
            (50721, (10, 9, matrix)),
            (50728, (5, 3, neutral)),
            (50778, short(21)),
        ];
        let mut extra = (8 + 2 + entries.len() * 12 + 4) as u32;
        let pixels_at = extra + entries.iter().map(|(_, e)| if e.2.len() > 4 { e.2.len() as u32 } else { 0 }).sum::<u32>();
        let mut out = vec![0x49, 0x49, 42, 0, 8, 0, 0, 0];
        let mut tail = Vec::new();
        out.extend((entries.len() as u16).to_le_bytes());
        for (tag, (kind, count, value)) in entries {
            out.extend(tag.to_le_bytes());
            out.extend(kind.to_le_bytes());
            out.extend(count.to_le_bytes());
            if tag == 273 {
                out.extend(pixels_at.to_le_bytes());
            } else if value.len() > 4 {
                out.extend(extra.to_le_bytes());
                extra += value.len() as u32;
                tail.extend(value);
            } else {
                out.extend(value);
            }
        }
        out.extend([0; 4]);
        out.extend(tail);
        out.extend(pixels);
        out
    }

    /// The ordinary decoder sees only the thumbnail inside a RAW, so exports were 160 px wide.
    #[test]
    fn a_raw_can_start_from_the_cameras_picture() {
        use crate::photo_edit::Edits;
        let dir = TempDir::new("raw_start");
        let raw = dir.0.join("IMG_1.DNG");
        let original = dng_with_camera_picture(96, 64, (1200, 800));
        fs::write(&raw, &original).unwrap();
        let color = |camera: Option<bool>| {
            let edits = Edits { camera_start: camera, crop: Some([0.0, 0.0, 0.5, 1.0]), ..Default::default() };
            let report = export_photos_to_directory(&[ExportJob { edits: Some(Box::new(edits)), ..job(&raw, 0) }], FULL_SIZE, &dir.0.join("out"), |_, _| {});
            assert!(report.failed.is_empty(), "{:?}", report.failed);
            let copy = image::open(&report.saved[0]).unwrap().to_rgb8();
            let p = copy.get_pixel(5, 5).0;
            (copy.dimensions(), p[0] > p[1].saturating_add(100))
        };
        assert_eq!(color(Some(true)), ((400, 1200), true), "upright, at the camera picture's size");
        assert_eq!(color(Some(false)), ((32, 96), false));
        assert_eq!(color(None), color(Some(false)), "as RAW Settings says");
        // Without a picture inside, the sensor data does.
        fs::write(&raw, small_dng(96, 64)).unwrap();
        assert_eq!(color(Some(true)), ((32, 96), false));
        assert_ne!(fs::read(&raw).unwrap(), original);
    }

    #[test]
    fn denoise_raw_reaches_the_copy() {
        use crate::photo_edit::Edits;
        use crate::raw_denoise::tests::{noisy_sensor, roughness};
        let dir = TempDir::new("raw_denoise");
        let raw = dir.0.join("IMG_1.DNG");
        fs::write(&raw, dng_of(400, 300, &noisy_sensor(400, 300), 1)).unwrap();
        let copy = |amount: f32, edge: u32| {
            let edits = Edits { raw_denoise: amount, auto_contrast: false, straighten: 0.0, crop: Some([0.0, 0.0, 1.0, 0.99]), ..Default::default() };
            let report = export_photos_to_directory(&[ExportJob { edits: Some(Box::new(edits)), ..job(&raw, 0) }], edge, &dir.0.join("out"), |_, _| {});
            assert!(report.failed.is_empty(), "{:?}", report.failed);
            image::open(&report.saved[0]).unwrap().to_rgb8()
        };
        let [none, half, all] = [0.0, 0.5, 1.0].map(|a| roughness(&copy(a, FULL_SIZE)));
        assert!(all < half * 0.7 && half < none * 0.7, "{none} {half} {all}");
        assert_eq!(copy(1.0, 200).width(), 200);
    }

    #[test]
    fn a_raw_is_developed_for_its_copy() {
        let dir = TempDir::new("raw_export");
        let raw = dir.0.join("IMG_1.DNG");
        let original = small_dng(96, 64);
        fs::write(&raw, &original).unwrap();
        for (edge, size) in [(48, (32, 48)), (FULL_SIZE, (64, 96))] {
            let report = export_photos_to_directory(&[job(&raw, 0)], edge, &dir.0.join("out"), |_, _| {});
            assert!(report.failed.is_empty(), "{:?}", report.failed);
            let copy = &report.saved[0];
            assert_eq!(copy.extension().unwrap(), "jpg");
            assert_eq!(image::image_dimensions(copy).unwrap(), size, "upright, at the size asked for");
            let read = craft_metadata::extract(&fs::read(copy).unwrap());
            assert_eq!(read.model.as_deref(), Some("Zcam1"));
            assert!(read.capture_time.is_some());
            assert_eq!(read.orientation.map_or(1, |o| o.to_exif()), 1, "not turned a second time");
        }
        // An edited RAW is a JPEG too.
        let edits = crate::photo_edit::Edits { auto_contrast: true, crop: Some([0.0, 0.0, 0.5, 1.0]), ..Default::default() };
        let edited = ExportJob { edits: Some(Box::new(edits)), ..job(&raw, 0) };
        let report = export_photos_to_directory(&[edited], FULL_SIZE, &dir.0.join("edited"), |_, _| {});
        let name = report.saved[0].file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.ends_with("_edited_full size.jpg"), "{name}");
        assert!(craft_metadata::extract(&fs::read(&report.saved[0]).unwrap()).model.is_some());
        assert_eq!(fs::read(&raw).unwrap(), original, "the RAW is untouched");
    }

    #[test]
    fn a_heic_photo_is_exported_as_an_upright_jpeg() {
        crate::heic::register();
        let dir = TempDir::new("heic_export");
        let photo = dir.0.join("IMG_1.HEIC");
        let original = crate::heic::sample::photo();
        fs::write(&photo, &original).unwrap();
        for remove_location in [false, true] {
            let report = export_photos_to_directory(&[ExportJob { remove_location, ..job(&photo, 0) }], FULL_SIZE, &dir.0.join("out"), |_, _| {});
            assert!(report.failed.is_empty(), "{:?}", report.failed);
            let copy = &report.saved[0];
            assert_eq!(copy.extension().unwrap(), "jpg");
            assert_eq!(image::image_dimensions(copy).unwrap(), (48, 64), "turned once");
            let read = craft_metadata::extract(&fs::read(copy).unwrap());
            assert_eq!(read.model.as_deref(), Some("iPhone 15"));
            assert_eq!(read.orientation.map_or(1, |o| o.to_exif()), 1, "not turned a second time");
            assert_eq!(read.gps.is_some(), !remove_location);
        }
        assert_eq!(fs::read(&photo).unwrap(), original, "the HEIC file is untouched");
    }

    /// Reads only the files named, and writes only to a temporary folder.
    #[test]
    #[ignore = "set PICCRAFT_RAW_SAMPLES to a platform-separated list of sample paths"]
    fn exports_raw_samples() {
        let out = TempDir::new("raw_samples");
        let keep = std::env::var_os("PICCRAFT_RAW_OUT").map(PathBuf::from);
        let paths: Vec<PathBuf> =
            std::env::split_paths(&std::env::var_os("PICCRAFT_RAW_SAMPLES").unwrap()).collect();
        for edge in [1200, FULL_SIZE] {
            let jobs: Vec<ExportJob> = paths
                .iter()
                .map(|p| ExportJob { remove_location: edge == FULL_SIZE, ..job(p, 0) })
                .collect();
            let report = export_photos_to_directory(&jobs, edge, &out.0, |_, _| {});
            for path in &report.saved {
                let read = craft_metadata::extract(&fs::read(path).unwrap());
                println!("{:?} {:?} {:?} {:?} gps={}", path.file_name().unwrap(),
                    image::image_dimensions(path), read.model, read.capture_time, read.gps.is_some());
                if let Some(keep) = &keep {
                    fs::copy(path, keep.join(path.file_name().unwrap())).unwrap();
                }
            }
            println!("failed: {:?}", report.failed);
        }
    }

    #[test]
    fn an_edited_copy_has_the_edits_at_every_size() {
        use crate::photo_edit::{Caption, Edits, Effect, Frame, FrameStyle};
        let dir = TempDir::new("edited");
        let path = dir.0.join("p.jpg");
        RgbImage::from_fn(1200, 800, |x, y| Rgb([(40 + x / 8) as u8, (60 + y / 8) as u8, 90])).save(&path).unwrap();
        let original = fs::read(&path).unwrap();
        let caption = Caption { lines: ["Hello".into(), "There".into()], font: "Plain".into(), size: 0.5, color: [200, 0, 0] };
        let mut edits = Edits {
            crop: Some([0.25, 0.0, 0.75, 1.0]),
            frame: Some(Frame { style: FrameStyle::Instant, width: 0.6, color: [255; 3], caption, ..Default::default() }),
            ..Default::default()
        };
        edits.effects[Effect::BlackWhite.index()] = Some(Effect::BlackWhite.start());
        for edge in [FULL_SIZE, 640, 300] {
            // Turned in PicCraft as well, which the edits were made on top of.
            for rotation in [0, 1] {
                let wanted = ExportJob { edits: Some(Box::new(edits.clone())), ..job(&path, rotation) };
                let report = export_photos_to_directory(&[wanted], edge, &dir.0.join("out"), |_, _| {});
                assert!(report.failed.is_empty(), "{:?}", report.failed);
                let picture = image::open(&report.saved[0]).unwrap().to_rgb8();
                let (w, h) = picture.dimensions();
                if edge != FULL_SIZE { assert_eq!(w.max(h), edge); }
                let photo = *picture.get_pixel(w / 2, h / 3);
                assert!(photo.0.iter().max().unwrap() - photo.0.iter().min().unwrap() < 12, "black and white: {photo:?}");
                assert!(picture.get_pixel(1, 1).0.iter().all(|v| *v > 245), "the frame");
                let red = |y0: u32, y1: u32| (y0..y1).flat_map(|y| (0..w).map(move |x| (x, y)))
                    .filter(|(x, y)| { let p = picture.get_pixel(*x, *y).0; p[0] > 150 && p[1] < 110 }).count();
                assert!(red(h * 3 / 4, h) as u32 > w * h / 2000, "the words: {}", red(0, h));
                assert_eq!(red(0, h / 2), 0);
            }
        }
        assert_eq!(fs::read(&path).unwrap(), original);
    }

    #[test]
    fn a_copy_framed_for_a_print_has_its_shape_and_its_words() {
        use crate::photo_edit::{Caption, Edits, Frame, FrameStyle};
        let dir = TempDir::new("print");
        let path = dir.0.join("p.jpg");
        RgbImage::from_pixel(1500, 560, Rgb([30, 60, 120])).save(&path).unwrap();
        let caption = Caption { lines: ["\u{192}11 | 27mm | 1/30 sec | ISO 800".into(), String::new()], font: "Plain".into(), size: 0.25, color: [255; 3] };
        for (edge, size) in [(FULL_SIZE, [4.0, 6.0]), (900, [5.0, 7.0]), (640, [8.0, 10.0])] {
            let frame = Frame { style: FrameStyle::Showcase, width: 0.4, color: [41; 3], outer_width: 0.3, outer_color: [255; 3], glow: 0.5,
                size: Some(size), caption: caption.clone(), ..Default::default() };
            let edits = Some(Box::new(Edits { frame: Some(frame), ..Default::default() }));
            let report = export_photos_to_directory(&[ExportJob { edits, ..job(&path, 0) }], edge, &dir.0.join("out"), |_, _| {});
            assert!(report.failed.is_empty(), "{:?}", report.failed);
            let picture = image::open(&report.saved[0]).unwrap().to_rgb8();
            let (w, h) = picture.dimensions();
            assert!((w as f32 - h as f32 * size[1] / size[0]).abs() <= 1.5, "{w} x {h}");
            // The words are below the left end of the photo, and nowhere on the right.
            let photo_bottom = (0..h).rev().find(|y| { let p = picture.get_pixel(w / 2, *y).0; i32::from(p[2]) > i32::from(p[0]) + 50 }).unwrap();
            let white = |x0: u32, x1: u32| (photo_bottom + w / 80..h).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|(x, y)| picture.get_pixel(*x, *y).0[0] > 170).count();
            assert!(white(0, w / 2) > 40 && white(w / 2, w) == 0, "{} {}", white(0, w / 2), white(w / 2, w));
        }
        // A second line stays clear of the bottom edge, and the photo in the middle.
        for size in [None, Some([4.0, 6.0])] {
            let two = Caption { lines: [caption.lines[0].clone(), "Toronto, spring 2019".into()], ..caption.clone() };
            let frame = Frame { style: FrameStyle::Showcase, color: [41; 3], size, caption: two, ..Default::default() };
            let edits = Some(Box::new(Edits { frame: Some(frame), ..Default::default() }));
            let report = export_photos_to_directory(&[ExportJob { edits, ..job(&path, 0) }], FULL_SIZE, &dir.0.join("out"), |_, _| {});
            let picture = image::open(&report.saved[0]).unwrap().to_rgb8();
            let (w, h) = picture.dimensions();
            let blue = |y: &u32| { let p = picture.get_pixel(w / 2, *y).0; i32::from(p[2]) > i32::from(p[0]) + 50 };
            let (top, bottom) = ((0..h).find(blue).unwrap(), (0..h).rev().find(blue).unwrap());
            assert!(top.abs_diff(h - 1 - bottom) <= 2, "{top} {bottom} {h}");
            let last = (0..h).rev().find(|y| (0..w).any(|x| picture.get_pixel(x, *y).0[0] > 170)).unwrap();
            let letters = crate::photo_edit::showcase_letters(0.25, 1500.0);
            assert!((h - 1 - last) as f32 > letters * 0.9, "{} {letters}", h - 1 - last);
        }
    }

    #[test]
    fn noise_reduction_reaches_the_exported_copy() {
        use crate::photo_edit::{Edits, Tuning};
        let dir = TempDir::new("noise");
        let path = dir.0.join("p.png");
        let grain = |x: u32, y: u32, c: u32| ((x * 7919) ^ (y * 104_729) ^ (c * 611_953)).wrapping_mul(2_654_435_761) >> 27;
        RgbImage::from_fn(900, 600, |x, y| Rgb([0, 1, 2].map(|c| (100 + grain(x, y, c)) as u8))).save(&path).unwrap();
        let rough = |edge: u32, tune: Tuning| {
            let edits = Edits { tune, ..Default::default() };
            let report = export_photos_to_directory(&[ExportJob { edits: Some(Box::new(edits)), ..job(&path, 0) }], edge, &dir.0.join("out"), |_, _| {});
            assert!(report.failed.is_empty(), "{:?}", report.failed);
            let p = image::open(&report.saved[0]).unwrap().to_rgb8();
            let green: Vec<f32> = p.pixels().map(|p| f32::from(p.0[1])).collect();
            let mean = green.iter().sum::<f32>() / green.len() as f32;
            (green.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / green.len() as f32).sqrt()
        };
        let clean = Tuning { noise: 0.7, color_noise: 0.7, ..Default::default() };
        let almost_none = Tuning { exposure: 0.001, ..Default::default() };
        for (edge, most) in [(FULL_SIZE, 0.5), (600, 0.8)] {
            let (before, after) = (rough(edge, almost_none), rough(edge, clean));
            assert!(after < most * before, "{edge}: {before} to {after}");
        }
    }

    /// How long a large photo takes: `cargo test --release edited_export_speed -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn edited_export_speed() {
        use crate::photo_edit::{Edits, Effect};
        let dir = TempDir::new("edited_speed");
        let path = dir.0.join("p.jpg");
        RgbImage::from_fn(6000, 4000, |x, y| Rgb([(x / 24) as u8, (y / 16) as u8, (x ^ y) as u8])).save(&path).unwrap();
        let time = |name: &str, edits: Edits| {
            let t = std::time::Instant::now();
            let wanted = ExportJob { edits: Some(Box::new(edits)), ..job(&path, 0) };
            let report = export_photos_to_directory(&[wanted], FULL_SIZE, &dir.0.join("out"), |_, _| {});
            println!("{name}: {:?} {:?}", t.elapsed(), report.failed);
        };
        time("contrast", Edits { auto_contrast: true, ..Default::default() });
        for effect in Effect::ALL {
            let mut edits = Edits::default();
            edits.effects[effect.index()] = Some(effect.start());
            time(effect.label(), edits);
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
            remove_location: false,
            camera_previews: Default::default(),
            version: None,
            edits: None,
            original: None,
        }
    }

    /// EXIF with a camera make and a GPS latitude, as a camera writes them.
    fn exif_with_gps() -> Vec<u8> {
        let mut e = vec![0x49, 0x49, 42, 0, 8, 0, 0, 0, 2, 0];
        // Make, stored after the two blocks.
        e.extend([0x0F, 0x01, 2, 0, 6, 0, 0, 0, 80, 0, 0, 0]);
        e.extend([0x25, 0x88, 4, 0, 1, 0, 0, 0, 38, 0, 0, 0]);
        e.extend([0, 0, 0, 0]);
        // At 38: the GPS block, with latitude as three fractions at 56.
        e.extend([1, 0, 2, 0, 5, 0, 3, 0, 0, 0, 56, 0, 0, 0, 0, 0, 0, 0]);
        for part in [43u32, 1, 39, 1, 7, 1] {
            e.extend(part.to_le_bytes());
        }
        e.extend(b"Nikon\0");
        e
    }

    #[test]
    fn a_full_size_copy_without_location_has_none() {
        let dir = TempDir::new("no_location");
        let path = dir.0.join("p.jpg");
        let mut file = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 90);
        set_metadata(&mut encoder, None, Some(exif_with_gps()));
        encoder.encode_image(&RgbImage::from_pixel(8, 8, Rgb([10, 20, 30]))).unwrap();
        // Phones can add a video after the picture, with its own position.
        file.extend_from_slice(b"motion video at 43.6N");
        fs::write(&path, &file).unwrap();

        let mut wanted = job(&path, 0);
        wanted.remove_location = true;
        let report = export_photos(&[wanted], FULL_SIZE, "exports", |_, _| {});
        let copy = fs::read(&report.saved[0]).unwrap();
        let exif = craft_metadata::embedded(&copy).exif.unwrap();
        assert!(craft_metadata::read_exif(&exif).gps.is_none());
        assert!(!copy.windows(5).any(|w| w == b"43.6N"), "nothing after the picture is carried");
        assert!(report.summary(FULL_SIZE).contains("Location details were left out"));
    }

    #[test]
    fn removing_the_location_keeps_everything_else() {
        let exif = exif_with_gps();
        assert!(craft_metadata::read_exif(&exif).gps.is_some() || exif.len() == 86);
        let cleaned = exif_without_location(exif).unwrap();
        let read = craft_metadata::read_exif(&cleaned);
        assert!(read.gps.is_none());
        assert_eq!(read.make.as_deref(), Some("Nikon"));
        assert!(cleaned[38..80].iter().all(|&b| b == 0), "the position's bytes are blanked");
        assert_eq!(exif_without_location(b"junk".to_vec()), None);

        let xmp = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about=""
 xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:exif="http://ns.adobe.com/exif/1.0/"
 xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/" exif:GPSLatitude="43,39.1N" photoshop:City="Toronto">
<exif:GPSLongitude>79,23.0W</exif:GPSLongitude><dc:subject><rdf:Bag><rdf:li>Dog</rdf:li></rdf:Bag></dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let cleaned = String::from_utf8(xmp_without_location(xmp.into()).unwrap()).unwrap();
        assert!(cleaned.contains("Dog"), "{cleaned}");
        for gone in ["GPSL", "Toronto", "43,39", "79,23"] {
            assert!(!cleaned.contains(gone), "{gone} in {cleaned}");
        }

        let mut iptc = b"8BIM\x04\x04\0\0\0\0\0\x15".to_vec();
        iptc.extend(b"\x1C\x02\x19\0\x03Dog\x1C\x02\x5A\0\x07Toronto\x1C\0\0");
        let size = iptc.len() as u8 - 3 - 12;
        iptc[11] = size;
        iptc.truncate(12 + size as usize);
        let cleaned = iptc_without_location(&iptc).unwrap();
        assert!(cleaned.windows(3).any(|w| w == b"Dog"));
        assert!(!cleaned.windows(7).any(|w| w == b"Toronto"));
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

    fn watched(root: &Path) -> crate::model::WatchedFolder {
        crate::model::WatchedFolder {
            path: root.to_owned(), mode: crate::model::WatchMode::ScanAlways,
            hidden: false, excluded: Vec::new(),
        }
    }

    #[test]
    fn watcher_full_size_tiff_export_only_indexes_the_saved_copy() {
        let dir = TempDir::new("watch_tiff");
        let src = dir.0.join("Photo.tiff");
        image::RgbImage::new(32, 16).save(&src).unwrap();
        let cache = dir.0.join("cache");
        let mut initial = crate::scanner::scan_library(&[watched(&dir.0)]);
        initial[0].dimensions = Some((32, 16));
        crate::library_inventory::save(&cache, "test", &initial).unwrap();
        let before = fs::read(&src).unwrap();
        let mut progress = Vec::new();
        let report = export_photos(&[job(&src, 0)], FULL_SIZE, "exports",
            |done, _| progress.push(done));
        assert_eq!(progress, [1]);
        assert_eq!(report.saved.len(), 1, "{:?}", report.failed);
        let copy = report.saved[0].clone();
        let changes = crate::scanner::watch_changes(
            vec![dir.0.join("exports"), copy.clone(), copy.clone()], &[watched(&dir.0)]);
        assert_eq!(changes.files.len(), 1);
        let row = changes.files[copy.to_string_lossy().as_ref()].as_ref().unwrap();
        assert_eq!(row.folder_name, "exports");
        assert_eq!(row.file_size, fs::metadata(&copy).unwrap().len());
        assert_eq!(fs::read(src).unwrap(), before);
        crate::library_inventory::apply_patch(&cache, "test", changes.files).unwrap();
        let saved = crate::library_inventory::load(&cache, "test").unwrap();
        assert_eq!(saved.len(), 2);
        assert_eq!(saved[0].dimensions, Some((32, 16)));
        assert_eq!(saved[1].key, copy.to_string_lossy());
    }

    #[test]
    fn watcher_external_deletion_only_removes_the_missing_copy() {
        let dir = TempDir::new("watch_delete");
        let folder = dir.0.join("exports");
        fs::create_dir_all(&folder).unwrap();
        let copy = folder.join("removed.tif");
        let kept = folder.join("kept.jpg");
        fs::write(&copy, b"copy").unwrap();
        fs::write(&kept, b"other").unwrap();
        let cache = dir.0.join("cache");
        let initial = crate::scanner::scan_library(&[watched(&dir.0)]);
        assert_eq!(initial.len(), 2);
        crate::library_inventory::save(&cache, "test", &initial).unwrap();
        fs::remove_file(&copy).unwrap();
        let changes = crate::scanner::watch_changes(vec![copy.clone(), copy.clone()], &[watched(&dir.0)]);
        assert_eq!(changes.files.len(), 1);
        assert!(changes.files[copy.to_string_lossy().as_ref()].is_none());
        assert!(kept.exists());
        crate::library_inventory::apply_patch(&cache, "test", changes.files).unwrap();
        let saved = crate::library_inventory::load(&cache, "test").unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].key, kept.to_string_lossy());
    }

    #[test]
    fn watcher_removes_missing_raw_without_enrolling_new_raws() {
        let dir = TempDir::new("watch_pair");
        let gone = dir.0.join("gone.NEF");
        let added = dir.0.join("new.DNG");
        fs::write(&added, b"raw").unwrap();
        let evt = notify::Event::new(notify::EventKind::Remove(notify::event::RemoveKind::File))
            .add_path(gone.clone());
        assert!(crate::scanner::is_relevant_watch_event(&evt, &[]));
        let changes = crate::scanner::watch_changes(vec![gone.clone(), added], &[watched(&dir.0)]);
        assert_eq!(changes.files.len(), 1);
        assert!(changes.files[gone.to_string_lossy().as_ref()].is_none());
    }

    #[test]
    fn watcher_snagit_save_in_new_directory_preserves_exclusions() {
        let dir = TempDir::new("watch_snag");
        let folder = dir.0.join("Captures");
        fs::create_dir_all(&folder).unwrap();
        let capture = folder.join("Example.snagx");
        let excluded = folder.join("Private.png");
        fs::write(&capture, b"capture").unwrap();
        fs::write(&excluded, b"private").unwrap();
        fs::write(dir.0.join("unrelated.jpg"), b"other").unwrap();
        let mut root = watched(&dir.0);
        root.excluded.push(excluded.clone());
        let changes = crate::scanner::watch_changes(vec![folder, excluded], &[root]);
        assert_eq!(changes.files.len(), 1);
        assert_eq!(changes.files[ capture.to_string_lossy().as_ref() ].as_ref().unwrap().format_label, "SNAGX");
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
            assert_eq!(meta.orientation, Some(1));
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
        super::copy_image_to_clipboard(&super::ExportJob {
            path, rotation: 0, data: Default::default(), imported: Vec::new(), remove_location: false,
            camera_previews: Default::default(), edits: None, original: None, version: None,
        }).unwrap();
    }
}
