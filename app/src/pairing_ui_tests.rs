//! Drives the real window code with pretend clicks, so pairing is checked from the checkbox all
//! the way to the thumbnails that are painted.
use super::*;
use egui::{Event, PointerButton, Pos2, RawInput, Rect, Shape, Vec2};

const FOLDER: &str = r"D:\Pictures\2025\202506\2025-06 Wolf Sanctuary";

/// Each window starts every worker thread, so only one is open at a time.
static ONE_WINDOW: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Window {
    ctx: egui::Context,
    app: PicCraftApp,
    time: f64,
    texts: Vec<(String, Rect)>,
    _turn: std::sync::MutexGuard<'static, ()>,
}

fn photo(name: &str) -> PhotoItem {
    let path = Path::new(FOLDER).join(name);
    PhotoItem {
        key: path.to_string_lossy().into_owned(),
        source: PhotoSource::Disk(path),
        filename: name.into(),
        folder_key: FOLDER.into(),
        folder_name: "2025-06 Wolf Sanctuary".into(),
        file_size: 1,
        modified_secs: 1,
        format_label: String::new(),
        dimensions: None,
    }
}

fn collect(shape: &Shape, out: &mut Vec<(String, Rect)>) {
    match shape {
        Shape::Text(t) => out.push((t.galley.text().to_owned(), t.visual_bounding_rect())),
        Shape::Vec(list) => list.iter().for_each(|s| collect(s, out)),
        _ => {}
    }
}

impl Window {
    fn new(names: &[&str], filler: usize) -> Self {
        let turn = ONE_WINDOW.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = egui::Context::default();
        // Screenshot mode never reads or writes the person's settings.
        let shot = ScreenshotConfig {
            output_path: PathBuf::new(),
            target_frames: usize::MAX as _,
            open_tags_demo: false,
        };
        let mut app = PicCraftApp::with_context(&ctx, Some(shot), false);
        app.tag_store = TagStore::new(false);
        app.photos = names.iter().map(|n| photo(n)).collect();
        app.photos.extend((0..filler).map(|i| {
            let mut p = photo(&format!("other_{i}.jpg"));
            p.folder_key = r"D:\Pictures\Other".into();
            p.key = format!(r"D:\Pictures\Other\other_{i}.jpg");
            p.source = PhotoSource::Disk(p.key.clone().into());
            p
        }));
        app.refresh_photo_canon_cache();
        app.photos_generation += 1;
        app.rebuild_tree_structures();
        app.update_selected_folder(Some(FOLDER.into()));
        let mut window = Self { ctx, app, time: 0.0, texts: Vec::new(), _turn: turn };
        for _ in 0..4 { window.frame(vec![]); }
        window
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1800.0, 1000.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let out = self.ctx.run(input, |ctx| app.update_window(ctx, Instant::now()));
        self.texts.clear();
        for s in &out.shapes { collect(&s.shape, &mut self.texts); }
    }

    fn click(&mut self, label: &str) {
        self.click_with(label, PointerButton::Primary);
    }

    fn click_with(&mut self, label: &str, button: PointerButton) {
        let pos = self.texts.iter().find(|(t, _)| t == label)
            .unwrap_or_else(|| panic!("{label} is not on screen: {:?}", self.texts)).1.center();
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos, button, pressed, modifiers: Default::default(),
            }]);
        }
    }

    /// File names painted under thumbnails, and the number of J+RAW badges.
    fn grid(&self) -> (Vec<String>, usize) {
        let names = self.app.photos.iter().map(|p| p.filename.clone())
            .filter(|n| self.texts.iter().any(|(t, _)| t == n)).collect();
        (names, self.texts.iter().filter(|(t, _)| t == "J+RAW").count())
    }
}

const NAMES: [&str; 4] = [
    "Zf_6771 20250603.JPG", "Zf_6771 20250603.NEF", "Zf_raw_only.NEF", "Zf_jpeg_only.JPG",
];

#[test]
fn clicking_the_toolbar_checkbox_pairs_and_unpairs_the_painted_grid() {
    let mut w = Window::new(&NAMES, 0);
    assert_eq!(w.grid().0, NAMES);
    w.click("Pair RAW/JPEG");
    assert!(w.app.config.pair_raw_jpeg);
    assert_eq!(w.grid(), (vec![NAMES[0].into(), NAMES[2].into(), NAMES[3].into()], 1));
    w.click("Pair RAW/JPEG");
    assert!(!w.app.config.pair_raw_jpeg);
    assert_eq!(w.grid(), (NAMES.map(String::from).to_vec(), 0));
}

/// Large libraries search in the background, and loading thumbnails and tags keeps restarting that
/// search. Pairing must not wait for it.
#[test]
fn pairing_is_immediate_during_a_search_while_tags_are_still_loading() {
    let mut w = Window::new(&NAMES, 2_100);
    w.app.search_query = "zf".into();
    for _ in 0..200 {
        w.frame(vec![]);
        if w.app.filter_cache_key.as_ref().is_some_and(|k| k.search_query == "zf") { break; }
        std::thread::sleep(Duration::from_millis(10));
    }
    w.frame(vec![]);
    assert_eq!(w.grid().0, NAMES);
    for paired in [true, false, true] {
        w.app.tag_store.generation += 1;
        w.click("Pair RAW/JPEG");
        let expected = if paired { vec![NAMES[0], NAMES[2], NAMES[3]] } else { NAMES.to_vec() };
        assert_eq!(w.grid(), (expected.into_iter().map(String::from).collect(), usize::from(paired)));
        let count = if paired { "3 of 4 photos" } else { "4 of 4 photos" };
        assert!(w.texts.iter().any(|(t, _)| t.contains(count)), "{count}: {:?}", w.texts);
    }
    // The search that finishes later must keep the pairs.
    for _ in 0..100 { w.frame(vec![]); std::thread::sleep(Duration::from_millis(10)); }
    assert_eq!(w.grid().1, 1);
    assert_eq!(w.app.cached_filtered_indices.len(), 3);
}

#[test]
fn tools_menu_and_toolbar_share_one_setting() {
    let mut w = Window::new(&NAMES, 0);
    w.click("Tools");
    w.frame(vec![]);
    let boxes = w.texts.iter().filter(|(t, _)| t == "Pair RAW/JPEG").count();
    assert_eq!(boxes, 2, "one in the toolbar, one in the open menu");
    // The menu's copy is on the left; the toolbar's is on the right.
    w.texts.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    w.click("Pair RAW/JPEG");
    assert!(w.app.config.pair_raw_jpeg);
    assert_eq!(w.grid().1, 1);
    let saved = serde_json::to_string(&w.app.config).unwrap();
    assert!(serde_json::from_str::<AppConfig>(&saved).unwrap().pair_raw_jpeg);
}

#[test]
fn deleting_a_pair_always_asks_and_names_both_files() {
    let mut w = Window::new(&NAMES, 0);
    w.app.config.confirm_delete = false;
    w.click("Pair RAW/JPEG");
    let keys = |names: &[&str]| -> Vec<String> { names.iter().map(|n| photo(n).key).collect() };
    let targets = w.app.pairs.trash_targets(&keys(&NAMES[..1]));
    assert_eq!(targets, (keys(&NAMES[..2]), true));
    // Files without a partner stay on their own.
    for n in [NAMES[2], NAMES[3]] {
        assert_eq!(w.app.pairs.trash_targets(&keys(&[n])), (keys(&[n]), false));
    }
}

#[test]
fn everything_done_to_a_pair_reaches_both_files() {
    const PIXEL: [&str; 3] = [
        "PXL_20250603_110756214.RAW-01.COVER.jpg",
        "PXL_20250603_110756214.RAW-02.ORIGINAL.dng",
        "PXL_20250603_110836951.RAW-01.COVER.jpg",
    ];
    for names in [[NAMES[0], NAMES[1], NAMES[3]], PIXEL] {
        let mut w = Window::new(&names, 0);
        // Even with "Confirm Before Delete" off, a pair must ask first.
        w.app.config.confirm_delete = false;
        w.click("Pair RAW/JPEG");
        assert_eq!(w.app.cached_filtered_indices, [0, 2]);
        assert_eq!(w.texts.iter().filter(|(t, _)| t == "J+RAW").count(), 1);
        let files = names.map(photo);
        let jpeg = [files[0].key.clone()];
        w.app.set_single_photo_selection(Some(jpeg[0].clone()));

        w.app.apply_tag_edit_action(TagEditAction::AddTags(vec!["Keeper".into()]), &jpeg);
        w.app.mark_photos(&jpeg, Some(4), None);
        w.app.mark_current_photo(None, Some(PhotoFlag::Picked));
        for f in &files[..2] {
            assert!(w.app.tag_store.photo_has_tag(f, "keeper"), "{}", f.filename);
            assert_eq!(w.app.tag_store.rating_and_flag(f), (4, PhotoFlag::Picked), "{}", f.filename);
        }
        assert!(!w.app.tag_store.photo_has_tag(&files[2], "keeper"));
        assert_eq!(w.app.tag_store.rating_and_flag(&files[2]), (0, PhotoFlag::None));

        // Only the question is opened; nothing is deleted here.
        let ctx = w.ctx.clone();
        w.app.request_trash(jpeg.to_vec(), &ctx);
        assert!(w.app.pending_trash_paired);
        assert_eq!(w.app.pending_trash, Some(vec![files[0].key.clone(), files[1].key.clone()]));
    }
}

#[test]
fn stop_including_raw_from_the_folder_menu_removes_only_that_folders_raws() {
    let mut w = Window::new(&NAMES, 0);
    let other = {
        let mut p = photo("kept.NEF");
        p.folder_key = r"D:\Pictures\Other".into();
        p.key = r"D:\Pictures\Other\kept.NEF".into();
        p.source = PhotoSource::Disk(p.key.clone().into());
        p
    };
    w.app.photos.push(other.clone());
    w.app.refresh_photo_canon_cache();
    w.app.photos_generation += 1;
    w.app.rebuild_tree_structures();
    w.app.config.raw_scan_folders = vec![FOLDER.into(), r"D:\Pictures\Other".into()];
    w.app.tree_mode = TreeViewMode::FlatFolderView;
    w.click("Pair RAW/JPEG");
    assert_eq!(w.grid().1, 1);
    let raw = photo(NAMES[1]);
    w.app.tag_store.set_rating_and_flag(&raw, Some(5), None);

    w.texts.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    w.click_with("2025-06 Wolf Sanctuary", PointerButton::Secondary);
    w.frame(vec![]);
    w.click("Stop Including RAW");
    w.frame(vec![]);

    assert_eq!(w.app.config.raw_scan_folders, [PathBuf::from(r"D:\Pictures\Other")]);
    assert_eq!(w.grid(), (vec![NAMES[0].into(), NAMES[3].into()], 0));
    let mut left: Vec<_> = w.app.photos.iter().map(|p| p.filename.as_str()).collect();
    left.sort();
    assert_eq!(left, [NAMES[0], NAMES[3], "kept.NEF"]);
    assert!(!w.app.is_scanning, "nothing needs scanning");
    assert_eq!(w.app.tag_store.rating_and_flag(&raw).0, 5, "the rating is kept");
    // The JPEG is now on its own, so an action no longer reaches the RAW.
    let jpeg = [photo(NAMES[0]).key];
    assert_eq!(w.app.pairs.trash_targets(&jpeg), (jpeg.to_vec(), false));
}

/// A real folder on disk, watched and open in a window beside a larger library.
fn window_on_disk(name: &str, files: &[&str]) -> (Window, PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("piccraft_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("Empty")).unwrap();
    for f in files { std::fs::write(dir.join(f), b"not a real picture").unwrap(); }
    let mut w = Window::new(&["elsewhere.jpg"], 50);
    let folder = normalize_folder_key(&dir);
    w.app.config.watched_folders = vec![crate::model::WatchedFolder {
        path: dir.clone(), mode: WatchMode::ScanAlways, excluded: vec![], hidden: false,
    }];
    w.app.start_background_scan_folder(&dir);
    w.wait_for_scan();
    w.app.update_selected_folder(Some(folder.clone()));
    w.settle();
    (w, dir, folder)
}

impl Window {
    fn settle(&mut self) {
        for _ in 0..15 { self.frame(vec![]); std::thread::sleep(Duration::from_millis(10)); }
    }

    fn wait_for_scan(&mut self) {
        for _ in 0..500 {
            self.frame(vec![]);
            if !self.app.is_scanning { return; }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the scan did not finish");
    }

    fn shows(&self, label: &str) -> bool {
        self.texts.iter().any(|(t, _)| t == label)
    }
}

/// Scanning a small folder without RAWs used to search every watched folder and reload the tags
/// and thumbnail index of the whole library.
#[test]
fn scanning_a_folder_without_raws_leaves_the_library_alone() {
    let (mut w, dir, folder) = window_on_disk("no_raw", &["a.jpg", "b.jpg"]);
    assert_eq!(w.app.photos.len(), 53);
    assert_eq!(w.app.raw_control(), RawControl::Unavailable);
    assert!(w.shows("Pair RAW/JPEG") && !w.shows("Scan for RAW"));
    let generation = w.app.photos_generation;
    let empties = w.app.selected_disk_subfolders.clone();
    assert_eq!(empties, [PathBuf::from(&folder).join("Empty")]);
    w.app.needs_hydration = false;
    w.app.hydration_in_flight = false;

    w.app.scan_for_raw(&folder);
    w.wait_for_scan();

    assert_eq!(w.app.photos_generation, generation, "nothing changed, so nothing is rebuilt");
    assert!(!w.app.needs_hydration && !w.app.hydration_in_flight, "the library is not reloaded");
    assert_eq!(w.app.selected_disk_subfolders, empties);
    assert!(w.app.config.raw_scan_folders.is_empty(), "there is nothing to keep up to date");
    assert!(w.app.status_message.contains("no RAW files"), "{}", w.app.status_message);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_toolbar_offers_a_scan_then_the_checkbox() {
    let (mut w, dir, folder) = window_on_disk("raw_button", &["a.jpg", "a.NEF"]);
    assert_eq!(w.app.raw_control(), RawControl::Scan);
    assert!(w.shows("Scan for RAW") && !w.shows("Pair RAW/JPEG"));
    w.click("Scan for RAW");
    w.wait_for_scan();
    w.settle();
    // The made-up NEF can't be read, so there is nothing to pair and no point asking again.
    assert_eq!(w.app.config.raw_scan_folders, [PathBuf::from(&folder)]);
    assert!(w.app.status_message.contains("0 of 1 RAW file"), "{}", w.app.status_message);
    assert_eq!(w.app.raw_control(), RawControl::Unavailable);

    // The same scan with a readable one.
    let item = |name: &str| {
        let path = Path::new(&folder).join(name);
        let mut p = photo(name);
        let old = w.app.photos.iter().find(|p| p.filename == name);
        p.key = path.to_string_lossy().into_owned();
        p.folder_key = folder.clone();
        p.source = PhotoSource::Disk(path);
        old.cloned().unwrap_or(p)
    };
    let found = vec![item("a.jpg"), item("a.NEF")];
    w.app.scan_scope = Some(folder.clone());
    w.app.finish_folder_scan(found, 1, vec![]);
    assert_eq!(w.app.photos.len(), 53);
    w.settle();
    assert!(w.shows("Pair RAW/JPEG") && !w.shows("Scan for RAW"));
    w.click("Pair RAW/JPEG");
    assert_eq!(w.app.cached_filtered_indices.len(), 1);

    // A photo deleted outside PicCraft goes; other folders are untouched.
    let nef = w.app.photos.iter().find(|p| p.filename == "a.NEF").unwrap().clone();
    w.app.scan_scope = Some(folder.clone());
    w.app.finish_folder_scan(vec![nef], 1, vec![]);
    assert_eq!(w.app.photos.len(), 52);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_folder_menu_greys_out_scan_for_raw_when_there_are_none() {
    let (mut w, dir, folder) = window_on_disk("raw_menu", &["a.jpg"]);
    let without = |w: &Window| w.ctx
        .data(|d| d.get_temp::<Option<String>>(egui::Id::new("folder_without_raw"))).flatten();
    // Known from selecting the folder, before any menu opens.
    assert_eq!(without(&w), Some(folder.clone()));

    w.app.tree_mode = TreeViewMode::FlatFolderView;
    w.frame(vec![]);
    let name = dir.file_name().unwrap().to_string_lossy().into_owned();
    let open_menu = |w: &mut Window| {
        w.texts.retain(|(_, r)| r.left() < 300.0);
        w.click_with(&name, PointerButton::Secondary);
        w.settle();
        assert!(w.shows("Scan for RAW"));
    };
    open_menu(&mut w);
    w.click("Scan for RAW");
    assert!(!w.app.is_scanning, "a greyed command does nothing");

    // A RAW copied into a subfolder is noticed the next time the menu opens.
    std::fs::write(dir.join("Empty").join("b.NEF"), b"x").unwrap();
    w.frame(vec![Event::Key {
        key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default(),
    }]);
    w.settle();
    open_menu(&mut w);
    assert_eq!(without(&w), None);
    // The folder has the toolbar button now too; the menu's command is on the left.
    w.texts.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    w.click("Scan for RAW");
    assert!(w.app.raw_scan_request.is_some() || w.app.config.raw_scan_folders.len() == 1);
    w.wait_for_scan();
    std::fs::remove_dir_all(dir).unwrap();
}
