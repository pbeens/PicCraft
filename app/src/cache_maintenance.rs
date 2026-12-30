use crate::disk_cache::{
    is_valid_shard_dir_name, read_layout_state_file, resolve_existing_artifact_path,
    shard_prefix_for_hash, CacheLayoutMigrationState, DiskCacheIndex, CACHE_LAYOUT_VERSION_FLAT,
    CACHE_LAYOUT_VERSION_SHARDED, CURRENT_CACHE_INDEX_VERSION, LAYOUT_STATE_FILENAME,
};
use serde::Serialize;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

struct OwnedCacheFile {
    rel_path: String,
    full_path: PathBuf,
    file_name: String,
    byte_len: u64,
    is_sharded: bool,
    shard_dir: Option<String>,
}

/// Walks PicCraft-owned files inside `root/<subdir>` across BOTH the legacy flat layout
/// (`<subdir>/<file>`) and the hash-sharded layout (`<subdir>/<xx>/<file>` where `<xx>` is a
/// valid 2-hex-char shard directory). Ignores unrelated nested subdirectories.
fn walk_owned_cache_subdir_files(root: &Path, subdir: &str) -> Vec<OwnedCacheFile> {
    let mut out = Vec::new();
    let dir = root.join(subdir);
    let Ok(entries) = fs::read_dir(&dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_file() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let fname = entry.file_name().to_string_lossy().to_string();
            out.push(OwnedCacheFile {
                rel_path: format!("{}/{}", subdir, fname),
                full_path: path,
                file_name: fname,
                byte_len: meta.len(),
                is_sharded: false,
                shard_dir: None,
            });
        } else if ft.is_dir() {
            let dir_name = entry.file_name();
            let Some(shard_str) = dir_name.to_str() else {
                continue;
            };
            if !is_valid_shard_dir_name(shard_str) {
                continue;
            }
            let shard_lower = shard_str.to_ascii_lowercase();
            let Ok(shard_entries) = fs::read_dir(&path) else {
                continue;
            };
            for se in shard_entries.flatten() {
                let spath = se.path();
                let Ok(smeta) = se.metadata() else {
                    continue;
                };
                if !smeta.is_file() {
                    continue;
                }
                let fname = se.file_name().to_string_lossy().to_string();
                out.push(OwnedCacheFile {
                    rel_path: format!("{}/{}/{}", subdir, shard_str, fname),
                    full_path: spath,
                    file_name: fname,
                    byte_len: smeta.len(),
                    is_sharded: true,
                    shard_dir: Some(shard_lower.clone()),
                });
            }
        }
    }
    out
}

#[derive(Debug, Clone, Default)]
pub struct CacheStatistics {
    pub cache_dir: Option<PathBuf>,
    pub cache_version: u32,
    pub layout_version: u32,
    pub total_bytes: u64,
    pub thumb_count: usize,
    pub flat_thumb_count: usize,
    pub sharded_thumb_count: usize,
    pub thumb_bytes: u64,
    pub thumb_avg_bytes: u64,
    pub preview_count: usize,
    pub flat_preview_count: usize,
    pub sharded_preview_count: usize,
    pub preview_bytes: u64,
    pub preview_avg_bytes: u64,
    pub index_bytes: u64,
    pub index_entry_count: usize,
    pub people_photo_count: usize,
    pub people_name_records: usize,
    pub people_metadata_bytes: u64,
    pub orphan_count: usize,
    pub orphan_bytes: u64,
    pub orphan_paths: Vec<PathBuf>,
    pub disk_hits: usize,
    pub source_decodes: usize,
    pub est_rebuild_bytes: u64,
    pub est_rebuild_secs: Option<u64>,
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct CacheVerifyReport {
    pub cache_dir: Option<PathBuf>,
    pub index_readable: bool,
    pub index_version: u32,
    pub layout_version: u32,
    pub layout_migration_state: CacheLayoutMigrationState,
    pub index_entries: usize,
    pub valid_files: usize,
    pub sharded_files: usize,
    pub flat_files: usize,
    pub misplaced_shard_files: Vec<String>,
    pub missing_files: Vec<String>,
    pub corrupt_zero_files: Vec<String>,
    pub orphan_count: usize,
    pub orphan_bytes: u64,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct BackupProgress {
    pub files_done: usize,
    pub total_files: usize,
    pub bytes_done: u64,
    pub total_bytes: u64,
    pub stage: String,
}

#[derive(Debug, Clone)]
pub struct BackupResult {
    pub destination: PathBuf,
    pub files_archived: usize,
    pub archive_bytes: u64,
    pub verified_entries: usize,
    pub cancelled: bool,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
struct BackupManifest {
    piccraft_backup_version: u32,
    created_utc: String,
    cache_index_version: u32,
    cache_layout_version: u32,
    note: &'static str,
    files_archived: usize,
    source_bytes: u64,
}

/// Computes comprehensive cache statistics, including orphan detection and rebuild estimates,
/// without modifying any files on disk.
pub fn compute_cache_statistics(
    cache_dir: Option<&Path>,
    index: &DiskCacheIndex,
    disk_hits: usize,
    source_decodes: usize,
    library_photo_count: usize,
    measured_thumbs_per_sec: Option<f32>,
) -> CacheStatistics {
    let mut stats = CacheStatistics {
        cache_dir: cache_dir.map(|p| p.to_path_buf()),
        cache_version: index.version.max(CURRENT_CACHE_INDEX_VERSION),
        layout_version: index.layout_version.max(CACHE_LAYOUT_VERSION_FLAT),
        index_entry_count: index.entries.len(),
        disk_hits,
        source_decodes,
        ..Default::default()
    };

    // Build sets of normalized relative paths AND `(subdir, hash)` pairs referenced by
    // `library-index.json` so valid files are recognized across both flat and sharded layouts.
    let mut indexed_rels: HashSet<String> = HashSet::with_capacity(index.entries.len());
    let mut indexed_hashes: HashSet<(&'static str, String)> =
        HashSet::with_capacity(index.entries.len());
    for (hash, entry) in &index.entries {
        indexed_rels.insert(entry.rel_path.replace('\\', "/").to_lowercase());
        let subdir = if entry.tier == "preview" {
            "previews"
        } else {
            "thumbs"
        };
        indexed_hashes.insert((subdir, hash.to_ascii_lowercase()));
        if !entry.imported_people.is_empty() {
            stats.people_photo_count += 1;
            stats.people_name_records += entry.imported_people.len();
            let names_bytes: u64 = entry
                .imported_people
                .iter()
                .map(|s| s.len() as u64 + 3)
                .sum();
            let src_bytes: u64 = entry
                .people_sources
                .iter()
                .map(|s| s.len() as u64 + 3)
                .sum();
            stats.people_metadata_bytes += names_bytes + src_bytes + 48;
        }
    }

    let Some(root) = cache_dir else {
        return stats;
    };

    let idx_path = root.join("library-index.json");
    if let Ok(m) = fs::metadata(&idx_path) {
        if m.is_file() {
            stats.index_bytes = m.len();
            stats.total_bytes += m.len();
        }
    }

    for (subdir, is_thumb) in [("thumbs", true), ("previews", false)] {
        for f in walk_owned_cache_subdir_files(root, subdir) {
            let lower_name = f.file_name.to_ascii_lowercase();
            let rel_lower = f.rel_path.to_ascii_lowercase();
            let is_temp = lower_name.ends_with(".tmp");
            let stem_lower = f
                .full_path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            let is_indexed = !is_temp
                && (indexed_rels.contains(&rel_lower)
                    || indexed_hashes.contains(&(subdir, stem_lower)));

            stats.total_bytes += f.byte_len;
            if is_thumb {
                stats.thumb_count += 1;
                if f.is_sharded {
                    stats.sharded_thumb_count += 1;
                } else {
                    stats.flat_thumb_count += 1;
                }
                stats.thumb_bytes += f.byte_len;
            } else {
                stats.preview_count += 1;
                if f.is_sharded {
                    stats.sharded_preview_count += 1;
                } else {
                    stats.flat_preview_count += 1;
                }
                stats.preview_bytes += f.byte_len;
            }
            if !is_indexed {
                stats.orphan_count += 1;
                stats.orphan_bytes += f.byte_len;
                stats.orphan_paths.push(f.full_path);
            }
        }
    }

    let total_flat = stats.flat_thumb_count + stats.flat_preview_count;
    stats.layout_version = if total_flat == 0 {
        CACHE_LAYOUT_VERSION_SHARDED
    } else {
        CACHE_LAYOUT_VERSION_FLAT
    };

    if stats.thumb_count > 0 {
        stats.thumb_avg_bytes = stats.thumb_bytes / stats.thumb_count as u64;
    }
    if stats.preview_count > 0 {
        stats.preview_avg_bytes = stats.preview_bytes / stats.preview_count as u64;
    }

    let target_photos = library_photo_count.max(stats.thumb_count);
    let avg_thumb = if stats.thumb_avg_bytes > 0 {
        stats.thumb_avg_bytes
    } else {
        16 * 1024
    };
    let avg_index_entry = if stats.index_entry_count > 0 && stats.index_bytes > 0 {
        (stats.index_bytes / stats.index_entry_count as u64).max(160)
    } else {
        280
    };
    stats.est_rebuild_bytes =
        (target_photos as u64) * (avg_thumb + avg_index_entry) + stats.preview_bytes;

    if target_photos > 0 {
        let rate = measured_thumbs_per_sec
            .filter(|r| *r >= 0.5)
            .unwrap_or(28.0) as f64;
        stats.est_rebuild_secs = Some(((target_photos as f64) / rate).ceil() as u64);
    }

    stats
}

/// Verifies `library-index.json` readability, checks every referenced cache file exists and is
/// non-empty, and counts orphaned cache files without mutating anything on disk.
pub fn verify_cache_integrity(cache_dir: Option<&Path>) -> CacheVerifyReport {
    let mut report = CacheVerifyReport {
        cache_dir: cache_dir.map(|p| p.to_path_buf()),
        ..Default::default()
    };
    let Some(root) = cache_dir else {
        return report;
    };

    let idx_path = root.join("library-index.json");
    let idx: DiskCacheIndex = match fs::read_to_string(&idx_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<DiskCacheIndex>(&raw).ok())
    {
        Some(parsed) => {
            report.index_readable = true;
            report.index_version = parsed.version;
            report.index_entries = parsed.entries.len();
            parsed
        }
        None => {
            report.index_readable = !idx_path.exists();
            report.index_version = CURRENT_CACHE_INDEX_VERSION;
            DiskCacheIndex::default()
        }
    };

    let mut indexed_rels: HashSet<String> = HashSet::with_capacity(idx.entries.len());
    let mut indexed_hashes: HashSet<(&'static str, String)> =
        HashSet::with_capacity(idx.entries.len());
    for (hash, entry) in &idx.entries {
        let norm_rel = entry.rel_path.replace('\\', "/");
        indexed_rels.insert(norm_rel.to_lowercase());
        let subdir = if entry.tier == "preview" {
            "previews"
        } else {
            "thumbs"
        };
        indexed_hashes.insert((subdir, hash.to_ascii_lowercase()));

        // Support dual-layout verification: check sharded path first, then flat fallback,
        // and finally the literal `entry.rel_path`.
        let resolved = resolve_existing_artifact_path(root, subdir, hash)
            .unwrap_or_else(|| root.join(&norm_rel));
        match fs::metadata(&resolved) {
            Ok(m) if m.is_file() && m.len() > 0 => {
                report.valid_files += 1;
            }
            Ok(m) if m.is_file() => {
                report.corrupt_zero_files.push(norm_rel);
            }
            _ => {
                report.missing_files.push(norm_rel);
            }
        }
    }

    for subdir in ["thumbs", "previews"] {
        for f in walk_owned_cache_subdir_files(root, subdir) {
            if f.is_sharded {
                report.sharded_files += 1;
                if let (Some(shard_dir), Some(stem)) =
                    (&f.shard_dir, f.full_path.file_stem().and_then(|s| s.to_str()))
                {
                    if !f.file_name.to_ascii_lowercase().ends_with(".tmp")
                        && shard_prefix_for_hash(stem) != *shard_dir
                    {
                        report.misplaced_shard_files.push(f.rel_path.clone());
                    }
                }
            } else if !f.file_name.to_ascii_lowercase().ends_with(".tmp") {
                report.flat_files += 1;
            }
            let rel_lower = f.rel_path.to_ascii_lowercase();
            let stem_lower = f
                .full_path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            let is_temp = f.file_name.to_ascii_lowercase().ends_with(".tmp");
            let is_indexed = !is_temp
                && (indexed_rels.contains(&rel_lower)
                    || indexed_hashes.contains(&(subdir, stem_lower)));
            if !is_indexed {
                report.orphan_count += 1;
                report.orphan_bytes += f.byte_len;
            }
        }
    }

    let saved_layout = read_layout_state_file(root);
    if report.flat_files == 0 {
        report.layout_version = CACHE_LAYOUT_VERSION_SHARDED;
        report.layout_migration_state = CacheLayoutMigrationState::Complete;
    } else {
        report.layout_version = CACHE_LAYOUT_VERSION_FLAT;
        report.layout_migration_state = saved_layout
            .map(|s| match s.migration_state {
                CacheLayoutMigrationState::InProgress | CacheLayoutMigrationState::Interrupted => {
                    CacheLayoutMigrationState::Interrupted
                }
                other => other,
            })
            .unwrap_or(CacheLayoutMigrationState::NotStarted);
    }

    report
}

/// Safely removes ONLY verified orphaned files located strictly inside `cache_dir/thumbs`,
/// `cache_dir/previews`, `cache_dir/thumbs/<xx>`, or `cache_dir/previews/<xx>` (where `<xx>` is
/// a valid 2-hex-char shard directory). Never deletes `library-index.json` or any indexed file.
pub fn remove_orphaned_cache_files(
    cache_dir: &Path,
    orphan_paths: &[PathBuf],
) -> (usize, u64, Vec<String>) {
    let thumbs_dir = cache_dir.join("thumbs");
    let previews_dir = cache_dir.join("previews");
    let mut removed_count = 0usize;
    let mut removed_bytes = 0u64;
    let mut errors = Vec::new();

    for p in orphan_paths {
        let allowed = match p.parent() {
            Some(parent) if parent == thumbs_dir.as_path() || parent == previews_dir.as_path() => {
                true
            }
            Some(parent) => {
                let is_shard = parent
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(is_valid_shard_dir_name)
                    .unwrap_or(false);
                let grandparent_ok = parent
                    .parent()
                    .map(|gp| gp == thumbs_dir.as_path() || gp == previews_dir.as_path())
                    .unwrap_or(false);
                is_shard && grandparent_ok
            }
            None => false,
        };
        if !allowed {
            errors.push(format!(
                "Skipped path outside cache subdirectories: {}",
                p.display()
            ));
            continue;
        }
        if !p.is_file() {
            continue;
        }
        let sz = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        match fs::remove_file(p) {
            Ok(()) => {
                removed_count += 1;
                removed_bytes += sz;
            }
            Err(e) => errors.push(format!("Could not delete {}: {}", p.display(), e)),
        }
    }
    (removed_count, removed_bytes, errors)
}

/// Suggests a default timestamped ZIP archive filename for backing up the PicCraft cache.
pub fn default_backup_filename() -> String {
    let ts = jiff::ZonedDateTime::now().strftime("%Y%m%d_%H%M%S");
    format!("piccraft_cache_backup_{}.zip", ts)
}

// ============================================================================
// Zero-dependency standard ZIP (Stored + IEEE CRC32) writer & verifier
// ============================================================================

fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    crc
}

fn crc32_bytes(data: &[u8]) -> u32 {
    !crc32_update(0xFFFF_FFFF, data)
}

struct ZipCdEntry {
    name: String,
    crc32: u32,
    size: u32,
    local_header_offset: u32,
}

fn write_zip_stored_entry<W: Write + Seek>(
    w: &mut W,
    name: &str,
    data: &[u8],
) -> std::io::Result<ZipCdEntry> {
    let offset = w.stream_position()? as u32;
    let crc = crc32_bytes(data);
    let size = data.len() as u32;
    let name_bytes = name.as_bytes();

    // Local file header (30 bytes + filename)
    w.write_all(&0x0403_4b50u32.to_le_bytes())?; // signature
    w.write_all(&20u16.to_le_bytes())?; // version needed (2.0)
    w.write_all(&0x0800u16.to_le_bytes())?; // UTF-8 filename flag
    w.write_all(&0u16.to_le_bytes())?; // method: 0 (store)
    w.write_all(&0u16.to_le_bytes())?; // mod time
    w.write_all(&0x0021u16.to_le_bytes())?; // mod date
    w.write_all(&crc.to_le_bytes())?;
    w.write_all(&size.to_le_bytes())?;
    w.write_all(&size.to_le_bytes())?;
    w.write_all(&(name_bytes.len() as u16).to_le_bytes())?;
    w.write_all(&0u16.to_le_bytes())?; // extra length
    w.write_all(name_bytes)?;
    w.write_all(data)?;

    Ok(ZipCdEntry {
        name: name.to_string(),
        crc32: crc,
        size,
        local_header_offset: offset,
    })
}

fn finish_zip<W: Write + Seek>(w: &mut W, entries: &[ZipCdEntry]) -> std::io::Result<()> {
    let cd_offset = w.stream_position()? as u32;
    for e in entries {
        let name_bytes = e.name.as_bytes();
        w.write_all(&0x0201_4b50u32.to_le_bytes())?; // central dir signature
        w.write_all(&20u16.to_le_bytes())?; // version made by
        w.write_all(&20u16.to_le_bytes())?; // version needed
        w.write_all(&0x0800u16.to_le_bytes())?; // UTF-8 flag
        w.write_all(&0u16.to_le_bytes())?; // method: store
        w.write_all(&0u16.to_le_bytes())?; // mod time
        w.write_all(&0x0021u16.to_le_bytes())?; // mod date
        w.write_all(&e.crc32.to_le_bytes())?;
        w.write_all(&e.size.to_le_bytes())?;
        w.write_all(&e.size.to_le_bytes())?;
        w.write_all(&(name_bytes.len() as u16).to_le_bytes())?;
        w.write_all(&0u16.to_le_bytes())?; // extra len
        w.write_all(&0u16.to_le_bytes())?; // comment len
        w.write_all(&0u16.to_le_bytes())?; // disk start
        w.write_all(&0u16.to_le_bytes())?; // internal attrs
        w.write_all(&0u32.to_le_bytes())?; // external attrs
        w.write_all(&e.local_header_offset.to_le_bytes())?;
        w.write_all(name_bytes)?;
    }
    let cd_size = (w.stream_position()? as u32).saturating_sub(cd_offset);
    let count = entries.len().min(u16::MAX as usize) as u16;
    // End of Central Directory (22 bytes)
    w.write_all(&0x0605_4b50u32.to_le_bytes())?;
    w.write_all(&0u16.to_le_bytes())?;
    w.write_all(&0u16.to_le_bytes())?;
    w.write_all(&count.to_le_bytes())?;
    w.write_all(&count.to_le_bytes())?;
    w.write_all(&cd_size.to_le_bytes())?;
    w.write_all(&cd_offset.to_le_bytes())?;
    w.write_all(&0u16.to_le_bytes())?;
    w.flush()
}

/// Verifies a ZIP backup archive by parsing the End of Central Directory, Central Directory,
/// every local header, and recomputing CRC32 over every archived file's payload.
pub fn verify_zip_backup(zip_path: &Path) -> Result<usize, String> {
    let mut f = File::open(zip_path)
        .map_err(|e| format!("Could not open backup archive for verification: {}", e))?;
    let file_len = f
        .metadata()
        .map_err(|e| format!("Could not read archive metadata: {}", e))?
        .len();
    if file_len < 22 {
        return Err("Archive is truncated (smaller than ZIP footer).".to_string());
    }
    f.seek(SeekFrom::End(-22))
        .map_err(|e| format!("Seek failed: {}", e))?;
    let mut eocd = [0u8; 22];
    f.read_exact(&mut eocd)
        .map_err(|e| format!("Failed to read ZIP footer: {}", e))?;
    if u32::from_le_bytes([eocd[0], eocd[1], eocd[2], eocd[3]]) != 0x0605_4b50 {
        return Err("Invalid ZIP End-of-Central-Directory signature.".to_string());
    }
    let total_entries = u16::from_le_bytes([eocd[10], eocd[11]]) as usize;
    let cd_offset = u32::from_le_bytes([eocd[16], eocd[17], eocd[18], eocd[19]]) as u64;

    f.seek(SeekFrom::Start(cd_offset))
        .map_err(|e| format!("Failed to seek to Central Directory: {}", e))?;

    let mut cd_entries = Vec::with_capacity(total_entries);
    for _ in 0..total_entries {
        let mut hdr = [0u8; 46];
        f.read_exact(&mut hdr)
            .map_err(|e| format!("Truncated Central Directory entry: {}", e))?;
        if u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) != 0x0201_4b50 {
            return Err("Corrupt Central Directory entry signature.".to_string());
        }
        let crc = u32::from_le_bytes([hdr[16], hdr[17], hdr[18], hdr[19]]);
        let size = u32::from_le_bytes([hdr[20], hdr[21], hdr[22], hdr[23]]);
        let name_len = u16::from_le_bytes([hdr[28], hdr[29]]) as usize;
        let extra_len = u16::from_le_bytes([hdr[30], hdr[31]]) as usize;
        let comment_len = u16::from_le_bytes([hdr[32], hdr[33]]) as usize;
        let local_off = u32::from_le_bytes([hdr[42], hdr[43], hdr[44], hdr[45]]) as u64;
        let mut name_buf = vec![0u8; name_len];
        f.read_exact(&mut name_buf)
            .map_err(|e| format!("Truncated entry filename: {}", e))?;
        if extra_len + comment_len > 0 {
            f.seek(SeekFrom::Current((extra_len + comment_len) as i64))
                .map_err(|e| format!("Seek failed: {}", e))?;
        }
        cd_entries.push((
            String::from_utf8_lossy(&name_buf).to_string(),
            crc,
            size,
            local_off,
        ));
    }

    let mut buf = Vec::new();
    for (name, expected_crc, expected_size, local_off) in &cd_entries {
        f.seek(SeekFrom::Start(*local_off))
            .map_err(|e| format!("Failed to seek to entry {}: {}", name, e))?;
        let mut lhdr = [0u8; 30];
        f.read_exact(&mut lhdr)
            .map_err(|e| format!("Failed to read local header for {}: {}", name, e))?;
        if u32::from_le_bytes([lhdr[0], lhdr[1], lhdr[2], lhdr[3]]) != 0x0403_4b50 {
            return Err(format!("Corrupt local header for {}", name));
        }
        let lname_len = u16::from_le_bytes([lhdr[26], lhdr[27]]) as i64;
        let lextra_len = u16::from_le_bytes([lhdr[28], lhdr[29]]) as i64;
        f.seek(SeekFrom::Current(lname_len + lextra_len))
            .map_err(|e| format!("Seek payload failed for {}: {}", name, e))?;
        buf.resize(*expected_size as usize, 0);
        f.read_exact(&mut buf)
            .map_err(|e| format!("Truncated payload for {}: {}", name, e))?;
        let actual_crc = crc32_bytes(&buf);
        if actual_crc != *expected_crc {
            return Err(format!(
                "CRC32 checksum mismatch for {} (expected {:08x}, got {:08x})",
                name, expected_crc, actual_crc
            ));
        }
    }

    Ok(cd_entries.len())
}

/// Collects all PicCraft-owned files inside `cache_dir` (`library-index.json`,
/// `layout-state.json`, legacy flat `thumbs/*` & `previews/*`, and sharded `thumbs/<xx>/*` &
/// `previews/<xx>/*`) without modifying or deleting the active cache.
pub fn collect_backup_files(cache_dir: &Path, pictures: bool) -> Vec<(String, PathBuf, u64)> {
    let mut files = Vec::new();
    for top_file in ["library-index.json", LAYOUT_STATE_FILENAME, crate::file_meta::STORE_NAME] {
        let p = cache_dir.join(top_file);
        if let Ok(m) = fs::metadata(&p) {
            if m.is_file() {
                files.push((top_file.to_string(), p, m.len()));
            }
        }
    }
    let subdirs: &[&str] = if pictures { &["thumbs", "previews"] } else { &[] };
    for &subdir in subdirs {
        for f in walk_owned_cache_subdir_files(cache_dir, subdir) {
            if f.file_name.to_ascii_lowercase().ends_with(".tmp") {
                continue;
            }
            files.push((f.rel_path, f.full_path, f.byte_len));
        }
    }
    files
}

/// Creates a verified ZIP backup of the active cache off the UI thread.
/// Never modifies or deletes the active cache, never overwrites `dest_zip` unless
/// `allow_overwrite` is explicitly true, supports cancellation, and verifies every entry's CRC32.
pub fn backup_cache_to_zip(
    cache_dir: &Path,
    dest_zip: &Path,
    allow_overwrite: bool,
    cancel: &Arc<AtomicBool>,
    progress_tx: Option<&Sender<BackupProgress>>,
    pictures: bool,
) -> BackupResult {
    if !allow_overwrite && dest_zip.exists() {
        return BackupResult {
            destination: dest_zip.to_path_buf(),
            files_archived: 0,
            archive_bytes: 0,
            verified_entries: 0,
            cancelled: false,
            error: Some(format!(
                "Backup file already exists: {}. Confirm overwrite or choose a new filename.",
                dest_zip.display()
            )),
        };
    }
    if let Some(parent) = dest_zip.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            if let Err(e) = fs::create_dir_all(parent) {
                return BackupResult {
                    destination: dest_zip.to_path_buf(),
                    files_archived: 0,
                    archive_bytes: 0,
                    verified_entries: 0,
                    cancelled: false,
                    error: Some(format!("Could not create backup directory: {}", e)),
                };
            }
        }
    }

    let files = collect_backup_files(cache_dir, pictures);
    let total_files = files.len();
    let total_bytes: u64 = files.iter().map(|(_, _, sz)| *sz).sum();

    let tmp_zip = dest_zip.with_extension(format!("zip.tmp.{}", std::process::id()));
    let mut writer = match File::create(&tmp_zip) {
        Ok(f) => std::io::BufWriter::new(f),
        Err(e) => {
            return BackupResult {
                destination: dest_zip.to_path_buf(),
                files_archived: 0,
                archive_bytes: 0,
                verified_entries: 0,
                cancelled: false,
                error: Some(format!("Could not create backup file: {}", e)),
            };
        }
    };

    let mut cd_entries = Vec::with_capacity(total_files + 1);
    let mut bytes_done = 0u64;

    for (i, (rel, path, sz)) in files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            drop(writer);
            let _ = fs::remove_file(&tmp_zip);
            return BackupResult {
                destination: dest_zip.to_path_buf(),
                files_archived: 0,
                archive_bytes: 0,
                verified_entries: 0,
                cancelled: true,
                error: None,
            };
        }
        let data = match fs::read(path) {
            Ok(b) => b,
            Err(_) => continue, // Skip concurrently rotated file gracefully
        };
        match write_zip_stored_entry(&mut writer, rel, &data) {
            Ok(cd) => cd_entries.push(cd),
            Err(e) => {
                drop(writer);
                let _ = fs::remove_file(&tmp_zip);
                return BackupResult {
                    destination: dest_zip.to_path_buf(),
                    files_archived: 0,
                    archive_bytes: 0,
                    verified_entries: 0,
                    cancelled: false,
                    error: Some(format!("Error writing {} to archive: {}", rel, e)),
                };
            }
        }
        bytes_done += *sz;
        if let Some(tx) = progress_tx {
            if i % 32 == 0 || i + 1 == total_files {
                let _ = tx.send(BackupProgress {
                    files_done: i + 1,
                    total_files,
                    bytes_done,
                    total_bytes,
                    stage: "Archiving cache files...".to_string(),
                });
            }
        }
    }

    let cache_layout_version = read_layout_state_file(cache_dir)
        .map(|s| s.layout_version)
        .unwrap_or(CACHE_LAYOUT_VERSION_SHARDED);
    let manifest = BackupManifest {
        piccraft_backup_version: 1,
        created_utc: jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::UTC).strftime("%Y-%m-%dT%H:%M:%S%.f%:z").to_string(),
        cache_index_version: CURRENT_CACHE_INDEX_VERSION,
        cache_layout_version,
        note: "PicCraft cache is regenerable from original photos; this backup preserves generated thumbnails, previews, and cached keyword/people index metadata.",
        files_archived: cd_entries.len(),
        source_bytes: bytes_done,
    };
    if let Ok(manifest_json) = serde_json::to_vec_pretty(&manifest) {
        if let Ok(cd) = write_zip_stored_entry(
            &mut writer,
            "piccraft-backup-manifest.json",
            &manifest_json,
        ) {
            cd_entries.push(cd);
        }
    }

    if let Err(e) = finish_zip(&mut writer, &cd_entries) {
        drop(writer);
        let _ = fs::remove_file(&tmp_zip);
        return BackupResult {
            destination: dest_zip.to_path_buf(),
            files_archived: 0,
            archive_bytes: 0,
            verified_entries: 0,
            cancelled: false,
            error: Some(format!("Failed to finalize backup archive: {}", e)),
        };
    }
    drop(writer);

    if let Some(tx) = progress_tx {
        let _ = tx.send(BackupProgress {
            files_done: total_files,
            total_files,
            bytes_done,
            total_bytes,
            stage: "Verifying archive integrity (CRC32)...".to_string(),
        });
    }

    let verified_entries = match verify_zip_backup(&tmp_zip) {
        Ok(n) => n,
        Err(e) => {
            let _ = fs::remove_file(&tmp_zip);
            return BackupResult {
                destination: dest_zip.to_path_buf(),
                files_archived: 0,
                archive_bytes: 0,
                verified_entries: 0,
                cancelled: false,
                error: Some(format!("Backup verification failed: {}", e)),
            };
        }
    };

    if allow_overwrite && dest_zip.exists() {
        let _ = fs::remove_file(dest_zip);
    }
    if let Err(e) = fs::rename(&tmp_zip, dest_zip) {
        let _ = fs::remove_file(&tmp_zip);
        return BackupResult {
            destination: dest_zip.to_path_buf(),
            files_archived: 0,
            archive_bytes: 0,
            verified_entries: 0,
            cancelled: false,
            error: Some(format!("Could not move backup to final destination: {}", e)),
        };
    }

    let archive_bytes = fs::metadata(dest_zip).map(|m| m.len()).unwrap_or(0);
    BackupResult {
        destination: dest_zip.to_path_buf(),
        files_archived: total_files,
        archive_bytes,
        verified_entries,
        cancelled: false,
        error: None,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn prune_report_finds_photos_gone_from_the_library_and_keeps_unreachable_and_live_ones() {
        use crate::disk_cache::DiskCacheEntry;
        let dir = std::env::temp_dir().join(format!("piccraft_prune_report_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("thumbs/ab")).unwrap();
        fs::create_dir_all(dir.join("previews/cd")).unwrap();
        let mk = |rel: &str, source: &str, tier: &str| {
            fs::write(dir.join(rel), vec![0u8; 100]).unwrap();
            DiskCacheEntry {
                source_id: source.to_string(),
                file_size: 1,
                modified_secs: 0,
                tier: tier.to_string(),
                max_edge: 320,
                rel_path: rel.to_string(),
                original_dims: None,
                cached_dims: (1, 1),
                embedded_keywords: Vec::new(),
                embedded_scanned: false,
                imported_people: Vec::new(),
                people_sources: Vec::new(),
                people_scanned: false,
                taken: None,
                taken_scanned: false,
                details: None,
                details_scanned: false,
                reread: false,
                colors_checked: true,
            }
        };
        let mut index = DiskCacheIndex {
            version: CURRENT_CACHE_INDEX_VERSION,
            layout_version: CACHE_LAYOUT_VERSION_SHARDED,
            layout_migration_state: CacheLayoutMigrationState::Complete,
            entries: Default::default(),
            unreadable_files: Default::default(),
            preview_last_used: Default::default(),
        };
        index.entries.insert("k1".into(), mk("thumbs/ab/live.jpg", "/lib/live.jpg", "thumb"));
        index.entries.insert("k2".into(), mk("thumbs/ab/gone.jpg", "/lib/gone.jpg", "thumb"));
        index.entries.insert("k3".into(), mk("thumbs/ab/away.jpg", "/mnt/usb/away.jpg", "thumb"));
        index.entries.insert("k4".into(), mk("previews/cd/live_prev.jpg", "/lib/live.jpg", "preview"));
        index.entries.insert("k5".into(), mk("thumbs/ab/evil.jpg", "/lib/evil.jpg", "thumb"));
        index.entries.get_mut("k5").unwrap().rel_path = "../outside.jpg".to_string();

        let library: HashSet<String> = ["/lib/live.jpg".to_string()].into_iter().collect();
        let unreachable = vec![crate::model::normalize_folder_key(Path::new("/mnt/usb"))];
        let report = build_prune_report(&dir, &index, &library, &unreachable);

        let stale_keys: Vec<&str> = report.stale.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(stale_keys, vec!["k2"], "only the vanished photo is stale");
        assert_eq!(report.stale_bytes(), 100);
        assert_eq!(report.kept_unreachable, 1, "unplugged-drive entry is kept");
        assert_eq!(report.previews.len(), 1);
        assert_eq!(report.previews_older_than(1).len(), 0, "a brand-new preview is not old");
        assert_eq!(report.previews_older_than(0).len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    use super::*;
    use crate::disk_cache::DiskCacheEntry;

    fn temp_cache_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "piccraft_maint_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("thumbs")).unwrap();
        fs::create_dir_all(dir.join("previews")).unwrap();
        dir
    }

    #[test]
    fn statistics_verify_safe_orphan_cleanup_and_verified_zip_backup() {
        let dir = temp_cache_dir("stats_backup");
        let thumb_valid = dir.join("thumbs").join("aaaa1111.jpg");
        let thumb_orphan = dir.join("thumbs").join("orphan99.jpg");
        let prev_valid = dir.join("previews").join("bbbb2222.jpg");
        fs::write(&thumb_valid, vec![0xFF; 12_000]).unwrap();
        fs::write(&thumb_orphan, vec![0xAA; 5_500]).unwrap();
        fs::write(&prev_valid, vec![0xEE; 90_000]).unwrap();

        let mut idx = DiskCacheIndex::default();
        idx.entries.insert(
            "aaaa1111".into(),
            DiskCacheEntry {
                source_id: "d:/photos/a.jpg".into(),
                file_size: 1000,
                modified_secs: 100,
                tier: "thumb".into(),
                max_edge: 320,
                rel_path: "thumbs/aaaa1111.jpg".into(),
                original_dims: Some((4000, 3000)),
                cached_dims: (320, 240),
                embedded_keywords: vec!["Travel".into()],
                embedded_scanned: true,
                imported_people: vec!["Peter Beens".into(), "Jodie Beens".into()],
                people_sources: vec!["xmp-mwg-rs".into()],
                people_scanned: true,
                taken: None,
                taken_scanned: true,
                details: None,
                details_scanned: false,
                reread: false,
                colors_checked: true,
            },
        );
        idx.entries.insert(
            "bbbb2222".into(),
            DiskCacheEntry {
                source_id: "d:/photos/a.jpg".into(),
                file_size: 1000,
                modified_secs: 100,
                tier: "preview".into(),
                max_edge: 2048,
                rel_path: "previews/bbbb2222.jpg".into(),
                original_dims: Some((4000, 3000)),
                cached_dims: (2048, 1536),
                embedded_keywords: Vec::new(),
                embedded_scanned: true,
                imported_people: Vec::new(),
                people_sources: Vec::new(),
                people_scanned: true,
                taken: None,
                taken_scanned: true,
                details: None,
                details_scanned: false,
                reread: false,
                colors_checked: true,
            },
        );
        fs::write(
            dir.join("library-index.json"),
            serde_json::to_string(&idx).unwrap(),
        )
        .unwrap();

        // 1. Statistics report accurate counts, averages, people metadata, and orphans.
        let stats = compute_cache_statistics(Some(&dir), &idx, 42, 10, 100, Some(25.0));
        assert_eq!(stats.thumb_count, 2);
        assert_eq!(stats.preview_count, 1);
        assert_eq!(stats.orphan_count, 1);
        assert_eq!(stats.orphan_bytes, 5_500);
        assert_eq!(stats.people_photo_count, 1);
        assert_eq!(stats.people_name_records, 2);
        assert!(stats.people_metadata_bytes > 0);
        assert_eq!(stats.disk_hits, 42);
        assert_eq!(stats.est_rebuild_secs, Some(4));

        // 2. Verify detects valid files and orphan without touching disk.
        let ver = verify_cache_integrity(Some(&dir));
        assert!(ver.index_readable);
        assert_eq!(ver.valid_files, 2);
        assert!(ver.missing_files.is_empty());
        assert_eq!(ver.orphan_count, 1);

        // 3. Safe orphan cleanup removes ONLY the orphan and never touches valid files or index.
        let (removed, bytes, errs) = remove_orphaned_cache_files(&dir, &stats.orphan_paths);
        assert_eq!(removed, 1);
        assert_eq!(bytes, 5_500);
        assert!(errs.is_empty());
        assert!(!thumb_orphan.exists());
        assert!(thumb_valid.is_file());
        assert!(prev_valid.is_file());
        assert!(dir.join("library-index.json").is_file());

        // 4. Verified ZIP backup archives index + thumbs + previews + manifest and refuses overwrite.
        let zip_path = dir.join("backup.zip");
        let cancel = Arc::new(AtomicBool::new(false));
        let res = backup_cache_to_zip(&dir, &zip_path, false, &cancel, None, true);
        assert!(res.error.is_none());
        assert!(!res.cancelled);
        assert_eq!(res.files_archived, 3); // index + 1 thumb + 1 preview
        assert_eq!(res.verified_entries, 4); // + manifest
        assert!(zip_path.is_file());
        assert_eq!(verify_zip_backup(&zip_path).unwrap(), 4);

        // Refuses overwrite when allow_overwrite == false.
        let res_dup = backup_cache_to_zip(&dir, &zip_path, false, &cancel, None, true);
        assert!(res_dup.error.is_some());

        // Active cache remains completely unmodified!
        assert!(thumb_valid.is_file());
        assert!(prev_valid.is_file());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn efficiency_investigation_benchmarks_quality_dimensions_and_index_speed() {
        use image::codecs::jpeg::JpegEncoder;
        use image::{DynamicImage, ExtendedColorType, ImageFormat, RgbImage};
        use std::io::Cursor;
        use std::time::Instant;

        // Synthesize a realistic textured photographic sample (2400x1600 with gradients, sky, foliage detail)
        let mut rgb = RgbImage::new(2400, 1600);
        for y in 0..1600u32 {
            for x in 0..2400u32 {
                let fx = x as f32 / 2400.0;
                let fy = y as f32 / 1600.0;
                let detail = (((x.wrapping_mul(37) ^ y.wrapping_mul(17)) & 31) as i32) - 16;
                let r = ((80.0 + fx * 140.0 + (fy * 12.0).sin() * 25.0) as i32 + detail).clamp(0, 255) as u8;
                let g = ((110.0 + (1.0 - fy) * 100.0 + (fx * 18.0).cos() * 20.0) as i32 + detail).clamp(0, 255) as u8;
                let b = ((150.0 + (1.0 - fx) * 80.0) as i32 + detail).clamp(0, 255) as u8;
                rgb.put_pixel(x, y, image::Rgb([r, g, b]));
            }
        }
        let dyn_img = DynamicImage::ImageRgb8(rgb);

        let bench_jpeg = |max_edge: u32, quality: u8| -> (usize, f64, f64) {
            let t_enc = Instant::now();
            let resized = dyn_img.thumbnail(max_edge, max_edge).to_rgb8();
            let mut buf = Vec::new();
            let mut enc = JpegEncoder::new_with_quality(&mut buf, quality);
            enc.encode(resized.as_raw(), resized.width(), resized.height(), ExtendedColorType::Rgb8)
                .unwrap();
            let enc_ms = t_enc.elapsed().as_secs_f64() * 1000.0;
            let t_dec = Instant::now();
            let _ = image::load_from_memory_with_format(&buf, ImageFormat::Jpeg).unwrap();
            let dec_ms = t_dec.elapsed().as_secs_f64() * 1000.0;
            (buf.len(), enc_ms, dec_ms)
        };

        let (sz_320_q82, enc_320_q82, dec_320_q82) = bench_jpeg(320, 82);
        let (sz_320_q75, enc_320_q75, dec_320_q75) = bench_jpeg(320, 75);
        let (sz_320_q70, enc_320_q70, dec_320_q70) = bench_jpeg(320, 70);
        let (sz_256_q80, enc_256_q80, dec_256_q80) = bench_jpeg(256, 80);
        let (sz_prev_2048_q88, enc_p88, dec_p88) = bench_jpeg(2048, 88);
        let (sz_prev_2048_q82, enc_p82, dec_p82) = bench_jpeg(2048, 82);
        let (sz_prev_1600_q82, enc_p16, dec_p16) = bench_jpeg(1600, 82);

        // Lossless WebP (what `image 0.25`'s built-in pure-Rust WebP encoder produces)
        let t_webp = Instant::now();
        let resized_320 = dyn_img.thumbnail(320, 320);
        let mut webp_buf = Cursor::new(Vec::new());
        resized_320.write_to(&mut webp_buf, ImageFormat::WebP).unwrap();
        let sz_320_webp = webp_buf.into_inner().len();
        let enc_webp_ms = t_webp.elapsed().as_secs_f64() * 1000.0;

        // Compact `library-index.json` benchmark at 91,000 entries
        let mut idx = DiskCacheIndex::default();
        for i in 0..91_000usize {
            let h = format!("{:016x}", i);
            idx.entries.insert(
                h.clone(),
                DiskCacheEntry {
                    source_id: format!("d:/pictures/year_{:04}/img_{:05}.jpg", 1970 + (i % 55), i),
                    file_size: 2_500_000,
                    modified_secs: 1_700_000_000,
                    tier: "thumb".into(),
                    max_edge: 320,
                    rel_path: format!("thumbs/{}.jpg", h),
                    original_dims: Some((4000, 3000)),
                    cached_dims: (320, 240),
                    embedded_keywords: if i % 4 == 0 { vec!["Family".into()] } else { Vec::new() },
                    embedded_scanned: true,
                    imported_people: if i % 3 == 0 { vec!["Peter Beens".into()] } else { Vec::new() },
                    people_sources: if i % 3 == 0 { vec!["picasa-ini-contacts2".into()] } else { Vec::new() },
                    people_scanned: true,
                    taken: None,
                    taken_scanned: true,
                    details: None,
                    details_scanned: false,
                    reread: false,
                    colors_checked: true,
                },
            );
        }
        let t_ser = Instant::now();
        let compact_json = serde_json::to_string(&idx).unwrap();
        let ser_ms = t_ser.elapsed().as_secs_f64() * 1000.0;
        let t_de = Instant::now();
        let parsed: DiskCacheIndex = serde_json::from_str(&compact_json).unwrap();
        let de_ms = t_de.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(parsed.entries.len(), 91_000);

        println!(
            "[CACHE BENCH] Thumb 320@Q82={}B (enc {:.1}ms dec {:.2}ms) | 320@Q75={}B (enc {:.1}ms dec {:.2}ms) | 320@Q70={}B (enc {:.1}ms dec {:.2}ms) | 256@Q80={}B (enc {:.1}ms dec {:.2}ms) | 320 WebP(lossless)={}B (enc {:.1}ms)",
            sz_320_q82, enc_320_q82, dec_320_q82,
            sz_320_q75, enc_320_q75, dec_320_q75,
            sz_320_q70, enc_320_q70, dec_320_q70,
            sz_256_q80, enc_256_q80, dec_256_q80,
            sz_320_webp, enc_webp_ms
        );
        println!(
            "[CACHE BENCH] Preview 2048@Q88={}B (enc {:.1}ms dec {:.2}ms) | 2048@Q82={}B (enc {:.1}ms dec {:.2}ms) | 1600@Q82={}B (enc {:.1}ms dec {:.2}ms)",
            sz_prev_2048_q88, enc_p88, dec_p88,
            sz_prev_2048_q82, enc_p82, dec_p82,
            sz_prev_1600_q82, enc_p16, dec_p16
        );
        println!(
            "[CACHE BENCH] 91,000-entry compact library-index.json: {:.2} MB | serialize={:.1}ms | deserialize={:.1}ms",
            compact_json.len() as f64 / (1024.0 * 1024.0),
            ser_ms,
            de_ms
        );

        assert!(sz_320_q75 < sz_320_q82);
        assert!(sz_320_q70 < sz_320_q75);
        assert!(sz_256_q80 < sz_320_q82);
        assert!(sz_320_q82 < sz_320_webp, "built-in pure-Rust WebP is lossless and larger than JPEG");
        assert!(sz_prev_2048_q82 < sz_prev_2048_q88);
    }

    #[test]
    fn maintenance_stats_verify_orphan_cleanup_and_backup_understand_both_flat_and_sharded_layouts()
    {
        let dir = temp_cache_dir("sharded_maint");
        let thumbs_dir = dir.join("thumbs");
        let previews_dir = dir.join("previews");
        let shard_aa = thumbs_dir.join("aa");
        let shard_bb = previews_dir.join("bb");
        let shard_ff = thumbs_dir.join("ff");
        fs::create_dir_all(&shard_aa).unwrap();
        fs::create_dir_all(&shard_bb).unwrap();
        fs::create_dir_all(&shard_ff).unwrap();

        // 1. Mixed layout: sharded thumb (aa...), legacy flat thumb (cc...), sharded preview (bb...),
        //    sharded orphan (aa/aa999999.jpg), flat orphan (dd888888.jpg), misplaced shard (ff/aa777777.jpg).
        let sharded_thumb = shard_aa.join("aa111111111111111111111111111111.jpg");
        let flat_thumb = thumbs_dir.join("cc222222222222222222222222222222.jpg");
        let sharded_prev = shard_bb.join("bb333333333333333333333333333333.jpg");
        let sharded_orphan = shard_aa.join("aa999999999999999999999999999999.jpg");
        let flat_orphan = thumbs_dir.join("dd888888888888888888888888888888.jpg");
        let misplaced_shard = shard_ff.join("aa777777777777777777777777777777.jpg");
        let external_file = dir.join("unrelated.txt");

        fs::write(&sharded_thumb, vec![0xFF; 4_000]).unwrap();
        fs::write(&flat_thumb, vec![0xEE; 3_000]).unwrap();
        fs::write(&sharded_prev, vec![0xDD; 20_000]).unwrap();
        fs::write(&sharded_orphan, vec![0xCC; 1_200]).unwrap();
        fs::write(&flat_orphan, vec![0xBB; 1_500]).unwrap();
        fs::write(&misplaced_shard, vec![0xAA; 1_100]).unwrap();
        fs::write(&external_file, b"keep-me").unwrap();

        let mut idx = DiskCacheIndex::default();
        idx.entries.insert(
            "aa111111111111111111111111111111".into(),
            crate::disk_cache::DiskCacheEntry {
                source_id: "d:/photos/s1.jpg".into(),
                file_size: 1000,
                modified_secs: 1,
                tier: "thumb".into(),
                max_edge: 320,
                // Deliberately still referencing legacy flat rel_path to prove hash-based
                // dual-layout lookup never flags migrated sharded files as orphans!
                rel_path: "thumbs/aa111111111111111111111111111111.jpg".into(),
                original_dims: Some((400, 300)),
                cached_dims: (320, 240),
                embedded_keywords: Vec::new(),
                embedded_scanned: true,
                imported_people: Vec::new(),
                people_sources: Vec::new(),
                people_scanned: true,
                taken: None,
                taken_scanned: true,
                details: None,
                details_scanned: false,
                reread: false,
                colors_checked: true,
            },
        );
        idx.entries.insert(
            "cc222222222222222222222222222222".into(),
            crate::disk_cache::DiskCacheEntry {
                source_id: "d:/photos/f1.jpg".into(),
                file_size: 1000,
                modified_secs: 2,
                tier: "thumb".into(),
                max_edge: 320,
                rel_path: "thumbs/cc222222222222222222222222222222.jpg".into(),
                original_dims: Some((400, 300)),
                cached_dims: (320, 240),
                embedded_keywords: Vec::new(),
                embedded_scanned: true,
                imported_people: Vec::new(),
                people_sources: Vec::new(),
                people_scanned: true,
                taken: None,
                taken_scanned: true,
                details: None,
                details_scanned: false,
                reread: false,
                colors_checked: true,
            },
        );
        idx.entries.insert(
            "bb333333333333333333333333333333".into(),
            crate::disk_cache::DiskCacheEntry {
                source_id: "d:/photos/s1.jpg".into(),
                file_size: 1000,
                modified_secs: 1,
                tier: "preview".into(),
                max_edge: 2048,
                rel_path: "previews/bb/bb333333333333333333333333333333.jpg".into(),
                original_dims: Some((400, 300)),
                cached_dims: (400, 300),
                embedded_keywords: Vec::new(),
                embedded_scanned: true,
                imported_people: Vec::new(),
                people_sources: Vec::new(),
                people_scanned: true,
                taken: None,
                taken_scanned: true,
                details: None,
                details_scanned: false,
                reread: false,
                colors_checked: true,
            },
        );
        fs::write(
            dir.join("library-index.json"),
            serde_json::to_string(&idx).unwrap(),
        )
        .unwrap();

        // 2. Statistics count BOTH flat and sharded accurately and find the 3 unindexed orphans.
        let stats = compute_cache_statistics(Some(&dir), &idx, 5, 1, 10, Some(20.0));
        assert_eq!(stats.thumb_count, 5);
        assert_eq!(stats.sharded_thumb_count, 3);
        assert_eq!(stats.flat_thumb_count, 2);
        assert_eq!(stats.preview_count, 1);
        assert_eq!(stats.sharded_preview_count, 1);
        assert_eq!(stats.flat_preview_count, 0);
        assert_eq!(stats.orphan_count, 3);
        assert_eq!(stats.layout_version, CACHE_LAYOUT_VERSION_FLAT);

        // 3. Verify checks both layouts cleanly and flags the misplaced shard file.
        let rep = verify_cache_integrity(Some(&dir));
        assert!(rep.index_readable);
        assert_eq!(rep.valid_files, 3);
        assert!(rep.missing_files.is_empty());
        assert_eq!(rep.sharded_files, 4);
        assert_eq!(rep.flat_files, 2);
        assert_eq!(rep.misplaced_shard_files.len(), 1);
        assert_eq!(rep.orphan_count, 3);

        // 4. Backup archives and verifies BOTH sharded and flat files + library-index.json.
        let zip_path = dir.join("backup_sharded.zip");
        let cancel = Arc::new(AtomicBool::new(false));
        let bres = backup_cache_to_zip(&dir, &zip_path, false, &cancel, None, true);
        assert!(bres.error.is_none(), "backup error: {:?}", bres.error);
        assert!(bres.files_archived >= 7); // 6 cache files + library-index.json
        assert_eq!(verify_zip_backup(&zip_path).unwrap(), bres.verified_entries);

        // 5. Safe orphan cleanup deletes BOTH sharded and flat orphans while rejecting external files!
        let mut to_remove = stats.orphan_paths.clone();
        to_remove.push(external_file.clone());
        let (removed_n, _, errs) = remove_orphaned_cache_files(&dir, &to_remove);
        assert_eq!(removed_n, 3);
        assert_eq!(errs.len(), 1);
        assert!(external_file.is_file());
        assert!(sharded_thumb.is_file());
        assert!(flat_thumb.is_file());
        assert!(sharded_prev.is_file());
        assert!(!sharded_orphan.exists());
        assert!(!flat_orphan.exists());
        assert!(!misplaced_shard.exists());

        let _ = fs::remove_dir_all(&dir);
    }
}

/// One cached thumbnail or preview that pruning may remove.
#[derive(Debug, Clone)]
pub struct PruneCandidate {
    /// Index key (the cache file's hash).
    pub key: String,
    /// Path of the cached file relative to the cache directory (`thumbs/..` or `previews/..`).
    pub rel_path: String,
    pub bytes: u64,
    /// Whole days since the cached file was created.
    pub age_days: u64,
}

/// What Cache Maintenance could prune right now.
#[derive(Debug, Clone, Default)]
pub struct PruneReport {
    /// Cached thumbnails/previews whose photo is no longer in the library.
    pub stale: Vec<PruneCandidate>,
    /// Previews of photos still in the library (candidates for age-based pruning).
    pub previews: Vec<PruneCandidate>,
    /// Entries kept because their watched folder could not be reached (for example an
    /// unplugged drive), so they are not mistaken for deleted photos.
    pub kept_unreachable: usize,
}

impl PruneReport {
    pub fn stale_bytes(&self) -> u64 {
        self.stale.iter().map(|c| c.bytes).sum()
    }

    /// Previews of library photos created at least `days` days ago.
    pub fn previews_older_than(&self, days: u64) -> Vec<&PruneCandidate> {
        self.previews.iter().filter(|c| c.age_days >= days).collect()
    }
}

fn is_safe_cache_rel_path(rel: &str) -> bool {
    (rel.starts_with("thumbs/") || rel.starts_with("previews/"))
        && !rel.contains("..")
        && !rel.starts_with('/')
}

/// Finds cached files that are safe to prune. `library_paths` are the file paths of every photo
/// currently in the library; `unreachable_roots` are normalized watched-folder keys that cannot
/// be reached right now, whose cached files are always kept.
pub fn build_prune_report(
    cache_dir: &Path,
    index: &DiskCacheIndex,
    library_paths: &HashSet<String>,
    unreachable_roots: &[String],
) -> PruneReport {
    let now = std::time::SystemTime::now();
    let mut report = PruneReport::default();
    for (key, entry) in &index.entries {
        if !is_safe_cache_rel_path(&entry.rel_path) {
            continue;
        }
        let meta = fs::metadata(cache_dir.join(&entry.rel_path)).ok();
        let bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let age_days = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| now.duration_since(t).ok())
            .map(|d| d.as_secs() / 86_400)
            .unwrap_or(0);
        let cand = PruneCandidate {
            key: key.clone(),
            rel_path: entry.rel_path.clone(),
            bytes,
            age_days,
        };
        if library_paths.contains(&entry.source_id) {
            if entry.tier == "preview" {
                report.previews.push(cand);
            }
            continue;
        }
        let src_key = crate::model::normalize_folder_key(Path::new(&entry.source_id));
        let under_unreachable = unreachable_roots
            .iter()
            .any(|root| crate::model::folder_key_is_within(&src_key, root));
        if under_unreachable {
            report.kept_unreachable += 1;
        } else {
            report.stale.push(cand);
        }
    }
    report
}
