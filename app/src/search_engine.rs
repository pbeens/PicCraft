use crate::model::{
    canonical_folder_key, canonical_key_in_view, FolderNode, PhotoItem, SearchOptions, SortField,
};
use crate::tags::{canonical_tag_key, token_aware_matches, TagStore, TagSummary};
use crate::ui::tree_panel::FolderSearchCounts;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

/// Separator used inside the existing selected-tag filter field when several tag filters are active.
pub const TAG_FILTER_SEPARATOR: char = '\u{1f}';

/// Compact, pre-lowercased, immutable record for one library photo so search queries and
/// Search Options toggles run with ZERO `HashSet` allocations and ZERO `TagStore`/`DiskCache` locks.
#[derive(Debug, Clone)]
pub struct SearchPhotoRecord {
    pub photo_idx: usize,
    pub filename_lower: String,
    pub folder_name_lower: String,
    pub folder_key_lower: String,
    pub canon_folder: String,
    /// Pre-lowercased format label + file extension (e.g. `"jpeg jpg"`, `"png"`), and `raw` for
    /// every kind of RAW file (`"nef raw"`).
    pub file_type_lower: String,
    /// Pre-lowercased EXIF/XMP Date Taken (if cached) + modified date (`YYYY-MM-DD HH:MM`).
    pub date_lower: String,
    /// `(canonical_key, display_name)` for ordinary PicCraft sidecar tags + embedded keywords
    /// (minus `hidden_tags`), excluding people-only tags.
    pub ordinary_tags: Vec<(String, String)>,
    /// `(canonical_key, display_name)` for imported people names (minus `hidden_tags`).
    pub people_tags: Vec<(String, String)>,
    /// Pre-lowercased caption text (empty when the photo has no caption).
    pub caption_lower: String,
    /// Pre-lowercased, trimmed alt text (empty when missing, null, blank or whitespace-only).
    /// Alt text is deliberately excluded from ordinary searches and is used only by `alt:` and
    /// the `has:alt` / `missing:alt` filters.
    pub alt_text_lower: Option<Box<str>>,
    pub modified_secs: i64,
    pub file_size: u64,
}

/// Immutable snapshot of searchable library fields built once per `(photos_generation, tags_generation)`.
/// Shared with the off-UI-thread search worker via `Arc` so searches hold ZERO locks.
#[derive(Debug, Clone, Default)]
pub struct SearchIndexSnapshot {
    pub photos_generation: u64,
    pub tags_generation: u64,
    pub records: Vec<SearchPhotoRecord>,
}

impl SearchIndexSnapshot {
    pub fn build(
        photos: &[PhotoItem],
        photo_canon_folders: &[String],
        tag_store: &TagStore,
        date_taken_map: Option<&HashMap<String, Option<String>>>,
        photos_generation: u64,
        tags_generation: u64,
    ) -> Self {
        let mut records = Vec::with_capacity(photos.len());
        for (i, p) in photos.iter().enumerate() {
            let filename_lower = p.filename.to_ascii_lowercase();
            let folder_name_lower = p.folder_name.to_ascii_lowercase();
            let folder_key_lower = p.folder_key.to_ascii_lowercase();
            let canon_folder = photo_canon_folders
                .get(i)
                .cloned()
                .unwrap_or_else(|| canonical_folder_key(&p.folder_key));

            let ext_lower = p
                .file_name()
                .rsplit_once('.')
                .map(|(_, ext)| ext.to_ascii_lowercase())
                .unwrap_or_default();
            let fmt_lower = p.format_label.to_ascii_lowercase();
            let mut file_type_lower = if ext_lower.is_empty() || ext_lower == fmt_lower {
                fmt_lower
            } else {
                format!("{} {}", fmt_lower, ext_lower)
            };
            if crate::scanner::is_raw_extension(std::path::Path::new(p.file_name())) { file_type_lower.push_str(" raw"); }

            let mod_date = p.display_date().to_ascii_lowercase();
            let date_lower = match date_taken_map.and_then(|m| m.get(&p.key)) {
                Some(Some(dt)) => format!("{} {}", dt.to_ascii_lowercase(), mod_date),
                _ => mod_date,
            };

            let ordinary_tags: Vec<(String, String)> = if tag_store.photo_may_have_tags(p) {
                tag_store
                    .ordinary_tags_for_photo(p)
                    .into_iter()
                    .filter_map(|t| canonical_tag_key(&t).map(|ck| (ck, t)))
                    .collect()
            } else {
                Vec::new()
            };

            let people_tags: Vec<(String, String)> = if tag_store.photo_may_have_tags(p) {
                tag_store
                    .effective_people_for_photo(p)
                    .into_iter()
                    .filter_map(|t| canonical_tag_key(&t).map(|ck| (ck, t)))
                    .collect()
            } else {
                Vec::new()
            };

            let caption_lower = tag_store.caption_for_photo(p).to_lowercase();
            let alt_text_lower = tag_store
                .alt_text_for_photo(p)
                .trim()
                .to_lowercase()
                .into_boxed_str();

            records.push(SearchPhotoRecord {
                photo_idx: i,
                filename_lower,
                folder_name_lower,
                folder_key_lower,
                canon_folder,
                file_type_lower,
                date_lower,
                ordinary_tags,
                people_tags,
                caption_lower,
                alt_text_lower: (!alt_text_lower.is_empty()).then_some(alt_text_lower),
                modified_secs: p.modified_secs,
                file_size: p.file_size,
            });
        }
        Self {
            photos_generation,
            tags_generation,
            records,
        }
    }
}

#[derive(Clone)]
pub struct SearchRequest {
    pub epoch: u64,
    pub snapshot: Arc<SearchIndexSnapshot>,
    pub tree_roots: Vec<FolderNode>,
    pub selected_folder_key: Option<String>,
    /// Whether the selected folder's view includes photos in its subfolders.
    pub include_subfolders: bool,
    pub selected_tag_key: Option<String>,
    pub search_query: String,
    pub search_options: SearchOptions,
    pub sort_field: SortField,
    pub sort_reverse: bool,
    /// Which photos pass the Library Marks filter, indexed like `snapshot.records`.
    /// `None` when the filter is off.
    pub marks_mask: Option<Arc<Vec<bool>>>,
    #[allow(dead_code)]
    pub submitted_at: Instant,
}

#[derive(Debug, Clone)]
pub struct SearchResultBundle {
    pub epoch: u64,
    pub filtered_indices: Vec<usize>,
    pub folder_search_counts: Option<FolderSearchCounts>,
    pub search_tag_summaries: Option<Vec<TagSummary>>,
    pub photos_examined: usize,
    pub filter_ms: f64,
    pub completed_at: Instant,
    /// Explicitly false: worker executes against an immutable `Arc<SearchIndexSnapshot>`
    /// without acquiring any `DiskCache`, `TagStore`, or `library-index.json` lock.
    pub locks_held: bool,
}

fn record_has_tag(rec: &SearchPhotoRecord, canonical_key: &str) -> bool {
    rec.ordinary_tags.iter().any(|(ck, _)| ck == canonical_key)
        || rec.people_tags.iter().any(|(ck, _)| ck == canonical_key)
}

fn filename_matches(filename_lower: &str, raw_query: &str, exact_match: bool) -> bool {
    if !exact_match {
        return filename_lower.contains(raw_query);
    }
    if filename_lower == raw_query {
        return true;
    }
    if let Some((stem, _)) = filename_lower.rsplit_once('.') {
        if stem == raw_query {
            return true;
        }
    }
    false
}

/// Captions are free text: substring match normally, whole-caption match when "Exact match" is on.
fn caption_matches(caption_lower: &str, raw_query: &str, exact_match: bool) -> bool {
    if caption_lower.is_empty() {
        return false;
    }
    if exact_match {
        caption_lower == raw_query
    } else {
        caption_lower.contains(raw_query)
    }
}

#[cfg(test)]
fn record_matches_query(
    rec: &SearchPhotoRecord,
    selected_tag_key: Option<&str>,
    raw_query: &str,
    tag_only_query: Option<&str>,
    opts: SearchOptions,
) -> bool {
    let power_terms = crate::search_query::parse_power_query(raw_query);
    record_matches_query_parsed(
        rec,
        selected_tag_key,
        raw_query,
        tag_only_query,
        opts,
        power_terms.as_deref(),
    )
}

fn record_matches_query_parsed(
    rec: &SearchPhotoRecord,
    selected_tag_key: Option<&str>,
    raw_query: &str,
    tag_only_query: Option<&str>,
    opts: SearchOptions,
    power_terms: Option<&[crate::search_query::QueryTerm]>,
) -> bool {
    if let Some(sel_tag) = selected_tag_key {
        if !sel_tag
            .split(TAG_FILTER_SEPARATOR)
            .all(|tag| record_has_tag(rec, tag))
        {
            return false;
        }
    }
    // Power-user `field:text` terms (file:, folder:, path:, tag:, people:, caption:, alt:, type:,
    // date:, plus has:alt and missing:alt).
    if let Some(terms) = power_terms {
        return crate::search_query::all_terms_match(&terms, |field, text| {
            use crate::search_query::SearchField as F;
            let exact = opts.exact_match;
            match field {
                None => record_matches_query_parsed(rec, None, text, None, opts, None),
                Some(F::File) => filename_matches(&rec.filename_lower, text, exact),
                Some(F::Folder) => {
                    if exact {
                        rec.folder_name_lower == text
                    } else {
                        rec.folder_name_lower.contains(text)
                    }
                }
                Some(F::Path) => {
                    if exact {
                        rec.folder_key_lower == text
                    } else {
                        rec.folder_key_lower.contains(text)
                    }
                }
                Some(F::Tag) => {
                    rec.ordinary_tags
                        .iter()
                        .chain(rec.people_tags.iter())
                        .any(|(ck, _)| token_aware_matches(ck, text, exact))
                }
                Some(F::People) => rec
                    .people_tags
                    .iter()
                    .any(|(ck, _)| token_aware_matches(ck, text, exact)),
                Some(F::Caption) => caption_matches(&rec.caption_lower, text, exact),
                Some(F::Alt) => caption_matches(rec.alt_text_lower.as_deref().unwrap_or(""), text, exact),
                Some(F::Has) => text == "alt" && rec.alt_text_lower.is_some(),
                Some(F::Missing) => text == "alt" && rec.alt_text_lower.is_none(),
                Some(F::Type) => {
                    let q = text.trim_start_matches('.');
                    !q.is_empty() && rec.file_type_lower.contains(q)
                }
                Some(F::Date) => rec.date_lower.contains(text),
            }
        });
    }
    if let Some(tq) = tag_only_query {
        let check_tags = opts.tags_keywords || !opts.people;
        let check_people = opts.people || !opts.tags_keywords;
        let in_ord = check_tags
            && rec
                .ordinary_tags
                .iter()
                .any(|(ck, _)| token_aware_matches(ck, tq, opts.exact_match));
        let in_ppl = check_people
            && rec
                .people_tags
                .iter()
                .any(|(ck, _)| token_aware_matches(ck, tq, opts.exact_match));
        return in_ord || in_ppl;
    }
    if raw_query.is_empty() {
        return true;
    }
    if !opts.any_enabled() {
        return false;
    }
    if opts.file_name && filename_matches(&rec.filename_lower, raw_query, opts.exact_match) {
        return true;
    }
    if opts.folder_name {
        let m = if opts.exact_match {
            rec.folder_name_lower == raw_query
        } else {
            rec.folder_name_lower.contains(raw_query)
        };
        if m {
            return true;
        }
    }
    if opts.full_folder_path {
        let m = if opts.exact_match {
            rec.folder_key_lower == raw_query
        } else {
            rec.folder_key_lower.contains(raw_query)
        };
        if m {
            return true;
        }
    }
    if opts.file_type {
        let q = raw_query.trim_start_matches('.');
        if !q.is_empty() && rec.file_type_lower.contains(q) {
            return true;
        }
    }
    if opts.date_metadata && rec.date_lower.contains(raw_query) {
        return true;
    }
    if opts.captions && caption_matches(&rec.caption_lower, raw_query, opts.exact_match) {
        return true;
    }
    if opts.alt_text
        && caption_matches(rec.alt_text_lower.as_deref().unwrap_or(""), raw_query, opts.exact_match)
    {
        return true;
    }
    if opts.tags_keywords
        && rec
            .ordinary_tags
            .iter()
            .any(|(ck, _)| token_aware_matches(ck, raw_query, opts.exact_match))
    {
        return true;
    }
    if opts.people
        && rec
            .people_tags
            .iter()
            .any(|(ck, _)| token_aware_matches(ck, raw_query, opts.exact_match))
    {
        return true;
    }
    false
}

fn populate_subtree_counts(
    nodes: &[FolderNode],
    direct_by_canon: &HashMap<String, usize>,
    subtree_by_canon: &mut HashMap<String, usize>,
) -> usize {
    let mut sum = 0usize;
    for node in nodes {
        let ck = canonical_folder_key(&node.key);
        let direct = *direct_by_canon.get(&ck).unwrap_or(&0);
        let child_sum = populate_subtree_counts(&node.children, direct_by_canon, subtree_by_canon);
        let total = direct + child_sum;
        subtree_by_canon.insert(ck, total);
        sum += total;
    }
    sum
}

fn summarize_record_tags(records: &[&SearchPhotoRecord]) -> Vec<TagSummary> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let mut display: HashMap<&str, &str> = HashMap::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for rec in records {
        if rec.ordinary_tags.is_empty() && rec.people_tags.is_empty() {
            continue;
        }
        seen.clear();
        for (ck, disp) in &rec.ordinary_tags {
            if seen.insert(ck.as_str()) {
                *counts.entry(ck.as_str()).or_insert(0) += 1;
                display.entry(ck.as_str()).or_insert(disp.as_str());
            }
        }
        for (ck, disp) in &rec.people_tags {
            if seen.insert(ck.as_str()) {
                *counts.entry(ck.as_str()).or_insert(0) += 1;
                display.entry(ck.as_str()).or_insert(disp.as_str());
            }
        }
    }
    let mut out: Vec<TagSummary> = counts
        .into_iter()
        .map(|(ck, photo_count)| TagSummary {
            canonical_key: ck.to_string(),
            display_name: display.get(ck).copied().unwrap_or(ck).to_string(),
            photo_count,
            is_embedded_only: false,
        })
        .collect();
    out.sort_by(|a, b| {
        b.photo_count
            .cmp(&a.photo_count)
            .then_with(|| a.canonical_key.cmp(&b.canonical_key))
    });
    out
}

/// Executes a single coherent search pass producing filtered+sorted indices, folder search counts,
/// and search-scoped tag summaries in ONE linear pass over `req.snapshot` with zero locks held.
/// Returns `None` immediately if superseded by a newer `latest_epoch`.
pub fn execute_search(
    req: &SearchRequest,
    latest_epoch: Option<&AtomicU64>,
) -> Option<SearchResultBundle> {
    let t0 = Instant::now();
    let raw_query = req.search_query.trim().to_lowercase();
    let search_active = !raw_query.is_empty();
    let tag_only_query = raw_query
        .strip_prefix("tag:")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());
    let power_terms = crate::search_query::parse_power_query(&raw_query);
    let sel_canon = req.selected_folder_key.as_deref().map(canonical_folder_key);
    let sel_tag = req.selected_tag_key.as_deref();

    let records = &req.snapshot.records;
    let mut filtered_indices: Vec<usize> = Vec::new();
    let mut total_folder_matches = 0usize;
    let mut matched: HashSet<usize> = HashSet::new();
    let mut direct_by_canon: HashMap<String, usize> = HashMap::new();
    let mut tag_all_matches: Vec<&SearchPhotoRecord> = Vec::new();
    let mut tag_folder_matches: Vec<&SearchPhotoRecord> = Vec::new();

    for (idx, rec) in records.iter().enumerate() {
        if idx & 511 == 0 {
            if let Some(latest) = latest_epoch {
                if latest.load(Ordering::Relaxed) != req.epoch {
                    return None;
                }
            }
        }

        if let Some(mask) = &req.marks_mask {
            if !mask.get(rec.photo_idx).copied().unwrap_or(false) {
                continue;
            }
        }

        let in_selected_folder = sel_canon
            .as_deref()
            .map(|sc| canonical_key_in_view(&rec.canon_folder, sc, req.include_subfolders))
            .unwrap_or(true);

        if search_active {
            // Evaluate search query without folder filter so folder counts & tag summaries update coherently.
            let matches_query_no_tag = record_matches_query_parsed(
                rec,
                None,
                &raw_query,
                tag_only_query,
                req.search_options,
                power_terms.as_deref(),
            );
            if matches_query_no_tag {
                tag_all_matches.push(rec);
                if sel_canon.is_some() && in_selected_folder {
                    tag_folder_matches.push(rec);
                }
                let matches_tag = sel_tag.map(|t| record_has_tag(rec, t)).unwrap_or(true);
                if matches_tag {
                    total_folder_matches += 1;
                    matched.insert(rec.photo_idx);
                    *direct_by_canon.entry(rec.canon_folder.clone()).or_insert(0) += 1;
                    if in_selected_folder {
                        filtered_indices.push(rec.photo_idx);
                    }
                }
            }
        } else if in_selected_folder {
            let matches_tag = sel_tag.map(|t| record_has_tag(rec, t)).unwrap_or(true);
            if matches_tag {
                filtered_indices.push(rec.photo_idx);
            }
        }
    }

    if let Some(latest) = latest_epoch {
        if latest.load(Ordering::Relaxed) != req.epoch {
            return None;
        }
    }

    filtered_indices.sort_by(|&ia, &ib| {
        let a = &records[ia];
        let b = &records[ib];
        let ord = match req.sort_field {
            SortField::Name | SortField::Rating | SortField::TagsAlpha | SortField::TagsPopular => a.filename_lower.cmp(&b.filename_lower),
            SortField::Date => b.modified_secs.cmp(&a.modified_secs),
            SortField::Size => b.file_size.cmp(&a.file_size),
        };
        if req.sort_reverse {
            ord.reverse()
        } else {
            ord
        }
    });

    let folder_search_counts = if search_active {
        let mut subtree_by_canon = HashMap::new();
        populate_subtree_counts(&req.tree_roots, &direct_by_canon, &mut subtree_by_canon);
        Some(FolderSearchCounts {
            total_matches: total_folder_matches,
            direct_by_canon,
            subtree_by_canon,
            matched,
        })
    } else {
        None
    };

    let search_tag_summaries = if search_active {
        let slice = if !tag_folder_matches.is_empty() {
            &tag_folder_matches[..]
        } else {
            &tag_all_matches[..]
        };
        Some(summarize_record_tags(slice))
    } else {
        None
    };

    let completed_at = Instant::now();
    Some(SearchResultBundle {
        epoch: req.epoch,
        filtered_indices,
        folder_search_counts,
        search_tag_summaries,
        photos_examined: records.len(),
        filter_ms: t0.elapsed().as_secs_f64() * 1000.0,
        completed_at,
        locks_held: false,
    })
}

/// Dedicated single-flight off-UI-thread search worker with instant epoch superseding so large
/// 91,000+ photo libraries never block UI frames during typing or Search Options toggles.
pub struct AsyncSearchWorker {
    latest_epoch: Arc<AtomicU64>,
    slot: Arc<(Mutex<(Option<SearchRequest>, bool)>, Condvar)>,
    res_rx: Receiver<SearchResultBundle>,
    worker: Option<JoinHandle<()>>,
}

impl AsyncSearchWorker {
    pub fn new(repaint_ctx: Option<egui::Context>) -> Self {
        let latest_epoch = Arc::new(AtomicU64::new(0));
        let slot: Arc<(Mutex<(Option<SearchRequest>, bool)>, Condvar)> =
            Arc::new((Mutex::new((None, false)), Condvar::new()));
        let (res_tx, res_rx) = mpsc::channel::<SearchResultBundle>();

        let ep = Arc::clone(&latest_epoch);
        let sl = Arc::clone(&slot);
        let worker = thread::spawn(move || loop {
            let req = {
                let (lock, cvar) = &*sl;
                let mut guard = match lock.lock() {
                    Ok(g) => g,
                    Err(_) => return,
                };
                loop {
                    if guard.1 {
                        return;
                    }
                    if let Some(r) = guard.0.take() {
                        break r;
                    }
                    guard = match cvar.wait(guard) {
                        Ok(g) => g,
                        Err(_) => return,
                    };
                }
            };
            if let Some(bundle) = execute_search(&req, Some(&ep)) {
                if res_tx.send(bundle).is_err() {
                    return;
                }
                if let Some(ctx) = &repaint_ctx {
                    ctx.request_repaint();
                }
            }
        });

        Self {
            latest_epoch,
            slot,
            res_rx,
            worker: Some(worker),
        }
    }

    /// Submits a search request, immediately superseding any older queued or running search.
    pub fn submit(&self, mut req: SearchRequest) -> u64 {
        let epoch = self.latest_epoch.fetch_add(1, Ordering::Relaxed) + 1;
        req.epoch = epoch;
        let (lock, cvar) = &*self.slot;
        if let Ok(mut guard) = lock.lock() {
            guard.0 = Some(req);
            cvar.notify_one();
        }
        epoch
    }

    #[allow(dead_code)]
    pub fn current_epoch(&self) -> u64 {
        self.latest_epoch.load(Ordering::Relaxed)
    }

    /// Drains results and returns ONLY the newest non-stale `SearchResultBundle` matching `latest_epoch`.
    pub fn poll_latest(&self) -> Option<SearchResultBundle> {
        let cur = self.latest_epoch.load(Ordering::Relaxed);
        let mut newest: Option<SearchResultBundle> = None;
        while let Ok(res) = self.res_rx.try_recv() {
            if res.epoch == cur {
                newest = Some(res);
            }
        }
        newest
    }
}

impl Drop for AsyncSearchWorker {
    fn drop(&mut self) {
        self.latest_epoch.fetch_add(1, Ordering::Relaxed);
        let (lock, cvar) = &*self.slot;
        if let Ok(mut guard) = lock.lock() {
            guard.0 = None;
            guard.1 = true;
            cvar.notify_all();
        }
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{build_folder_tree, normalize_folder_key, PhotoSource, WatchMode, WatchedFolder};
    use crate::tags::SIDECAR_FILENAME;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    fn make_photo(folder: &str, fname: &str, fmt: &str, mtime: i64) -> PhotoItem {
        let p = PathBuf::from(folder).join(fname);
        PhotoItem {
            key: p.to_string_lossy().to_string(),
            source: PhotoSource::Disk(p),
            filename: fname.to_string(),
            folder_key: normalize_folder_key(std::path::Path::new(folder)),
            // Split on both separators so Windows-style fixture paths work on macOS/Linux too.
            folder_name: folder
                .trim_end_matches(['\\', '/'])
                .rsplit(['\\', '/'])
                .next()
                .filter(|n| !n.is_empty())
                .unwrap_or(folder)
                .to_string(),
            file_size: 4096,
            modified_secs: mtime,
            format_label: fmt.to_string(),
            dimensions: Some((1600, 1200)),
        }
    }

    #[test]
    fn search_engine_matches_every_field_independently_and_excludes_disabled_fields() {
        let p1 = make_photo(r"D:\Archive2024\Niagara", "Sunset_Falls.jpg", "JPG", 1_718_452_800);
        let p2 = make_photo(r"D:\Archive2024\Backyard", "Garden_Shot.png", "PNG", 1_686_830_400);
        let photos = vec![p1.clone(), p2.clone()];
        let canons: Vec<String> = photos.iter().map(|p| canonical_folder_key(&p.folder_key)).collect();
        let watched = vec![WatchedFolder {
            path: PathBuf::from(r"D:\Archive2024"),
            mode: WatchMode::ScanAlways,
            excluded: Vec::new(),
            hidden: false,
        }];
        let roots = build_folder_tree(&watched, &photos, false);

        let mut store = TagStore::new(false);
        store.add_tags_to_photos(&[&p1], &["Waterfall".to_string()]);
        store.set_imported_people_batch(vec![(
            p2.key.clone(),
            vec!["Aunt Clara".to_string()],
            vec!["picasa-ini-contacts2".to_string()],
        )]);
        let mut dates = HashMap::new();
        dates.insert(p1.key.clone(), Some("2021-08-14 17:30".to_string()));

        let snap = Arc::new(SearchIndexSnapshot::build(
            &photos,
            &canons,
            &store,
            Some(&dates),
            1,
            store.generation,
        ));

        let run = |q: &str, opts: SearchOptions| {
            let req = SearchRequest {
                epoch: 1,
                snapshot: Arc::clone(&snap),
                tree_roots: roots.clone(),
                selected_folder_key: None,
                include_subfolders: true,
                selected_tag_key: None,
                search_query: q.to_string(),
                search_options: opts,
                sort_field: SortField::Name,
                sort_reverse: false,
                marks_mask: None,
                submitted_at: Instant::now(),
            };
            execute_search(&req, None).unwrap()
        };

        // Default matches folder name ("Niagara") and updates folder counts & All Photos coherently.
        let def_res = run("niagara", SearchOptions::default());
        assert_eq!(def_res.filtered_indices, vec![0]);
        assert_eq!(def_res.folder_search_counts.as_ref().unwrap().total_matches, 1);
        assert_eq!(def_res.search_tag_summaries.as_ref().unwrap().len(), 1);
        assert!(!def_res.locks_held);

        // Disabling Folder Name + Full Folder Path excludes "niagara" completely across results, folder counts, and tags!
        let mut no_folder = SearchOptions::default();
        no_folder.folder_name = false;
        no_folder.full_folder_path = false;
        let nf_res = run("niagara", no_folder);
        assert!(nf_res.filtered_indices.is_empty());
        assert_eq!(nf_res.folder_search_counts.as_ref().unwrap().total_matches, 0);
        assert!(nf_res.search_tag_summaries.as_ref().unwrap().is_empty());

        // Disabling File Name excludes filename-only match "Sunset_Falls"
        let mut no_name = SearchOptions::default();
        no_name.file_name = false;
        assert!(run("Sunset_Falls", no_name).filtered_indices.is_empty());

        // Disabling Tags excludes ordinary keyword "Waterfall"
        let mut no_tags = SearchOptions::default();
        no_tags.tags_keywords = false;
        assert!(run("Waterfall", no_tags).filtered_indices.is_empty());
        assert_eq!(run("Clara", no_tags).filtered_indices, vec![1]);

        // Disabling People excludes person-only tag "Aunt Clara"
        let mut no_people = SearchOptions::default();
        no_people.people = false;
        assert!(run("Clara", no_people).filtered_indices.is_empty());
        assert_eq!(run("Waterfall", no_people).filtered_indices, vec![0]);

        // File type only & Date metadata only
        let mut ft_only = SearchOptions::none();
        ft_only.file_type = true;
        assert_eq!(run(".png", ft_only).filtered_indices, vec![1]);
        assert!(run("Sunset", ft_only).filtered_indices.is_empty());

        let mut dt_only = SearchOptions::none();
        dt_only.date_metadata = true;
        assert_eq!(run("2021-08", dt_only).filtered_indices, vec![0]);
        assert_eq!(run("2023-06", dt_only).filtered_indices, vec![1]);
        assert!(run("Niagara", dt_only).filtered_indices.is_empty());
    }

    #[test]
    fn search_finds_captions_case_insensitively_and_respects_the_captions_option() {
        let dir = std::env::temp_dir().join(format!("piccraft_caption_search_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let folder = dir.to_string_lossy().to_string();
        let p1 = make_photo(&folder, "IMG_001.jpg", "JPG", 1_718_452_800);
        let p2 = make_photo(&folder, "IMG_002.jpg", "JPG", 1_686_830_400);
        let photos = vec![p1.clone(), p2.clone()];
        let canons: Vec<String> = photos.iter().map(|p| canonical_folder_key(&p.folder_key)).collect();
        let mut store = TagStore::new(true);
        assert!(store.set_caption(&p1, "Grandma at the Lake"));
        let before = store.generation;

        let snap = SearchIndexSnapshot::build(&photos, &canons, &store, None, 1, before);
        let hits = |q: &str, opts: SearchOptions, snap: &SearchIndexSnapshot| -> Vec<usize> {
            snap.records
                .iter()
                .filter(|r| record_matches_query(r, None, q, None, opts))
                .map(|r| r.photo_idx)
                .collect()
        };
        let mut only = SearchOptions::none();
        only.captions = true;
        assert_eq!(hits("grandma", only, &snap), vec![0]);
        assert_eq!(hits("at the lake", only, &snap), vec![0]);
        assert!(hits("grandpa", only, &snap).is_empty());
        assert!(hits("grandma", SearchOptions { captions: false, ..SearchOptions::default() }, &snap).is_empty());
        assert_eq!(hits("grandma", SearchOptions::default(), &snap), vec![0], "on by default");

        // Editing a caption must bump the generation so the cached snapshot is rebuilt.
        assert!(store.set_caption(&p2, "Sunset over the lake"));
        assert_ne!(store.generation, before);
        let snap2 = SearchIndexSnapshot::build(&photos, &canons, &store, None, 2, store.generation);
        assert_eq!(hits("lake", only, &snap2), vec![0, 1]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn search_finds_alt_text_only_when_explicit_and_supports_presence_filters() {
        let dir = std::env::temp_dir().join(format!("piccraft_alt_search_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let folder = dir.to_string_lossy().to_string();
        let p1 = make_photo(&folder, "IMG_001.jpg", "JPG", 1_718_452_800);
        let p2 = make_photo(&folder, "IMG_002.jpg", "JPG", 1_686_830_400);
        let p3 = make_photo(&folder, "IMG_003.jpg", "JPG", 1_686_830_401);
        let photos = vec![p1.clone(), p2.clone(), p3.clone()];
        let canons: Vec<String> = photos.iter().map(|p| canonical_folder_key(&p.folder_key)).collect();
        let mut store = TagStore::new(true);
        assert!(store.set_alt_text(&p1, "A red motorcycle beside a lake"));
        assert!(store.set_alt_text(&p2, "A blue car in a garage"));
        assert!(!store.set_alt_text(&p3, "   "));
        let snap = SearchIndexSnapshot::build(&photos, &canons, &store, None, 1, store.generation);
        let opts = SearchOptions::default();
        let hits = |query: &str| {
            snap.records
                .iter()
                .filter(|r| record_matches_query(r, None, query, None, opts))
                .map(|r| r.photo_idx)
                .collect::<Vec<_>>()
        };

        assert!(hits("motorcycle").is_empty(), "ordinary search must exclude alt text");
        assert_eq!(hits("alt:moto"), vec![0]);
        assert_eq!(hits("alt:\"red motorcycle\""), vec![0]);
        assert_eq!(hits("alt:red alt:motorcycle"), vec![0]);
        assert_eq!(hits("has:alt"), vec![0, 1]);
        assert_eq!(hits("missing:alt"), vec![2]);
        assert_eq!(hits("alt:blue tag:missing"), Vec::<usize>::new());
        assert_eq!(hits("alt:garage"), vec![1]);

        let mut exact = SearchOptions::default();
        exact.exact_match = true;
        assert!(record_matches_query(&snap.records[0], None, "alt:moto", None, exact) == false);
        assert!(record_matches_query(
            &snap.records[0],
            None,
            "alt:\"a red motorcycle beside a lake\"",
            None,
            exact
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rebuilt_snapshot_includes_tags_added_after_the_previous_snapshot() {
        let folder = "/snapshot-tags";
        let photo = make_photo(folder, "photo.jpg", "JPG", 1_718_452_800);
        let photos = vec![photo.clone()];
        let canons = vec![canonical_folder_key(folder)];
        let mut store = TagStore::new(false);
        let first = SearchIndexSnapshot::build(&photos, &canons, &store, None, 1, store.generation);
        assert!(!record_matches_query(
            &first.records[0],
            None,
            "sunrise",
            None,
            SearchOptions::default(),
        ));

        store.add_tags_to_photos(&[&photo], &["sunrise".to_string()]);
        let rebuilt =
            SearchIndexSnapshot::build(&photos, &canons, &store, None, 1, store.generation);
        assert!(record_matches_query(
            &rebuilt.records[0],
            None,
            "sunrise",
            None,
            SearchOptions::default(),
        ));
    }

    /// Reproducible native benchmark. Run with:
    /// `PICCRAFT_ALT_BENCH_ROOT=D:\Pictures\2023 cargo test --release alt_text_snapshot_benchmark -- --ignored --nocapture`
    ///
    /// `PICCRAFT_ALT_BENCH_SIZES` may limit the run, for example `100000,500000`. Synthetic
    /// sidecars are written only below the system temporary directory and are removed afterward.
    #[test]
    #[ignore = "long-running native benchmark"]
    fn alt_text_snapshot_benchmark() {
        let root = std::env::var_os("PICCRAFT_ALT_BENCH_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"D:\Pictures\2023"));
        let distribution = collect_benchmark_alt_texts(&root);
        assert!(!distribution.is_empty(), "no alt text found below {}", root.display());
        let sizes = std::env::var("PICCRAFT_ALT_BENCH_SIZES")
            .ok()
            .map(|raw| raw.split(',').filter_map(|v| v.trim().parse().ok()).collect::<Vec<usize>>())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| vec![100_000, 500_000, 1_000_000]);
        let coverages = std::env::var("PICCRAFT_ALT_BENCH_COVERAGES")
            .ok()
            .map(|raw| raw.split(',').filter_map(|v| v.trim().parse().ok()).collect::<Vec<usize>>())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| vec![0, 10, 25, 50, 100]);
        println!("alt_text_samples={}", distribution.len());
        println!("photos,coverage,seed_ms,build_ms,rebuild_ms,ordinary_ms,alt_common_ms,alt_rare_ms,alt_none_ms,working_set_mib,coexist_delta_mib");

        for size in sizes {
            for &coverage in &coverages {
                let dir = std::env::temp_dir().join(format!(
                    "piccraft_alt_benchmark_{}_{}_{}",
                    std::process::id(), size, coverage
                ));
                let _ = fs::remove_dir_all(&dir);
                fs::create_dir_all(&dir).unwrap();
                let folder = dir.to_string_lossy().to_string();
                let count_with_alt = size * coverage / 100;
                let mut seeded_entries = Vec::with_capacity(count_with_alt);
                for i in 0..count_with_alt {
                    seeded_entries.push((
                        format!("photo{i:07}.jpg"),
                        distribution[i % distribution.len()].clone(),
                    ));
                }

                let photos: Vec<PhotoItem> = (0..size)
                    .map(|i| make_photo(&folder, &format!("photo{i:07}.jpg"), "JPG", i as i64))
                    .collect();
                let canons: Vec<String> = photos
                    .iter()
                    .map(|p| canonical_folder_key(&p.folder_key))
                    .collect();
                let mut store = crate::tags::TagStore::new(false);
                let started = Instant::now();
                store.seed_alt_text_for_benchmark(&dir, seeded_entries);
                let seed_ms = started.elapsed().as_secs_f64() * 1000.0;
                let before_build = working_set_bytes();
                let started = Instant::now();
                let first = Arc::new(SearchIndexSnapshot::build(
                    &photos, &canons, &store, None, 1, store.generation,
                ));
                let build_ms = started.elapsed().as_secs_f64() * 1000.0;
                let started = Instant::now();
                let second = Arc::new(SearchIndexSnapshot::build(
                    &photos, &canons, &store, None, 2, store.generation,
                ));
                let rebuild_ms = started.elapsed().as_secs_f64() * 1000.0;
                let after_build = working_set_bytes();
                let coexist_delta_mib = memory_delta_mib(before_build, after_build);
                let options = SearchOptions::default();
                let ordinary_ms = benchmark_snapshot_search(&first, "photo", options, 3);
                let common_ms = benchmark_snapshot_search(&first, "alt:white", options, 3);
                let rare_ms = benchmark_snapshot_search(&first, "alt:ontario", options, 3);
                let none_ms = benchmark_snapshot_search(&first, "alt:__no_such_term__", options, 3);
                let working_set_mib = working_set_bytes()
                    .map(|b| b as f64 / (1024.0 * 1024.0))
                    .unwrap_or(-1.0);
                println!(
                    "{size},{coverage},{seed_ms:.1},{build_ms:.1},{rebuild_ms:.1},{ordinary_ms:.1},{common_ms:.1},{rare_ms:.1},{none_ms:.1},{working_set_mib:.1},{coexist_delta_mib:.1}"
                );
                drop(second);
                drop(first);
                drop(store);
                drop(photos);
                drop(canons);
                let _ = fs::remove_dir_all(&dir);
            }
        }
    }

    fn collect_benchmark_alt_texts(root: &Path) -> Vec<String> {
        let mut values = Vec::new();
        for entry in walkdir::WalkDir::new(root).into_iter().filter_map(Result::ok) {
            if !entry.file_type().is_file()
                || entry.file_name().to_string_lossy() != SIDECAR_FILENAME
            {
                continue;
            }
            let Ok(raw) = fs::read_to_string(entry.path()) else { continue };
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
            let Some(photos) = value.get("photos").and_then(serde_json::Value::as_object) else {
                continue;
            };
            for photo in photos.values() {
                if let Some(text) = photo.get("alt_text").and_then(serde_json::Value::as_str) {
                    let text = text.trim().to_lowercase();
                    if !text.is_empty() {
                        values.push(text);
                    }
                }
            }
        }
        values
    }

    fn benchmark_snapshot_search(
        snapshot: &SearchIndexSnapshot,
        query: &str,
        options: SearchOptions,
        repetitions: usize,
    ) -> f64 {
        let power_terms = crate::search_query::parse_power_query(query);
        let started = Instant::now();
        let mut hits = 0usize;
        for _ in 0..repetitions {
            hits = snapshot
                .records
                .iter()
                .filter(|record| {
                    record_matches_query_parsed(
                        record,
                        None,
                        query,
                        None,
                        options,
                        power_terms.as_deref(),
                    )
                })
                .count();
        }
        std::hint::black_box(hits);
        started.elapsed().as_secs_f64() * 1000.0 / repetitions as f64
    }

    #[cfg(windows)]
    fn working_set_bytes() -> Option<usize> {
        #[repr(C)]
        struct Counters {
            cb: u32,
            page_fault_count: u32,
            peak_working_set_size: usize,
            working_set_size: usize,
            quota_peak_paged_pool_usage: usize,
            quota_paged_pool_usage: usize,
            quota_peak_non_paged_pool_usage: usize,
            quota_non_paged_pool_usage: usize,
            pagefile_usage: usize,
            peak_pagefile_usage: usize,
        }
        unsafe extern "system" {
            fn GetCurrentProcess() -> *mut std::ffi::c_void;
            fn GetProcessMemoryInfo(
                process: *mut std::ffi::c_void,
                counters: *mut Counters,
                size: u32,
            ) -> i32;
        }
        let mut counters = Counters {
            cb: std::mem::size_of::<Counters>() as u32,
            page_fault_count: 0,
            peak_working_set_size: 0,
            working_set_size: 0,
            quota_peak_paged_pool_usage: 0,
            quota_paged_pool_usage: 0,
            quota_peak_non_paged_pool_usage: 0,
            quota_non_paged_pool_usage: 0,
            pagefile_usage: 0,
            peak_pagefile_usage: 0,
        };
        let ok = unsafe {
            GetProcessMemoryInfo(
                GetCurrentProcess(),
                &mut counters,
                std::mem::size_of::<Counters>() as u32,
            )
        };
        (ok != 0).then_some(counters.working_set_size)
    }

    #[cfg(not(windows))]
    fn working_set_bytes() -> Option<usize> {
        None
    }

    fn memory_delta_mib(before: Option<usize>, after: Option<usize>) -> f64 {
        match (before, after) {
            (Some(before), Some(after)) => (after as f64 - before as f64) / (1024.0 * 1024.0),
            _ => -1.0,
        }
    }

    #[test]
    fn power_search_prefixes_limit_each_term_to_one_field_and_combine_with_and() {
        let dir = std::env::temp_dir().join(format!("piccraft_power_search_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sunset = dir.join("Trip").to_string_lossy().to_string();
        let garden = dir.join("Home").to_string_lossy().to_string();
        std::fs::create_dir_all(&sunset).unwrap();
        std::fs::create_dir_all(&garden).unwrap();
        let p1 = make_photo(&sunset, "Sunset_Golden.jpg", "JPG", 1_718_452_800);
        let p2 = make_photo(&garden, "Garden_Shot.png", "PNG", 1_686_830_400);
        let photos = vec![p1.clone(), p2.clone()];
        let canons: Vec<String> = photos.iter().map(|p| canonical_folder_key(&p.folder_key)).collect();
        let mut store = TagStore::new(true);
        store.add_tags_to_photos(&[&p1], &["Waterfall".to_string()]);
        assert!(store.set_caption(&p1, "The Golden Gate Bridge"));
        assert!(store.set_caption(&p2, "Roses"));
        store.set_imported_people_batch(vec![(
            p2.key.clone(),
            vec!["Aunt Clara".to_string()],
            vec!["picasa-ini-contacts2".to_string()],
        )]);
        let mut dates = HashMap::new();
        dates.insert(p1.key.clone(), Some("2021-08-14 17:30".to_string()));
        let snap = SearchIndexSnapshot::build(&photos, &canons, &store, Some(&dates), 1, store.generation);
        let def = SearchOptions::default();
        let run = |q: &str| -> Vec<usize> {
            let q = q.to_lowercase();
            snap.records
                .iter()
                .filter(|r| record_matches_query(r, None, &q, None, def))
                .map(|r| r.photo_idx)
                .collect()
        };
        // Each prefix searches only its own field.
        assert_eq!(run("file:sunset"), vec![0]);
        assert!(run("file:trip").is_empty(), "file: must not match the folder name");
        assert_eq!(run("folder:trip"), vec![0]);
        assert_eq!(run("path:home"), vec![1]);
        assert_eq!(run("tag:waterfall type:jpg"), vec![0]);
        assert!(run("tag:sunset type:jpg").is_empty(), "tag: must not match the file name");
        assert_eq!(run("people:clara"), vec![1]);
        assert!(run("people:waterfall").is_empty());
        assert_eq!(run("caption:bridge"), vec![0]);
        assert_eq!(run("caption:\"golden gate\""), vec![0]);
        assert!(run("caption:sunset").is_empty(), "caption: must not match the file name");
        assert_eq!(run("type:png"), vec![1]);
        assert_eq!(run("date:2021-08"), vec![0]);
        // Words combine with AND, and plain words use the normal search options.
        assert_eq!(run("tag:waterfall caption:bridge"), vec![0]);
        assert!(run("tag:waterfall caption:roses").is_empty());
        assert_eq!(run("golden type:jpg"), vec![0]);
        assert!(run("golden type:png").is_empty());
        // A half-typed prefix does not blank the results.
        assert_eq!(run("type:jpg caption:"), vec![0]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn search_options_scope_label_never_says_default_when_customized_and_resets_cleanly() {
        let def = SearchOptions::default();
        assert_eq!(def.compact_scope_label(), "Default (6)");

        // Flipping ANY single option must immediately stop saying "Default"!
        let variants = [
            SearchOptions { file_name: false, ..def },
            SearchOptions { folder_name: false, ..def },
            SearchOptions { full_folder_path: false, ..def },
            SearchOptions { tags_keywords: false, ..def },
            SearchOptions { people: false, ..def },
            SearchOptions { captions: false, ..def },
            SearchOptions { file_type: true, ..def },
            SearchOptions { date_metadata: true, ..def },
            SearchOptions::all(),
            SearchOptions::none(),
        ];
        for v in variants {
            let lbl = v.compact_scope_label();
            assert!(
                !lbl.contains("Default"),
                "customized SearchOptions {:?} must NOT display 'Default' (got '{}')",
                v,
                lbl
            );
        }
        let mut people_only = SearchOptions::none();
        people_only.people = true;
        assert_eq!(people_only.compact_scope_label(), "People");

        // Reset to default restores exact default scope & label.
        let reset = SearchOptions::default();
        assert_eq!(reset.compact_scope_label(), "Default (6)");
    }

    #[test]
    fn async_search_supersedes_stale_queries_without_blank_grids_or_locks() {
        let photos: Vec<PhotoItem> = (0..10_000)
            .map(|i| {
                let folder = if i % 50 == 0 {
                    r"D:\Photos\Niagara"
                } else {
                    r"D:\Photos\Other"
                };
                make_photo(folder, &format!("img_{:05}.jpg", i), "JPG", 1_718_452_800)
            })
            .collect();
        let canons: Vec<String> = photos.iter().map(|p| canonical_folder_key(&p.folder_key)).collect();
        let store = TagStore::new(false);
        let snap = Arc::new(SearchIndexSnapshot::build(&photos, &canons, &store, None, 1, 0));

        let worker = AsyncSearchWorker::new(None);
        let mk_req = |q: &str, opts: SearchOptions| SearchRequest {
            epoch: 0,
            snapshot: Arc::clone(&snap),
            tree_roots: Vec::new(),
            selected_folder_key: None,
            include_subfolders: true,
            selected_tag_key: None,
            search_query: q.to_string(),
            search_options: opts,
            sort_field: SortField::Name,
            sort_reverse: false,
            marks_mask: None,
            submitted_at: Instant::now(),
        };

        // Rapid burst of superseded queries -> only the final epoch should be accepted!
        let _ep1 = worker.submit(mk_req("img_", SearchOptions::default()));
        let _ep2 = worker.submit(mk_req("other", SearchOptions::default()));
        let mut no_folder = SearchOptions::default();
        no_folder.folder_name = false;
        no_folder.full_folder_path = false;
        let final_ep = worker.submit(mk_req("niagara", no_folder));

        let deadline = Instant::now() + Duration::from_secs(3);
        let mut got = None;
        while Instant::now() < deadline {
            if let Some(bundle) = worker.poll_latest() {
                got = Some(bundle);
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        let bundle = got.expect("async search worker must deliver newest non-stale result promptly");
        assert_eq!(bundle.epoch, final_ep);
        assert!(bundle.filtered_indices.is_empty());
        assert_eq!(bundle.photos_examined, 10_000);
        assert!(!bundle.locks_held);
        assert!(bundle.filter_ms < 250.0);
    }

    #[test]
    fn token_boundary_matching_prevents_partial_name_false_positives_while_preserving_file_and_folder_substrings() {
        // 1. Direct unit checks on `token_aware_matches`
        assert!(token_aware_matches("andy", "andy", false));
        assert!(token_aware_matches("andy smith", "andy", false));
        assert!(token_aware_matches("mary-andy", "andy", false));
        assert!(token_aware_matches("andy_01", "andy", false));
        assert!(!token_aware_matches("randy", "andy", false));
        assert!(!token_aware_matches("sandy", "andy", false));
        assert!(!token_aware_matches("brandy", "andy", false));

        assert!(token_aware_matches("ann", "ann", false));
        assert!(token_aware_matches("mary-ann", "ann", false));
        assert!(token_aware_matches("aunt_ann", "ann", false));
        assert!(token_aware_matches("ann, bob", "ann", false));
        assert!(!token_aware_matches("joanne", "ann", false));
        assert!(!token_aware_matches("anne", "ann", false));
        assert!(!token_aware_matches("hannah", "ann", false));

        assert!(token_aware_matches("peter beens", "peter beens", false));
        assert!(token_aware_matches("peter beens", "peter", false));
        assert!(!token_aware_matches("peter", "peter beens", false));
        assert!(!token_aware_matches("peter beens", "peter", true));
        assert!(token_aware_matches("peter beens", "peter beens", true));

        // 2. End-to-end search engine checks across people, tags, filenames, and folders
        let p_andy = make_photo(r"D:\Photos\Family", "IMG_0001.JPG", "JPG", 1_718_452_800);
        let p_randy = make_photo(r"D:\Photos\Family", "IMG_0002.JPG", "JPG", 1_718_452_800);
        let p_joanne = make_photo(r"D:\Photos\Family", "IMG_0003.JPG", "JPG", 1_718_452_800);
        let p_mary_ann = make_photo(r"D:\Photos\Family", "IMG_0004.JPG", "JPG", 1_718_452_800);
        let p_peter = make_photo(r"D:\Photos\Trips", "Randy_Portrait.jpg", "JPG", 1_718_452_800);
        let p_brand = make_photo(r"D:\Photos\Brandenburg", "IMG_0006.JPG", "JPG", 1_718_452_800);
        let photos = vec![
            p_andy.clone(),
            p_randy.clone(),
            p_joanne.clone(),
            p_mary_ann.clone(),
            p_peter.clone(),
            p_brand.clone(),
        ];
        let canons: Vec<String> = photos
            .iter()
            .map(|p| canonical_folder_key(&p.folder_key))
            .collect();

        let mut store = TagStore::new(false);
        store.set_imported_people_batch(vec![
            (p_andy.key.clone(), vec!["Andy".into()], vec!["xmp-mwg-rs".into()]),
            (p_randy.key.clone(), vec!["Randy".into()], vec!["xmp-mwg-rs".into()]),
            (p_joanne.key.clone(), vec!["Joanne".into()], vec!["xmp-mwg-rs".into()]),
            (p_mary_ann.key.clone(), vec!["Mary-Ann".into()], vec!["xmp-mwg-rs".into()]),
            (p_peter.key.clone(), vec!["Peter Beens".into()], vec!["picasa-ini-contacts2".into()]),
        ]);
        store.add_tags_to_photos(&[&p_peter], &["Niagara_Falls".into()]);

        let snap = Arc::new(SearchIndexSnapshot::build(
            &photos,
            &canons,
            &store,
            None,
            1,
            store.generation,
        ));
        let run = |q: &str, opts: SearchOptions| {
            execute_search(
                &SearchRequest {
                    epoch: 1,
                    snapshot: Arc::clone(&snap),
                    tree_roots: Vec::new(),
                    selected_folder_key: None,
                    include_subfolders: true,
                    selected_tag_key: None,
                    search_query: q.to_string(),
                    search_options: opts,
                    sort_field: SortField::Name,
                    sort_reverse: false,
                    marks_mask: None,
                    submitted_at: Instant::now(),
                },
                None,
            )
            .unwrap()
            .filtered_indices
        };

        // People/Tags search: `Andy` matches ONLY Andy (index 0), NOT Randy (index 1)!
        let mut people_tags = SearchOptions::none();
        people_tags.people = true;
        people_tags.tags_keywords = true;
        assert_eq!(run("Andy", people_tags), vec![0]);
        assert_eq!(run("ANDY", people_tags), vec![0]);

        // `Ann` matches Mary-Ann (hyphen boundary, index 3), NOT Joanne (index 2)!
        assert_eq!(run("Ann", people_tags), vec![3]);
        assert_eq!(run("Mary-Ann", people_tags), vec![3]);
        assert_eq!(run("Mary Ann", people_tags), vec![3]);

        // Complete person phrase & underscore-separated tag word match cleanly
        assert_eq!(run("Peter Beens", people_tags), vec![4]);
        assert_eq!(run("Niagara", people_tags), vec![4]);
        assert_eq!(run("Niagara Falls", people_tags), vec![4]);

        // Normal substring behavior preserved for File Name and Folder Name by default:
        // "Rand" matches filename "Randy_Portrait.jpg" (index 4) AND folder "Brandenburg" (index 5)!
        let mut fn_dir = SearchOptions::none();
        fn_dir.file_name = true;
        fn_dir.folder_name = true;
        let mut sub_hits = run("Rand", fn_dir);
        sub_hits.sort();
        assert_eq!(sub_hits, vec![4, 5]);

        // Explicit Exact Match disables substring matching on File Name & Folder Name too!
        let mut exact_fn_dir = fn_dir;
        exact_fn_dir.exact_match = true;
        assert!(run("Rand", exact_fn_dir).is_empty());
        assert_eq!(run("Brandenburg", exact_fn_dir), vec![5]);
        assert_eq!(run("Randy_Portrait", exact_fn_dir), vec![4]);
    }
}
