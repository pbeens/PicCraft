//! Opening one photo named on the command line.
//!
//! The photo opens in the Photo Viewer straight away. If its folder isn't in the Watch List it is
//! shown on its own: it joins the in-memory library only while it is open, so tags, ratings and
//! the rest work as usual, and the Watch List is left alone unless the person chooses to add it.

use super::*;

/// How many folders the offer lists at most: the photo's own and three above it.
const OFFER_LEVELS: usize = 4;

pub(super) struct OpenedPhoto {
    item: PhotoItem,
    /// Folders offered for the Watch List, nearest first. Empty once answered, or if the photo
    /// is already under a watched folder.
    offer: Vec<PathBuf>,
    /// Whether it was put in the library here, rather than being there already.
    added: bool,
}

/// The absolute form of `path` with `.` and `..` resolved by name. Symlinks are left alone, so
/// the result still matches the folder paths in the Watch List.
fn tidy_path(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut out = PathBuf::new();
    for part in absolute.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

fn photo_item(path: &Path) -> Result<PhotoItem, String> {
    let meta = std::fs::metadata(path).map_err(|_| format!("Couldn't find {}.", path.display()))?;
    if !meta.is_file() || !crate::scanner::is_supported_image(path) {
        return Err(format!(
            "PicCraft can't open {}: it isn't a supported photo.",
            path.display()
        ));
    }
    let parent = path
        .parent()
        .ok_or_else(|| format!("Couldn't open {}.", path.display()))?;
    let folder_key = normalize_folder_key(parent);
    let folder_name = parent
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| folder_key.clone());
    Ok(PhotoItem {
        key: path.to_string_lossy().to_string(),
        source: PhotoSource::Disk(path.to_path_buf()),
        filename: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string(),
        folder_key,
        folder_name,
        file_size: meta.len(),
        modified_secs: meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs() as i64),
        format_label: path.extension().map_or_else(
            || "IMG".to_string(),
            |e| e.to_string_lossy().to_ascii_uppercase(),
        ),
        dimensions: None,
    })
}

fn is_inside(folder: &Path, root: &Path) -> bool {
    canonical_key_in_view(
        &canonical_folder_key(&normalize_folder_key(folder)),
        &canonical_folder_key(&normalize_folder_key(root)),
        true,
    )
}

/// Whether the library shows this photo: it is under a watched folder that isn't hidden, and that
/// folder doesn't exclude it. A folder can be in the Watch List and still not show its photos.
fn library_lists(watched: &[crate::model::WatchedFolder], photo: &Path) -> bool {
    let folder = photo.parent().unwrap_or(photo);
    watched.iter().any(|wf| {
        !wf.hidden
            && is_inside(folder, &wf.path)
            && !wf.excluded.iter().any(|ex| is_inside(photo, ex))
    })
}

/// The photo's folder and its parents, stopping before anything too big to watch by accident: the
/// home folder or above, a whole drive, or a mounted volume.
fn folders_to_offer(photo: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    photo
        .ancestors()
        .skip(1)
        .take_while(|dir| {
            let too_big = dir.parent().is_none()
                || home.is_some_and(|home| {
                    // The Mac's Library and cloud-drive containers hold far more than photos.
                    home.starts_with(dir)
                        || *dir == home.join("Library")
                        || *dir == home.join("Library/CloudStorage")
                })
                || matches!(
                    dir.parent().and_then(Path::to_str),
                    Some("/Volumes" | "/Users" | "/home" | "/media" | "/mnt")
                );
            !too_big
        })
        .take(OFFER_LEVELS)
        .map(Path::to_path_buf)
        .collect()
}

impl PicCraftApp {
    pub fn attach_instance(
        &mut self,
        instance: crate::single_instance::Instance,
        ctx: egui::Context,
    ) {
        instance.wake_with(ctx);
        self.instance = Some(instance);
    }

    /// Shows the window, and the photo if one was named, when PicCraft is launched again.
    pub(super) fn poll_other_launches(&mut self, ctx: &egui::Context) {
        #[allow(unused_mut)]
        let mut requests = self
            .instance
            .as_ref()
            .map(|i| i.take_requests())
            .unwrap_or_default();
        #[cfg(target_os = "macos")]
        requests.extend(crate::mac_open::take().into_iter().map(Some));
        for request in requests {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            let Some(path) = request else {
                continue;
            };
            // Get out of the way of the photo that was asked for.
            if self.slideshow.take().is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            self.compare = None;
            self.tutorial = None;
            self.drop_opened_photo();
            self.open_from_command_line(&path);
        }
    }

    /// Stops showing a photo on its own, taking it back out of the library if it isn't part of it.
    fn drop_opened_photo(&mut self) {
        let Some(OpenedPhoto { item, .. }) = self.opened_photo.take() else {
            return;
        };
        if self.photo_index_by_key.contains_key(&item.key) && !self.scan_will_list(&item) {
            self.photos.retain(|p| p.key != item.key);
            self.selected_photo_keys.remove(&item.key);
            if self.selected_photo_key.as_deref() == Some(item.key.as_str()) {
                self.selected_photo_key = None;
            }
            self.opened_photo_changed_library();
        } else {
            self.filter_cache_key = None;
            self.ensure_filtered_cache();
        }
    }

    /// Opens the photo at `path` in the Photo Viewer.
    pub fn open_from_command_line(&mut self, path: &Path) {
        let path = tidy_path(path);
        let item = match photo_item(&path) {
            Ok(item) => item,
            Err(message) => {
                self.status_message = message;
                return;
            }
        };
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from);
        let offer = if self.config.sample_gallery_only || self.scan_will_list(&item) {
            Vec::new()
        } else {
            folders_to_offer(&path, home.as_deref())
        };
        // The photo was asked for, so don't hold it behind the library preparation screen.
        self.prep_mode_cancelled = true;
        self.view_mode = ViewMode::Viewer;
        self.viewer.reset_view();
        self.set_single_photo_selection(Some(item.key.clone()));
        self.opened_photo = Some(OpenedPhoto {
            item,
            offer,
            added: false,
        });
    }

    /// Whether a scan of the Watch List will list this photo.
    fn scan_will_list(&self, item: &PhotoItem) -> bool {
        let PhotoSource::Disk(path) = &item.source;
        library_lists(&shown_watched_folders(&self.config), path)
    }

    /// Keeps the opened photo in the library while it is being viewed, and hands over to ordinary
    /// folder browsing once a scan has listed it. Called every frame.
    pub(super) fn sync_opened_photo(&mut self) {
        let Some(opened) = &self.opened_photo else {
            return;
        };
        let item = opened.item.clone();
        let added = opened.added;
        let listed = self.photo_index_by_key.contains_key(&item.key);

        if self.view_mode != ViewMode::Viewer {
            self.drop_opened_photo();
            return;
        }

        // Renamed while open: follow it.
        if !listed {
            let renamed = self
                .selected_photo_key
                .as_deref()
                .filter(|k| *k != item.key)
                .and_then(|k| self.photo_index_by_key.get(k))
                .map(|&i| self.photos[i].clone());
            if let Some(renamed) = renamed {
                if let Some(opened) = &mut self.opened_photo {
                    opened.item = renamed;
                }
                return;
            }
        }

        let scanned = self.scan_rx.is_none() && !self.startup_pending_init;
        // A photo the library already holds needn't wait for a scan that is still running.
        let known = !added && listed && tree_contains_folder(&self.tree_roots, &item.folder_key);
        if (scanned || known) && self.scan_will_list(&item) {
            let folder = canonical_folder_key(&item.folder_key);
            let found = self
                .photos
                .iter()
                .find(|p| {
                    p.filename.eq_ignore_ascii_case(&item.filename)
                        && canonical_folder_key(&p.folder_key) == folder
                })
                .map(|p| (p.key.clone(), p.folder_key.clone()));
            if let Some((key, folder_key)) = found {
                self.opened_photo = None;
                self.selected_album_id = None;
                self.selected_tag_key = None;
                self.search_query.clear();
                self.marks_filter = MarksFilter::default();
                self.date_range.clear();
                // Show the folder in the sidebar, even if the folders above it are closed.
                expand_ancestors_of_folder(&self.tree_roots, &folder_key, &mut self.expanded_keys);
                self.update_selected_folder(Some(folder_key));
                crate::ui::tree_panel::request_scroll_to_selected_folder();
                self.set_single_photo_selection(Some(key));
                self.filter_cache_key = None;
                self.ensure_filtered_cache();
                return;
            }
        }

        // Saved tags and ratings for its folder, so they show and are never written over.
        self.tag_store.ensure_photo_sidecar_loaded(&item);
        if self.selected_photo_key.as_deref() != Some(item.key.as_str()) {
            self.set_single_photo_selection(Some(item.key.clone()));
        }
        if !listed {
            self.photos.push(item);
            if let Some(opened) = &mut self.opened_photo {
                opened.added = true;
            }
            self.opened_photo_changed_library();
            // Keywords already inside the file are read the same way as for any other photo.
            self.needs_hydration = true;
        }
    }

    fn opened_photo_changed_library(&mut self) {
        self.refresh_photo_canon_cache();
        self.photos_generation = self.photos_generation.wrapping_add(1);
        self.filter_cache_key = None;
        self.drop_stale_filtered_indices();
        self.ensure_filtered_cache();
    }

    /// While a photo is open on its own, it is the only one the viewer steps through.
    pub(super) fn show_only_opened_photo(&mut self) {
        if let Some(&idx) = self
            .opened_photo
            .as_ref()
            .and_then(|o| self.photo_index_by_key.get(&o.item.key))
        {
            self.cached_filtered_indices = vec![idx];
            self.cached_folder_sections.clear();
        }
    }

    /// Whether the offer to add a folder is waiting for an answer.
    pub(super) fn opened_photo_offer_pending(&self) -> bool {
        self.opened_photo
            .as_ref()
            .is_some_and(|o| !o.offer.is_empty())
    }

    pub(super) fn dismiss_opened_photo_offer(&mut self) {
        if let Some(opened) = &mut self.opened_photo {
            opened.offer.clear();
        }
    }

    /// The offer to add the opened photo's folder, or one above it, to the Watch List. It sits at
    /// the top centre with the rest of the window dimmed, so it is answered first.
    pub(super) fn show_opened_photo_offer(&mut self, ctx: &egui::Context) {
        let Some(opened) = self.opened_photo.as_ref().filter(|o| !o.offer.is_empty()) else {
            return;
        };
        let mut chosen = None;
        let mut dismissed = false;

        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("opened_photo_offer_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                // Takes the clicks and scrolling meant for what is behind it.
                ui.allocate_response(screen.size(), egui::Sense::click_and_drag());
                ui.painter()
                    .rect_filled(screen, 0.0, Color32::from_black_alpha(140));
            });
        egui::Area::new(egui::Id::new("opened_photo_offer"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 110.0])
            .show(ctx, |ui| {
                egui::Frame::window(ui.style()).inner_margin(16.0).show(ui, |ui| {
                    ui.set_width(340.0);
                    ui.vertical_centered(|ui| {
                        ui.label(egui::RichText::new("Add this folder to the Watch List?").heading());
                        ui.add_space(6.0);
                        ui.label("This photo is open on its own. Add a folder to browse the photos around it.");
                        ui.add_space(10.0);
                        for (level, folder) in opened.offer.iter().enumerate() {
                            let name = folder.file_name().unwrap_or_default().to_string_lossy();
                            let what = match level {
                                0 => "This folder".to_string(),
                                1 => "1 level up".to_string(),
                                n => format!("{n} levels up"),
                            };
                            if ui
                                .button(format!("{what}: {name}"))
                                .on_hover_text(folder.display().to_string())
                                .clicked()
                            {
                                chosen = Some(folder.clone());
                            }
                        }
                        ui.add_space(10.0);
                        dismissed = ui.button("Not now (Esc)").clicked();
                    });
                });
            });
        if chosen.is_some() || dismissed {
            self.dismiss_opened_photo_offer();
        }
        if let Some(folder) = chosen {
            self.add_watched_folders(vec![folder], WatchMode::ScanAlways, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_the_folder_and_parents_but_never_home_or_a_whole_volume() {
        let home = Path::new("/Users/sam");
        let offer = |photo: &str| folders_to_offer(Path::new(photo), Some(home));
        assert_eq!(
            offer("/Users/sam/Pictures/2024/June/Trip/a.jpg"),
            [
                "/Users/sam/Pictures/2024/June/Trip",
                "/Users/sam/Pictures/2024/June",
                "/Users/sam/Pictures/2024",
                "/Users/sam/Pictures",
            ]
            .map(PathBuf::from)
        );
        assert_eq!(
            offer("/Users/sam/Desktop/a.jpg"),
            [PathBuf::from("/Users/sam/Desktop")]
        );
        assert!(offer("/Users/sam/a.jpg").is_empty());
        assert_eq!(
            offer("/Users/sam/Library/CloudStorage/OneDrive/a.jpg"),
            [PathBuf::from("/Users/sam/Library/CloudStorage/OneDrive")]
        );
        assert!(offer("/Volumes/Card/a.jpg").is_empty());
        assert_eq!(
            offer("/Volumes/Card/DCIM/a.jpg"),
            [PathBuf::from("/Volumes/Card/DCIM")]
        );
    }

    #[test]
    fn hidden_and_excluded_folders_do_not_count_as_watched() {
        use crate::model::WatchedFolder;
        let watched = |path: &str, hidden: bool, excluded: &[&str]| WatchedFolder {
            path: PathBuf::from(path),
            mode: WatchMode::ScanAlways,
            excluded: excluded.iter().map(PathBuf::from).collect(),
            hidden,
        };
        let list = [
            watched("/Users/sam", true, &[]),
            watched("/Users/sam/Trips", false, &["/Users/sam/Trips/Private"]),
        ];
        let lists = |photo: &str| library_lists(&list, Path::new(photo));
        assert!(lists("/Users/sam/Trips/2024/a.jpg"));
        assert!(!lists("/Users/sam/Desktop/a.jpg"));
        assert!(!lists("/Users/sam/Trips/Private/a.jpg"));
    }

    #[test]
    fn tidies_dots_out_of_a_path() {
        assert_eq!(
            tidy_path(Path::new("/a/b/./../c/d.jpg")),
            std::path::absolute("/a/c/d.jpg").unwrap()
        );
    }

    #[test]
    fn refuses_files_that_are_not_photos() {
        let dir = std::env::temp_dir().join(format!("piccraft-open-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = dir.join("notes.txt");
        std::fs::write(&text, "x").unwrap();
        assert!(photo_item(&text).is_err());
        assert!(photo_item(&dir).is_err());
        assert!(photo_item(&dir.join("missing.jpg")).is_err());
        let photo = dir.join("a.JPG");
        std::fs::write(&photo, "x").unwrap();
        assert_eq!(photo_item(&photo).unwrap().format_label, "JPG");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
