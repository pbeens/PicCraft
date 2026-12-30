//! Pasting a picture from the clipboard into a folder, as a new file.

use crate::export::{encode, write_new_file};
use image::{DynamicImage, RgbaImage};
use std::path::{Path, PathBuf};

const JPEG_QUALITY: u8 = 95;
/// The share of blocks in one exact color above which a picture isn't taken for a photo. Photos
/// measured under 0.015, and screenshots of PicCraft full of photos over 0.035.
const FLAT_SHARE: f32 = 0.02;

/// What there is to paste.
pub enum Pasted {
    Picture(RgbaImage),
    /// Picture files copied in the file manager.
    Files(Vec<PathBuf>),
}

pub fn from_clipboard() -> Result<Pasted, String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| format!("Could not open the clipboard: {e}"))?;
    // Files come first, because a Mac adds the file's icon as a picture.
    let files = clipboard.get().file_list().unwrap_or_default();
    if !files.is_empty() {
        let pictures: Vec<PathBuf> = files.into_iter().filter(|p| p.is_file() && crate::scanner::is_supported_image(p)).collect();
        return if pictures.is_empty() { Err("The copied files are not pictures that PicCraft can open".into()) } else { Ok(Pasted::Files(pictures)) };
    }
    match clipboard.get_image() {
        Ok(found) => RgbaImage::from_raw(found.width as u32, found.height as u32, found.bytes.into_owned())
            .filter(|p| p.width() > 0 && p.height() > 0)
            .map(Pasted::Picture)
            .ok_or_else(|| "The copied picture could not be read".into()),
        Err(arboard::Error::ContentNotAvailable) => Err("There is no picture to paste. Copy one first".into()),
        Err(e) => Err(format!("The copied picture could not be read: {e}")),
    }
}

/// Saves it in the folder and returns the new files. Never replaces a file.
pub fn save(pasted: Pasted, folder: &Path, now: &jiff::ZonedDateTime) -> Result<Vec<PathBuf>, String> {
    let failed = |e: std::io::Error| format!("Could not paste into {}: {e}", folder.display());
    match pasted {
        Pasted::Picture(mut picture) => {
            // Some programs leave the transparency at zero everywhere, and mean a solid picture.
            if picture.pixels().all(|p| p[3] == 0) {
                for p in picture.pixels_mut() { p[3] = 255; }
            }
            let see_through = picture.pixels().any(|p| p[3] < 255);
            let png = see_through || !looks_like_a_photo(&picture);
            let picture = DynamicImage::ImageRgba8(picture);
            let picture = if see_through { picture } else { DynamicImage::ImageRgb8(picture.into_rgb8()) };
            let bytes = encode(&picture, png, JPEG_QUALITY, None, None)?;
            // ISO 8601, with hyphens because Windows doesn't allow colons in names.
            let stem = now.strftime("%Y-%m-%dT%H-%M-%S").to_string();
            Ok(vec![write_new_file(folder, &stem, if png { "png" } else { "jpg" }, &bytes).map_err(failed)?])
        }
        Pasted::Files(files) => files.iter().map(|file| {
            let bytes = std::fs::read(file).map_err(|e| format!("Could not read {}: {e}", file.display()))?;
            let part = |p: Option<&std::ffi::OsStr>| p.unwrap_or_default().to_string_lossy().into_owned();
            let copy = write_new_file(folder, &part(file.file_stem()), &part(file.extension()), &bytes).map_err(failed)?;
            // The copy keeps the date, which stands in for the date taken when there is none.
            if let Ok(time) = std::fs::metadata(file).and_then(|m| m.modified()) {
                let _ = std::fs::File::options().write(true).open(&copy).and_then(|f| f.set_modified(time));
            }
            Ok(copy)
        }).collect(),
    }
}

/// Screenshots, drawings and text have areas of one exact color, and photos hardly any. JPEG would
/// blur the first kind, while PNG only makes a photo's file larger, so PNG gets the doubtful ones.
fn looks_like_a_photo(picture: &RgbaImage) -> bool {
    let (w, h) = picture.dimensions();
    // Large photos are softer from pixel to pixel, so their blocks are larger.
    let side = 8 * w.max(h).div_ceil(4000);
    let (across, down) = (w / side, h / side);
    if across * down < 100 { return false; }
    let flat = (0..across * down).filter(|i| {
        let (left, top) = (i % across * side, i / across * side);
        let first = picture.get_pixel(left, top);
        (0..side * side).all(|n| picture.get_pixel(left + n % side, top + n / side) == first)
    }).count();
    (flat as f32) < FLAT_SHARE * (across * down) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn photo(w: u32, h: u32) -> RgbaImage {
        let mut seed = 7u32;
        RgbaImage::from_fn(w, h, |x, y| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 24) as u8 % 6;
            Rgba([(x * 200 / w) as u8 + noise, (y * 200 / h) as u8 + noise, 90 + noise, 255])
        })
    }

    #[test]
    fn a_pasted_picture_gets_the_date_as_its_name_and_the_format_that_suits_it() {
        let dir = std::env::temp_dir().join(format!("piccraft-paste-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let now: jiff::ZonedDateTime = "2026-12-29T21:30:05-05:00[America/Toronto]".parse().unwrap();
        let paste = |p: RgbaImage| {
            let made = save(Pasted::Picture(p), &dir, &now).unwrap();
            assert_eq!(made.len(), 1);
            (made[0].file_name().unwrap().to_string_lossy().into_owned(), image::open(&made[0]).unwrap())
        };

        // A photo, and the same one again in the same second.
        assert_eq!(paste(photo(640, 480)).0, "2026-12-29T21-30-05.jpg");
        assert_eq!(paste(photo(640, 480)).0, "2026-12-29T21-30-05 (1).jpg");

        // A window with a photo in part of it keeps every pixel.
        let mut window = RgbaImage::from_pixel(1000, 700, Rgba([240, 240, 240, 255]));
        image::imageops::overlay(&mut window, &photo(900, 600), 50, 50);
        let (name, saved) = paste(window.clone());
        assert_eq!(name, "2026-12-29T21-30-05.png");
        assert_eq!(saved.to_rgba8(), window);
        assert!(!saved.color().has_alpha());

        // Transparency needs PNG, also in a photo.
        let mut cut_out = photo(640, 480);
        cut_out.put_pixel(3, 3, Rgba([0, 0, 0, 0]));
        let (name, saved) = paste(cut_out.clone());
        assert_eq!((name.as_str(), saved.to_rgba8() == cut_out), ("2026-12-29T21-30-05 (1).png", true));

        // All transparent means that the program said nothing about it.
        let mut unsaid = photo(640, 480);
        unsaid.pixels_mut().for_each(|p| p[3] = 0);
        assert_eq!(paste(unsaid).0, "2026-12-29T21-30-05 (2).jpg");

        // An icon is too small to judge.
        assert_eq!(paste(photo(32, 32)).0, "2026-12-29T21-30-05 (2).png");

        // Copied files keep their name, content and date, and replace nothing.
        let from = dir.join("from");
        std::fs::create_dir(&from).unwrap();
        let file = from.join("Beach.jpg");
        std::fs::write(&file, b"as it was").unwrap();
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_500_000_000);
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(old).unwrap();
        for name in ["Beach.jpg", "Beach (1).jpg"] {
            let copy = save(Pasted::Files(vec![file.clone()]), &dir, &now).unwrap().remove(0);
            assert_eq!(copy, dir.join(name));
            assert_eq!((std::fs::read(&copy).unwrap(), std::fs::metadata(&copy).unwrap().modified().unwrap()), (b"as it was".to_vec(), old));
        }
        assert!(save(Pasted::Picture(photo(64, 64)), &dir.join("gone"), &now).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Prints what real pictures would be saved as: `PASTE_CHECK=<folder>`.
    #[test]
    #[ignore]
    fn real_pictures() {
        for entry in std::fs::read_dir(std::env::var("PASTE_CHECK").unwrap()).unwrap().flatten() {
            let Ok(picture) = image::open(entry.path()) else { continue };
            println!("{} {}", if looks_like_a_photo(&picture.to_rgba8()) { "JPEG" } else { "PNG " }, entry.file_name().to_string_lossy());
        }
    }
}
