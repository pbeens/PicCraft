//! HEIC photos, as iPhones save them, read with the shared `craft-heif` library. PicCraft never
//! writes one.
//!
//! [`register`] teaches the `image` crate the format, so everything that opens pictures with
//! `ImageReader` can open these too. What the camera wrote is kept in another place than in a JPEG,
//! so the code that reads photo details asks [`embedded`].

use image::error::{DecodingError, ImageFormatHint, LimitError, LimitErrorKind};
use image::{ColorType, ImageDecoder, ImageError, ImageResult, Limits};
use std::io::Read;
use std::sync::{Mutex, Once};

/// The kinds of file whose start says HEIC. AVIF starts in a similar way, but isn't one of them.
const BRANDS: [&[u8; 4]; 8] = [b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1"];
const SIGNATURES: [&[u8]; 8] = [
    b"\0\0\0\0ftypheic", b"\0\0\0\0ftypheix", b"\0\0\0\0ftypheim", b"\0\0\0\0ftypheis",
    b"\0\0\0\0ftyphevc", b"\0\0\0\0ftyphevx", b"\0\0\0\0ftypmif1", b"\0\0\0\0ftypmsf1",
];
/// The first four bytes are a length, which can be anything.
const MASK: &[u8] = &[0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];
/// Pictures with more pixels are unpacked one at a time: each needs about 9 bytes a pixel.
const LARGE_PIXELS: u64 = 30_000_000;
static LARGE: Mutex<()> = Mutex::new(());

/// Whether a file that starts like this is a HEIC photo, whatever its name says.
pub fn is_heic(start: &[u8]) -> bool {
    start.get(4..8) == Some(b"ftyp") && start.get(8..12).is_some_and(|brand| BRANDS.iter().any(|b| *b == brand))
}

/// Lets `ImageReader` open HEIC photos. Called when PicCraft starts; later calls do nothing.
pub fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        image::hooks::register_decoding_hook("heic".into(), Box::new(|mut reader| {
            let mut bytes = Vec::new();
            reader.read_to_end(&mut bytes)?;
            Ok(Box::new(HeicDecoder::new(bytes)?))
        }));
        for signature in SIGNATURES {
            image::hooks::register_format_detection_hook("heic".into(), signature, Some(MASK));
        }
    });
}

/// What the camera and other programs wrote in a HEIC photo. The whole file is needed.
/// The camera's note of which way up it was held is left in, but the file's own turn is the one
/// that counts, and [`HeicDecoder`] has already applied it.
pub fn embedded(bytes: &[u8]) -> craft_metadata::Embedded {
    let (exif, xmp) = craft_heif::read_metadata(bytes).unwrap_or_default();
    craft_metadata::Embedded { exif, xmp, ..Default::default() }
}

struct HeicDecoder {
    bytes: Vec<u8>,
    info: craft_heif::Info,
    /// Kept when the color profile was asked for first: it comes with the picture.
    picture: Option<craft_heif::DecodedNeBytes>,
}

impl HeicDecoder {
    fn new(bytes: Vec<u8>) -> ImageResult<Self> {
        let info = craft_heif::probe(&bytes).map_err(problem)?;
        Ok(Self { bytes, info, picture: None })
    }

    fn channels(&self) -> usize {
        if self.info.has_alpha { 4 } else { 3 }
    }

    fn picture(&mut self) -> ImageResult<&craft_heif::DecodedNeBytes> {
        if self.picture.is_none() {
            let pixels = u64::from(self.info.width) * u64::from(self.info.height);
            let _turn = (pixels > LARGE_PIXELS).then(|| LARGE.lock().unwrap_or_else(|e| e.into_inner()));
            // The size was checked by `set_limits`.
            let options = craft_heif::Options { max_pixels: u64::MAX, ..Default::default() };
            let made = craft_heif::decode_ne_bytes(&self.bytes, &options).map_err(problem)?;
            if (made.width, made.height, made.has_alpha) != (self.info.width, self.info.height, self.info.has_alpha) {
                return Err(problem("the picture is not the size the file says"));
            }
            self.picture = Some(made);
        }
        self.picture.as_ref().ok_or_else(|| problem("no picture"))
    }
}

fn problem(e: impl ToString) -> ImageError {
    ImageError::Decoding(DecodingError::new(ImageFormatHint::Name("HEIC".into()), e.to_string()))
}

impl ImageDecoder for HeicDecoder {
    fn dimensions(&self) -> (u32, u32) {
        (self.info.width, self.info.height)
    }

    fn color_type(&self) -> ColorType {
        if self.info.has_alpha { ColorType::Rgba8 } else { ColorType::Rgb8 }
    }

    fn icc_profile(&mut self) -> ImageResult<Option<Vec<u8>>> {
        let picture = self.picture()?;
        // Some files only give the numbers of a standard color space. sRGB (1) needs no profile.
        let named = || {
            let colors = Some(picture.colour).filter(|c| c.primaries != 1)?;
            Some(craft_cms::builtin::cicp_rgb(colors.primaries, colors.transfer, false)?.to_bytes().to_vec())
        };
        Ok(picture.icc.clone().or_else(named))
    }

    fn exif_metadata(&mut self) -> ImageResult<Option<Vec<u8>>> {
        Ok(embedded(&self.bytes).exif)
    }

    fn xmp_metadata(&mut self) -> ImageResult<Option<Vec<u8>>> {
        Ok(embedded(&self.bytes).xmp.map(String::into_bytes))
    }

    /// Without this, `image` would turn the picture again by the camera's note.
    fn orientation(&mut self) -> ImageResult<image::metadata::Orientation> {
        Ok(image::metadata::Orientation::NoTransforms)
    }

    fn set_limits(&mut self, limits: Limits) -> ImageResult<()> {
        limits.check_support(&image::LimitSupport::default())?;
        limits.check_dimensions(self.info.width, self.info.height)?;
        // Two bytes for each color while it is unpacked, and one in the finished picture.
        let needed = u64::from(self.info.width) * u64::from(self.info.height) * self.channels() as u64 * 3;
        if limits.max_alloc.is_some_and(|most| needed > most) {
            return Err(ImageError::Limits(LimitError::from_kind(LimitErrorKind::InsufficientMemory)));
        }
        Ok(())
    }

    fn read_image(mut self, buf: &mut [u8]) -> ImageResult<()> {
        let data = &self.picture()?.data;
        if data.len() != buf.len() * 2 {
            return Err(problem("the picture is not the size the file says"));
        }
        for (to, from) in buf.iter_mut().zip(data.chunks_exact(2)) {
            *to = (u16::from_ne_bytes([from[0], from[1]]) >> 8) as u8;
        }
        Ok(())
    }

    fn read_image_boxed(self: Box<Self>, buf: &mut [u8]) -> ImageResult<()> {
        (*self).read_image(buf)
    }
}

/// Small HEIC photos for tests.
#[cfg(test)]
pub mod sample {
    use craft_heif::testdata::{build, Prop, Spec};

    /// 64 by 48 as stored: light on the left half and dark on the right. It is shown turned a quarter
    /// to the right, so 48 by 64 with the light half on top, as a phone held upright saves it.
    /// It has a camera, a date, a place, an orientation note (6) and a color profile.
    pub fn photo() -> Vec<u8> {
        let mut meta = craft_metadata::Metadata::default();
        meta.make = Some("Apple".into());
        meta.model = Some("iPhone 15".into());
        meta.capture_time = craft_metadata::DateTime::parse_exif("2025:07:01 18:30:00");
        meta.orientation = Some(craft_metadata::Orientation::Rotate90);
        meta.gps = Some(craft_metadata::Gps { latitude: 45.4, longitude: -75.7, altitude: None });
        let mut spec = Spec::new(64, 48, &|x, _| [if x < 32 { 200 } else { 40 }, 128, 128]);
        spec.props = vec![Prop::Icc(profile()), Prop::Irot(3)];
        spec.exif = Some(craft_metadata::write_exif(&meta));
        build(&spec)
    }

    /// Enough of a color profile for an export to carry it along.
    pub fn profile() -> Vec<u8> {
        let mut icc = vec![0; 132];
        icc[3] = 132;
        icc[12..16].copy_from_slice(b"mntr");
        icc[16..20].copy_from_slice(b"RGB ");
        icc[20..24].copy_from_slice(b"XYZ ");
        icc[36..40].copy_from_slice(b"acsp");
        icc
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageReader;
    use std::io::Cursor;

    fn open(bytes: &[u8]) -> ImageResult<image::DynamicImage> {
        register();
        ImageReader::new(Cursor::new(bytes)).with_guessed_format()?.decode()
    }

    #[test]
    fn a_heic_photo_opens_upright_whatever_its_name() {
        let photo = sample::photo();
        assert!(is_heic(&photo));
        let picture = open(&photo).unwrap().into_rgb8();
        assert_eq!(picture.dimensions(), (48, 64));
        let (top, bottom) = (picture.get_pixel(24, 10)[0], picture.get_pixel(24, 54)[0]);
        assert!(top > 180 && bottom < 60, "{top} {bottom}");
    }

    #[test]
    fn colors_given_by_number_become_a_profile() {
        use craft_heif::testdata::{build, Prop, Spec};
        register();
        for (primaries, transfer, name) in [(12, 13, Some("P3")), (1, 13, None), (2, 2, None), (9, 16, None)] {
            let mut spec = Spec::new(64, 48, &|_, _| [120, 128, 128]);
            spec.props = vec![Prop::Nclx(primaries, transfer, 6, true)];
            let bytes = build(&spec);
            let mut decoder = ImageReader::new(Cursor::new(&bytes)).with_guessed_format().unwrap().into_decoder().unwrap();
            let icc = decoder.icc_profile().unwrap();
            assert_eq!(icc.is_some(), name.is_some(), "{primaries} {transfer}");
            if let Some(name) = name {
                assert!(craft_cms::Profile::parse(&icc.unwrap()).unwrap().description.contains(name));
            }
        }
    }

    #[test]
    fn damaged_and_other_files_are_refused_without_a_crash() {
        let photo = sample::photo();
        for end in [12, 40, photo.len() / 4, photo.len() / 2] {
            assert!(open(&photo[..end]).is_err(), "cut at {end}");
        }
        assert!(!is_heic(b"\0\0\0\x1cftypavif\0\0\0\0"));
        assert!(!is_heic(b"\0\0\0\x18ftypcrx \0\0\0\0"), "a Canon RAW");
        assert!(!is_heic(b"\0\0"));
    }

    /// Opens your own HEIC photos and prints only counts. The file lists one path on each line.
    #[test]
    #[ignore = "set PICCRAFT_HEIC_LIST to a text file of paths"]
    fn opens_heic_samples() {
        register();
        let list = std::fs::read_to_string(std::env::var("PICCRAFT_HEIC_LIST").unwrap()).unwrap();
        let (mut opened, mut dated, mut cameras, mut slowest) = (0, 0, 0, std::time::Duration::ZERO);
        let mut problems = std::collections::BTreeMap::new();
        for path in list.lines().map(std::path::Path::new) {
            let started = std::time::Instant::now();
            match crate::disk_cache::decode_original_for_export(path, 0, &Default::default()) {
                Ok(_) => opened += 1,
                Err(e) => *problems.entry(e.message().to_string()).or_insert(0) += 1,
            }
            slowest = slowest.max(started.elapsed());
            let meta = crate::embedded_keywords::extract_embedded_metadata(path);
            assert_eq!(meta.exif_orientation, None);
            dated += usize::from(meta.date_taken.is_some());
            cameras += usize::from(crate::photo_details::read_stored(path).is_some_and(|d| d.model.is_some()));
        }
        println!("{} files: {opened} opened, {dated} with a date, {cameras} with a camera, slowest {slowest:?}, {problems:?}", list.lines().count());
    }

    #[test]
    fn too_little_memory_is_reported_as_such() {
        let mut decoder = HeicDecoder::new(sample::photo()).unwrap();
        let mut limits = Limits::default();
        limits.max_alloc = Some(64 * 48 * 9 - 1);
        assert!(matches!(decoder.set_limits(limits.clone()), Err(ImageError::Limits(_))));
        limits.max_alloc = Some(64 * 48 * 9);
        assert!(decoder.set_limits(limits).is_ok());
    }
}
