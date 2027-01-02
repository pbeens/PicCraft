//! Drives the real window code with pretend clicks, so pairing is checked from the checkbox all
//! the way to the thumbnails that are painted.
use crate::ui::photo_editor::Section;
use crate::photo_edit::Effect;
use super::*;
use egui::{Event, PointerButton, Pos2, RawInput, Rect, Shape, Vec2};

/// Not a real folder, so what is on the disk can't change the results.
const FOLDER: &str = r"D:\Pictures\2025\PicCraft tests\2025-06 Wolf Sanctuary";

/// Each window starts every worker thread, so only one is open at a time.
use crate::ui::tree_panel::ONE_WINDOW;

struct Window {
    ctx: egui::Context,
    app: PicCraftApp,
    time: f64,
    texts: Vec<(String, Rect)>,
    size: Vec2,
    /// Every filled box drawn, and the area it may show in.
    boxes: Vec<(Rect, Rect)>,
    /// Every picture drawn.
    pictures: Vec<(egui::TextureId, Rect)>,
    /// Alt is held down.
    alt: bool,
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
        let mut window = Self { ctx, app, time: 0.0, size: Vec2::new(1800.0, 1000.0), texts: Vec::new(), boxes: Vec::new(), pictures: Vec::new(), alt: false, _turn: turn };
        for _ in 0..4 { window.frame(vec![]); }
        window
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        // A key pressed with Ctrl means that Ctrl is held down too.
        let modifiers = events.iter().find_map(|e| match e {
            Event::Key { modifiers, .. } => Some(*modifiers),
            _ => None,
        }).unwrap_or(egui::Modifiers { alt: self.alt, ..Default::default() });
        let mut input = RawInput {
            modifiers,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        eframe::App::raw_input_hook(app, &self.ctx, &mut input);
        let out = self.ctx.run(input, |ctx| app.update_window(ctx, Instant::now()));
        self.texts.clear();
        for s in &out.shapes { collect(&s.shape, &mut self.texts); }
        self.boxes = out.shapes.iter().filter_map(|s| match &s.shape { Shape::Rect(r) => Some((r.rect, s.clip_rect)), _ => None }).collect();
        self.pictures = out.shapes.iter().filter_map(|s| match &s.shape {
            Shape::Mesh(m) if m.texture_id != Default::default() => Some((m.texture_id, m.calc_bounds())),
            Shape::Rect(r) if r.fill_texture_id != Default::default() => Some((r.fill_texture_id, r.rect)),
            _ => None,
        }).collect();
    }

    /// Asks the window to close, and returns what it answered.
    fn close(&mut self) -> Vec<String> {
        self.time += 0.05;
        let mut input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), time: Some(self.time), ..Default::default() };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
        let app = &mut self.app;
        let out = self.ctx.run(input, |ctx| app.update_window(ctx, Instant::now()));
        out.viewport_output.values().flat_map(|v| &v.commands).map(|c| format!("{c:?}")).filter(|c| c.contains("Close")).collect()
    }

    /// Leaves only this section of the Edit panel open.
    fn panel(&mut self, section: Section) {
        self.app.editor.as_mut().unwrap().show_only(section);
        for _ in 0..3 { self.frame(vec![]); }
    }

    #[track_caller]
    fn edit_ready(&mut self) {
        for _ in 0..600 {
            self.frame(vec![]);
            if self.app.editor.as_ref().is_some_and(|e| e.is_ready()) { for _ in 0..3 { self.frame(vec![]); } return; }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the edit never appeared: {:?}", self.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![button(from, true)]);
        for i in 1..=5 { self.frame(vec![Event::PointerMoved(from + (to - from) * (i as f32 / 5.0))]); }
        self.frame(vec![button(to, false)]);
        self.frame(vec![]);
    }

    #[track_caller]
    fn click(&mut self, label: &str) {
        self.click_with(label, PointerButton::Primary);
    }

    /// The last one drawn, for a window in front of a button with the same words.
    fn click_in_front(&mut self, label: &str) {
        let at = self.texts.iter().rposition(|(t, _)| t == label).unwrap_or_else(|| panic!("{label} is not on screen"));
        let last = self.texts.split_off(at);
        self.texts = last;
        self.click(label);
    }

    #[track_caller]
    fn click_with(&mut self, label: &str, button: PointerButton) {
        let pos = match self.texts.iter().find(|(t, _)| t == label) {
            Some((_, at)) => at.center(),
            None => panic!("{label} is not on screen: {:?}", self.texts),
        };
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

/// The Photo Viewer and its Inspector name and describe the file on screen: the JPEG first, and
/// the RAW after switching. In the library, the Inspector names both files.
#[test]
fn the_viewer_and_inspector_describe_the_file_on_screen() {
    let mut w = Window::new(&[NAMES[0], NAMES[1], NAMES[3]], 0);
    w.app.config.right_panel_open = true;
    w.app.config.right_info_expanded = true;
    let both = "Zf_6771 20250603.JPG / NEF";
    let count = |w: &Window, name: &str| w.texts.iter().filter(|(t, _)| t == name).count();
    let press = |w: &mut Window, key| { w.key(key); for _ in 0..3 { w.frame(vec![]); } };
    w.app.photos[0].format_label = "JPEG picture".into();
    w.app.photos[1].format_label = "NEF picture".into();
    w.app.set_single_photo_selection(Some(photo(NAMES[0]).key));
    w.app.tag_store.set_caption(&photo(NAMES[0]), "By the lake");
    for _ in 0..3 { w.frame(vec![]); }
    w.click_and_wait("Pair RAW/JPEG");
    assert_eq!(count(&w, both), 1, "the library's Inspector: {:?}", w.texts);

    press(&mut w, egui::Key::Enter);
    assert!(w.app.view_mode == ViewMode::Viewer);
    // The title and the Inspector; the filmstrip may name the JPEG too.
    assert_eq!((count(&w, NAMES[0]) >= 2, count(&w, NAMES[1]), count(&w, both)), (true, 0, 0), "{:?}", w.texts);
    assert!(count(&w, "JPEG picture") == 1 && count(&w, "NEF picture") == 0, "{:?}", w.texts);

    press(&mut w, egui::Key::J);
    assert_eq!((count(&w, NAMES[1]), count(&w, both)), (2, 0), "the title and the Inspector: {:?}", w.texts);
    assert!(count(&w, "NEF picture") == 1 && count(&w, "JPEG picture") == 0, "{:?}", w.texts);
    assert!(w.texts.iter().any(|(t, _)| t.contains("By the lake")), "the caption is the pair's");

    let footer = |w: &Window, name: &str| w.texts.iter().any(|(t, _)| t.starts_with(&format!("{name} | ")));
    assert!(footer(&w, NAMES[1]) && !footer(&w, NAMES[0]), "the status bar: {:?}", w.texts);

    // Opening the pair again starts with the JPEG.
    press(&mut w, egui::Key::Escape);
    assert!(w.app.view_mode == ViewMode::Library);
    press(&mut w, egui::Key::Enter);
    assert!(count(&w, NAMES[0]) >= 2 && count(&w, NAMES[1]) == 0, "{:?}", w.texts);

    w.app.set_single_photo_selection(Some(photo(NAMES[3]).key));
    for _ in 0..3 { w.frame(vec![]); }
    assert!(count(&w, NAMES[3]) >= 2, "a photo with no RAW keeps its plain name");
}

#[test]
fn the_filmstrip_shows_the_flag_and_stars_of_each_photo() {
    let mut w = Window::new(&["a.jpg", "b.jpg", "c.jpg"], 0);
    w.app.tag_store.set_rating_and_flag(&photo("b.jpg"), Some(3), Some(PhotoFlag::Picked));
    w.app.tag_store.set_rating_and_flag(&photo("c.jpg"), None, Some(PhotoFlag::Rejected));
    w.app.set_single_photo_selection(Some(photo("a.jpg").key));
    w.app.view_mode = ViewMode::Viewer;
    for _ in 0..3 { w.frame(vec![]); }
    let x = |w: &Window, label: &str| w.texts.iter()
        .find(|(t, r)| t == label && r.top() > 800.0).map(|(_, r)| r.left());
    let (p, three, reject) = (x(&w, "P"), x(&w, "3"), x(&w, "X"));
    assert!(p.is_some() && p < three && three < reject, "{p:?} {three:?} {reject:?}: {:?}", w.texts);

    // A change shows at once.
    w.app.mark_photos(&[photo("b.jpg").key], Some(5), None);
    for _ in 0..2 { w.frame(vec![]); }
    assert!(x(&w, "5").is_some() && x(&w, "3").is_none());
}

/// Moving or renaming the JPEG on screen must not leave its hidden RAW behind.
#[test]
fn moving_and_renaming_a_pair_takes_both_files_and_undo_brings_them_back() {
    let (mut w, dir, folder) = window_on_disk("pair_move", &["a.JPG", "a.NEF", "b.JPG"]);
    let dest = dir.join("Empty");
    // The made-up NEF can't be read by a scan, so it is put in the library here.
    let mut nef = photo("a.NEF");
    let path = PathBuf::from(&folder).join("a.NEF");
    nef.key = path.to_string_lossy().into_owned();
    nef.source = PhotoSource::Disk(path);
    nef.folder_key = folder.clone();
    w.app.photos.push(nef);
    w.app.refresh_photo_canon_cache();
    w.app.photos_generation += 1;
    w.app.config.pair_raw_jpeg = true;
    w.settle();
    let on_disk = |d: &Path| {
        let mut v: Vec<String> = std::fs::read_dir(d).unwrap().flatten()
            .filter(|e| e.path().is_file())
            .map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    };
    let key = w.app.photos.iter().find(|p| p.filename == "a.JPG").unwrap().key.clone();
    assert_eq!(w.app.pairs.visible.len(), 1);

    w.app.open_rename_dialog(&[key.clone()]);
    for _ in 0..3 { w.frame(vec![]); }
    assert!(w.shows("This is a RAW/JPEG pair. Both files get the new name."), "{:?}", w.texts);
    w.frame(vec![Event::Text("Wolf".into())]);
    w.frame(vec![]);
    w.click("Rename");
    w.settle();
    assert_eq!(on_disk(&dir), ["Wolf.JPG", "Wolf.NEF", "b.JPG"]);
    assert_eq!(w.app.pairs.visible.len(), 1, "still a pair");

    let key = w.app.photos.iter().find(|p| p.filename == "Wolf.JPG").unwrap().key.clone();
    w.app.open_move_photos_dialog(vec![key], normalize_folder_key(&dest));
    if w.app.move_photos_dialog.is_some() {
        for _ in 0..3 { w.frame(vec![]); }
        assert!(w.shows("This includes a RAW/JPEG pair. Both files move together."), "{:?}", w.texts);
        w.click("Move 2 Photos");
    }
    w.settle();
    assert_eq!(on_disk(&dest), ["Wolf.JPG", "Wolf.NEF"]);
    assert_eq!(on_disk(&dir), ["b.JPG"]);

    w.app.undo_last_photo_move();
    w.settle();
    assert_eq!(on_disk(&dir), ["Wolf.JPG", "Wolf.NEF", "b.JPG"]);
    let _ = std::fs::remove_dir_all(dir);
}

/// Rating a photo in Compare can take it out of the filtered list behind the window. The RAW must
/// still go with its JPEG after that.
#[test]
fn compare_keeps_pairs_together_even_when_a_rating_filters_them_out() {
    let mut w = Window::new(&NAMES, 0);
    w.app.config.confirm_delete = false;
    w.click("Pair RAW/JPEG");
    w.app.marks_filter.exactly = true; // only photos without stars
    w.frame(vec![]);
    let files = NAMES.map(photo);
    let ctx = w.ctx.clone();
    w.app.open_compare(&ctx, &[files[0].key.clone(), files[3].key.clone()]);
    w.frame(vec![]);
    w.frame(vec![]);
    assert_eq!(w.app.compare.as_ref().unwrap().entries.len(), 2, "a pair is one photo");
    assert!(w.shows("Delete Both") && w.shows("Delete"), "{:?}", w.texts);
    assert!(w.shows("Zf_6771 20250603.JPG / NEF") && w.shows(NAMES[3]), "{:?}", w.texts);

    w.app.compare.as_mut().unwrap().selected = Some(files[0].key.clone());
    for (key, stars) in [(egui::Key::Num4, 4), (egui::Key::Num2, 2)] {
        w.frame(vec![Event::Key {
            key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default(),
        }]);
        w.frame(vec![]);
        assert!(w.app.pairs.visible.is_empty(), "the filter has taken the pair away");
        for f in &files[..2] {
            assert_eq!(w.app.tag_store.rating_and_flag(f).0, stars, "{}", f.filename);
        }
    }

    // Only the question is opened; nothing is deleted here.
    w.click("Delete Both");
    assert!(w.app.pending_trash_paired);
    assert_eq!(w.app.pending_trash, Some(vec![files[0].key.clone(), files[1].key.clone()]));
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

/// One scanned subfolder used to give the whole parent folder the checkbox alone, as if every RAW
/// in it had been added.
#[test]
fn a_partly_scanned_folder_offers_both_the_scan_and_the_checkbox() {
    let (mut w, dir, folder) = window_on_disk("raw_partly", &["a.jpg"]);
    for day in ["Day 0", "Day 1"] {
        std::fs::create_dir_all(dir.join(day)).unwrap();
        std::fs::write(dir.join(day).join("b.NEF"), b"x").unwrap();
    }
    // Day 0 has been scanned, and its RAW is listed.
    let day0 = dir.join("Day 0");
    let mut raw = photo("b.NEF");
    raw.key = day0.join("b.NEF").to_string_lossy().into_owned();
    raw.folder_key = normalize_folder_key(&day0);
    raw.source = PhotoSource::Disk(day0.join("b.NEF"));
    w.app.config.raw_scan_folders = vec![day0.clone()];
    w.app.apply_watch_changes(crate::scanner::WatchChanges {
        files: HashMap::from([(raw.key.clone(), Some(raw))]), ..Default::default()
    });
    // The folder is looked through in the background.
    w.until("the two controls never appeared", |w| w.shows("Scan for RAW") && w.shows("Pair RAW/JPEG"));
    assert_eq!(w.app.raw_control(), RawControl::PairAndScan);

    // Day 0 itself has nothing more to add.
    w.app.update_selected_folder(Some(normalize_folder_key(&day0)));
    w.settle();
    assert_eq!(w.app.raw_control(), RawControl::Pair);
    assert!(!w.shows("Scan for RAW"));

    // Neither has the parent, once all of it has been scanned.
    w.app.update_selected_folder(Some(folder.clone()));
    w.settle();
    assert_eq!(w.app.raw_control(), RawControl::PairAndScan);
    w.app.config.raw_scan_folders.push(dir.clone());
    w.settle();
    assert_eq!(w.app.raw_control(), RawControl::Pair);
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

/// A scan lists the files before it ends, so its list can hold a photo deleted since then.
#[test]
fn a_photo_deleted_during_a_scan_stays_gone_when_the_scan_ends() {
    for whole_library in [true, false] {
        let mut w = Window::new(&NAMES, 0);
        let listed = w.app.photos.clone();
        let (tx, rx) = mpsc::channel();
        w.app.scan_rx = Some(rx);
        w.app.is_scanning = true;
        w.app.scan_scope = (!whole_library).then(|| FOLDER.to_string());

        // The Trash move ends while the scan is running, and a new photo is saved.
        let gone = photo(NAMES[3]);
        let (done, trash_rx) = mpsc::channel();
        w.app.trash_rx = Some(trash_rx);
        done.send(TrashMsg::Done(vec![(gone.key.clone(), gone.filename.clone(), Ok(()))], None)).unwrap();
        w.frame(vec![]);
        w.app.apply_watch_changes(crate::scanner::WatchChanges {
            files: [(photo("saved.JPG").key, Some(photo("saved.JPG")))].into(),
            ..Default::default()
        });
        let expected = ["Zf_6771 20250603.JPG", "Zf_6771 20250603.NEF", "Zf_raw_only.NEF", "saved.JPG"];
        let names = |w: &Window| {
            let mut names: Vec<_> = w.app.photos.iter().map(|p| p.filename.clone()).collect();
            names.sort();
            names
        };
        assert_eq!(names(&w), expected);

        if whole_library {
            tx.send(ScanMessage::Batch(listed.clone())).unwrap();
            w.frame(vec![]);
            assert_eq!(names(&w), expected, "found by the scan before it ends");
            tx.send(ScanMessage::Finished(listed)).unwrap();
        } else {
            tx.send(ScanMessage::FolderFinished {
                photos: listed, raw_files: 2, empty_folders: vec![],
            }).unwrap();
        }
        w.wait_for_scan();
        w.settle();
        assert_eq!(names(&w), expected, "whole library: {whole_library}");
        assert!(!w.shows(NAMES[3]) && w.shows("saved.JPG"));
        assert!(w.app.changed_during_scan.is_empty());
    }
}

/// A window with the review open on `n` pairs. The Trash is pretend: moves wait until `finish`.
fn review_window(name: &str, n: usize) -> (Window, PathBuf, mpsc::Sender<TrashMsg>) {
    let names: Vec<String> = (1..=n).map(|i| format!("p{i}.jpg")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let (mut w, dir, folder) = window_on_disk(name, &refs);
    for i in 1..=n {
        let path = Path::new(&folder).join(format!("p{i}.NEF"));
        std::fs::write(&path, b"not a real RAW").unwrap();
        let mut p = photo(&format!("p{i}.NEF"));
        p.key = path.to_string_lossy().into_owned();
        p.folder_key = folder.clone();
        p.source = PhotoSource::Disk(path);
        p.file_size = 1024 * 1024;
        w.app.photos.push(p);
    }
    w.app.refresh_photo_canon_cache();
    w.app.photos_generation += 1;
    let (tx, rx) = mpsc::channel();
    w.app.trash_rx = Some(rx);
    let ctx = w.ctx.clone();
    w.app.open_raw_review(&folder, &ctx);
    for _ in 0..3 { w.frame(vec![]); }
    (w, dir, tx)
}

impl Window {
    fn key(&mut self, key: egui::Key) {
        self.frame(vec![Event::Key {
            key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default(),
        }]);
        for _ in 0..3 { self.frame(vec![]); }
    }

    fn click_at(&mut self, pos: Pos2, times: usize) {
        self.frame(vec![Event::PointerMoved(pos)]);
        for _ in 0..times { for pressed in [true, false] {
            self.frame(vec![Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() }]);
        } }
        self.frame(vec![]);
    }

    #[track_caller]
    fn click_and_wait(&mut self, label: &str) {
        self.click(label);
        for _ in 0..3 { self.frame(vec![]); }
    }

    fn reviewing(&self) -> String {
        self.app.raw_review.as_ref().and_then(|r| r.shown())
            .map(|(jpeg, raw)| format!("{} {}", jpeg.filename, raw.filename)).unwrap_or_default()
    }

    fn waiting(&self) -> Vec<String> {
        self.app.review_deletes.iter()
            .map(|k| Path::new(k).file_name().unwrap().to_string_lossy().into_owned()).collect()
    }
}

#[test]
fn review_deletes_only_the_raws_marked_in_it() {
    use egui::Key;
    let (mut w, dir, trash) = review_window("review_marks", 4);
    let find = |w: &Window, name: &str| w.app.photos.iter().find(|p| p.filename == name).unwrap().clone();
    // Rejected elsewhere, with pairing on: neither may be drawn into the review's deletes.
    w.app.tag_store.set_rating_and_flag(&find(&w, "p4.NEF"), None, Some(PhotoFlag::Rejected));
    w.app.config.pair_raw_jpeg = true;
    w.app.filter_cache_key = None;
    w.app.ensure_filtered_cache();
    assert_eq!(w.app.pairs.visible.len(), 4);
    // Marking still asks once at the end when single deletes don't ask.
    w.app.config.confirm_delete = false;

    assert_eq!(w.reviewing(), "p1.jpg p1.NEF");
    assert!(w.shows("Pair 1 of 4") && w.shows("No RAWs Marked"), "{:?}", w.texts);
    w.key(Key::X);
    assert_eq!(w.reviewing(), "p2.jpg p2.NEF", "marking goes to the next pair");
    w.key(Key::ArrowRight);
    w.click_and_wait("Mark for Delete");
    assert_eq!(w.reviewing(), "p4.jpg p4.NEF");
    w.key(Key::ArrowRight);
    assert_eq!(w.reviewing(), "p4.jpg p4.NEF", "stops at the end");
    w.key(Key::ArrowLeft);
    assert!(w.shows("Marked for delete") && w.shows("Remove Mark"));
    for name in ["p1.NEF", "p1.jpg", "p3.NEF"] {
        assert_eq!(w.app.tag_store.rating_and_flag(&find(&w, name)).1, PhotoFlag::None, "marks are not flags");
    }

    w.click_and_wait("Delete 2 Marked RAWs (2.0 MB)");
    assert!(w.waiting().is_empty(), "asks first");
    // Keys do nothing behind the question.
    w.key(Key::ArrowLeft);
    assert_eq!(w.reviewing(), "p3.jpg p3.NEF");
    w.click_and_wait("Delete 2 RAWs");
    assert_eq!(w.waiting(), ["p1.NEF", "p3.NEF"]);
    assert_eq!(w.reviewing(), "p4.jpg p4.NEF");
    assert!(w.shows("Pair 2 of 2"));

    // One goes and one can't be deleted, so that one comes back.
    let keys = std::mem::take(&mut w.app.review_deletes);
    trash.send(TrashMsg::Done(vec![
        (keys[0].clone(), "p1.NEF".into(), Ok(())),
        (keys[1].clone(), "p3.NEF".into(), Err("in use".into())),
    ], None)).unwrap();
    for _ in 0..3 { w.frame(vec![]); }
    assert!(w.shows("Pair 3 of 3"), "{:?}", w.texts);
    assert_eq!(w.reviewing(), "p4.jpg p4.NEF");
    assert!(w.texts.iter().any(|(t, _)| t.contains("1 RAW deleted") && t.contains("could not be deleted")));
    assert!(w.app.photos.iter().any(|p| p.filename == "p1.jpg"));
    assert!(!w.app.photos.iter().any(|p| p.filename == "p1.NEF"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn deleting_one_raw_in_the_review_follows_confirm_before_delete() {
    use egui::Key;
    let (mut w, dir, _trash) = review_window("review_single", 3);
    w.app.config.confirm_delete = true;
    w.key(Key::Delete);
    assert!(w.waiting().is_empty());
    w.key(Key::Escape);
    assert_eq!(w.reviewing(), "p1.jpg p1.NEF", "Esc answers no and leaves the review open");
    w.key(Key::Delete);
    w.texts.reverse(); // The question is painted last.
    w.click_and_wait("Delete RAW");
    assert_eq!(w.waiting(), ["p1.NEF"]);
    assert_eq!(w.reviewing(), "p2.jpg p2.NEF", "goes straight to the next pair");

    // With the setting off it doesn't ask, and it needn't wait for the move before it.
    w.app.config.confirm_delete = false;
    // Without its JPEG on disk a RAW is never deleted.
    std::fs::remove_file(dir.join("p2.jpg")).unwrap();
    w.key(Key::Delete);
    assert_eq!(w.waiting(), ["p1.NEF"]);
    w.key(Key::ArrowRight);
    w.key(Key::Delete);
    assert_eq!(w.waiting(), ["p1.NEF", "p3.NEF"]);
    assert_eq!(w.reviewing(), "p2.jpg p2.NEF", "the last pair went, so the one before shows");
    w.app.review_deletes.clear();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn closing_the_review_with_marks_asks_what_to_do() {
    use egui::Key;
    let (mut w, dir, _trash) = review_window("review_close", 2);
    w.key(Key::X);
    w.key(Key::Escape);
    w.click_and_wait("Keep Reviewing");
    assert!(w.app.raw_review.is_some());
    w.key(Key::Escape);
    w.click_and_wait("Close Without Deleting");
    assert!(w.app.raw_review.is_none() && w.waiting().is_empty());

    let folder = normalize_folder_key(&dir);
    let ctx = w.ctx.clone();
    w.app.open_raw_review(&folder, &ctx);
    for _ in 0..3 { w.frame(vec![]); }
    assert!(w.shows("No RAWs Marked"), "marks don't outlive the review");
    w.key(Key::X);
    w.key(Key::Escape);
    w.click_and_wait("Delete 1 RAW");
    assert!(w.app.raw_review.is_none());
    assert_eq!(w.waiting(), ["p1.NEF"]);
    w.app.review_deletes.clear();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_folder_menu_opens_the_review_only_where_there_are_pairs() {
    let mut w = Window::new(&NAMES, 5);
    assert!(w.app.has_raw_pairs(FOLDER));
    assert!(!w.app.has_raw_pairs(r"D:\Pictures\Other"));
    w.app.tree_mode = TreeViewMode::FlatFolderView;
    w.frame(vec![]);
    w.texts.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    w.click_with("2025-06 Wolf Sanctuary", PointerButton::Secondary);
    w.settle();
    w.click_and_wait("Review RAW/JPEG Pairs...");
    assert_eq!(w.reviewing(), format!("{} {}", NAMES[0], NAMES[1]));
    assert!(w.shows("Pair 1 of 1"));
}

/// With photos selected, only their pairs are reviewed, whichever file of a pair is selected and
/// whether or not pairs are shown as one photo.
#[test]
fn the_review_covers_only_the_pairs_among_the_selected_photos() {
    let names = ["a.jpg", "a.NEF", "b.jpg", "b.NEF", "c.jpg", "c.NEF", "d.jpg"];
    let mut w = Window::new(&names, 5);
    let select = |w: &mut Window, names: &[&str]| {
        w.app.selected_photo_keys = names.iter().map(|n| photo(n).key).collect();
        w.app.selected_photo_key = names.first().map(|n| photo(n).key);
        w.frame(vec![]);
    };
    let review = |w: &mut Window, label: &str| {
        w.click("Folder");
        for _ in 0..3 { w.frame(vec![]); }
        w.click_and_wait(label);
    };
    let title = "Review RAW/JPEG Pairs: Selected Photos";

    select(&mut w, &["a.NEF", "c.jpg", "d.jpg"]);
    review(&mut w, "Review RAW/JPEG Pairs in 3 Selected Photos...");
    assert!(w.shows(title) && w.shows("Pair 1 of 2"), "{:?}", w.texts);
    assert_eq!(w.reviewing(), "a.jpg a.NEF");
    w.key(egui::Key::ArrowRight);
    assert_eq!(w.reviewing(), "c.jpg c.NEF");
    w.key(egui::Key::Escape);
    assert!(w.app.raw_review.is_none());

    // Two photos without a pair between them say so, and don't fall back to the whole folder.
    let ctx = w.ctx.clone();
    w.app.review_pairs_among(&[photo("d.jpg").key], &ctx);
    assert!(w.app.raw_review.is_none());
    assert_eq!(w.app.status_message, crate::ui::raw_review::NONE_SELECTED);

    // Both files selected make one pair, and pairs shown as one photo work too.
    w.app.review_pairs_among(&["b.jpg", "b.NEF"].map(|n| photo(n).key), &ctx);
    for _ in 0..3 { w.frame(vec![]); }
    assert!(w.shows("Pair 1 of 1"));
    w.key(egui::Key::Escape);
    w.app.config.pair_raw_jpeg = true;
    w.app.filter_cache_key = None;
    select(&mut w, &["a.jpg", "b.jpg"]);
    review(&mut w, "Review RAW/JPEG Pairs in 2 Selected Photos...");
    assert!(w.shows("Pair 1 of 2"));
    w.key(egui::Key::Escape);

    // One clicked photo, or none, still reviews the folder.
    for chosen in [&["d.jpg"][..], &[]] {
        select(&mut w, chosen);
        review(&mut w, "Review RAW/JPEG Pairs...");
        assert!(w.shows("Pair 1 of 3") && !w.shows(title));
        w.key(egui::Key::Escape);
    }
}

/// Holding photos from two folders, then using them together, without touching the files.
#[test]
fn the_photo_tray_holds_photos_from_several_folders() {
    let (mut w, dir, folder) = window_on_disk("tray", &["a.jpg", "b.jpg"]);
    let find = |w: &Window, name: &str| w.app.photos.iter().find(|p| p.filename == name).unwrap().key.clone();
    let (a, b, other) = (find(&w, "a.jpg"), find(&w, "b.jpg"), find(&w, "other_3.jpg"));
    assert!(w.shows("Photo Tray") && !w.shows("Clear"));
    w.app.selected_photo_keys = [a.clone(), b.clone()].into();
    w.frame(vec![]);
    w.click_and_wait("Hold");
    assert_eq!(w.app.tray_photos().len(), 2);
    w.app.update_selected_folder(Some(r"D:\Pictures\Other".into()));
    w.app.set_single_photo_selection(Some(other.clone()));
    w.settle();
    w.key(egui::Key::H);
    w.key(egui::Key::H);
    assert!(w.shows("Photo Tray (3)"), "{:?}", w.texts);
    assert!(w.app.status_message.contains("already in the tray"));

    // The album gets all three, and the tray keeps them.
    let id = w.app.album_store.create("Best").unwrap(); // In memory: tests never open the real list.
    let ctx = w.ctx.clone();
    w.app.run_tray_action(crate::ui::photo_tray::TrayAction::AddToAlbum(id.clone()), &ctx);
    assert_eq!(w.app.album_store.photo_set(&id).unwrap().len(), 3);
    assert_eq!(w.app.tray_photos().len(), 3);

    // Dropping photos on the tray holds them, and moves nothing on disk.
    let at = w.texts.iter().find(|(t, _)| t == "Photo Tray (3)").unwrap().1.center();
    let extra = find(&w, "other_4.jpg");
    w.app.dragging_photo_keys = Some(vec![extra.clone()]);
    w.frame(vec![Event::PointerMoved(at)]);
    w.frame(vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Default::default() }]);
    w.app.dragging_photo_keys = Some(vec![extra.clone()]);
    w.frame(vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Default::default() }]);
    assert!(w.app.tray.keys().contains(&extra) && w.app.dragging_photo_keys.is_none());
    assert!(w.app.move_photos_dialog.is_none());

    // It follows a photo that is moved, and lets go of one that is deleted.
    let old = PathBuf::from(&a);
    let plan = file_ops::plan_photo_moves(&[(a.clone(), old)], &dir.join("Empty"), file_ops::MoveConflictPolicy::Skip).unwrap();
    let report = w.app.run_photo_move_plan(&plan);
    w.app.carry_photo_data_along(&report.succeeded);
    w.app.apply_completed_moves_to_library(&report.succeeded, true);
    assert_eq!(w.app.tray_photos().len(), 4, "{:?}", w.app.tray.keys());
    assert!(!w.app.tray.keys().contains(&a));
    w.app.remove_photos_from_library(&[b.clone()].into());
    assert_eq!(w.app.tray_photos().len(), 3);

    // Clicking a held photo shows it in its folder, even with a filter that would hide it.
    w.app.search_query = "nothing like it".into();
    let moved = w.app.tray_photos()[0].key.clone();
    w.app.run_tray_action(crate::ui::photo_tray::TrayAction::Show(moved.clone()), &ctx);
    w.settle();
    assert_eq!(w.app.selected_photo_key.as_ref(), Some(&moved));
    assert!(w.app.cached_filtered_indices.iter().any(|&i| w.app.photos[i].key == moved));
    assert_ne!(w.app.selected_folder_key.as_deref(), Some(folder.as_str()));

    w.click_and_wait("Clear");
    assert!(w.app.tray.keys().is_empty() && w.shows("Photo Tray"));
    assert!(dir.join("Empty").join("a.jpg").is_file() && dir.join("b.jpg").is_file());
    std::fs::remove_dir_all(dir).unwrap();
}

/// Works the Edit panel with real clicks on a real picture file, and checks that the file, the
/// folder and what gets exported stay as they were.
#[test]
fn the_edit_panel_tries_edits_without_changing_anything() {
    let dir = std::env::temp_dir().join(format!("piccraft_editor_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("scene.png");
    image::RgbImage::from_fn(1200, 800, |x, y| image::Rgb([40 + (x / 8) as u8, 60 + (y / 8) as u8, 90]))
        .save(&file).unwrap();
    let before = std::fs::read(&file).unwrap();
    let mut w = viewing(&file);
    let ready = |w: &mut Window| {
        for _ in 0..600 {
            w.frame(vec![]);
            if w.app.editor.as_ref().is_some_and(|e| e.is_ready()) { w.frame(vec![]); return; }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the edit never appeared");
    };
    let edits = |w: &Window| w.app.editor.as_ref().unwrap().edits().clone();
    let undo = |w: &mut Window| {
        w.frame(vec![Event::Key { key: egui::Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }]);
        w.frame(vec![]);
    };
    for _ in 0..3 { w.frame(vec![]); }
    assert!(w.shows("Photo Tray"));
    w.click_and_wait("Edit");
    ready(&mut w);
    assert!(!w.shows(crate::ui::photo_editor::UNSAVED) && !w.shows("Photo Tray"), "{:?}", w.texts);

    w.click_and_wait("Auto Contrast");
    ready(&mut w);
    assert!(w.shows(crate::ui::photo_editor::UNSAVED));
    w.panel(Section::Effects);
    w.click_and_wait("Color");
    w.click_and_wait("Sepia");
    // Its own controls take the place of the list, and Esc goes back.
    assert!(w.shows("Tone") && w.shows("Fade") && !w.shows("Infrared"), "{:?}", w.texts);
    w.key(egui::Key::Escape);
    assert!(w.shows("Infrared") && w.app.editor.is_some());
    w.panel(Section::Frame);
    w.click_and_wait("Mat");
    ready(&mut w);
    let now = edits(&w);
    assert!(now.auto_contrast && now.effects[Effect::Sepia.index()].is_some() && now.frame.is_some());

    // A square crop, drawn by dragging on the photo, on top of the other edits.
    w.panel(Section::Basic);
    w.click_and_wait("Crop");
    ready(&mut w);
    let drag = |w: &mut Window, from: Pos2, to: Pos2| {
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        w.frame(vec![Event::PointerMoved(from)]);
        w.frame(vec![button(from, true)]);
        for i in 1..=5 { w.frame(vec![Event::PointerMoved(from + (to - from) * (i as f32 / 5.0))]); }
        w.frame(vec![button(to, false)]);
        w.frame(vec![]);
    };
    let pan = w.app.viewer.pan_offset;
    drag(&mut w, Pos2::new(900.0, 300.0), Pos2::new(1200.0, 520.0));
    assert_eq!(w.app.viewer.pan_offset, pan, "the drag belongs to the crop");
    assert!(edits(&w).crop.is_none(), "not until it is applied");
    w.key(egui::Key::Enter);
    ready(&mut w);
    let [x0, y0, x1, y1] = edits(&w).crop.expect("cropped");
    assert!(x0 > 0.05 && y0 > 0.05 && x1 < 0.95 && y1 < 0.95 && x1 - x0 > 0.1, "{x0} {y0} {x1} {y1}");

    // Retouch: a click lands inside the cropped part of the original.
    w.click_and_wait("Retouch");
    let middle = Pos2::new(1030.0, 420.0);
    w.frame(vec![Event::PointerMoved(middle)]);
    for pressed in [true, false] {
        w.frame(vec![Event::PointerButton { pos: middle, button: PointerButton::Primary, pressed, modifiers: Default::default() }]);
    }
    ready(&mut w);
    let fix = edits(&w).fixes[0];
    assert!(fix.at[0] > x0 && fix.at[0] < x1 && fix.at[1] > y0 && fix.at[1] < y1, "{fix:?}");

    // Undo goes back one step at a time, then stops, without touching an earlier photo move.
    undo(&mut w);
    assert!(edits(&w).fixes.is_empty() && edits(&w).crop.is_some());
    undo(&mut w);
    assert!(edits(&w).crop.is_none() && edits(&w).frame.is_some());
    for _ in 0..6 { undo(&mut w); }
    assert!(edits(&w).is_none());

    // Esc leaves the tool, then the panel, and only then the viewer.
    w.key(egui::Key::Escape);
    assert!(w.app.editor.as_ref().is_some_and(|e| e.tool() == crate::ui::photo_editor::Tool::None));
    w.key(egui::Key::Escape);
    assert!(w.app.editor.is_none() && w.app.view_mode == ViewMode::Viewer && w.shows("Photo Tray"));
    w.key(egui::Key::E);
    assert!(w.app.editor.is_some());
    w.key(egui::Key::Escape);
    w.key(egui::Key::Escape);
    assert!(w.app.view_mode == ViewMode::Library);

    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing was written beside the photo");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn two_drawn_lines_deskew_and_export_saves_the_edited_copy() {
    let dir = std::env::temp_dir().join(format!("piccraft_lines_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("scene.jpg");
    image::RgbImage::from_fn(1200, 800, |x, y| image::Rgb([40 + (x / 8) as u8, 60 + (y / 8) as u8, 90])).save(&file).unwrap();
    let before = std::fs::read(&file).unwrap();
    let mut w = viewing(&file);
    for _ in 0..3 { w.frame(vec![]); }
    let ready = |w: &mut Window| {
        for _ in 0..600 {
            w.frame(vec![]);
            if w.app.editor.as_ref().is_some_and(|e| e.is_ready()) { w.frame(vec![]); return; }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the edit never appeared");
    };
    let edits = |w: &Window| w.app.editor.as_ref().unwrap().edits().clone();
    w.click_and_wait("Edit");
    ready(&mut w);
    w.click_and_wait("Straighten with Lines");
    let drag = |w: &mut Window, from: Pos2, to: Pos2| {
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        w.frame(vec![Event::PointerMoved(from)]);
        w.frame(vec![button(from, true)]);
        for i in 1..=5 { w.frame(vec![Event::PointerMoved(from + (to - from) * (i as f32 / 5.0))]); }
        w.frame(vec![button(to, false)]);
        w.frame(vec![]);
    };
    // A slip does nothing, the first line turns, and the second is drawn on the turned photo.
    drag(&mut w, Pos2::new(900.0, 300.0), Pos2::new(905.0, 303.0));
    assert!(edits(&w).is_none());
    drag(&mut w, Pos2::new(900.0, 300.0), Pos2::new(880.0, 560.0));
    ready(&mut w);
    assert_eq!(edits(&w).lines.len(), 1);
    drag(&mut w, Pos2::new(1200.0, 300.0), Pos2::new(1235.0, 560.0));
    ready(&mut w);
    let now = edits(&w);
    assert_eq!(now.lines.len(), 2);
    for line in &now.lines {
        let [a, b] = line.map(|p| now.from_original(p, (1200, 800)));
        assert!((a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() > 0.2, "{a:?} {b:?}");
    }
    // Another upright one can't be used, and says why. A level one makes three.
    drag(&mut w, Pos2::new(1050.0, 300.0), Pos2::new(1060.0, 560.0));
    w.frame(vec![]);
    assert!(edits(&w) == now && w.shows("With two upright lines, the third must be level, such as the floor or the horizon."), "{:?}", w.texts);
    drag(&mut w, Pos2::new(900.0, 500.0), Pos2::new(1250.0, 525.0));
    ready(&mut w);
    let now = edits(&w);
    assert_eq!(now.lines.len(), 3);
    for (i, line) in now.lines.iter().enumerate() {
        let [a, b] = line.map(|p| now.from_original(p, (1200, 800)));
        let (across, down) = ((a[0] - b[0]).abs(), (a[1] - b[1]).abs());
        assert!(if i < 2 { across < 1e-3 && down > 0.2 } else { down < 1e-3 && across > 0.2 }, "{a:?} {b:?}");
    }
    // Double-clicking the slider takes the lines out too, and Undo brings them back.
    let track = w.texts.iter().find(|(t, _)| t == "Straighten").unwrap().1.left_bottom() + egui::vec2(50.0, 10.0);
    w.click_at(track, 2);
    ready(&mut w);
    assert!(edits(&w).is_none(), "{:?}", edits(&w));
    for _ in 0..3 {
        if edits(&w) == now { break; }
        w.click_and_wait("Undo");
        ready(&mut w);
    }
    assert_eq!(edits(&w), now);

    // The window is closed before it would open the folder.
    w.click_and_wait("Export Edited Photo");
    w.click("640 px");
    assert!(w.app.export_run.is_some(), "{}", w.app.status_message);
    let copy = dir.join("exports").join("scene_edited_640 px.jpg");
    for _ in 0..600 {
        if image::image_dimensions(&copy).is_ok() { break; }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(image::image_dimensions(&copy).unwrap(), (640, 427));

    // The ordinary Export in the photo's right-click menu includes the edits too.
    let settle_export = |w: &mut Window| for _ in 0..600 {
        w.frame(vec![]);
        if w.app.export_run.is_none() { return; }
        std::thread::sleep(Duration::from_millis(5));
    };
    settle_export(&mut w);
    w.app.export_summary = None;
    let _ = std::fs::remove_file(&copy);
    for _ in 0..3 { w.frame(vec![]); }
    let at = Pos2::new(1000.0, 400.0);
    w.frame(vec![Event::PointerMoved(at)]);
    for pressed in [true, false] {
        w.frame(vec![Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Default::default() }]);
    }
    for _ in 0..3 { w.frame(vec![]); }
    w.click_and_wait("Export");
    w.click("640 px");
    assert!(w.app.export_run.is_some(), "{}", w.app.status_message);
    settle_export(&mut w);
    assert_eq!(image::image_dimensions(&copy).unwrap(), (640, 427), "the menu's copy has the edits");
    assert_eq!(std::fs::read(&file).unwrap(), before);
    drop(w);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `type:raw` finds every kind of RAW, in the search box (both ways it is worked out) and in a smart
/// album. Of a RAW/JPEG pair it lists only the RAW.
#[test]
fn type_raw_finds_every_raw_file() {
    let names = ["a.jpg", "a.nef", "b.DNG", "c.cr3", "draw.png", "raw.jpg"];
    let raws = ["a.nef", "b.DNG", "c.cr3"];
    let mut w = Window::new(&names, 0);
    w.app.config.pair_raw_jpeg = true;
    let listed = |w: &Window| {
        let mut found: Vec<String> = w.app.cached_filtered_indices.iter().map(|&i| w.app.photos[i].filename.clone()).collect();
        found.sort();
        found
    };
    for query in ["type:raw", "type:RAW", "type:.raw"] {
        w.app.search_query = query.into();
        for _ in 0..3 { w.frame(vec![]); }
        assert_eq!(listed(&w), raws, "{query}");
    }
    w.app.search_query = "type:raw type:nef".into();
    for _ in 0..3 { w.frame(vec![]); }
    assert_eq!(listed(&w), ["a.nef"]);
    w.app.search_query.clear();
    w.app.selected_album_id = w.app.album_store.create_smart("RAWs", "type:raw", None).ok();
    for _ in 0..3 { w.frame(vec![]); }
    assert_eq!(listed(&w), raws);

    let canon: Vec<String> = w.app.photos.iter().map(|p| canonical_folder_key(&p.folder_key)).collect();
    let snapshot = crate::search_engine::SearchIndexSnapshot::build(&w.app.photos, &canon, &w.app.tag_store, None, 1, 1);
    for (photo, record) in w.app.photos.iter().zip(&snapshot.records) {
        assert_eq!(record.file_type_lower.contains("raw"), raws.contains(&photo.filename.as_str()), "{}", photo.filename);
        assert_eq!(photo_matches_file_type(photo, "raw"), raws.contains(&photo.filename.as_str()), "{}", photo.filename);
    }
}

/// Each part of a search has its own button above the thumbnails, which takes out only that part.
#[test]
fn each_part_of_a_search_has_its_own_button() {
    for filler in [0, 2_100] {
        let mut w = Window::new(&["a.nef", "b.dng", "c.jpg"], filler);
        w.app.mark_photos(&[photo("b.dng").key, photo("c.jpg").key], Some(4), None);
        let settle = |w: &mut Window, wanted: &[&str]| {
            for _ in 0..400 {
                w.frame(vec![]);
                let mut names = w.listed();
                names.sort();
                if names == wanted && w.app.pending_search_epoch.is_none() { return; }
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("{:?}", w.listed());
        };
        w.app.search_query = "type:raw rating:4".into();
        settle(&mut w, &["b.dng"]);
        assert!(w.shows("\u{d7} Type: raw") && w.shows("\u{d7} 4+ stars"), "{:?}", w.texts);
        w.click("\u{d7} 4+ stars");
        settle(&mut w, &["a.nef", "b.dng"]);
        assert_eq!(w.app.search_query, "type:raw");
        w.click("\u{d7} Type: raw");
        for _ in 0..3 { w.frame(vec![]); }
        assert!(w.app.search_query.is_empty() && !w.shows("\u{d7} Type: raw"));
    }
}

/// A smart album shows its rule beside its title, and a rule about stars lights Ratings & Flags.
#[test]
fn a_smart_album_shows_its_rule() {
    let mut w = Window::new(&["a.jpg", "b.jpg"], 0);
    let stars = w.app.album_store.create_smart("Best", "rating:4+", None).unwrap();
    let tags = w.app.album_store.create_smart("Trip", "tag:Lake type:jpg", None).unwrap();
    let count = |w: &Window, text: &str| w.texts.iter().filter(|(t, _)| t == text).count();
    assert!(w.shows("Ratings & Flags"));
    w.app.selected_album_id = Some(stars);
    for _ in 0..3 { w.frame(vec![]); }
    assert_eq!((count(&w, "4+ stars"), w.shows("Ratings & Flags")), (2, false), "{:?}", w.texts);
    assert!(!w.app.marks_filter.is_active());
    w.app.selected_album_id = Some(tags.clone());
    for _ in 0..3 { w.frame(vec![]); }
    assert!(w.shows("Tag: Lake") && w.shows("Type: jpg") && w.shows("Ratings & Flags"), "{:?}", w.texts);
    w.click_and_wait("Tag: Lake");
    assert_eq!(w.app.album_dialog.as_ref().map(|d| (d.rename_id.clone(), d.rule_buf.clone())), Some((Some(tags), "tag:Lake type:jpg".into())));
    w.app.album_dialog = None;
    w.app.selected_album_id = None;
    for _ in 0..3 { w.frame(vec![]); }
    assert!(!w.shows("Tag: Lake"));
}

/// Smart albums can ask for a flag, alone or with stars and words, and follow changes at once.
#[test]
fn a_smart_album_can_ask_for_flags_and_combine_them() {
    let mut w = Window::new(&["lake1.jpg", "lake2.jpg", "lake3.jpg", "city.jpg"], 0);
    let mark = |w: &mut Window, name: &str, stars: u8, flag: PhotoFlag| w.app.mark_photos(&[photo(name).key], Some(stars), Some(flag));
    mark(&mut w, "lake1.jpg", 5, PhotoFlag::Picked);
    mark(&mut w, "lake2.jpg", 5, PhotoFlag::Rejected);
    mark(&mut w, "lake3.jpg", 2, PhotoFlag::Picked);
    mark(&mut w, "city.jpg", 4, PhotoFlag::Picked);
    let open = |w: &mut Window, rule: &str| {
        let id = w.app.album_store.create_smart(rule, rule, None).unwrap();
        w.app.selected_album_id = Some(id);
        for _ in 0..3 { w.frame(vec![]); }
        let mut names = w.grid().0;
        names.sort();
        names
    };
    assert_eq!(open(&mut w, "flag:rejected"), ["lake2.jpg"]);
    assert_eq!(open(&mut w, "flag:not-rejected rating:4"), ["city.jpg", "lake1.jpg"]);
    assert_eq!(open(&mut w, "file:lake rating:4 flag:picked"), ["lake1.jpg"]);
    let has = |w: &Window, text: &str| w.texts.iter().any(|(t, _)| t == text);
    assert!(has(&w, "File: lake") && has(&w, "4+ stars") && has(&w, "Picked"), "{:?}", w.texts);
    assert!(has(&w, "4+ stars \u{b7} Picked") && !has(&w, "Ratings & Flags"), "the button is lit: {:?}", w.texts);
    // The menu marks the album's choices, and one made there takes their place.
    w.click_and_wait("4+ stars \u{b7} Picked");
    let marked = |w: &Window| -> Vec<String> {
        w.texts.iter().filter(|(t, r)| ["Any rating", "3+ stars", "4+ stars", "5 stars", "Any flag", "Picked", "Rejected"].contains(&t.as_str())
            && w.boxes.iter().any(|(b, _)| b.contains_rect(r.shrink(1.0)) && b.height() < 40.0 && b.width() > 120.0))
            .map(|(t, _)| t.clone()).collect()
    };
    assert_eq!(marked(&w), ["4+ stars", "Picked"], "{:?}", w.texts);
    w.click_and_wait("5 stars");
    assert_eq!((w.app.marks_filter.min_rating, w.grid().0), (5, vec!["lake1.jpg".to_string()]));
    w.app.marks_filter = Default::default();
    w.key(egui::Key::Escape);
    for _ in 0..3 { w.frame(vec![]); }
    // More stars put a photo in the open album, and losing its flag takes one out.
    mark(&mut w, "lake3.jpg", 4, PhotoFlag::Picked);
    mark(&mut w, "lake1.jpg", 5, PhotoFlag::None);
    for _ in 0..3 { w.frame(vec![]); }
    assert_eq!(w.grid().0, ["lake3.jpg"]);
    // A tag of two words, in quotes, alone and combined.
    w.app.tag_store.add_tags_to_photos(&[&photo("city.jpg"), &photo("lake2.jpg")], &["Golden Gate".into()]);
    assert_eq!(open(&mut w, "tag:\"golden gate\""), ["city.jpg", "lake2.jpg"]);
    assert_eq!(open(&mut w, "tag:\"golden gate\" flag:picked"), ["city.jpg"]);
    let id = w.app.album_store.create_smart("Last", "file:lake rating:4 flag:picked", None).unwrap();
    // A rule that can't be used is explained and not saved.
    w.app.edit_smart_album(&id);
    w.app.album_dialog.as_mut().unwrap().rule_buf = "flag:blue".into();
    for _ in 0..3 { w.frame(vec![]); }
    w.click_and_wait("Save");
    assert!(w.app.album_dialog.as_ref().unwrap().error.as_ref().is_some_and(|e| e.contains("not-rejected")));
    assert_eq!(w.app.album_store.smart_query(&id), Some("file:lake rating:4 flag:picked"));
}

/// Opening a section makes it as tall as what is in it, not as tall as it last was.
#[test]
fn sections_open_at_the_height_of_their_contents() {
    let mut w = Window::new(&["a.jpg"], 0);
    for i in 0..8 { w.app.album_store.create(&format!("Album {i}")).unwrap(); }
    w.app.config.sidebar_albums_height = 44.0;
    w.app.config.right_info_height = 56.0;
    w.app.config.right_panel_open = true;
    w.app.selected_photo_key = Some(photo("a.jpg").key);
    w.app.selected_photo_keys = [photo("a.jpg").key].into();
    for _ in 0..3 { w.frame(vec![]); }
    for header in ["ALBUMS", "PHOTO INFO"] {
        w.click_and_wait(header);
        w.click_and_wait(header);
    }
    let rows = 9.0 * crate::theme::metrics::ALIST_ROW_HEIGHT;
    let albums = w.app.config.sidebar_albums_height;
    assert!(albums > rows - 20.0 && albums < rows + 30.0, "{albums} for {rows}");
    let info = w.app.config.right_info_height;
    assert!(info > 120.0 && info < 500.0, "{info}");
    // The last row is above the next section, so nothing has to be scrolled to.
    let row = |text: &str| w.texts.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text}: {:?}", w.texts)).1;
    assert!(row("Location").bottom() < row("RECOMMENDED TAGS").top());
    assert!(row("FOLDERS").top() < row("ALBUMS").top() && w.shows("WATCH LIST"));
}

/// A collage and a web page start from the tray, an album and the selected photos.
#[test]
fn collages_and_web_pages_start_from_the_tray_an_album_or_the_selection() {
    let mut w = Window::new(&["a.jpg", "b.jpg", "c.jpg", "a.NEF"], 0);
    w.app.config.pair_raw_jpeg = true;
    let names = |w: &Window| -> Vec<String> { w.app.collage.as_ref().unwrap().photos.iter().map(|p| p.filename.clone()).collect() };
    w.app.hold_photos(&[photo("c.jpg").key, photo("a.jpg").key, photo("a.NEF").key]);
    for _ in 0..3 { w.frame(vec![]); }
    w.click_and_wait("Create");
    w.click_and_wait("Collage...");
    assert_eq!(names(&w), ["c.jpg", "a.jpg"], "in the order held, and a pair only once");
    assert!(w.shows("Collage of 2 Photos") && w.shows("Save Collage..."), "{:?}", w.texts);
    w.click_and_wait("Scattered");
    assert_eq!(w.app.collage.as_ref().unwrap().design.layout, crate::collage::Layout::Scattered);
    // Esc closes an open color picker first, and leaves the collage.
    let more = w.texts.iter().find(|(t, _)| t == "Background").unwrap().1.left_bottom() + egui::vec2(5.0 * 28.0 + 20.0, 16.0);
    w.click_at(more, 1);
    for _ in 0..3 { w.frame(vec![]); }
    assert!(w.shows("U8"), "{:?}", w.texts);
    w.key(egui::Key::Escape);
    assert!(w.app.collage.is_some() && !w.shows("U8"));
    // Keys don't reach the photos behind, and Esc closes only this window.
    w.key(egui::Key::X);
    w.key(egui::Key::Escape);
    assert!(w.app.collage.is_none() && w.app.view_mode == ViewMode::Library);
    assert_eq!(w.app.tag_store.rating_and_flag(&photo("a.jpg")), (0, PhotoFlag::None));

    let id = w.app.album_store.create("Lake trip").unwrap();
    w.app.album_store.add_photos(&id, &[photo("b.jpg").key, photo("a.jpg").key]);
    for _ in 0..3 { w.frame(vec![]); }
    w.app.tray.clear();
    for _ in 0..2 { w.frame(vec![]); }
    let row = w.texts.iter().find(|(t, r)| t.contains("Lake trip") && r.left() < 300.0).expect("the album").0.clone();
    w.click_with(&row, PointerButton::Secondary);
    for _ in 0..3 { w.frame(vec![]); }
    w.click_and_wait("Create");
    w.click_and_wait("Web Page...");
    let dialog = w.app.web_page.as_ref().expect("the choices");
    assert_eq!((dialog.keys.len(), dialog.options.title.as_str()), (2, "Lake trip"));
    w.key(egui::Key::Escape);
    assert!(w.app.web_page.is_none());

    // The page itself, from real files.
    let dir = std::env::temp_dir().join(format!("piccraft_ui_page_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    drop(w);
    let file = dir.join("one.jpg");
    image::RgbImage::new(90, 60).save(&file).unwrap();
    let mut w = viewing(&file);
    let key = w.app.photos[0].key.clone();
    w.app.start_creation(&[key], "One", crate::ui::library_view::Creation::WebPage);
    let (dialog, ctx) = (w.app.web_page.take().unwrap(), w.ctx.clone());
    w.app.make_web_page(dialog, dir.clone(), &ctx);
    for _ in 0..300 { w.frame(vec![]); if w.app.export_run.is_none() { break; } std::thread::sleep(Duration::from_millis(5)); }
    assert!(w.app.status_message.starts_with("Made a web page with 1 photo in "), "{}", w.app.status_message);
    assert!(dir.join("One").join("index.html").is_file());
    drop(w);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_map_asks_first_and_is_grey_without_gps() {
    use crate::ui::map_pane::{NO_GPS_TITLE, NOTICE};
    let dir = std::env::temp_dir().join(format!("piccraft_mapped_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (with, without) = (dir.join("with.jpg"), dir.join("without.jpg"));
    image::RgbImage::new(60, 40).save(&without).unwrap();
    // EXIF holding only a position: 43.5 north, 79.5 west.
    let mut exif = b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x88\x25\0\x04\0\0\0\x01\0\0\0\x1a\0\0\0\0\0\x04".to_vec();
    for (tag, kind, count, value) in [(1u16, 2u16, 2u32, *b"N\0\0\0"), (2, 5, 3, 80u32.to_be_bytes()), (3, 2, 2, *b"W\0\0\0"), (4, 5, 3, 104u32.to_be_bytes())] {
        exif.extend(tag.to_be_bytes());
        exif.extend(kind.to_be_bytes());
        exif.extend(count.to_be_bytes());
        exif.extend(value);
    }
    exif.extend([0; 4]);
    for degrees in [43u32, 79] {
        for part in [degrees, 1, 30, 1, 0, 1] { exif.extend(part.to_be_bytes()); }
    }
    let plain = std::fs::read(&without).unwrap();
    let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE1];
    bytes.extend(((exif.len() + 2) as u16).to_be_bytes());
    bytes.extend(&exif);
    bytes.extend(&plain[2..]);
    std::fs::write(&with, bytes).unwrap();

    let mut w = viewing(&without);
    w.app.config.right_panel_open = true;
    w.settle();
    for _ in 0..300 {
        w.frame(vec![]);
        if w.shows(NO_GPS_TITLE) { break; }
        std::thread::sleep(Duration::from_millis(5));
    }
    w.click_and_wait(NO_GPS_TITLE);
    assert!(w.shows(NO_GPS_TITLE) && !w.shows("Show the Map"), "{:?}", w.texts);
    drop(w);
    let mut w = viewing(&with);
    w.app.config.right_panel_open = true;
    for _ in 0..300 {
        w.frame(vec![]);
        if w.shows("Show the Map") { break; }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(w.shows("Show the Map") && w.texts.iter().any(|(t, _)| t.replace('\n', " ") == NOTICE), "{:?}", w.texts);
    assert!(!w.app.config.show_map && !w.shows("Enlarge"));
    w.click_and_wait("Show the Map");
    assert!(w.app.config.show_map && w.shows("\u{a9} OpenStreetMap contributors"));
    w.click_and_wait("Enlarge");
    assert!(w.app.map.large && w.shows("Map: with.jpg"));
    // Esc closes only the map, and arrows don't move to another photo behind it.
    w.key(egui::Key::Escape);
    assert!(!w.app.map.large && w.app.view_mode == ViewMode::Viewer);
    drop(w);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Editing a pair asks which file, from the thumbnails and in the viewer.
#[test]
fn editing_a_pair_asks_for_the_jpeg_or_the_raw() {
    let mut w = Window::new(&["a.jpg", "a.NEF", "b.jpg"], 0);
    w.click_and_wait("Pair RAW/JPEG");
    assert_eq!(w.app.pairs.visible.len(), 1);
    let (a, title) = (photo("a.jpg").key, "Edit the JPEG or the RAW?");
    w.app.set_single_photo_selection(Some(a.clone()));
    w.key(egui::Key::E);
    w.frame(vec![]);
    assert!(w.shows(title) && w.shows("a.NEF") && w.app.editor.is_none(), "{:?}", w.texts);
    w.key(egui::Key::Escape);
    w.frame(vec![]);
    assert!(!w.shows(title) && w.app.editor.is_none() && w.app.view_mode == ViewMode::Library);
    w.key(egui::Key::E);
    w.frame(vec![]);
    w.click_and_wait("Edit the RAW  (R)");
    let editing = |w: &Window| w.app.editor.as_ref().and_then(|e| e.photo_key().map(str::to_owned));
    assert_eq!(editing(&w), Some(photo("a.NEF").key));
    assert!(w.app.view_mode == ViewMode::Viewer && w.app.viewer.shows_raw_of(&a));

    // Closing doesn't ask. Opening again does, and Enter keeps the one on screen.
    w.click_and_wait("Done");
    assert!(w.app.editor.is_none() && !w.shows(title));
    w.click_and_wait("Edit");
    assert!(w.shows(title));
    w.key(egui::Key::Enter);
    for _ in 0..3 { w.frame(vec![]); }
    assert_eq!(editing(&w), Some(photo("a.NEF").key));
    w.click_and_wait("Done");
    w.key(egui::Key::E);
    w.key(egui::Key::J);
    for _ in 0..3 { w.frame(vec![]); }
    assert_eq!(editing(&w), Some(a));
    w.click_and_wait("Done");

    // A photo by itself, and files that aren't shown as a pair, open at once.
    w.app.set_single_photo_selection(Some(photo("b.jpg").key));
    w.click_and_wait("Edit");
    assert_eq!(editing(&w), Some(photo("b.jpg").key));
}

/// Nothing but the frame asks for the camera settings of the RAW of a pair.
#[test]
fn the_edit_panel_reads_the_camera_settings_of_the_raw_of_a_pair() {
    let file = std::env::temp_dir().join(format!("piccraft_pair_{}.NEF", std::process::id()));
    // Like a RAW, a TIFF with its Exif inside, here after the picture as in a Pixel's DNG.
    std::fs::write(&file, crate::tiff_head::tests::index_at_the_end(&craft_metadata::write_exif(&craft_metadata::Metadata {
        f_number: Some(8.0), focal_length: Some(40.0), exposure_time: Some(1.0 / 125.0), iso: Some(100), ..Default::default()
    }), 3_000_000)).unwrap();
    let mut w = Window::new(&["a.jpg", "a.NEF"], 0);
    let raw = photo("a.NEF").key;
    w.app.photos.iter_mut().find(|p| p.key == raw).unwrap().source = PhotoSource::Disk(file.clone());
    w.click_and_wait("Pair RAW/JPEG");
    w.app.set_single_photo_selection(Some(photo("a.jpg").key));
    w.key(egui::Key::E);
    w.frame(vec![]);
    w.click_and_wait("Edit the RAW  (R)");
    w.settle();
    let editor = w.app.editor.as_ref().unwrap();
    assert_eq!(editor.photo_key(), Some(raw.as_str()));
    assert_eq!(editor.camera_line(), Some("\u{192}8 | 40mm | 1/125 sec | ISO 100"));
    drop(w);
    std::fs::remove_file(&file).unwrap();
}

/// The Inspector shows the JPEG's camera settings, so a frame on a RAW that has none uses them too.
#[test]
fn a_raw_without_camera_settings_uses_those_of_its_jpeg() {
    let dir = std::env::temp_dir().join(format!("piccraft_partner_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.NEF"), b"nothing to read here").unwrap();
    std::fs::write(dir.join("a.jpg"), craft_metadata::write_exif(&craft_metadata::Metadata {
        f_number: Some(8.0), iso: Some(100), ..Default::default()
    })).unwrap();
    let mut w = Window::new(&["a.jpg", "a.NEF"], 0);
    for name in ["a.jpg", "a.NEF"] {
        let key = photo(name).key;
        w.app.photos.iter_mut().find(|p| p.key == key).unwrap().source = PhotoSource::Disk(dir.join(name));
    }
    w.click_and_wait("Pair RAW/JPEG");
    w.app.set_single_photo_selection(Some(photo("a.jpg").key));
    w.key(egui::Key::E);
    w.frame(vec![]);
    w.click_and_wait("Edit the RAW  (R)");
    w.settle();
    let editor = w.app.editor.as_ref().unwrap();
    assert_eq!(editor.photo_key(), Some(photo("a.NEF").key.as_str()));
    assert_eq!(editor.camera_line(), Some("\u{192}8 | ISO 100"));
    drop(w);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Turning the photo keeps its edits, line ends and the photo under a crop can be dragged, and the
/// sliders reset and show clipping.
#[test]
fn turning_keeps_edits_and_lines_crops_and_sliders_can_be_adjusted_by_hand() {
    let dir = std::env::temp_dir().join(format!("piccraft_hands_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("settings")).unwrap();
    let file = dir.join("scene.png");
    image::RgbImage::from_fn(1200, 800, |x, y| image::Rgb([40 + (x / 8) as u8, 60 + (y / 8) as u8, 90])).save(&file).unwrap();
    let mut w = viewing(&file);
    w.app.effects_path = Some(dir.join("settings").join("effects.json"));
    for _ in 0..3 { w.frame(vec![]); }
    let edits = |w: &Window| w.app.editor.as_ref().unwrap().edits().clone();

    // Each zoom button does what it says, however often it is clicked.
    for _ in 0..2 {
        w.click_and_wait("1:1");
        assert!(!w.app.viewer.is_fit() && w.shows("100%"));
    }
    for _ in 0..2 {
        w.click_and_wait("Fit");
        assert!(w.app.viewer.is_fit());
    }

    w.click_and_wait("Edit");
    w.edit_ready();
    // A line, then one end of it moved. The other end stays on the same thing in the photo.
    w.panel(Section::Basic);
    w.click_and_wait("Straighten with Lines");
    w.drag(Pos2::new(900.0, 300.0), Pos2::new(880.0, 560.0));
    w.edit_ready();
    let first = edits(&w).lines[0];
    // The slider shows the line's angle.
    let angle = edits(&w).angle((1200, 800));
    assert!(angle.abs() > 2.0 && w.shows(&format!("{angle:.1}°")), "{angle} {:?}", w.texts);
    // The line is upright now. Its ends are the two circles.
    let shown = |w: &Window, at: [f32; 2]| {
        let area = w.app.editor.as_ref().unwrap().drawn_at;
        let [x, y] = edits(w).from_original(at, (1200, 800));
        area.lerp_inside(Vec2::new(x, y))
    };
    let end = shown(&w, first[1]);
    w.drag(end, end + Vec2::new(30.0, 0.0));
    w.edit_ready();
    let second = edits(&w).lines;
    assert_eq!(second.len(), 1, "moved, not a new line");
    assert!((second[0][0][0] - first[0][0]).abs() < 1e-4 && (second[0][1][0] - first[1][0]).abs() > 0.01, "{first:?} {second:?}");

    // The slider starts from the line's angle and takes over from it.
    let kept = edits(&w);
    let track = w.texts.iter().find(|(t, _)| t == "Straighten").unwrap().1.left_bottom() + egui::vec2(100.0, 10.0);
    w.click_at(track, 1);
    w.edit_ready();
    assert!(edits(&w).lines.is_empty() && edits(&w).straighten != 0.0);
    w.click_and_wait("Undo");
    w.edit_ready();
    assert_eq!(edits(&w), kept);

    // Turned with the button: the edits turn along, and so does Undo.
    w.panel(Section::Light);
    let label = w.texts.iter().find(|(t, _)| t == "Exposure").unwrap().1;
    let slider = label.left_bottom() + egui::vec2(120.0, 10.0);
    w.click_at(slider, 1);
    // Three quarters along is a modest amount, as the slider is gentle near its middle.
    assert!(edits(&w).tune.exposure > 0.05 && edits(&w).tune.exposure < 1.0, "{}", edits(&w).tune.exposure);
    let set = edits(&w);
    w.edit_ready();
    assert_eq!(edits(&w), set, "showing the slider doesn't move it");
    let before = edits(&w);
    w.click_and_wait("Rot R");
    w.edit_ready();
    assert_eq!(edits(&w), before.turned(1));
    w.click_and_wait("Undo");
    assert_eq!(edits(&w).tune.exposure, 0.0);
    assert_eq!(edits(&w).lines.len(), 1);
    w.click_and_wait("Redo");
    w.click_and_wait("Rot L");
    w.edit_ready();
    assert!(edits(&w).tune == before.tune && edits(&w).lines.len() == 1);

    // Alt at a slider shows clipping without changing anything, and a double-click resets.
    let now = edits(&w);
    w.frame(vec![Event::PointerMoved(slider)]);
    w.alt = true;
    for _ in 0..2 { w.frame(vec![]); }
    assert!(w.app.editor.as_ref().unwrap().clipping().is_some());
    w.edit_ready();
    w.alt = false;
    for _ in 0..2 { w.frame(vec![]); }
    assert!(w.app.editor.as_ref().unwrap().clipping().is_none() && edits(&w) == now);
    w.time += 2.0;
    w.click_at(slider, 2);
    assert_eq!(edits(&w).tune.exposure, 0.0);
    w.click_and_wait("Reset All");

    // Moving the photo under a crop: the crop stays where it is on screen.
    w.panel(Section::Basic);
    w.click_and_wait("Crop");
    w.edit_ready();
    w.drag(Pos2::new(900.0, 300.0), Pos2::new(1200.0, 520.0));
    let crop = |w: &Window| w.app.editor.as_ref().unwrap().crop_now();
    let place = |w: &Window| w.app.editor.as_ref().unwrap().drawn_at.lerp_inside(Vec2::new(crop(w)[0], crop(w)[1]));
    let (old, corner) = (crop(&w), place(&w));
    w.drag(Pos2::new(1050.0, 420.0), Pos2::new(1090.0, 440.0));
    assert!(crop(&w)[0] > old[0] && place(&w).x > corner.x + 20.0, "the crop moved");
    w.click_and_wait("The Photo");
    let (old, corner) = (crop(&w), place(&w));
    w.drag(Pos2::new(1050.0, 420.0), Pos2::new(1090.0, 440.0));
    assert!(crop(&w)[0] < old[0] && crop(&w)[1] < old[1] && place(&w).distance(corner) < 1.0, "{old:?} {:?}", crop(&w));
    w.key(egui::Key::Escape);

    // A colour for the frame, picked from the photo.
    w.panel(Section::Frame);
    w.click_and_wait("Border");
    w.edit_ready();
    let more = w.texts.iter().find(|(t, _)| t == "Outer Color").unwrap().1.left_bottom() + egui::vec2(160.0, 16.0);
    w.click_at(more, 1);
    for _ in 0..3 { w.frame(vec![]); }
    assert!(w.shows("Pick from the Photo"), "{:?}", w.texts);
    let numbers = w.texts.iter().find(|(t, _)| t == "U8").expect("starts as 0 to 255").1.center();
    w.click_at(numbers, 1);
    w.frame(vec![]);
    assert!(w.shows("F") && !w.shows("U8"));
    w.time += 2.0;
    w.click_at(numbers, 1);
    w.frame(vec![]);
    assert!(w.shows("U8"));
    // Esc closes the picker and leaves the panel.
    w.key(egui::Key::Escape);
    w.frame(vec![]);
    assert!(!w.shows("Pick from the Photo") && w.app.editor.is_some());
    w.click_at(more, 1);
    for _ in 0..3 { w.frame(vec![]); }
    w.click_and_wait("Pick from the Photo");
    w.time += 2.0;
    w.click_at(Pos2::new(1000.0, 400.0), 1);
    let frame = edits(&w).frame.unwrap();
    // The test photo gets redder to the right and greener downwards, with the same blue everywhere.
    assert!(frame.outer_color[2] == 90 && frame.outer_color[0] > 60 && frame.outer_color[1] > 70, "{:?}", frame.outer_color);
    assert!(w.app.editor.as_ref().unwrap().tool() == crate::ui::photo_editor::Tool::None);

    // A frame is saved and put back on without touching the effects.
    w.click_and_wait("Mat");
    w.click_and_wait("Saved Frames");
    for _ in 0..12 { w.frame(vec![]); }
    w.click_and_wait("Frame name");
    w.frame(vec![Event::Text("Gallery".into())]);
    w.click_and_wait("Save Frame");
    assert!(w.shows("Gallery") && w.shows("Saved Gallery."), "{:?}", w.texts);
    w.click_and_wait("None");
    assert!(edits(&w).frame.is_none());
    w.click_and_wait("Gallery");
    assert!(edits(&w).frame.is_some_and(|f| f.style == crate::photo_edit::FrameStyle::Mat));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The sections open and close by their headers, stay that way for the next photo, and a clicked
/// gray sets Temperature and Tint.
#[test]
fn sections_open_and_close_and_a_gray_can_be_picked() {
    let dir = std::env::temp_dir().join(format!("piccraft_sections_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("warm.png");
    image::RgbImage::from_pixel(600, 400, image::Rgb([150, 130, 112])).save(&file).unwrap();
    let mut w = viewing(&file);
    for _ in 0..3 { w.frame(vec![]); }
    w.click_and_wait("Edit");
    for _ in 0..600 {
        w.frame(vec![]);
        if w.app.editor.as_ref().is_some_and(|e| e.is_ready()) { break; }
        std::thread::sleep(Duration::from_millis(5));
    }
    w.frame(vec![]);
    assert!(w.shows("Crop") && w.shows("LIGHT"), "{:?}", w.texts);
    w.click_and_wait("BASIC FIXES");
    assert!(!w.shows("Crop") && w.shows("Exposure") && w.shows("Blacks"));
    w.click_and_wait("LIGHT");
    w.click_and_wait("COLOR");
    for label in ["Temperature", "Tint", "Vibrance", "Saturation"] { assert!(w.shows(label), "{label}"); }
    assert!(!w.shows("Exposure"));
    w.click_and_wait("COLOR");
    w.click_and_wait("DETAIL");
    for label in ["Sharpen", "Sharpen Radius", "Sharpen Threshold", "Texture", "Clarity", "Dehaze"] { assert!(w.shows(label), "{label}"); }
    w.click_and_wait("DETAIL");
    w.click_and_wait("COLOR");

    w.click_and_wait("Pick a Neutral Gray or White");
    let at = Pos2::new(1000.0, 400.0);
    w.frame(vec![Event::PointerMoved(at)]);
    for pressed in [true, false] {
        w.frame(vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() }]);
    }
    w.frame(vec![]);
    let tune = w.app.editor.as_ref().unwrap().edits().tune;
    assert!(tune.temperature < -0.3, "{tune:?}");
    w.click_and_wait("Reset Color");
    assert!(w.app.editor.as_ref().unwrap().edits().is_none());
    w.click_and_wait("Done");
    w.click_and_wait("Edit");
    for _ in 0..200 {
        w.frame(vec![]);
        if w.app.editor.as_ref().is_some_and(|e| e.is_ready()) { break; }
        std::thread::sleep(Duration::from_millis(5));
    }
    w.frame(vec![]);
    assert!(w.shows("Temperature") && !w.shows("Clarity") && !w.shows("Crop"), "as they were left");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A RAW can start from the camera's picture, for that photo and the next ones, and not the library.
#[test]
fn a_raw_being_edited_can_start_from_the_camera_look() {
    let dir = std::env::temp_dir().join(format!("piccraft_start_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("IMG_1.dng");
    let original = crate::export::tests::dng_with_camera_picture(96, 64, (1200, 800));
    std::fs::write(&file, &original).unwrap();
    let mut w = viewing(&file);
    for _ in 0..3 { w.frame(vec![]); }
    let edits = |w: &Window| w.app.editor.as_ref().unwrap().edits().clone();
    w.click_and_wait("Edit");
    w.edit_ready();
    assert!(edits(&w).is_none() && w.shows("Plain RAW"));
    w.click_and_wait("Camera Look");
    w.edit_ready();
    assert_eq!(edits(&w).camera_start, Some(true));
    assert!(w.shows("The camera's picture is 800 x 1200. An edited copy can't be larger."), "{:?}", w.texts);
    assert!(w.app.config.raw_camera_previews.is_empty() && !w.app.config.use_embedded_raw_previews);
    w.click_and_wait("Undo");
    w.edit_ready();
    assert!(edits(&w).is_none());
    // Opened again, it starts as last chosen, and that is not something to undo or reset.
    w.click_and_wait("Done");
    w.click_and_wait("Edit");
    w.edit_ready();
    assert_eq!(edits(&w).camera_start, Some(true));
    w.panel(Section::Color);
    w.panel(Section::Effects);
    w.click_and_wait("Color");
    w.click_and_wait("Warm");
    w.edit_ready();
    assert_eq!((edits(&w).tune.temperature, edits(&w).effects.iter().flatten().count()), (crate::photo_edit::WARM, 0));
    w.click_and_wait("Reset All");
    assert_eq!((edits(&w).tune.temperature, edits(&w).camera_start), (0.0, Some(true)));
    w.click_and_wait("Plain RAW");
    w.edit_ready();
    assert!(crate::saved_edits::does_nothing(&edits(&w)) && edits(&w).camera_start == Some(false));
    assert_eq!(std::fs::read(&file).unwrap(), original);
    drop(w);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Denoise RAW works in the background, can be stopped, and is one edit whose strength can be changed.
#[test]
fn denoise_raw_is_one_edit_with_a_strength() {
    let dir = std::env::temp_dir().join(format!("piccraft_denoise_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("IMG_1.dng");
    let original = crate::export::tests::dng_of(400, 300, &crate::raw_denoise::tests::noisy_sensor(400, 300), 1);
    std::fs::write(&file, &original).unwrap();
    let mut w = viewing(&file);
    for _ in 0..3 { w.frame(vec![]); }
    let amount = |w: &Window| w.app.editor.as_ref().unwrap().edits().raw_denoise;
    let finish = |w: &mut Window| {
        for _ in 0..3000 {
            w.frame(vec![]);
            if w.app.editor.as_ref().unwrap().denoised() { break; }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(w.app.editor.as_ref().unwrap().denoised(), "{:?}", w.texts);
        w.edit_ready();
    };
    w.click_and_wait("Edit");
    w.edit_ready();
    w.panel(Section::Detail);
    w.click("Denoise RAW");
    w.frame(vec![]);
    assert!(amount(&w) > 0.0);
    finish(&mut w);
    assert!(w.shows("Remove Denoise") && w.shows("Choose a Spot"));
    w.click_and_wait("Remove Denoise");
    w.edit_ready();
    assert!(amount(&w) == 0.0 && w.app.editor.as_ref().unwrap().denoised(), "kept in case it is wanted again");
    w.click_and_wait("Undo");
    w.edit_ready();
    assert!(amount(&w) > 0.0);
    w.click_and_wait("Rot R");
    finish(&mut w);
    assert!(amount(&w) > 0.0, "turning the photo keeps it");
    w.click_and_wait("Reset All");
    assert_eq!(amount(&w), 0.0);
    // Without sensor data to work on there is nothing to press.
    let plain = dir.join("IMG_2.png");
    image::RgbImage::new(60, 40).save(&plain).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), original);
    drop(w);
    let mut w = viewing(&plain);
    for _ in 0..3 { w.frame(vec![]); }
    w.click_and_wait("Edit");
    w.edit_ready();
    w.panel(Section::Detail);
    assert!(w.shows("Noise Reduction") && !w.shows("Denoise RAW"));
    drop(w);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Help says how the three ways of taking out noise work together, and so does the slider.
#[test]
fn help_explains_how_noise_reduction_and_denoise_raw_add_up() {
    use crate::ui::noise_help::{slider_hint, TITLE};
    assert!(slider_hint(true, true).contains("adds to it"));
    assert!(slider_hint(true, false).contains("try Denoise RAW first"));
    assert!(!slider_hint(false, false).contains("Denoise RAW"), "a JPEG has none");

    let (mut w, dir) = viewing_files("noise_help", &["a.dng", "b.dng"], small_raw);
    w.click_and_wait("Edit");
    w.edit_ready();
    w.click("Help");
    w.frame(vec![]);
    w.click_and_wait("Reducing Noise...");
    assert!(w.shows(TITLE) && w.shows("1. Denoise RAW"), "{:?}", w.texts);
    w.key(egui::Key::ArrowRight);
    assert_eq!(w.showing(), "a.dng", "keys don't reach the photos behind it");
    w.key(egui::Key::Escape);
    assert!(!w.shows(TITLE) && w.app.editor.is_some(), "Esc closes only the window");
    w.app.show_shortcuts = true;
    w.key(egui::Key::Escape);
    assert!(!w.app.show_shortcuts && w.app.editor.is_some(), "nor does it with the shortcuts");
    drop(w);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Sharpen is under Detail: off at 0, one step to undo, and kept as before in the photo's edits.
#[test]
fn sharpen_is_under_detail() {
    let dir = std::env::temp_dir().join(format!("piccraft_sharpen_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("lines.png");
    image::RgbImage::from_fn(1200, 800, |x, _| image::Rgb([if x % 40 < 20 { 90 } else { 150 }; 3])).save(&file).unwrap();
    let mut w = viewing(&file);
    for _ in 0..3 { w.frame(vec![]); }
    w.click_and_wait("Edit");
    w.edit_ready();
    w.panel(Section::Detail);
    let sharpen = |w: &Window| w.app.editor.as_ref().unwrap().edits().effects[Effect::Sharpen.index()];
    let slide = |w: &mut Window, name: &str, across: f32| {
        let track = w.texts.iter().find(|(t, _)| t == name).unwrap_or_else(|| panic!("no {name}")).1.left_bottom() + egui::vec2(across, 10.0);
        w.click_at(track, 1);
        w.edit_ready();
    };
    slide(&mut w, "Sharpen Radius", 120.0);
    assert!(sharpen(&w).is_none() && w.app.editor.as_ref().unwrap().edits().is_none(), "nothing to do while it is off");
    slide(&mut w, "Sharpen", 85.0);
    let on = sharpen(&w).expect("on");
    assert!((on[0] - 0.5).abs() < 0.1 && on[1..3] == Effect::Sharpen.start()[1..3], "{on:?}");
    slide(&mut w, "Sharpen Radius", 120.0);
    let wider = sharpen(&w).unwrap();
    assert!(wider[1] > on[1] && wider[0] == on[0], "{wider:?}");

    // Through 0 and back, the radius is still there.
    slide(&mut w, "Sharpen", 1.0);
    assert!(sharpen(&w).is_none() && w.app.editor.as_ref().unwrap().edits().is_none());
    slide(&mut w, "Sharpen", 85.0);
    assert_eq!(sharpen(&w), Some(wider));
    w.click_and_wait("Undo");
    assert!(sharpen(&w).is_none());
    w.click_and_wait("Redo");
    assert_eq!(sharpen(&w), Some(wider));
    w.click_and_wait("Reset Detail");
    assert!(sharpen(&w).is_none());
    drop(w);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Noise reduction has its sliders, and a view at actual size that can be dragged and aimed.
#[test]
fn noise_reduction_shows_the_photo_at_actual_size() {
    let dir = std::env::temp_dir().join(format!("piccraft_noise_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("grainy.png");
    image::RgbImage::from_fn(3000, 2000, |x, y| {
        let n = (x.wrapping_mul(7919) ^ y.wrapping_mul(104_729)).wrapping_mul(2_654_435_761) >> 26;
        image::Rgb([90 + n as u8, 100 + (n / 2) as u8, 120])
    }).save(&file).unwrap();
    let original = std::fs::read(&file).unwrap();
    let mut w = viewing(&file);
    for _ in 0..3 { w.frame(vec![]); }
    w.click_and_wait("Edit");
    w.edit_ready();
    w.panel(Section::Detail);
    assert!(!w.shows("Choose a Spot"), "the full photo is opened only when asked");
    w.click_and_wait("Show Actual Size");
    let seen = |w: &Window| w.app.editor.as_ref().unwrap().noise_seen();
    let look = |w: &mut Window| {
        for _ in 0..1000 {
            w.frame(vec![]);
            if seen(w).is_some() { return; }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("never shown: {:?}", w.texts);
    };
    look(&mut w);
    assert_eq!(seen(&w), Some(([3000, 2000], [0.5, 0.5])));

    // Dragging moves over the photo, pixel for pixel.
    let spot = w.texts.iter().find(|(t, _)| t == "Choose a Spot").unwrap().1.left_top() + egui::vec2(80.0, -80.0);
    w.drag(spot, spot - egui::vec2(60.0, 0.0));
    let at = seen(&w).unwrap().1;
    assert!(at[0] > 0.51 && at[0] < 0.53 && at[1] == 0.5, "{at:?}");
    w.click_and_wait("Choose a Spot");
    let photo = w.app.editor.as_ref().unwrap().drawn_at;
    w.click_at(photo.lerp_inside(Vec2::new(0.25, 0.75)), 1);
    w.frame(vec![]);
    let at = seen(&w).unwrap().1;
    assert!((at[0] - 0.25).abs() < 0.01 && (at[1] - 0.75).abs() < 0.01, "{at:?}");

    // The slider is one edit, and the view stays open while it is in use.
    let track = w.texts.iter().find(|(t, _)| t == "Noise Reduction").unwrap().1.left_bottom() + egui::vec2(85.0, 10.0);
    w.click_at(track, 1);
    w.edit_ready();
    let noise = |w: &Window| w.app.editor.as_ref().unwrap().edits().tune.noise;
    assert!((noise(&w) - 0.5).abs() < 0.1, "{}", noise(&w));
    w.click_and_wait("Undo");
    assert_eq!(noise(&w), 0.0);

    w.click_and_wait("Close View");
    assert!(!w.shows("Choose a Spot") && seen(&w).is_none());
    assert_eq!(std::fs::read(&file).unwrap(), original);
    drop(w);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Each effect is adjusted, reset and removed on its own, and the comparison views change nothing.
#[test]
fn effects_reset_on_their_own_and_the_split_can_be_dragged() {
    use crate::ui::photo_editor::{compare_id, Split};
    let dir = std::env::temp_dir().join(format!("piccraft_compare_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("scene.png");
    image::RgbImage::from_fn(1200, 800, |x, y| image::Rgb([40 + (x / 8) as u8, 60 + (y / 8) as u8, 90]))
        .save(&file).unwrap();
    let mut w = viewing(&file);
    for _ in 0..3 { w.frame(vec![]); }
    let ready = |w: &mut Window| {
        for _ in 0..600 {
            w.frame(vec![]);
            if w.app.editor.as_ref().is_some_and(|e| e.is_ready()) { w.frame(vec![]); return; }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the edit never appeared");
    };
    let edits = |w: &Window| w.app.editor.as_ref().unwrap().edits().clone();
    let compare = |w: &Window| w.app.editor.as_ref().unwrap().compare();
    w.click_and_wait("Edit");
    ready(&mut w);
    w.panel(Section::Effects);
    w.click_and_wait("Color");
    w.click_and_wait("Sepia");
    w.click_and_wait("< Effects");
    w.click_and_wait("Light");
    assert!(w.shows("Glow") && !w.shows("Sharpen"), "it is under Detail");
    w.click_and_wait("Glow");
    let glow = Effect::Glow.index();
    let start = edits(&w).effects[glow].expect("on");
    // A slider's track is just under its name.
    let slider = w.texts.iter().find(|(t, _)| t == "Radius").unwrap().1.left_bottom() + egui::vec2(80.0, 10.0);
    w.frame(vec![Event::PointerMoved(slider)]);
    for pressed in [true, false] {
        w.frame(vec![Event::PointerButton { pos: slider, button: PointerButton::Primary, pressed, modifiers: Default::default() }]);
    }
    ready(&mut w);
    let moved = edits(&w).effects[glow].unwrap();
    assert!(moved[1] != start[1] && moved[0] == start[0], "{moved:?}");
    w.click_and_wait("Reset Effect");
    assert_eq!(edits(&w).effects[glow], Some(start));
    assert!(edits(&w).effects[Effect::Sepia.index()].is_some());

    // The line follows a drag, and the photo stays where it is.
    for (label, split, to) in [("Vertical", Split::Vertical, egui::vec2(150.0, 0.0)), ("Horizontal", Split::Horizontal, egui::vec2(0.0, 100.0))] {
        let icon = w.ctx.read_response(compare_id(split)).expect("above the photo").rect.center();
        assert!(icon.y < 200.0);
        w.frame(vec![Event::PointerMoved(icon)]);
        for pressed in [true, false] {
            w.frame(vec![Event::PointerButton { pos: icon, button: PointerButton::Primary, pressed, modifiers: Default::default() }]);
        }
        ready(&mut w);
        assert_eq!(compare(&w), (split, 0.5, false));
        assert!(w.shows("Before") && w.shows("After"));
        // The words are 15 across and 11 down from the corners of the two sides.
        let word = |name: &str| w.texts.iter().find(|(t, _)| t == name).unwrap().1;
        let (old, new) = (word("Before"), word("After"));
        let from = if split == Split::Vertical {
            Pos2::new((old.left() + new.right()) / 2.0, old.top() + 100.0)
        } else {
            Pos2::new(old.left() + 200.0, new.top() - 11.0)
        };
        let pan = w.app.viewer.pan_offset;
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        w.frame(vec![Event::PointerMoved(from)]);
        w.frame(vec![button(from, true)]);
        for i in 1..=5 { w.frame(vec![Event::PointerMoved(from + to * (i as f32 / 5.0))]); }
        w.frame(vec![button(from + to, false)]);
        assert!(compare(&w).1 > 0.55, "{label} {:?}", compare(&w));
        assert_eq!(w.app.viewer.pan_offset, pan);
    }
    // A click on the one in use turns it off, and there is no third button.
    assert!(w.ctx.read_response(compare_id(Split::Off)).is_none());
    let icon = w.ctx.read_response(compare_id(Split::Horizontal)).unwrap().rect.center();
    w.click_at(icon, 1);
    w.frame(vec![]);
    assert!(compare(&w).0 == Split::Off && !w.shows("Before"));
    w.click_at(icon, 1);
    ready(&mut w);
    assert!(compare(&w).0 == Split::Horizontal && w.shows("Before"));

    // The switch shows the original until it is used again, or something is changed.
    let before = edits(&w);
    w.key(egui::Key::Backslash);
    w.frame(vec![]);
    assert!(compare(&w).2 && w.shows("Showing Original") && !w.shows("Before"));
    w.click_and_wait("Showing Original");
    w.frame(vec![]);
    assert!(!compare(&w).2);
    assert_eq!(edits(&w), before);
    w.key(egui::Key::Backslash);
    w.click_and_wait("Remove Effect");
    w.frame(vec![]);
    assert!(!compare(&w).2 && edits(&w).effects[glow].is_none() && edits(&w).effects[Effect::Sepia.index()].is_some());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The sharp spot, the words on a frame and saved effects, worked by clicking and typing.
#[test]
fn a_spot_can_be_picked_words_typed_and_effects_saved() {
    let dir = std::env::temp_dir().join(format!("piccraft_looks_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("settings")).unwrap();
    let file = dir.join("scene.png");
    image::RgbImage::from_fn(1200, 800, |x, y| image::Rgb([40 + (x / 8) as u8, 60 + (y / 8) as u8, 90]))
        .save(&file).unwrap();
    let mut w = viewing(&file);
    assert!(w.app.effects_path.is_none(), "tests must never open the real list");
    w.app.effects_path = Some(dir.join("settings").join("effects.json"));
    for _ in 0..3 { w.frame(vec![]); }
    let ready = |w: &mut Window| {
        for _ in 0..600 {
            w.frame(vec![]);
            if w.app.editor.as_ref().is_some_and(|e| e.is_ready()) { w.frame(vec![]); return; }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the edit never appeared");
    };
    let edits = |w: &Window| w.app.editor.as_ref().unwrap().edits().clone();
    w.click_and_wait("Edit");
    ready(&mut w);
    w.panel(Section::Effects);
    w.click_and_wait("Soft Focus");
    ready(&mut w);
    w.click_and_wait("Pick the Sharp Spot");
    let spot = Pos2::new(1300.0, 300.0);
    w.frame(vec![Event::PointerMoved(spot)]);
    for pressed in [true, false] {
        w.frame(vec![Event::PointerButton { pos: spot, button: PointerButton::Primary, pressed, modifiers: Default::default() }]);
    }
    let picked = edits(&w).focus.expect("picked");
    assert!(picked[0] > 0.5 && picked[1] < 0.5, "{picked:?}");
    w.click_and_wait("Reset Effect");
    assert!(edits(&w).focus.is_none() && edits(&w).effects[1].is_some());
    w.click_and_wait("< Effects");

    // Letters that are shortcuts elsewhere (E, H, P, X, J and 5) must only be typed.
    w.panel(Section::Frame);
    w.click_and_wait("Instant");
    ready(&mut w);
    w.click_and_wait("First line");
    for c in "exhjp5".chars() {
        let key = egui::Key::from_name(&c.to_uppercase().to_string()).unwrap();
        w.frame(vec![
            Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() },
            Event::Text(c.to_string()),
        ]);
    }
    assert_eq!(edits(&w).frame.unwrap().caption.lines[0], "exhjp5");
    assert!(w.app.editor.is_some() && w.app.tray.keys().is_empty());
    ready(&mut w);
    assert!(w.texts.iter().filter(|(t, _)| t == "exhjp5").count() >= 2, "in the box and on the frame: {:?}", w.texts);
    // All of the typing is one step, even when Undo is clicked straight from the box.
    w.click_and_wait("Undo");
    assert_eq!(edits(&w).frame.unwrap().caption.lines[0], "");
    w.click_and_wait("Redo");
    assert_eq!(edits(&w).frame.unwrap().caption.lines[0], "exhjp5");

    // Saved, then used again after everything was reset and the panel closed.
    w.panel(Section::Saved);
    w.click_and_wait("Name");
    w.frame(vec![Event::Text("Dreamy".into())]);
    w.click_and_wait("Save Effects");
    assert!(w.shows("Saved Dreamy.") && w.shows("Dreamy"), "{:?}", w.texts);
    w.click_and_wait("Done");
    w.click_and_wait("Don't Save");
    w.click_and_wait("Edit");
    ready(&mut w);
    assert!(edits(&w).is_none());
    w.panel(Section::Saved);
    w.click_and_wait("Dreamy");
    ready(&mut w);
    assert!(edits(&w).effects[1].is_some() && edits(&w).frame.is_none());
    w.click_and_wait("x");
    assert!(w.shows("Dreamy"), "deleting asks first");
    w.click_and_wait("Delete");
    assert!(!w.shows("Dreamy") && w.shows("None yet."));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "nothing was written beside the photo");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Coming straight back to a photo must not leave the panel waiting.
#[test]
fn the_panel_opens_again_on_a_photo_it_just_left() {
    let dir = std::env::temp_dir().join(format!("piccraft_back_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("scene.png");
    image::RgbImage::new(600, 400).save(&file).unwrap();
    let mut w = viewing(&file);
    for _ in 0..3 { w.frame(vec![]); }
    w.click_and_wait("Edit");
    let item = w.app.photos.iter().find(|p| w.app.selected_photo_key.as_ref() == Some(&p.key)).unwrap().clone();
    let ctx = w.ctx.clone();
    let tags = &w.app.tag_store;
    let editor = w.app.editor.as_mut().unwrap();
    for _ in 0..3 {
        // Turned and turned back before the worker can look: it only ever sees the last request.
        editor.follow(&item, 1, tags, &ctx);
        editor.follow(&item, 0, tags, &ctx);
        let start = std::time::Instant::now();
        while !editor.is_ready() {
            assert!(start.elapsed() < Duration::from_secs(10), "still waiting");
            editor.follow(&item, 0, tags, &ctx);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn e_edits_the_selected_photo_from_the_thumbnails() {
    let mut w = Window::new(&["a.jpg", "b.jpg"], 0);
    w.key(egui::Key::E);
    assert!(w.app.editor.is_none(), "nothing is selected");
    w.app.set_single_photo_selection(Some(photo("b.jpg").key));
    w.key(egui::Key::E);
    assert!(w.app.editor.is_some() && w.app.view_mode == ViewMode::Viewer);
    assert_eq!(w.app.selected_photo_key.as_deref(), Some(photo("b.jpg").key.as_str()));
    w.key(egui::Key::E);
    assert!(w.app.editor.is_none() && w.app.view_mode == ViewMode::Viewer);
}

/// Another photo starts without the edits of the one before.
#[test]
fn edits_stay_with_their_photo() {
    let mut w = Window::new(&["a.jpg", "b.jpg"], 0);
    w.app.set_single_photo_selection(Some(photo("a.jpg").key));
    w.app.view_mode = ViewMode::Viewer;
    w.app.toggle_editor();
    for _ in 0..3 { w.frame(vec![]); }
    w.app.editor.as_mut().unwrap().show_for_demo("edit-effects");
    w.frame(vec![]);
    assert!(!w.app.editor.as_ref().unwrap().edits().is_none());
    w.key(egui::Key::ArrowRight);
    assert_eq!(w.app.selected_photo_key.as_deref(), Some(photo("b.jpg").key.as_str()));
    w.click_and_wait("Don't Save");
    assert!(w.app.editor.as_ref().unwrap().edits().is_none());
    assert_eq!(w.app.editor.as_ref().unwrap().photo_key(), Some(photo("b.jpg").key.as_str()));
}

/// The viewer on the first of these files, in a new temporary folder. Each is made by the closure.
fn viewing_files(name: &str, files: &[&str], make: impl Fn(&Path)) -> (Window, PathBuf) {
    let dir = std::env::temp_dir().join(format!("piccraft_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in files { make(&dir.join(f)); }
    let mut w = Window::new(&["x.jpg"], 0);
    w.app.tag_store = TagStore::new(true);
    w.app.photos = files.iter().map(|f| crate::scanner::scanned_photo(dir.join(f), std::fs::metadata(dir.join(f)).ok())).collect();
    w.app.refresh_photo_canon_cache();
    w.app.photos_generation += 1;
    w.app.rebuild_tree_structures();
    w.app.update_selected_folder(None);
    w.app.set_single_photo_selection(Some(dir.join(files[0]).to_string_lossy().into_owned()));
    w.app.view_mode = ViewMode::Viewer;
    for _ in 0..3 { w.frame(vec![]); }
    (w, dir)
}

fn dull_scene(file: &Path) {
    image::RgbImage::from_fn(600, 400, |x, y| image::Rgb([(90 + x / 10) as u8, (90 + y / 8) as u8, 110])).save(file).unwrap();
}

impl Window {
    fn saved(&mut self) {
        for _ in 0..1000 {
            self.frame(vec![]);
            if self.app.save_run.is_none() { for _ in 0..4 { self.frame(vec![]); } return; }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the save never finished");
    }

    /// Waits until the edits of a photo that isn't written to are written down by themselves.
    #[track_caller]
    fn kept(&mut self) {
        assert!(self.app.editor.as_ref().unwrap().keeps_itself() && !self.shows("Save"), "{:?}", self.texts);
        for _ in 0..200 {
            self.frame(vec![]);
            if !self.app.editor.as_ref().unwrap().has_changes() { for _ in 0..3 { self.frame(vec![]); } return; }
        }
        panic!("the edits were never kept");
    }

    fn edits(&self) -> crate::photo_edit::Edits {
        self.app.editor.as_ref().unwrap().edits().clone()
    }

    fn showing(&self) -> String {
        Path::new(self.app.selected_photo_key.as_ref().unwrap()).file_name().unwrap().to_string_lossy().into_owned()
    }
}

const ASKED: &str = "Save Your Edits?";

#[test]
fn a_saved_photo_opens_again_with_its_steps_and_can_go_back() {
    let (mut w, dir) = viewing_files("save", &["a.jpg", "b.jpg"], dull_scene);
    let file = dir.join("a.jpg");
    let original = std::fs::read(&file).unwrap();
    let kept = crate::saved_edits::kept_path(&file);
    w.click_and_wait("Edit");
    w.edit_ready();
    assert!(!w.shows("Also save an edited JPEG"), "only for files that aren't written to");
    w.click_and_wait("Auto Contrast");
    w.edit_ready();
    // The crop makes the file another size.
    w.app.editor.as_mut().unwrap().change_for_test(|e| e.crop = Some([0.0, 0.0, 0.5, 1.0]));
    w.edit_ready();
    w.click("Save");
    w.saved();
    assert_eq!(std::fs::read(&kept).unwrap(), original);
    assert_eq!(image::image_dimensions(&file).unwrap(), (300, 400));
    assert_eq!(w.app.photos[0].file_size, std::fs::metadata(&file).unwrap().len(), "the library knows the new file");
    w.edit_ready();
    assert!(w.shows(crate::ui::photo_editor::SAVED), "{:?}", w.texts);

    // Nothing is asked about a saved photo.
    w.key(egui::Key::ArrowRight);
    w.edit_ready();
    // As after a restart: everything comes from the folder's own file.
    w.app.tag_store = TagStore::new(true);
    assert!(!w.shows(ASKED) && w.showing() == "b.jpg" && w.edits().is_none());
    w.key(egui::Key::ArrowLeft);
    w.edit_ready();
    assert!(w.edits().auto_contrast && w.edits().crop.is_some());
    w.panel(Section::History);
    assert!(w.shows("Original") && w.shows("Auto Contrast") && w.shows("Crop  (saved)"), "{:?}", w.texts);

    // Without the crop, the original is drawn and not the smaller file.
    let shape = |w: &Window| { let r = w.app.editor.as_ref().unwrap().drawn_at; r.width() / r.height() };
    assert!((shape(&w) - 0.75).abs() < 0.02, "{}", shape(&w));
    w.click_and_wait("Original");
    w.edit_ready();
    assert!(w.edits().is_none() && (shape(&w) - 1.5).abs() < 0.02, "{}", shape(&w));
    assert!(w.shows(crate::ui::photo_editor::UNSAVED));
    w.click_and_wait("Crop  (saved)");
    w.edit_ready();
    assert!(!w.shows(crate::ui::photo_editor::UNSAVED));

    // The steps can be watched again.
    w.click_and_wait("Replay");
    assert!(w.edits().is_none() && w.shows("Stop"));
    for _ in 0..400 {
        w.frame(vec![]);
        if w.shows("Replay") { break; }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(w.shows("Replay") && w.edits().crop.is_some());

    w.click("Revert to Original");
    w.frame(vec![]);
    w.saved();
    assert_eq!(std::fs::read(&file).unwrap(), original);
    // And the steps are still there.
    w.edit_ready();
    w.panel(Section::History);
    w.click_and_wait("Crop");
    w.edit_ready();
    w.frame(vec![Event::Key { key: egui::Key::S, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }]);
    w.saved();
    assert_eq!((image::image_dimensions(&file).unwrap(), std::fs::read(&kept).unwrap()), ((300, 400), original));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// a.jpg was turned and changed in Picasa. Its original is wide and lies on its side.
fn edited_in_picasa(file: &Path) {
    if !file.ends_with("a.jpg") { return dull_scene(file); }
    let folder = file.with_file_name(".picasaoriginals");
    std::fs::create_dir_all(&folder).unwrap();
    dull_scene(&folder.join("a.jpg"));
    std::fs::write(folder.join(".picasa.ini"), "[a.jpg]\r\nrotate=rotate(3)\r\n").unwrap();
    image::RgbImage::from_pixel(300, 300, image::Rgb([90, 90, 90])).save(file).unwrap();
}

/// Waits until the picture has this shape.
fn shown(w: &mut Window, wanted: f32) -> bool {
    for _ in 0..1000 {
        w.frame(vec![]);
        let r = w.app.editor.as_ref().unwrap().drawn_at;
        if (r.width() / r.height() - wanted).abs() < 0.02 { return true; }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

#[test]
fn picasas_original_is_shown_and_restored_as_a_photo_of_its_own() {
    let (mut w, dir) = viewing_files("picasa_original", &["a.jpg", "b.jpg"], edited_in_picasa);
    let (file, copy) = (dir.join("a.jpg"), dir.join("a_original.jpg"));
    let (grey, theirs) = (std::fs::read(&file).unwrap(), std::fs::read(dir.join(".picasaoriginals/a.jpg")).unwrap());
    let photo = w.app.photos.iter().find(|p| p.filename == "a.jpg").unwrap().clone();
    w.app.tag_store.add_tags_to_photos(&[&photo], &["Lake".into()]);
    w.click_and_wait("Edit");
    w.edit_ready();
    assert!(w.shows("Edited in Picasa") && !w.shows("Show Original") && shown(&mut w, 1.0), "{:?}", w.texts);

    // Showing it is only for looking: no tool does anything meanwhile.
    w.click_and_wait("Show Picasa's Original");
    assert!(shown(&mut w, 2.0 / 3.0) && w.shows("Showing Picasa's original"), "{:?}", w.texts);
    w.click_and_wait("Auto Contrast");
    w.click_and_wait("Crop");
    let editor = w.app.editor.as_ref().unwrap();
    assert!(editor.edits().is_none() && editor.tool() == crate::ui::photo_editor::Tool::None);
    w.click_and_wait("Showing Picasa's Original");
    assert!(shown(&mut w, 1.0));
    w.click_and_wait("Auto Contrast");
    w.edit_ready();
    assert!(w.edits().auto_contrast);

    // Restoring goes on to the new photo, and asks about the edits on this one first.
    w.click_and_wait("Restore Picasa's Original");
    w.frame(vec![]);
    assert!(w.shows(ASKED), "{:?}", w.texts);
    w.click_and_wait("Cancel");
    w.edit_ready();
    assert!(w.showing() == "a.jpg" && w.edits().auto_contrast);
    assert_eq!(std::fs::read(&copy).unwrap(), theirs);
    w.click_and_wait("Undo");
    w.edit_ready();
    // It isn't made twice.
    w.click_and_wait("Restore Picasa's Original");
    w.edit_ready();
    assert!(w.showing() == "a_original.jpg" && shown(&mut w, 2.0 / 3.0), "{} {:?}", w.showing(), w.texts);
    assert!(!dir.join("a_original 2.jpg").exists());
    assert!(!w.shows("Edited in Picasa") && w.shows("Show Original") && w.edits().is_none());
    let made = w.app.photos.iter().find(|p| p.filename == "a_original.jpg").unwrap().clone();
    assert_eq!(w.app.tag_store.tags_for_photo(&made), ["Lake"]);

    // An ordinary photo: a version of it, and a save in its own file.
    w.click_and_wait("Auto Color");
    w.edit_ready();
    w.click_and_wait("Save as New Version");
    w.edit_ready();
    assert!(w.app.photos.iter().any(|p| p.is_version() && p.filename.starts_with("a_original.jpg")), "{}", w.app.status_message);
    assert_eq!(std::fs::read(&copy).unwrap(), theirs);
    w.app.set_single_photo_selection(Some(made.key.clone()));
    w.frame(vec![]);
    w.edit_ready();
    w.click_and_wait("Auto Contrast");
    w.edit_ready();
    w.click("Save");
    w.saved();
    w.edit_ready();
    assert_eq!(image::image_dimensions(&copy).unwrap(), (400, 600));
    assert_eq!(std::fs::read(crate::saved_edits::kept_path(&copy)).unwrap(), theirs);
    // Neither the edited photo nor Picasa's folder was touched.
    assert_eq!((std::fs::read(&file).unwrap(), std::fs::read(dir.join(".picasaoriginals/a.jpg")).unwrap()), (grey, theirs));
    assert!(!crate::saved_edits::kept_path(&file).exists());

    // Back at the edited photo, the button goes to the restored one, though it is edited now.
    w.app.set_single_photo_selection(Some(photo.key.clone()));
    w.frame(vec![]);
    w.edit_ready();
    assert!(w.shows("You restored the untouched original as a_original.jpg."), "{:?}", w.texts);
    w.click_and_wait("Open Restored Original");
    w.edit_ready();
    assert!(w.showing() == "a_original.jpg" && !dir.join("a_original 2.jpg").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_earlier_original_is_drawn_once_it_is_chosen() {
    let (mut w, dir) = viewing_files("earlier_original", &["a.jpg", "b.jpg"], dull_scene);
    let file = dir.join("a.jpg");
    // PicCraft has the original, but another program has changed the photo.
    std::fs::create_dir(dir.join(".PicCraft")).unwrap();
    std::fs::copy(&file, crate::saved_edits::kept_path(&file)).unwrap();
    image::RgbImage::from_pixel(300, 300, image::Rgb([90, 90, 90])).save(&file).unwrap();
    w.click_and_wait("Edit");
    w.edit_ready();
    w.click_and_wait("Use the Earlier Original");
    w.edit_ready();
    let r = w.app.editor.as_ref().unwrap().drawn_at;
    assert!((r.width() / r.height() - 1.5).abs() < 0.02, "{r:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn leaving_a_photo_asks_about_unsaved_edits() {
    let (mut w, dir) = viewing_files("ask", &["a.jpg", "b.jpg"], dull_scene);
    let originals = [std::fs::read(dir.join("a.jpg")).unwrap(), std::fs::read(dir.join("b.jpg")).unwrap()];
    w.click_and_wait("Edit");
    w.edit_ready();
    w.click_and_wait("Auto Contrast");
    w.edit_ready();
    // Cancel goes back to the photo with its edits, and no key reaches what is behind.
    w.key(egui::Key::ArrowRight);
    assert!(w.shows(ASKED), "{:?}", w.texts);
    w.key(egui::Key::ArrowRight);
    w.key(egui::Key::Escape);
    w.edit_ready();
    assert!(!w.shows(ASKED) && w.showing() == "a.jpg" && w.edits().auto_contrast);

    // The same from the Done button, closing PicCraft and going back to the thumbnails.
    w.click_and_wait("Done");
    assert!(w.shows(ASKED));
    w.click_and_wait("Cancel");
    assert!(!w.shows(ASKED) && w.edits().auto_contrast);
    w.app.view_mode = ViewMode::Library;
    for _ in 0..3 { w.frame(vec![]); }
    assert!(w.shows(ASKED));
    w.click_and_wait("Cancel");
    assert!(w.app.view_mode == ViewMode::Viewer && w.edits().auto_contrast && w.showing() == "a.jpg");
    assert!(w.close() == vec!["CancelClose"], "closing waits for the answer");
    w.frame(vec![]);
    assert!(w.shows(ASKED));
    w.click_and_wait("Cancel");
    assert!(!w.shows(ASKED) && w.edits().auto_contrast);
    assert_eq!(std::fs::read(dir.join("a.jpg")).unwrap(), originals[0], "nothing is saved without asking");

    // Save, and then on to the next photo.
    w.key(egui::Key::ArrowRight);
    w.click_in_front("Save");
    w.saved();
    w.edit_ready();
    assert!(!w.shows(ASKED) && w.showing() == "b.jpg" && w.edits().is_none());
    assert_ne!(std::fs::read(dir.join("a.jpg")).unwrap(), originals[0]);

    // Another program changes this one meanwhile.
    w.click_and_wait("Auto Contrast");
    w.edit_ready();
    image::RgbImage::from_pixel(70, 50, image::Rgb([9, 200, 9])).save(dir.join("b.jpg")).unwrap();
    let theirs = std::fs::read(dir.join("b.jpg")).unwrap();
    w.click("Save");
    w.saved();
    assert!(w.shows("Replace the Changed Photo?") && !w.shows("Don't Save"), "{:?}", w.texts);
    assert_eq!(std::fs::read(dir.join("b.jpg")).unwrap(), theirs);
    w.click("Replace");
    w.saved();
    assert_eq!(std::fs::read(dir.join(".PicCraft").join("b.jpg")).unwrap(), theirs);

    // Nothing is left to ask about, so PicCraft closes.
    assert_eq!(w.close(), Vec::<String>::new());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The names in a folder, `.PicCraft` and `.piccraft.json` included.
fn files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

fn small_raw(file: &Path) {
    std::fs::write(file, crate::export::tests::dng_with_camera_picture(1200, 800, (1200, 800))).unwrap();
}

/// PicCraft used to say nothing, so it looked as if the edits had to be saved.
#[test]
fn leaving_an_edited_raw_says_where_its_edits_are() {
    use crate::ui::kept_note::{EXPORT, KEPT_IN, NEVER, STAYS};
    let (mut w, dir) = viewing_files("kept_note", &["a.dng", "b.dng", "c.jpg"], |f| if f.extension().unwrap() == "jpg" { dull_scene(f) } else { small_raw(f) });
    let note = |w: &Window| w.texts.iter().find(|(t, _)| t.contains(KEPT_IN)).map(|(t, _)| t.clone());
    let edit = |w: &mut Window, name: &str, warmer: f32| {
        w.app.view_mode = ViewMode::Viewer;
        w.app.set_single_photo_selection(Some(w.item(name).key));
        w.frame(vec![]);
        if w.app.editor.is_none() { w.click_and_wait("Edit"); }
        w.edit_ready();
        w.app.editor.as_mut().unwrap().change_for_test(|e| e.tune.temperature = warmer);
        w.edit_ready();
    };
    let library = |w: &mut Window| { w.app.view_mode = ViewMode::Library; for _ in 0..4 { w.frame(vec![]); } };

    // Looking says nothing.
    w.click_and_wait("Edit");
    w.edit_ready();
    library(&mut w);
    assert_eq!(note(&w), None);

    // Left at once, before the edits were written down by themselves.
    edit(&mut w, "a.dng", 0.3);
    assert_eq!(note(&w), None, "not while it is being edited");
    library(&mut w);
    assert!(note(&w).is_some_and(|t| t.contains("a.dng")), "{:?}", w.texts);
    w.time += STAYS;
    w.frame(vec![]);
    w.frame(vec![]);
    assert_eq!(note(&w), None, "it goes by itself");

    // The next photo says it about the one before.
    edit(&mut w, "a.dng", 0.5);
    w.key(egui::Key::ArrowRight);
    w.edit_ready();
    assert!(note(&w).is_some_and(|t| t.contains("a.dng")), "{:?}", w.texts);
    w.click_in_front(EXPORT);
    w.frame(vec![]);
    assert_eq!(w.app.custom_export_dialog.as_ref().unwrap().keys, [w.item("a.dng").key]);
    w.app.custom_export_dialog = None;
    w.frame(vec![]);
    assert_eq!(note(&w), None);

    // Nothing to say once the edits are gone.
    edit(&mut w, "a.dng", 0.0);
    library(&mut w);
    assert!(note(&w).is_none() && w.saved_edits("a.dng").tune.temperature == 0.0);

    // A turn of "Don't show this again" lasts.
    edit(&mut w, "b.dng", 0.4);
    library(&mut w);
    w.click_in_front(NEVER);
    w.frame(vec![]);
    assert!(note(&w).is_none() && serde_json::to_string(&w.app.config).unwrap().contains("\"hide_kept_note\":true"));
    edit(&mut w, "b.dng", 0.6);
    library(&mut w);
    assert!(note(&w).is_none() && w.saved_edits("b.dng").tune.temperature == 0.6);
    assert!(!serde_json::to_string(&AppConfig::default()).unwrap().contains("hide_kept_note"));
    drop(w);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Each edit used to blank the thumbnail until a new one was drawn, which takes seconds with Denoise
/// RAW, and to forget the photo's size, so that a zoomed-in photo jumped.
#[test]
fn nothing_blinks_or_jumps_while_a_raw_is_edited() {
    let noisy = crate::export::tests::dng_of(3000, 2000, &crate::raw_denoise::tests::noisy_sensor(3000, 2000), 1);
    let (mut w, dir) = viewing_files("steady", &["a.dng", "b.dng"], |f| std::fs::write(f, &noisy).unwrap());
    let strip = |w: &Window| w.pictures.iter().filter(|(_, r)| r.height() < 120.0 && r.min.y > w.size.y * 0.7).map(|(id, r)| (*id, r.center().x)).collect::<Vec<_>>();
    w.click_and_wait("Edit");
    w.edit_ready();
    w.until("the strip never filled", |w| strip(w).len() == 2);
    w.app.viewer.set_1to1();
    for _ in 0..5 { w.frame(vec![]); }
    let at = w.app.editor.as_ref().unwrap().drawn_at;
    let before = strip(&w);
    assert!(at.width() > 2000.0, "zoomed in: {at:?}");

    for edit in [|e: &mut crate::photo_edit::Edits| e.tune.temperature = 0.3, |e: &mut crate::photo_edit::Edits| e.raw_denoise = 0.5] {
        w.app.editor.as_mut().unwrap().change_for_test(edit);
        let ready = |w: &Window| { let e = w.app.editor.as_ref().unwrap(); e.is_ready() && !e.has_changes() };
        let mut after = 0;
        for _ in 0..1500 {
            w.frame(vec![]);
            assert_eq!(strip(&w).len(), 2, "the strip went blank");
            assert!(w.texts.iter().any(|(t, _)| t.contains("3000×2000")), "the size was forgotten");
            let now = w.app.editor.as_ref().unwrap().drawn_at;
            assert!((now.min - at.min).length().max((now.max - at.max).length()) < 1.0, "the photo jumped from {at:?} to {now:?}");
            if ready(&w) { after += 1; }
            if after > 40 { break; }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(after > 40, "the edit was never kept");
    }
    assert_ne!(strip(&w)[0].0, before[0].0, "the strip shows the edits");
    assert_eq!(strip(&w)[1].0, before[1].0);
    assert!(w.app.held.is_some(), "its new thumbnail waits");

    // Leaving it draws the thumbnail, and the last picture stays until that is ready.
    let shown = strip(&w)[0].0;
    w.key(egui::Key::ArrowRight);
    for _ in 0..1500 {
        w.frame(vec![]);
        assert_eq!(strip(&w).len(), 2, "the strip went blank after leaving the photo");
        if strip(&w)[0].0 != shown { break; }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(strip(&w)[0].0 != shown && w.app.held.is_none(), "the new thumbnail never came");
    drop(w);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_raw_keeps_its_edits_as_they_are_made_and_gets_no_picture_files() {
    use crate::disk_cache::ImageTier;
    let (mut w, dir) = viewing_files("keep_raw", &["a.dng", "b.dng"], small_raw);
    let original = std::fs::read(dir.join("a.dng")).unwrap();
    let saved_crop = |w: &mut Window| w.saved_edits("a.dng").crop;
    w.click_and_wait("Edit");
    w.edit_ready();
    w.settle();
    w.settle();
    assert!(!w.shows("Save") && !w.shows("Also save an edited JPEG") && w.shows(crate::ui::photo_editor::KEPT), "{:?}", w.texts);
    w.key(egui::Key::ArrowRight);
    w.edit_ready();
    w.key(egui::Key::ArrowLeft);
    w.edit_ready();
    assert_eq!(files_in(&dir), ["a.dng", "b.dng"], "looking writes nothing");

    w.app.editor.as_mut().unwrap().change_for_test(|e| e.crop = Some([0.0, 0.0, 0.5, 1.0]));
    w.edit_ready();
    assert_eq!(saved_crop(&mut w), None, "not at once");
    w.kept();
    assert_eq!(files_in(&dir), [".piccraft.json", "a.dng", "b.dng"]);
    // The thumbnails and the viewer draw it from the steps.
    for tier in [ImageTier::Thumbnail, ImageTier::Preview, ImageTier::Original] {
        assert_eq!(w.picture("a.dng", tier).0, Some((400, 1200)), "{tier:?}: the RAW stands, 800 x 1200");
    }

    // A turn afterwards turns the edits, and the panel still draws the whole RAW without them.
    w.key(egui::Key::ArrowRight);
    w.edit_ready();
    w.key(egui::Key::ArrowLeft);
    w.app.rotate_current_photo(1);
    w.edit_ready();
    assert_eq!(w.edits().crop, Some([0.0, 0.0, 1.0, 0.5]));
    assert!(w.is_wide("a.dng"));
    w.panel(Section::History);
    w.click_and_wait("Original");
    w.edit_ready();
    let r = w.app.editor.as_ref().unwrap().drawn_at;
    assert!((r.width() / r.height() - 1.5).abs() < 0.02, "{r:?}");
    w.kept();
    assert_eq!(w.picture("a.dng", ImageTier::Preview).0, Some((800, 1200)));

    // Leaving before it was written down asks nothing and loses nothing.
    w.app.editor.as_mut().unwrap().change_for_test(|e| e.tune.exposure = 0.7);
    w.edit_ready();
    w.key(egui::Key::ArrowRight);
    w.edit_ready();
    assert!(!w.shows(ASKED) && w.showing() == "b.dng", "{:?}", w.texts);
    w.key(egui::Key::ArrowLeft);
    w.edit_ready();
    w.app.editor.as_mut().unwrap().change_for_test(|e| e.tune.contrast = 0.2);
    w.edit_ready();
    w.click_and_wait("Done");
    assert!(!w.shows(ASKED) && w.app.editor.is_none());
    w.click_and_wait("Edit");
    w.edit_ready();
    w.app.editor.as_mut().unwrap().change_for_test(|e| e.tune.shadows = 0.3);
    w.edit_ready();
    assert_eq!(w.close(), Vec::<String>::new());

    // As after a restart, with nothing in the cache.
    drop(w);
    let mut w = viewing(&dir.join("a.dng"));
    for _ in 0..3 { w.frame(vec![]); }
    w.app.tag_store = TagStore::new(true);
    let e = w.saved_edits("a.dng");
    assert_eq!((e.tune.exposure, e.tune.contrast, e.tune.shadows, e.crop), (0.7, 0.2, 0.3, None));
    w.click_and_wait("Edit");
    w.edit_ready();
    assert_eq!(w.edits(), e);
    let job = w.app.picture_job(&w.item("a.dng"));
    let (copy, _) = crate::export::picture_for_page(&job, crate::export::FULL_SIZE).unwrap();
    assert_eq!((copy.width(), copy.height()), (1200, 800));
    assert_eq!((std::fs::read(dir.join("a.dng")).unwrap(), files_in(&dir)), (original, vec![".piccraft.json".to_string(), "a.dng".into(), "b.dng".into()]));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn edits_that_cannot_be_kept_are_asked_about() {
    let (mut w, dir) = viewing_files("keep_fails", &["a.dng", "b.dng"], small_raw);
    // Nothing can be written where a folder has the file's name.
    let blocked = dir.join(".piccraft.json");
    std::fs::create_dir_all(blocked.join("in the way")).unwrap();
    w.click_and_wait("Edit");
    w.edit_ready();
    w.app.editor.as_mut().unwrap().change_for_test(|e| e.tune.exposure = 0.7);
    w.edit_ready();
    for _ in 0..30 { w.frame(vec![]); }
    assert!(w.shows("Your edits could not be kept") && !w.shows(crate::ui::photo_editor::KEPT), "{:?}", w.texts);
    w.key(egui::Key::ArrowRight);
    for _ in 0..3 { w.frame(vec![]); }
    assert!(w.shows(ASKED), "{:?}", w.texts);
    // Once it can be written again, trying again keeps them.
    std::fs::remove_dir_all(&blocked).unwrap();
    w.click_in_front("Save");
    w.edit_ready();
    assert!(!w.shows(ASKED) && w.showing() == "b.dng", "{:?}", w.texts);
    assert_eq!(w.saved_edits("a.dng").tune.exposure, 0.7);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_edit_panel_says_what_a_raw_is_edited_from() {
    use crate::ui::photo_editor::{FROM_CAMERA, FROM_SENSOR};
    let (mut w, dir) = viewing_files("from_what", &["a.dng", "b.NEF", "c.jpg"], |file| match file.extension().and_then(|e| e.to_str()) {
        Some("jpg") => dull_scene(file),
        Some("NEF") => {
            // Sensor data of a kind PicCraft does not know, as Nikon's High Efficiency is.
            let mut raw = crate::export::tests::dng_with_camera_picture(1200, 800, (1200, 800));
            let entry = (0..usize::from(raw[8])).map(|i| 10 + i * 12).find(|at| raw[*at..at + 2] == 277u16.to_le_bytes()).expect("samples per pixel");
            raw[entry + 8..entry + 10].copy_from_slice(&2u16.to_le_bytes());
            std::fs::write(file, raw).unwrap();
        }
        _ => small_raw(file),
    });
    w.click_and_wait("Edit");
    w.edit_ready();
    assert!(w.shows(FROM_SENSOR) && !w.shows(FROM_CAMERA) && w.shows("Start from"), "{:?}", w.texts);
    w.click_and_wait("Camera Look");
    w.edit_ready();
    assert!(w.shows(FROM_CAMERA) && !w.shows(FROM_SENSOR) && w.shows("Camera Look is chosen for this photo."), "{:?}", w.texts);
    w.click_and_wait("Use the RAW Data");
    w.edit_ready();
    assert!(w.shows(FROM_SENSOR) && !w.shows("Use the RAW Data"));

    // There is nothing to switch to.
    w.key(egui::Key::ArrowRight);
    w.edit_ready();
    assert_eq!(w.showing(), "b.NEF");
    assert!(w.shows(FROM_CAMERA) && !w.shows("Use the RAW Data") && !w.shows("Start from"), "{:?}", w.texts);
    assert!(w.texts.iter().any(|(t, _)| t.starts_with("PicCraft can't read this RAW's sensor data")), "{:?}", w.texts);
    w.key(egui::Key::ArrowRight);
    w.edit_ready();
    assert!(w.showing() == "c.jpg" && !w.shows(FROM_CAMERA) && !w.shows(FROM_SENSOR), "only for RAWs");
    std::fs::remove_dir_all(&dir).unwrap();
}

impl Window {
    /// Waits until the background look at the NEFs on screen has ended.
    fn nefs_looked_at(&mut self) {
        for _ in 0..20 { self.frame(vec![]); std::thread::sleep(Duration::from_millis(10)); }
    }
}

#[test]
fn a_high_efficiency_nef_opens_the_advice_once() {
    use crate::ui::nef_help::{DOWNLOAD, LATER, TITLE};
    use crate::ui::photo_editor::EDIT_RAW_DATA;
    let (mut w, dir) = viewing_files("he_nef", &["a.jpg", "b.NEF", "c.NEF"], |file| match file.extension().and_then(|e| e.to_str()) {
        Some("NEF") => std::fs::write(file, crate::export::tests::high_efficiency_nef((1200, 800))).unwrap(),
        _ => dull_scene(file),
    });
    let original = std::fs::read(dir.join("b.NEF")).unwrap();
    w.nefs_looked_at();
    assert!(!w.shows(TITLE), "a JPEG is open");
    w.key(egui::Key::ArrowRight);
    w.nefs_looked_at();
    assert!(w.shows(TITLE) && w.shows(DOWNLOAD) && w.showing() == "b.NEF", "{:?}", w.texts);
    assert!(w.texts.iter().any(|(t, _)| t.contains("such as b.NEF")), "{:?}", w.texts);
    // Keys don't reach the photos behind it.
    w.key(egui::Key::ArrowRight);
    assert_eq!(w.showing(), "b.NEF");
    w.click_in_front(DOWNLOAD);
    for _ in 0..3 { w.frame(vec![]); }
    assert!(w.shows(TITLE), "it says what happens next");
    w.click_in_front(LATER);
    w.nefs_looked_at();
    assert!(!w.shows(TITLE));
    w.key(egui::Key::ArrowRight);
    w.nefs_looked_at();
    assert!(!w.shows(TITLE) && w.showing() == "c.NEF", "only once");

    // The Edit panel opens it again.
    w.click_and_wait("Edit");
    w.edit_ready();
    assert!(!w.shows(TITLE) && w.shows(crate::ui::photo_editor::FROM_CAMERA), "{:?}", w.texts);
    w.click_and_wait(EDIT_RAW_DATA);
    assert!(w.shows(TITLE) && w.texts.iter().any(|(t, _)| t.contains("such as c.NEF")), "{:?}", w.texts);
    assert!(w.shows("Close") && !w.shows(LATER), "it was asked for");
    w.key(egui::Key::Escape);
    assert!(!w.shows(TITLE) && w.shows(EDIT_RAW_DATA), "Esc closes only the window: {:?}", w.texts);
    assert_eq!(std::fs::read(dir.join("b.NEF")).unwrap(), original);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// High Efficiency NEFs and JPEGs in the viewer, and a pretend converter that counts its runs.
fn viewing_nefs(name: &str, files: &[&str], works: bool) -> (Window, PathBuf, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    let (mut w, dir) = viewing_files(name, files, |file| match file.extension().and_then(|e| e.to_str()) {
        Some("NEF") => std::fs::write(file, crate::export::tests::high_efficiency_nef((1200, 800))).unwrap(),
        _ => dull_scene(file),
    });
    let runs = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = runs.clone();
    let converter: crate::dng_convert::Converter = std::sync::Arc::new(move |raw: &Path, folder: &Path| {
        count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if !works { return Err("The pretend converter refused".into()); }
        small_raw(&folder.join(raw.with_extension("dng").file_name().unwrap()));
        Ok(())
    });
    w.app.dng_converter = Box::new(move || Some(converter.clone()));
    (w, dir, runs)
}

impl Window {
    #[track_caller]
    fn until(&mut self, what: &str, done: impl Fn(&Window) -> bool) {
        for _ in 0..1500 {
            self.frame(vec![]);
            if done(self) { for _ in 0..3 { self.frame(vec![]); } return; }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("{what}: {:?}", self.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
    }
}

#[test]
fn editing_a_high_efficiency_nef_converts_it_and_goes_on_with_the_dng() {
    use crate::ui::photo_editor::{CONVERTING, FROM_SENSOR};
    let (mut w, dir, runs) = viewing_nefs("dng_edit", &["a.NEF", "b.NEF"], true);
    let nef = w.item("a.NEF");
    let original = std::fs::read(dir.join("a.NEF")).unwrap();
    w.app.tag_store.add_tags_to_photos(&[&nef], &["Harbour".to_string()]);
    w.app.tag_store.set_rating_and_flag(&nef, Some(4), Some(crate::tags::PhotoFlag::Picked));
    w.app.tag_store.set_caption(&nef, "At dawn");
    w.app.album_store = crate::albums::AlbumStore::load_from(None);
    let album = w.app.album_store.create("Boats").unwrap();
    w.app.album_store.add_photos(&album, &[nef.key.clone()]);
    w.nefs_looked_at();
    assert!(!w.shows(crate::ui::nef_help::TITLE), "the converter is there");
    assert_eq!(runs.load(std::sync::atomic::Ordering::SeqCst), 0, "looking at it converts nothing");

    w.click_and_wait("Edit");
    w.edit_ready();
    assert!(w.shows(CONVERTING), "{:?}", w.texts);
    // Edits made in the meantime go along.
    w.app.editor.as_mut().unwrap().change_for_test(|e| e.tune.exposure = 0.4);
    w.until("the DNG never opened", |w| w.showing() == "a.dng");
    w.edit_ready();
    assert!(w.shows(FROM_SENSOR) && !w.shows(CONVERTING), "{:?}", w.texts);
    assert_eq!(w.edits().tune.exposure, 0.4);
    // It asks about the NEF, and keeps it unless told otherwise.
    assert!(w.shows(crate::ui::nef_after::TITLE), "{:?}", w.texts);
    w.key(egui::Key::ArrowRight);
    assert_eq!(w.showing(), "a.dng", "keys don't reach the photos behind it");
    w.key(egui::Key::Enter);
    assert!(!w.shows(crate::ui::nef_after::TITLE) && !w.app.config.converted_nef_always);
    let dng = w.item("a.dng");
    assert_eq!(w.app.tag_store.tags_for_photo(&dng), ["Harbour"]);
    assert_eq!(w.app.tag_store.rating_and_flag(&dng), (4, crate::tags::PhotoFlag::Picked));
    assert_eq!(w.app.tag_store.caption_for_photo(&dng), "At dawn");
    assert!(w.app.album_store.contains(&album, &dng.key) && w.app.album_store.contains(&album, &nef.key));
    assert_eq!((std::fs::read(dir.join("a.NEF")).unwrap(), files_in(&dir)), (original, vec![".piccraft.json".to_string(), "a.NEF".into(), "a.dng".into(), "b.NEF".into()]));

    // Going back to the NEF uses the DNG that is there, and leaves what was done to it since.
    w.app.editor.as_mut().unwrap().change_for_test(|e| e.tune.exposure = 0.8);
    w.kept();
    w.app.set_single_photo_selection(Some(nef.key.clone()));
    w.until("the DNG never opened again", |w| w.showing() == "a.dng");
    w.edit_ready();
    assert_eq!((w.edits().tune.exposure, runs.load(std::sync::atomic::Ordering::SeqCst)), (0.8, 1));
    assert!(!w.shows(crate::ui::nef_after::TITLE), "nothing was converted");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A search for "NEF" leaves the DNG out, and the viewer went to the first photo it found.
#[test]
fn the_dng_opens_in_the_nefs_place_in_a_search_for_nefs() {
    use crate::ui::photo_editor::FROM_SENSOR;
    for (name, more) in [("dng_search", 0), ("dng_search_large", 2_500)] {
        let (mut w, dir, runs) = viewing_nefs(name, &["a.NEF", "b.NEF", "c.NEF"], true);
        // A large library is searched in the background.
        for i in 0..more {
            let mut other = photo(&format!("other_{i}.jpg"));
            other.folder_key = r"D:\Pictures\Other".into();
            other.key = format!(r"D:\Pictures\Other\other_{i}.jpg");
            other.source = PhotoSource::Disk(other.key.clone().into());
            w.app.photos.push(other);
        }
        w.app.refresh_photo_canon_cache();
        w.app.photos_generation += 1;
        // RAW Settings shows the camera's picture for NEFs, which doesn't stop the conversion.
        w.app.config.raw_camera_previews.insert("NEF".into(), true);
        w.app.image_cache.set_camera_previews(crate::raw_settings::CameraPreviews::from_config(&w.app.config));
        w.app.search_query = "nef".into();
        w.until("the search never ended", |w| w.app.cached_filtered_indices.len() == 3);
        w.app.set_single_photo_selection(Some(w.item("b.NEF").key));
        for _ in 0..3 { w.frame(vec![]); }
        w.click_and_wait("Edit");
        w.edit_ready();
        w.app.editor.as_mut().unwrap().change_for_test(|e| e.tune.exposure = 0.4);
        w.until("the DNG never opened", |w| w.app.editor.as_ref().unwrap().item().is_some_and(|p| p.filename != "b.NEF"));
        assert_eq!(w.app.editor.as_ref().unwrap().item().unwrap().filename, "b.dng", "{name}");
        // It stays, also once the search has run again.
        for _ in 0..60 { w.frame(vec![]); std::thread::sleep(Duration::from_millis(10)); }
        w.edit_ready();
        assert!(w.showing() == "b.dng" && w.shows(FROM_SENSOR), "{name}: {:?}", w.texts);
        assert_eq!((w.edits().tune.exposure, w.edits().camera_start), (0.4, Some(false)));
        let listed: Vec<&str> = w.app.cached_filtered_indices.iter().map(|&i| w.app.photos[i].filename.as_str()).collect();
        assert_eq!(listed, ["a.NEF", "b.NEF", "b.dng", "c.NEF"], "{name}");
        // Nor does it jump when the NEF goes.
        w.click_in_front(crate::model::ConvertedNef::PicCraftFolder.label());
        w.frame(vec![]);
        w.click_in_front("OK");
        for _ in 0..60 { w.frame(vec![]); std::thread::sleep(Duration::from_millis(10)); }
        w.edit_ready();
        assert!(w.showing() == "b.dng" && w.shows(FROM_SENSOR), "{name}: {:?}", w.texts);
        let listed: Vec<&str> = w.app.cached_filtered_indices.iter().map(|&i| w.app.photos[i].filename.as_str()).collect();
        assert_eq!(listed, ["a.NEF", "b.dng", "c.NEF"], "{name}");
        assert_eq!(runs.load(std::sync::atomic::Ordering::SeqCst), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn a_converted_nef_stays_paired_with_its_jpeg_until_it_is_moved_away() {
    use crate::model::ConvertedNef;
    use crate::ui::nef_after::{ALWAYS, TITLE};
    use crate::ui::photo_editor::FROM_SENSOR;
    let (mut w, dir, runs) = viewing_nefs("dng_pair", &["a.NEF", "a.jpg", "b.NEF", "c.NEF"], true);
    let original = std::fs::read(dir.join("a.NEF")).unwrap();
    w.app.config.pair_raw_jpeg = true;
    w.app.photos_generation += 1;
    w.app.set_single_photo_selection(Some(w.item("a.jpg").key));
    for _ in 0..5 { w.frame(vec![]); }
    w.click_and_wait("Edit");
    w.key(egui::Key::R);
    w.until("the DNG never opened", |w| w.shows(FROM_SENSOR));
    // The DNG is a photo of its own.
    assert_eq!((w.showing(), w.app.editor.as_ref().unwrap().item().unwrap().filename.as_str()), ("a.dng".to_string(), "a.dng"));
    assert_eq!(w.app.pairs.visible[&w.item("a.jpg").key], w.item("a.NEF").key);

    // Its choice is remembered for the next time, which asks again.
    assert!(w.shows(TITLE));
    w.click_in_front(ConvertedNef::PicCraftFolder.label());
    w.frame(vec![]);
    w.click_in_front("OK");
    w.edit_ready();
    assert!(!w.shows(TITLE) && w.shows(FROM_SENSOR), "{:?}", w.texts);
    assert_eq!(files_in(&dir), [".PicCraft", "a.dng", "a.jpg", "b.NEF", "c.NEF"]);
    assert_eq!(std::fs::read(dir.join(".PicCraft").join("a.NEF")).unwrap(), original);
    assert!(!w.app.photos.iter().any(|p| p.filename == "a.NEF"));
    // Only now is the DNG the JPEG's RAW, and it stays on screen.
    assert_eq!(w.app.pairs.visible[&w.item("a.jpg").key], w.item("a.dng").key);
    assert_eq!(w.app.editor.as_ref().unwrap().item().unwrap().filename, "a.dng");

    w.app.set_single_photo_selection(Some(w.item("b.NEF").key));
    w.until("it never asked again", |w| w.shows(TITLE));
    assert_eq!(w.app.nef_after[0].choice, ConvertedNef::PicCraftFolder);
    w.click_in_front(ALWAYS);
    w.frame(vec![]);
    w.click_in_front("OK");
    w.edit_ready();
    assert!(w.app.config.converted_nef_always && dir.join(".PicCraft").join("b.NEF").is_file());

    // From then on it doesn't ask.
    w.app.set_single_photo_selection(Some(w.item("c.NEF").key));
    w.until("the third never opened", |w| w.app.editor.as_ref().unwrap().item().is_some_and(|p| p.filename == "c.dng"));
    w.edit_ready();
    assert!(!w.shows(TITLE) && w.showing() == "c.dng", "{:?}", w.texts);
    assert_eq!((files_in(&dir.join(".PicCraft")), runs.load(std::sync::atomic::Ordering::SeqCst)), (vec!["a.NEF".to_string(), "b.NEF".into(), "c.NEF".into()], 3));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The Recycle Bin is only pretended here.
#[test]
fn deleting_a_converted_nef_leaves_its_dng_and_jpeg() {
    use crate::ui::photo_editor::FROM_SENSOR;
    let (mut w, dir, _) = viewing_nefs("dng_delete", &["a.NEF", "b.jpg", "a.jpg"], true);
    w.app.set_single_photo_selection(Some(w.item("a.NEF").key));
    for _ in 0..5 { w.frame(vec![]); }
    w.click_and_wait("Edit");
    w.until("the DNG never opened", |w| w.shows(FROM_SENSOR));
    w.key(egui::Key::Escape);
    assert!(!w.shows(crate::ui::nef_after::TITLE) && dir.join("a.NEF").is_file(), "Esc changes nothing");
    let nef = w.item("a.NEF").key;
    assert_eq!(w.app.pairs.trash_targets(&[nef.clone()]).0, [nef.clone()], "only the NEF is deleted");

    let (tx, rx) = std::sync::mpsc::channel();
    w.app.trash_rx = Some(rx);
    std::fs::remove_file(dir.join("a.NEF")).unwrap();
    tx.send(TrashMsg::Done(vec![(nef, "a.NEF".into(), Ok(()))], None)).unwrap();
    for _ in 0..10 { w.frame(vec![]); }
    w.edit_ready();
    assert!(w.showing() == "a.dng" && w.shows(FROM_SENSOR), "{:?}", w.texts);
    let mut names: Vec<&str> = w.app.photos.iter().map(|p| p.filename.as_str()).collect();
    names.sort();
    assert_eq!(names, ["a.dng", "a.jpg", "b.jpg"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_nef_that_can_not_be_converted_says_why_and_passing_by_converts_nothing() {
    use crate::ui::photo_editor::{CONVERTING, FROM_CAMERA};
    let (mut w, dir, runs) = viewing_nefs("dng_fails", &["a.NEF", "b.NEF"], false);
    let ran = |n: usize| assert_eq!(runs.load(std::sync::atomic::Ordering::SeqCst), n);
    w.click_and_wait("Edit");
    w.edit_ready();
    w.key(egui::Key::ArrowRight);
    w.until("it never gave up", |w| w.shows("Try Again"));
    ran(1);
    assert!(w.showing() == "b.NEF" && w.shows(FROM_CAMERA) && !w.shows(CONVERTING), "{:?}", w.texts);
    assert!(w.texts.iter().any(|(t, _)| t.replace('\n', " ").contains("The pretend converter refused")), "{:?}", w.texts);
    // It isn't tried over and over, but can be.
    std::thread::sleep(Duration::from_millis(1100));
    for _ in 0..5 { w.frame(vec![]); }
    ran(1);
    w.click_and_wait("Try Again");
    w.until("it never gave up again", |w| w.shows("Try Again"));
    ran(2);
    assert_eq!(files_in(&dir), ["a.NEF", "b.NEF"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn high_efficiency_nefs_are_found_in_a_folder_of_pairs() {
    use crate::ui::nef_help::TITLE;
    for (name, make, expected) in [
        ("he_folder", crate::export::tests::high_efficiency_nef as fn((u32, u32)) -> Vec<u8>, true),
        ("other_folder", |size| crate::export::tests::dng_with_camera_picture(1200, 800, size), false),
    ] {
        let (mut w, dir) = viewing_files(name, &["a.jpg", "a.NEF", "b.jpg"], |file| match file.extension().and_then(|e| e.to_str()) {
            Some("NEF") => std::fs::write(file, make((1200, 800))).unwrap(),
            _ => dull_scene(file),
        });
        w.app.view_mode = ViewMode::Library;
        w.app.config.pair_raw_jpeg = true;
        // Another window is in front, so the advice waits.
        w.app.show_shortcuts = true;
        w.nefs_looked_at();
        assert!(!w.shows(TITLE));
        w.app.show_shortcuts = false;
        w.nefs_looked_at();
        assert_eq!(w.shows(TITLE), expected, "{name}: {:?}", w.texts);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// The folder list used to take the Edit panel's place while changed files were read.
#[test]
fn the_edit_panel_stays_while_changed_files_are_read() {
    let (mut w, dir) = viewing_files("panel_stays", &["a.jpg"], dull_scene);
    w.click_and_wait("Edit");
    w.edit_ready();
    let (tx, rx) = mpsc::channel();
    w.app.watch_update = Some(rx);
    for _ in 0..3 { w.frame(vec![]); }
    assert!(w.app.watch_update.is_some() && w.shows("Auto Contrast") && !w.shows("WATCH LIST"));
    // It still works, and keeps what was done.
    w.click_and_wait("Auto Contrast");
    assert!(w.app.watch_update.is_some() && w.edits().auto_contrast);
    tx.send(Default::default()).unwrap();
    w.edit_ready();
    assert!(w.app.watch_update.is_none() && w.shows("Auto Contrast") && w.edits().auto_contrast);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A photo renamed while it is open keeps its edits, saved or not.
#[test]
fn renaming_keeps_the_edits_open() {
    let (mut w, dir) = viewing_files("rename_edited", &["a.jpg"], dull_scene);
    w.click_and_wait("Edit");
    w.edit_ready();
    w.click_and_wait("Auto Contrast");
    w.edit_ready();
    w.click("Save");
    w.saved();
    w.edit_ready();
    w.click_and_wait("Auto Color");
    w.edit_ready();
    let (old, new) = (dir.join("a.jpg"), dir.join("c.jpg"));
    let original = std::fs::read(crate::saved_edits::kept_path(&old)).unwrap();
    let mv = crate::file_ops::MovePlan { destination_dir: dir.clone(), conflict_count: 0, same_folder_skipped: 0, items: vec![crate::file_ops::PlannedPhotoMove {
        source_key: old.to_string_lossy().into_owned(), source_path: old.clone(), dest_path: new.clone(),
        source_filename: "a.jpg".into(), dest_filename: "c.jpg".into(), was_renamed: true, conflict_skipped: false,
    }] };
    let report = w.app.run_photo_move_plan(&mv);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    w.app.apply_completed_moves_to_library(&report.succeeded, true);
    for _ in 0..3 { w.frame(vec![]); }
    w.edit_ready();
    assert!(!w.shows(ASKED) && w.showing() == "c.jpg", "{:?}", w.texts);
    assert!(w.edits().auto_contrast && w.edits().auto_color);
    assert_eq!(std::fs::read(crate::saved_edits::kept_path(&new)).unwrap(), original);
    w.click("Save");
    w.saved();
    assert!(!old.exists() && w.shows(crate::ui::photo_editor::SAVED));
    assert_eq!(std::fs::read(crate::saved_edits::kept_path(&new)).unwrap(), original);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Picasa's original goes along when the photo is renamed, and can still be shown and restored.
#[test]
fn a_renamed_photo_still_offers_picasas_original() {
    let (mut w, dir) = viewing_files("rename_picasa", &["a.jpg"], edited_in_picasa);
    w.click_and_wait("Edit");
    w.edit_ready();
    let (old, new) = (dir.join("a.jpg"), dir.join("c.jpg"));
    let mv = crate::file_ops::MovePlan { destination_dir: dir.clone(), conflict_count: 0, same_folder_skipped: 0, items: vec![crate::file_ops::PlannedPhotoMove {
        source_key: old.to_string_lossy().into_owned(), source_path: old.clone(), dest_path: new.clone(),
        source_filename: "a.jpg".into(), dest_filename: "c.jpg".into(), was_renamed: true, conflict_skipped: false,
    }] };
    let report = w.app.run_photo_move_plan(&mv);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    w.app.apply_completed_moves_to_library(&report.succeeded, true);
    for _ in 0..3 { w.frame(vec![]); }
    w.edit_ready();
    assert!(w.showing() == "c.jpg" && dir.join(".picasaoriginals/c.jpg").is_file());
    w.click_and_wait("Show Picasa's Original");
    assert!(shown(&mut w, 2.0 / 3.0));
    w.click_and_wait("Restore Picasa's Original");
    w.edit_ready();
    assert!(w.showing() == "c_original.jpg" && shown(&mut w, 2.0 / 3.0), "{}", w.showing());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The double-up chevron closes every section, and leaves the edits alone.
#[test]
fn all_sections_of_the_edit_panel_close_at_once() {
    let (mut w, dir) = viewing_files("close_sections", &["a.jpg", "b.jpg"], dull_scene);
    w.click_and_wait("Edit");
    w.edit_ready();
    w.click_and_wait("Auto Contrast");
    w.edit_ready();
    w.click_and_wait("Crop");
    assert!(w.shows("Exposure"));
    let at = w.ctx.read_response(crate::ui::photo_editor::close_sections_id()).unwrap().rect.center();
    let done = w.texts.iter().find(|(t, _)| t == "Done").unwrap().1;
    assert!(at.x < done.left() && (at.y - done.center().y).abs() < 8.0, "{at:?} {done:?}");
    w.click_at(at, 1);
    for _ in 0..3 { w.frame(vec![]); }
    w.edit_ready();
    assert!(!w.shows("Exposure") && !w.shows("Auto Contrast") && w.shows("LIGHT") && w.shows("HISTORY"), "{:?}", w.texts);
    assert!(w.edits().auto_contrast && w.app.editor.as_ref().unwrap().tool() == crate::ui::photo_editor::Tool::None);
    // With nothing open it does nothing, and a heading still opens its own section.
    w.click_at(at, 1);
    w.click_and_wait("LIGHT");
    assert!(w.shows("Exposure") && !w.shows("Auto Contrast"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Reads real pairs, only to look at them: `PICCRAFT_REVIEW_FOLDER=... cargo test --release real_pairs -- --ignored --nocapture`
#[test]
#[ignore]
fn real_pairs_develop_in_the_background() {
    let folders = std::env::var("PICCRAFT_REVIEW_FOLDER").unwrap();
    let disk = Window::new(&[], 0).app.image_cache.disk_cache_handle();
    crate::disk_cache::set_max_texture_side(16384);
    for entry in folders.split(';').flat_map(|f| std::fs::read_dir(f).unwrap().flatten()
        .filter(|e| crate::scanner::is_raw_extension(&e.path())).take(2))
    {
        for edge in [2048, 0] {
            let t = Instant::now();
            match disk.develop_raw(&entry.path(), edge) {
                Ok(d) => println!("{:?} edge {edge}: {:?} of {:?}, camera picture {}, {:?}",
                    entry.file_name(), d.image.size, d.dims, d.camera_picture, t.elapsed()),
                Err(e) => println!("{:?}: {e}", entry.file_name()),
            }
        }
    }
}

/// The biggest picture painted on the last frame: its width on screen, its texture's width and where
/// it is.
#[cfg(test)]
fn big_picture(ctx: &egui::Context, app: &mut PicCraftApp, time: f64, events: Vec<Event>, dt: f32) -> Option<(f32, usize, Rect)> {
    fn find(s: &Shape, ctx: &egui::Context, best: &mut Option<(f32, usize, Rect)>) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| find(s, ctx, best)),
            Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => {
                let size = ctx.tex_manager().read().meta(m.texture_id).map_or(0, |t| t.size[0]);
                let w = m.calc_bounds().width();
                if best.is_none_or(|b| w > b.0) { *best = Some((w, size, m.calc_bounds())); }
            }
            _ => {}
        }
    }
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1800.0, 1000.0))),
        max_texture_side: Some(16384),
        time: Some(time), predicted_dt: dt, events, ..Default::default()
    };
    let out = ctx.run(input, |ctx| app.update_window(ctx, Instant::now()));
    let mut best = None;
    for s in &out.shapes { find(&s.shape, ctx, &mut best); }
    best
}

/// Opens one picture file in the Photo Viewer.
#[cfg(test)]
fn viewing(file: &std::path::Path) -> Window {
    let mut w = Window::new(&["x.jpg"], 0);
    let meta = std::fs::metadata(file).unwrap();
    let mut p = photo(&file.file_name().unwrap().to_string_lossy());
    p.key = file.to_string_lossy().into_owned();
    p.source = PhotoSource::Disk(file.to_path_buf());
    p.folder_key = file.parent().unwrap().to_string_lossy().into_owned();
    p.file_size = meta.len();
    p.modified_secs = meta.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let key = p.key.clone();
    w.app.photos = vec![p];
    w.app.refresh_photo_canon_cache();
    w.app.photos_generation += 1;
    w.app.update_selected_folder(None);
    w.app.set_single_photo_selection(Some(key));
    w.app.view_mode = ViewMode::Viewer;
    w
}

/// Turning the wheel through 100% and back moves the zoom one way only, in small steps, and never
/// swaps the picture for a blurrier copy on the way.
#[test]
fn wheel_zoom_through_100_percent_is_steady() {
    let dir = std::env::temp_dir().join(format!("piccraft_wheel_zoom_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("big.jpg");
    image::RgbImage::from_fn(3600, 2400, |x, y| image::Rgb([(x / 15) as u8, (y / 10) as u8, 90]))
        .save(&file)
        .unwrap();
    let mut w = viewing(&file);
    let mut time = 100.0;
    let mut draw = |w: &mut Window, events: Vec<Event>| {
        time += 0.016;
        big_picture(&w.ctx.clone(), &mut w.app, time, events, 0.016)
    };
    let notch = |dir: f32| Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: Vec2::new(0.0, dir),
        modifiers: Default::default(),
    };

    let start = Instant::now();
    let mut last = loop {
        let shown = draw(&mut w, vec![Event::PointerMoved(Pos2::new(900.0, 450.0))]);
        if let Some(shown) = shown.filter(|s| s.1 == 2048) {
            break shown;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "the preview never came: {shown:?}");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(!w.app.viewer.full_size_shown);

    let mut scales = Vec::new();
    for (way, notches) in [(1.0, 10), (-1.0, 5), (1.0, 5), (-1.0, 5)] {
        for _ in 0..notches {
            for frame in 0..30 {
                let events = if frame == 0 { vec![notch(way)] } else { Vec::new() };
                let now = draw(&mut w, events).expect("the picture stays on screen");
                let change = now.0 / last.0;
                assert!((change - 1.0) * way >= -0.0001, "zoom went back: {last:?} then {now:?}");
                assert!((0.9..1.1).contains(&change), "zoom jumped: {last:?} then {now:?}");
                assert!(now.1 >= last.1, "a blurrier copy was shown: {last:?} then {now:?}");
                assert_eq!(w.app.viewer.full_size_shown, now.1 == 3600);
                last = now;
                std::thread::sleep(Duration::from_millis(2));
            }
            scales.push(last.0 / 3600.0);
        }
    }
    assert!(scales[9] > 1.2 && scales[14] < 1.0 && scales[19] > 1.2 && scales[24] < 1.0, "{scales:?}");
    assert_eq!(last.1, 3600, "the full-size copy is in use");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Zooming after moving to one side of the photo stays there, instead of sliding back to the middle.
#[test]
fn zooming_stays_on_the_part_being_looked_at() {
    let dir = std::env::temp_dir().join(format!("piccraft_zoom_place_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("big.jpg");
    image::RgbImage::from_pixel(3600, 2400, image::Rgb([90, 120, 90])).save(&file).unwrap();
    let mut w = viewing(&file);
    let mut time = 100.0;
    let mut draw = |w: &mut Window, events: Vec<Event>| {
        time += 0.016;
        big_picture(&w.ctx.clone(), &mut w.app, time, events, 0.016)
    };
    let pointer = Pos2::new(1000.0, 400.0);
    let start = Instant::now();
    let fit = loop {
        let shown = draw(&mut w, vec![Event::PointerMoved(pointer)]);
        if let Some(shown) = shown.filter(|s| s.1 >= 2048) { break shown.2; }
        assert!(start.elapsed() < Duration::from_secs(20), "the preview never came");
        std::thread::sleep(Duration::from_millis(5));
    };
    let middle = fit.center();
    // Which part of the photo is at a place on screen, from 0 to 1 each way.
    let part = |shown: Rect, at: Pos2| (at - shown.min) / shown.size();
    let same = |a: Vec2, b: Vec2, what: &str| assert!((a - b).length() < 0.002, "{what}: {a:?} then {b:?}");

    // The buttons, the keys and the slider zoom on the middle of the view.
    w.app.viewer.step_zoom(0.25);
    draw(&mut w, vec![]);
    w.app.viewer.pan_offset = Vec2::new(-400.0, 60.0);
    let looking_at = part(draw(&mut w, vec![]).unwrap().2, middle);
    assert!(looking_at.x > 0.6, "{looking_at:?}");
    for step in [0.125, 0.125, 0.25, -0.125] {
        w.app.viewer.step_zoom(step);
        same(looking_at, part(draw(&mut w, vec![]).unwrap().2, middle), "+ and -");
    }
    w.app.viewer.set_1to1();
    same(looking_at, part(draw(&mut w, vec![]).unwrap().2, middle), "1:1");
    w.app.viewer.zoom_slider = 0.7;
    same(looking_at, part(draw(&mut w, vec![]).unwrap().2, middle), "slider");

    // The wheel zooms on the pointer.
    let under = part(draw(&mut w, vec![]).unwrap().2, pointer);
    let before = w.app.viewer.zoom_slider;
    for frame in 0..30 {
        let events = if frame == 0 {
            vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: Vec2::new(0.0, 1.0), modifiers: Default::default() }]
        } else { vec![] };
        same(under, part(draw(&mut w, events).unwrap().2, pointer), "wheel");
    }
    assert!(w.app.viewer.zoom_slider > before);

    // Zooming out from an edge never leaves a gap beside it, and ends with the whole photo.
    let shown = draw(&mut w, vec![]).unwrap().2;
    // The photo fits by its height, with 20 points to spare, so this is the bottom of the canvas.
    let bottom = fit.bottom() + 20.0;
    w.app.viewer.pan_offset.y += bottom - shown.bottom();
    while !w.app.viewer.is_fit() {
        w.app.viewer.step_zoom(-0.05);
        let shown = draw(&mut w, vec![]).unwrap().2;
        assert!(shown.bottom() >= bottom - 20.5, "{shown:?}");
    }
    let back = draw(&mut w, vec![]).unwrap().2;
    assert!((back.center() - middle).length() < 1.0 && (back.width() - fit.width()).abs() < 1.0);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Showcase puts the photo's own camera settings on the frame, on screen and in a copy.
#[test]
fn a_showcase_frame_shows_the_camera_settings() {
    use crate::ui::photo_editor::Section;
    let dir = std::env::temp_dir().join(format!("piccraft_showcase_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("lake.jpg");
    image::RgbImage::from_pixel(1200, 800, image::Rgb([40, 70, 120])).save(&file).unwrap();
    let plain = std::fs::read(&file).unwrap();
    let exif = craft_metadata::write_exif(&craft_metadata::Metadata {
        f_number: Some(11.0), focal_length: Some(27.0), exposure_time: Some(1.0 / 30.0), iso: Some(800), ..Default::default()
    });
    let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE1];
    bytes.extend_from_slice(&((exif.len() + 8) as u16).to_be_bytes());
    bytes.extend_from_slice(b"Exif\0\0");
    bytes.extend_from_slice(&exif);
    bytes.extend_from_slice(&plain[2..]);
    std::fs::write(&file, bytes).unwrap();

    let line = "\u{192}11 | 27mm | 1/30 sec | ISO 800";
    let mut w = viewing(&file);
    w.app.effects_path = Some(dir.join("settings").join("effects.json"));
    for _ in 0..3 { w.frame(vec![]); }
    w.click_and_wait("Edit");
    w.edit_ready();
    w.panel(Section::Frame);
    w.click_and_wait("Showcase");
    w.edit_ready();
    assert!(w.shows(line) && w.shows("4 x 6"), "{:?}", w.texts);
    let copy = w.app.editor.as_ref().unwrap().edits_for_copy().frame.unwrap();
    assert_eq!(copy.caption.lines, [line.to_string(), String::new()]);

    // A line of your own goes below it, with a little more room, or takes its place.
    let part_of_height = |w: &Window| { let i = w.app.editor.as_ref().unwrap().shown_inner().unwrap(); i[3] - i[1] };
    let one_line = part_of_height(&w);
    w.click_and_wait("Your own line");
    w.frame(vec![Event::Text("Coniston".into())]);
    w.edit_ready();
    assert!(part_of_height(&w) < one_line - 0.005, "{one_line} {}", part_of_height(&w));
    let words = |w: &Window| w.app.editor.as_ref().unwrap().edits_for_copy().frame.unwrap().caption.lines;
    assert_eq!(words(&w), [line.to_string(), "Coniston".into()]);
    w.click_and_wait("Camera Settings");
    w.edit_ready();
    assert_eq!(words(&w), ["Coniston".to_string(), String::new()]);
    assert!((part_of_height(&w) - one_line).abs() < 0.001);
    assert!(!w.shows(line));

    // The other frames can have the shape of a print too.
    w.click_and_wait("Mat");
    w.edit_ready();
    assert!(w.shows("4 x 6"));
    let shown = w.app.editor.as_ref().unwrap().drawn_at;
    assert!((shown.width() / shown.height() - 1.5).abs() < 0.01, "{shown:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Moved photos used to stay at their old paths in the list saved for the next start, which then
/// waited for thumbnails of files that were not there.
#[test]
fn a_move_is_written_to_the_list_saved_for_the_next_start() {
    let (mut w, dir, folder) = window_on_disk("saved_list", &["a.jpg", "b.jpg"]);
    let cache = dir.join("cache");
    let settings = crate::library_inventory::settings_key(&w.app.config);
    crate::library_inventory::save(&cache, &settings, &w.app.photos).unwrap();
    let (tx, rx) = mpsc::channel();
    w.app.image_cache.disk_cache_handle().use_cache_dir_for_test(&cache);
    w.app.inventory_writer = Some((cache.clone(), settings.clone(), tx));

    let old = Path::new(&folder).join("a.jpg");
    let new = Path::new(&folder).join("Empty").join("a.jpg");
    let plan = file_ops::plan_photo_moves(&[(old.to_string_lossy().into_owned(), old.clone())], new.parent().unwrap(), file_ops::MoveConflictPolicy::Skip).unwrap();
    let report = w.app.run_photo_move_plan(&plan);
    assert_eq!(report.succeeded.len(), 1);
    w.app.apply_completed_moves_to_library(&report.succeeded, true);

    crate::library_inventory::apply_patch(&cache, &settings, rx.try_recv().unwrap()).unwrap();
    let saved = crate::library_inventory::load(&cache, &settings).unwrap();
    let has = |p: &Path| saved.iter().any(|s| s.key == p.to_string_lossy());
    assert!(has(&new) && !has(&old));
    assert_eq!(saved.len(), w.app.photos.len());
    std::fs::remove_dir_all(dir).unwrap();
}

/// Thumbnails can't be made until the check after a quick start ends, so a count shown before
/// then sat at 0% and disappeared.
#[test]
fn the_thumbnail_banner_waits_for_the_check_after_a_quick_start() {
    let mut w = Window::new(&[], 150);
    let cache = std::env::temp_dir().join(format!("piccraft_banner_{}", std::process::id()));
    std::fs::create_dir_all(&cache).unwrap();
    w.app.image_cache.disk_cache_handle().use_cache_dir_for_test(&cache);
    w.app.is_scanning = true;
    w.app.scan_blocks_ui = false;
    w.app.image_cache.recalculate_remaining(&w.app.photos, None);
    assert!(w.app.image_cache.progress().remaining_total >= 100);
    w.frame(vec![]);
    assert!(!w.app.preparation_visible, "nothing can be counted down yet");
    w.app.is_scanning = false;
    w.frame(vec![]);
    assert!(w.app.preparation_visible, "the real count shows once the check ends");
    drop(w);
    std::fs::remove_dir_all(cache).unwrap();
}

/// The small J / RAW switch by the name of a pair, and its J key.
#[test]
fn the_viewer_switches_between_the_jpeg_and_the_raw_of_a_pair() {
    let mut w = Window::new(&NAMES, 0);
    let (jpeg, raw, alone) = (photo(NAMES[0]).key, photo(NAMES[1]).key, photo(NAMES[3]).key);
    w.click("Pair RAW/JPEG");
    let open = |w: &mut Window, key: &str| {
        w.app.set_single_photo_selection(Some(key.to_string()));
        w.app.view_mode = ViewMode::Viewer;
        for _ in 0..3 { w.frame(vec![]); }
    };
    let press = |w: &mut Window| {
        w.frame(vec![Event::Key {
            key: egui::Key::J, physical_key: None, pressed: true, repeat: false, modifiers: Default::default(),
        }]);
        w.frame(vec![]);
    };
    open(&mut w, &jpeg);
    assert!(w.shows("RAW") && !w.app.viewer.shows_raw_of(&jpeg), "the JPEG comes first");
    w.app.viewer.zoom_slider = 0.6;
    w.click("RAW");
    w.frame(vec![]);
    assert!(w.app.viewer.shows_raw_of(&jpeg));
    assert_eq!(w.app.viewer.zoom_slider, 0.6, "the zoom stays, to compare detail");
    assert_eq!(w.app.selected_photo_key.as_deref(), Some(jpeg.as_str()), "the pair stays selected");
    assert_eq!(w.app.pairs.trash_targets(&w.app.current_photo_keys()), (vec![jpeg.clone(), raw.clone()], true));
    assert_eq!(w.app.shown_photo_keys(), [raw], "copy and export use the file being shown");
    press(&mut w);
    assert_eq!(w.app.shown_photo_keys(), [jpeg.clone()]);
    assert!(!w.app.viewer.shows_raw_of(&jpeg));
    press(&mut w);
    assert!(w.app.viewer.shows_raw_of(&jpeg));

    // A photo without a RAW has no switch, and the key does nothing.
    open(&mut w, &alone);
    assert!(!w.shows("RAW"));
    press(&mut w);
    assert!(!w.app.viewer.shows_raw_of(&alone));
}

/// Taking a photo out of the list puts another in its place. The result of a search that was still
/// running then pointed at that one, and showed it.
#[test]
fn a_search_from_before_a_delete_is_not_shown_after_it() {
    let mut w = Window::new(&["a1.jpg", "a2.jpg", "a3.jpg"], 2500);
    let list = |w: &Window| w.app.cached_filtered_indices.iter().map(|&i| w.app.photos[i].filename.clone()).collect::<Vec<_>>();
    let find = |w: &mut Window, query: &str, wanted: &[&str]| {
        w.app.search_query = query.into();
        for _ in 0..400 {
            w.frame(vec![]);
            if list(w) == wanted { return; }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("{query}: {:?}", list(w));
    };
    find(&mut w, "a1", &["a1.jpg"]);
    w.app.search_query = "a".into();
    w.app.ensure_filtered_cache();
    assert!(w.app.pending_search_epoch.is_some());
    w.app.apply_watch_changes(crate::scanner::WatchChanges { files: [(photo("a2.jpg").key, None)].into(), ..Default::default() });
    std::thread::sleep(Duration::from_millis(300)); // The search is done, but its result hasn't been looked at.
    for _ in 0..20 {
        w.frame(vec![]);
        assert!(!list(&w).iter().any(|n| n.starts_with("other")), "{:?}", list(&w));
    }
    find(&mut w, "a", &["a1.jpg", "a3.jpg"]);
}

/// Photos deleted from Compare must leave the thumbnails at once, however they are listed. While a
/// large library was searched again, another photo used to stand in for the deleted one.
#[test]
fn a_deleted_photo_leaves_the_thumbnails_at_once() {
    for what in ["folder", "search", "groups and pairs", "tray"] {
        let mut w = Window::new(&["a1.jpg", "a2.jpg", "a3.jpg", "a4.jpg", "a4.dng"], 2500);
        match what {
            "search" => w.app.search_query = "a".into(),
            "groups and pairs" => (w.app.config.group_by_folder, w.app.config.pair_raw_jpeg) = (true, true),
            _ => {}
        }
        let list = |w: &Window| w.app.cached_filtered_indices.iter().map(|&i| w.app.photos[i].filename.clone()).collect::<Vec<_>>();
        for _ in 0..200 {
            w.frame(vec![]);
            if w.app.pending_search_epoch.is_none() && list(&w).len() < 10 { break; }
            std::thread::sleep(Duration::from_millis(5));
        }
        let keys: Vec<String> = ["a1.jpg", "a2.jpg", "a3.jpg"].map(|n| photo(n).key).into();
        if what == "tray" { w.app.hold_photos(&keys); }
        let ctx = w.ctx.clone();
        w.app.open_compare(&ctx, &keys);
        for (name, left) in [("a2.jpg", 2), ("a1.jpg", 1)] {
            let expected: Vec<String> = list(&w).into_iter().filter(|n| n != name).collect();
            let (tx, rx) = mpsc::channel();
            w.app.trash_rx = Some(rx);
            w.app.deleting_photo_keys = [photo(name).key].into();
            w.frame(vec![]);
            tx.send(TrashMsg::Done(vec![(photo(name).key, name.into(), Ok(()))], None)).unwrap();
            for frame in 0..5 {
                w.frame(vec![]);
                assert_eq!(list(&w), expected, "{what}, frame {frame}");
                assert!(!w.shows(name), "{what}, frame {frame}: {name} is still drawn");
            }
            if what == "tray" { assert_eq!(w.app.tray.keys().len(), left); }
        }
    }
}

impl Window {
    fn listed(&self) -> Vec<String> {
        self.app.cached_filtered_indices.iter().map(|&i| self.app.photos[i].filename.clone()).collect()
    }

    fn item(&self, name: &str) -> PhotoItem {
        self.app.photos.iter().find(|p| p.filename == name).unwrap_or_else(|| panic!("{name} is not listed")).clone()
    }

    fn is_wide(&self, name: &str) -> bool {
        let item = self.item(name);
        let steps = self.app.tag_store.rotation_for_photo(&item);
        let art = self.app.image_cache.disk_cache_handle()
            .load_or_generate(&crate::disk_cache::PhotoDescriptor::from_item(&item), crate::disk_cache::ImageTier::Preview, steps, true).ok().unwrap();
        let [width, height] = art.image.unwrap().size;
        width > height
    }

    fn picture(&self, name: &str, tier: crate::disk_cache::ImageTier) -> (Option<(u32, u32)>, [u8; 4]) {
        let item = self.item(name);
        let steps = self.app.tag_store.rotation_for_photo(&item);
        let art = self.app.image_cache.disk_cache_handle()
            .load_or_generate(&crate::disk_cache::PhotoDescriptor::from_item(&item), tier, steps, true).unwrap_or_else(|_| panic!("{name} can't be drawn"));
        let image = art.image.expect("pixels");
        (art.original_dims, { let p = image.pixels[image.pixels.len() / 2]; p.to_array() })
    }
}

fn watch(w: &mut Window, dir: &Path) {
    w.app.config.watched_folders = vec![crate::model::WatchedFolder { path: dir.into(), mode: WatchMode::ScanAlways, excluded: vec![], hidden: false }];
}

/// In a narrow window, Sort and Dates were drawn over the folder buttons.
#[test]
fn the_toolbar_buttons_never_cover_each_other() {
    let mut w = Window::new(&["a.jpg"], 0);
    let mut problems = Vec::new();
    for filtered in [false, true] {
        if filtered {
            w.app.marks_filter = MarksFilter { min_rating: 3, exactly: true, flag: FlagFilter::HideRejected };
            w.app.config.search_folder_visibility = SearchFolderVisibility::ShowAllFolders;
        }
        for width in [840.0, 900.0, 1000.0, 1060.0, 1100.0, 1150.0, 1200.0, 1300.0, 1800.0, 840.0] {
            w.size.x = width;
            for _ in 0..4 { w.frame(vec![]); }
            let bar: Vec<_> = w.texts.iter().filter(|(t, r)| !t.is_empty() && r.top() > 26.0 && r.bottom() < 100.0).cloned().collect();
            for label in ["PicCraft", "Library", "Photo Viewer", "+ Watch Folders", "Folder Manager", "Sort: Name", "Dates", "A-Z", "X"] {
                if !bar.iter().any(|(t, _)| t == label) { problems.push(format!("{width}: no {label}")); }
            }
            let bar: Vec<_> = bar.into_iter().filter(|(_, r)| r.bottom() < if w.app.toolbar_needs.0 + w.app.toolbar_needs.1 + 32.0 > width { 96.0 } else { 64.0 }).collect();
            for (i, a) in bar.iter().enumerate() {
                if a.1.left() < 0.0 || a.1.right() > width { problems.push(format!("{width}: {a:?} sticks out")); }
                for b in &bar[..i] {
                    if a.1.intersects(b.1) { problems.push(format!("{width}: {a:?} over {b:?}")); }
                }
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// The checkboxes were drawn over the title when the window was narrow, the Inspector was open and
/// several photos were selected.
#[test]
fn the_header_buttons_never_cover_the_title() {
    let (mut w, dir) = viewing_files("header", &["a.jpg", "b.jpg", "c.jpg"], dull_scene);
    w.app.view_mode = ViewMode::Library;
    w.app.selected_folder_key = Some(dir.to_string_lossy().into_owned());
    w.app.config.right_panel_open = true;
    let buttons = ["Open Viewer", "Refresh", "List", "Pair RAW/JPEG", "Include subfolders", "Group by folder"];
    let keys: Vec<String> = w.app.photos.iter().map(|p| p.key.clone()).collect();
    let mut problems = Vec::new();
    for width in [840.0, 900.0, 1000.0, 1100.0, 1200.0, 1300.0, 1440.0, 1800.0] {
        w.size.x = width;
        let mut tops = Vec::new();
        for selected in [0, 1, 3] {
            w.app.selected_photo_keys = keys[..selected].iter().cloned().collect();
            for _ in 0..4 { w.frame(vec![]); }
            let mut placed: Vec<(String, Rect)> = w.texts.iter()
                .filter(|(t, _)| buttons.contains(&t.as_str()) || t.starts_with("Compare ") || t.starts_with("Inspector")).cloned().collect();
            let count = w.texts.iter().find(|(t, _)| t.contains("  \u{2022}  3 photos")).expect("no photo count").clone();
            let title = w.texts.iter().find(|(t, r)| t.starts_with("picc") && r.height() > 17.0)
                .unwrap_or_else(|| panic!("no title at {width}: {:?}", w.texts)).clone();
            let wanted = buttons.len() + 1 + usize::from(selected > 1);
            if placed.len() < wanted { problems.push(format!("{width}/{selected}: only {placed:?}")); }
            placed.extend([title.clone(), count]);
            for (i, a) in placed.iter().enumerate() {
                if a.1.right() > width || a.1.left() < title.1.left() - 6.0 { problems.push(format!("{width}/{selected}: {a:?} sticks out")); }
                for b in &placed[..i] {
                    if a.1.shrink(1.0).intersects(b.1.shrink(1.0)) { problems.push(format!("{width}/{selected}: {a:?} over {b:?}")); }
                }
            }
            tops.push(w.texts.iter().rfind(|(t, _)| t == "b.jpg").map(|(_, r)| r.top() as i32));
        }
        if tops[0].is_none() || tops.iter().any(|t| *t != tops[0]) { problems.push(format!("{width}: the thumbnails moved {tops:?}")); }
    }
    assert!(problems.is_empty(), "{problems:#?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// A pasted picture is listed at once, in its folder, selected and ready to be renamed.
#[test]
fn a_pasted_picture_appears_selected_in_its_folder() {
    let (mut w, dir) = viewing_files("paste", &["a.jpg"], dull_scene);
    let into = dir.join("Clippings");
    std::fs::create_dir(&into).unwrap();
    watch(&mut w, &dir);
    w.app.view_mode = ViewMode::Library;
    let ctx = w.ctx.clone();
    let folder = into.to_string_lossy().into_owned();
    let wait = |w: &mut Window| {
        for _ in 0..400 {
            w.frame(vec![]);
            if w.app.pasting.is_empty() { break; }
            std::thread::sleep(Duration::from_millis(5));
        }
        w.settle();
    };
    w.app.paste_into(crate::paste::Pasted::Picture(image::RgbaImage::from_pixel(300, 200, image::Rgba([9, 9, 9, 255]))), folder.clone(), &ctx);
    wait(&mut w);
    let new: Vec<_> = w.app.photos.iter().filter(|p| p.filename != "a.jpg").cloned().collect();
    assert_eq!(new.len(), 1);
    assert!(new[0].filename.starts_with("20") && new[0].filename.ends_with(".png"), "{}", new[0].filename);
    assert_eq!(w.app.selected_photo_key.as_ref(), Some(&new[0].key));
    assert_eq!(w.app.selected_folder_key.as_deref().map(canonical_folder_key), Some(canonical_folder_key(&folder)));
    assert!(w.texts.iter().any(|(t, _)| *t == format!("Pasted as {}", new[0].filename)), "{:?}", w.texts);

    // A folder that is gone gives a reason, and nothing else changes.
    w.app.paste_into(crate::paste::Pasted::Files(vec![dir.join("a.jpg")]), dir.join("Gone").to_string_lossy().into_owned(), &ctx);
    wait(&mut w);
    assert!(w.texts.iter().any(|(t, _)| t.starts_with("Could not paste into")), "{:?}", w.texts);
    assert_eq!((w.app.photos.len(), w.app.selected_photo_key.as_ref()), (2, Some(&new[0].key)));
    std::fs::remove_dir_all(dir).unwrap();
}

/// Versions of the samples used to stay in the library, in albums and in the tray after a reset.
#[test]
fn resetting_the_sample_gallery_takes_versions_of_the_samples_away() {
    let root = crate::sample_gallery::gallery_dir().unwrap();
    crate::sample_gallery::install(&root).unwrap();
    let mine = root.join("Garden").join("mine.jpg");
    dull_scene(&mine);
    let mut w = Window::new(&["x.jpg"], 0);
    w.app.tag_store = TagStore::new(true);
    watch(&mut w, &root);
    w.app.start_background_scan();
    w.wait_for_scan();
    w.settle();
    let sample = w.app.photos.iter().find(|p| p.filename == "Autumn_Hills.jpg").unwrap().key.clone();
    let mine = mine.to_string_lossy().into_owned();
    for key in [&sample, &mine] { w.app.new_version(key); w.settle(); }
    let versions = |w: &Window| w.app.photos.iter().filter(|p| p.is_version()).map(|p| p.key.clone()).collect::<Vec<_>>();
    let made = versions(&w);
    assert_eq!(made.len(), 2, "{made:?}");
    w.app.tray.hold(&made);

    w.app.restore_sample_gallery();
    w.wait_for_scan();
    w.settle();
    let kept = vec![crate::versions::join(&mine, "version 2")];
    assert_eq!(versions(&w), kept);
    assert_eq!(w.app.tray.keys(), kept);
    assert!(w.app.photos.iter().any(|p| p.key == sample));
    std::fs::remove_dir_all(root.parent().unwrap()).unwrap();
}

/// Everything about a virtual version is its own except the file.
#[test]
fn a_version_has_its_own_edits_and_marks_and_no_file() {
    let (mut w, dir) = viewing_files("version", &["a.jpg", "b.jpg"], dull_scene);
    watch(&mut w, &dir);
    let original = std::fs::read(dir.join("a.jpg")).unwrap();
    let files = || { let mut f: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".jpg")).collect(); f.sort(); f };
    let a = w.item("a.jpg");
    let v2 = "a.jpg \u{b7} version 2";
    w.app.mark_photos(&[a.key.clone()], Some(3), None);

    // From the Edit panel: the photo stays as it was, and the version opens.
    w.click_and_wait("Edit");
    w.edit_ready();
    w.app.editor.as_mut().unwrap().change_for_test(|e| e.crop = Some([0.0, 0.0, 0.5, 1.0]));
    w.edit_ready();
    w.click_and_wait("Save as New Version");
    w.edit_ready();
    assert_eq!(w.listed(), ["a.jpg", v2, "b.jpg"]);
    assert_eq!((w.showing(), w.edits().crop), (v2.into(), Some([0.0, 0.0, 0.5, 1.0])));
    assert!(!w.shows(ASKED) && !w.shows(crate::ui::photo_editor::UNSAVED), "{:?}", w.texts);
    assert_eq!((std::fs::read(dir.join("a.jpg")).unwrap(), files()), (original.clone(), vec!["a.jpg".to_string(), "b.jpg".into()]));

    // Its picture is its own at every size, and the photo's is not touched.
    use crate::disk_cache::ImageTier;
    let whole = w.picture("a.jpg", ImageTier::Preview).0.unwrap();
    for tier in [ImageTier::Thumbnail, ImageTier::Preview, ImageTier::Original] {
        assert_eq!(w.picture(v2, tier).0, Some((whole.0 / 2, whole.1)), "{tier:?}");
    }

    // More edits are saved in the version only, and the photo is still not written to.
    w.app.editor.as_mut().unwrap().change_for_test(|e| e.crop = Some([0.0, 0.0, 0.5, 0.5]));
    w.edit_ready();
    w.kept();
    assert_eq!(w.picture(v2, ImageTier::Preview).0, Some((whole.0 / 2, whole.1 / 2)));
    assert_eq!(w.picture("a.jpg", ImageTier::Preview).0, Some(whole));
    assert_eq!(std::fs::read(dir.join("a.jpg")).unwrap(), original);
    assert!(!dir.join(".PicCraft").exists());

    // It starts with the photo's stars, and then they part.
    let marks = |w: &Window, name: &str| w.app.tag_store.rating_and_flag(&w.item(name));
    assert_eq!(marks(&w, v2).0, 3);
    w.app.mark_photos(&[w.item(v2).key], Some(5), Some(PhotoFlag::Picked));
    assert_eq!((marks(&w, v2), marks(&w, "a.jpg")), ((5, PhotoFlag::Picked), (3, PhotoFlag::None)));
    // A turn is its own too.
    w.app.rotate_current_photo(1);
    w.edit_ready();
    assert_eq!(w.app.tag_store.rotation_for_photo(&w.item("a.jpg")), 0);
    assert!(!w.is_wide(v2) && w.is_wide("a.jpg"));

    // A photo edited and saved later doesn't change what the version is drawn from.
    let before = w.picture(v2, ImageTier::Preview);
    w.key(egui::Key::ArrowLeft);
    w.edit_ready();
    assert_eq!(w.showing(), "a.jpg");
    w.app.editor.as_mut().unwrap().change_for_test(|e| e.crop = Some([0.5, 0.5, 1.0, 1.0]));
    w.edit_ready();
    w.click("Save");
    w.saved();
    w.settle();
    assert_ne!(std::fs::read(dir.join("a.jpg")).unwrap(), original);
    assert_eq!(w.picture(v2, ImageTier::Preview), before);
    w.app.close_editor();

    // In the library it is marked, and can be left out.
    w.app.view_mode = ViewMode::Library;
    w.settle();
    assert!(w.shows("VERSION") && w.shows(v2), "{:?}", w.texts);
    w.app.config.hide_versions = true;
    w.settle();
    assert_eq!(w.listed(), ["a.jpg", "b.jpg"]);
    w.app.config.hide_versions = false;
    w.settle();

    // Scanning the folder again, or starting PicCraft again, finds it.
    w.app.start_background_scan_folder(&dir);
    w.wait_for_scan();
    w.settle();
    assert_eq!(w.listed(), ["a.jpg", v2, "b.jpg"]);
    w.app.tag_store = TagStore::new(false);
    w.settle();
    let a = w.item("a.jpg");
    w.app.tag_store.ensure_photo_sidecar_loaded(&a);
    w.settle();
    assert_eq!((w.listed(), marks(&w, v2).0), (vec!["a.jpg".into(), v2.into(), "b.jpg".into()], 5));

    // An exported copy looks like it, and is named after it.
    let job = w.app.picture_job(&w.item(v2));
    let (copy, _) = crate::export::picture_for_page(&job, crate::export::FULL_SIZE).unwrap();
    assert_eq!((copy.width(), copy.height()), (whole.1 / 2, whole.0 / 2));

    // A name of its own.
    let v = w.item(v2);
    w.app.hold_photos(&[v.key.clone()]);
    w.app.open_rename_dialog(&[v.key.clone()]);
    assert!(w.app.rename_dialog.is_none() && w.app.name_version.is_some());
    w.app.name_version = None;
    w.app.rename_version(&v, "square").unwrap();
    w.settle();
    let square = "a.jpg \u{b7} square";
    assert_eq!((w.listed(), marks(&w, square).0), (vec!["a.jpg".into(), square.into(), "b.jpg".into()], 5));
    assert_eq!(w.app.tray.keys(), [w.item(square).key]);

    // Moving and excluding are for files.
    w.app.open_move_photos_dialog(vec![w.item(square).key], dir.join("Empty").to_string_lossy().into_owned());
    w.app.exclude_photos_from_library(&[w.item(square).key]);
    assert!(w.app.move_photos_dialog.is_none() && w.listed().len() == 3, "{}", w.app.status_message);

    // Deleting it always asks, and never touches the photo.
    let now = std::fs::read(dir.join("a.jpg")).unwrap();
    w.app.config.confirm_delete = false;
    let ctx = w.ctx.clone();
    w.app.request_trash(vec![w.item(square).key], &ctx);
    w.settle();
    assert!(w.shows("Delete Version?") && !w.shows("Move to Recycle Bin"), "{:?}", w.texts);
    w.click_in_front("Delete");
    w.settle();
    assert!(w.app.trash_rx.is_none(), "nothing may go to the bin");
    assert_eq!((w.listed(), files()), (vec!["a.jpg".to_string(), "b.jpg".into()], vec!["a.jpg".to_string(), "b.jpg".into()]));
    assert_eq!(std::fs::read(dir.join("a.jpg")).unwrap(), now);
    assert_eq!(marks(&w, "a.jpg").0, 3);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Versions follow their photo when it is renamed, moved back, deleted and restored.
#[test]
fn versions_go_where_their_photo_goes() {
    let (mut w, dir) = viewing_files("version_moves", &["a.jpg", "b.jpg"], dull_scene);
    watch(&mut w, &dir);
    w.app.view_mode = ViewMode::Library;
    let a = w.item("a.jpg");
    w.app.new_version(&a.key);
    w.app.new_version(&a.key);
    w.settle();
    let v = |name: &str, n: u8| format!("{name} \u{b7} version {n}");
    assert_eq!(w.listed(), ["a.jpg".to_string(), v("a.jpg", 2), v("a.jpg", 3), "b.jpg".into()]);
    let album = w.app.album_store.create("Kept").unwrap();
    w.app.album_store.add_photos(&album, &[w.item(&v("a.jpg", 2)).key]);

    let (old, new) = (dir.join("a.jpg"), dir.join("c.jpg"));
    let items = vec![crate::file_ops::PlannedPhotoMove {
        source_key: old.to_string_lossy().into_owned(), source_path: old.clone(), dest_path: new.clone(),
        source_filename: "a.jpg".into(), dest_filename: "c.jpg".into(), was_renamed: true, conflict_skipped: false,
    }];
    w.app.execute_photo_renames(items).unwrap();
    w.settle();
    assert_eq!(w.listed(), ["b.jpg".to_string(), "c.jpg".into(), v("c.jpg", 2), v("c.jpg", 3)]);
    let moved = w.item(&v("c.jpg", 2));
    assert!(w.app.album_store.photo_set(&album).unwrap().contains(moved.key.as_str()));
    assert_eq!(moved.source, PhotoSource::Disk(new.clone()));
    w.picture(&moved.filename, crate::disk_cache::ImageTier::Thumbnail);

    // While they are hidden, too.
    w.app.config.hide_versions = true;
    w.settle();
    w.app.undo_last_photo_move();
    w.app.config.hide_versions = false;
    w.settle();
    assert_eq!(w.listed(), ["a.jpg".to_string(), v("a.jpg", 2), v("a.jpg", 3), "b.jpg".into()]);
    assert!(w.app.album_store.photo_set(&album).unwrap().contains(w.item(&v("a.jpg", 2)).key.as_str()));

    // The photo is deleted, and comes back from the bin.
    let bytes = std::fs::read(&old).unwrap();
    let ctx = w.ctx.clone();
    w.app.config.confirm_delete = true;
    w.app.request_trash(vec![w.item("a.jpg").key], &ctx);
    w.settle();
    assert!(w.texts.iter().any(|(t, _)| t.starts_with("2 virtual versions of it will go too")), "{:?}", w.texts);
    w.app.pending_trash = None;
    let key = w.item("a.jpg").key;
    std::fs::remove_file(&old).unwrap();
    let (tx, rx) = mpsc::channel();
    w.app.trash_rx = Some(rx);
    tx.send(TrashMsg::Done(vec![(key, "a.jpg".into(), Ok(()))], None)).unwrap();
    w.settle();
    assert_eq!(w.listed(), ["b.jpg"]);
    std::fs::write(&old, bytes).unwrap();
    w.app.start_background_scan_folder(&dir);
    w.wait_for_scan();
    w.settle();
    assert_eq!(w.listed(), ["a.jpg".to_string(), v("a.jpg", 2), v("a.jpg", 3), "b.jpg".into()]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Stars, flags and `is:virtual` work in the search box, also in a library large enough for its
/// words to be searched in the background.
#[test]
fn the_search_box_takes_stars_flags_and_versions() {
    for filler in [0, 2_100] {
        let mut w = Window::new(&["lake1.jpg", "lake2.jpg", "city.jpg"], filler);
        w.app.mark_photos(&[photo("lake1.jpg").key], Some(5), Some(PhotoFlag::Picked));
        w.app.mark_photos(&[photo("lake2.jpg").key], Some(3), None);
        w.app.mark_photos(&[photo("city.jpg").key], Some(4), Some(PhotoFlag::Picked));
        let search = |w: &mut Window, text: &str, wanted: &[&str]| {
            w.app.search_query = text.into();
            let mut names = Vec::new();
            for _ in 0..400 {
                w.frame(vec![]);
                names = w.listed();
                names.sort();
                if names == wanted && w.app.pending_search_epoch.is_none() { break; }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(names, wanted, "{text} among {filler}");
            for _ in 0..3 { w.frame(vec![]); }
            assert_eq!(w.app.cached_search_counts.as_ref().map(|c| c.total_matches), Some(wanted.len()), "{text} in the sidebar");
        };
        search(&mut w, "rating:4", &["city.jpg", "lake1.jpg"]);
        search(&mut w, "rating:=3", &["lake2.jpg"]);
        search(&mut w, "lake rating:4", &["lake1.jpg"]);
        search(&mut w, "file:city flag: picked", &["city.jpg"]);
        search(&mut w, "lake rating:", &["lake1.jpg", "lake2.jpg"]);
        search(&mut w, "is:virtual", &[]);
        // A new rating counts at once.
        search(&mut w, "rating:5", &["lake1.jpg"]);
        w.app.mark_photos(&[photo("lake2.jpg").key], Some(5), None);
        search(&mut w, "rating:5", &["lake1.jpg", "lake2.jpg"]);
        // The Ratings & Flags button narrows it further.
        w.app.marks_filter.flag = FlagFilter::Picked;
        search(&mut w, "rating:5", &["lake1.jpg"]);
    }
}

#[test]
fn is_virtual_finds_versions_even_while_they_are_hidden() {
    let (mut w, dir) = viewing_files("is_virtual", &["a.jpg", "b.jpg"], dull_scene);
    watch(&mut w, &dir);
    w.app.view_mode = ViewMode::Library;
    let a = w.item("a.jpg").key;
    w.app.new_version(&a);
    for _ in 0..4 { w.frame(vec![]); }
    let all = w.listed();
    assert_eq!(all.len(), 3, "{all:?}");
    let version = all.iter().find(|n| n.contains('\u{b7}')).unwrap().clone();
    for hidden in [false, true] {
        w.app.config.hide_versions = hidden;
        w.app.search_query = "is: virtual".into();
        for _ in 0..4 { w.frame(vec![]); }
        assert_eq!(w.listed(), [version.clone()]);
        w.app.search_query.clear();
        for _ in 0..4 { w.frame(vec![]); }
        assert_eq!(w.listed().len(), if hidden { 2 } else { 3 });
    }
    let id = w.app.album_store.create_smart("Looks", "is:virtual", None).unwrap();
    w.app.selected_album_id = Some(id);
    for _ in 0..5 { w.frame(vec![]); }
    assert_eq!(w.listed(), [version]);
    assert!(w.shows("Virtual versions"), "{:?}", w.texts);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_left_sidebar_collapses_and_a_photo_can_be_maximized() {
    let mut w = Window::new(&["a.jpg", "b.jpg"], 0);
    let sidebar = |w: &Window| w.shows("Simple");
    let inspector = |w: &Window| w.texts.iter().filter(|(t, _)| t == "Inspector").count() == 2; // its button and its title
    let settle = |w: &mut Window| for _ in 0..3 { w.frame(vec![]); };
    assert!(sidebar(&w));
    // Its button is at the right of the row with Tree, Flat and Simple. The strip opens it again.
    let row = w.texts.iter().find(|(t, _)| t == "Simple").unwrap().1.center().y;
    let edge = egui::containers::panel::PanelState::load(&w.ctx, egui::Id::new("folder_tree_panel")).unwrap().rect.right();
    w.click_at(Pos2::new(edge - 20.0, row), 1);
    settle(&mut w);
    assert!(!sidebar(&w) && !w.app.config.left_panel_open, "{:?}", w.texts);
    w.click_at(Pos2::new(12.0, 500.0), 1);
    settle(&mut w);
    assert!(sidebar(&w) && w.app.config.left_panel_open);

    // Tab does nothing special to the thumbnails.
    w.key(egui::Key::Tab);
    assert!(!w.app.viewer.maximized && sidebar(&w));
    w.ctx.memory_mut(|m| if let Some(id) = m.focused() { m.surrender_focus(id); });

    w.app.config.right_panel_open = true;
    w.app.set_single_photo_selection(Some(photo("a.jpg").key));
    w.app.view_mode = ViewMode::Viewer;
    settle(&mut w);
    assert!(sidebar(&w) && inspector(&w), "{:?}", w.texts);
    w.key(egui::Key::Tab);
    assert!(w.app.viewer.maximized && !sidebar(&w) && !inspector(&w) && !w.app.viewer.filmstrip_shown());
    assert_eq!(w.ctx.memory(|m| m.focused()), None, "the other keys still work");
    assert!(w.app.config.left_panel_open && w.app.config.right_panel_open, "what was open is remembered");
    w.key(egui::Key::ArrowRight);
    assert_eq!(w.showing(), "b.jpg");
    w.key(egui::Key::Tab);
    assert!(sidebar(&w) && inspector(&w) && w.app.viewer.filmstrip_shown());

    // Asking for one of them brings them back, and the thumbnails always have theirs.
    w.click_and_wait("Maximize");
    assert!(!sidebar(&w) && !inspector(&w));
    w.click_and_wait("Inspector");
    assert!(sidebar(&w) && inspector(&w));
    w.click_and_wait("Maximize");
    w.key(egui::Key::Escape);
    assert!(w.app.view_mode == ViewMode::Library && sidebar(&w));
}

/// Programs that listen to other windows, such as dictation tools, must not have every change on
/// screen sent to them one at a time. A screen reader still gets it.
#[cfg(windows)]
#[test]
fn the_window_is_described_only_to_a_screen_reader() {
    let mut w = Window::new(&["a.jpg", "b.jpg"], 0);
    // What the window framework does when another program starts listening.
    w.ctx.enable_accesskit();
    let mut described = |running: bool| {
        w.app.screen_reader = Some((Instant::now(), running));
        let mut input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1800.0, 1000.0))), ..Default::default() };
        eframe::App::raw_input_hook(&mut w.app, &w.ctx, &mut input);
        let app = &mut w.app;
        w.ctx.run(input, |ctx| app.update_window(ctx, Instant::now())).platform_output.accesskit_update.is_some()
    };
    assert!(described(true));
    assert!(!described(false));
}

/// Run with `cargo test --release smart_album_speed -- --ignored --nocapture`.
#[test]
#[ignore = "timing only"]
fn smart_album_speed() {
    let dir = std::env::temp_dir().join(format!("piccraft_album_speed_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let place = |folder: String, name: String| {
        let path = Path::new(&folder).join(&name);
        PhotoItem { key: path.to_string_lossy().into_owned(), source: PhotoSource::Disk(path), filename: name, folder_key: folder, ..photo("x.jpg") }
    };
    let mut photos: Vec<PhotoItem> = (0..230_000)
        .map(|i| place(format!(r"D:\Pictures\{}\{:04} A day out", 2000 + i / 10_000, i / 40), format!("IMG_{i}.JPG"))).collect();
    photos.push(place(dir.to_string_lossy().into_owned(), "rated.jpg".into()));
    let canon: Vec<String> = photos.iter().map(|p| canonical_folder_key(&p.folder_key)).collect();
    let mut store = TagStore::new(true);
    store.set_rating_and_flag(photos.last().unwrap(), Some(5), None);
    for _ in 0..4 {
        let t = Instant::now();
        let found = filter_and_sort_indices_fast(&photos, &canon, &None, true, &None, "tag:hills type:jpg",
            SearchOptions::default(), None, SortField::Name, false, &store).len();
        let rule = t.elapsed();
        let t = Instant::now();
        let rated = photos.iter().filter(|p| store.rating_and_flag(p).0 == 5).count();
        println!("tag rule {rule:.0?} ({found}), star rule {:.0?} ({rated})", t.elapsed());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A double-click on the thumbnail slider leaves every photo on screen, whichever panels are open.
#[test]
fn double_clicking_the_slider_fits_every_photo() {
    let mut wrong = Vec::new();
    let names: Vec<String> = (0..160).map(|i| format!("p{i:03}.jpg")).collect();
    let mut w = Window::new(&names.iter().map(String::as_str).collect::<Vec<_>>(), 0);
    let all = w.app.photos.clone();
    for panels in [true, false] {
        w.app.config.left_panel_open = panels;
        w.app.set_inspector_open(panels);
        for count in (2..160).step_by(3) {
            w.app.photos = all[..count].to_vec();
            w.app.refresh_photo_canon_cache();
            w.app.photos_generation += 1;
            for _ in 0..2 { w.frame(vec![]); }
            w.time += 2.0;
            let label = w.texts.iter().find(|(t, _)| t == "Thumbnails").unwrap().1;
            w.click_at(label.right_center() + egui::vec2(60.0, 0.0), 2);
            for _ in 0..2 { w.frame(vec![]); }
            let too_many = w.app.status_message.contains("too many to fit");
            assert!(too_many || w.app.status_message.starts_with("Thumbnails sized to fit"), "{}", w.app.status_message);
            let size = metrics::thumb_size_from_slider(w.app.thumb_slider);
            let tiles: Vec<_> = w.boxes.iter().filter(|(r, _)| (r.width() - size).abs() < 0.1 && (r.height() - (size * 0.72).round()).abs() < 0.1).collect();
            let shown = tiles.iter().filter(|(r, clip)| clip.expand(0.5).contains_rect(*r)).count();
            if (shown < count) != too_many { wrong.push((panels, count, shown, tiles.len(), size, crate::ui::library_view::last_grid_viewport())); }
        }
    }
    assert!(wrong.is_empty(), "{} wrong: {:#?}", wrong.len(), &wrong[..wrong.len().min(12)]);
}

/// A photo turned on its side in the viewer keeps its shape, at first and once it is saved.
#[test]
fn a_rotated_photo_is_not_squished() {
    let dir = std::env::temp_dir().join(format!("piccraft_turned_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("wide.png");
    image::RgbImage::from_pixel(1200, 800, image::Rgb([90, 120, 150])).save(&file).unwrap();
    let mut w = viewing(&file);
    // The shadow behind the photo has its shape.
    let shape = |w: &Window| w.boxes.iter().map(|(r, _)| *r).find(|r| r.height() > 300.0
        && [1.5, 1.0 / 1.5].iter().any(|a| (r.width() / r.height() - a).abs() < 0.002)).map(|r| r.width() > r.height());
    for (turn, wide) in [(0, true), (1, false), (1, true), (3, false)] {
        if turn > 0 { w.app.rotate_current_photo(turn); }
        for _ in 0..1000 {
            w.frame(vec![]);
            if shape(&w).is_some() && !w.texts.iter().any(|(t, _)| t.contains("preview...") || t.contains("original...")) { break; }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!w.app.image_cache.discovered_dims.is_empty(), "the file's own size is known");
        assert_eq!(shape(&w), Some(wide), "after a turn of {turn}");
    }
    drop(w);
    let _ = std::fs::remove_dir_all(&dir);
}

/// With both sidebars open in a small window, the zoom buttons stay together on one row.
#[test]
fn fit_stays_beside_the_other_zoom_buttons() {
    let mut w = Window::new(&["a.jpg"], 0);
    w.size = Vec2::new(1240.0, 750.0);
    w.app.view_mode = ViewMode::Viewer;
    w.app.config.right_panel_open = true;
    for _ in 0..5 { w.frame(vec![]); }
    let row = |label: &str| w.texts.iter().find(|(t, _)| t == label).map(|(_, r)| r.center().y).unwrap();
    for label in ["1:1", "Maximize", "Inspect Original"] { assert!((row("Fit") - row(label)).abs() < 3.0, "{label}"); }
    // Where there is no room for that, they still move together.
    for width in [1000.0, 1080.0, 1160.0, 1200.0, 1240.0, 1300.0, 1400.0, 1600.0] {
        w.size.x = width;
        for _ in 0..5 { w.frame(vec![]); }
        let row = |label: &str| w.texts.iter().find(|(t, _)| t == label).map(|(_, r)| r.center().y).unwrap();
        for label in ["1:1", "100%"] { assert!((row("Fit") - row(label)).abs() < 3.0, "{label} at {width}"); }
    }
}

/// The check after a quick start touches only what changed since last time, says so in the status
/// bar, and ends up with the same library as building it all again.
#[test]
fn the_startup_check_applies_only_what_changed() {
    let (mut w, dir, folder) = window_on_disk("startup_check", &["a.jpg", "b.jpg", "c.jpg"]);
    std::fs::create_dir_all(dir.join("Later")).unwrap();
    let check = |w: &mut Window, quick: bool| {
        w.app.startup_inventory_loaded = true;
        w.app.startup_hydration_done = quick;
        (w.app.needs_hydration, w.app.hydration_in_flight) = (false, false);
        w.app.start_startup_reconciliation(&[]);
        assert!(w.app.startup_check && !w.app.scan_blocks_ui);
        w.frame(vec![]);
        if w.app.is_scanning { assert!(w.shows("Checking your folders for changes")); }
        w.wait_for_scan();
        w.frame(vec![]);
        assert!(!w.shows("Checking your folders for changes"));
    };
    let library = |w: &Window| {
        let mut photos: Vec<_> = w.app.photos.iter().map(|p| (p.key.clone(), p.file_size, p.modified_secs)).collect();
        photos.sort();
        let mut folders: Vec<_> = w.app.flat_folders.iter().map(|f| (f.key.clone(), f.photo_count)).collect();
        folders.sort();
        for (key, i) in &w.app.photo_index_by_key { assert_eq!(&w.app.photos[*i].key, key); }
        (photos, folders, w.app.selected_disk_subfolders.clone(), tree_folder_order_of(&w.app.tree_roots))
    };

    // The photos listed elsewhere aren't on the disk. A new folder without photos is found too.
    std::fs::write(dir.join("a.jpg"), b"another picture, of another size").unwrap();
    std::fs::remove_file(dir.join("b.jpg")).unwrap();
    std::fs::create_dir_all(dir.join("New")).unwrap();
    std::fs::write(dir.join("New/d.jpg"), b"new").unwrap();
    check(&mut w, true);
    assert!(w.shows("Photos: 1 new, 1 changed, 52 removed"), "{:?}", w.app.status_note);
    assert!(!w.app.needs_hydration && !w.app.hydration_in_flight, "the tags are not loaded again");
    assert_eq!(w.app.photos.len(), 3);
    assert_eq!(w.app.selected_disk_subfolders, ["Empty", "Later"].map(|n| PathBuf::from(&folder).join(n)));

    // With nothing changed, nothing is worked out again.
    let (generation, quick) = (w.app.photos_generation, library(&w));
    check(&mut w, true);
    assert!(w.shows("Your library is up to date"), "{:?}", w.app.status_note);
    assert_eq!(w.app.photos_generation, generation);

    // The long way round gives the same library.
    check(&mut w, false);
    assert!(w.app.photos_generation != generation);
    assert_eq!(library(&w), quick);

    // The note goes away by itself.
    w.app.status_note.as_mut().unwrap().1 -= Duration::from_secs(9);
    w.frame(vec![]);
    assert!(w.app.status_note.is_none());

    // Too many differences are left to the long way.
    let many: Vec<PhotoItem> = (0..300).map(|i| photo(&format!("many{i}.jpg"))).collect();
    assert!(w.app.few_differences(&many).is_none());
    drop(w);
    std::fs::remove_dir_all(dir).unwrap();
}

fn tree_folder_order_of(roots: &[FolderNode]) -> Vec<String> {
    crate::model::tree_folder_order(roots)
}

/// While the files are being checked, the status bar shows how far it is.
#[test]
fn the_startup_check_shows_its_progress() {
    let mut w = Window::new(&NAMES, 0);
    let (tx, rx) = mpsc::channel();
    w.app.scan_rx = Some(rx);
    (w.app.is_scanning, w.app.startup_check, w.app.scan_blocks_ui) = (true, true, false);
    let bar = |w: &Window| w.boxes.iter().any(|(r, _)| (r.height() - 10.0).abs() < 0.1 && (r.width() - 110.0).abs() < 0.1);
    w.frame(vec![]);
    assert!(w.shows("Checking your folders for changes") && !bar(&w), "the files are not counted yet");
    tx.send(ScanMessage::Progress { stage: String::new(), processed: 1500, total: 3000, sampled_at: Instant::now(), remaining: None }).unwrap();
    for _ in 0..2 { w.frame(vec![]); }
    assert!(w.shows("Checking your folders for changes") && bar(&w));
}

/// A folder added by mistake, such as a whole cloud drive, could not be stopped, and the next
/// start began on it again.
#[test]
fn stopping_a_scan_lets_go_of_a_folder_added_by_mistake() {
    let (mut w, dir, folder) = window_on_disk("stop_scan", &["a.jpg"]);
    let mistake = std::env::temp_dir().join(format!("piccraft_mistake_{}", std::process::id()));
    std::fs::create_dir_all(&mistake).unwrap();
    std::fs::write(mistake.join("b.jpg"), b"not a real picture").unwrap();
    let watched = |w: &Window| w.app.config.watched_folders.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
    // The scan never answers, as if it took hours.
    let hang = |w: &mut Window| {
        let (tx, rx) = mpsc::channel();
        w.app.scan_rx = Some(rx);
        for _ in 0..2 { w.frame(vec![]); }
        (tx, w.app.scan_cancel.clone().unwrap())
    };

    // One new folder leaves the Watch List again, and the library stays as it was.
    let photos = w.app.photos.len();
    w.app.photos.retain(|p| p.folder_key == folder);
    w.app.refresh_photo_canon_cache();
    assert!(photos > 1 && w.app.photos.len() == 1);
    w.app.add_watched_folders(vec![mistake.clone()], WatchMode::ScanAlways, false);
    let (_tx, cancel) = hang(&mut w);
    w.click_and_wait("Stop and Remove Folder");
    assert!(cancel.load(Ordering::Acquire), "the worker is told to stop");
    assert!(!w.app.is_scanning && !w.app.scan_blocks_ui && !w.shows("Stop and Remove Folder"));
    assert_eq!(watched(&w), [dir.clone()]);
    assert_eq!(w.app.photos.len(), 1);
    assert!(!w.app.folder_manager.open);

    // Adding a folder that was already listed doesn't remove it.
    w.app.add_watched_folders(vec![dir.clone()], WatchMode::ScanAlways, false);
    let _tx = hang(&mut w);
    w.click_and_wait("Stop Scanning");
    assert_eq!(watched(&w), [dir.clone()]);

    // After a restart the whole library is scanned. What was found stays, and the folder can go.
    w.app.config.watched_folders.push(crate::model::WatchedFolder {
        path: mistake.clone(), mode: WatchMode::ScanAlways, excluded: vec![], hidden: false,
    });
    w.app.photos.clear();
    w.app.drop_stale_filtered_indices();
    w.app.refresh_photo_canon_cache();
    w.app.start_startup_reconciliation(&[]);
    let (tx, _) = hang(&mut w);
    tx.send(ScanMessage::Batch(crate::scanner::scan_library(&w.app.config.watched_folders))).unwrap();
    for _ in 0..2 { w.frame(vec![]); }
    w.click_and_wait("Stop Scanning");
    assert!(w.app.folder_manager.open && !w.app.is_scanning);
    assert_eq!((w.app.photos.len(), watched(&w).len()), (2, 2));
    w.app.remove_watched_folder_by_key(&normalize_folder_key(&mistake));

    // The scan of what is left can be stopped too, and the removed folder's photos are gone.
    let _tx = hang(&mut w);
    w.click_and_wait("Stop Scanning");
    assert_eq!(watched(&w), [dir.clone()]);
    assert_eq!(w.app.photos.iter().map(|p| p.filename.as_str()).collect::<Vec<_>>(), ["a.jpg"]);
    drop(w);
    std::fs::remove_dir_all(dir).unwrap();
    std::fs::remove_dir_all(mistake).unwrap();
}

/// Stopping Scan for RAW also forgets the folder, or the next scan would begin on it again.
#[test]
fn stopping_a_raw_scan_forgets_its_folder() {
    let (mut w, dir, folder) = window_on_disk("stop_raw", &["a.jpg", "a.NEF"]);
    w.app.scan_for_raw(&folder);
    assert_eq!(w.app.config.raw_scan_folders.len(), 1);
    let (_tx, rx) = mpsc::channel();
    w.app.scan_rx = Some(rx);
    for _ in 0..2 { w.frame(vec![]); }
    w.click_and_wait("Stop Scanning");
    assert!(w.app.config.raw_scan_folders.is_empty() && !w.app.is_scanning);
    assert_eq!(w.app.config.watched_folders.len(), 1);
    drop(w);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Run with `cargo test --release startup_speed -- --ignored --nocapture`.
#[test]
#[ignore = "timing only"]
fn startup_speed() {
    let mut w = Window::new(&NAMES, 0);
    let photos: Vec<PhotoItem> = (0..230_000).map(|i| {
        let folder = format!(r"D:\Pictures\{}\{:04} A day out", 2000 + i / 10_000, i / 40);
        let path = Path::new(&folder).join(format!("IMG_{i}.JPG"));
        PhotoItem { key: path.to_string_lossy().into_owned(), source: PhotoSource::Disk(path), filename: format!("IMG_{i}.JPG"), folder_key: folder, ..photo("x.jpg") }
    }).collect();
    w.app.photos = photos.clone();
    let t = Instant::now();
    w.app.refresh_photo_canon_cache();
    w.app.photos_generation += 1;
    w.app.rebuild_tree_structures();
    println!("list and folders built again {:.0?}", t.elapsed());
    for _ in 0..3 { w.frame(vec![]); }
    let t = Instant::now();
    let files = w.app.few_differences(&photos).unwrap();
    println!("comparing {:.0?}", t.elapsed());
    assert!(files.is_empty());
    let mut found = photos;
    for p in &mut found[..20] { p.file_size += 1; }
    let files = w.app.few_differences(&found).unwrap();
    let t = Instant::now();
    w.app.finish_startup_check(files, Some(vec![]));
    println!("applying 20 changes {:.0?}", t.elapsed());
}

/// On Linux, a program's name is all that has to be typed.
#[cfg(unix)]
#[test]
fn a_linux_program_is_added_by_typing_its_name() {
    let mut w = Window::new(&NAMES, 0);
    assert!(w.app.config.open_with_apps.is_empty());
    w.app.open_with_options();
    w.app.open_with_dialog.as_mut().unwrap().system = crate::platform::PlatformKind::Linux;
    for _ in 0..3 { w.frame(vec![]); }
    assert!(w.shows("You can type just the program's name, such as darktable."));
    let typed = |w: &mut Window, path: &str| {
        w.app.open_with_dialog.as_mut().unwrap().path = path.into();
        for _ in 0..2 { w.frame(vec![]); }
    };
    typed(&mut w, "no-such-program");
    assert!(w.shows("PicCraft can't find a program called no-such-program. Check the spelling, or click Browse..."));
    typed(&mut w, "sh");
    assert!(w.texts.iter().any(|(t, _)| t.starts_with("Found: /") && t.ends_with("/sh")), "{:?}", w.texts);
    w.click("Save application");
    w.frame(vec![]);
    let saved = &w.app.config.open_with_apps;
    assert_eq!(saved.len(), 1);
    assert_eq!((saved[0].name.as_str(), saved[0].path.as_path()), ("sh", Path::new("sh")));

    // Other systems get no hint.
    w.app.open_with_dialog.as_mut().unwrap().system = crate::platform::PlatformKind::Windows;
    w.app.open_with_dialog.as_mut().unwrap().hint = None;
    for _ in 0..2 { w.frame(vec![]); }
    assert!(!w.texts.iter().any(|(t, _)| t.contains("just the program's name")));
}

/// The list of features scrolls, so the buttons above and below it are always on the screen.
#[test]
fn the_about_window_fits_a_small_screen() {
    let mut w = Window::new(&NAMES, 0);
    w.app.show_about = true;
    for height in [1300.0, 1000.0, 700.0, 500.0] {
        w.size = egui::vec2(1400.0, height);
        for _ in 0..6 { w.frame(vec![]); }
        for label in ["About PicCraft", "Done", "Licences"] {
            let seen = w.texts.iter().any(|(t, r)| t == label && r.top() >= 0.0 && r.bottom() <= height);
            assert!(seen, "{label} at height {height}: {:?}", w.texts.iter().filter(|(t, _)| t == label).collect::<Vec<_>>());
        }
    }
    w.click("Done");
    assert!(!w.app.show_about);
}

/// From the File menu to the new photos in the library, with a pretend card.
#[test]
fn importing_from_a_card_copies_the_new_photos_and_shows_them() {
    let (mut w, dir, folder) = window_on_disk("import_window", &["old.jpg"]);
    let card = std::env::temp_dir().join(format!("piccraft_import_card_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&card);
    let photos = card.join("DCIM").join("100TEST");
    std::fs::create_dir_all(&photos).unwrap();
    // One is in the library already, under another name.
    for (name, content) in [("IMG_1.JPG", &b"one"[..]), ("IMG_2.JPG", b"two"), ("IMG_3.JPG", b"not a real picture")] {
        std::fs::write(photos.join(name), content).unwrap();
    }
    std::fs::write(photos.join("IMG_2.DNG"), crate::export::tests::dng_with_camera_picture(1200, 800, (1200, 800))).unwrap();
    w.click("File");
    w.frame(vec![]);
    w.click("Import Photos...");
    w.frame(vec![]);
    assert!(w.shows("No memory card found. Put one in, and it appears here."));
    let dialog = w.app.import.as_mut().unwrap();
    assert_eq!(dialog.choices.destination.as_deref(), Some(dir.as_path()));
    dialog.show_cards(vec![crate::import::Card { name: "TEST (X:)".into(), photos: card.join("DCIM"), removable: true }]);
    w.app.import.as_mut().unwrap().words = "Birthday".into();
    w.settle();
    assert!(w.shows("2 of 3 photos ticked, 1 already in the library"), "{:?}", w.texts);
    assert!(w.shows("In library") && w.shows("IMG_2.JPG + DNG") && w.shows("Include RAW files (1)"));

    // A click unticks a photo, and a second one ticks it again.
    w.click("IMG_1.JPG");
    w.settle();
    assert!(w.shows("Import 1 Photo"));
    w.click("IMG_1.JPG");
    w.settle();
    w.click("Import 2 Photos");
    w.settle();
    assert!(w.shows("Copied 2 photos."), "{:?}", w.texts);
    let today = jiff::ZonedDateTime::now().strftime("%Y-%m-%d").to_string();
    let day = dir.join(&today[..4]).join(&today[..7]).join(format!("{today} Birthday"));
    assert!(day.join("IMG_1.JPG").is_file());
    // The DNG says when it was taken, and its JPEG goes to the same day.
    let pair = walkdir::WalkDir::new(&dir).into_iter().flatten().find(|e| e.file_name() == "IMG_2.DNG").unwrap().into_path();
    assert!(pair.with_extension("JPG").is_file());
    let pair_day = pair.parent().unwrap().to_path_buf();
    assert!(pair_day.ends_with(format!("{} Birthday", &pair_day.file_name().unwrap().to_string_lossy()[..10])));
    assert_eq!(w.app.config.import.destination.as_deref(), Some(dir.as_path()));
    assert_eq!(w.app.config.raw_scan_folders, [pair_day]);
    w.click("Done");
    w.settle();
    assert!(w.app.import.is_none());
    assert!(folder_key_is_within(&normalize_folder_key(&day), w.app.selected_folder_key.as_deref().unwrap()));
    assert_eq!(w.app.selected_photo_keys.len(), 3);
    assert!(w.shows("IMG_1.JPG") && w.shows("IMG_2.JPG") && w.shows("IMG_2.DNG"));
    let listed = w.app.photos.iter().filter(|p| folder_key_is_within(&p.folder_key, &folder)).count();
    w.settle();
    w.wait_for_scan();
    assert_eq!((listed, w.app.photos.iter().filter(|p| folder_key_is_within(&p.folder_key, &folder)).count()), (4, 4));
    drop(w);
    std::fs::remove_dir_all(dir).unwrap();
    std::fs::remove_dir_all(card).unwrap();
}

/// Closing PicCraft during an import asks first, and leaves no half file.
#[test]
fn closing_during_an_import_asks_first() {
    let (mut w, dir, _) = window_on_disk("import_close", &["old.jpg"]);
    let card = std::env::temp_dir().join(format!("piccraft_import_close_card_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&card);
    std::fs::create_dir_all(card.join("DCIM")).unwrap();
    for i in 0..30u8 { std::fs::write(card.join("DCIM").join(format!("IMG_{i}.JPG")), vec![i; 8 << 20]).unwrap(); }
    w.app.open_import();
    w.app.import.as_mut().unwrap().show_cards(vec![crate::import::Card { name: "TEST".into(), photos: card.join("DCIM"), removable: true }]);
    for _ in 0..300 {
        w.frame(vec![]);
        if w.shows("Import 30 Photos") { break; }
        std::thread::sleep(Duration::from_millis(10));
    }
    w.click("Import 30 Photos");
    w.frame(vec![]);
    assert!(w.app.is_importing());
    assert_eq!(w.close(), ["CancelClose"]);
    w.frame(vec![]);
    assert!(w.shows("Photos are still being copied.") && w.shows("Keep Copying"));
    w.click("Stop and Exit");
    w.frame(vec![]);
    assert!(w.app.import.is_none());
    let files: Vec<_> = walkdir::WalkDir::new(&dir).into_iter().flatten().filter(|e| e.file_type().is_file()).collect();
    assert!(files.len() < 31);
    for f in files { assert!(f.file_name() == "old.jpg" || f.metadata().unwrap().len() == 8 << 20, "{f:?}"); }
    drop(w);
    std::fs::remove_dir_all(dir).unwrap();
    std::fs::remove_dir_all(card).unwrap();
}

/// The folder for the photos needn't be watched yet.
#[test]
fn importing_into_a_new_folder_puts_it_on_the_watch_list() {
    let (mut w, dir, _) = window_on_disk("import_new", &["old.jpg"]);
    let other = std::env::temp_dir().join(format!("piccraft_import_new_to_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&other);
    let (card, to) = (other.join("card"), other.join("to"));
    std::fs::create_dir_all(card.join("DCIM")).unwrap();
    std::fs::create_dir_all(&to).unwrap();
    std::fs::write(card.join("DCIM").join("IMG_1.JPG"), b"new").unwrap();
    std::fs::write(to.join("before.jpg"), b"was here").unwrap();
    w.app.open_import();
    let dialog = w.app.import.as_mut().unwrap();
    dialog.choices.destination = Some(to.clone());
    dialog.show_cards(vec![crate::import::Card { name: "TEST".into(), photos: card.join("DCIM"), removable: true }]);
    w.settle();
    w.click("Import 1 Photo");
    w.settle();
    w.wait_for_scan();
    assert!(w.shows("Copied 1 photo."), "{:?}", w.texts);
    w.click("Done");
    w.settle();
    assert!(w.app.config.watched_folders.iter().any(|f| f.path == to));
    let inside: Vec<&str> = w.app.photos.iter().filter(|p| crate::import::is_within(Path::new(&p.key), &to)).map(|p| p.filename.as_str()).collect();
    assert_eq!(inside.len(), 2, "{inside:?}");
    assert_eq!(w.app.selected_photo_keys.len(), 1);
    assert!(w.shows("IMG_1.JPG"));
    drop(w);
    std::fs::remove_dir_all(dir).unwrap();
    std::fs::remove_dir_all(other).unwrap();
}

/// Holding the spacebar moves the photo whatever Edit tool is in use, and never clicks or draws.
#[test]
fn holding_the_spacebar_moves_the_photo_under_any_edit_tool() {
    let dir = std::env::temp_dir().join(format!("piccraft_space_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("scene.png");
    image::RgbImage::from_fn(1500, 1000, |x, y| image::Rgb([40 + (x / 10) as u8, 60 + (y / 10) as u8, 90])).save(&file).unwrap();
    let mut w = viewing(&file);
    for _ in 0..3 { w.frame(vec![]); }
    let space = |pressed, repeat| Event::Key { key: egui::Key::Space, physical_key: None, pressed, repeat, modifiers: Default::default() };
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
    let edits = |w: &Window| w.app.editor.as_ref().unwrap().edits().clone();
    w.click_and_wait("1:1");
    w.click_and_wait("Edit");
    w.edit_ready();
    let (from, by) = (Pos2::new(1000.0, 400.0), Vec2::new(-120.0, 50.0));
    let near = |a: Vec2, b: Vec2| (a - b).length() < 1.0;

    for tool in ["Straighten with Lines", "Retouch", "Red-eye", "Crop"] {
        w.panel(Section::Basic);
        w.click_and_wait(tool);
        w.edit_ready();
        w.click_and_wait("1:1");
        let (before, crop, at) = (edits(&w), w.app.editor.as_ref().unwrap().crop_now(), w.app.viewer.pan_offset);
        w.frame(vec![space(true, false)]);
        for _ in 0..3 { w.frame(vec![space(true, true), Event::Text(" ".into())]); }
        w.drag(from, from + by);
        assert!(near(w.app.viewer.pan_offset - at, by), "{tool}: {:?}", w.app.viewer.pan_offset - at);
        // A click does nothing either.
        w.click_at(from, 1);
        w.frame(vec![space(false, false)]);
        assert_eq!(edits(&w), before, "{tool}");
        assert_eq!(w.app.editor.as_ref().unwrap().crop_now(), crop, "{tool}");
        assert!(w.app.editor.as_ref().unwrap().tool() != crate::ui::photo_editor::Tool::None, "{tool} is still in use");
        w.click_and_wait(tool);
    }

    // The tool carries on afterward. Space pressed or let go halfway doesn't change what a drag does.
    w.panel(Section::Basic);
    w.click_and_wait("Straighten with Lines");
    w.edit_ready();
    let at = w.app.viewer.pan_offset;
    w.frame(vec![Event::PointerMoved(from), space(true, false)]);
    w.frame(vec![button(from, true)]);
    w.frame(vec![Event::PointerMoved(from + by / 2.0)]);
    w.frame(vec![space(false, false)]);
    w.frame(vec![Event::PointerMoved(from + by)]);
    w.frame(vec![button(from + by, false)]);
    w.frame(vec![]);
    assert!(near(w.app.viewer.pan_offset - at, by) && edits(&w).lines.is_empty());
    let (at, to) = (w.app.viewer.pan_offset, from + Vec2::new(15.0, 250.0));
    w.frame(vec![Event::PointerMoved(from)]);
    w.frame(vec![button(from, true)]);
    w.frame(vec![Event::PointerMoved(from + Vec2::new(5.0, 80.0))]);
    w.frame(vec![space(true, false)]);
    w.frame(vec![Event::PointerMoved(to)]);
    w.frame(vec![button(to, false)]);
    w.frame(vec![space(false, false)]);
    w.edit_ready();
    assert_eq!(edits(&w).lines.len(), 1);
    assert!(near(w.app.viewer.pan_offset, at));

    // In a text box it types, and then the photo belongs to the tool as before.
    w.panel(Section::Frame);
    w.click_and_wait("Instant");
    w.edit_ready();
    w.click_and_wait("First line");
    w.frame(vec![Event::Text("a".into())]);
    w.frame(vec![space(true, false), Event::Text(" ".into())]);
    assert!(!w.app.viewer.space_held);
    w.frame(vec![space(false, false), Event::Text("b".into())]);
    assert_eq!(edits(&w).frame.unwrap().caption.lines[0], "a b");
    drop(w);
    std::fs::remove_dir_all(dir).unwrap();
}

/// A button that has the focus isn't clicked by holding the spacebar, and the slide show keeps its own.
#[test]
fn the_spacebar_clicks_nothing_in_the_viewer_and_still_works_elsewhere() {
    let mut w = Window::new(&NAMES, 0);
    let space = |pressed| vec![Event::Key { key: egui::Key::Space, physical_key: None, pressed, repeat: false, modifiers: Default::default() }];
    let seen = |w: &mut Window, events: Vec<Event>| {
        let mut input = RawInput { events, ..Default::default() };
        eframe::App::raw_input_hook(&mut w.app, &w.ctx, &mut input);
        input.events.len()
    };
    assert_eq!(seen(&mut w, space(true)), 1, "the thumbnails don't use it");
    assert!(!w.app.viewer.space_held);
    w.app.set_single_photo_selection(Some(w.app.photos[0].key.clone()));
    w.app.view_mode = ViewMode::Viewer;
    for _ in 0..3 { w.frame(vec![]); }
    w.ctx.memory_mut(|m| m.request_focus(egui::Id::new("some button")));
    assert_eq!(seen(&mut w, space(true)), 0);
    assert!(w.app.viewer.space_held);
    // Another program came to the front, so letting go was never heard.
    let mut away = RawInput { focused: false, ..Default::default() };
    eframe::App::raw_input_hook(&mut w.app, &w.ctx, &mut away);
    assert!(!w.app.viewer.space_held);
    // A window in front gets its own keys.
    w.app.show_shortcuts = true;
    for _ in 0..3 { w.frame(vec![]); }
    assert_eq!(seen(&mut w, space(true)), 1);
    assert!(!w.app.viewer.space_held);
    w.app.show_shortcuts = false;
    for _ in 0..3 { w.frame(vec![]); }
    // In a slide show started from the viewer, it pauses.
    w.ctx.memory_mut(|m| m.stop_text_input());
    let ctx = w.ctx.clone();
    w.app.start_slideshow(&ctx);
    w.frame(vec![]);
    assert!(w.app.slideshow.as_ref().unwrap().playing);
    w.frame(space(true));
    assert!(!w.app.slideshow.as_ref().unwrap().playing);
}

impl Window {
    /// Waits until Paste Edits, or its undo, has saved every photo.
    fn pasted(&mut self) {
        for _ in 0..2000 {
            self.frame(vec![]);
            if self.app.paste_edits.is_none() { for _ in 0..4 { self.frame(vec![]); } return; }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("pasting never finished");
    }

    fn edit_and_save(&mut self, change: impl FnOnce(&mut crate::photo_edit::Edits)) {
        if self.app.editor.is_none() { self.click_and_wait("Edit"); }
        self.edit_ready();
        self.app.editor.as_mut().unwrap().change_for_test(change);
        self.edit_ready();
        if self.app.editor.as_ref().unwrap().keeps_itself() { self.kept(); return; }
        self.click("Save");
        self.saved();
    }

    fn saved_edits(&mut self, name: &str) -> crate::photo_edit::Edits {
        let photo = self.item(name);
        self.app.saved_edits_of(&photo).unwrap_or_default()
    }
}

#[test]
fn edits_are_copied_from_one_photo_and_pasted_onto_others() {
    let (mut w, dir) = viewing_files("paste_edits", &["a.jpg", "b.jpg", "c.jpg", "d.jpg"], dull_scene);
    let key = |name: &str| dir.join(name).to_string_lossy().into_owned();
    let original = std::fs::read(dir.join("b.jpg")).unwrap();
    // a.jpg gets a crop and two panels. c.jpg has edits of its own.
    w.edit_and_save(|e| { e.crop = Some([0.0, 0.0, 0.5, 1.0]); e.tune.exposure = 1.0; e.tune.saturation = 0.3; });
    w.key(egui::Key::ArrowRight);
    w.edit_ready();
    w.key(egui::Key::ArrowRight);
    w.edit_ready();
    w.edit_and_save(|e| { e.tune.contrast = 0.4; e.tune.clarity = 0.5; });
    w.app.editor = None;
    w.app.view_mode = ViewMode::Library;
    for _ in 0..3 { w.frame(vec![]); }

    // A photo without edits leaves nothing to paste.
    w.app.copy_edits(&key("b.jpg"));
    assert!(w.app.copied_edits.is_none() && w.app.status_message.contains("no edits to copy"));
    w.app.copy_edits(&key("a.jpg"));
    w.app.open_paste_edits(&["a.jpg", "b.jpg", "c.jpg"].map(key));
    for _ in 0..3 { w.frame(vec![]); }
    assert!(w.shows("Paste the edits of a.jpg onto 2 photos:"), "not onto itself: {:?}", w.texts);
    assert!(w.shows("Crop and straighten") && w.shows("Exposure +1.00") && w.shows("Saturation +30"));
    assert!(!w.shows("Detail") && !w.shows("Frame"), "only the panels that were used");
    assert!(w.texts.iter().any(|(t, _)| t.starts_with("1 of the 2 photos already has edits")), "{:?}", w.texts);
    w.click_and_wait("Color");
    w.click("Paste");
    w.pasted();
    assert_eq!(w.app.status_message, "Pasted edits onto 2 photos.");

    let (b, c) = (w.saved_edits("b.jpg"), w.saved_edits("c.jpg"));
    assert_eq!((b.tune.exposure, b.tune.saturation, b.crop), (1.0, 0.0, None), "the crop starts unticked, and Color was unticked");
    assert_eq!((c.tune.exposure, c.tune.contrast, c.tune.clarity), (1.0, 0.0, 0.5), "Light was replaced, and Detail stayed");
    let light = |name: &str| image::open(dir.join(name)).unwrap().to_rgb8().get_pixel(300, 200)[0];
    assert!(light("b.jpg") > light("d.jpg") + 30, "the file itself was edited");
    assert_eq!(std::fs::read(crate::saved_edits::kept_path(&dir.join("b.jpg"))).unwrap(), original);
    assert_eq!(w.app.photos[1].file_size, std::fs::metadata(dir.join("b.jpg")).unwrap().len(), "the library knows the new file");

    // Pasting the same again changes nothing, and everything can be taken off at once.
    let after = std::fs::read(dir.join("b.jpg")).unwrap();
    let pasted = w.app.last_paste.clone();
    w.app.open_paste_edits(&[key("b.jpg")]);
    for _ in 0..3 { w.frame(vec![]); }
    w.click_and_wait("Color");
    w.click("Paste");
    w.pasted();
    assert_eq!(w.app.status_message, "Pasted edits onto 0 photos. 1 photo already looked that way.");
    assert_eq!(std::fs::read(dir.join("b.jpg")).unwrap(), after);
    w.app.last_paste = pasted;
    w.app.tag_store = TagStore::new(true);
    let ctx = w.ctx.clone();
    w.app.undo_paste_edits(&ctx);
    w.pasted();
    assert_eq!(w.app.status_message, "Took the pasted edits off 2 photos.");
    assert_eq!(std::fs::read(dir.join("b.jpg")).unwrap(), original);
    let c = w.saved_edits("c.jpg");
    assert_eq!((c.tune.exposure, c.tune.contrast, c.tune.clarity), (0.0, 0.4, 0.5));
    assert!(w.app.last_paste.is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn pasting_onto_the_photo_in_the_edit_panel_is_one_step_and_waits_for_save() {
    let (mut w, dir) = viewing_files("paste_panel", &["a.jpg", "b.jpg"], dull_scene);
    let key = |name: &str| dir.join(name).to_string_lossy().into_owned();
    let original = std::fs::read(dir.join("b.jpg")).unwrap();
    w.click_and_wait("Edit");
    w.edit_ready();
    // What is in the panel is copied, saved or not.
    w.app.editor.as_mut().unwrap().change_for_test(|e| e.tune.exposure = 0.5);
    w.edit_ready();
    w.app.copy_edits(&key("a.jpg"));
    w.click("Save");
    w.saved();
    w.key(egui::Key::ArrowRight);
    w.edit_ready();
    w.app.open_paste_edits(&[key("b.jpg")]);
    for _ in 0..3 { w.frame(vec![]); }
    assert!(w.shows("The edits go into the Edit panel. Click Save there to keep them."));
    w.key(egui::Key::Enter);
    w.edit_ready();
    assert_eq!(w.edits().tune.exposure, 0.5);
    assert!(w.shows(crate::ui::photo_editor::UNSAVED));
    assert_eq!(std::fs::read(dir.join("b.jpg")).unwrap(), original, "nothing is saved yet");
    w.click_and_wait("Undo");
    assert!(w.edits().is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_paste_reaches_versions_and_reports_what_it_could_not_change() {
    let (mut w, dir) = viewing_files("paste_kinds", &["a.jpg", "b.jpg", "c.jpg"], dull_scene);
    watch(&mut w, &dir);
    let b = dir.join("b.jpg");
    let original = std::fs::read(&b).unwrap();
    w.edit_and_save(|e| e.tune.exposure = 1.0);
    w.app.editor = None;
    w.app.view_mode = ViewMode::Library;
    let (from, base, gone) = (w.item("a.jpg").key, w.item("b.jpg").key, w.item("c.jpg").key);
    w.app.new_version(&base);
    w.settle();
    let version = w.app.photos.iter().find(|p| p.is_version()).unwrap().clone();
    w.app.copy_edits(&from);
    std::fs::remove_file(dir.join("c.jpg")).unwrap();
    w.app.open_paste_edits(&[version.key.clone(), gone]);
    for _ in 0..3 { w.frame(vec![]); }
    w.click("Paste");
    w.pasted();
    assert_eq!(w.app.status_message, "Pasted edits onto 1 photo. 1 photo not changed (c.jpg: The file can't be found).");
    assert_eq!(w.app.saved_edits_of(&version).unwrap().tune.exposure, 1.0);
    assert_eq!(std::fs::read(&b).unwrap(), original, "a version has no file, and its photo stays as it was");
    assert!(w.saved_edits("b.jpg").is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn closing_while_pasting_finishes_the_photo_being_saved() {
    let (mut w, dir) = viewing_files("paste_close", &["a.jpg", "b.jpg", "c.jpg"], dull_scene);
    w.edit_and_save(|e| e.tune.exposure = 1.0);
    w.app.editor = None;
    w.app.view_mode = ViewMode::Library;
    for _ in 0..3 { w.frame(vec![]); }
    let keys: Vec<String> = w.app.photos.iter().map(|p| p.key.clone()).collect();
    w.app.copy_edits(&keys[0]);
    w.app.open_paste_edits(&keys);
    for _ in 0..3 { w.frame(vec![]); }
    w.click("Paste");
    assert!(w.app.paste_edits.is_some());
    assert!(w.close().iter().any(|c| c.contains("CancelClose")));
    w.pasted();
    // Each photo is either as it was, or saved with its edits written down.
    for name in ["b.jpg", "c.jpg"] {
        let changed = crate::saved_edits::kept_path(&dir.join(name)).is_file();
        assert_eq!(w.saved_edits(name).tune.exposure, if changed { 1.0 } else { 0.0 }, "{name}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Through the File menu, and with the settings that only RAW files have.
#[test]
fn raw_settings_are_pasted_onto_raws_and_the_raw_is_never_written_to() {
    let make = |file: &Path| if file.extension().is_some_and(|e| e == "dng") {
        std::fs::write(file, crate::export::tests::dng_with_camera_picture(1200, 800, (1200, 800))).unwrap()
    } else { dull_scene(file) };
    let (mut w, dir) = viewing_files("paste_raw", &["a.dng", "b.dng", "c.jpg"], make);
    let original = std::fs::read(dir.join("b.dng")).unwrap();
    w.click("File");
    w.frame(vec![]);
    w.click("Paste Edits...");
    assert!(w.app.paste_edits.is_none(), "greyed out with nothing copied");
    w.click("File");
    w.frame(vec![]);
    let usual = { let PhotoSource::Disk(path) = &w.app.photos[0].source; w.app.image_cache.disk_cache_handle().shows_camera_picture(path) };
    w.edit_and_save(|e| { e.camera_start = Some(!usual); e.auto_contrast = true; e.tune.exposure = 0.5; });
    w.click("File");
    w.frame(vec![]);
    w.click("Copy Edits");
    w.frame(vec![]);
    assert!(w.app.status_message.starts_with("Copied the edits of a.dng"), "{}", w.app.status_message);
    w.app.editor = None;
    w.app.view_mode = ViewMode::Library;
    w.app.selected_photo_keys = w.app.photos.iter().map(|p| p.key.clone()).collect();
    for _ in 0..3 { w.frame(vec![]); }
    w.click("File");
    w.frame(vec![]);
    w.click("Paste Edits onto 3 Photos...");
    for _ in 0..3 { w.frame(vec![]); }
    w.click("Paste");
    w.pasted();
    assert_eq!(w.app.status_message, "Pasted edits onto 2 photos.");
    let (raw, jpeg) = (w.saved_edits("b.dng"), w.saved_edits("c.jpg"));
    assert_eq!((raw.camera_start, raw.auto_contrast, raw.tune.exposure), (Some(!usual), true, 0.5));
    assert_eq!((jpeg.camera_start, jpeg.auto_contrast, jpeg.tune.exposure), (None, true, 0.5));
    assert_eq!(std::fs::read(dir.join("b.dng")).unwrap(), original);
    assert!(crate::saved_edits::own_look(&dir.join("b.dng"), 0).is_some(), "PicCraft shows it with the edits");
    assert_eq!(files_in(&dir), [".PicCraft", ".piccraft.json", "a.dng", "b.dng", "c.jpg"]);
    assert_eq!(files_in(&dir.join(".PicCraft")), ["c.jpg"], "originals only");
    w.click("File");
    w.frame(vec![]);
    w.click("Undo Paste Edits (2 Photos)");
    w.pasted();
    assert!(crate::saved_edits::own_look(&dir.join("b.dng"), 0).is_none() && w.saved_edits("c.jpg").is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}
