//! Camera details and the GPS position stored inside a photo, read with `craft-metadata` (EXIF,
//! IPTC and XMP) for the Inspector.
//!
//! They are read in the background when a photo is selected, from the first part of the file and,
//! for a DNG, TIFF or RAW, from wherever its index points. They are kept in memory until PicCraft closes. Nothing is written to the cache or to the photo.

use std::fs::File;
use std::path::Path;

/// How much of a file is read. Camera details, captions and positions sit near the start of JPEG,
/// PNG and WebP files (a JPEG's EXIF block is at most 64 KB); `tiff_head` finds them elsewhere in a
/// TIFF, DNG or RAW. Measured on a 200,000
/// photo library: opening the file costs far more than reading this much of it.
const HEADER_BYTES: u64 = 256 * 1024;

/// What the Inspector shows about how and where a photo was taken. Each field is ready to display,
/// and `None` when the photo doesn't say.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PhotoDetails {
    /// Lens name, such as `EF24-105mm f/4L IS USM`, or its range, such as `18.0-55.0 mm f/3.5-5.6`.
    pub lens: Option<String>,
    /// Shutter speed, aperture and ISO, such as `1/250 s · f/2.8 · ISO 400`.
    pub exposure: Option<String>,
    /// Focal length, with the full-frame equivalent when the camera records a different one.
    pub focal_length: Option<String>,
    /// Aperture, focal length, shutter speed and ISO for a frame: `ƒ11 | 27mm | 1/30 sec | ISO 800`.
    /// The focal length is the full-frame equivalent when the photo says what that is.
    pub camera_line: Option<String>,
    /// `Fired` or `Did not fire`; `None` when the camera has no flash or doesn't say.
    pub flash: Option<String>,
    /// Where the photo was taken.
    pub gps: Option<GpsPosition>,
}

impl PhotoDetails {
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// A position in signed decimal degrees (north and east positive).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpsPosition {
    pub latitude: f64,
    pub longitude: f64,
}

impl GpsPosition {
    /// `43.65320° N, 79.38320° W`: five decimal places is about a metre.
    pub fn label(&self) -> String {
        let ns = if self.latitude < 0.0 { 'S' } else { 'N' };
        let ew = if self.longitude < 0.0 { 'W' } else { 'E' };
        format!("{:.5}° {ns}, {:.5}° {ew}", self.latitude.abs(), self.longitude.abs())
    }

    /// The position on the chosen map, with a marker. Opened only when the person clicks it.
    /// OpenStreetMap opens on its Shortbread layer (`layers=S`), whose labels are sharper than the
    /// standard layer's.
    pub fn map_url(&self, service: crate::model::MapService) -> String {
        let (lat, lon) = (self.latitude, self.longitude);
        match service {
            crate::model::MapService::OpenStreetMap => format!(
                "https://www.openstreetmap.org/?mlat={lat:.6}&mlon={lon:.6}#map=16/{lat:.6}/{lon:.6}&layers=S"
            ),
            crate::model::MapService::GoogleMaps => {
                format!("https://www.google.com/maps/search/?api=1&query={lat:.6},{lon:.6}")
            }
        }
    }
}

/// Reads the details from the start of the file at `path`. A file that can't be read has none.
pub fn read(path: &Path) -> PhotoDetails {
    read_metadata(path).map(|m| from_metadata(&m)).unwrap_or_default()
}

/// Reads what the cache index keeps about the file at `path`: `None` when it can't be read.
/// A Snagit capture has no camera details, so it has nothing to keep but still counts as read.
/// The camera settings in one line, read from the file.
pub fn read_camera_line(path: &Path) -> Option<String> {
    if crate::snagit::is_snagx(path) { return None; }
    camera_line(&read_metadata(path)?)
}

pub fn read_stored(path: &Path) -> Option<StoredDetails> {
    if crate::snagit::is_snagx(path) {
        return Some(StoredDetails::default());
    }
    read_metadata(path).map(|m| StoredDetails::from_metadata(&m))
}

fn read_metadata(path: &Path) -> Option<craft_metadata::Metadata> {
    if crate::snagit::is_snagx(path) {
        return None;
    }
    let bytes = crate::tiff_head::read(&mut File::open(path).ok()?, HEADER_BYTES)?;
    if crate::heic::is_heic(&bytes) {
        return Some(craft_metadata::from_embedded(&crate::heic::embedded(&std::fs::read(path).ok()?)));
    }
    Some(craft_metadata::extract(&bytes))
}

/// The details in a file's bytes, which may be only its first part.
#[cfg(test)]
pub fn from_bytes(bytes: &[u8]) -> PhotoDetails {
    from_metadata(&craft_metadata::extract(bytes))
}

/// What `library-index.json` keeps for each photo, for searching and for noticing a caption that
/// changed in the file. Numbers are kept as numbers; empty fields are left out of the JSON.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StoredDetails {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub make: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lens: Option<String>,
    /// Seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exposure_time: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub f_number: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iso: Option<u32>,
    /// Millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focal_length: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focal_length_35mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flash_fired: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latitude: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub longitude: Option<f64>,
    /// The title stored in the file (XMP `dc:title`, IPTC object name), when it is real text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The caption stored in the file (XMP `dc:description`, IPTC caption, EXIF image
    /// description), when it is real text and not a camera's filler such as `OLYMPUS DIGITAL CAMERA`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
}

impl StoredDetails {
    pub fn from_metadata(m: &craft_metadata::Metadata) -> Self {
        let shown = from_metadata(m);
        let text = |v: &Option<String>| v.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        let camera_words = [text(&m.make), text(&m.model)];
        let real = |v: &Option<String>| text(v).filter(|s| !is_filler_text(s, &camera_words));
        Self {
            make: text(&m.make),
            model: text(&m.model),
            lens: shown.lens,
            exposure_time: m.exposure_time.filter(|v| v.is_finite() && *v > 0.0),
            f_number: m.f_number.filter(|v| v.is_finite() && *v > 0.0),
            iso: m.iso.filter(|v| *v > 0),
            focal_length: m.focal_length.filter(|v| v.is_finite() && *v > 0.0),
            focal_length_35mm: m.focal_length_35mm.filter(|v| v.is_finite() && *v > 0.0),
            flash_fired: shown.flash.as_deref().map(|f| f == "Fired"),
            latitude: shown.gps.map(|g| g.latitude),
            longitude: shown.gps.map(|g| g.longitude),
            title: real(&m.title),
            caption: real(&m.caption),
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The text PicCraft uses as the photo's caption: the file's caption, else its title.
    pub fn file_caption(&self) -> Option<&str> {
        self.caption.as_deref().or(self.title.as_deref())
    }
}

/// Text a camera or program writes into the caption or title by itself, which no person typed.
fn is_filler_text(text: &str, camera_words: &[Option<String>]) -> bool {
    let lower = text.trim().to_lowercase();
    if !lower.chars().any(|c| c.is_alphanumeric()) {
        return true;
    }
    const FILLER: &[&str] = &[
        "olympus digital camera", "sony dsc", "sony digital camera", "digital camera",
        "minolta digital camera", "konica minolta digital camera", "kodak digital still camera",
        "kodak csc", "leica digital camera", "pentax digital camera", "samsung camera pictures",
        "samsung", "exif_jpeg_picture", "default", "image", "photo", "picture", "untitled",
        "camera", "my beautiful picture", "hewlett-packard", "hp photosmart", "jfif",
        "created with gimp", "screenshot", "lg digital camera", "fujifilm digital camera",
    ];
    if FILLER.contains(&lower.as_str()) || lower.starts_with("creator: gd-jpeg") {
        return true;
    }
    // The camera's own name, such as `NIKON D90` or `Canon EOS R5`.
    let words: Vec<String> = camera_words.iter().flatten().map(|w| w.to_lowercase()).collect();
    if words.iter().any(|w| *w == lower) || (words.len() == 2 && lower == format!("{} {}", words[0], words[1])) {
        return true;
    }
    // A camera's file name, such as `DSC_0042` or `IMG_1234`.
    let file_name = lower.len() <= 16
        && ["dsc", "img", "dscn", "dscf", "p", "pict", "imag", "dcim"].iter().any(|p| {
            lower.strip_prefix(p).is_some_and(|rest| {
                let rest = rest.trim_start_matches(['_', '-', ' ']);
                let rest = rest.strip_suffix(".jpg").unwrap_or(rest);
                !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit() || c == '_' || c == '-')
            })
        });
    file_name
}

pub fn from_metadata(m: &craft_metadata::Metadata) -> PhotoDetails {
    PhotoDetails {
        lens: lens_name(m),
        exposure: exposure(m),
        focal_length: focal_length(m),
        camera_line: camera_line(m),
        flash: m.flash.and_then(|f| {
            // Bit 0x20 means the camera has no flash.
            if f.raw & 0x20 != 0 {
                None
            } else if f.fired {
                Some("Fired".to_string())
            } else {
                Some("Did not fire".to_string())
            }
        }),
        gps: m.gps.and_then(|g| {
            let in_range = g.latitude.is_finite()
                && g.longitude.is_finite()
                && g.latitude.abs() <= 90.0
                && g.longitude.abs() <= 180.0;
            // 0, 0 is what some cameras write when they have no fix.
            let blank = g.latitude == 0.0 && g.longitude == 0.0;
            (in_range && !blank).then_some(GpsPosition { latitude: g.latitude, longitude: g.longitude })
        }),
    }
}

fn lens_name(m: &craft_metadata::Metadata) -> Option<String> {
    let model = m
        .lens_model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.chars().any(|c| c.is_alphanumeric()));
    match model {
        Some(model) => Some(model.to_string()),
        None => m.lens_spec.and_then(craft_metadata::lens_spec_name),
    }
}

fn exposure(m: &craft_metadata::Metadata) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(shutter) = m.exposure_time.and_then(shutter_speed) {
        parts.push(format!("{shutter} s"));
    }
    if let Some(f) = m.f_number.filter(|f| f.is_finite() && *f > 0.0) {
        parts.push(format!("f/{}", number(f)));
    }
    if let Some(iso) = m.iso.filter(|iso| *iso > 0) {
        parts.push(format!("ISO {iso}"));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// `1/250`, `0.5` or `30`. Phones store times such as 0.005198 s, which people know as 1/192.
fn shutter_speed(seconds: f64) -> Option<String> {
    let nearest = (1.0 / seconds).round();
    if nearest.is_finite() && nearest >= 10.0 {
        return Some(format!("1/{nearest}"));
    }
    craft_metadata::format_exposure_time(seconds)
}

fn camera_line(m: &craft_metadata::Metadata) -> Option<String> {
    let real = |v: Option<f64>| v.filter(|v| v.is_finite() && *v > 0.0);
    let parts: Vec<String> = [
        real(m.f_number).map(|f| format!("\u{192}{}", number(f))),
        real(m.focal_length_35mm).or(real(m.focal_length)).map(|f| format!("{}mm", number(f))),
        m.exposure_time.and_then(shutter_speed).map(|t| format!("{t} sec")),
        m.iso.filter(|iso| *iso > 0).map(|iso| format!("ISO {iso}")),
    ].into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(" | "))
}

fn focal_length(m: &craft_metadata::Metadata) -> Option<String> {
    let focal = m.focal_length.filter(|f| f.is_finite() && *f > 0.0)?;
    let mut text = format!("{} mm", number(focal));
    if let Some(full_frame) = m.focal_length_35mm.filter(|f| f.is_finite() && *f > 0.0) {
        if (full_frame - focal).abs() >= 0.5 {
            text.push_str(&format!(" ({} mm full-frame equivalent)", number(full_frame)));
        }
    }
    Some(text)
}

/// `2.8`, `4`, `35`, `4.5`: one decimal place, without a trailing `.0`.
fn number(v: f64) -> String {
    let text = format!("{v:.1}");
    text.strip_suffix(".0").map(str::to_string).unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft_metadata::{Flash, Gps, Metadata};

    /// A JPEG holding only an Exif block written from `meta`: enough for the reader.
    fn jpeg_with(meta: &Metadata) -> Vec<u8> {
        let exif = craft_metadata::write_exif(meta);
        let mut payload = b"Exif\0\0".to_vec();
        payload.extend_from_slice(&exif);
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
        out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(&payload);
        out.extend_from_slice(&[0xFF, 0xD9]);
        out
    }

    fn sample() -> Metadata {
        Metadata {
            make: Some("Canon".into()),
            model: Some("Canon EOS R5".into()),
            lens_model: Some("RF24-105mm F4 L IS USM".into()),
            exposure_time: Some(1.0 / 250.0),
            f_number: Some(4.0),
            iso: Some(400),
            focal_length: Some(35.0),
            gps: Some(Gps { latitude: 43.6532, longitude: -79.3832, altitude: Some(76.0) }),
            ..Metadata::default()
        }
    }

    #[test]
    fn shutter_speeds_read_as_photographers_write_them() {
        for (seconds, text) in [(0.005198, "1/192"), (1.0 / 250.0, "1/250"), (1.0 / 3.0, "1/3"), (0.4, "0.4"), (30.0, "30")] {
            assert_eq!(shutter_speed(seconds).as_deref(), Some(text));
        }
        assert_eq!(shutter_speed(0.0), None);
    }

    #[test]
    fn a_snagit_capture_counts_as_read_with_no_details() {
        let stored = read_stored(Path::new("does-not-need-to-exist.snagx"));
        assert_eq!(stored, Some(StoredDetails::default()));
    }

    #[test]
    fn reads_camera_details_and_position_from_a_jpeg() {
        let d = from_bytes(&jpeg_with(&sample()));
        assert_eq!(d.lens.as_deref(), Some("RF24-105mm F4 L IS USM"));
        assert_eq!(d.exposure.as_deref(), Some("1/250 s · f/4 · ISO 400"));
        assert_eq!(d.focal_length.as_deref(), Some("35 mm"));
        assert_eq!(d.camera_line.as_deref(), Some("\u{192}4 | 35mm | 1/250 sec | ISO 400"));
        let gps = d.gps.expect("position");
        assert_eq!(gps.label(), "43.65320° N, 79.38320° W");
        let osm = gps.map_url(crate::model::MapService::OpenStreetMap);
        assert!(osm.starts_with("https://www.openstreetmap.org/?mlat=43.653200&mlon=-79.383200"));
        assert!(osm.ends_with("&layers=S"));
        assert_eq!(
            gps.map_url(crate::model::MapService::GoogleMaps),
            "https://www.google.com/maps/search/?api=1&query=43.653200,-79.383200"
        );
    }

    #[test]
    fn a_photo_without_metadata_has_no_details() {
        assert!(from_bytes(&[0xFF, 0xD8, 0xFF, 0xD9]).is_empty());
        assert!(from_bytes(b"not a picture").is_empty());
        assert!(from_bytes(&[]).is_empty());
    }

    #[test]
    fn the_start_of_a_photo_is_enough() {
        let mut bytes = jpeg_with(&sample());
        bytes.extend(std::iter::repeat(0u8).take(10_000));
        let cut = &bytes[..bytes.len() - 5_000];
        assert_eq!(from_bytes(cut).exposure.as_deref(), Some("1/250 s · f/4 · ISO 400"));
    }

    #[test]
    fn formats_each_detail() {
        let mut m = Metadata {
            exposure_time: Some(2.5),
            f_number: Some(2.8),
            focal_length: Some(4.5),
            focal_length_35mm: Some(25.0),
            lens_spec: Some([18.0, 55.0, 3.5, 5.6]),
            flash: Some(Flash { fired: true, raw: 0x01 }),
            ..Metadata::default()
        };
        let d = from_metadata(&m);
        assert_eq!(d.exposure.as_deref(), Some("2.5 s · f/2.8"));
        assert_eq!(d.focal_length.as_deref(), Some("4.5 mm (25 mm full-frame equivalent)"));
        assert_eq!(d.camera_line.as_deref(), Some("\u{192}2.8 | 25mm | 2.5 sec"), "the full-frame equivalent on a frame");
        assert_eq!(d.lens.as_deref(), Some("18.0-55.0 mm f/3.5-5.6"), "range when the lens has no name");
        assert_eq!(d.flash.as_deref(), Some("Fired"));

        m.flash = Some(Flash { fired: false, raw: 0x20 });
        assert_eq!(from_metadata(&m).flash, None, "no flash on this camera");
        m.flash = Some(Flash { fired: false, raw: 0x10 });
        assert_eq!(from_metadata(&m).flash.as_deref(), Some("Did not fire"));
        m.focal_length_35mm = Some(4.5);
        assert_eq!(from_metadata(&m).focal_length.as_deref(), Some("4.5 mm"), "same as the real focal length");
    }

    #[test]
    fn ignores_positions_that_are_blank_or_impossible() {
        let at = |latitude, longitude| Metadata { gps: Some(Gps { latitude, longitude, altitude: None }), ..Metadata::default() };
        assert_eq!(from_metadata(&at(0.0, 0.0)).gps, None);
        assert_eq!(from_metadata(&at(91.0, 10.0)).gps, None);
        assert_eq!(from_metadata(&at(f64::NAN, 10.0)).gps, None);
        let south_east = from_metadata(&at(-33.8568, 151.2153)).gps.unwrap();
        assert_eq!(south_east.label(), "33.85680° S, 151.21530° E");
    }

    #[test]
    fn camera_filler_is_not_a_caption() {
        let m = |caption: &str, title: &str| Metadata {
            make: Some("NIKON CORPORATION".into()),
            model: Some("NIKON D90".into()),
            caption: (!caption.is_empty()).then(|| caption.into()),
            title: (!title.is_empty()).then(|| title.into()),
            ..Metadata::default()
        };
        for filler in ["OLYMPUS DIGITAL CAMERA", "SONY DSC", "  ", "NIKON D90", "DSC_0042", "IMG_1234", "Exif_JPEG_PICTURE", "CREATOR: gd-jpeg v1.0"] {
            assert_eq!(StoredDetails::from_metadata(&m(filler, "")).file_caption(), None, "{filler}");
        }
        let real = StoredDetails::from_metadata(&m("Grandma's 80th birthday", ""));
        assert_eq!(real.file_caption(), Some("Grandma's 80th birthday"));
        let titled = StoredDetails::from_metadata(&m("", "Lake Louise at dawn"));
        assert_eq!(titled.file_caption(), Some("Lake Louise at dawn"), "the title when there is no caption");
        let both = StoredDetails::from_metadata(&m("On the dock", "Summer"));
        assert_eq!(both.file_caption(), Some("On the dock"), "the caption comes first");
    }

    #[test]
    fn stored_details_keep_numbers_and_leave_out_empty_fields() {
        let s = StoredDetails::from_metadata(&sample());
        assert_eq!(s.iso, Some(400));
        assert_eq!(s.latitude, Some(43.6532));
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("caption") && !json.contains("flash_fired"), "{json}");
        assert_eq!(serde_json::from_str::<StoredDetails>(&json).unwrap(), s);
        assert!(StoredDetails::from_metadata(&Metadata::default()).is_empty());
    }

    #[test]
    fn a_blank_lens_name_falls_back_to_none() {
        let m = Metadata { lens_model: Some(" ---- ".into()), ..Metadata::default() };
        assert_eq!(from_metadata(&m).lens, None);
    }
}
