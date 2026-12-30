//! Showing photos that carry a color profile, such as Display P3 from an iPhone or Adobe RGB from a
//! camera, with the colors they should have. The profiles are read with the shared `craft-cms` library.
//!
//! PicCraft draws in sRGB, so what goes on screen is converted to it. Edits are made in the photo's own
//! colors, and saved and exported files keep them together with the profile, so nothing is lost.

use craft_cms::builtin::Builtin;
use craft_cms::{ColorSpace, Profile, Transform, TransformOptions};
use egui::{Color32, ColorImage};
use image::{DynamicImage, ImageDecoder, ImageReader};
use std::io::{BufRead, BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Most photos come from a few cameras, so a few profiles cover them.
const MOST_KEPT: usize = 16;
/// Pixels converted in one go. It keeps the extra memory small for a very large photo.
const BAND: usize = 1 << 20;

/// Turns the colors of one profile into sRGB.
#[derive(Debug)]
pub struct ToSrgb {
    space: ColorSpace,
    transform: Transform,
}

impl ToSrgb {
    /// The conversion for this profile. `None` when none is needed, because the colors are sRGB
    /// already, or when it can't be made, because the profile is damaged or for printing inks.
    pub fn of(icc: &[u8]) -> Option<Arc<ToSrgb>> {
        type Known = (Vec<u8>, Option<Arc<ToSrgb>>);
        static KNOWN: Mutex<Vec<Known>> = Mutex::new(Vec::new());
        let lock = || KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, found)) = lock().iter().find(|(bytes, _)| bytes == icc) { return found.clone(); }
        let made = Self::make(icc).map(Arc::new);
        let mut known = lock();
        if known.len() >= MOST_KEPT { known.remove(0); }
        known.push((icc.to_vec(), made.clone()));
        made
    }

    fn make(icc: &[u8]) -> Option<ToSrgb> {
        let profile = Profile::parse(icc).ok()?;
        let target = match profile.color_space {
            ColorSpace::Rgb => Builtin::Srgb,
            ColorSpace::Gray => Builtin::SGray,
            _ => return None,
        }.profile();
        if profile.same_colors(target) { return None; }
        let transform = Transform::with_options(&profile, target, TransformOptions::default()).ok()?;
        Some(ToSrgb { space: profile.color_space, transform })
    }

    /// Converts the picture. One the profile isn't made for, such as a gray picture with a profile for
    /// RGB, stays as it is. Transparency isn't touched.
    pub fn convert(&self, image: &mut DynamicImage) {
        let channels = image.color().channel_count() as usize;
        if image.color().has_color() != (self.space == ColorSpace::Rgb) { return; }
        match image {
            DynamicImage::ImageLuma8(i) => self.bytes(i, channels),
            DynamicImage::ImageLumaA8(i) => self.bytes(i, channels),
            DynamicImage::ImageRgb8(i) => self.bytes(i, channels),
            DynamicImage::ImageRgba8(i) => self.bytes(i, channels),
            DynamicImage::ImageLuma16(i) => self.words(i, channels),
            DynamicImage::ImageLumaA16(i) => self.words(i, channels),
            DynamicImage::ImageRgb16(i) => self.words(i, channels),
            DynamicImage::ImageRgba16(i) => self.words(i, channels),
            _ => {}
        }
    }

    fn bytes(&self, pixels: &mut [u8], channels: usize) {
        for band in pixels.chunks_mut(BAND * channels) {
            // It fails only for buffers that don't fit the profile, which leaves the band as it was.
            let _ = self.transform.convert_u8(&band.to_vec(), channels, band, channels, true);
        }
    }

    fn words(&self, pixels: &mut [u16], channels: usize) {
        for band in pixels.chunks_mut(BAND * channels) {
            let _ = self.transform.convert_u16(&band.to_vec(), channels, band, channels, true);
        }
    }

    pub fn is_gray(&self) -> bool {
        self.space == ColorSpace::Gray
    }
}

/// A finished edit for the screen.
pub fn on_screen(size: [usize; 2], mut rgb: Vec<[u8; 3]>, colors: Option<&ToSrgb>) -> ColorImage {
    if let Some(colors) = colors.filter(|c| !c.is_gray()) { colors.bytes(rgb.as_flattened_mut(), 3); }
    ColorImage { size, pixels: rgb.iter().map(|p| Color32::from_rgb(p[0], p[1], p[2])).collect() }
}

/// Converts a picture that has this profile, for the screen or a program that can't read profiles.
pub fn to_srgb(mut image: DynamicImage, icc: Option<&[u8]>) -> DynamicImage {
    if let Some(colors) = icc.and_then(ToSrgb::of) { colors.convert(&mut image); }
    image
}

/// The profile in a photo's file, read without unpacking a JPEG's picture. `None` as well when it is for
/// another kind of picture, such as one for RGB in a black and white photo. A RAW has none: PicCraft
/// develops it in sRGB.
pub fn of_file(path: &Path) -> Option<Vec<u8>> {
    if crate::scanner::is_raw_extension(path) { return None; }
    let (icc, color) = if crate::snagit::is_snagx(path) {
        in_picture(ImageReader::new(Cursor::new(crate::snagit::read_picture(path).ok()?)))?
    } else if crate::disk_cache::file_start(path).starts_with(&[0xFF, 0xD8]) {
        in_jpeg(&mut BufReader::new(std::fs::File::open(path).ok()?))?
    } else {
        in_picture(ImageReader::open(path).ok()?)?
    };
    let wanted: &[u8] = if color { b"RGB " } else { b"GRAY" };
    (icc.get(16..20) == Some(wanted)).then_some(icc)
}

/// The profile, and whether the picture has color.
fn in_picture(reader: ImageReader<impl BufRead + Seek>) -> Option<(Vec<u8>, bool)> {
    let mut decoder = reader.with_guessed_format().ok()?.into_decoder().ok()?;
    let color = decoder.color_type().has_color();
    Some((decoder.icc_profile().ok()??, color))
}

/// The same from only the headers before a JPEG's picture. A long profile is spread over several blocks.
fn in_jpeg(file: &mut (impl Read + Seek)) -> Option<(Vec<u8>, bool)> {
    const NAME: &[u8] = b"ICC_PROFILE\0";
    let mut parts: Vec<(u8, Vec<u8>)> = Vec::new();
    let mut color = true;
    file.seek(SeekFrom::Start(2)).ok()?;
    let mut byte = [0; 1];
    loop {
        file.read_exact(&mut byte).ok()?;
        if byte[0] != 0xFF { return None; }
        while byte[0] == 0xFF { file.read_exact(&mut byte).ok()?; }
        // The picture starts here, or the file ends.
        if matches!(byte[0], 0xDA | 0xD9) { break; }
        if matches!(byte[0], 0x01 | 0xD0..=0xD8) { continue; }
        let mut length = [0; 2];
        file.read_exact(&mut length).ok()?;
        let length = usize::from(u16::from_be_bytes(length)).checked_sub(2)?;
        let is_size = matches!(byte[0], 0xC0..=0xCF) && !matches!(byte[0], 0xC4 | 0xC8 | 0xCC);
        if byte[0] != 0xE2 && !is_size {
            file.seek(SeekFrom::Current(length as i64)).ok()?;
            continue;
        }
        let mut block = vec![0; length];
        file.read_exact(&mut block).ok()?;
        if is_size {
            // Precision, height, width, and then how many colors there are.
            color = *block.get(5)? > 1;
        } else if block.starts_with(NAME) && length > NAME.len() + 2 {
            parts.push((block[NAME.len()], block.split_off(NAME.len() + 2)));
        }
    }
    parts.sort_by_key(|(number, _)| *number);
    (!parts.is_empty()).then(|| (parts.into_iter().flat_map(|(_, part)| part).collect(), color))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk_cache::{CacheConfig, DiskCache, ImageTier, PhotoDescriptor};
    use crate::export::{encode, picture_for_page, version_picture, FULL_SIZE};
    use crate::photo_edit::Edits;
    use image::{DynamicImage as D, ImageBuffer, Luma, LumaA, Rgb, Rgba};
    use std::path::PathBuf;

    // Worked out by hand from the published numbers for each color space, not with the library.
    const SEEN: [u8; 3] = [200, 100, 50];
    const FROM_P3: [u8; 3] = [215, 93, 31];
    const FROM_ADOBE: [u8; 3] = [227, 100, 42];

    fn icc(kind: Builtin) -> Vec<u8> {
        kind.profile().to_bytes().to_vec()
    }

    fn near(a: &[u8], b: &[u8], most: u8) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= most)
    }

    fn plain(rgb: [u8; 3]) -> D {
        D::ImageRgb8(ImageBuffer::from_pixel(64, 48, Rgb(rgb)))
    }

    #[test]
    fn colors_come_out_as_the_profile_says() {
        for (kind, wanted) in [(Builtin::DisplayP3, FROM_P3), (Builtin::AdobeRgbCompat, FROM_ADOBE)] {
            let icc = icc(kind);
            let shown = to_srgb(plain(SEEN), Some(&icc)).into_rgb8();
            assert!(near(&shown.get_pixel(5, 5).0, &wanted, 1), "{kind:?} {:?}", shown.get_pixel(5, 5));
            // Transparency stays, and so does the depth of a 16-bit picture.
            let clear = D::ImageRgba8(ImageBuffer::from_pixel(9, 9, Rgba([SEEN[0], SEEN[1], SEEN[2], 77])));
            let clear = to_srgb(clear, Some(&icc)).into_rgba8().get_pixel(3, 3).0;
            assert!(near(&clear[..3], &wanted, 1) && clear[3] == 77, "{clear:?}");
            let deep = D::ImageRgb16(ImageBuffer::from_pixel(9, 9, Rgb(SEEN.map(|v| u16::from(v) * 257))));
            let deep = to_srgb(deep, Some(&icc));
            assert_eq!(deep.color(), image::ColorType::Rgb16);
            assert!(near(&deep.into_rgb8().get_pixel(3, 3).0, &wanted, 1));
        }
        let icc = icc(Builtin::GrayGamma18);
        let gray = to_srgb(D::ImageLuma8(ImageBuffer::from_pixel(9, 9, Luma([128]))), Some(&icc)).into_luma8();
        assert!(gray.get_pixel(3, 3)[0].abs_diff(146) <= 1, "{:?}", gray.get_pixel(3, 3));
        let clear = to_srgb(D::ImageLumaA8(ImageBuffer::from_pixel(9, 9, LumaA([128, 9]))), Some(&icc)).into_luma_alpha8();
        assert_eq!(clear.get_pixel(3, 3).0, [gray.get_pixel(3, 3)[0], 9]);
    }

    #[test]
    fn a_large_picture_is_converted_to_its_last_pixel() {
        let big = D::ImageRgb8(ImageBuffer::from_pixel(1500, 1500, Rgb(SEEN)));
        let big = to_srgb(big, Some(&icc(Builtin::DisplayP3))).into_rgb8();
        assert!(big.pixels().all(|p| near(&p.0, &FROM_P3, 1)));
    }

    #[test]
    fn a_profile_that_changes_nothing_or_cannot_be_used_leaves_the_photo_alone() {
        let p3 = icc(Builtin::DisplayP3);
        let gray = icc(Builtin::GrayGamma18);
        let cut = &p3[..p3.len() / 2];
        for icc in [&icc(Builtin::Srgb)[..], craft_cms::builtin::COATED_CMYK_ICC, &gray, cut, b"", b"not a profile"] {
            assert_eq!(to_srgb(plain(SEEN), Some(icc)), plain(SEEN));
        }
        assert_eq!(to_srgb(plain(SEEN), None), plain(SEEN));
        let picture = D::ImageLuma8(ImageBuffer::from_pixel(9, 9, Luma([128])));
        assert_eq!(to_srgb(picture.clone(), Some(&p3)), picture);
    }

    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("piccraft_colors_{name}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn write(&self, name: &str, picture: &D, icc: Option<Vec<u8>>) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, encode(picture, name.ends_with("png"), 95, icc, None).unwrap()).unwrap();
            path
        }
        fn cache(&self) -> DiskCache {
            DiskCache::new(CacheConfig { cache_dir: Some(self.0.join("cache")), ..CacheConfig::in_memory_only(1024) })
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn photo(path: &Path) -> PhotoDescriptor {
        PhotoDescriptor::from_item(&crate::scanner::scanned_photo(path.to_path_buf(), std::fs::metadata(path).ok()))
    }

    fn middle(image: &ColorImage) -> [u8; 3] {
        let [r, g, b, _] = image.pixels[image.size[0] * (image.size[1] / 2) + image.size[0] / 2].to_array();
        [r, g, b]
    }

    #[test]
    fn the_profile_is_found_without_unpacking_the_photo() {
        let folder = Folder::new("find");
        let p3 = icc(Builtin::DisplayP3);
        for name in ["a.jpg", "a.png"] {
            assert_eq!(of_file(&folder.write(name, &plain(SEEN), Some(p3.clone()))), Some(p3.clone()), "{name}");
            assert_eq!(of_file(&folder.write(name, &plain(SEEN), None)), None, "{name}");
        }
        // One longer than a block of a JPEG can hold.
        let mut long = p3.clone();
        long.resize(150_000, 7);
        assert_eq!(of_file(&folder.write("long.jpg", &plain(SEEN), Some(long.clone()))), Some(long));
        let whole = std::fs::read(folder.0.join("a.jpg")).unwrap();
        for end in [0, 1, 2, 3, 10, 30, whole.len() / 2] {
            let path = folder.0.join("cut.jpg");
            std::fs::write(&path, &whole[..end]).unwrap();
            assert_eq!(of_file(&path), None, "cut at {end}");
        }
        assert_eq!(of_file(&folder.0.join("missing.jpg")), None);
    }

    #[test]
    fn every_size_on_screen_has_the_right_colors() {
        let folder = Folder::new("sizes");
        let cache = folder.cache();
        for name in ["a.jpg", "a.png"] {
            let path = folder.write(name, &plain(SEEN), Some(icc(Builtin::DisplayP3)));
            let before = std::fs::read(&path).unwrap();
            for tier in [ImageTier::Thumbnail, ImageTier::Preview, ImageTier::Original] {
                for _ in 0..2 {
                    let shown = cache.load_or_generate(&photo(&path), tier, 0, true).unwrap().image.unwrap();
                    assert!(near(&middle(&shown), &FROM_P3, 3), "{name} {tier:?} {:?}", middle(&shown));
                }
            }
            assert_eq!(std::fs::read(&path).unwrap(), before, "the file stays as it is");
        }
    }

    /// Thumbnails from Beta 12 are made again when shown, and only those that need it.
    #[test]
    fn thumbnails_made_without_the_profile_are_made_again_once() {
        use std::sync::atomic::Ordering::Relaxed;
        let folder = Folder::new("old");
        let wide = folder.write("wide.jpg", &plain(SEEN), Some(icc(Builtin::DisplayP3)));
        let usual = folder.write("usual.jpg", &plain(SEEN), Some(icc(Builtin::Srgb)));
        let away = folder.write("away.jpg", &plain(SEEN), Some(icc(Builtin::DisplayP3)));
        let photos = [&wide, &usual, &away].map(|p| photo(p));
        let cache = folder.cache();
        for p in &photos { cache.load_or_generate(p, ImageTier::Thumbnail, 0, true).unwrap(); }
        cache.flush_index();
        // As Beta 12 left them: with the plain numbers, and no note about colors.
        for p in &photos {
            let (_, file, _) = cache.artifact_path_for(p, ImageTier::Thumbnail).unwrap();
            std::fs::write(file, encode(&plain(SEEN), false, 95, None, None).unwrap()).unwrap();
        }
        drop(cache);
        let index = folder.0.join("cache/library-index.json");
        let text = std::fs::read_to_string(&index).unwrap();
        assert_eq!(text.matches(",\"colors_checked\":true").count(), 3);
        std::fs::write(&index, text.replace(",\"colors_checked\":true", "")).unwrap();
        std::fs::rename(&away, folder.0.join("elsewhere")).unwrap();

        let look = |cache: &DiskCache| photos.each_ref().map(|p| middle(&cache.load_or_generate(p, ImageTier::Thumbnail, 0, true).unwrap().image.unwrap()));
        let cache = folder.cache();
        for _ in 0..2 {
            let shown = look(&cache);
            assert!(near(&shown[0], &FROM_P3, 3), "{shown:?}");
            assert!(near(&shown[1], &SEEN, 3) && near(&shown[2], &SEEN, 3), "{shown:?}");
        }
        assert_eq!(cache.source_decodes.load(Relaxed), 1, "only the one that needed it");
        cache.flush_index();
        drop(cache);
        // The photo that could not be reached is put right when it is back.
        std::fs::rename(folder.0.join("elsewhere"), &away).unwrap();
        let cache = folder.cache();
        assert!(near(&look(&cache)[2], &FROM_P3, 3));
        assert_eq!(cache.source_decodes.load(Relaxed), 1);
    }

    /// Edits are made in the photo's own colors, and what is saved looks the same as what was shown.
    #[test]
    fn an_edited_photo_keeps_its_profile_and_looks_the_same_once_saved() {
        let folder = Folder::new("edit");
        let p3 = icc(Builtin::DisplayP3);
        let mut edits = Edits::default();
        edits.tune.exposure = 0.5;
        edits.tune.saturation = 0.3;
        let color = folder.write("color.png", &plain([120, 90, 60]), Some(p3.clone()));
        let gray = folder.write("gray.png", &D::ImageLuma8(ImageBuffer::from_pixel(64, 48, Luma([90]))), Some(icc(Builtin::GrayGamma18)));
        for (path, profile) in [(&color, Some(&p3)), (&gray, None)] {
            let cache = folder.cache();
            let (start, _, _) = cache.raw_start(&photo(path), 0, None).unwrap();
            let start = crate::photo_edit::Pixels::from_rgba(64, 48, start.pixels.iter().map(|p| p.to_array()));
            let drawn = crate::photo_edit::render(&start, &edits).pixels;
            let own = crate::disk_cache::own_colors(path);
            assert_eq!(own.is_some(), profile.is_some());
            let editing = middle(&on_screen([64, 48], drawn.to_rgb8(), own.as_deref()));

            let made = crate::export::edited_files(path, 0, &edits, &Default::default(), true, &[0]).unwrap().remove(0);
            let saved = path.with_file_name(format!("saved-{}", path.file_name().unwrap().to_string_lossy()));
            std::fs::write(&saved, made).unwrap();
            assert_eq!(of_file(&saved).as_ref(), profile);
            let shown = middle(&cache.load_or_generate(&photo(&saved), ImageTier::Original, 0, true).unwrap().image.unwrap());
            assert!(near(&editing, &shown, 2), "{path:?} editing {editing:?} saved {shown:?}");

            let look = crate::saved_edits::Look { original: path.clone(), turn: 0, edits: edits.clone(), after: 0 };
            let version = version_picture(&look, FULL_SIZE, &Default::default()).unwrap().0.into_rgb8();
            assert!(near(&version.get_pixel(30, 20).0, &editing, 2));
        }
    }

    #[test]
    fn exports_keep_the_profile_and_a_collage_is_in_the_colors_of_the_screen() {
        let folder = Folder::new("export");
        let p3 = icc(Builtin::DisplayP3);
        let path = folder.write("a.png", &plain(SEEN), Some(p3.clone()));
        let job = crate::export::ExportJob {
            path, rotation: 0, data: Default::default(), imported: Vec::new(), remove_location: false,
            camera_previews: Default::default(), edits: None, original: None, version: None,
        };
        let (picture, icc) = picture_for_page(&job, FULL_SIZE).unwrap();
        assert_eq!((picture.into_rgb8().get_pixel(3, 3).0, icc), (SEEN, Some(p3)));
        let design = crate::collage::Design { layout: crate::collage::Layout::Grid, page: 1.0, spacing: 0.0, background: [255; 3], seed: 0 };
        let (page, failed) = crate::collage::draw(&design, std::slice::from_ref(&job), &[1.0], 200, |_| {});
        assert!(failed.is_empty());
        assert!(near(&page.get_pixel(100, 100).0, &FROM_P3, 3), "{:?}", page.get_pixel(100, 100));
    }

    /// Compares your own photos with what macOS makes of them, and prints only numbers.
    #[test]
    #[ignore = "set PICCRAFT_COLOR_LIST to a text file of paths; macOS only"]
    fn matches_macos() {
        crate::heic::register();
        let folder = Folder::new("macos");
        let list = std::fs::read_to_string(std::env::var("PICCRAFT_COLOR_LIST").unwrap()).unwrap();
        let (mut with, mut time, mut pixels) = (0, std::time::Duration::ZERO, 0u64);
        for (i, path) in list.lines().map(Path::new).enumerate() {
            let Some(icc) = of_file(path) else { println!("{i}: no profile"); continue };
            let Some(colors) = ToSrgb::of(&icc) else { println!("{i}: sRGB"); continue };
            with += 1;
            let source = crate::disk_cache::decode_original_for_export(path, 0, &Default::default()).ok().unwrap();
            let plain = source.image.thumbnail_exact(200, 200).into_rgb8();
            let mut ours = source.image;
            let start = std::time::Instant::now();
            colors.convert(&mut ours);
            time += start.elapsed();
            pixels += u64::from(ours.width()) * u64::from(ours.height());
            let ours = ours.thumbnail_exact(200, 200).into_rgb8();
            let made = folder.0.join("made.png");
            let done = std::process::Command::new("sips")
                .args(["-m", "/System/Library/ColorSync/Profiles/sRGB Profile.icc", "-s", "format", "png"])
                .arg(path).arg("--out").arg(&made).output().unwrap();
            assert!(done.status.success());
            let mut theirs = image::open(&made).unwrap();
            // It leaves some HEIC photos on their side.
            if (theirs.width() > theirs.height()) != (source.full_size.0 > source.full_size.1) { theirs = theirs.rotate90(); }
            let theirs = theirs.thumbnail_exact(200, 200).into_rgb8();
            let apart = |a: &image::RgbImage, b: &image::RgbImage| a.iter().zip(b.iter()).map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / a.len() as f64;
            println!("{i}: apart from macOS {:.2}, without the profile {:.2}", apart(&ours, &theirs), apart(&plain, &theirs));
        }
        println!("{with} photos, {:.1} ms for each 12 megapixels", time.as_secs_f64() * 12e9 / pixels.max(1) as f64);
    }
}
