//! View-only support for Snagit captures (`.snagx`). PicCraft never changes them.
//!
//! A `.snagx` is a zip archive. Its `thumbnail.png`, despite the name, is the full-size picture
//! with the annotations drawn on. The other PNG inside is the original capture without them, so
//! anything blurred or covered is readable there: it must never be opened or shown.

use std::fs::File;
use std::io::Read;
use std::path::Path;

/// The only entry PicCraft reads.
const PICTURE_ENTRY: &str = "thumbnail.png";

/// Refuse to unpack more than this, whatever the archive claims.
const MAX_PICTURE_BYTES: u64 = 256 * 1024 * 1024;

pub fn is_snagx(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("snagx"))
}

/// The annotated picture as PNG bytes. There is deliberately no fallback to any other entry.
pub fn read_picture(path: &Path) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| format!("Unable to open file: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|_| "Not a readable Snagit capture".to_string())?;
    let entry = archive
        .by_name(PICTURE_ENTRY)
        .map_err(|_| "Snagit capture has no finished picture inside".to_string())?;
    let mut bytes = Vec::new();
    entry
        .take(MAX_PICTURE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Unable to read Snagit capture: {e}"))?;
    if bytes.len() as u64 > MAX_PICTURE_BYTES {
        return Err("Snagit capture is too large".to_string());
    }
    Ok(bytes)
}
