use crate::tags::{canonical_tag_key, normalize_tag_text};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;

/// Maximum metadata header bytes to inspect per file so corrupted/huge files never stall workers.
const MAX_HEADER_SCAN_BYTES: u64 = 2 * 1024 * 1024; // 2 MiB safety cap

/// Read-only embedded metadata extracted from an image file header without decoding pixels.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmbeddedPhotoMetadata {
    pub keywords: Vec<String>,
    /// EXIF IFD0 Orientation tag (`0x0112`, values 1..=8), if present.
    pub exif_orientation: Option<u8>,
    /// XMP `tiff:Orientation` (values 1..=8), if present.
    pub xmp_orientation: Option<u8>,
    /// Formatted capture date/time from EXIF (`DateTimeOriginal` / `DateTimeDigitized` / `DateTime`)
    /// or XMP (`exif:DateTimeOriginal` / `photoshop:DateCreated` / `xmp:CreateDate`).
    pub date_taken: Option<String>,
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
///
/// Returns deduplicated, whitespace-normalized keywords preserving first-seen display spelling.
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
    let mut exif_orientation = None;
    let mut xmp_orientation = None;
    let mut exif_date_taken = None;
    let mut xmp_date_taken = None;
    if magic[0] == 0xFF && magic[1] == 0xD8 {
        extract_from_jpeg(
            reader,
            &mut raw_keywords,
            &mut exif_orientation,
            &mut xmp_orientation,
            &mut exif_date_taken,
            &mut xmp_date_taken,
        );
    } else if n >= 8 && &magic[0..8] == b"\x89PNG\r\n\x1a\n" {
        extract_from_png(
            reader,
            &mut raw_keywords,
            &mut exif_orientation,
            &mut xmp_orientation,
            &mut exif_date_taken,
            &mut xmp_date_taken,
        );
    } else if n >= 12 && &magic[0..4] == b"RIFF" && &magic[8..12] == b"WEBP" {
        extract_from_webp(
            reader,
            &mut raw_keywords,
            &mut exif_orientation,
            &mut xmp_orientation,
            &mut exif_date_taken,
            &mut xmp_date_taken,
        );
    } else if (&magic[0..4] == b"II*\0") || (&magic[0..4] == b"MM\0*") {
        extract_from_tiff(
            reader,
            &mut raw_keywords,
            &mut exif_orientation,
            &mut xmp_orientation,
            &mut exif_date_taken,
            &mut xmp_date_taken,
        );
    }

    EmbeddedPhotoMetadata {
        keywords: dedup_keywords(raw_keywords),
        exif_orientation,
        xmp_orientation,
        date_taken: exif_date_taken.or(xmp_date_taken),
    }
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
fn extract_from_jpeg<R: Read + Seek>(
    file: &mut R,
    out: &mut Vec<String>,
    exif_orientation: &mut Option<u8>,
    xmp_orientation: &mut Option<u8>,
    exif_date_taken: &mut Option<String>,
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
                    if xmp_orientation.is_none() {
                        *xmp_orientation = parse_xmp_orientation(xmp_bytes);
                    }
                    if xmp_date_taken.is_none() {
                        *xmp_date_taken = parse_xmp_date_taken(xmp_bytes);
                    }
                } else if let Some(tiff_bytes) = strip_exif_tiff_header(&payload) {
                    parse_exif_ifd0(tiff_bytes, out, exif_orientation, exif_date_taken);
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
fn extract_from_png<R: Read + Seek>(
    file: &mut R,
    out: &mut Vec<String>,
    exif_orientation: &mut Option<u8>,
    xmp_orientation: &mut Option<u8>,
    exif_date_taken: &mut Option<String>,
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
                parse_exif_ifd0(tiff_bytes, out, exif_orientation, exif_date_taken);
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
fn extract_from_webp<R: Read + Seek>(
    file: &mut R,
    out: &mut Vec<String>,
    exif_orientation: &mut Option<u8>,
    xmp_orientation: &mut Option<u8>,
    exif_date_taken: &mut Option<String>,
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
                if xmp_orientation.is_none() {
                    *xmp_orientation = parse_xmp_orientation(&data);
                }
                if xmp_date_taken.is_none() {
                    *xmp_date_taken = parse_xmp_date_taken(&data);
                }
            } else if let Some(tiff_slice) = strip_exif_tiff_header(&data) {
                parse_exif_ifd0(tiff_slice, out, exif_orientation, exif_date_taken);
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
fn extract_from_tiff<R: Read + Seek>(
    file: &mut R,
    out: &mut Vec<String>,
    exif_orientation: &mut Option<u8>,
    xmp_orientation: &mut Option<u8>,
    exif_date_taken: &mut Option<String>,
    xmp_date_taken: &mut Option<String>,
) {
    let mut buf = Vec::new();
    let mut limited = file.take(MAX_HEADER_SCAN_BYTES);
    if limited.read_to_end(&mut buf).is_ok() {
        parse_exif_ifd0(&buf, out, exif_orientation, exif_date_taken);
        if let Some(pos) = find_subsequence(&buf, b"<x:xmpmeta")
            .or_else(|| find_subsequence(&buf, b"<rdf:RDF"))
        {
            parse_xmp_keywords(&buf[pos..], out);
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

/// Parses read-only Picasa 3 `.picasa.ini` / `Picasa.ini` rotation directives (`rotate=rotate(1..3)`)
/// mapping lowercased bare filenames to 90° clockwise rotation steps (`1` = 90°, `2` = 180°, `3` = 270°).
pub fn parse_picasa_ini_rotations(content: &str) -> HashMap<String, u8> {
    let mut map = HashMap::new();
    let mut current_file: Option<String> = None;
    let stripped = content.trim_start_matches('\u{feff}');
    for raw_line in stripped.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') && line.len() > 2 {
            let sec = line[1..line.len() - 1].trim();
            if sec.eq_ignore_ascii_case("Picasa") || sec.eq_ignore_ascii_case("Contacts2") {
                current_file = None;
            } else {
                current_file = Some(sec.to_lowercase());
            }
            continue;
        }
        let Some(fname) = &current_file else {
            continue;
        };
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        if !k.trim().eq_ignore_ascii_case("rotate") {
            continue;
        }
        let val = v.trim();
        let inner = val
            .strip_prefix("rotate(")
            .or_else(|| val.strip_prefix("ROTATE("))
            .and_then(|s| s.strip_suffix(')'))
            .map(str::trim);
        if let Some(steps_str) = inner {
            if let Ok(steps) = steps_str.parse::<u8>() {
                let norm = steps % 4;
                if norm != 0 {
                    map.insert(fname.clone(), norm);
                }
            }
        }
    }
    map
}

/// Reads `.picasa.ini` (or legacy `Picasa.ini`) read-only from `folder` if present.
pub fn load_picasa_ini_rotations(folder: &Path) -> HashMap<String, u8> {
    for name in [".picasa.ini", "Picasa.ini"] {
        let candidate = folder.join(name);
        if let Ok(bytes) = std::fs::read(&candidate) {
            let text = String::from_utf8_lossy(&bytes);
            let parsed = parse_picasa_ini_rotations(&text);
            if !parsed.is_empty() {
                return parsed;
            }
        }
    }
    HashMap::new()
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

/// Parses TIFF/EXIF IFD0 for Windows `XPKeywords` (tag `0x9C9E`, UTF-16LE semicolon-separated).
#[allow(dead_code)]
pub fn parse_exif_xpkeywords(tiff: &[u8], out: &mut Vec<String>) {
    let mut ignored_orient = None;
    let mut ignored_date = None;
    parse_exif_ifd0(tiff, out, &mut ignored_orient, &mut ignored_date);
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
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
}
