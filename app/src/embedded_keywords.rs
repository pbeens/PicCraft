use crate::tags::{canonical_tag_key, normalize_tag_text};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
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
    /// Which way up the picture goes (EXIF codes 1..=8). EXIF comes before XMP.
    pub orientation: Option<u8>,
    /// When it was taken, such as `2024-08-19 09:05`: EXIF, then IPTC, then XMP.
    pub date_taken: Option<String>,
    /// Camera make and model, e.g. `Canon EOS R5`.
    pub camera: Option<String>,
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
    extract_metadata_from_reader(&mut BufReader::new(&mut file))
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

/// Tags are read by PicCraft itself, which gathers them from every place a photo can keep them.
/// `craft-metadata` reads the rest (see `DECISIONS.md`, 2026-12-30).
fn extract_metadata_from_reader<R: Read + Seek>(reader: &mut R) -> EmbeddedPhotoMetadata {
    let mut magic = [0u8; 12];
    let n = reader.read(&mut magic).unwrap_or(0);
    if n < 4 || reader.seek(SeekFrom::Start(0)).is_err() {
        return EmbeddedPhotoMetadata::default();
    }

    let mut keywords = Vec::new();
    let (details, xmp) = if crate::heic::is_heic(&magic[..n]) {
        let mut bytes = Vec::new();
        if reader.read_to_end(&mut bytes).is_err() {
            return EmbeddedPhotoMetadata::default();
        }
        let found = crate::heic::embedded(&bytes);
        if let Some(exif) = &found.exif {
            parse_exif_xpkeywords(exif, &mut keywords);
        }
        if let Some(xmp) = &found.xmp {
            parse_xmp_keywords(xmp.as_bytes(), &mut keywords);
        }
        // The picture is turned upright as it is opened, so this note must not turn it again.
        let mut details = craft_metadata::Metadata { orientation: None, ..craft_metadata::from_embedded(&found) };
        accept_odd_date(found.exif.as_deref().unwrap_or_default(), &mut details);
        (details, found.xmp)
    } else {
        let Some(head) = read_head(reader, &magic) else {
            return EmbeddedPhotoMetadata::default();
        };
        let file = &mut Cursor::new(&head);
        if magic.starts_with(&[0xFF, 0xD8]) {
            extract_from_jpeg(file, &mut keywords);
        } else if magic.starts_with(b"\x89PNG\r\n\x1a\n") {
            extract_from_png(file, &mut keywords);
        } else if is_webp(&magic) {
            extract_from_webp(file, &mut keywords);
        } else {
            extract_from_tiff(&head, &mut keywords);
        }
        let xmp = craft_metadata::embedded_ref(&head).xmp().map(str::to_string);
        let mut details = craft_metadata::extract(&head);
        accept_odd_date(&head, &mut details);
        (details, xmp)
    };

    let (people, people_sources) = xmp.as_deref().map(people_in_xmp).unwrap_or_default();
    EmbeddedPhotoMetadata {
        keywords: dedup_keywords(keywords),
        people: dedup_keywords(people),
        people_sources,
        orientation: details.orientation.map(|o| o.to_exif() as u8),
        date_taken: details.capture_time.as_ref().and_then(display_date),
        camera: combine_camera_make_model(details.make.as_deref(), details.model.as_deref()),
    }
}

fn is_webp(magic: &[u8; 12]) -> bool {
    magic.starts_with(b"RIFF") && magic.ends_with(b"WEBP")
}

/// The part of a photo that holds what the camera and other programs wrote. `None` for other files.
fn read_head<R: Read + Seek>(reader: &mut R, magic: &[u8; 12]) -> Option<Vec<u8>> {
    if magic.starts_with(&[0xFF, 0xD8]) {
        Some(jpeg_head(reader))
    } else if magic.starts_with(b"\x89PNG\r\n\x1a\n") || is_webp(magic) {
        // Room for a block that begins just before the limit.
        let mut bytes = Vec::new();
        reader.by_ref().take(MAX_HEADER_SCAN_BYTES + 1024 * 1024).read_to_end(&mut bytes).ok()?;
        Some(bytes)
    } else if magic.starts_with(b"II*\0") || magic.starts_with(b"MM\0*") {
        crate::tiff_head::read(reader, MAX_HEADER_SCAN_BYTES)
    } else {
        None
    }
}

/// Some programs write EXIF dates as `2024-09-30T00:00:00Z`. `craft-metadata` skips those
/// and takes the next date, which is often when the file was last changed.
fn accept_odd_date(bytes: &[u8], details: &mut craft_metadata::Metadata) {
    use craft_metadata::DateTime;
    let rows = craft_metadata::file_tag_rows(bytes);
    // Taken, digitized, changed: the first that can be read counts, as in the library.
    for tag in [0x9003, 0x9004, 0x0132] {
        let Some(text) = rows.iter().find(|r| r.tag == tag).map(|r| r.value.trim()) else { continue };
        if DateTime::parse_exif(text).is_some() {
            return;
        }
        let start = |len| text.get(..len).and_then(DateTime::parse_exif);
        if let Some(date) = start(16).or_else(|| start(10)) {
            details.capture_time = Some(date);
            return;
        }
    }
}

/// A date as PicCraft shows it. A year or a month alone isn't a day to sort by.
fn display_date(d: &craft_metadata::DateTime) -> Option<String> {
    (d.is_full() && (1800..=2200).contains(&d.year))
        .then(|| format!("{:04}-{:02}-{:02} {:02}:{:02}", d.year, d.month, d.day, d.hour, d.minute))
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

/// A small JPEG with only the blocks that describe the photo (APP1 and APP13), without the picture.
/// The other blocks are skipped, not read.
fn jpeg_head<R: Read + Seek>(file: &mut R) -> Vec<u8> {
    let mut head = vec![0xFF, 0xD8];
    copy_jpeg_blocks(file, &mut head);
    head.extend([0xFF, 0xD9]);
    head
}

fn copy_jpeg_blocks<R: Read + Seek>(file: &mut R, head: &mut Vec<u8>) {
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

            head.extend([0xFF, marker]);
            head.extend(len_bytes);
            head.extend(payload);
        } else {
            if file.seek(SeekFrom::Current(payload_len as i64)).is_err() {
                return;
            }
            total_read += payload_len as u64;
        }
    }
}

/// Reads the tags from the blocks [`jpeg_head`] copied, in the order they are in the file.
fn extract_from_jpeg(head: &mut Cursor<&Vec<u8>>, out: &mut Vec<String>) {
    let mut rest = &head.get_ref()[2..];
    while let [0xFF, marker, hi, lo, after @ ..] = rest {
        let len = u16::from_be_bytes([*hi, *lo]) as usize - 2;
        let (payload, next) = after.split_at(len);
        if *marker == 0xED {
            parse_iptc_app13(payload, out);
        } else if let Some(xmp) = payload.strip_prefix(b"http://ns.adobe.com/xap/1.0/\0") {
            parse_xmp_keywords(xmp, out);
        } else if let Some(tiff) = strip_exif_tiff_header(payload) {
            parse_exif_xpkeywords(tiff, out);
        }
        rest = next;
    }
}

/// Scans PNG chunks for `eXIf` XPKeywords and `iTXt` XMP packets (`XML:com.adobe.xmp`).
fn extract_from_png<R: Read + Seek>(file: &mut R, out: &mut Vec<String>) {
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
                parse_exif_xpkeywords(tiff_bytes, out);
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
fn extract_from_webp<R: Read + Seek>(file: &mut R, out: &mut Vec<String>) {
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
            } else if let Some(tiff_slice) = strip_exif_tiff_header(&data) {
                parse_exif_xpkeywords(tiff_slice, out);
            }
        } else {
            if file.seek(SeekFrom::Current(padded as i64)).is_err() {
                return;
            }
            total_read += padded as u64;
        }
    }
}

/// Reads `XPKeywords` and the XMP packet from the start of a TIFF, DNG or RAW file.
fn extract_from_tiff(head: &[u8], out: &mut Vec<String>) {
    parse_exif_xpkeywords(head, out);
    if let Some(pos) = find_subsequence(head, b"<x:xmpmeta").or_else(|| find_subsequence(head, b"<rdf:RDF")) {
        parse_xmp_keywords(&head[pos..], out);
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

/// People's names in an XMP packet, and which kinds of field they came from. Where the faces are is
/// left out on purpose.
fn people_in_xmp(packet: &str) -> (Vec<String>, Vec<String>) {
    // Few photos have any, and the packet has to be read again for them.
    if !packet.contains("Person") && !packet.contains("RegionList") {
        return Default::default();
    }
    let microsoft = [craft_metadata::XmpNamespace { prefix: "MPReg", uri: "http://ns.microsoft.com/photo/1.2/t/Region#" }];
    let Ok(data) = craft_metadata::parse_xmp_with(packet, &microsoft) else {
        return Default::default();
    };
    let (mut people, mut sources) = (Vec::new(), Vec::new());
    for (source, fields) in [
        (PEOPLE_SOURCE_XMP_MWG_RS, &["mwg-rs:RegionList"][..]),
        (PEOPLE_SOURCE_XMP_MP, &["MPReg:PersonDisplayName"]),
        (PEOPLE_SOURCE_IPTC_PERSON, &["Iptc4xmpExt:PersonInImage", "Iptc4xmpExt:PersonName"]),
    ] {
        let mut names = Vec::new();
        for (name, value) in &data.values {
            collect_names(name, value, fields, &mut names);
        }
        let before = people.len();
        people.extend(names.iter().filter_map(|n| normalize_person_name(n)));
        if people.len() > before {
            sources.push(source.to_string());
        }
    }
    (people, sources)
}

/// Finds `fields` at any depth: Microsoft's names are three levels down.
fn collect_names(name: &str, value: &craft_metadata::XmpValue, fields: &[&str], out: &mut Vec<String>) {
    use craft_metadata::XmpValue;
    if fields.contains(&name) {
        for item in value.items() {
            let text = if name == "mwg-rs:RegionList" {
                // Pets, bar codes and focus points have names too.
                let kind = item.field("mwg-rs:Type").and_then(XmpValue::text).unwrap_or("face");
                item.field("mwg-rs:Name").filter(|_| kind.eq_ignore_ascii_case("face"))
            } else {
                Some(item)
            };
            out.extend(text.and_then(XmpValue::text).map(str::to_string));
        }
        return;
    }
    match value {
        XmpValue::Struct(inner) => inner.iter().for_each(|(n, v)| collect_names(n, v, fields, out)),
        XmpValue::Array(items) => items.iter().for_each(|v| collect_names("", v, fields, out)),
        XmpValue::Text(_) => {}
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

/// Parses the Windows tag field `XPKeywords` (`0x9C9E`, UTF-16LE, separated by semicolons) from a
/// TIFF/EXIF block. `craft-metadata` doesn't read it.
fn parse_exif_xpkeywords(tiff: &[u8], out: &mut Vec<String>) {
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
    if read_u16(2) != Some(42) {
        return;
    }
    let Some(ifd0_off) = read_u32(4).map(|v| v as usize) else {
        return;
    };
    let Some(entry_count) = read_u16(ifd0_off).map(|v| v as usize) else {
        return;
    };

    for idx in 0..entry_count.min(256) {
        let entry_off = ifd0_off + 2 + idx * 12;
        if entry_off + 12 > tiff.len() {
            break;
        }
        let Some(tag_id) = read_u16(entry_off) else {
            break;
        };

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

        let meta = extract_embedded_metadata_from_bytes(&tiff);
        assert_eq!(meta.camera.as_deref(), Some("Canon EOS R5"));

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

    /// An APP1 block with an XMP packet: `rest` finishes its `rdf:Description`.
    fn xmp_payload(prefix: &str, uri: &str, rest: &str) -> Vec<u8> {
        format!(
            "http://ns.adobe.com/xap/1.0/\0<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF \
             xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description xmlns:{prefix}=\"{uri}\" {rest}</rdf:RDF></x:xmpmeta>"
        )
        .into_bytes()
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
        assert_eq!(meta_multi.orientation, Some(8));

        // 2. XMP tiff:Orientation in both element and attribute forms.
        for (field, code) in [(r#"tiff:Orientation="6"/>"#, 6), ("><tiff:Orientation>3</tiff:Orientation></rdf:Description>", 3)] {
            let jpg = inject_jpeg_segment(&make_base_jpeg(), 0xE1, &xmp_payload("tiff", "http://ns.adobe.com/tiff/1.0/", field));
            assert_eq!(extract_embedded_metadata_from_bytes(&jpg).orientation, Some(code));
        }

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
        assert_eq!(meta_png.orientation, Some(6));

        // 4. Read-only Picasa .picasa.ini rotate=rotate(N) parsing.
        let ini = "\u{feff}[Picasa]\nname=1973xx Scanned\n[Scan_001.JPG]\nrotate=rotate(1)\n[Scan_002.jpg]\nrotate=rotate(3)\n[Scan_003.jpg]\nrotate=rotate(0)\n";
        let rots = parse_picasa_ini_rotations(ini);
        assert_eq!(rots.get("scan_001.jpg").copied(), Some(1));
        assert_eq!(rots.get("scan_002.jpg").copied(), Some(3));
        assert_eq!(rots.get("scan_003.jpg").copied(), None);
    }

    #[test]
    fn extracts_date_taken_from_exif_sub_ifd_and_xmp_and_rejects_zero_dates() {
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
        let xmp_payload = xmp_payload("photoshop", "http://ns.adobe.com/photoshop/1.0/", r#"photoshop:DateCreated="2019-07-04T18:45:00"/>"#);
        let jpg_xmp = inject_jpeg_segment(&make_base_jpeg(), 0xE1, &xmp_payload);
        let meta_xmp = extract_embedded_metadata_from_bytes(&jpg_xmp);
        assert_eq!(meta_xmp.date_taken.as_deref(), Some("2019-07-04 18:45"));

        // Not quite the standard form, but still the date it was taken.
        let at = jpg.windows(4).position(|w| w == b"2007").unwrap();
        let mut odd = jpg.clone();
        odd[at..at + 20].copy_from_slice(b"2024-09-30T00:00:00Z");
        assert_eq!(extract_embedded_metadata_from_bytes(&odd).date_taken.as_deref(), Some("2024-09-30 00:00"));

        // A camera whose clock was never set writes zeros.
        let mut unset = jpg.clone();
        unset[at..at + 19].copy_from_slice(b"0000:00:00 00:00:00");
        assert_eq!(extract_embedded_metadata_from_bytes(&unset).date_taken, None);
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
}
