use crate::tags::{canonical_tag_key, normalize_tag_text};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;

/// Maximum metadata header bytes to inspect per file so corrupted/huge files never stall workers.
const MAX_HEADER_SCAN_BYTES: u64 = 2 * 1024 * 1024; // 2 MiB safety cap

/// Canonical identifiers for read-only imported people metadata sources (for diagnostics).
pub const PEOPLE_SOURCE_XMP_MWG_RS: &str = "xmp-mwg-rs";
pub const PEOPLE_SOURCE_XMP_MP: &str = "xmp-mp";
pub const PEOPLE_SOURCE_IPTC_PERSON: &str = "iptc-person";
pub const PEOPLE_SOURCE_PICASA_INI: &str = "picasa-ini-contacts2";
pub const PEOPLE_SOURCE_PICASA_CONTACTS_XML: &str = "picasa-contacts-xml";

/// Read-only embedded metadata extracted from an image file header without decoding pixels.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmbeddedPhotoMetadata {
    /// Ordinary embedded keywords (`dc:subject`, IPTC `2:25`, EXIF `XPKeywords`).
    pub keywords: Vec<String>,
    /// Dedicated imported people/person names (`mwg-rs` Face regions, `MPReg:PersonDisplayName`,
    /// `Iptc4xmpExt:PersonInImage` / `PersonName`). Face coordinates are intentionally omitted.
    pub people: Vec<String>,
    /// Distinct metadata source identifiers that contributed `people` (e.g. `xmp-mwg-rs`).
    pub people_sources: Vec<String>,
    /// EXIF IFD0 Orientation tag (`0x0112`, values 1..=8), if present.
    pub exif_orientation: Option<u8>,
    /// XMP `tiff:Orientation` (values 1..=8), if present.
    pub xmp_orientation: Option<u8>,
    /// Formatted capture date/time from EXIF (`DateTimeOriginal` / `DateTimeDigitized` / `DateTime`)
    /// or XMP (`exif:DateTimeOriginal` / `photoshop:DateCreated` / `xmp:CreateDate`).
    pub date_taken: Option<String>,
    /// Camera make and model from EXIF IFD0 (`Make` 0x010F, `Model` 0x0110), e.g. `Canon EOS R5`.
    pub camera: Option<String>,
}

impl EmbeddedPhotoMetadata {
    /// Resolves effective embedded orientation code (1..=8) per Metadata Working Group rules:
    /// prefers EXIF IFD0 Orientation when present, falling back to XMP `tiff:Orientation`.
    pub fn effective_orientation_code(&self) -> Option<u8> {
        self.exif_orientation.or(self.xmp_orientation)
    }
}

/// Extracts read-only embedded keywords and EXIF/XMP orientation from an already-loaded image
/// byte slice (zero extra filesystem opens when called alongside thumbnail decoding).
pub fn extract_embedded_metadata_from_bytes(bytes: &[u8]) -> EmbeddedPhotoMetadata {
    if bytes.len() < 4 {
        return EmbeddedPhotoMetadata::default();
    }
    let mut cursor = Cursor::new(bytes);
    extract_metadata_from_reader(&mut cursor)
}

/// Extracts read-only embedded keywords and EXIF/XMP orientation from a photo file header.
pub fn extract_embedded_metadata(path: &Path) -> EmbeddedPhotoMetadata {
    let Ok(mut file) = File::open(path) else {
        return EmbeddedPhotoMetadata::default();
    };
    extract_metadata_from_reader(&mut file)
}

/// Extracts read-only embedded keywords from an already-loaded image byte slice (zero extra
/// filesystem opens when called alongside thumbnail decoding).
#[allow(dead_code)]
pub fn extract_embedded_keywords_from_bytes(bytes: &[u8]) -> Vec<String> {
    extract_embedded_metadata_from_bytes(bytes).keywords
}

/// Extracts read-only embedded keywords from a photo file without ever modifying it.
///
/// Supported embedded sources:
/// - **JPEG**: XMP `dc:subject` (APP1 `http://ns.adobe.com/xap/1.0/`), IPTC-IIM `2:25 Keywords`
///   (APP13 `Photoshop 3.0` / `8BIM 0x0404`), and Windows EXIF `XPKeywords` (APP1 `Exif\0\0` tag `0x9C9E`).
/// - **PNG**: XMP `iTXt` chunk (`XML:com.adobe.xmp`) `dc:subject`.
/// - **TIFF / WebP**: XMP `dc:subject` packet if present in header/chunks.
/// - **HEIC**: its EXIF and XMP items.
///
/// Returns deduplicated, whitespace-normalized keywords preserving first-seen display spelling.
#[allow(dead_code)]
pub fn extract_embedded_keywords(path: &Path) -> Vec<String> {
    extract_embedded_metadata(path).keywords
}

fn extract_metadata_from_reader<R: Read + Seek>(reader: &mut R) -> EmbeddedPhotoMetadata {
    let mut magic = [0u8; 12];
    let n = reader.read(&mut magic).unwrap_or(0);
    if n < 4 {
        return EmbeddedPhotoMetadata::default();
    }
    let _ = reader.seek(SeekFrom::Start(0));

    let mut raw_keywords = Vec::new();
    let mut raw_people = Vec::new();
    let mut people_sources = Vec::new();
    let mut exif_orientation = None;
    let mut xmp_orientation = None;
    let mut exif_date_taken = None;
    let mut exif_camera = None;
    let mut xmp_date_taken = None;
    if magic[0] == 0xFF && magic[1] == 0xD8 {
        extract_from_jpeg(
            reader,
            &mut raw_keywords,
            &mut raw_people,
            &mut people_sources,
            &mut exif_orientation,
            &mut xmp_orientation,
            &mut exif_date_taken,
            &mut exif_camera,
            &mut xmp_date_taken,
        );
    } else if n >= 8 && &magic[0..8] == b"\x89PNG\r\n\x1a\n" {
        extract_from_png(
            reader,
            &mut raw_keywords,
            &mut raw_people,
            &mut people_sources,
            &mut exif_orientation,
            &mut xmp_orientation,
            &mut exif_date_taken,
            &mut exif_camera,
            &mut xmp_date_taken,
        );
    } else if n >= 12 && &magic[0..4] == b"RIFF" && &magic[8..12] == b"WEBP" {
        extract_from_webp(
            reader,
            &mut raw_keywords,
            &mut raw_people,
            &mut people_sources,
            &mut exif_orientation,
            &mut xmp_orientation,
            &mut exif_date_taken,
            &mut exif_camera,
            &mut xmp_date_taken,
        );
    } else if (&magic[0..4] == b"II*\0") || (&magic[0..4] == b"MM\0*") {
        extract_from_tiff(
            reader,
            &mut raw_keywords,
            &mut raw_people,
            &mut people_sources,
            &mut exif_orientation,
            &mut xmp_orientation,
            &mut exif_date_taken,
            &mut exif_camera,
            &mut xmp_date_taken,
        );
    } else if crate::heic::is_heic(&magic[..n]) {
        let mut bytes = Vec::new();
        if reader.read_to_end(&mut bytes).is_ok() {
            let found = crate::heic::embedded(&bytes);
            if let Some(exif) = found.exif {
                parse_exif_ifd0(&exif, &mut raw_keywords, &mut exif_orientation, &mut exif_date_taken, &mut exif_camera);
            }
            if let Some(xmp) = found.xmp {
                parse_xmp_keywords(xmp.as_bytes(), &mut raw_keywords);
                parse_xmp_people(xmp.as_bytes(), &mut raw_people, &mut people_sources);
                xmp_date_taken = parse_xmp_date_taken(xmp.as_bytes());
            }
            // The picture is turned upright as it is opened, so this note must not turn it again.
            exif_orientation = None;
        }
    }

    EmbeddedPhotoMetadata {
        keywords: dedup_keywords(raw_keywords),
        people: dedup_keywords(raw_people),
        people_sources: dedup_sources(people_sources),
        exif_orientation,
        xmp_orientation,
        date_taken: exif_date_taken.or(xmp_date_taken),
        camera: exif_camera,
    }
}

fn dedup_sources(raw: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for s in raw {
        if seen.insert(s.clone()) {
            out.push(s);
        }
    }
    out
}

fn dedup_keywords(raw: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in raw {
        if let Some(norm) = normalize_tag_text(&item) {
            if let Some(ck) = canonical_tag_key(&norm) {
                if seen.insert(ck) {
                    out.push(norm);
                }
            }
        }
    }
    out
}

/// Scans JPEG APP segments up to Start-Of-Scan (`0xFF 0xDA`) without decoding image pixels.
#[allow(clippy::too_many_arguments)]
fn extract_from_jpeg<R: Read + Seek>(
    file: &mut R,
    out: &mut Vec<String>,
    people_out: &mut Vec<String>,
    people_sources: &mut Vec<String>,
    exif_orientation: &mut Option<u8>,
    xmp_orientation: &mut Option<u8>,
    exif_date_taken: &mut Option<String>,
    exif_camera: &mut Option<String>,
    xmp_date_taken: &mut Option<String>,
) {
    let mut soi = [0u8; 2];
    if file.read_exact(&mut soi).is_err() || soi != [0xFF, 0xD8] {
        return;
    }

    let mut total_read = 2u64;
    let mut b = [0u8; 1];
    while total_read < MAX_HEADER_SCAN_BYTES {
        // Find next 0xFF marker prefix.
        loop {
            if file.read_exact(&mut b).is_err() {
                return;
            }
            total_read += 1;
            if b[0] == 0xFF {
                break;
            }
            if total_read >= MAX_HEADER_SCAN_BYTES {
                return;
            }
        }
        // Skip fill 0xFF bytes.
        let mut marker = 0xFFu8;
        while marker == 0xFF {
            if file.read_exact(&mut b).is_err() {
                return;
            }
            total_read += 1;
            marker = b[0];
        }

        // SOS (0xDA) or EOI (0xD9) -> end of metadata headers.
        if marker == 0xDA || marker == 0xD9 {
            return;
        }
        // Standalone markers with no payload length.
        if (0xD0..=0xD8).contains(&marker) || marker == 0x01 || marker == 0x00 {
            continue;
        }

        let mut len_bytes = [0u8; 2];
        if file.read_exact(&mut len_bytes).is_err() {
            return;
        }
        total_read += 2;
        let seg_len = u16::from_be_bytes(len_bytes) as usize;
        if seg_len < 2 {
            return;
        }
        let payload_len = seg_len - 2;
        if total_read + payload_len as u64 > MAX_HEADER_SCAN_BYTES {
            return;
        }

        if marker == 0xE1 || marker == 0xED {
            let mut payload = vec![0u8; payload_len];
            if file.read_exact(&mut payload).is_err() {
                return;
            }
            total_read += payload_len as u64;

            if marker == 0xE1 {
                const XMP_PREFIX: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
                if let Some(xmp_bytes) = payload.strip_prefix(XMP_PREFIX) {
                    parse_xmp_keywords(xmp_bytes, out);
                    parse_xmp_people(xmp_bytes, people_out, people_sources);
                    if xmp_orientation.is_none() {
                        *xmp_orientation = parse_xmp_orientation(xmp_bytes);
                    }
                    if xmp_date_taken.is_none() {
                        *xmp_date_taken = parse_xmp_date_taken(xmp_bytes);
                    }
                } else if let Some(tiff_bytes) = strip_exif_tiff_header(&payload) {
                    parse_exif_ifd0(tiff_bytes, out, exif_orientation, exif_date_taken, exif_camera);
                }
            } else if marker == 0xED {
                parse_iptc_app13(&payload, out);
            }
        } else {
            if file.seek(SeekFrom::Current(payload_len as i64)).is_err() {
                return;
            }
            total_read += payload_len as u64;
        }
    }
}

/// Scans PNG chunks for `eXIf` orientation/dates/XPKeywords and `iTXt` XMP packets (`XML:com.adobe.xmp`).
#[allow(clippy::too_many_arguments)]
fn extract_from_png<R: Read + Seek>(
    file: &mut R,
    out: &mut Vec<String>,
    people_out: &mut Vec<String>,
    people_sources: &mut Vec<String>,
    exif_orientation: &mut Option<u8>,
    xmp_orientation: &mut Option<u8>,
    exif_date_taken: &mut Option<String>,
    exif_camera: &mut Option<String>,
    xmp_date_taken: &mut Option<String>,
) {
    if file.seek(SeekFrom::Start(8)).is_err() {
        return;
    }
    let mut total_read = 8u64;
    while total_read < MAX_HEADER_SCAN_BYTES {
        let mut hdr = [0u8; 8];
        if file.read_exact(&mut hdr).is_err() {
            return;
        }
        total_read += 8;
        let chunk_len = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as usize;
        let chunk_type = &hdr[4..8];
        if chunk_type == b"IEND" {
            return;
        }
        if chunk_type == b"eXIf" && chunk_len >= 8 && chunk_len <= 512 * 1024 {
            let mut data = vec![0u8; chunk_len];
            if file.read_exact(&mut data).is_err() {
                return;
            }
            let _ = file.seek(SeekFrom::Current(4)); // skip CRC
            total_read += chunk_len as u64 + 4;
            if let Some(tiff_bytes) = strip_exif_tiff_header(&data) {
                parse_exif_ifd0(tiff_bytes, out, exif_orientation, exif_date_taken, exif_camera);
            }
        } else if chunk_type == b"iTXt" && chunk_len > 20 && chunk_len <= 512 * 1024 {
            let mut data = vec![0u8; chunk_len];
            if file.read_exact(&mut data).is_err() {
                return;
            }
            let _ = file.seek(SeekFrom::Current(4)); // skip CRC
            total_read += chunk_len as u64 + 4;
            if data.starts_with(b"XML:com.adobe.xmp\0") {
                // Skip keyword\0 + comp_flag + comp_method + lang\0 + translated\0
                if let Some(pos) = find_subsequence(&data, b"<x:xmpmeta")
                    .or_else(|| find_subsequence(&data, b"<rdf:RDF"))
                {
                    parse_xmp_keywords(&data[pos..], out);
                    parse_xmp_people(&data[pos..], people_out, people_sources);
                    if xmp_orientation.is_none() {
                        *xmp_orientation = parse_xmp_orientation(&data[pos..]);
                    }
                    if xmp_date_taken.is_none() {
                        *xmp_date_taken = parse_xmp_date_taken(&data[pos..]);
                    }
                }
            }
        } else {
            if file
                .seek(SeekFrom::Current(chunk_len as i64 + 4))
                .is_err()
            {
                return;
            }
            total_read += chunk_len as u64 + 4;
        }
    }
}

/// Scans RIFF WebP chunks for `XMP ` or `EXIF` chunks.
#[allow(clippy::too_many_arguments)]
fn extract_from_webp<R: Read + Seek>(
    file: &mut R,
    out: &mut Vec<String>,
    people_out: &mut Vec<String>,
    people_sources: &mut Vec<String>,
    exif_orientation: &mut Option<u8>,
    xmp_orientation: &mut Option<u8>,
    exif_date_taken: &mut Option<String>,
    exif_camera: &mut Option<String>,
    xmp_date_taken: &mut Option<String>,
) {
    if file.seek(SeekFrom::Start(12)).is_err() {
        return;
    }
    let mut total_read = 12u64;
    while total_read < MAX_HEADER_SCAN_BYTES {
        let mut hdr = [0u8; 8];
        if file.read_exact(&mut hdr).is_err() {
            return;
        }
        total_read += 8;
        let fourcc = &hdr[0..4];
        let size = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as usize;
        let padded = size + (size & 1);
        if (fourcc == b"XMP " || fourcc == b"EXIF") && size <= 512 * 1024 {
            let mut data = vec![0u8; size];
            if file.read_exact(&mut data).is_err() {
                return;
            }
            if size & 1 == 1 {
                let _ = file.seek(SeekFrom::Current(1));
            }
            total_read += padded as u64;
            if fourcc == b"XMP " {
                parse_xmp_keywords(&data, out);
                parse_xmp_people(&data, people_out, people_sources);
                if xmp_orientation.is_none() {
                    *xmp_orientation = parse_xmp_orientation(&data);
                }
                if xmp_date_taken.is_none() {
                    *xmp_date_taken = parse_xmp_date_taken(&data);
                }
            } else if let Some(tiff_slice) = strip_exif_tiff_header(&data) {
                parse_exif_ifd0(tiff_slice, out, exif_orientation, exif_date_taken, exif_camera);
            }
        } else {
            if file.seek(SeekFrom::Current(padded as i64)).is_err() {
                return;
            }
            total_read += padded as u64;
        }
    }
}

/// Extracts EXIF `XPKeywords`, IFD0 Orientation, Date Taken, and TIFF XMP packets from a TIFF file header.
#[allow(clippy::too_many_arguments)]
fn extract_from_tiff<R: Read + Seek>(
    file: &mut R,
    out: &mut Vec<String>,
    people_out: &mut Vec<String>,
    people_sources: &mut Vec<String>,
    exif_orientation: &mut Option<u8>,
    xmp_orientation: &mut Option<u8>,
    exif_date_taken: &mut Option<String>,
    exif_camera: &mut Option<String>,
    xmp_date_taken: &mut Option<String>,
) {
    if let Some(buf) = crate::tiff_head::read(file, MAX_HEADER_SCAN_BYTES) {
        parse_exif_ifd0(&buf, out, exif_orientation, exif_date_taken, exif_camera);
        if let Some(pos) = find_subsequence(&buf, b"<x:xmpmeta")
            .or_else(|| find_subsequence(&buf, b"<rdf:RDF"))
        {
            parse_xmp_keywords(&buf[pos..], out);
            parse_xmp_people(&buf[pos..], people_out, people_sources);
            if xmp_orientation.is_none() {
                *xmp_orientation = parse_xmp_orientation(&buf[pos..]);
            }
            if xmp_date_taken.is_none() {
                *xmp_date_taken = parse_xmp_date_taken(&buf[pos..]);
            }
        }
    }
}

/// Parses XMP `<dc:subject><rdf:Bag><rdf:li>...</rdf:li></rdf:Bag></dc:subject>`
/// (standard keyword container written by Picasa 3, Lightroom, Windows Explorer, Apple Photos, etc.).
pub fn parse_xmp_keywords(xmp_bytes: &[u8], out: &mut Vec<String>) {
    let text = String::from_utf8_lossy(xmp_bytes);
    let mut cursor = text.as_ref();

    while let Some(start_idx) = find_tag_start(cursor, "dc:subject") {
        let after_start = &cursor[start_idx..];
        let Some(open_end) = after_start.find('>') else {
            break;
        };
        let body = &after_start[open_end + 1..];
        let Some(close_idx) = find_tag_close(body, "dc:subject") else {
            break;
        };
        let subject_block = &body[..close_idx];
        extract_rdf_li_items(subject_block, out);
        cursor = &body[close_idx..];
    }
}

/// Parses read-only XMP people/face name metadata WITHOUT extracting or exposing private face
/// bounding-box coordinates (`mwg-rs:Area`, `MPReg:Rectangle`, etc.):
/// - MWG-RS (`mwg-rs:RegionList` / `mwgrs:RegionList` Face regions: `mwg-rs:Name`)
/// - Microsoft Photo Region Schema (`MPReg:PersonDisplayName` / `mpReg:PersonDisplayName`)
/// - IPTC Extension (`Iptc4xmpExt:PersonInImage`, `iptcExt:PersonInImage`, `Iptc4xmpExt:PersonName`)
pub fn parse_xmp_people(
    xmp_bytes: &[u8],
    people_out: &mut Vec<String>,
    sources_out: &mut Vec<String>,
) {
    let text = String::from_utf8_lossy(xmp_bytes);
    let src = text.as_ref();

    // 1. MWG-RS Face regions (`mwg-rs:RegionList` / `mwgrs:RegionList`)
    let mut found_mwg = false;
    for list_tag in ["mwg-rs:RegionList", "mwgrs:RegionList"] {
        let mut cursor = src;
        while let Some(start_idx) = find_tag_start(cursor, list_tag) {
            let after_start = &cursor[start_idx..];
            let Some(open_end) = after_start.find('>') else {
                break;
            };
            let body = &after_start[open_end + 1..];
            let Some(close_idx) = find_tag_close(body, list_tag) else {
                break;
            };
            let block = &body[..close_idx];
            if extract_mwg_face_names(block, people_out) {
                found_mwg = true;
            }
            cursor = &body[close_idx..];
        }
    }
    if found_mwg {
        sources_out.push(PEOPLE_SOURCE_XMP_MWG_RS.to_string());
    }

    // 2. Microsoft Photo Region Schema (`MPReg:PersonDisplayName` / `mpReg:PersonDisplayName`)
    let mut found_mp = false;
    for field in [
        "MPReg:PersonDisplayName",
        "mpReg:PersonDisplayName",
        "MP:PersonDisplayName",
    ] {
        for raw_name in extract_all_xmp_scalars(src, field) {
            let decoded = decode_xml_entities(&raw_name);
            if let Some(clean) = normalize_person_name(&decoded) {
                people_out.push(clean);
                found_mp = true;
            }
        }
    }
    if found_mp {
        sources_out.push(PEOPLE_SOURCE_XMP_MP.to_string());
    }

    // 3. IPTC Extension (`Iptc4xmpExt:PersonInImage`, `iptcExt:PersonInImage`, `PersonName`)
    let mut found_iptc_person = false;
    for container_tag in ["Iptc4xmpExt:PersonInImage", "iptcExt:PersonInImage"] {
        let mut cursor = src;
        while let Some(start_idx) = find_tag_start(cursor, container_tag) {
            let after_start = &cursor[start_idx..];
            let Some(open_end) = after_start.find('>') else {
                break;
            };
            let body = &after_start[open_end + 1..];
            let Some(close_idx) = find_tag_close(body, container_tag) else {
                break;
            };
            let block = &body[..close_idx];
            let mut items = Vec::new();
            extract_rdf_li_items(block, &mut items);
            for item in items {
                if let Some(clean) = normalize_person_name(&item) {
                    people_out.push(clean);
                    found_iptc_person = true;
                }
            }
            cursor = &body[close_idx..];
        }
    }
    for person_name_tag in ["Iptc4xmpExt:PersonName", "iptcExt:PersonName"] {
        for raw_name in extract_all_xmp_scalars(src, person_name_tag) {
            let decoded = decode_xml_entities(&raw_name);
            if let Some(clean) = normalize_person_name(&decoded) {
                people_out.push(clean);
                found_iptc_person = true;
            }
        }
    }
    if found_iptc_person {
        sources_out.push(PEOPLE_SOURCE_IPTC_PERSON.to_string());
    }
}

/// Normalizes an imported person name and filters out empty or generic unknown sentinels.
fn normalize_person_name(raw: &str) -> Option<String> {
    let norm = normalize_tag_text(raw)?;
    if norm.eq_ignore_ascii_case("unknown") || norm == "???" {
        return None;
    }
    Some(norm)
}

/// Extracts person names from `<rdf:li>...</rdf:li>` entries inside an MWG-RS `RegionList`,
/// accepting only `Face` regions (or regions where `Type` is omitted) and ignoring non-face
/// regions like `Pet`, `BarCode`, or `Focus`. Never extracts face coordinates.
fn extract_mwg_face_names(region_list_block: &str, out: &mut Vec<String>) -> bool {
    let mut found_any = false;
    let mut cursor = region_list_block;
    while let Some(li_pos) = cursor.find("<rdf:li") {
        let rest = &cursor[li_pos..];
        let after_tag_name = &rest[7..];
        if !after_tag_name
            .chars()
            .next()
            .map(|c| c == '>' || c == '/' || c.is_whitespace())
            .unwrap_or(false)
        {
            cursor = after_tag_name;
            continue;
        }
        let Some(open_gt) = rest.find('>') else {
            break;
        };
        let (entry_slice, next_cursor) = if rest[..open_gt].ends_with('/') {
            (&rest[..=open_gt], &rest[open_gt + 1..])
        } else {
            // Find matching `</rdf:li>` accounting for any nested `<rdf:li` if malformed/nested.
            let mut depth = 1usize;
            let mut scan = open_gt + 1;
            let mut end_pos = None;
            while scan < rest.len() {
                let next_open = rest[scan..].find("<rdf:li").map(|p| scan + p);
                let next_close = rest[scan..].find("</rdf:li>").map(|p| scan + p);
                match (next_open, next_close) {
                    (Some(o), Some(c)) if o < c => {
                        let after_o = &rest[o + 7..];
                        let is_li = after_o
                            .chars()
                            .next()
                            .map(|ch| ch == '>' || ch == '/' || ch.is_whitespace())
                            .unwrap_or(false);
                        if is_li {
                            depth += 1;
                        }
                        scan = o + 7;
                    }
                    (_, Some(c)) => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            end_pos = Some(c);
                            break;
                        }
                        scan = c + 9;
                    }
                    _ => break,
                }
            }
            match end_pos {
                Some(ep) => (&rest[..ep + 9], &rest[ep + 9..]),
                None => (&rest[..], ""),
            }
        };

        let region_type = extract_xmp_scalar(entry_slice, "mwg-rs:Type")
            .or_else(|| extract_xmp_scalar(entry_slice, "mwgrs:Type"));
        let is_face = region_type
            .as_deref()
            .map(|t| t.trim().eq_ignore_ascii_case("face"))
            .unwrap_or(true);
        if is_face {
            let raw_name = extract_xmp_scalar(entry_slice, "mwg-rs:Name")
                .or_else(|| extract_xmp_scalar(entry_slice, "mwgrs:Name"));
            if let Some(rn) = raw_name {
                let decoded = decode_xml_entities(&rn);
                if let Some(clean) = normalize_person_name(&decoded) {
                    out.push(clean);
                    found_any = true;
                }
            }
        }
        cursor = next_cursor;
    }
    found_any
}

/// Extracts all occurrences of an XMP scalar field in either element (`<ns:Field>val</ns:Field>`)
/// or attribute (`ns:Field="val"`) form.
fn extract_all_xmp_scalars(text: &str, field: &str) -> Vec<String> {
    let mut results = Vec::new();
    let close_tag = format!("</{}>", field);
    let mut cursor = text;
    while let Some(pos) = cursor.find(field) {
        // Ensure we didn't match a suffix of another tag name (e.g. `foo:MPReg:PersonDisplayName`).
        if pos > 0 {
            let prev = cursor.as_bytes()[pos - 1];
            if prev.is_ascii_alphanumeric() || prev == b':' || prev == b'_' || prev == b'-' {
                cursor = &cursor[pos + field.len()..];
                continue;
            }
        }
        let after = &cursor[pos + field.len()..];
        if let Some(rest) = after.strip_prefix('>') {
            if let Some(end) = rest.find(&close_tag) {
                let v = rest[..end].trim();
                if !v.is_empty() && !v.contains('<') {
                    results.push(v.to_string());
                }
                cursor = &rest[end + close_tag.len()..];
                continue;
            }
        } else {
            let trimmed = after.trim_start();
            if let Some(eq_rest) = trimmed.strip_prefix('=') {
                let q = eq_rest.trim_start();
                if let Some(quote) = q.chars().next().filter(|&c| c == '"' || c == '\'') {
                    let inner = &q[1..];
                    if let Some(end_q) = inner.find(quote) {
                        let v = inner[..end_q].trim();
                        if !v.is_empty() {
                            results.push(v.to_string());
                        }
                        cursor = &inner[end_q + 1..];
                        continue;
                    }
                }
            }
        }
        cursor = after;
    }
    results
}

fn find_tag_start(s: &str, tag: &str) -> Option<usize> {
    let needle = format!("<{}", tag);
    s.find(&needle)
}

fn find_tag_close(s: &str, tag: &str) -> Option<usize> {
    let needle = format!("</{}>", tag);
    s.find(&needle)
}

fn extract_rdf_li_items(block: &str, out: &mut Vec<String>) {
    let mut cursor = block;
    while let Some(li_pos) = cursor.find("<rdf:li") {
        let rest = &cursor[li_pos + 7..];
        // Ensure next char is whitespace, '>', or '/' (not e.g. `<rdf:list`).
        if !rest
            .chars()
            .next()
            .map(|c| c == '>' || c == '/' || c.is_whitespace())
            .unwrap_or(false)
        {
            cursor = rest;
            continue;
        }
        let Some(gt) = rest.find('>') else {
            break;
        };
        if rest[..gt].ends_with('/') {
            cursor = &rest[gt + 1..];
            continue;
        }
        let inner = &rest[gt + 1..];
        let Some(end_li) = inner.find("</rdf:li>") else {
            break;
        };
        let val = decode_xml_entities(&inner[..end_li]);
        if let Some(norm) = normalize_tag_text(&val) {
            out.push(norm);
        }
        cursor = &inner[end_li + 9..];
    }
}

fn decode_xml_entities(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '&' {
            let mut entity = String::new();
            let mut closed = false;
            for ec in chars.by_ref() {
                if ec == ';' {
                    closed = true;
                    break;
                }
                entity.push(ec);
                if entity.len() > 12 {
                    break;
                }
            }
            if closed {
                match entity.as_str() {
                    "amp" => out.push('&'),
                    "lt" => out.push('<'),
                    "gt" => out.push('>'),
                    "quot" => out.push('"'),
                    "apos" => out.push('\''),
                    s if s.starts_with("#x") || s.starts_with("#X") => {
                        if let Ok(code) = u32::from_str_radix(&s[2..], 16) {
                            if let Some(c) = char::from_u32(code) {
                                out.push(c);
                                continue;
                            }
                        }
                        out.push('&');
                        out.push_str(s);
                        out.push(';');
                    }
                    s if s.starts_with('#') => {
                        if let Ok(code) = s[1..].parse::<u32>() {
                            if let Some(c) = char::from_u32(code) {
                                out.push(c);
                                continue;
                            }
                        }
                        out.push('&');
                        out.push_str(s);
                        out.push(';');
                    }
                    other => {
                        out.push('&');
                        out.push_str(other);
                        out.push(';');
                    }
                }
            } else {
                out.push('&');
                out.push_str(&entity);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Parses JPEG APP13 Photoshop IRB (`8BIM` resource `0x0404`) for IPTC-IIM `2:25 Keywords`.
pub fn parse_iptc_app13(payload: &[u8], out: &mut Vec<String>) {
    const PS_PREFIX: &[u8] = b"Photoshop 3.0\0";
    let Some(mut data) = payload.strip_prefix(PS_PREFIX) else {
        return;
    };

    while data.len() >= 12 {
        if &data[0..4] != b"8BIM" {
            break;
        }
        let res_id = u16::from_be_bytes([data[4], data[5]]);
        let name_len = data[6] as usize;
        // Pascal string padded to even total length (including the 1-byte length prefix).
        let name_total = (1 + name_len + 1) & !1;
        let size_offset = 6 + name_total;
        if data.len() < size_offset + 4 {
            break;
        }
        let res_size = u32::from_be_bytes([
            data[size_offset],
            data[size_offset + 1],
            data[size_offset + 2],
            data[size_offset + 3],
        ]) as usize;
        let body_start = size_offset + 4;
        let body_end = body_start.saturating_add(res_size);
        if body_end > data.len() {
            break;
        }
        if res_id == 0x0404 {
            parse_iptc_iim_block(&data[body_start..body_end], out);
        }
        let next = body_start + ((res_size + 1) & !1);
        if next > data.len() {
            break;
        }
        data = &data[next..];
    }
}

/// Parses IPTC-IIM dataset stream extracting Record 2, Dataset 25 (`0x1C 0x02 0x19` Keywords).
pub fn parse_iptc_iim_block(block: &[u8], out: &mut Vec<String>) {
    let mut i = 0usize;
    while i + 5 <= block.len() {
        if block[i] != 0x1C {
            i += 1;
            continue;
        }
        let record = block[i + 1];
        let dataset = block[i + 2];
        let raw_len = u16::from_be_bytes([block[i + 3], block[i + 4]]) as usize;
        i += 5;

        let data_len = if raw_len & 0x8000 == 0 {
            raw_len
        } else {
            let ext_bytes = raw_len & 0x7FFF;
            if ext_bytes == 0 || ext_bytes > 4 || i + ext_bytes > block.len() {
                break;
            }
            let mut len_val = 0usize;
            for &b in &block[i..i + ext_bytes] {
                len_val = (len_val << 8) | (b as usize);
            }
            i += ext_bytes;
            len_val
        };

        if i + data_len > block.len() {
            break;
        }
        if record == 2 && dataset == 25 && data_len > 0 {
            let bytes = &block[i..i + data_len];
            let s = match std::str::from_utf8(bytes) {
                Ok(valid) => valid.to_string(),
                Err(_) => bytes.iter().map(|&b| b as char).collect(),
            };
            if let Some(norm) = normalize_tag_text(&s) {
                out.push(norm);
            }
        }
        i += data_len;
    }
}

/// Strips standard `Exif\0\0` (or tolerant `Exif\0?`) prefix and returns the underlying TIFF slice.
fn strip_exif_tiff_header(payload: &[u8]) -> Option<&[u8]> {
    if payload.len() >= 14 && &payload[0..5] == b"Exif\0" {
        let rest = &payload[6..];
        if rest.starts_with(b"II*\0") || rest.starts_with(b"MM\0*") {
            return Some(rest);
        }
        let rest5 = &payload[5..];
        if rest5.starts_with(b"II*\0") || rest5.starts_with(b"MM\0*") {
            return Some(rest5);
        }
    }
    if payload.len() >= 8 && (payload.starts_with(b"II*\0") || payload.starts_with(b"MM\0*")) {
        return Some(payload);
    }
    None
}

/// Parses XMP `tiff:Orientation` in either element form (`<tiff:Orientation>6</tiff:Orientation>`)
/// or attribute form (`tiff:Orientation="6"` / `tiff:Orientation='6'`).
pub fn parse_xmp_orientation(xmp_bytes: &[u8]) -> Option<u8> {
    let text = String::from_utf8_lossy(xmp_bytes);
    let mut cursor = text.as_ref();
    while let Some(pos) = cursor.find("tiff:Orientation") {
        let after = &cursor[pos + "tiff:Orientation".len()..];
        if after.starts_with('>') {
            let rest = &after[1..];
            if let Some(end) = rest.find("</tiff:Orientation>") {
                if let Ok(v) = rest[..end].trim().parse::<u8>() {
                    if (1..=8).contains(&v) {
                        return Some(v);
                    }
                }
            }
        } else {
            let trimmed = after.trim_start();
            if let Some(eq_rest) = trimmed.strip_prefix('=') {
                let q = eq_rest.trim_start();
                if let Some(quote) = q.chars().next().filter(|&c| c == '"' || c == '\'') {
                    let inner = &q[1..];
                    if let Some(end_q) = inner.find(quote) {
                        if let Ok(v) = inner[..end_q].trim().parse::<u8>() {
                            if (1..=8).contains(&v) {
                                return Some(v);
                            }
                        }
                    }
                }
            }
        }
        cursor = after;
    }
    None
}

/// Read-only per-folder metadata parsed once from Picasa 3 `.picasa.ini` / `Picasa.ini`:
/// clockwise rotation directives (`rotate=rotate(1..3)`) and resolved people names from
/// `[Contacts2]` / `[Contacts]` + per-photo `faces=` entries (face coordinates are discarded).
#[derive(Debug, Clone, Default)]
pub struct PicasaIniFolderData {
    pub rotations: HashMap<String, u8>,
    pub people_by_file: HashMap<String, Vec<String>>,
    pub sources_by_file: HashMap<String, Vec<String>>,
}

/// Parses read-only Picasa global `contacts.xml` (`<contact id="..." name="..."/>`) into a
/// lowercased contact-ID -> normalized display-name lookup table.
pub fn parse_picasa_contacts_xml(xml: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut cursor = xml;
    while let Some(pos) = cursor.find("<contact") {
        let rest = &cursor[pos + 8..];
        if !rest
            .chars()
            .next()
            .map(|c| c.is_whitespace() || c == '>' || c == '/')
            .unwrap_or(false)
        {
            cursor = rest;
            continue;
        }
        let Some(end_gt) = rest.find('>') else {
            break;
        };
        let tag_attrs = &rest[..end_gt];
        if let (Some(raw_id), Some(raw_name)) = (
            extract_xml_attr(tag_attrs, "id"),
            extract_xml_attr(tag_attrs, "name")
                .filter(|s| !s.trim().is_empty())
                .or_else(|| extract_xml_attr(tag_attrs, "display")),
        ) {
            let id_lower = raw_id.trim().to_ascii_lowercase();
            let decoded = decode_xml_entities(&raw_name);
            if !id_lower.is_empty() && id_lower != "ffffffffffffffff" {
                if let Some(clean_name) = normalize_person_name(&decoded) {
                    map.insert(id_lower, clean_name);
                }
            }
        }
        cursor = &rest[end_gt + 1..];
    }
    map
}

fn extract_xml_attr(attrs: &str, name: &str) -> Option<String> {
    let mut cursor = attrs;
    while let Some(pos) = cursor.find(name) {
        if pos > 0 {
            let prev = cursor.as_bytes()[pos - 1];
            if !prev.is_ascii_whitespace() {
                cursor = &cursor[pos + name.len()..];
                continue;
            }
        }
        let after = cursor[pos + name.len()..].trim_start();
        if let Some(eq_rest) = after.strip_prefix('=') {
            let q = eq_rest.trim_start();
            if let Some(quote) = q.chars().next().filter(|&c| c == '"' || c == '\'') {
                let inner = &q[1..];
                if let Some(end_q) = inner.find(quote) {
                    return Some(inner[..end_q].to_string());
                }
            }
        }
        cursor = &cursor[pos + name.len()..];
    }
    None
}

/// Loads Picasa's optional global `contacts.xml` once per process (read-only fallback for older
/// `.picasa.ini` files whose `faces=` reference contact IDs omitted from local `[Contacts2]`).
fn load_picasa_global_contacts_once() -> &'static HashMap<String, String> {
    static GLOBAL_CONTACTS: std::sync::OnceLock<HashMap<String, String>> =
        std::sync::OnceLock::new();
    GLOBAL_CONTACTS.get_or_init(|| {
        let mut candidates = Vec::new();
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            let base = std::path::PathBuf::from(local_app_data).join("Google");
            candidates.push(base.join("Picasa2").join("contacts").join("contacts.xml"));
            candidates.push(base.join("Picasa3").join("contacts").join("contacts.xml"));
        }
        if let Ok(home) = std::env::var("HOME") {
            let base = std::path::PathBuf::from(home);
            candidates.push(
                base.join("Library")
                    .join("Application Support")
                    .join("Google")
                    .join("Picasa3")
                    .join("contacts")
                    .join("contacts.xml"),
            );
            candidates.push(
                base.join("Library")
                    .join("Application Support")
                    .join("Google")
                    .join("Picasa2")
                    .join("contacts")
                    .join("contacts.xml"),
            );
        }
        let mut merged = HashMap::new();
        for path in candidates {
            if let Ok(bytes) = std::fs::read(&path) {
                let text = String::from_utf8_lossy(&bytes);
                for (k, v) in parse_picasa_contacts_xml(&text) {
                    merged.entry(k).or_insert(v);
                }
            }
        }
        merged
    })
}

/// Parses read-only Picasa 3 `.picasa.ini` / `Picasa.ini` content into rotations and resolved
/// per-photo people names (using `[Contacts2]` / `[Contacts]` first, then optional `global_contacts`
/// fallback). Face `rect64(...)` coordinates are intentionally discarded.
pub fn parse_picasa_ini_folder_with_fallback(
    content: &str,
    global_contacts: Option<&HashMap<String, String>>,
) -> PicasaIniFolderData {
    let mut data = PicasaIniFolderData::default();
    let mut local_contacts: HashMap<String, String> = HashMap::new();
    let mut raw_faces_by_file: Vec<(String, String)> = Vec::new();

    enum SectionKind {
        None,
        Contacts,
        File(String),
    }

    let mut current = SectionKind::None;
    let stripped = content.trim_start_matches('\u{feff}');
    for raw_line in stripped.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') && line.len() > 2 {
            let sec = line[1..line.len() - 1].trim();
            if sec.eq_ignore_ascii_case("Contacts2") || sec.eq_ignore_ascii_case("Contacts") {
                current = SectionKind::Contacts;
            } else if sec.eq_ignore_ascii_case("Picasa")
                || sec.starts_with("encoding")
                || sec.starts_with('.')
            {
                current = SectionKind::None;
            } else {
                current = SectionKind::File(sec.to_lowercase());
            }
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match &current {
            SectionKind::None => {}
            SectionKind::Contacts => {
                let id_lower = key.to_ascii_lowercase();
                if id_lower.is_empty() || id_lower == "ffffffffffffffff" {
                    continue;
                }
                // Format: `<hex_id>=<Display Name>;<Optional Nickname>;<Optional Email>`
                if let Some(first_field) = val.split(';').next() {
                    if let Some(clean_name) = normalize_person_name(first_field) {
                        local_contacts.insert(id_lower, clean_name);
                    }
                }
            }
            SectionKind::File(fname) => {
                if key.eq_ignore_ascii_case("rotate") {
                    let inner = val
                        .strip_prefix("rotate(")
                        .or_else(|| val.strip_prefix("ROTATE("))
                        .and_then(|s| s.strip_suffix(')'))
                        .map(str::trim);
                    if let Some(steps_str) = inner {
                        if let Ok(steps) = steps_str.parse::<u8>() {
                            let norm = steps % 4;
                            if norm != 0 {
                                data.rotations.insert(fname.clone(), norm);
                            }
                        }
                    }
                } else if key.eq_ignore_ascii_case("faces") && !val.is_empty() {
                    raw_faces_by_file.push((fname.clone(), val.to_string()));
                }
            }
        }
    }

    // Resolve `faces=rect64(...),<contact_id>;...` after reading the whole file so `[Contacts2]`
    // works regardless of whether it appears at the top or bottom of `.picasa.ini`.
    for (fname, faces_val) in raw_faces_by_file {
        let mut names = Vec::new();
        let mut sources = Vec::new();
        for entry in faces_val.split(';') {
            let trimmed = entry.trim();
            if trimmed.is_empty() {
                continue;
            }
            // Expected `rect64(hex),contact_id` (discard rect64 coordinates completely).
            let Some((_, raw_id)) = trimmed.rsplit_once(',') else {
                continue;
            };
            let id_lower = raw_id.trim().to_ascii_lowercase();
            if id_lower.is_empty() || id_lower == "ffffffffffffffff" {
                continue;
            }
            if let Some(name) = local_contacts.get(&id_lower) {
                names.push(name.clone());
                sources.push(PEOPLE_SOURCE_PICASA_INI.to_string());
            } else if let Some(name) = global_contacts.and_then(|m| m.get(&id_lower)) {
                names.push(name.clone());
                sources.push(PEOPLE_SOURCE_PICASA_CONTACTS_XML.to_string());
            }
        }
        let deduped = dedup_keywords(names);
        if !deduped.is_empty() {
            let entry_names = data.people_by_file.entry(fname.clone()).or_default();
            entry_names.extend(deduped);
            *entry_names = dedup_keywords(std::mem::take(entry_names));

            let entry_src = data.sources_by_file.entry(fname).or_default();
            entry_src.extend(sources);
            *entry_src = dedup_sources(std::mem::take(entry_src));
        }
    }

    data
}

/// Parses read-only Picasa 3 `.picasa.ini` / `Picasa.ini` rotation directives (`rotate=rotate(1..3)`)
/// mapping lowercased bare filenames to 90° clockwise rotation steps (`1` = 90°, `2` = 180°, `3` = 270°).
#[allow(dead_code)]
pub fn parse_picasa_ini_rotations(content: &str) -> HashMap<String, u8> {
    parse_picasa_ini_folder_with_fallback(content, None).rotations
}

/// Reads `.picasa.ini` (or legacy `Picasa.ini`) read-only from `folder` once, returning both
/// rotations and resolved people names (falling back to global Picasa `contacts.xml` if needed).
pub fn load_picasa_ini_folder(folder: &Path) -> PicasaIniFolderData {
    let global = load_picasa_global_contacts_once();
    for name in [".picasa.ini", "Picasa.ini"] {
        let candidate = folder.join(name);
        if let Ok(bytes) = std::fs::read(&candidate) {
            let text = String::from_utf8_lossy(&bytes);
            let parsed = parse_picasa_ini_folder_with_fallback(&text, Some(global));
            if !parsed.rotations.is_empty() || !parsed.people_by_file.is_empty() {
                return parsed;
            }
        }
    }
    PicasaIniFolderData::default()
}

/// Reads `.picasa.ini` (or legacy `Picasa.ini`) read-only from `folder` if present.
#[allow(dead_code)]
pub fn load_picasa_ini_rotations(folder: &Path) -> HashMap<String, u8> {
    load_picasa_ini_folder(folder).rotations
}

/// Normalizes EXIF (`"YYYY:MM:DD HH:MM:SS"`) or ISO-8601 (`"YYYY-MM-DDTHH:MM:SS..."`) capture
/// timestamps into a clean human-readable string (`"YYYY-MM-DD HH:MM"` or `"YYYY-MM-DD"`).
pub fn format_capture_date(raw: &str) -> Option<String> {
    let s = raw.trim().trim_end_matches('\0').trim();
    if s.len() < 10 {
        return None;
    }
    let bytes = s.as_bytes();
    if !(bytes[0..4].iter().all(|b| b.is_ascii_digit())
        && (bytes[4] == b':' || bytes[4] == b'-')
        && bytes[5..7].iter().all(|b| b.is_ascii_digit())
        && (bytes[7] == b':' || bytes[7] == b'-')
        && bytes[8..10].iter().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let year: u32 = s[0..4].parse().ok()?;
    let month: u32 = s[5..7].parse().ok()?;
    let day: u32 = s[8..10].parse().ok()?;
    if !(1800..=2200).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    if s.len() >= 16 {
        let sep = bytes[10];
        if (sep == b' ' || sep == b'T' || sep == b't')
            && bytes[11..13].iter().all(|b| b.is_ascii_digit())
            && bytes[13] == b':'
            && bytes[14..16].iter().all(|b| b.is_ascii_digit())
        {
            let hour: u32 = s[11..13].parse().ok()?;
            let min: u32 = s[14..16].parse().ok()?;
            if hour <= 23 && min <= 59 {
                return Some(format!(
                    "{:04}-{:02}-{:02} {:02}:{:02}",
                    year, month, day, hour, min
                ));
            }
        }
    }
    Some(format!("{:04}-{:02}-{:02}", year, month, day))
}

/// Parses XMP capture date fields (`exif:DateTimeOriginal`, `photoshop:DateCreated`,
/// `xmp:CreateDate`) in either element or attribute form.
pub fn parse_xmp_date_taken(xmp_bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(xmp_bytes);
    for field in [
        "exif:DateTimeOriginal",
        "photoshop:DateCreated",
        "xmp:CreateDate",
    ] {
        if let Some(val) = extract_xmp_scalar(&text, field) {
            if let Some(formatted) = format_capture_date(&val) {
                return Some(formatted);
            }
        }
    }
    None
}

fn extract_xmp_scalar(text: &str, field: &str) -> Option<String> {
    let close_tag = format!("</{}>", field);
    let mut cursor = text;
    while let Some(pos) = cursor.find(field) {
        let after = &cursor[pos + field.len()..];
        if after.starts_with('>') {
            let rest = &after[1..];
            if let Some(end) = rest.find(&close_tag) {
                let v = rest[..end].trim();
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        } else {
            let trimmed = after.trim_start();
            if let Some(eq_rest) = trimmed.strip_prefix('=') {
                let q = eq_rest.trim_start();
                if let Some(quote) = q.chars().next().filter(|&c| c == '"' || c == '\'') {
                    let inner = &q[1..];
                    if let Some(end_q) = inner.find(quote) {
                        let v = inner[..end_q].trim();
                        if !v.is_empty() {
                            return Some(v.to_string());
                        }
                    }
                }
            }
        }
        cursor = after;
    }
    None
}

/// Parses TIFF/EXIF IFD0 (and linked EXIF Sub-IFD `0x8769`) for Orientation (`0x0112`),
/// capture date (`DateTimeOriginal` `0x9003` -> `DateTimeDigitized` `0x9004` -> IFD0 `DateTime`
/// `0x0132`), and Windows `XPKeywords` (`0x9C9E`).
fn parse_exif_ifd0(
    tiff: &[u8],
    out: &mut Vec<String>,
    exif_orientation: &mut Option<u8>,
    exif_date_taken: &mut Option<String>,
    exif_camera: &mut Option<String>,
) {
    if tiff.len() < 8 {
        return;
    }
    let little_endian = match &tiff[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return,
    };
    let read_u16 = |off: usize| -> Option<u16> {
        let b = tiff.get(off..off + 2)?;
        Some(if little_endian {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        })
    };
    let read_u32 = |off: usize| -> Option<u32> {
        let b = tiff.get(off..off + 4)?;
        Some(if little_endian {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        })
    };
    let read_ascii_entry = |entry_off: usize| -> Option<String> {
        let count = read_u32(entry_off + 4)? as usize;
        if count < 10 || count > 128 {
            return None;
        }
        let val_off = read_u32(entry_off + 8)? as usize;
        let slice = tiff.get(val_off..val_off.saturating_add(count))?;
        let text = String::from_utf8_lossy(slice);
        format_capture_date(&text)
    };

    if read_u16(2) != Some(42) {
        return;
    }
    let Some(ifd0_off) = read_u32(4).map(|v| v as usize) else {
        return;
    };
    let Some(entry_count) = read_u16(ifd0_off).map(|v| v as usize) else {
        return;
    };

    let mut exif_sub_ifd_off: Option<usize> = None;
    let mut ifd0_datetime: Option<String> = None;
    let mut cam_make: Option<String> = None;
    let mut cam_model: Option<String> = None;

    for idx in 0..entry_count.min(256) {
        let entry_off = ifd0_off + 2 + idx * 12;
        if entry_off + 12 > tiff.len() {
            break;
        }
        let Some(tag_id) = read_u16(entry_off) else {
            break;
        };

        // EXIF Orientation tag = 0x0112 (274) — keep first valid IFD0 value (1..=8)
        if tag_id == 0x0112 && exif_orientation.is_none() {
            let field_type = read_u16(entry_off + 2).unwrap_or(0);
            let count = read_u32(entry_off + 4).unwrap_or(0);
            if count >= 1 {
                let parsed = match field_type {
                    // SHORT (u16) — standard EXIF Orientation type
                    3 => read_u16(entry_off + 8).map(|v| v as u32),
                    // LONG (u32) — non-standard variant written by some scanners/tools
                    4 => read_u32(entry_off + 8),
                    // BYTE (u8) — rare variant
                    1 => tiff.get(entry_off + 8).map(|&b| b as u32),
                    _ => None,
                };
                if let Some(v) = parsed {
                    if (1..=8).contains(&v) {
                        *exif_orientation = Some(v as u8);
                    }
                }
            }
            continue;
        }

        // ExifIFDPointer = 0x8769
        if tag_id == 0x8769 && exif_sub_ifd_off.is_none() {
            if let Some(off) = read_u32(entry_off + 8).map(|v| v as usize) {
                if off < tiff.len() {
                    exif_sub_ifd_off = Some(off);
                }
            }
            continue;
        }

        // Camera Make = 0x010F, Model = 0x0110 (ASCII)
        if tag_id == 0x010F || tag_id == 0x0110 {
            let field_type = read_u16(entry_off + 2).unwrap_or(0);
            let count = read_u32(entry_off + 4).unwrap_or(0) as usize;
            if field_type == 2 && (1..=128).contains(&count) {
                let raw: Option<&[u8]> = if count <= 4 {
                    tiff.get(entry_off + 8..entry_off + 8 + count)
                } else {
                    read_u32(entry_off + 8)
                        .map(|v| v as usize)
                        .and_then(|off| tiff.get(off..off.saturating_add(count)))
                };
                if let Some(raw) = raw {
                    let text = String::from_utf8_lossy(raw)
                        .trim_matches(|c: char| c == '\0' || c.is_whitespace())
                        .to_string();
                    if !text.is_empty() {
                        if tag_id == 0x010F {
                            cam_make.get_or_insert(text);
                        } else {
                            cam_model.get_or_insert(text);
                        }
                    }
                }
            }
            continue;
        }

        // IFD0 DateTime = 0x0132 (fallback if Exif Sub-IFD has no DateTimeOriginal/Digitized)
        if tag_id == 0x0132 && ifd0_datetime.is_none() {
            ifd0_datetime = read_ascii_entry(entry_off);
            continue;
        }

        // Windows Explorer XPKeywords tag = 0x9C9E (40094)
        if tag_id != 0x9C9E {
            continue;
        }
        let Some(count) = read_u32(entry_off + 4).map(|v| v as usize) else {
            continue;
        };
        if count < 2 || count > 64 * 1024 {
            continue;
        }
        let raw_bytes: &[u8] = if count <= 4 {
            &tiff[entry_off + 8..entry_off + 8 + count]
        } else {
            let Some(val_off) = read_u32(entry_off + 8).map(|v| v as usize) else {
                continue;
            };
            let Some(slice) = tiff.get(val_off..val_off.saturating_add(count)) else {
                continue;
            };
            slice
        };

        let utf16: Vec<u16> = raw_bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&u| u != 0)
            .collect();
        let decoded = String::from_utf16_lossy(&utf16);
        for part in decoded.split(';') {
            if let Some(norm) = normalize_tag_text(part) {
                out.push(norm);
            }
        }
    }

    if exif_camera.is_none() {
        *exif_camera = combine_camera_make_model(cam_make.as_deref(), cam_model.as_deref());
    }

    // Parse EXIF Sub-IFD for DateTimeOriginal (0x9003) and DateTimeDigitized (0x9004).
    if exif_date_taken.is_none() {
        let mut dt_original: Option<String> = None;
        let mut dt_digitized: Option<String> = None;
        if let Some(sub_off) = exif_sub_ifd_off {
            if let Some(sub_count) = read_u16(sub_off).map(|v| v as usize) {
                for idx in 0..sub_count.min(256) {
                    let entry_off = sub_off + 2 + idx * 12;
                    if entry_off + 12 > tiff.len() {
                        break;
                    }
                    let Some(tag_id) = read_u16(entry_off) else {
                        break;
                    };
                    if tag_id == 0x9003 && dt_original.is_none() {
                        dt_original = read_ascii_entry(entry_off);
                    } else if tag_id == 0x9004 && dt_digitized.is_none() {
                        dt_digitized = read_ascii_entry(entry_off);
                    }
                }
            }
        }
        *exif_date_taken = dt_original.or(dt_digitized).or(ifd0_datetime);
    }
}

/// Joins camera make and model for display, avoiding repeats such as `Canon Canon EOS R5`.
pub fn combine_camera_make_model(make: Option<&str>, model: Option<&str>) -> Option<String> {
    match (make.map(str::trim), model.map(str::trim)) {
        (Some(mk), Some(md)) if !mk.is_empty() && !md.is_empty() => {
            if md.to_lowercase().starts_with(&mk.to_lowercase()) {
                Some(md.to_string())
            } else {
                Some(format!("{} {}", mk, md))
            }
        }
        (_, Some(md)) if !md.is_empty() => Some(md.to_string()),
        (Some(mk), _) if !mk.is_empty() => Some(mk.to_string()),
        _ => None,
    }
}

/// Parses TIFF/EXIF IFD0 for Windows `XPKeywords` (tag `0x9C9E`, UTF-16LE semicolon-separated).
#[allow(dead_code)]
pub fn parse_exif_xpkeywords(tiff: &[u8], out: &mut Vec<String>) {
    let mut ignored_orient = None;
    let mut ignored_date = None;
    let mut ignored_camera = None;
    parse_exif_ifd0(tiff, out, &mut ignored_orient, &mut ignored_date, &mut ignored_camera);
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    #[test]
    fn exif_camera_make_and_model_are_read_and_combined_without_repeats() {
        // Minimal little-endian TIFF: IFD0 with Make ("Canon") and Model ("Canon EOS R5").
        let make = b"Canon\0";
        let model = b"Canon EOS R5\0";
        let ifd_off = 8u32;
        let data_start = ifd_off + 2 + 2 * 12 + 4;
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II*\0");
        tiff.extend_from_slice(&ifd_off.to_le_bytes());
        tiff.extend_from_slice(&2u16.to_le_bytes());
        for (tag, len, off) in [
            (0x010Fu16, make.len() as u32, data_start),
            (0x0110u16, model.len() as u32, data_start + make.len() as u32),
        ] {
            tiff.extend_from_slice(&tag.to_le_bytes());
            tiff.extend_from_slice(&2u16.to_le_bytes());
            tiff.extend_from_slice(&len.to_le_bytes());
            tiff.extend_from_slice(&off.to_le_bytes());
        }
        tiff.extend_from_slice(&0u32.to_le_bytes());
        tiff.extend_from_slice(make);
        tiff.extend_from_slice(model);

        let (mut kw, mut orient, mut date, mut camera) = (Vec::new(), None, None, None);
        parse_exif_ifd0(&tiff, &mut kw, &mut orient, &mut date, &mut camera);
        assert_eq!(camera.as_deref(), Some("Canon EOS R5"));

        assert_eq!(combine_camera_make_model(Some("SONY"), Some("ILCE-7M4")).as_deref(), Some("SONY ILCE-7M4"));
        assert_eq!(combine_camera_make_model(None, Some("Pixel 8")).as_deref(), Some("Pixel 8"));
        assert_eq!(combine_camera_make_model(None, None), None);
    }

    use super::*;
    use image::codecs::jpeg::JpegEncoder;

    fn make_base_jpeg() -> Vec<u8> {
        let img = image::RgbImage::from_pixel(32, 24, image::Rgb([100, 140, 180]));
        let mut buf = Vec::new();
        JpegEncoder::new_with_quality(&mut buf, 85)
            .encode(img.as_raw(), 32, 24, image::ExtendedColorType::Rgb8)
            .unwrap();
        buf
    }

    fn inject_jpeg_segment(base: &[u8], marker: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(base.len() + payload.len() + 4);
        out.extend_from_slice(&base[0..2]); // SOI
        out.extend_from_slice(&[0xFF, marker]);
        out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(payload);
        out.extend_from_slice(&base[2..]);
        out
    }

    #[test]
    fn extracts_xmp_dc_subject_keywords_with_xml_entities_from_jpeg() {
        let dir = std::env::temp_dir().join(format!("piccraft_xmp_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("xmp.jpg");

        let xmp = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
            <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
                <rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/">
                    <dc:subject>
                        <rdf:Bag>
                            <rdf:li>Niagara Falls</rdf:li>
                            <rdf:li>Friends &amp; Family</rdf:li>
                            <rdf:li>niagara   falls</rdf:li>
                        </rdf:Bag>
                    </dc:subject>
                </rdf:Description>
            </rdf:RDF>
        </x:xmpmeta>"#;
        let mut payload = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
        payload.extend_from_slice(xmp.as_bytes());
        let bytes = inject_jpeg_segment(&make_base_jpeg(), 0xE1, &payload);
        std::fs::write(&path, &bytes).unwrap();

        let kw = extract_embedded_keywords(&path);
        assert_eq!(kw, vec!["Niagara Falls".to_string(), "Friends & Family".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn extracts_iptc_keywords_and_windows_exif_xpkeywords_from_jpeg() {
        let dir = std::env::temp_dir().join(format!("piccraft_iptc_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("iptc_exif.jpg");

        // Build IPTC 2:25 block for "Ontario" and "Waterfall"
        let mut iptc = Vec::new();
        for kw in ["Ontario", "Waterfall"] {
            iptc.extend_from_slice(&[0x1C, 0x02, 0x19]);
            iptc.extend_from_slice(&(kw.len() as u16).to_be_bytes());
            iptc.extend_from_slice(kw.as_bytes());
        }
        let mut app13 = b"Photoshop 3.0\0".to_vec();
        app13.extend_from_slice(b"8BIM");
        app13.extend_from_slice(&0x0404u16.to_be_bytes());
        app13.extend_from_slice(&[0x00, 0x00]); // empty padded Pascal name
        app13.extend_from_slice(&(iptc.len() as u32).to_be_bytes());
        app13.extend_from_slice(&iptc);
        if iptc.len() % 2 == 1 {
            app13.push(0);
        }

        // Build EXIF APP1 with Windows XPKeywords (0x9C9E) = "Canada;Ontario"
        let xp_str = "Canada;Ontario\0";
        let xp_bytes: Vec<u8> = xp_str
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II"); // little-endian
        tiff.extend_from_slice(&42u16.to_le_bytes());
        tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD0 offset
        tiff.extend_from_slice(&1u16.to_le_bytes()); // 1 entry
        tiff.extend_from_slice(&0x9C9Eu16.to_le_bytes()); // XPKeywords
        tiff.extend_from_slice(&1u16.to_le_bytes()); // BYTE
        tiff.extend_from_slice(&(xp_bytes.len() as u32).to_le_bytes());
        let val_offset = (8 + 2 + 12 + 4) as u32;
        tiff.extend_from_slice(&val_offset.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes()); // next IFD
        tiff.extend_from_slice(&xp_bytes);

        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend_from_slice(&tiff);

        let with_iptc = inject_jpeg_segment(&make_base_jpeg(), 0xED, &app13);
        let with_both = inject_jpeg_segment(&with_iptc, 0xE1, &app1);
        std::fs::write(&path, &with_both).unwrap();

        let kw = extract_embedded_keywords(&path);
        assert_eq!(
            kw,
            vec!["Canada".to_string(), "Ontario".to_string(), "Waterfall".to_string()]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn extracts_orientation_from_exif_long_multi_app1_xmp_png_exif_and_picasa_ini() {
        // 1. EXIF LONG (type 4) Orientation=8 in first APP1 followed by second APP1 without Orientation.
        let mut tiff_long = Vec::new();
        tiff_long.extend_from_slice(b"II");
        tiff_long.extend_from_slice(&42u16.to_le_bytes());
        tiff_long.extend_from_slice(&8u32.to_le_bytes());
        tiff_long.extend_from_slice(&1u16.to_le_bytes());
        tiff_long.extend_from_slice(&0x0112u16.to_le_bytes()); // Orientation
        tiff_long.extend_from_slice(&4u16.to_le_bytes()); // LONG (non-standard)
        tiff_long.extend_from_slice(&1u32.to_le_bytes());
        tiff_long.extend_from_slice(&8u32.to_le_bytes()); // 270 CW
        tiff_long.extend_from_slice(&0u32.to_le_bytes());
        let mut app1_first = b"Exif\0\0".to_vec();
        app1_first.extend_from_slice(&tiff_long);

        let mut tiff_empty = Vec::new();
        tiff_empty.extend_from_slice(b"MM");
        tiff_empty.extend_from_slice(&42u16.to_be_bytes());
        tiff_empty.extend_from_slice(&8u32.to_be_bytes());
        tiff_empty.extend_from_slice(&0u16.to_be_bytes());
        let mut app1_second = b"Exif\0\0".to_vec();
        app1_second.extend_from_slice(&tiff_empty);

        // inject_jpeg_segment inserts right after SOI, so inject second first, then first.
        let jpg_multi = inject_jpeg_segment(
            &inject_jpeg_segment(&make_base_jpeg(), 0xE1, &app1_second),
            0xE1,
            &app1_first,
        );
        let meta_multi = extract_embedded_metadata_from_bytes(&jpg_multi);
        assert_eq!(meta_multi.exif_orientation, Some(8));
        assert_eq!(meta_multi.effective_orientation_code(), Some(8));

        // 2. XMP tiff:Orientation in both element and attribute forms.
        let xmp_attr = br#"<x:xmpmeta><rdf:RDF><rdf:Description tiff:Orientation="6"/></rdf:RDF></x:xmpmeta>"#;
        assert_eq!(parse_xmp_orientation(xmp_attr), Some(6));
        let xmp_elem = br#"<x:xmpmeta><rdf:RDF><rdf:Description><tiff:Orientation>3</tiff:Orientation></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        assert_eq!(parse_xmp_orientation(xmp_elem), Some(3));

        // 3. PNG eXIf chunk orientation=6 (which image 0.25's PngDecoder does not expose).
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut tiff_png = Vec::new();
        tiff_png.extend_from_slice(b"MM");
        tiff_png.extend_from_slice(&42u16.to_be_bytes());
        tiff_png.extend_from_slice(&8u32.to_be_bytes());
        tiff_png.extend_from_slice(&1u16.to_be_bytes());
        tiff_png.extend_from_slice(&0x0112u16.to_be_bytes());
        tiff_png.extend_from_slice(&3u16.to_be_bytes());
        tiff_png.extend_from_slice(&1u32.to_be_bytes());
        tiff_png.extend_from_slice(&6u16.to_be_bytes());
        tiff_png.extend_from_slice(&0u16.to_be_bytes());
        tiff_png.extend_from_slice(&0u32.to_be_bytes());
        png.extend_from_slice(&(tiff_png.len() as u32).to_be_bytes());
        png.extend_from_slice(b"eXIf");
        png.extend_from_slice(&tiff_png);
        png.extend_from_slice(&0u32.to_be_bytes()); // dummy CRC
        png.extend_from_slice(&0u32.to_be_bytes());
        png.extend_from_slice(b"IEND");
        png.extend_from_slice(&0u32.to_be_bytes());
        let meta_png = extract_embedded_metadata_from_bytes(&png);
        assert_eq!(meta_png.effective_orientation_code(), Some(6));

        // 4. Read-only Picasa .picasa.ini rotate=rotate(N) parsing.
        let ini = "\u{feff}[Picasa]\nname=1973xx Scanned\n[Scan_001.JPG]\nrotate=rotate(1)\n[Scan_002.jpg]\nrotate=rotate(3)\n[Scan_003.jpg]\nrotate=rotate(0)\n";
        let rots = parse_picasa_ini_rotations(ini);
        assert_eq!(rots.get("scan_001.jpg").copied(), Some(1));
        assert_eq!(rots.get("scan_002.jpg").copied(), Some(3));
        assert_eq!(rots.get("scan_003.jpg").copied(), None);
    }

    #[test]
    fn extracts_date_taken_from_exif_sub_ifd_and_xmp_and_rejects_zero_dates() {
        assert_eq!(
            format_capture_date("2007:01:15 14:23:05\0").as_deref(),
            Some("2007-01-15 14:23")
        );
        assert_eq!(
            format_capture_date("2024-08-19T09:05:12-04:00").as_deref(),
            Some("2024-08-19 09:05")
        );
        assert_eq!(format_capture_date("0000:00:00 00:00:00"), None);

        // Build a JPEG with EXIF IFD0 pointing to EXIF Sub-IFD (0x8769) containing DateTimeOriginal (0x9003).
        let dt_bytes = b"2007:01:15 14:23:05\0";
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II");
        tiff.extend_from_slice(&42u16.to_le_bytes());
        tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD0 at 8
        tiff.extend_from_slice(&1u16.to_le_bytes()); // 1 IFD0 entry
        tiff.extend_from_slice(&0x8769u16.to_le_bytes()); // ExifIFDPointer
        tiff.extend_from_slice(&4u16.to_le_bytes()); // LONG
        tiff.extend_from_slice(&1u32.to_le_bytes());
        let sub_ifd_off = (8 + 2 + 12 + 4) as u32; // 26
        tiff.extend_from_slice(&sub_ifd_off.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes()); // next IFD
        // Sub-IFD at offset 26
        tiff.extend_from_slice(&1u16.to_le_bytes()); // 1 Sub-IFD entry
        tiff.extend_from_slice(&0x9003u16.to_le_bytes()); // DateTimeOriginal
        tiff.extend_from_slice(&2u16.to_le_bytes()); // ASCII
        tiff.extend_from_slice(&(dt_bytes.len() as u32).to_le_bytes());
        let dt_off = sub_ifd_off + 2 + 12 + 4;
        tiff.extend_from_slice(&dt_off.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());
        tiff.extend_from_slice(dt_bytes);

        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend_from_slice(&tiff);
        let jpg = inject_jpeg_segment(&make_base_jpeg(), 0xE1, &app1);
        let meta = extract_embedded_metadata_from_bytes(&jpg);
        assert_eq!(meta.date_taken.as_deref(), Some("2007-01-15 14:23"));

        // XMP fallback when no EXIF DateTimeOriginal exists.
        let xmp = br#"<x:xmpmeta><rdf:RDF><rdf:Description photoshop:DateCreated="2019-07-04T18:45:00"/></rdf:RDF></x:xmpmeta>"#;
        let mut xmp_payload = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
        xmp_payload.extend_from_slice(xmp);
        let jpg_xmp = inject_jpeg_segment(&make_base_jpeg(), 0xE1, &xmp_payload);
        let meta_xmp = extract_embedded_metadata_from_bytes(&jpg_xmp);
        assert_eq!(meta_xmp.date_taken.as_deref(), Some("2019-07-04 18:45"));
    }

    #[test]
    fn extracts_xmp_mwg_rs_and_mp_face_people_ignoring_non_face_and_coords() {
        let xmp = br#"
<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description
      xmlns:dc="http://purl.org/dc/elements/1.1/"
      xmlns:mwg-rs="http://www.metadataworkinggroup.com/schemas/regions/"
      xmlns:stArea="http://ns.adobe.com/xmp/sType/Area#"
      xmlns:MP="http://ns.microsoft.com/photo/1.2/"
      xmlns:MPRI="http://ns.microsoft.com/photo/1.2/t/RegionInfo#"
      xmlns:MPReg="http://ns.microsoft.com/photo/1.2/t/Region#">
      <dc:subject>
        <rdf:Bag>
          <rdf:li>Niagara Falls</rdf:li>
          <rdf:li>Peter Beens</rdf:li>
        </rdf:Bag>
      </dc:subject>
      <mwg-rs:Regions rdf:parseType="Resource">
        <mwg-rs:RegionList>
          <rdf:Bag>
            <rdf:li rdf:parseType="Resource">
              <mwg-rs:Name>Peter Beens</mwg-rs:Name>
              <mwg-rs:Type>Face</mwg-rs:Type>
              <mwg-rs:Area stArea:x="0.412" stArea:y="0.333" stArea:w="0.15" stArea:h="0.22"/>
            </rdf:li>
            <rdf:li mwg-rs:Name="Jodie &amp; Sam" mwg-rs:Type="Face">
              <mwg-rs:Area stArea:x="0.65" stArea:y="0.31" stArea:w="0.12" stArea:h="0.18"/>
            </rdf:li>
            <rdf:li rdf:parseType="Resource">
              <mwg-rs:Name>Rex the Dog</mwg-rs:Name>
              <mwg-rs:Type>Pet</mwg-rs:Type>
            </rdf:li>
            <rdf:li mwg-rs:Name="QR123" mwg-rs:Type="BarCode"/>
            <rdf:li rdf:parseType="Resource">
              <mwg-rs:Name>Unknown</mwg-rs:Name>
              <mwg-rs:Type>Face</mwg-rs:Type>
            </rdf:li>
          </rdf:Bag>
        </mwg-rs:RegionList>
      </mwg-rs:Regions>
      <MP:RegionInfo rdf:parseType="Resource">
        <MPRI:Regions>
          <rdf:Bag>
            <rdf:li rdf:parseType="Resource">
              <MPReg:Rectangle>0.12, 0.23, 0.34, 0.45</MPReg:Rectangle>
              <MPReg:PersonDisplayName>Grandma Rose</MPReg:PersonDisplayName>
            </rdf:li>
            <rdf:li MPReg:Rectangle="0.5, 0.5, 0.1, 0.1" MPReg:PersonDisplayName="peter beens"/>
          </rdf:Bag>
        </MPRI:Regions>
      </MP:RegionInfo>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>"#;

        let mut xmp_payload = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
        xmp_payload.extend_from_slice(xmp);
        let jpg = inject_jpeg_segment(&make_base_jpeg(), 0xE1, &xmp_payload);
        let meta = extract_embedded_metadata_from_bytes(&jpg);

        // Ordinary keywords remain strictly separate from people names.
        assert_eq!(meta.keywords, vec!["Niagara Falls", "Peter Beens"]);
        // Face regions from MWG-RS + MP are extracted, XML-unescaped, deduplicated, and filtered.
        assert_eq!(
            meta.people,
            vec!["Peter Beens", "Jodie & Sam", "Grandma Rose"]
        );
        assert!(meta.people_sources.contains(&PEOPLE_SOURCE_XMP_MWG_RS.to_string()));
        assert!(meta.people_sources.contains(&PEOPLE_SOURCE_XMP_MP.to_string()));
        // Private face coordinates and non-face regions must never leak into people output.
        for p in &meta.people {
            assert!(!p.contains("0.412") && !p.contains("0.12") && !p.contains("rect64"));
            assert_ne!(p, "Rex the Dog");
            assert_ne!(p, "QR123");
            assert_ne!(p, "Unknown");
        }
    }

    #[test]
    fn extracts_iptc_person_in_image_and_handles_malformed_or_missing_metadata() {
        let xmp = br#"
<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description xmlns:Iptc4xmpExt="http://iptc.org/std/Iptc4xmpExt/2008-02-29/">
      <Iptc4xmpExt:PersonInImage>
        <rdf:Bag>
          <rdf:li>Alice Carter</rdf:li>
          <rdf:li>  Bob   Miller </rdf:li>
          <rdf:li>alice carter</rdf:li>
        </rdf:Bag>
      </Iptc4xmpExt:PersonInImage>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>"#;
        let mut xmp_payload = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
        xmp_payload.extend_from_slice(xmp);
        let jpg = inject_jpeg_segment(&make_base_jpeg(), 0xE1, &xmp_payload);
        let meta = extract_embedded_metadata_from_bytes(&jpg);

        assert!(meta.keywords.is_empty(), "PersonInImage must not bleed into ordinary keywords");
        assert_eq!(meta.people, vec!["Alice Carter", "Bob Miller"]);
        assert_eq!(meta.people_sources, vec![PEOPLE_SOURCE_IPTC_PERSON]);

        // Missing metadata (plain JPEG without APP1/APP13): empty & safe.
        let plain = extract_embedded_metadata_from_bytes(&make_base_jpeg());
        assert!(plain.people.is_empty());
        assert!(plain.people_sources.is_empty());

        // Malformed / truncated XMP: no panic, no garbage names.
        let broken_xmp = b"http://ns.adobe.com/xap/1.0/\0<mwg-rs:RegionList><rdf:li><mwg-rs:Name>Unclosed";
        let broken_jpg = inject_jpeg_segment(&make_base_jpeg(), 0xE1, broken_xmp);
        let broken_meta = extract_embedded_metadata_from_bytes(&broken_jpg);
        assert!(broken_meta.people.is_empty());
    }

    #[test]
    fn parses_picasa_ini_contacts2_and_contacts_xml_fallback_read_only() {
        let contacts_xml = r#"<?xml version="1.0" encoding="utf-8"?>
<contacts>
  <contact id="a1b2c3d4e5f60708" name="Uncle Dave" display="Dave"/>
  <contact id="deadbeef12345678" display="Aunt Mary"/>
</contacts>"#;
        let global = parse_picasa_contacts_xml(contacts_xml);
        assert_eq!(global.get("a1b2c3d4e5f60708").map(String::as_str), Some("Uncle Dave"));
        assert_eq!(global.get("deadbeef12345678").map(String::as_str), Some("Aunt Mary"));

        // Notice `[Contacts2]` intentionally placed at the BOTTOM of `.picasa.ini`, matching real Picasa 3 files!
        let ini = "\u{feff}[Picasa]\nname=Family Reunion\n\
            [IMG_001.JPG]\n\
            rotate=rotate(1)\n\
            faces=rect64(123456789abcdef0),1122334455667788;rect64(0102030405060708),a1b2c3d4e5f60708;rect64(1111222233334444),ffffffffffffffff;rect64(9999888877776666),1122334455667788\n\
            [IMG_MALFORMED.JPG]\n\
            faces=not_a_face_record;;rect64(abc),missing_contact_id\n\
            [Contacts2]\n\
            1122334455667788=Peter Beens;;peter@example.com\n\
            ffffffffffffffff=Ignored Unknown;;\n";

        let parsed = parse_picasa_ini_folder_with_fallback(ini, Some(&global));
        assert_eq!(parsed.rotations.get("img_001.jpg").copied(), Some(1));
        assert_eq!(
            parsed.people_by_file.get("img_001.jpg").cloned(),
            Some(vec!["Peter Beens".to_string(), "Uncle Dave".to_string()])
        );
        let sources = parsed.sources_by_file.get("img_001.jpg").unwrap();
        assert!(sources.contains(&PEOPLE_SOURCE_PICASA_INI.to_string()));
        assert!(sources.contains(&PEOPLE_SOURCE_PICASA_CONTACTS_XML.to_string()));
        assert!(
            !parsed.people_by_file.contains_key("img_malformed.jpg"),
            "malformed/unresolved face entries must produce no guessed names"
        );
        // Verify rect64 coordinates are never retained.
        for people in parsed.people_by_file.values() {
            for name in people {
                assert!(!name.contains("rect64") && !name.contains("12345678"));
            }
        }
    }

    /// Reads your own watched folders with PicCraft's readers and with `craft-metadata`, and counts
    /// where they differ. It only reads, and prints no names, paths or values. Run it on each
    /// computer before one replaces the other (#15):
    ///
    /// `cargo test --release --locked compare_with_craft_metadata -- --ignored --nocapture`
    #[test]
    #[ignore = "reads the photos in your watched folders"]
    fn compare_with_craft_metadata() {
        use rayon::prelude::*;
        use std::collections::BTreeMap;
        // Enough of each kind for a first answer in about a minute. `PICCRAFT_COMPARE_ALL=1` reads them all.
        let most = if std::env::var_os("PICCRAFT_COMPARE_ALL").is_some() { usize::MAX } else { 4000 };

        let mut by_kind: BTreeMap<String, Vec<std::path::PathBuf>> = BTreeMap::new();
        for folder in crate::model::AppConfig::load().watched_folders {
            for entry in walkdir::WalkDir::new(&folder.path).into_iter().flatten() {
                let kind = entry.path().extension().unwrap_or_default().to_string_lossy().to_lowercase();
                let known = ["jpg", "jpeg", "png", "webp", "tif", "tiff", "dng", "nef", "arw", "cr2"];
                if known.contains(&kind.as_str()) && entry.file_type().is_file() && on_this_computer(&entry) {
                    by_kind.entry(kind).or_default().push(entry.into_path());
                }
            }
        }
        for (kind, paths) in by_kind {
            // Spread over all the folders, not only the first ones.
            let step = paths.len().div_ceil(most);
            let some: Vec<_> = paths.iter().step_by(step).collect();
            let found: Vec<Vec<&'static str>> = some.par_iter().map(|p| differences(p)).collect();
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            found.iter().flatten().for_each(|d| *counts.entry(d).or_default() += 1);
            println!("{kind}: {} of {} compared", some.len(), paths.len());
            counts.iter().for_each(|(what, n)| println!("    {what}: {n}"));
        }
    }

    /// Whether a file's contents are here: reading a cloud-only file would download it.
    fn on_this_computer(entry: &walkdir::DirEntry) -> bool {
        let Ok(meta) = entry.metadata() else { return false };
        #[cfg(unix)]
        return std::os::unix::fs::MetadataExt::blocks(&meta) > 0;
        // Offline, or fetched when it is opened or read.
        #[cfg(windows)]
        return std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x44_1000 == 0;
    }

    fn differences(path: &Path) -> Vec<&'static str> {
        let ours = extract_embedded_metadata(path);
        let Some(bytes) = File::open(path).ok().and_then(|mut f| crate::tiff_head::read(&mut f, MAX_HEADER_SCAN_BYTES)) else {
            return vec!["unreadable"];
        };
        let theirs = craft_metadata::extract(&bytes);
        let mut out = Vec::new();
        let mut check = |same: bool, only_ours: bool, only_theirs: bool, names: [&'static str; 3]| {
            if !same {
                out.push(if only_ours { names[0] } else if only_theirs { names[1] } else { names[2] });
            }
        };

        let turn = theirs.orientation.map(|o| o.to_exif() as u8);
        let our_turn = ours.effective_orientation_code();
        check(our_turn == turn, turn.is_none(), our_turn.is_none(), ["rotation: only ours", "rotation: only craft-metadata", "rotation: different"]);

        let date = theirs.capture_time.map(|d| format!("{:04}-{:02}-{:02} {:02}:{:02}", d.year, d.month, d.day, d.hour, d.minute));
        check(ours.date_taken == date, date.is_none(), ours.date_taken.is_none(), ["date: only ours", "date: only craft-metadata", "date: different"]);

        let camera = combine_camera_make_model(theirs.make.as_deref(), theirs.model.as_deref());
        check(ours.camera == camera, camera.is_none(), ours.camera.is_none(), ["camera: only ours", "camera: only craft-metadata", "camera: different"]);

        let sorted = |mut v: Vec<String>| {
            v.sort();
            v
        };
        let tags = sorted(dedup_keywords(theirs.keywords.clone()));
        let our_tags = sorted(ours.keywords.clone());
        check(our_tags == tags, tags.is_empty(), our_tags.is_empty(), ["tags: only ours", "tags: only craft-metadata", "tags: different"]);

        let faces = theirs.regions.iter().filter(|r| r.kind == craft_metadata::RegionKind::Face);
        let people = sorted(dedup_keywords(faces.filter_map(|r| r.name.clone()).collect()));
        let our_people = sorted(ours.people.clone());
        check(our_people == people, people.is_empty(), our_people.is_empty(), ["people: only ours", "people: only craft-metadata", "people: different"]);

        for (has, what) in [
            (our_turn.is_some(), "(has a rotation)"),
            (ours.date_taken.is_some(), "(has a date)"),
            (ours.camera.is_some(), "(has a camera)"),
            (!ours.keywords.is_empty(), "(has tags)"),
            (!ours.people.is_empty(), "(has people)"),
        ] {
            if has {
                out.push(what);
            }
        }
        out
    }
}
