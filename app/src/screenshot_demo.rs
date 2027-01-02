//! Scripted states for retaking the website's screenshots. Used only with `--screenshot`, with
//! `PICCRAFT_SHOT` naming the picture, and only when the home folder is a throwaway one marked
//! with a `.piccraft-demo` file, so real albums, folders and photos can never appear.
//! `scripts/take_website_screenshots.sh` does all of that.

use super::*;

/// The picture asked for, if this is a demo home folder.
pub(super) fn requested() -> Option<String> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    if !Path::new(&home).join(".piccraft-demo").is_file() {
        return None;
    }
    std::env::var("PICCRAFT_SHOT").ok()
}

/// Frame at which the state is set, and at which the pretend pointer starts.
const SETUP_FRAME: usize = 20;
const ZOOM: f32 = 1.8;
const CLICK_FRAME: usize = 60;

impl PicCraftApp {
    pub(super) fn run_screenshot_demo(&mut self, ctx: &egui::Context) {
        let Some(shot) = self.demo_shot.clone() else {
            return;
        };
        // Draw larger on a screen that is not high-resolution, for a sharp picture.
        if self.frame_count == 2 {
            ctx.set_zoom_factor(ZOOM);
        }
        // Once the photo has been opened for editing.
        if self.frame_count as usize == CLICK_FRAME {
            if let Some(editor) = self.editor.as_mut() { editor.show_for_demo(&shot); }
            if shot == "edit-choice" { self.edit_shown_photo(); }
            if shot == "edit-unsaved" { self.unsaved = Some(Unsaved { after: After::ClosePanel, problem: None, changed: false }); }
        }
        if self.frame_count as usize != SETUP_FRAME {
            return;
        }
        let gallery = crate::sample_gallery::gallery_dir().unwrap_or_default();
        let gallery_key = normalize_folder_key(&gallery);

        // The albums of the older pictures, held in memory only.
        self.album_store = crate::albums::AlbumStore::load_from(None);
        let keys = |wanted: &[&str], photos: &[PhotoItem]| -> Vec<String> {
            photos
                .iter()
                .filter(|p| wanted.iter().any(|w| p.filename.starts_with(w)))
                .map(|p| p.key.clone())
                .collect()
        };
        let mut night = None;
        for (name, wanted) in [
            (
                "Best of 2024",
                &["Alpine", "Autumn", "Coastal", "Desert", "Lighthouse_03"][..],
            ),
            ("Garden Club", &["Orange", "Pink", "Purple", "Red"][..]),
            (
                "Night Skies",
                &["City_Night", "Fireworks", "Skyline", "Evening"][..],
            ),
        ] {
            if let Ok(id) = self.album_store.create(name) {
                let members = keys(wanted, &self.photos);
                self.album_store.add_photos(&id, &members);
                if name == "Night Skies" {
                    night = Some(id);
                }
            }
        }

        self.tree_mode = TreeViewMode::SimplifiedTreeView;
        self.rebuild_tree_structures();
        self.update_selected_folder(Some(gallery_key.clone()));
        match shot.as_str() {
            "raw-settings" => {
                // Illustrate the two sources with temporary Sample Gallery entries.
                // The underlying gallery files and the user's settings stay unchanged.
                let mut examples = self.photos.clone();
                for (i, photo) in examples.iter_mut().enumerate() {
                    let PhotoSource::Disk(path) = &mut photo.source;
                    path.set_extension(if i % 2 == 0 { "DNG" } else { "NEF" });
                }
                self.config.raw_camera_previews.insert("NEF".into(), true);
                self.raw_settings = Some(crate::raw_settings::Dialog::open(&self.config, examples.iter()));
            }
            "raw-review" => {
                let key = self.demo_add_raws(&gallery);
                self.open_raw_review(&key, ctx);
                if let Some(review) = self.raw_review.as_mut() { review.mark_for_demo(); }
            }
            // The RAWs are on disk but not listed, so PicCraft offers to scan for them.
            "raw-scan" => {
                self.update_selected_folder(Some(normalize_folder_key(&gallery.join("Landscapes"))));
            }
            // Pairs in the thumbnails, and two of them in Compare.
            "raw-pair-grid" | "raw-pair-compare" => {
                self.demo_add_raws(&gallery);
                self.config.pair_raw_jpeg = true;
                self.update_selected_folder(Some(normalize_folder_key(&gallery.join("Landscapes"))));
                self.ensure_filtered_cache();
                if shot == "raw-pair-compare" {
                    let mut pairs: Vec<String> = self.pairs.visible.keys().cloned().collect();
                    pairs.sort();
                    pairs.truncate(2);
                    self.open_compare(ctx, &pairs);
                }
            }
            "raw-pair-viewer" | "raw-pair-viewer-raw" => {
                self.demo_add_raws(&gallery);
                self.config.pair_raw_jpeg = true;
                self.config.right_panel_open = true;
                self.selected_photo_key = self.photos.iter()
                    .find(|p| p.filename.eq_ignore_ascii_case("Alpine_Sunrise.jpg")).map(|p| p.key.clone());
                self.selected_photo_keys = self.selected_photo_key.iter().cloned().collect();
                self.view_mode = ViewMode::Viewer;
                self.viewer.reset_view();
                if shot == "raw-pair-viewer-raw" {
                    self.viewer.raw_shown_for = self.selected_photo_key.clone();
                }
            }
            "collage" | "collage-scattered" | "web-page" => {
                use crate::ui::library_view::Creation;
                let chosen = keys(&["Alpine_Sunrise", "Autumn", "Coastal", "Desert", "Lighthouse_03", "Orange", "Purple", "Fireworks_02", "Skyline"], &self.photos);
                let what = if shot == "web-page" { Creation::WebPage } else { Creation::Collage };
                self.start_creation(&chosen, "Best of 2024", what);
                if let Some(maker) = self.collage.as_mut().filter(|_| shot == "collage-scattered") {
                    maker.design = crate::collage::Design { layout: crate::collage::Layout::Scattered, page: 1.5, spacing: 0.25, background: [0x24, 0x3B, 0x55], seed: 4 };
                }
            }
            // `CARD/DCIM` in the demo home stands for a memory card.
            "import" => {
                let Some(home) = gallery.parent() else { return };
                self.open_import();
                if let Some(dialog) = self.import.as_mut() {
                    dialog.choices.destination = Some(home.join("Pictures"));
                    dialog.words = "Birthday".into();
                    dialog.show_cards(vec![crate::import::Card { name: "NIKON Z F (E:)".into(), photos: home.join("CARD").join("DCIM"), removable: true }]);
                }
            }
            "edit-choice" => {
                self.demo_add_raws(&gallery);
                self.config.pair_raw_jpeg = true;
                self.selected_photo_key = self.photos.iter()
                    .find(|p| p.filename.eq_ignore_ascii_case("Alpine_Sunrise.jpg")).map(|p| p.key.clone());
                self.selected_photo_keys = self.selected_photo_key.iter().cloned().collect();
                self.view_mode = ViewMode::Viewer;
                self.viewer.reset_view();
            }
            "edit-raw" | "edit-raw-source" | "edit-denoise" => {
                self.demo_add_raws(&gallery);
                self.selected_photo_key = self.photos.iter()
                    .find(|p| p.filename.eq_ignore_ascii_case(if shot == "edit-denoise" { "Evening_Fjord.dng" } else { "Alpine_Sunrise.dng" })).map(|p| p.key.clone());
                self.view_mode = ViewMode::Viewer;
                self.viewer.reset_view();
                self.toggle_editor();
            }
            "nef-help" => self.nef_help = Some(crate::ui::nef_help::NefHelp { name: "DSC_0123.NEF".into(), by_itself: true }),
            "noise-help" => self.show_noise_help = true,
            "kept-note" => if let Some(photo) = self.photos.first() {
                self.kept_note = Some(crate::ui::kept_note::KeptNote::new(photo.key.clone(), "DSC_0123.dng".into()));
            },
            "nef-after" => {
                let Some(mut nef) = self.photos.first().cloned() else { return };
                (nef.filename, nef.file_size) = ("DSC_0123.NEF".into(), 19_800_000);
                self.nef_after = vec![crate::ui::nef_after::NefAfter { nef, dng: "DSC_0123.dng".into(), choice: Default::default(), always: false, versions: 0 }];
            }
            "smart-album" => {
                self.selected_album_id = self.album_store.create_smart("Four Stars and Up", "rating:4+", None).ok();
            }
            "smart-album-tag" => {
                self.selected_album_id = self.album_store.create_smart("Mountain JPEGs", "tag:mountains type:jpg", None).ok();
            }
            "smart-album-flag" | "smart-album-rule" => {
                self.selected_album_id = self.album_store.create_smart("Best Night Picks", "tag:night rating:4 flag:picked", None).ok();
                if shot.ends_with("rule") { if let Some(id) = self.selected_album_id.clone() { self.edit_smart_album(&id); } }
            }
            "search-stars" => self.search_query = "tag:night rating:4 flag:picked".into(),
            "startup-check" => {
                self.is_scanning = true;
                self.scan_progress = Some(ScanProgressState {
                    stage: String::new(), processed: 2900, total: 4600, sampled_at: Instant::now(), remaining: None,
                });
            }
            "sidebar-collapsed" => self.config.left_panel_open = false,
            "viewer-maximized" => {
                self.selected_photo_key = keys(&["Alpine_Sunrise"], &self.photos).pop();
                self.selected_photo_keys = self.selected_photo_key.iter().cloned().collect();
                self.view_mode = ViewMode::Viewer;
                self.viewer.reset_view();
                self.viewer.maximized = true;
            }
            "diagnostics" => self.diagnostics.enabled = true,
            // The folder or photo is named in the environment, for files put in the demo gallery beforehand.
            "a-folder" | "a-photo" | "edit-photo" | "edit-closed" | "edit-lines-three" | "edit-lines-after" => {
                let wanted = std::env::var("PICCRAFT_SHOT_FILE").unwrap_or_default();
                let Some(folder) = gallery.join(&wanted).parent().map(Path::to_path_buf) else { return };
                self.update_selected_folder(Some(normalize_folder_key(&folder)));
                self.config.right_panel_open = shot == "a-folder";
                let name = Path::new(&wanted).file_name().unwrap_or_default().to_string_lossy().into_owned();
                self.selected_photo_key = self.photos.iter().find(|p| p.filename == name).map(|p| p.key.clone());
                self.selected_photo_keys = self.selected_photo_key.iter().cloned().collect();
                if shot != "a-folder" {
                    self.view_mode = ViewMode::Viewer;
                    self.viewer.reset_view();
                }
                if shot.starts_with("edit") { self.toggle_editor(); }
            }
            "versions" | "version-viewer" => {
                self.update_selected_folder(Some(normalize_folder_key(&gallery.join("Landscapes"))));
                let Some(photo) = keys(&["Alpine_Sunrise"], &self.photos).first().and_then(|k| self.photos.iter().find(|p| p.key == *k)).cloned() else { return };
                let crate::model::PhotoSource::Disk(path) = &photo.source;
                let square = crate::photo_edit::Edits { crop: Some([0.0, 0.0, 0.6, 1.0]), auto_contrast: true, ..Default::default() };
                let mut gray = crate::photo_edit::Edits::default();
                let effect = crate::photo_edit::Effect::BlackWhite;
                gray.effects[effect.index()] = Some(effect.start());
                for (name, edits) in [("black and white", gray), ("square", square)] {
                    let history = crate::saved_edits::History { states: vec![Default::default(), edits], at: 1 };
                    if let Ok(value) = crate::saved_edits::version_value(path, 0, 0, history, None) {
                        // The picture is drawn from the file, which this window's own tags are never saved in.
                        let _ = crate::tags::TagStore::new(true).add_version(&photo, Some(name), value.clone());
                        let _ = self.tag_store.add_version(&photo, Some(name), value);
                    }
                }
                self.sync_versions();
                self.ensure_filtered_cache();
                self.selected_photo_key = self.photos.iter().find(|p| p.version() == Some("square")).map(|p| p.key.clone());
                self.selected_photo_keys = self.selected_photo_key.iter().cloned().collect();
                if shot == "version-viewer" {
                    self.view_mode = ViewMode::Viewer;
                    self.viewer.reset_view();
                    self.toggle_editor();
                }
            }
            "paste-edits" => {
                self.update_selected_folder(Some(normalize_folder_key(&gallery.join("Landscapes"))));
                self.ensure_filtered_cache();
                let shown: Vec<PhotoItem> = self.cached_filtered_indices.iter().filter_map(|&i| self.photos.get(i)).cloned().collect();
                let Some(from) = shown.iter().find(|p| p.filename.starts_with("Alpine_Sunrise.")).cloned() else { return };
                let mut edits = crate::photo_edit::Edits { crop: Some([0.0, 0.1, 0.9, 1.0]), straighten: 1.5, ..Default::default() };
                (edits.tune.exposure, edits.tune.shadows, edits.tune.temperature, edits.tune.vibrance) = (0.25, 0.3, 0.15, 0.2);
                edits.effects[crate::photo_edit::Effect::Vignette.index()] = Some(crate::photo_edit::Effect::Vignette.start());
                let others: Vec<PhotoItem> = shown.into_iter().filter(|p| p.key != from.key).take(5).collect();
                // One of them was edited before.
                if let Some(photo) = others.first() {
                    let crate::model::PhotoSource::Disk(path) = &photo.source;
                    let earlier = crate::photo_edit::Edits { auto_contrast: true, ..Default::default() };
                    let history = crate::saved_edits::History { states: vec![Default::default(), earlier], at: 1 };
                    if let Ok(value) = crate::saved_edits::version_value(path, 0, 0, history, None) { let _ = self.tag_store.set_edits(photo, value, 0); }
                }
                self.copied_edits = Some(crate::copy_edits::Copied { key: from.key.clone(), name: from.filename.clone(), edits, raw: false });
                let chosen: Vec<String> = others.iter().map(|p| p.key.clone()).collect();
                self.selected_photo_keys = chosen.iter().cloned().collect();
                self.open_paste_edits(&chosen);
            }
            "photo-tray" => {
                let held = keys(&["Alpine", "Autumn", "Fireworks_02", "Orange", "Skyline", "Lighthouse_03"], &self.photos);
                self.hold_photos(&held);
            }
            "edit-effects" | "edit-crop" | "edit-split" | "edit-tuning" | "edit-frame" | "edit-showcase" | "edit-showcase-two" | "edit-border" | "edit-focus" | "edit-saved" | "edit-art" | "edit-toy" | "edit-lines" | "edit-clipping" | "edit-noise" | "edit-sharpen" | "edit-history" | "edit-unsaved" => {
                let folder = gallery.join("Landscapes");
                self.update_selected_folder(Some(normalize_folder_key(&folder)));
                self.selected_photo_key = keys(&[if shot == "edit-noise" { "Autumn_Hills" } else { "Alpine_Sunrise" }], &self.photos).first().cloned();
                self.view_mode = ViewMode::Viewer;
                self.viewer.reset_view();
                self.toggle_editor();
            }
            "tagging" => {
                self.selected_album_id = night;
                let chosen = keys(
                    &["City_Night_01", "City_Night_03", "Fireworks_02", "Skyline"],
                    &self.photos,
                );
                self.selected_photo_key = chosen.first().cloned();
                self.selected_photo_keys = chosen.into_iter().collect();
                self.config.right_panel_open = true;
            }
            "viewer" | "photo-details" | "map" | "map-large" => {
                if shot.starts_with("map") {
                    // Squares saved beforehand, so that taking the picture asks the map server for nothing.
                    self.map = crate::ui::map_pane::MapPane::new(std::env::var_os("PICCRAFT_MAP_FOLDER").map(Into::into));
                    self.config.show_map = true;
                    self.map.large = shot == "map-large";
                }
                if shot != "viewer" {
                    // The Inspector's camera details and GPS row need a photo that has them: put
                    // made-up EXIF into the demo copy of Alpine_Sunrise.png first.
                    self.config.right_panel_open = true;
                    self.config.right_info_height = 640.0;
                    self.config.right_tags_expanded = false;
                    self.config.right_recs_expanded = false;
                }
                if let Some(key) = keys(&["Alpine_Sunrise"], &self.photos).first() {
                    self.selected_photo_key = Some(key.clone());
                    self.selected_photo_keys = std::iter::once(key.clone()).collect();
                    let folder = gallery.join("Landscapes");
                    self.update_selected_folder(Some(normalize_folder_key(&folder)));
                    self.selected_photo_key = Some(key.clone());
                    self.view_mode = ViewMode::Viewer;
                    self.viewer.reset_view();
                }
            }
            "slideshow" => {
                if let Some(key) = keys(&["Alpine_Sunrise"], &self.photos).first() {
                    let folder = gallery.join("Landscapes");
                    self.update_selected_folder(Some(normalize_folder_key(&folder)));
                    self.selected_photo_key = Some(key.clone());
                    self.view_mode = ViewMode::Viewer;
                    self.ensure_filtered_cache();
                    self.start_slideshow(ctx);
                }
            }
            "delete-folder" => {
                let folder = normalize_folder_key(&gallery.join("Celebrations"));
                self.update_selected_folder(Some(folder.clone()));
                self.request_delete_folder(&folder, ctx);
            }
            "tutorial-intro" => {
                let tutorial = crate::ui::tutorial::Tutorial::OpenPhoto;
                let mut player = crate::ui::tutorial::TutorialPlayer::new(tutorial);
                if std::env::var_os("PICCRAFT_SHOT_PLAY").is_some() {
                    player.play_from(20.0);
                }
                self.tutorial = Some(player);
            }
            "compare-subfolders" => {
                self.update_selected_folder(Some(normalize_folder_key(&gallery)));
                self.ensure_filtered_cache();
                let mut folders = std::collections::HashSet::new();
                let chosen: Vec<String> = self
                    .photos
                    .iter()
                    .filter(|p| p.folder_name != "Compare" && folders.insert(p.folder_key.clone()))
                    .take(3)
                    .map(|p| p.key.clone())
                    .collect();
                self.open_compare(ctx, &chosen);
            }
            "compare-button" | "compare" | "compare-zoom" => {
                let folder = gallery.join("Compare");
                self.update_selected_folder(Some(normalize_folder_key(&folder)));
                self.ensure_filtered_cache();
                let chosen: Vec<String> = self
                    .photos
                    .iter()
                    .filter(|p| p.folder_name == "Compare")
                    .take(4)
                    .map(|p| p.key.clone())
                    .collect();
                if shot == "compare" || shot == "compare-zoom" {
                    self.open_compare(ctx, &chosen);
                    if shot == "compare-zoom" {
                        if let Some(c) = self.compare.as_mut() {
                            c.zoom_by(3.0, Some(egui::vec2(60.0, -40.0)), ctx.pixels_per_point());
                        }
                    }
                } else {
                    let three: Vec<String> = chosen.into_iter().take(3).collect();
                    self.selected_photo_key = three.first().cloned();
                    self.selected_photo_keys = three.into_iter().collect();
                }
            }
            "sample-only" => {
                self.set_sample_gallery_only(true);
                let folder = gallery.join("Landscapes");
                self.update_selected_folder(Some(normalize_folder_key(&folder)));
            }
            "beta10-tools" => {
                self.set_sample_gallery_only(true);
                self.config.right_panel_open = false;
                self.update_selected_folder(Some(gallery_key));
            }
            "list-view" | "list-click" | "list-resize" | "list-tag" | "list-tag-far" => {
                self.list_view = true;
                self.sort_field = SortField::Rating;
                let folder = gallery.join("Landscapes");
                self.update_selected_folder(Some(normalize_folder_key(&folder)));
            }
            "drag-select" => {
                let folder = gallery.join("Landscapes");
                self.update_selected_folder(Some(normalize_folder_key(&folder)));
            }
            "cache-location" => {
                let mut dlg = crate::ui::cache_location_dialog::CacheLocationDialog::new();
                dlg.target = Some(std::path::PathBuf::from(
                    "/Volumes/Photos Drive/PicCraft Cache",
                ));
                self.cache_location = Some(dlg);
            }
            "folder-manager" => self.folder_manager.open = true,
            "ignored-folders" => {
                self.config.ignored_folder_names = vec!["*_thumbs".into(), "_thumbnails".into()];
                self.ignored_folders.open = true;
            }
            "filtered" => {
                self.search_query = "tag:night".into();
                self.marks_filter.min_rating = 4;
            }
            "sorted" => self.sort_field = SortField::Date,
            _ => {}
        }
    }

    /// Lists the made-up `.dng` files in the demo copy of the Landscapes folder, which
    /// `scripts/make_demo_raws.py` puts beside JPEGs of the same name, and shows that folder.
    fn demo_add_raws(&mut self, gallery: &Path) -> String {
        let folder = gallery.join("Landscapes");
        let mut raws = Vec::new();
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let key = path.to_string_lossy().into_owned();
            // A frame can be drawn in two passes, which runs this twice.
            if !crate::scanner::is_raw_extension(&path) || self.photos.iter().any(|p| p.key == key) { continue; }
            let jpeg = path.with_extension("jpg");
            let Some(partner) = self.photos.iter().find(|p| Path::new(&p.key) == jpeg) else { continue };
            let mut raw = partner.clone();
            raw.key = key;
            raw.filename = entry.file_name().to_string_lossy().into_owned();
            raw.file_size = entry.metadata().map_or(0, |m| m.len());
            raw.format_label = "DNG".into();
            raw.dimensions = None;
            raw.source = PhotoSource::Disk(path);
            raws.push(raw);
        }
        self.photos.extend(raws);
        self.refresh_photo_canon_cache();
        self.photos_generation += 1;
        let key = normalize_folder_key(&folder);
        self.update_selected_folder(Some(key.clone()));
        key
    }

    /// Opens the Ratings & Flags menu by clicking it.
    pub(super) fn screenshot_demo_input(&self, input: &mut egui::RawInput) {
        if self.demo_shot.as_deref() == Some("beta10-tools") {
            let at = egui::Pos2::new(132.0, 10.0);
            let click = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            match (self.frame_count as usize).checked_sub(CLICK_FRAME) {
                Some(0) => input.events.push(egui::Event::PointerMoved(at)),
                Some(2) => input.events.push(click(true)),
                Some(3) => input.events.push(click(false)),
                Some(5) => input
                    .events
                    .push(egui::Event::PointerMoved(egui::Pos2::new(20.0, 400.0))),
                _ => {}
            }
            return;
        }
        if matches!(self.demo_shot.as_deref(), Some("raw-scan" | "paste-menu")) {
            // Right-click the gallery and point at Scan for RAW, or a folder in it and Paste Picture.
            let (folder, item) = if self.demo_shot.as_deref() == Some("raw-scan") {
                (egui::Pos2::new(150.0, 159.0), egui::Pos2::new(200.0, 433.0))
            } else {
                (egui::Pos2::new(120.0, 181.0), egui::Pos2::new(180.0, 352.0))
            };
            let click = |pressed| egui::Event::PointerButton {
                pos: folder,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: Default::default(),
            };
            match (self.frame_count as usize).checked_sub(CLICK_FRAME) {
                Some(0) => input.events.push(egui::Event::PointerMoved(folder)),
                Some(2) => input.events.push(click(true)),
                Some(3) => input.events.push(click(false)),
                Some(6) => input.events.push(egui::Event::PointerMoved(item)),
                _ => {}
            }
            return;
        }
        if matches!(
            self.demo_shot.as_deref(),
            Some("list-resize" | "list-tag" | "list-tag-far")
        ) {
            let resize = self.demo_shot.as_deref() == Some("list-resize");
            // Resize: drag the line between Name and Tags to the left. Tag: click the first tag.
            let (from, to) = if resize {
                (egui::Pos2::new(631.0, 146.0), egui::Pos2::new(500.0, 146.0))
            } else {
                {
                    let p = if self.demo_shot.as_deref() == Some("list-tag-far") {
                        egui::Pos2::new(745.0, 416.0)
                    } else {
                        egui::Pos2::new(672.0, 185.0)
                    };
                    (p, p)
                }
            };
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            match (self.frame_count as usize).checked_sub(CLICK_FRAME) {
                Some(0) => input.events.push(egui::Event::PointerMoved(from)),
                Some(3) => input.events.push(button(from, true)),
                Some(n @ 5..=14) => {
                    let t = (n - 4) as f32 / 10.0;
                    input
                        .events
                        .push(egui::Event::PointerMoved(from + (to - from) * t));
                }
                Some(16) => input.events.push(button(to, false)),
                _ => {}
            }
            return;
        }
        if self.demo_shot.as_deref() == Some("list-click") {
            // Click the Size heading, then the Size heading again.
            let at = egui::Pos2::new(1030.0, 146.0);
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            match (self.frame_count as usize).checked_sub(CLICK_FRAME) {
                Some(0) => input.events.push(egui::Event::PointerMoved(at)),
                Some(2) => input.events.push(button(true)),
                Some(3) => input.events.push(button(false)),
                Some(10) => input.events.push(button(true)),
                Some(11) => input.events.push(button(false)),
                _ => {}
            }
            return;
        }
        if self.demo_shot.as_deref() == Some("drag-select") {
            // A drag that starts in the empty space above the first photo and sweeps across five.
            let (from, to) = (egui::Pos2::new(257.0, 150.0), egui::Pos2::new(640.0, 305.0));
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            match (self.frame_count as usize).checked_sub(CLICK_FRAME) {
                Some(0) => input.events.push(egui::Event::PointerMoved(from)),
                Some(2) => input.events.push(button(from, true)),
                Some(n @ 4..=14) => {
                    let t = (n - 4) as f32 / 10.0;
                    input
                        .events
                        .push(egui::Event::PointerMoved(from + (to - from) * t));
                }
                _ => {}
            }
            return;
        }
        if self.demo_shot.as_deref() != Some("ratings-menu") {
            return;
        }
        let Some(button) = self.demo_anchor else {
            return;
        };
        let click = |pressed| egui::Event::PointerButton {
            pos: button.center(),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        match (self.frame_count as usize).checked_sub(CLICK_FRAME) {
            Some(0) => input
                .events
                .push(egui::Event::PointerMoved(button.center())),
            Some(2) => input.events.push(click(true)),
            Some(3) => input.events.push(click(false)),
            // Away from the button, so its tooltip does not cover the menu.
            Some(5) => input
                .events
                .push(egui::Event::PointerMoved(egui::Pos2::new(20.0, 400.0))),
            _ => {}
        }
    }
}
