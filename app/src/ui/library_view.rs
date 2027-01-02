use crate::disk_cache::ImageTier;
use crate::image_loader::{ImageCache, LoadPriority, TextureLookup};
use crate::model::{FolderSection, OpenWithApp, PhotoItem, PhotoSource, SearchOptions, SortField};
use crate::platform;
use crate::tags::{MarksFilter, PhotoFlag, TagStore};
use crate::theme::{metrics, palette};
use egui::{Color32, Pos2, Rect, Rounding, Sense, Stroke, Ui, Vec2};
use std::collections::HashSet;

pub enum LibraryAction {
    SelectPhoto {
        key: String,
        ctrl: bool,
        shift: bool,
    },
    /// Unselect every photo.
    ClearSelection,
    /// A list column heading was clicked: sort by it, or reverse the order if it already is.
    SortBy(SortField),
    /// Show the photos as a list (true) or as thumbnails (false).
    SetListView(bool),
    TogglePairing,
    /// Look for RAW files in the folder being shown.
    ScanForRaw,
    /// A tag was clicked in the list: show only the photos with it, as clicking it in the sidebar does.
    FilterByTag(String),
    /// Turn Sample Gallery Only off (from the checkbox in the header).
    TurnOffSampleGalleryOnly,
    /// Make exactly these photos the selection (drag-selecting over the thumbnails). The photo
    /// that starts the drag is first.
    SelectPhotos(Vec<String>),
    OpenPhoto(String),
    OpenFolderManager,
    Refresh,
    ClearTagFilter,
    /// Clear one specific active filter from the header chips.
    ClearFilter(FilterChipKind),
    /// Clear the search text, Marks filter and tag filter together.
    ClearAllFilters,
    ClearSearch,
    ResetSearchOptions,
    ToggleTagPanel,
    /// Show or leave out photos in the selected folder's subfolders.
    SetIncludeSubfolders(bool),
    /// Show each folder's photos under its own heading, or sort them all together.
    SetGroupByFolder(bool),
    StartDragPhotos(Vec<String>),
    // Image right-click context menu actions
    ShowPhotoInFileManager(String),
    OpenPhotoWithDefaultApp(String),
    OpenPhotoWithApp { app: OpenWithApp, keys: Vec<String> },
    OpenPhotoOsProperties(String),
    CopyPhotoPath(String),
    /// Put the photo itself on the clipboard.
    CopyPhotoImage(String),
    OpenPhotoTagsPanel(String),
    RefreshPhotoThumbnails(Vec<String>),
    /// Sets a rating and/or flag on every listed photo.
    MarkPhotos {
        keys: Vec<String>,
        rating: Option<u8>,
        flag: Option<PhotoFlag>,
    },
    /// Hide these photos from PicCraft (the files stay on disk; restorable in Folder Manager).
    ExcludePhotos(Vec<String>),
    /// Ask to move these photos to the system Trash / Recycle Bin.
    TrashPhotos(Vec<String>),
    /// Open the Compare window for these photos.
    ComparePhotos(Vec<String>),
    /// Make a collage or web page of these photos.
    Create(Vec<String>, Creation),
    /// Open this photo with the Edit panel.
    EditPhoto(String),
    /// Hold these photos in the Photo Tray.
    HoldPhotos(Vec<String>),
    /// Review the RAW/JPEG pairs among these photos.
    ReviewPairs(Vec<String>),
    /// Ask for a new name for these photos.
    RenamePhotos(Vec<String>),
    /// Make a virtual version of this photo.
    NewVersion(String),
    /// Remember this photo's edits, for pasting onto others.
    CopyEdits(String),
    PasteEdits(Vec<String>),
    /// Save copies of these photos with the longest side at most `edge` pixels.
    ExportPhotos { keys: Vec<String>, edge: u32 },
    /// Ask for a size, then save copies of these photos at it.
    ExportPhotosCustomSize(Vec<String>),
    /// Put exported photos in a subfolder named after the size, or beside the original.
    ChangeExportFolder(crate::export::FolderChange),
    /// Add these photos to an album.
    AddToAlbum { keys: Vec<String>, album_id: String },
    /// Ask for a name, create an album, and put these photos in it.
    NewAlbumWith(Vec<String>),
    /// Take these photos out of the album being viewed (the files are not touched).
    RemoveFromAlbum(Vec<String>),
}

pub const VERSION_HINT: &str = "Adds another look of this photo to edit, without another picture file. A version has its own stars, flag and tags.";
pub const COPY_EDITS_HINT: &str = "Remembers what was done to this photo in the Edit panel, to paste onto others.";

/// Draws Paste Edits. `from` is the photo the edits were copied from.
pub fn paste_edits_button(ui: &mut Ui, from: Option<&str>, photos: usize) -> bool {
    let label = if photos > 1 { format!("Paste Edits onto {photos} Photos...") } else { "Paste Edits...".to_string() };
    ui.add_enabled(from.is_some() && photos > 0, egui::Button::new(label))
        .on_hover_text(format!("Gives this the edits of {}. You choose which ones first.", from.unwrap_or_default()))
        .on_disabled_hover_text("Choose Copy Edits on an edited photo first.")
        .clicked()
}

pub const VERSION_COLOR: Color32 = Color32::from_rgb(0x6B, 0x3F, 0x8F);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterChipKind {
    /// One part of the typed search, with what is left of the search without it.
    Search(String),
    Marks,
    Tag(String),
    Dates,
    /// Part of the open smart album's rule. It belongs to the album, so a click edits the rule
    /// and doesn't remove it.
    AlbumRule,
}

pub struct FilterChip {
    pub kind: FilterChipKind,
    pub label: String,
}

/// Distinct empty-view states so the library clearly explains why zero thumbnails are shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmptyViewReason {
    NoWatchedFolders,
    FolderNotYetScanned,
    FolderEmpty {
        search_active: bool,
    },
    /// "Include subfolders" is off and every photo is in a subfolder.
    OnlyInSubfolders {
        in_subfolders: usize,
    },
    ExcludedBySearch {
        total_in_folder: usize,
    },
    AllSearchFieldsDisabled,
    /// Photos are here, but the stars, flag or date filter hides every one.
    ExcludedByFilters {
        total_in_folder: usize,
    },
    ExcludedByTag {
        tag_name: String,
        total_in_folder: usize,
    },
}

/// Explains the "Include subfolders" checkbox, above the thumbnails and in the View menu.
pub const INCLUDE_SUBFOLDERS_HINT: &str =
    "Also show photos from the folders inside this one. Searches and tag filters in this folder follow this setting.";

/// Explains the "Group by folder" checkbox, above the thumbnails and in the View menu.
pub const GROUP_BY_FOLDER_HINT: &str =
    "Show each folder's photos under its own heading, sorted within that folder. Untick to sort the photos from all the folders together.";

/// Lays out one line of text, cut off with an ellipsis when it is wider than `max_width`.
fn one_line(
    painter: &egui::Painter,
    text: String,
    size: f32,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job =
        egui::text::LayoutJob::simple_singleline(text, egui::FontId::proportional(size), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width);
    painter.layout_job(job)
}

/// Where a tag goes among a photo's tags: most used first when there are counts, then by name.
pub type TagRank = (std::cmp::Reverse<usize>, String);

pub fn tag_rank(tag: &str, counts: &std::collections::HashMap<String, usize>) -> TagRank {
    let key = crate::tags::canonical_tag_key(tag).unwrap_or_default();
    (std::cmp::Reverse(counts.get(&key).copied().unwrap_or(0)), key)
}

/// Puts a photo's tags in the order the list view shows them while sorting by tags.
pub fn order_tags(tags: &mut [String], counts: Option<&std::collections::HashMap<String, usize>>) {
    let none = std::collections::HashMap::new();
    tags.sort_by_cached_key(|tag| tag_rank(tag, counts.unwrap_or(&none)));
}

pub struct LibraryViewParams<'a> {
    /// `Some` while sorting by tags, so each row lists its tags in that order: `Some(None)` is A to
    /// Z, and `Some(Some(counts))` most used first. `None` keeps the order they were added in.
    pub tag_order: Option<Option<&'a std::collections::HashMap<String, usize>>>,
    pub folder_title: &'a str,
    pub folder_subtitle: &'a str,
    pub photos: &'a [&'a PhotoItem],
    pub open_with_apps: &'a [OpenWithApp],
    /// Whose edits Paste Edits would paste.
    pub copied_edits: Option<&'a str>,
    pub empty_reason: EmptyViewReason,
    pub selected_photo_key: &'a Option<String>,
    pub selected_photo_keys: &'a HashSet<String>,
    pub tag_store: &'a TagStore,
    /// What is narrowing the view (see `filter_summary`), or `None` when nothing is.
    pub filter_summary: Option<&'a str>,
    /// Individual removable filters shown in the header.
    pub filter_chips: &'a [FilterChip],
    /// Photos in the folder or album being viewed before any filter.
    pub unfiltered_count: usize,
    /// State of the "Include subfolders" checkbox, or `None` when no folder is selected.
    pub include_subfolders: Option<bool>,
    /// State of the "Group by folder" checkbox, which needs "Include subfolders".
    pub group_by_folder: bool,
    /// The folder names offered in the export menu, and the one in use.
    pub export_folders: &'a crate::export::ExportFolders,
    /// Folder headings, in the order of `photos`; empty when the photos are sorted together.
    pub folder_sections: &'a [FolderSection],
    pub search_query: &'a str,
    pub search_options: SearchOptions,
    pub tag_panel_open: bool,
    pub pair_raw_jpeg: bool,
    pub raw_control: crate::raw_probe::RawControl,
    pub pairs: &'a std::collections::HashMap<String, String>,
    pub thumb_size: f32,
    pub show_captions: bool,
    pub albums: &'a [crate::albums::AlbumSummary],
    /// Id of the album being viewed, if any.
    pub current_album_id: Option<&'a str>,
    /// Arrow keys, Home, End, Page Up/Down and Enter move through the thumbnails. Off while a
    /// window or text box has the keyboard.
    pub keyboard_nav: bool,
    /// Sample Gallery Only is on: the header shows a checked box that turns it off.
    pub sample_gallery_only: bool,
    /// Show a list with sortable columns instead of thumbnails.
    pub list_view: bool,
    /// The order the photos are in, which the list's column headings show and change.
    pub sort_field: SortField,
    pub sort_reverse: bool,
    /// Photos on their way to the Trash / Recycle Bin.
    pub deleting: &'a HashSet<String>,
}

/// Describes the filters in force, for example `"beach"  ·  3+ stars  ·  Tag: Travel`.
pub fn filter_summary(search: &str, marks: &MarksFilter, tag: Option<&str>) -> Option<String> {
    let mut parts = Vec::new();
    let search = search.trim();
    if !search.is_empty() {
        parts.push(format!("\u{201C}{search}\u{201D}"));
    }
    if marks.is_active() {
        parts.push(marks.summary());
    }
    if let Some(tag) = tag {
        parts.push(format!("Tag: {tag}"));
    }
    (!parts.is_empty()).then(|| parts.join("  \u{00B7}  "))
}

/// What the user picked in an "Add to Album" menu.
pub enum AlbumChoice {
    Existing(String),
    New,
}

/// Smart albums are rule-driven views, so they are never valid targets for manual additions.
pub fn manual_album_targets(albums: &[crate::albums::AlbumSummary]) -> Vec<crate::albums::AlbumSummary> {
    albums.iter().filter(|album| !album.smart).cloned().collect()
}

/// The "Add to Album" submenu: the most recently used albums first, about six visible at a time
/// with a scroll bar for the rest, and a "New Album..." entry that stays visible below the list.
/// `albums` must already be ordered newest first.
pub fn album_pick_menu(ui: &mut Ui, albums: &[crate::albums::AlbumSummary]) -> Option<AlbumChoice> {
    let mut choice = None;
    ui.menu_button("Add to Album", |ui| {
        ui.set_min_width(200.0);
        if !albums.is_empty() {
            egui::ScrollArea::vertical()
                .id_salt("album_pick_scroll")
                .max_height(6.0 * 24.0)
                .auto_shrink([true, true])
                .show(ui, |ui| {
                    for album in albums {
                        if ui.button(&album.name).clicked() {
                            choice = Some(AlbumChoice::Existing(album.id.clone()));
                            ui.close_menu();
                        }
                    }
                });
            ui.separator();
        }
        if ui.button("New Album...").clicked() {
            choice = Some(AlbumChoice::New);
            ui.close_menu();
        }
    });
    choice
}

#[cfg(test)]
mod album_menu_tests {
    use super::manual_album_targets;
    use crate::albums::AlbumSummary;

    #[test]
    fn smart_albums_are_not_manual_add_targets() {
        let albums = vec![
            AlbumSummary { id: "manual".into(), name: "Manual".into(), count: 0, pinned: false, modified_secs: 0, smart: false },
            AlbumSummary { id: "smart".into(), name: "5 Stars".into(), count: 0, pinned: false, modified_secs: 0, smart: true },
        ];

        let targets = manual_album_targets(&albums);

        assert_eq!(targets.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), vec!["manual"]);
    }
}

pub enum ExportChoice {
    /// Export now, with the longest side at most this many pixels.
    Size(u32),
    /// Ask for a size to be typed in, then export at it.
    CustomSize,
    /// The export folder list was changed; the menu stays open.
    Folder(crate::export::FolderChange),
}

/// The export folder choice, shared by the export menus and the Tools menu: pick a name from the
/// list, add one of your own, or remove one you added. `exports` is always there.
/// The menu stays open, so a size can be chosen next.
pub fn export_folder_menu(ui: &mut Ui, folders: &crate::export::ExportFolders) -> Option<crate::export::FolderChange> {
    use crate::export::{FolderChange, DEFAULT_EXPORT_FOLDER};
    let mut change = None;
    let shown = if folders.beside { "same as the photo" } else { folders.current() };
    // Wide enough for any choice, so the menus don't move when the name on this button changes.
    let font = egui::TextStyle::Button.resolve(ui.style());
    let widest = folders
        .names()
        .into_iter()
        .chain(["same as the photo".to_string()])
        .map(|name| {
            let text = format!("Export folder: {name}");
            ui.painter().layout_no_wrap(text, font.clone(), Color32::BLACK).size().x
        })
        .fold(0.0, f32::max);
    let arrow = ui.spacing().item_spacing.x + 2.0 * ui.spacing().button_padding.x + font.size * 1.5;
    ui.set_min_width(widest + arrow);
    ui.menu_button(format!("Export folder: {shown}"), |ui| {
        ui.label(
            egui::RichText::new("Where copies are saved")
                .size(11.0)
                .color(palette::TEXT_MUTED),
        );
        if ui
            .selectable_label(folders.beside, "Same folder as the photo")
            .on_hover_text("Copies sit beside the originals, with the size at the end of the name. Nothing is ever replaced.")
            .clicked()
        {
            change = Some(FolderChange::Beside);
        }
        ui.label(
            egui::RichText::new("Or a folder inside the photo's own folder:")
                .size(11.0)
                .color(palette::TEXT_MUTED),
        );
        for name in folders.names() {
            let selected = !folders.beside && name.eq_ignore_ascii_case(folders.current());
            if ui.selectable_label(selected, &name).clicked() {
                change = Some(FolderChange::Use(name));
            }
        }
        ui.separator();
        let id = ui.id().with("new_export_folder");
        let mut text: String = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
        ui.horizontal(|ui| {
            let edit = ui.add(
                egui::TextEdit::singleline(&mut text)
                    .hint_text("Another folder name")
                    .desired_width(130.0),
            );
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.button("Add").clicked() || enter) && !text.trim().is_empty() {
                change = Some(FolderChange::Add(std::mem::take(&mut text)));
            }
        });
        ui.data_mut(|d| d.insert_temp(id, text));
        let current = folders.current();
        if !folders.beside
            && !current.eq_ignore_ascii_case(DEFAULT_EXPORT_FOLDER)
            && ui.button(format!("Remove \"{current}\" from the list")).clicked()
        {
            change = Some(FolderChange::Remove(current.to_string()));
        }
    });
    let mut remove = folders.remove_location;
    if ui
        .checkbox(&mut remove, "Remove location from copies")
        .on_hover_text("Leaves the GPS position and place names out of exported copies. Your originals keep them.")
        .changed()
    {
        change = Some(FolderChange::RemoveLocation(remove));
    }
    change
}

/// A submenu of export sizes, with the export folder choice above them.
/// Something new made from several photos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Creation {
    Collage,
    WebPage,
}

/// The Create menu. `photos` is how many it would use.
pub fn create_menu(ui: &mut Ui, photos: usize) -> Option<Creation> {
    let mut choice = None;
    ui.add_enabled_ui(photos > 0, |ui| {
        let menu = ui.menu_button("Create", |ui| {
            let most = crate::collage::MOST_PHOTOS;
            if ui.add_enabled(photos <= most, egui::Button::new("Collage..."))
                .on_hover_text("Put the photos together in one picture. You see it before it is saved.")
                .on_disabled_hover_text(format!("A collage holds up to {most} photos. Choose fewer."))
                .clicked()
            {
                choice = Some(Creation::Collage);
                ui.close_menu();
            }
            if ui.button("Web Page...")
                .on_hover_text("Make a folder with a page that shows the photos, for a website or a memory stick.")
                .clicked()
            {
                choice = Some(Creation::WebPage);
                ui.close_menu();
            }
        });
        menu.response.on_disabled_hover_text("Select one or more photos first.");
    });
    choice
}

pub fn export_size_menu(
    ui: &mut Ui,
    label: String,
    folders: &crate::export::ExportFolders,
) -> Option<ExportChoice> {
    let mut choice = None;
    ui.menu_button(label, |ui| {
        if let Some(change) = export_folder_menu(ui, folders) {
            choice = Some(ExportChoice::Folder(change));
        }
        ui.separator();
        ui.label(
            egui::RichText::new("Longest side")
                .size(11.0)
                .color(palette::TEXT_MUTED),
        );
        for &edge in crate::export::EXPORT_EDGES {
            if ui.button(crate::export::size_label(edge)).clicked() {
                choice = Some(ExportChoice::Size(edge));
                ui.close_menu();
            }
        }
        if ui
            .button("Custom size...")
            .on_hover_text("Type the length of the longest side, in pixels.")
            .clicked()
        {
            choice = Some(ExportChoice::CustomSize);
            ui.close_menu();
        }
        if ui
            .button("100% (full size)")
            .on_hover_text("Saves each photo at its own size. With no edits or rotation to apply, the copy is the original file, unchanged.")
            .clicked()
        {
            choice = Some(ExportChoice::Size(crate::export::FULL_SIZE));
            ui.close_menu();
        }
    });
    choice
}

const FOLDER_CHECKBOXES: [&str; 2] = ["Include subfolders", "Group by folder"];

fn label_width(ui: &Ui, label: &str) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    ui.painter().layout_no_wrap(label.to_string(), font, Color32::WHITE).size().x
}

fn button_width(ui: &Ui, label: &str) -> f32 {
    label_width(ui, label) + 2.0 * ui.spacing().button_padding.x
}

fn checkbox_width(ui: &Ui, label: &str) -> f32 {
    label_width(ui, label) + ui.spacing().icon_width + ui.spacing().icon_spacing + 2.0
}

fn folder_checkboxes_width(ui: &Ui) -> f32 {
    FOLDER_CHECKBOXES.iter().map(|l| checkbox_width(ui, l)).fold(0.0, f32::max)
}

/// How wide the header's buttons are, from the right. The ones that come and go with the selection
/// always count, so that selecting photos doesn't move the thumbnails under the pointer.
fn header_button_widths(ui: &Ui, params: &LibraryViewParams<'_>) -> Vec<f32> {
    use crate::raw_probe::RawControl;
    let mut widths = vec![button_width(ui, "Inspector (999)")];
    if !params.photos.is_empty() { widths.push(button_width(ui, "Open Viewer")); }
    widths.extend(["Refresh", "List"].map(|l| button_width(ui, l)));
    if params.raw_control != RawControl::Scan { widths.push(checkbox_width(ui, "Pair RAW/JPEG")); }
    if matches!(params.raw_control, RawControl::Scan | RawControl::PairAndScan) {
        widths.push(button_width(ui, "Scan for RAW"));
    }
    if !params.photos.is_empty() { widths.push(button_width(ui, "Compare 99 Photos")); }
    if params.include_subfolders.is_some() { widths.push(folder_checkboxes_width(ui) + 6.0); }
    widths
}

/// How many rows these widths take, when a row is this wide.
fn rows_needed(widths: &[f32], row: f32, gap: f32) -> usize {
    let (mut rows, mut used) = (1, 0.0);
    for &width in widths {
        if used > 0.0 && used + width > row { rows += 1; used = 0.0; }
        used += width + gap;
    }
    rows
}

pub fn show_library_view(
    ui: &mut Ui,
    params: &LibraryViewParams<'_>,
    cache: &mut ImageCache,
) -> Option<LibraryAction> {
    let mut action: Option<LibraryAction> = None;

    // Folder header bar (`constants.ui`: alabel_fldrcol = #E2E2E2, alayout_titleColor = #634B45)
    let mut buttons = header_button_widths(ui, params);
    let gap = ui.spacing().item_spacing;
    let line = ui.spacing().interact_size.y.max(24.0);
    let width = ui.available_width();
    let one_row = buttons.iter().sum::<f32>() + gap.x * buttons.len() as f32 + 14.0 + 12.0;
    // The buttons go below the title when both don't fit on one line.
    let below = width - one_row < 18.0 + 120.0;
    let both_checkboxes = FOLDER_CHECKBOXES.iter().map(|l| checkbox_width(ui, l)).sum::<f32>() + gap.x;
    if below && params.include_subfolders.is_some() {
        // There they are side by side.
        buttons.pop();
        buttons.push(both_checkboxes);
    }
    let rows = if below { rows_needed(&buttons, width - 28.0, gap.x) } else { 0 };
    let header_height = 62.0 + rows as f32 * (line + gap.y) + if below { 4.0 } else { 0.0 };
    let header_rect = ui.allocate_space(Vec2::new(width, header_height)).1;
    // Room kept for the buttons on the right of the header.
    let buttons_width = if below { 14.0 } else { one_row };
    let title_right;
    {
        let painter = ui.painter();
        painter.rect_filled(header_rect, Rounding::ZERO, palette::ALABEL_FOLDER_BG);
        painter.line_segment(
            [header_rect.left_bottom(), header_rect.right_bottom()],
            Stroke::new(1.0_f32, palette::BORDER_LIGHT),
        );

        // Long names and paths stop short of the header buttons.
        let text_left = header_rect.left() + 18.0;
        let text_width = (header_rect.right() - buttons_width - text_left).max(120.0);
        let title = one_line(
            painter,
            params.folder_title.to_string(),
            metrics::ALAYOUT_TITLE_SIZE,
            palette::ALAYOUT_TITLE_TEXT,
            text_width,
        );
        title_right = text_left + title.size().x;
        painter.galley(
            Pos2::new(text_left, header_rect.top() + 21.0 - title.size().y / 2.0),
            title,
            palette::ALAYOUT_TITLE_TEXT,
        );

        let total = params.unfiltered_count;
        let shown = match params.filter_summary {
            Some(_) => format!("{} of {}", params.photos.len(), total),
            None => params.photos.len().to_string(),
        };
        let counted = if params.filter_summary.is_some() { total } else { params.photos.len() };
        // Only the path is shortened, so the photo count always shows.
        let count = one_line(
            painter,
            format!("  •  {} photo{}", shown, if counted == 1 { "" } else { "s" }),
            12.0,
            palette::TEXT_MUTED,
            f32::INFINITY,
        );
        let path = one_line(
            painter,
            params.folder_subtitle.to_string(),
            12.0,
            palette::TEXT_MUTED,
            (text_width - count.size().x).max(40.0),
        );
        let top = header_rect.top() + 45.0 - path.size().y / 2.0;
        let count_left = text_left + path.size().x;
        painter.galley(Pos2::new(text_left, top), path, palette::TEXT_MUTED);
        painter.galley(Pos2::new(count_left, top), count, palette::TEXT_MUTED);
    }

    // While Sample Gallery Only is on, a checked box beside the title turns it off. It is gone
    // when the option is off.
    let mut pills_left = title_right + 16.0;
    let sample_room = header_rect.right() - buttons_width - pills_left;
    // In a very narrow window there is no room beside the title; the Tools menu still has it.
    if params.sample_gallery_only && sample_room >= 120.0 {
        // The full label when there is room, a shorter one in a narrow window.
        let room_right = header_rect.right() - buttons_width - pills_left;
        let measure = |t: &str| {
            ui.painter()
                .layout_no_wrap(t.to_string(), egui::FontId::proportional(12.0), Color32::BLACK)
                .size()
                .x
        };
        let label = if room_right >= measure("Sample Gallery Only") + 64.0 { "Sample Gallery Only" } else { "Sample only" };
        let width = measure(label) + 56.0;
        let area = Rect::from_min_size(
            Pos2::new(pills_left, header_rect.top() + 9.0),
            Vec2::new(width, 24.0),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(area), |ui| {
            let mut on = true;
            let changed = egui::Frame::none()
                .fill(Color32::from_rgb(0xD9, 0xEE, 0xDF))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x4C, 0x9A, 0x62)))
                .rounding(Rounding::same(11.0))
                .inner_margin(egui::Margin::symmetric(10.0, 1.0))
                .show(ui, |ui| {
                    ui.checkbox(
                        &mut on,
                        egui::RichText::new(label).size(12.0).strong().color(Color32::from_rgb(0x12, 0x3B, 0x1F)),
                    )
                    .on_hover_text("Only the Sample Gallery is shown, for demonstrations. Untick to show your own folders again.")
                    .changed()
                })
                .inner;
            if changed {
                action = Some(LibraryAction::TurnOffSampleGalleryOnly);
            }
        });
        pills_left += width + 8.0;
    }

    // Amber filter chips beside the title, so each active filter can be removed independently.
    if !params.filter_chips.is_empty() {
        let left = pills_left;
        // Stop short of the header buttons; long summaries are cut off with an ellipsis.
        let pill_area = Rect::from_min_max(
            Pos2::new(left, header_rect.top() + 9.0),
            Pos2::new((header_rect.right() - buttons_width).max(left + 110.0), header_rect.top() + 33.0),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(pill_area), |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("active_filter_chips")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for chip in params.filter_chips {
                            let rule = chip.kind == FilterChipKind::AlbumRule;
                            let (label, hint, words, fill, edge) = if rule {
                                (chip.label.clone(), "This smart album's rule. Click to change it.".to_string(),
                                    Color32::from_rgb(0x12, 0x3A, 0x55), Color32::from_rgb(0xD3, 0xE8, 0xF6), Color32::from_rgb(0x5B, 0x9A, 0xC4))
                            } else {
                                (format!("\u{00D7} {}", chip.label), format!("Remove {} filter", chip.label),
                                    Color32::from_rgb(0x2D, 0x21, 0x00), Color32::from_rgb(0xFF, 0xC1, 0x07), Color32::from_rgb(0xC4, 0x8C, 0x00))
                            };
                            let pill = egui::Button::new(egui::RichText::new(label).size(11.5).strong().color(words))
                            .fill(fill)
                            .stroke(Stroke::new(1.0_f32, edge))
                            .rounding(Rounding::same(11.0))
                            .wrap_mode(egui::TextWrapMode::Truncate);
                            if ui
                                .add(pill)
                                .on_hover_text(hint)
                                .clicked()
                            {
                                action = Some(LibraryAction::ClearFilter(chip.kind.clone()));
                            }
                        }
                    });
                });
        });
    }

    // Header right-aligned action buttons overlaid neatly
    let room = crate::ui::compare::available_space(ui.ctx());
    let most_photos = crate::ui::compare::max_photos(room);
    // The button shows for two or more photos, and is greyed out when there are too many.
    let can_compare = params.selected_photo_keys.len() >= crate::ui::compare::MIN_PHOTOS;
    let btn_area = if below {
        Rect::from_min_size(Pos2::new(header_rect.left() + 14.0, header_rect.top() + 60.0), Vec2::new(width - 28.0, line))
    } else {
        Rect::from_min_max(
            Pos2::new(header_rect.right() - buttons_width, header_rect.top() + 12.0),
            Pos2::new(header_rect.right() - 14.0, header_rect.bottom() - 10.0),
        )
    };
    // Starts a new row when the next button doesn't fit on this one.
    let fit = |ui: &mut Ui, width: f32| {
        if below && ui.available_size_before_wrap().x < width && ui.min_rect().width() > 1.0 {
            ui.end_row();
        }
    };
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(btn_area), |ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(below), |ui| {
            let sel_n = params.selected_photo_keys.len();
            let tags_lbl = if sel_n > 1 {
                format!("Inspector ({})", sel_n)
            } else {
                "Inspector".to_string()
            };
            let tags_btn = egui::Button::new(
                egui::RichText::new(tags_lbl).color(if params.tag_panel_open {
                    Color32::WHITE
                } else {
                    palette::TEXT_PRIMARY
                }),
            )
            .fill(if params.tag_panel_open {
                palette::ALIST_SELECTED
            } else {
                Color32::from_rgb(0xFA, 0xF9, 0xF6)
            });
            if ui
                .add(tags_btn)
                .on_hover_text(crate::platform::keys("Show or hide the Inspector: photo info, tags and albums (Ctrl/Shift-click to select multiple photos)"))
                .clicked()
            {
                action = Some(LibraryAction::ToggleTagPanel);
            }

            if !params.photos.is_empty() {
                fit(ui, button_width(ui, "Open Viewer"));
                if ui
                    .button("Open Viewer")
                    .on_hover_text("Open selected (or first) photo in Photo Viewer")
                    .clicked()
                {
                    let target = params
                        .selected_photo_key
                        .clone()
                        .filter(|k| params.photos.iter().any(|p| &p.key == k))
                        .unwrap_or_else(|| params.photos[0].key.clone());
                    action = Some(LibraryAction::OpenPhoto(target));
                }
            }
            fit(ui, button_width(ui, "Refresh"));
            if ui.button("Refresh").clicked() {
                action = Some(LibraryAction::Refresh);
            }
            fit(ui, button_width(ui, "List"));
            let list_btn = egui::Button::new(egui::RichText::new("List").color(if params.list_view {
                Color32::WHITE
            } else {
                palette::TEXT_PRIMARY
            }))
            .fill(if params.list_view { palette::ALIST_SELECTED } else { Color32::from_rgb(0xFA, 0xF9, 0xF6) });
            if ui
                .add(list_btn)
                .on_hover_text(if params.list_view {
                    "Go back to thumbnails"
                } else {
                    "Show the photos as a list. Click a column heading to sort by it."
                })
                .clicked()
            {
                action = Some(LibraryAction::SetListView(!params.list_view));
            }
            use crate::raw_probe::RawControl;
            if params.raw_control != RawControl::Scan {
                fit(ui, checkbox_width(ui, "Pair RAW/JPEG"));
            }
            match params.raw_control {
                RawControl::Scan => {}
                RawControl::Pair | RawControl::PairAndScan => {
                    if pairing_control(ui, params.pair_raw_jpeg) {
                        action = Some(LibraryAction::TogglePairing);
                    }
                }
                RawControl::Unavailable => {
                    let mut on = params.pair_raw_jpeg;
                    ui.add_enabled(false, egui::Checkbox::new(&mut on, "Pair RAW/JPEG"))
                        .on_disabled_hover_text("No RAW files are listed here.");
                }
            }
            // After the checkbox, so that it doesn't move when the look for RAW files ends.
            if matches!(params.raw_control, RawControl::Scan | RawControl::PairAndScan) {
                fit(ui, button_width(ui, "Scan for RAW"));
                if ui
                    .add(egui::Button::new("Scan for RAW").fill(Color32::WHITE)
                        .stroke(Stroke::new(1.0_f32, palette::TEXT_MUTED)))
                    .on_hover_text("This folder or its subfolders have RAW files that PicCraft hasn't added yet. Click to add them, including those in its subfolders. Like a Lightroom import, this takes time, and a large folder can take a long time.")
                    .clicked()
                {
                    action = Some(LibraryAction::ScanForRaw);
                }
            }
            // One click to compare while photos are selected. With more than the screen has
            // room for, the button is greyed out and says how many fit.
            if can_compare {
                fit(ui, button_width(ui, &format!("Compare {sel_n} Photos")));
                if sel_n <= most_photos {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(format!("Compare {} Photos", sel_n))
                                    .color(Color32::WHITE)
                                    .strong(),
                            )
                            .fill(palette::ALIST_SELECTED),
                        )
                        .on_hover_text("Shows the selected photos side by side, sized by resolution. Shortcut: C.")
                        .clicked()
                    {
                        let keys: Vec<String> = params.selected_photo_keys.iter().cloned().collect();
                        action = Some(LibraryAction::ComparePhotos(keys));
                    }
                } else {
                    ui.add_enabled(
                        false,
                        egui::Button::new(format!("Compare: max {most_photos}")),
                    )
                    .on_disabled_hover_text(format!(
                        "{sel_n} photos are selected, but this screen has room to compare {most_photos}. Select fewer, or use a larger window or screen."
                    ));
                }
            }
            if let Some(include) = params.include_subfolders {
                let mut change = |ui: &mut Ui, which: usize| {
                    let (mut include, mut group) = (include, params.group_by_folder);
                    if which == 0 {
                        if ui
                            .checkbox(&mut include, FOLDER_CHECKBOXES[0])
                            .on_hover_text(INCLUDE_SUBFOLDERS_HINT)
                            .changed()
                        {
                            action = Some(LibraryAction::SetIncludeSubfolders(include));
                        }
                    } else if ui
                        .add_enabled(include, egui::Checkbox::new(&mut group, FOLDER_CHECKBOXES[1]))
                        .on_hover_text(GROUP_BY_FOLDER_HINT)
                        .on_disabled_hover_text("Turn on Include subfolders first.")
                        .changed()
                    {
                        action = Some(LibraryAction::SetGroupByFolder(group));
                    }
                };
                if below {
                    header_checkbox_style(ui);
                    // From right to left, so this order reads the same as one above the other.
                    fit(ui, both_checkboxes);
                    for which in [1, 0] { change(ui, which); }
                } else {
                    ui.add_space(6.0);
                    let gap = 2.0;
                    let stack = Vec2::new(folder_checkboxes_width(ui), ui.spacing().interact_size.y * 2.0 + gap);
                    // One above the other, so they take no more width than one would.
                    ui.allocate_ui_with_layout(stack, egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = gap;
                        header_checkbox_style(ui);
                        for which in [0, 1] { change(ui, which); }
                    });
                }
            }
        });
    });

    // Placing the buttons moved the layout position back up into the header, which made the
    // thumbnails start on top of it.
    ui.advance_cursor_after_rect(header_rect);

    if params.photos.is_empty() {
        ui.add_space(48.0);
        ui.vertical_centered(|ui| match &params.empty_reason {
            EmptyViewReason::FolderEmpty { search_active } => {
                ui.label(
                    egui::RichText::new(if params.current_album_id.is_some() {
                        "No photos to show in this album."
                    } else {
                        "This folder is empty."
                    })
                        .size(16.0)
                        .color(palette::ALAYOUT_TITLE_TEXT),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(if params.current_album_id.is_some() {
                        "Right-click photos in any folder and choose Add to Album, or drag them onto the album in the sidebar. If a search is active, clear it to see the whole album."
                    } else if *search_active {
                        "Your active search is preserved. Drag photos into this folder or select another folder to view search results."
                    } else {
                        "There are no photos in this folder yet. Drag photos into it or add images on disk."
                    })
                    .size(13.0)
                    .color(palette::TEXT_MUTED),
                );
            }
            EmptyViewReason::OnlyInSubfolders { in_subfolders } => {
                ui.label(
                    egui::RichText::new("No photos directly in this folder.")
                        .size(16.0)
                        .color(palette::ALAYOUT_TITLE_TEXT),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{} photo{} in its subfolders {} not shown because Include subfolders is off.",
                        in_subfolders,
                        if *in_subfolders == 1 { "" } else { "s" },
                        if *in_subfolders == 1 { "is" } else { "are" },
                    ))
                    .size(13.0)
                    .color(palette::TEXT_MUTED),
                );
                ui.add_space(12.0);
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("Include Subfolders").color(Color32::WHITE),
                        )
                        .fill(palette::ALIST_SELECTED),
                    )
                    .clicked()
                {
                    action = Some(LibraryAction::SetIncludeSubfolders(true));
                }
            }
            EmptyViewReason::FolderNotYetScanned => {
                ui.label(
                    egui::RichText::new("This folder has not yet been scanned.")
                        .size(16.0)
                        .color(palette::ALAYOUT_TITLE_TEXT),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "PicCraft is still indexing photos in your watched folders. Results will appear here as scanning completes.",
                    )
                    .size(13.0)
                    .color(palette::TEXT_MUTED),
                );
            }
            EmptyViewReason::ExcludedByTag {
                tag_name,
                total_in_folder,
            } => {
                ui.label(
                    egui::RichText::new(format!("No photos with tag \"{}\" in this view", tag_name))
                        .size(16.0)
                        .color(palette::ALAYOUT_TITLE_TEXT),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{} photo{} in this folder {} excluded by the active tag filter.",
                        total_in_folder,
                        if *total_in_folder == 1 { "" } else { "s" },
                        if *total_in_folder == 1 { "is" } else { "are" }
                    ))
                    .size(13.0)
                    .color(palette::TEXT_MUTED),
                );
                ui.add_space(12.0);
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("Clear Tag Filter").color(Color32::WHITE),
                        )
                        .fill(palette::ALIST_SELECTED),
                    )
                    .clicked()
                {
                    action = Some(LibraryAction::ClearTagFilter);
                }
            }
            EmptyViewReason::AllSearchFieldsDisabled => {
                ui.label(
                    egui::RichText::new("All search fields are currently disabled")
                        .size(16.0)
                        .color(palette::ALAYOUT_TITLE_TEXT),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "Enable one or more fields in Search Options to match photos.",
                    )
                    .size(13.0)
                    .color(palette::TEXT_MUTED),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Clear Search").color(Color32::WHITE),
                            )
                            .fill(palette::ALIST_SELECTED),
                        )
                        .clicked()
                    {
                        action = Some(LibraryAction::ClearSearch);
                    }
                    if ui.button("Reset Search Fields").clicked() {
                        action = Some(LibraryAction::ResetSearchOptions);
                    }
                });
            }
            EmptyViewReason::ExcludedBySearch { total_in_folder } => {
                ui.label(
                    egui::RichText::new(
                        "This folder contains no photos matching the current search.",
                    )
                    .size(16.0)
                    .color(palette::ALAYOUT_TITLE_TEXT),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{} photo{} here {} excluded by \"{}\" (searched in: {}).",
                        total_in_folder,
                        if *total_in_folder == 1 { "" } else { "s" },
                        if *total_in_folder == 1 { "is" } else { "are" },
                        params.search_query.trim(),
                        params.search_options.searched_fields_sentence()
                    ))
                    .size(13.0)
                    .color(palette::TEXT_MUTED),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Clear Search").color(Color32::WHITE),
                            )
                            .fill(palette::ALIST_SELECTED),
                        )
                        .clicked()
                    {
                        action = Some(LibraryAction::ClearSearch);
                    }
                    if params.search_options != SearchOptions::default() {
                        if ui.button("Reset Search Fields").clicked() {
                            action = Some(LibraryAction::ResetSearchOptions);
                        }
                    }
                });
            }
            EmptyViewReason::ExcludedByFilters { total_in_folder } => {
                ui.label(
                    egui::RichText::new("No photos match the current filters.")
                        .size(16.0)
                        .color(palette::ALAYOUT_TITLE_TEXT),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{} photo{} here {} hidden by the filter shown above.",
                        total_in_folder,
                        if *total_in_folder == 1 { "" } else { "s" },
                        if *total_in_folder == 1 { "is" } else { "are" },
                    ))
                    .size(13.0)
                    .color(palette::TEXT_MUTED),
                );
                ui.add_space(12.0);
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("Clear Filters").color(Color32::WHITE))
                            .fill(palette::ALIST_SELECTED),
                    )
                    .clicked()
                {
                    action = Some(LibraryAction::ClearAllFilters);
                }
            }
            EmptyViewReason::NoWatchedFolders => {
                ui.label(
                    egui::RichText::new("No photos found in this view")
                        .size(16.0)
                        .color(palette::ALAYOUT_TITLE_TEXT),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "Add a folder to your Watch List to see photos here.",
                    )
                    .size(13.0)
                    .color(palette::TEXT_MUTED),
                );
                ui.add_space(12.0);
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("+ Add Folder to Watch List").color(Color32::WHITE),
                        )
                        .fill(palette::ALIST_SELECTED),
                    )
                    .clicked()
                {
                    action = Some(LibraryAction::OpenFolderManager);
                }
            }
        });
        return action;
    }

    if params.list_view {
        return show_list_view(ui, params, cache, room, most_photos, action);
    }

    // Virtualized thumbnail grid using `constants.ui` gutters (`alayout_thumbGutterX=12`, `alayout_thumbGutterY=22`).
    // Only visible rows are drawn and requested at `Visible` priority; adjacent rows prefetch at `Nearby`.
    let gutter_x = metrics::ALAYOUT_THUMB_GUTTER_X;
    let gutter_y = metrics::ALAYOUT_THUMB_GUTTER_Y;
    let outer_pad = metrics::ALAYOUT_GUTTER * 0.75;

    let avail_w = (ui.available_width() - outer_pad * 2.0 - 14.0).max(params.thumb_size);
    let cell_w = params.thumb_size;
    let caption_h = if params.show_captions { 22.0 } else { 4.0 };
    let cell_h = (params.thumb_size * 0.72).round() + caption_h;
    let cols = (((avail_w + gutter_x) / (cell_w + gutter_x)).floor() as usize).max(1);
    let row_gap = gutter_y * 0.65;
    let row_step_h = cell_h + row_gap;
    let (rows, grid_height) =
        layout_grid_rows(params.photos.len(), params.folder_sections, cols, cell_h, row_gap);

    let mut visible_row_range: Option<std::ops::Range<usize>> = None;
    let vp = ui.available_size();
    let mut scroll_to: Option<f32> = None;
    if params.keyboard_nav && action.is_none() && !ui.ctx().wants_keyboard_input() {
        let page = ((vp.y / (cell_h + row_gap)) as usize).saturating_sub(1).max(1);
        let cursor_id = egui::Id::new("library_grid_cursor");
        let anchor = params
            .selected_photo_key
            .as_deref()
            .and_then(|k| params.photos.iter().position(|p| p.key == k));
        let stored: Option<String> = ui.data(|d| d.get_temp(cursor_id));
        let current = stored
            .and_then(|k| {
                let selected = params.selected_photo_keys.contains(&k)
                    || params.selected_photo_key.as_deref() == Some(k.as_str());
                if selected {
                    params.photos.iter().position(|p| p.key == k)
                } else {
                    None
                }
            })
            .or(anchor);
        if let Some(press) = read_grid_key(ui) {
            match press {
                GridKey::Open => {
                    if let Some(i) = current {
                        action = Some(LibraryAction::OpenPhoto(params.photos[i].key.clone()));
                    }
                }
                GridKey::Move(step, shift) => {
                    if let Some(i) = step_index(&rows, params.photos.len(), current, step, page) {
                        let key = params.photos[i].key.clone();
                        ui.data_mut(|d| d.insert_temp(cursor_id, key.clone()));
                        let from = f32::from_bits(GRID_SCROLL_Y.load(std::sync::atomic::Ordering::Relaxed));
                        scroll_to = scroll_for_index(&rows, i, cell_h, from, vp.y);
                        action = Some(LibraryAction::SelectPhoto { key, ctrl: false, shift });
                    }
                }
            }
        }
    }

    // Tiles larger than the cached thumbnails (320 px) would look soft, so draw them from the
    // viewer preview instead, but only when few enough tiles are on screen to stay inside the
    // GPU preview budget (otherwise previews would keep evicting each other).
    let rows_on_screen = ((vp.y / row_step_h).ceil() as usize + 1).max(1);
    let tiles_on_screen = (cols * rows_on_screen).min(params.photos.len());
    let use_preview_tiles =
        cell_w > GRID_PREVIEW_TILE_MIN_PX && tiles_on_screen <= GRID_PREVIEW_TILE_BUDGET;
    GRID_VIEWPORT_W.store(vp.x.to_bits(), std::sync::atomic::Ordering::Relaxed);
    GRID_VIEWPORT_H.store(vp.y.to_bits(), std::sync::atomic::Ordering::Relaxed);

    // Added before the thumbnails, so they and the scroll bar get their own clicks first.
    if clicked_empty_space(ui) && !params.selected_photo_keys.is_empty() {
        action = Some(LibraryAction::ClearSelection);
    }

    ui.add_space(6.0);
    let grid_area = ui.available_rect_before_wrap();
    let mut band: Option<Rect> = None;
    if action.is_none() {
        let geometry = MarqueeGeometry { outer_pad, cell_w, cell_h, gutter_x };
        let (picked, shown) = drag_select(ui, grid_area, &rows, &geometry, params, vp.y, &mut scroll_to);
        band = shown;
        if let Some(keys) = picked {
            action = Some(LibraryAction::SelectPhotos(keys));
        }
    }
    let scroll_area = egui::ScrollArea::vertical()
        .id_salt("library_grid_scroll")
        // Dragging the background would otherwise cover half of the resize lines on either side.
        .drag_to_scroll(false)
        .auto_shrink([false, false]);
    let scroll_area = match scroll_to {
        Some(y) => scroll_area.vertical_scroll_offset(y),
        None => scroll_area,
    };
    show_visible_rows(scroll_area, ui, &rows, grid_height, |ui, row_range| {
            visible_row_range = Some(row_range.clone());
            ui.spacing_mut().item_spacing.y = row_gap;

            for row in &rows[row_range] {
                let row_slice = match &row.content {
                    GridRowContent::Heading(section) => {
                        show_folder_heading(ui, &params.folder_sections[*section], outer_pad);
                        continue;
                    }
                    GridRowContent::Photos(range) => &params.photos[range.clone()],
                };

                ui.horizontal(|ui| {
                    ui.add_space(outer_pad);
                    ui.spacing_mut().item_spacing.x = gutter_x;

                    for photo in row_slice {
                        let is_selected = params.selected_photo_keys.contains(&photo.key)
                            || params
                                .selected_photo_key
                                .as_deref()
                                .map(|k| k == photo.key)
                                .unwrap_or(false);
                        let photo_tags = params.tag_store.all_effective_tags_for_photo(photo);

                        let (cell_rect, resp) = ui.allocate_exact_size(
                            Vec2::new(cell_w, cell_h),
                            Sense::click_and_drag(),
                        );

                        let img_area = Rect::from_min_size(
                            cell_rect.min,
                            Vec2::new(cell_w, cell_h - caption_h),
                        );

                        let painter = ui.painter();

                        // Subtle neutral card matte behind image
                        painter.rect_filled(
                            img_area,
                            Rounding::same(2.0),
                            Color32::from_rgb(0xE8, 0xE8, 0xE8),
                        );

                        let mut failure_tip: Option<String> = None;
                        let mut preview_tex: Option<(egui::TextureId, Vec2)> = None;
                        if use_preview_tiles {
                            if let TextureLookup::Ready(t) = cache.request_photo(
                                photo,
                                ImageTier::Preview,
                                0,
                                LoadPriority::Visible,
                            ) {
                                preview_tex = Some((t.id(), t.size_vec2()));
                            }
                        }
                        // Until the preview is ready (or for normal-sized tiles), use the thumbnail.
                        let cell_image = match preview_tex {
                            Some((id, size)) => CellImage::Ready(id, size),
                            None => match cache.request_photo(
                                photo,
                                ImageTier::Thumbnail,
                                0,
                                LoadPriority::Visible,
                            ) {
                                TextureLookup::Ready(t) => CellImage::Ready(t.id(), t.size_vec2()),
                                TextureLookup::Loading => CellImage::Loading,
                                TextureLookup::Failed(r) => CellImage::Failed(r.to_string()),
                            },
                        };
                        match cell_image {
                            CellImage::Ready(tex_id, tex_size) => {
                                let fit = fit_rect_inside(img_area.shrink(3.0), tex_size);
                                // Soft drop shadow beneath photo
                                painter.rect_filled(
                                    fit.translate(Vec2::new(1.5, 2.0)),
                                    Rounding::ZERO,
                                    Color32::from_black_alpha(32),
                                );
                                painter.image(
                                    tex_id,
                                    fit,
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );

                                // Selection double border from `constants.ui`:
                                // thumbsel_color1 = #009EFF (outside), thumbsel_color2 = #FFFFFF (inside)
                                if is_selected {
                                    painter.rect_stroke(
                                        fit.expand(1.0),
                                        Rounding::ZERO,
                                        Stroke::new(2.0_f32, palette::THUMB_SEL_INNER),
                                    );
                                    painter.rect_stroke(
                                        fit.expand(3.0),
                                        Rounding::same(1.0),
                                        Stroke::new(2.5_f32, palette::THUMB_SEL_OUTER),
                                    );
                                } else if resp.hovered() {
                                    painter.rect_stroke(
                                        fit.expand(2.0),
                                        Rounding::ZERO,
                                        Stroke::new(1.5_f32, palette::ALIST_HOVER),
                                    );
                                }
                            }
                            CellImage::Loading => {
                                painter.text(
                                    img_area.center(),
                                    egui::Align2::CENTER_CENTER,
                                    "Loading...",
                                    egui::FontId::proportional(11.5),
                                    palette::TEXT_MUTED,
                                );
                                if is_selected {
                                    painter.rect_stroke(
                                        img_area,
                                        Rounding::same(1.0),
                                        Stroke::new(2.5_f32, palette::THUMB_SEL_OUTER),
                                    );
                                }
                            }
                            CellImage::Failed(reason) => {
                                failure_tip = Some(reason);
                                painter.rect_filled(
                                    img_area.shrink(4.0),
                                    Rounding::same(2.0),
                                    Color32::from_rgb(0xEE, 0xE6, 0xE4),
                                );
                                if let Some(reason) = &failure_tip {
                                    crate::ui::draw_failure_label(
                                        painter,
                                        img_area.shrink(8.0),
                                        reason,
                                        11.0,
                                        Color32::from_rgb(0x8A, 0x42, 0x3C),
                                    );
                                }
                                if is_selected {
                                    painter.rect_stroke(
                                        img_area,
                                        Rounding::same(1.0),
                                        Stroke::new(2.5_f32, palette::THUMB_SEL_OUTER),
                                    );
                                }
                            }
                        }

                        if params.deleting.contains(&photo.key) {
                            painter.rect_filled(img_area, Rounding::same(2.0), Color32::from_white_alpha(170));
                            painter.text(
                                img_area.center(),
                                egui::Align2::CENTER_CENTER,
                                "Deleting...",
                                egui::FontId::proportional(13.0),
                                palette::TEXT_PRIMARY,
                            );
                        }

                        // Rating / pick / reject marks in the top-left corner of the thumbnail
                        let (mark_rating, mark_flag) = params.tag_store.rating_and_flag(photo);
                        let marks_end = crate::ui::draw_photo_marks(painter, img_area, mark_rating, mark_flag);

                        if params.pairs.contains_key(&photo.key) {
                            let badge = pair_badge_rect(img_area, marks_end);
                            painter.rect_filled(badge, Rounding::same(3.0), Color32::from_rgb(28, 83, 109));
                            painter.text(badge.center(), egui::Align2::CENTER_CENTER, "J+RAW",
                                egui::FontId::proportional(10.0), Color32::WHITE);
                        } else if photo.is_version() {
                            let badge = pair_badge_rect(img_area, marks_end);
                            painter.rect_filled(badge, Rounding::same(3.0), VERSION_COLOR);
                            painter.text(badge.center(), egui::Align2::CENTER_CENTER, "VERSION",
                                egui::FontId::proportional(9.0), Color32::WHITE);
                        }

                        // Subtle unobtrusive tag count badge on tagged thumbnails
                        if !photo_tags.is_empty() {
                            let badge_text = if photo_tags.len() == 1 {
                                format!("#{}", photo_tags[0])
                            } else {
                                format!("#{} +{}", photo_tags[0], photo_tags.len() - 1)
                            };
                            let galley = painter.layout_no_wrap(
                                badge_text,
                                egui::FontId::proportional(9.5),
                                Color32::WHITE,
                            );
                            let badge_w = (galley.size().x + 8.0).min(img_area.width() - 10.0);
                            let badge_rect = Rect::from_min_size(
                                Pos2::new(img_area.left() + 5.0, img_area.bottom() - 19.0),
                                Vec2::new(badge_w, 15.0),
                            );
                            painter.rect_filled(
                                badge_rect,
                                Rounding::same(3.0),
                                Color32::from_rgba_unmultiplied(0x25, 0x64, 0x8B, 210),
                            );
                            painter.with_clip_rect(badge_rect.shrink2(Vec2::new(3.0, 0.0))).galley(
                                Pos2::new(
                                    badge_rect.left() + 4.0,
                                    badge_rect.center().y - galley.size().y * 0.5,
                                ),
                                galley,
                                Color32::WHITE,
                            );
                        }

                        if params.show_captions {
                            let cap_rect = Rect::from_min_max(
                                Pos2::new(cell_rect.left() + 2.0, img_area.bottom() + 2.0),
                                Pos2::new(cell_rect.right() - 2.0, cell_rect.bottom()),
                            );
                            // Where there isn't room for both names, a version's own says more.
                            let font = egui::FontId::proportional(11.5);
                            let wide = |name: &str| painter.layout_no_wrap(name.to_string(), font.clone(), Color32::WHITE).size().x > cap_rect.width();
                            let caption = photo.version().filter(|_| wide(&photo.filename)).unwrap_or(&photo.filename);
                            painter.with_clip_rect(cap_rect).text(
                                Pos2::new(cap_rect.center().x, cap_rect.center().y),
                                egui::Align2::CENTER_CENTER,
                                caption,
                                egui::FontId::proportional(11.5),
                                if is_selected {
                                    palette::ALIST_SELECTED
                                } else {
                                    palette::TEXT_PRIMARY
                                },
                            );
                        }

                        let dims_str = cache
                            .discovered_dims
                            .get(&photo.key)
                            .copied()
                            .or(photo.dimensions)
                            .map(|(w, h)| format!("{} x {}", w, h))
                            .unwrap_or_else(|| "Unknown size".to_string());
                        let tags_line = if photo_tags.is_empty() {
                            String::new()
                        } else {
                            format!("\nTags: {}", photo_tags.join(", "))
                        };
                        let hover_text = if let Some(err) = failure_tip {
                            format!("{}\n{}{}", photo.filename, crate::disk_cache::failure_detail(&err), tags_line)
                        } else {
                            let multi_key = crate::platform::keys("Ctrl/Shift");
                            format!(
                                "{}\n{} • {} • {}{}\nClick to select ({multi_key} for multi-select) • Double-click to open",
                                photo.filename,
                                dims_str,
                                photo.display_size(),
                                photo.format_label,
                                tags_line
                            )
                        };
                        let hover_text = if let Some(raw) = params.pairs.get(&photo.key) {
                            format!("{hover_text}\nPaired with {raw}\nTags, ratings, flags, moving, renaming and deleting apply to both files.")
                        } else if photo.is_version() {
                            format!("{hover_text}\nA virtual version of {}. It has no picture file of its own.", photo.file_name())
                        } else { hover_text };
                        // Not while a window covers it: egui would keep a tip that was already up.
                        let resp = if resp.contains_pointer() { resp.on_hover_text(hover_text) } else { resp };

                        photo_interaction(ui, params, photo, is_selected, &resp, room, most_photos, &mut action);
                    }
                });
            }
        });

    if let Some(band) = band {
        let painter = ui.painter().with_clip_rect(grid_area);
        painter.rect(
            band,
            Rounding::same(1.0),
            Color32::from_rgba_unmultiplied(0x00, 0x9E, 0xFF, 40),
            Stroke::new(1.0_f32, Color32::from_rgb(0x00, 0x9E, 0xFF)),
        );
    }

    // Prefetch nearby rows (2 rows above and 2 rows below the visible viewport) at `Nearby` priority.
    if let Some(vis) = visible_row_range {
        let pre_start = vis.start.saturating_sub(2);
        let post_end = (vis.end + 2).min(rows.len());
        for row in rows[pre_start..vis.start].iter().chain(&rows[vis.end..post_end]) {
            if let GridRowContent::Photos(range) = &row.content {
                for photo in &params.photos[range.clone()] {
                    cache.prefetch_photo(photo, ImageTier::Thumbnail, LoadPriority::Nearby);
                }
            }
        }
    }

    action
}

/// What clicking, double-clicking, dragging and right-clicking a photo does, in the thumbnail
/// grid and the list alike. `is_selected` says whether the photo is in the selection.
#[allow(clippy::too_many_arguments)]
fn photo_interaction(
    ui: &mut Ui,
    params: &LibraryViewParams<'_>,
    photo: &PhotoItem,
    is_selected: bool,
    resp: &egui::Response,
    room: Vec2,
    most_photos: usize,
    action: &mut Option<LibraryAction>,
) {
    if resp.drag_started() && matches!(photo.source, PhotoSource::Disk(_)) {
        let drag_keys: Vec<String> = if is_selected
            && params.selected_photo_keys.len() > 1
        {
            params
                .photos
                .iter()
                .filter(|p| {
                    params.selected_photo_keys.contains(&p.key)
                        && matches!(p.source, PhotoSource::Disk(_))
                })
                .map(|p| p.key.clone())
                .collect()
        } else {
            vec![photo.key.clone()]
        };
        if !drag_keys.is_empty() {
            *action = Some(LibraryAction::StartDragPhotos(drag_keys));
        }
    } else if resp.double_clicked() {
        *action = Some(LibraryAction::OpenPhoto(photo.key.clone()));
    } else if resp.clicked() {
        let mods = ui.input(|i| i.modifiers);
        *action = Some(LibraryAction::SelectPhoto {
            key: photo.key.clone(),
            ctrl: mods.ctrl || mods.command,
            shift: mods.shift,
        });
    }

    // Image right-click context menu (OS-aware file manager, OS properties, tags, refresh)
    let is_disk = matches!(photo.source, PhotoSource::Disk(_));
    let multi_selected = is_selected && params.selected_photo_keys.len() > 1;
    let selected_count = params.selected_photo_keys.len();
    let photo_key = photo.key.clone();
    resp.context_menu(|ui| {
        ui.set_min_width(210.0);
        if ui.button("Open in Photo Viewer").clicked() {
            *action = Some(LibraryAction::OpenPhoto(photo_key.clone()));
            ui.close_menu();
        }
        let tag_lbl = if multi_selected {
            format!("Tag {} Selected Photos...", selected_count)
        } else {
            "Photo Properties & Tags".to_string()
        };
        if ui.button(tag_lbl).clicked() {
            *action = Some(LibraryAction::OpenPhotoTagsPanel(photo_key.clone()));
            ui.close_menu();
        }

        if is_disk
            && ui
                .button("Copy Photo")
                .on_hover_text("Puts the picture on the clipboard, to paste into a document or email.")
                .clicked()
        {
            *action = Some(LibraryAction::CopyPhotoImage(photo_key.clone()));
            ui.close_menu();
        }

        ui.separator();

        let marks_keys: Vec<String> = if is_selected {
            params.selected_photo_keys.iter().cloned().collect()
        } else {
            vec![photo_key.clone()]
        };
        let marks_label = if marks_keys.len() > 1 {
            format!("Rate / Flag {} Photos", marks_keys.len())
        } else {
            "Rate / Flag".to_string()
        };
        ui.menu_button(marks_label, |ui| {
            for r in 1..=5u8 {
                let label = format!(
                    "{} {}",
                    "★".repeat(r as usize),
                    r
                );
                if ui.button(label).clicked() {
                    *action = Some(LibraryAction::MarkPhotos {
                        keys: marks_keys.clone(),
                        rating: Some(r),
                        flag: None,
                    });
                    ui.close_menu();
                }
            }
            if ui.button("Clear rating (0)").clicked() {
                *action = Some(LibraryAction::MarkPhotos {
                    keys: marks_keys.clone(),
                    rating: Some(0),
                    flag: None,
                });
                ui.close_menu();
            }
            ui.separator();
            for (label, f) in [
                ("Pick (P)", PhotoFlag::Picked),
                ("Reject (X)", PhotoFlag::Rejected),
                ("Unflag (U)", PhotoFlag::None),
            ] {
                if ui.button(label).clicked() {
                    *action = Some(LibraryAction::MarkPhotos {
                        keys: marks_keys.clone(),
                        rating: None,
                        flag: Some(f),
                    });
                    ui.close_menu();
                }
            }
        });

        if ui.add(egui::Button::new("Edit").shortcut_text("E"))
            .on_hover_text("Opens this photo with the Edit panel beside it. Nothing is changed until you save, and the original is kept.")
            .clicked()
        {
            *action = Some(LibraryAction::EditPhoto(photo_key.clone()));
            ui.close_menu();
        }

        if is_disk && !multi_selected && ui.button("New Version").on_hover_text(VERSION_HINT).clicked() {
            *action = Some(LibraryAction::NewVersion(photo_key.clone()));
            ui.close_menu();
        }

        if is_disk {
            if !multi_selected && ui.button("Copy Edits").on_hover_text(COPY_EDITS_HINT).clicked() {
                *action = Some(LibraryAction::CopyEdits(photo_key.clone()));
                ui.close_menu();
            }
            if paste_edits_button(ui, params.copied_edits, marks_keys.len()) {
                *action = Some(LibraryAction::PasteEdits(marks_keys.clone()));
                ui.close_menu();
            }
        }

        let label = if marks_keys.len() > 1 {
            format!("Hold {} Photos in the Photo Tray", marks_keys.len())
        } else {
            "Hold in the Photo Tray".to_string()
        };
        if ui.add(egui::Button::new(label).shortcut_text("H"))
            .on_hover_text("The tray, in the bottom-left corner, keeps photos from any folders together so you can export them or add them to an album.")
            .clicked()
        {
            *action = Some(LibraryAction::HoldPhotos(marks_keys.clone()));
            ui.close_menu();
        }

        if is_disk {
            let label = if marks_keys.len() > 1 {
                format!("Rename {} Photos...", marks_keys.len())
            } else if photo.is_version() {
                "Name Version...".to_string()
            } else {
                "Rename...".to_string()
            };
            if ui.button(label).clicked() {
                *action = Some(LibraryAction::RenamePhotos(marks_keys.clone()));
                ui.close_menu();
            }
            let label = if marks_keys.len() > 1 {
                format!("Export {} Photos", marks_keys.len())
            } else {
                "Export".to_string()
            };
            match export_size_menu(ui, label, params.export_folders) {
                Some(ExportChoice::Size(edge)) => {
                    *action = Some(LibraryAction::ExportPhotos {
                        keys: marks_keys.clone(),
                        edge,
                    });
                }
                Some(ExportChoice::CustomSize) => {
                    *action = Some(LibraryAction::ExportPhotosCustomSize(marks_keys.clone()));
                }
                Some(ExportChoice::Folder(change)) => {
                    *action = Some(LibraryAction::ChangeExportFolder(change));
                }
                None => {}
            }
            if let Some(what) = create_menu(ui, marks_keys.len()) {
                *action = Some(LibraryAction::Create(marks_keys.clone(), what));
            }
        }

        ui.separator();

        if is_disk {
            let reveal_lbl = if multi_selected {
                format!("{} ({} Selected)", platform::reveal_file_label(), selected_count)
            } else {
                platform::reveal_file_label().to_string()
            };
            if ui.button(reveal_lbl).clicked() {
                *action =
                    Some(LibraryAction::ShowPhotoInFileManager(photo_key.clone()));
                ui.close_menu();
            }
            if ui.button(platform::open_default_app_label()).clicked() {
                *action =
                    Some(LibraryAction::OpenPhotoWithDefaultApp(photo_key.clone()));
                ui.close_menu();
            }
            if !params.open_with_apps.is_empty() {
                ui.menu_button("Open with", |ui| {
                    for app in params.open_with_apps {
                        if ui.button(&app.name).clicked() {
                            *action = Some(LibraryAction::OpenPhotoWithApp {
                                app: app.clone(),
                                keys: marks_keys.clone(),
                            });
                            ui.close_menu();
                        }
                    }
                });
            }
            let copy_lbl = if multi_selected {
                format!("Copy {} File Paths", selected_count)
            } else {
                "Copy File Path".to_string()
            };
            if ui.button(copy_lbl).clicked() {
                *action = Some(LibraryAction::CopyPhotoPath(photo_key.clone()));
                ui.close_menu();
            }
            if let Some(props_lbl) = platform::os_properties_label() {
                if ui.button(props_lbl).clicked() {
                    *action = Some(LibraryAction::OpenPhotoOsProperties(
                        photo_key.clone(),
                    ));
                    ui.close_menu();
                }
            }
        } else {
            ui.label(
                egui::RichText::new("Built-in Sample Gallery image")
                    .size(11.0)
                    .color(palette::TEXT_MUTED),
            );
        }

        if multi_selected {
            let ok = crate::ui::compare::can_compare(room, selected_count);
            if ui
                .add_enabled(ok, egui::Button::new(format!("Compare {} Photos...", selected_count)).shortcut_text("C"))
                .on_hover_text("Shows the photos side by side, sized by resolution.")
                .on_disabled_hover_text(format!("This screen has room to compare up to {most_photos} photos. Select fewer."))
                .clicked()
            {
                *action = Some(LibraryAction::ComparePhotos(
                    params.selected_photo_keys.iter().cloned().collect(),
                ));
                ui.close_menu();
            }
        }
        use crate::raw_probe::RawControl;
        if matches!(params.raw_control, RawControl::Pair | RawControl::PairAndScan) {
            let (label, hint) = if multi_selected {
                (format!("Review RAW/JPEG Pairs in {selected_count} Selected Photos..."), crate::ui::raw_review::SELECTED_HINT)
            } else {
                ("Review This RAW/JPEG Pair...".to_string(), "Compare the RAW with its JPEG, and delete the RAW if you don't need it.")
            };
            if ui.button(label).on_hover_text(hint).clicked() {
                *action = Some(LibraryAction::ReviewPairs(marks_keys.clone()));
                ui.close_menu();
            }
        }

        ui.separator();

        let refresh_lbl = if multi_selected {
            format!("Refresh Thumbnails ({} Selected)", selected_count)
        } else {
            "Refresh Thumbnail".to_string()
        };
        if ui.button(refresh_lbl).clicked() {
            let keys = if multi_selected {
                params.selected_photo_keys.iter().cloned().collect()
            } else {
                vec![photo_key.clone()]
            };
            *action = Some(LibraryAction::RefreshPhotoThumbnails(keys));
            ui.close_menu();
        }

        ui.separator();
        {
            let album_keys: Vec<String> = if multi_selected {
                params.selected_photo_keys.iter().cloned().collect()
            } else {
                vec![photo_key.clone()]
            };
            if let Some(choice) = album_pick_menu(ui, params.albums) {
                match choice {
                    AlbumChoice::Existing(id) => {
                        *action = Some(LibraryAction::AddToAlbum {
                            keys: album_keys.clone(),
                            album_id: id,
                        });
                    }
                    AlbumChoice::New => {
                        *action = Some(LibraryAction::NewAlbumWith(album_keys.clone()));
                    }
                }
                ui.close_menu();
            }
            if params.current_album_id.is_some()
                && ui
                    .button("Remove from This Album")
                    .on_hover_text("The photo stays on your drive and in its folder.")
                    .clicked()
            {
                *action = Some(LibraryAction::RemoveFromAlbum(album_keys));
                ui.close_menu();
            }
        }

        if is_disk {
            ui.separator();
            let keys: Vec<String> = if multi_selected {
                params.selected_photo_keys.iter().cloned().collect()
            } else {
                vec![photo_key.clone()]
            };
            let exclude_lbl = if multi_selected {
                format!("Exclude {} Photos from PicCraft", selected_count)
            } else {
                "Exclude from PicCraft".to_string()
            };
            if ui
                .button(exclude_lbl)
                .on_hover_text("Hide from PicCraft. The file stays where it is; undo it in Tools > Folder Manager.")
                .clicked()
            {
                *action = Some(LibraryAction::ExcludePhotos(keys.clone()));
                ui.close_menu();
            }
            let trash_lbl = if multi_selected {
                format!("Delete {} Photos (Move to {})...", selected_count, platform::trash_name())
            } else if photo.is_version() {
                "Delete Version...".to_string()
            } else {
                format!("Delete (Move to {})...", platform::trash_name())
            };
            if ui
                .button(trash_lbl)
                .on_hover_text(if photo.is_version() && !multi_selected {
                    "Asks first, then removes this version. The photo it was made from stays."
                } else {
                    "Asks first, then moves the file off your drive into the system bin. You can restore it from there."
                })
                .clicked()
            {
                *action = Some(LibraryAction::TrashPhotos(keys));
                ui.close_menu();
            }
        }
    });
}

/// Height of one row in the list view, and of its column headings.
const LIST_ROW_H: f32 = 46.0;
const LIST_HEADER_H: f32 = 28.0;

/// Where the list's columns sit, from the left edge of a row.
struct ListColumns {
    thumb: f32,
    /// Left edge and width of each column, in the order name, tags, date, size, stars. A tags
    /// width of zero means that column is left out.
    x: [f32; 5],
    w: [f32; 5],
}

const LIST_PAD: f32 = 12.0;
const LIST_THUMB_W: f32 = 58.0;
/// Narrowest a column can be dragged.
const LIST_MIN_COL: f32 = 56.0;
const LIST_NAMES: [&str; 5] = ["Name", "Tags", "Date", "Size", "Stars"];

/// The widths of the five columns when nobody has dragged them: date, size and stars have fixed
/// widths, and the name and tags share the rest (the tags are left out when there is no room).
fn default_list_widths(width: f32) -> [f32; 5] {
    let fixed = 124.0 + 84.0 + 96.0;
    let flex = (width - LIST_PAD - LIST_THUMB_W - fixed - 20.0).max(160.0);
    if flex >= 420.0 {
        [flex * 0.55, flex * 0.45, 124.0, 84.0, 96.0]
    } else {
        [flex, 0.0, 124.0, 84.0, 96.0]
    }
}

/// The widths to use: the dragged ones, kept to the window's width by letting the name column
/// take up any difference, or the defaults.
fn list_widths(width: f32, dragged: Option<[f32; 5]>) -> [f32; 5] {
    let Some(mut w) = dragged else {
        return default_list_widths(width);
    };
    let target = width - LIST_PAD - LIST_THUMB_W - 20.0;
    let diff = target - w.iter().sum::<f32>();
    w[0] = (w[0] + diff).max(LIST_MIN_COL);
    w
}

fn list_columns(w: [f32; 5]) -> ListColumns {
    let mut x = [0.0; 5];
    let mut at = LIST_PAD + LIST_THUMB_W;
    for i in 0..5 {
        x[i] = at;
        at += w[i];
    }
    ListColumns { thumb: LIST_PAD, x, w }
}

/// Moves the boundary between two columns by `dx`, taking the width from one neighbour and giving
/// it to the other so the list keeps its total width, and neither gets narrower than the minimum.
fn drag_boundary(widths: &mut [f32; 5], left: usize, right: usize, dx: f32) {
    let lo = LIST_MIN_COL - widths[left];
    let hi = widths[right] - LIST_MIN_COL;
    if lo > hi {
        return;
    }
    let dx = dx.clamp(lo, hi);
    widths[left] += dx;
    widths[right] -= dx;
}

/// Whether a heading's arrow points up: the values run from low to high (A to Z, smallest, oldest).
/// Name sorts A to Z by default; date, size and rating start with the newest, largest and best.
pub fn sort_arrow_up(field: SortField, reverse: bool) -> bool {
    matches!(field, SortField::Name | SortField::TagsAlpha) != reverse
}

/// What clicking a heading does to the order: a new column starts in its usual direction, and
/// clicking the column already in use flips it.
pub fn sort_after_click(current: (SortField, bool), clicked: SortField) -> (SortField, bool) {
    // The Tags heading goes A-Z first, then by how many photos share the tag, then back.
    if clicked == SortField::TagsAlpha {
        return if current.0 == SortField::TagsAlpha { (SortField::TagsPopular, false) } else { (SortField::TagsAlpha, false) };
    }
    if current.0 == clicked {
        (clicked, !current.1)
    } else {
        (clicked, false)
    }
}

/// The photo a key moves to in the list, or `None` when there are no photos. With nothing
/// selected, movement starts at the first photo (End starts at the last).
fn list_step(current: Option<usize>, count: usize, step: GridStep, page: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let last = count - 1;
    let from = match current {
        Some(i) => i.min(last),
        None => {
            return Some(if step == GridStep::End { last } else { 0 });
        }
    };
    Some(match step {
        GridStep::Up | GridStep::Left => from.saturating_sub(1),
        GridStep::Down | GridStep::Right => (from + 1).min(last),
        GridStep::PageUp => from.saturating_sub(page),
        GridStep::PageDown => (from + page).min(last),
        GridStep::Home => 0,
        GridStep::End => last,
    })
}

/// The photos as rows with a small picture, name, tags, date, size and stars. Clicking a heading
/// sorts by that column, and clicking it again reverses the order.
fn show_list_view(
    ui: &mut Ui,
    params: &LibraryViewParams<'_>,
    cache: &mut ImageCache,
    room: Vec2,
    most_photos: usize,
    mut action: Option<LibraryAction>,
) -> Option<LibraryAction> {
    let width = ui.available_width();
    let widths_id = egui::Id::new("library_list_widths");
    let dragged: Option<[f32; 5]> = ui.data(|d| d.get_temp::<Vec<f32>>(widths_id)).and_then(|v| v.try_into().ok());
    let mut widths = list_widths(width, dragged);
    let mut changed = false;

    // Column headings.
    let (head, _) = ui.allocate_exact_size(Vec2::new(width, LIST_HEADER_H), Sense::hover());
    ui.painter().rect_filled(head, Rounding::ZERO, Color32::from_rgb(0xEE, 0xEE, 0xEC));
    ui.painter().line_segment(
        [head.left_bottom(), head.right_bottom()],
        Stroke::new(1.0_f32, palette::BORDER_LIGHT),
    );
    let fields = [Some(SortField::Name), Some(SortField::TagsAlpha), Some(SortField::Date), Some(SortField::Size), Some(SortField::Rating)];
    let visible: Vec<usize> = (0..5).filter(|&i| widths[i] > 0.0).collect();
    {
        let cols = list_columns(widths);
        for &i in &visible {
            let (mut label, field) = (LIST_NAMES[i], fields[i]);
            let is_tags = i == 1;
            if is_tags && matches!(params.sort_field, SortField::TagsAlpha | SortField::TagsPopular) {
                label = params.sort_field.label();
            }
            // Leave the edge to the drag handle between this column and the next.
            let cell = Rect::from_min_size(head.min + Vec2::new(cols.x[i], 0.0), Vec2::new(cols.w[i] - 5.0, LIST_HEADER_H));
            let active = if is_tags {
                matches!(params.sort_field, SortField::TagsAlpha | SortField::TagsPopular)
            } else {
                field == Some(params.sort_field)
            };
            let mut color = if active { palette::ALAYOUT_TITLE_TEXT } else { palette::TEXT_PRIMARY };
            if let Some(field) = field {
                let resp = ui
                    .interact(cell, ui.id().with(("list_heading", LIST_NAMES[i])), Sense::click())
                    .on_hover_text(if is_tags {
                        "Sort by tags, A to Z. Click again to put the most-used tags first.".to_string()
                    } else {
                        format!("Sort by {}. Click again to reverse the order.", field.label().to_lowercase())
                    });
                if resp.hovered() {
                    ui.painter().rect_filled(cell, Rounding::ZERO, Color32::from_rgb(0xE2, 0xE2, 0xDF));
                    color = palette::ALAYOUT_TITLE_TEXT;
                }
                if resp.clicked() {
                    action = Some(LibraryAction::SortBy(field));
                }
            }
            let font = egui::FontId::proportional(13.0);
            let galley = ui.painter().layout_no_wrap(label.to_string(), font, color);
            let text_pos = Pos2::new(cell.left() + 4.0, cell.center().y - galley.size().y / 2.0);
            let text_w = galley.size().x;
            ui.painter().with_clip_rect(cell).galley(text_pos, galley, color);
            if active {
                // A small triangle after the name: up when the values run low to high.
                let c = Pos2::new(cell.left() + 4.0 + text_w + 10.0, cell.center().y);
                let up = sort_arrow_up(params.sort_field, params.sort_reverse);
                let (a, b) = if up { (3.0, -3.0) } else { (-3.0, 3.0) };
                ui.painter().add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(c.x - 4.5, c.y + a),
                        Pos2::new(c.x + 4.5, c.y + a),
                        Pos2::new(c.x, c.y + b),
                    ],
                    color,
                    Stroke::NONE,
                ));
            }
        }
        // Drag the line between two headings to make one column wider and its neighbour narrower.
        // Double-click a line to put the columns back.
        for pair in visible.windows(2) {
            let (l, r) = (pair[0], pair[1]);
            let x = head.left() + cols.x[r];
            let grip = Rect::from_min_max(Pos2::new(x - 5.0, head.top()), Pos2::new(x + 1.0, head.bottom()));
            let resp = ui
                .interact(grip, ui.id().with(("list_grip", l)), Sense::click_and_drag())
                .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
                .on_hover_text("Drag to resize the column. Double-click to reset the columns.");
            let hot = resp.hovered() || resp.dragged();
            ui.painter().line_segment(
                [Pos2::new(x - 2.0, head.top() + 6.0), Pos2::new(x - 2.0, head.bottom() - 6.0)],
                Stroke::new(if hot { 2.0_f32 } else { 1.0_f32 }, if hot { palette::ALIST_SELECTED } else { palette::BORDER_LIGHT }),
            );
            if resp.dragged() {
                drag_boundary(&mut widths, l, r, resp.drag_delta().x);
                changed = true;
            }
            if resp.double_clicked() {
                ui.data_mut(|d| d.remove::<Vec<f32>>(widths_id));
                widths = default_list_widths(width);
                changed = false;
            }
        }
    }
    if changed {
        ui.data_mut(|d| d.insert_temp(widths_id, widths.to_vec()));
    }
    let cols = list_columns(widths);

    // Keyboard: arrows, Page Up/Down, Home, End and Enter, as in the thumbnail grid.
    let count = params.photos.len();
    let vp_h = ui.available_height();
    let cursor_id = egui::Id::new("library_grid_cursor");
    let offset_id = egui::Id::new("library_list_offset");
    let mut scroll_to: Option<f32> = None;
    if params.keyboard_nav && action.is_none() && !ui.ctx().wants_keyboard_input() {
        let anchor = params
            .selected_photo_key
            .as_deref()
            .and_then(|k| params.photos.iter().position(|p| p.key == k));
        let stored: Option<String> = ui.data(|d| d.get_temp(cursor_id));
        let current = stored
            .and_then(|k| {
                let selected = params.selected_photo_keys.contains(&k)
                    || params.selected_photo_key.as_deref() == Some(k.as_str());
                selected.then(|| params.photos.iter().position(|p| p.key == k)).flatten()
            })
            .or(anchor);
        let page = ((vp_h / LIST_ROW_H) as usize).saturating_sub(1).max(1);
        match read_grid_key(ui) {
            Some(GridKey::Open) => {
                if let Some(i) = current {
                    action = Some(LibraryAction::OpenPhoto(params.photos[i].key.clone()));
                }
            }
            Some(GridKey::Move(step, shift)) => {
                if let Some(i) = list_step(current, count, step, page) {
                    let key = params.photos[i].key.clone();
                    ui.data_mut(|d| d.insert_temp(cursor_id, key.clone()));
                    let from: f32 = ui.data(|d| d.get_temp(offset_id)).unwrap_or(0.0);
                    let (top, bottom) = (i as f32 * LIST_ROW_H, (i + 1) as f32 * LIST_ROW_H);
                    scroll_to = if top < from {
                        Some(top)
                    } else if bottom > from + vp_h {
                        Some(bottom - vp_h)
                    } else {
                        None
                    };
                    action = Some(LibraryAction::SelectPhoto { key, ctrl: false, shift });
                }
            }
            None => {}
        }
    }

    let mut scroll = egui::ScrollArea::vertical().id_salt("library_list_scroll").auto_shrink([false, false]);
    if let Some(y) = scroll_to {
        scroll = scroll.vertical_scroll_offset(y);
    }
    let out = ui
        .scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            scroll.show_rows(ui, LIST_ROW_H, count, |ui, range| {
                for i in range {
                    let photo = params.photos[i];
                    let is_selected = params.selected_photo_keys.contains(&photo.key)
                        || params.selected_photo_key.as_deref() == Some(photo.key.as_str());
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), LIST_ROW_H), Sense::click_and_drag());
                    let bg = if is_selected {
                        Color32::from_rgb(0xD3, 0xE8, 0xFC)
                    } else if resp.hovered() {
                        Color32::from_rgb(0xEF, 0xF1, 0xF2)
                    } else if i % 2 == 1 {
                        Color32::from_rgb(0xF7, 0xF7, 0xF5)
                    } else {
                        Color32::WHITE
                    };
                    let painter = ui.painter();
                    painter.rect_filled(rect, Rounding::ZERO, bg);

                    // Small picture.
                    let pic = Rect::from_min_size(
                        Pos2::new(rect.left() + cols.thumb, rect.top() + 3.0),
                        Vec2::new(LIST_THUMB_W - 10.0, LIST_ROW_H - 6.0),
                    );
                    match cache.request_photo(photo, ImageTier::Thumbnail, 0, LoadPriority::Visible) {
                        TextureLookup::Ready(t) => {
                            painter.image(
                                t.id(),
                                fit_rect_inside(pic, t.size_vec2()),
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        }
                        _ => {
                            painter.rect_filled(pic, Rounding::same(2.0), Color32::from_rgb(0xE2, 0xE2, 0xE0));
                        }
                    }

                    let text = |x: f32, w: f32, s: &str, color: Color32| {
                        let cell = Rect::from_min_size(
                            Pos2::new(rect.left() + x, rect.top()),
                            Vec2::new(w - 8.0, LIST_ROW_H),
                        );
                        painter.with_clip_rect(cell).text(
                            Pos2::new(cell.left() + 4.0, rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            s,
                            egui::FontId::proportional(13.0),
                            color,
                        );
                    };
                    let primary = if is_selected { palette::ALIST_SELECTED } else { palette::TEXT_PRIMARY };
                    if params.pairs.contains_key(&photo.key) {
                        text(cols.x[0], cols.w[0], &format!("[J+RAW] {}", photo.filename), primary);
                    } else if photo.is_version() {
                        text(cols.x[0], cols.w[0], &format!("[VERSION] {}", photo.filename), primary);
                    } else {
                        text(cols.x[0], cols.w[0], &photo.filename, primary);
                    }
                    text(cols.x[2], cols.w[2], &photo.display_date(), palette::TEXT_MUTED);
                    text(cols.x[3], cols.w[3], &photo.display_size(), palette::TEXT_MUTED);

                    let (rating, flag) = params.tag_store.rating_and_flag(photo);
                    let mid = rect.center().y;
                    if rating > 0 {
                        crate::ui::photo_viewer::paint_star(
                            painter,
                            Pos2::new(rect.left() + cols.x[4] + 10.0, mid),
                            6.5,
                            Color32::from_rgb(0xF2, 0xB7, 0x2D),
                        );
                        painter.text(
                            Pos2::new(rect.left() + cols.x[4] + 21.0, mid),
                            egui::Align2::LEFT_CENTER,
                            rating.to_string(),
                            egui::FontId::proportional(13.0),
                            palette::TEXT_PRIMARY,
                        );
                    }
                    let (flag_text, flag_color) = match flag {
                        PhotoFlag::Picked => ("Picked", Color32::from_rgb(0x2E, 0x8B, 0x57)),
                        PhotoFlag::Rejected => ("Rejected", Color32::from_rgb(0xB0, 0x3A, 0x3A)),
                        PhotoFlag::None => ("", Color32::TRANSPARENT),
                    };
                    if !flag_text.is_empty() {
                        painter.text(
                            Pos2::new(rect.left() + cols.x[4] + 36.0, mid),
                            egui::Align2::LEFT_CENTER,
                            flag_text,
                            egui::FontId::proportional(11.0),
                            flag_color,
                        );
                    }

                    let resp = resp.on_hover_text(format!(
                        "{}\n{} \u{2022} {}\nClick to select \u{2022} Double-click to open",
                        photo.filename,
                        photo.display_size(),
                        photo.format_label
                    ));
                    photo_interaction(ui, params, photo, is_selected, &resp, room, most_photos, &mut action);

                    // Each tag is a link: clicking it shows only the photos with that tag.
                    if cols.w[1] > 0.0 {
                        let cell = Rect::from_min_size(
                            Pos2::new(rect.left() + cols.x[1], rect.top()),
                            Vec2::new(cols.w[1] - 8.0, LIST_ROW_H),
                        );
                        let mut at = cell.left() + 4.0;
                        let mut tags = params.tag_store.all_effective_tags_for_photo(photo);
                        if let Some(counts) = params.tag_order {
                            order_tags(&mut tags, counts);
                        }
                        for tag in tags {
                            if at >= cell.right() {
                                break;
                            }
                            let galley = ui.painter().layout_no_wrap(
                                format!("#{tag}"),
                                egui::FontId::proportional(13.0),
                                palette::TEXT_MUTED,
                            );
                            let size = galley.size();
                            let chip = Rect::from_min_size(Pos2::new(at, rect.center().y - size.y / 2.0), size)
                                .intersect(cell);
                            at += size.x + 10.0;
                            if chip.width() < 4.0 {
                                continue;
                            }
                            let hit = ui
                                .interact(chip.expand2(Vec2::new(2.0, 4.0)).intersect(cell), ui.id().with(("list_tag", i, tag.as_str())), Sense::click())
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(format!("Show only photos tagged {tag}"));
                            let color = if hit.hovered() { palette::ALIST_SELECTED } else { palette::TEXT_MUTED };
                            let painter = ui.painter().with_clip_rect(cell);
                            painter.galley(chip.min, galley, color);
                            if hit.hovered() {
                                painter.line_segment(
                                    [chip.left_bottom(), chip.right_bottom()],
                                    Stroke::new(1.0_f32, color),
                                );
                            }
                            if hit.clicked() {
                                action = Some(LibraryAction::FilterByTag(tag.clone()));
                            }
                        }
                    }
                }
            })
        })
        .inner;
    ui.data_mut(|d| d.insert_temp(offset_id, out.state.offset.y));
    action
}

/// Height of a folder heading between the thumbnails.
const FOLDER_HEADING_H: f32 = 34.0;

/// A keyboard movement through the thumbnail grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GridStep {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
}

enum GridKey {
    Move(GridStep, bool),
    Open,
}

/// The navigation key pressed this frame, if any. Ctrl, Cmd and Alt combinations are left to
/// the rest of the app.
fn read_grid_key(ui: &Ui) -> Option<GridKey> {
    ui.input(|i| {
        if i.modifiers.command || i.modifiers.alt {
            return None;
        }
        let shift = i.modifiers.shift;
        use egui::Key;
        if i.key_pressed(Key::Enter) && !shift {
            return Some(GridKey::Open);
        }
        [
            (Key::ArrowLeft, GridStep::Left),
            (Key::ArrowRight, GridStep::Right),
            (Key::ArrowUp, GridStep::Up),
            (Key::ArrowDown, GridStep::Down),
            (Key::PageUp, GridStep::PageUp),
            (Key::PageDown, GridStep::PageDown),
            (Key::Home, GridStep::Home),
            (Key::End, GridStep::End),
        ]
        .into_iter()
        .find(|(k, _)| i.key_pressed(*k))
        .map(|(_, step)| GridKey::Move(step, shift))
    })
}

/// Where a movement lands: the photo index after `step` from `current`. Up and Down keep the
/// column where the next row has one, and stop at the first and last row. With nothing selected,
/// movement starts at the first photo (End starts at the last).
fn step_index(
    rows: &[GridRow],
    count: usize,
    current: Option<usize>,
    step: GridStep,
    page_rows: usize,
) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let photo_rows: Vec<&std::ops::Range<usize>> = rows
        .iter()
        .filter_map(|r| match &r.content {
            GridRowContent::Photos(range) => Some(range),
            GridRowContent::Heading(_) => None,
        })
        .collect();
    let Some(cur) = current.filter(|&c| c < count) else {
        return Some(if step == GridStep::End { count - 1 } else { 0 });
    };
    let row = photo_rows.iter().position(|r| r.contains(&cur))?;
    let col = cur - photo_rows[row].start;
    let to_row = |target: usize| {
        let r = photo_rows[target];
        r.start + col.min(r.end - r.start - 1)
    };
    let last_row = photo_rows.len() - 1;
    Some(match step {
        GridStep::Left => cur.saturating_sub(1),
        GridStep::Right => (cur + 1).min(count - 1),
        GridStep::Up => to_row(row.saturating_sub(1)),
        GridStep::Down => to_row((row + 1).min(last_row)),
        GridStep::PageUp => to_row(row.saturating_sub(page_rows)),
        GridStep::PageDown => to_row((row + page_rows).min(last_row)),
        GridStep::Home => 0,
        GridStep::End => count - 1,
    })
}

/// The scroll position that brings photo `index` fully into view, or `None` when it already is.
/// A photo that starts a folder section also brings that section's heading into view.
fn scroll_for_index(rows: &[GridRow], index: usize, cell_h: f32, from: f32, view_h: f32) -> Option<f32> {
    let pos = rows.iter().position(
        |r| matches!(&r.content, GridRowContent::Photos(range) if range.contains(&index)),
    )?;
    let mut top = rows[pos].top;
    if pos > 0 && matches!(rows[pos - 1].content, GridRowContent::Heading(_)) {
        top = rows[pos - 1].top;
    }
    let bottom = rows[pos].top + cell_h;
    if top < from {
        Some(top)
    } else if bottom > from + view_h {
        Some((bottom - view_h).max(0.0))
    } else {
        None
    }
}

/// One line of the thumbnail grid: a folder heading or a row of photos.
struct GridRow {
    /// Distance from the top of the grid.
    top: f32,
    content: GridRowContent,
}

enum GridRowContent {
    /// Position in the list of folder sections.
    Heading(usize),
    /// Positions in the list of photos.
    Photos(std::ops::Range<usize>),
}

/// Splits the photos into rows of `cols`, starting a new row under a heading for each section.
/// Returns the rows and the height of the whole grid.
fn layout_grid_rows(
    photo_count: usize,
    sections: &[FolderSection],
    cols: usize,
    cell_h: f32,
    row_gap: f32,
) -> (Vec<GridRow>, f32) {
    let mut rows = Vec::with_capacity(photo_count / cols + sections.len() * 2 + 1);
    let mut top = 0.0_f32;
    let add_photos = |rows: &mut Vec<GridRow>, top: &mut f32, range: std::ops::Range<usize>| {
        for start in range.clone().step_by(cols) {
            let content = GridRowContent::Photos(start..(start + cols).min(range.end));
            rows.push(GridRow { top: *top, content });
            *top += cell_h + row_gap;
        }
    };
    let mut first = 0;
    for (i, section) in sections.iter().enumerate() {
        rows.push(GridRow { top, content: GridRowContent::Heading(i) });
        top += FOLDER_HEADING_H + row_gap;
        let end = (first + section.count).min(photo_count);
        add_photos(&mut rows, &mut top, first..end);
        first = end;
    }
    add_photos(&mut rows, &mut top, first..photo_count);
    (rows, top)
}

/// The rows that are at least partly between `top` and `bottom`, measured from the top of the grid.
fn rows_between(rows: &[GridRow], top: f32, bottom: f32) -> std::ops::Range<usize> {
    let start = rows.partition_point(|r| r.top <= top).saturating_sub(1);
    let end = rows.partition_point(|r| r.top < bottom).max(start);
    start..end
}

/// How the thumbnails are placed in the scrolling grid, for working out which a drag covers.
struct MarqueeGeometry {
    outer_pad: f32,
    cell_w: f32,
    cell_h: f32,
    gutter_x: f32,
}

/// The photos whose thumbnails touch `band`, in grid coordinates (measured from the top left of
/// the scrolling content), in photo order.
fn photos_in_band(rows: &[GridRow], g: &MarqueeGeometry, band: Rect) -> Vec<usize> {
    let mut hits = Vec::new();
    for row in rows {
        let GridRowContent::Photos(range) = &row.content else { continue };
        if row.top + g.cell_h < band.min.y || row.top > band.max.y {
            continue;
        }
        for index in range.clone() {
            let x = g.outer_pad + (index - range.start) as f32 * (g.cell_w + g.gutter_x);
            if x + g.cell_w >= band.min.x && x <= band.max.x {
                hits.push(index);
            }
        }
    }
    hits
}

/// Dragging across empty space between and around the thumbnails draws a box and selects the
/// photos it touches; with Ctrl or Cmd held they are added to the selection. Dragging a
/// thumbnail still moves the photos. Returns the new selection when it changed, and the box to
/// draw (in screen coordinates). Near the top or bottom edge the grid scrolls.
fn drag_select(
    ui: &mut Ui,
    area: Rect,
    rows: &[GridRow],
    g: &MarqueeGeometry,
    params: &LibraryViewParams<'_>,
    view_h: f32,
    scroll_to: &mut Option<f32>,
) -> (Option<Vec<String>>, Option<Rect>) {
    let id = ui.id().with("library_grid_marquee");
    let resp = ui.interact(area, id, Sense::drag());
    let offset = f32::from_bits(GRID_SCROLL_Y.load(std::sync::atomic::Ordering::Relaxed));
    let to_grid = |p: Pos2| Pos2::new(p.x - area.min.x, p.y - area.min.y + offset);

    // Remember where the drag began, and what was selected then (for Ctrl-drag).
    let state_id = id.with("start");
    if resp.drag_started() {
        if let Some(p) = ui.input(|i| i.pointer.press_origin()) {
            let additive = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
            let base: Vec<String> =
                if additive { params.selected_photo_keys.iter().cloned().collect() } else { Vec::new() };
            ui.data_mut(|d| d.insert_temp(state_id, (to_grid(p), additive, base)));
        }
    }
    if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
        ui.data_mut(|d| d.remove_temp::<(Pos2, bool, Vec<String>)>(state_id));
        return (None, None);
    }
    let Some((start, _additive, base)) = ui.data(|d| d.get_temp::<(Pos2, bool, Vec<String>)>(state_id)) else {
        return (None, None);
    };
    let Some(pointer) = ui.input(|i| i.pointer.latest_pos()) else {
        return (None, None);
    };
    // Scroll while the pointer is near the top or bottom of the grid.
    let edge = 28.0;
    if pointer.y < area.min.y + edge {
        *scroll_to = Some((offset - 14.0).max(0.0));
        ui.ctx().request_repaint();
    } else if pointer.y > area.min.y + view_h - edge {
        *scroll_to = Some(offset + 14.0);
        ui.ctx().request_repaint();
    }
    let now = to_grid(pointer);
    let band_grid = Rect::from_two_pos(start, now);
    let hits = photos_in_band(rows, g, band_grid);
    let mut keys: Vec<String> = hits.iter().map(|&i| params.photos[i].key.clone()).collect();
    for k in base {
        if !keys.contains(&k) {
            keys.push(k);
        }
    }
    let same = keys.len() == params.selected_photo_keys.len()
        && keys.iter().all(|k| params.selected_photo_keys.contains(k));
    let screen_band = Rect::from_two_pos(
        Pos2::new(start.x + area.min.x, start.y + area.min.y - offset),
        pointer,
    );
    ((!same).then_some(keys), Some(screen_band))
}

/// Whether the space around the thumbnails was clicked. Clicks that only close an open menu do not
/// count, nor do those with Ctrl or Shift held, which are usually a near miss while selecting.
fn clicked_empty_space(ui: &Ui) -> bool {
    let id = ui.id().with("library_grid_background");
    let resp = ui.interact(ui.available_rect_before_wrap(), id, Sense::click());
    if ui.input(|i| i.pointer.any_pressed()) {
        let menu_open = ui.memory(|m| {
            m.areas().visible_layer_ids().iter().any(|layer| layer.order == egui::Order::Foreground)
        });
        ui.data_mut(|d| d.insert_temp(id, menu_open));
    }
    resp.clicked()
        && !ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false)
        && ui.input(|i| !i.modifiers.any())
}

/// Like `ScrollArea::show_rows`, for rows of different heights: only the rows in sight are drawn.
fn show_visible_rows(
    scroll_area: egui::ScrollArea,
    ui: &mut Ui,
    rows: &[GridRow],
    grid_height: f32,
    add_rows: impl FnOnce(&mut Ui, std::ops::Range<usize>),
) {
    scroll_area.show_viewport(ui, |ui, viewport| {
        GRID_SCROLL_Y.store(viewport.min.y.to_bits(), std::sync::atomic::Ordering::Relaxed);
        ui.set_height(grid_height);
        let visible = rows_between(rows, viewport.min.y, viewport.max.y);
        let Some(first) = rows.get(visible.start) else {
            return;
        };
        let mut area = ui.max_rect();
        area.max.y = area.min.y + grid_height;
        area.min.y += first.top;
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(area), |ui| {
            // Keeps each row's widget ids the same while scrolling.
            ui.skip_ahead_auto_ids(visible.start);
            add_rows(ui, visible);
        });
    });
}

/// Draws a folder's name and photo count above its photos.
fn show_folder_heading(ui: &mut Ui, section: &FolderSection, side_pad: f32) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), FOLDER_HEADING_H), Sense::hover());
    let line = rect.shrink2(Vec2::new(side_pad, 0.0));
    let painter = ui.painter();
    let count = one_line(
        painter,
        format!("  \u{2022}  {} photo{}", section.count, if section.count == 1 { "" } else { "s" }),
        12.0,
        palette::TEXT_MUTED,
        f32::INFINITY,
    );
    let title = one_line(
        painter,
        section.title.clone(),
        17.5,
        palette::ALAYOUT_TITLE_TEXT,
        (line.width() - count.size().x).max(40.0),
    );
    let bottom = line.bottom() - 6.0;
    let title_size = title.size();
    // The app's font has no bold version, so the name is drawn twice, slightly apart.
    for shift in [0.0, 0.7] {
        painter.galley(
            Pos2::new(line.left() + shift, bottom - title_size.y),
            title.clone(),
            palette::ALAYOUT_TITLE_TEXT,
        );
    }
    painter.galley(
        Pos2::new(line.left() + title_size.x, bottom - 2.5 - count.size().y),
        count,
        palette::TEXT_MUTED,
    );
    painter.line_segment(
        [line.left_bottom(), line.right_bottom()],
        Stroke::new(1.0_f32, palette::BORDER_LIGHT),
    );
}

/// Grid tiles wider than this (logical px) are drawn from the viewer preview, because cached
/// thumbnails are only 320 px on the long edge. The old slider maximum (288) stays below it.
const GRID_PREVIEW_TILE_MIN_PX: f32 = 340.0;
/// Most preview-backed tiles on screen at once; kept under `MAX_GPU_PREVIEW_TEXTURES` (16) so
/// the open viewer photo and its neighbours still fit.
const GRID_PREVIEW_TILE_BUDGET: usize = 12;

/// What a grid cell can draw this frame.
enum CellImage {
    Ready(egui::TextureId, Vec2),
    Loading,
    Failed(String),
}

static GRID_VIEWPORT_W: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static GRID_SCROLL_Y: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static GRID_VIEWPORT_H: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Size of the area the thumbnail grid was last drawn in (zero before the first draw).
pub fn last_grid_viewport() -> Vec2 {
    Vec2::new(
        f32::from_bits(GRID_VIEWPORT_W.load(std::sync::atomic::Ordering::Relaxed)),
        f32::from_bits(GRID_VIEWPORT_H.load(std::sync::atomic::Ordering::Relaxed)),
    )
}

/// Largest thumbnail size in `min_px..=max_px` at which all `count` photos, with the headings of
/// any folder `sections`, fit in a viewport of
/// `width` x `height` without scrolling, using the same layout math as the grid. Returns
/// `min_px` when even the smallest size needs scrolling.
pub fn thumb_size_to_fit_all(
    count: usize,
    sections: &[FolderSection],
    width: f32,
    height: f32,
    show_captions: bool,
    min_px: f32,
    max_px: f32,
) -> f32 {
    let gutter_x = metrics::ALAYOUT_THUMB_GUTTER_X;
    let row_gap = metrics::ALAYOUT_THUMB_GUTTER_Y * 0.65;
    let outer_pad = metrics::ALAYOUT_GUTTER * 0.75;
    let caption_h = if show_captions { 22.0 } else { 4.0 };
    let fits = |s: f32| -> bool {
        let avail_w = (width - outer_pad * 2.0 - 14.0).max(s);
        let cols = (((avail_w + gutter_x) / (s + gutter_x)).floor() as usize).max(1);
        let cell_h = (s * 0.72).round() + caption_h;
        let (_, grid_height) = layout_grid_rows(count, sections, cols, cell_h, row_gap);
        grid_height - row_gap + 8.0 <= height
    };
    if count == 0 || fits(max_px) {
        return max_px;
    }
    if !fits(min_px) {
        return min_px;
    }
    let (mut lo, mut hi) = (min_px, max_px);
    for _ in 0..24 {
        let mid = (lo + hi) * 0.5;
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    // The slider's position rounds the size a little, and a hair more would lose a whole column.
    (lo - 0.05).max(min_px)
}

pub fn fit_rect_inside(bounds: Rect, content_size: Vec2) -> Rect {
    if content_size.x <= 0.0 || content_size.y <= 0.0 {
        return bounds;
    }
    let scale = (bounds.width() / content_size.x).min(bounds.height() / content_size.y);
    let size = content_size * scale;
    Rect::from_center_size(bounds.center(), size)
}

/// Where the J+RAW badge goes: along the top edge, in the middle, or just after the rating and flag
/// if they reach that far. On thumbnails too narrow for both, it goes below them.
fn pair_badge_rect(img_area: Rect, marks_end: f32) -> Rect {
    let size = Vec2::new(44.0, 15.0);
    let left = (img_area.center().x - size.x / 2.0).max(marks_end + 3.0);
    if left + size.x + 2.0 <= img_area.right() {
        Rect::from_min_size(Pos2::new(left, img_area.top() + 5.0), size)
    } else {
        Rect::from_min_size(Pos2::new(img_area.left() + 5.0, img_area.top() + 23.0), size)
    }
}

#[cfg(test)]
mod fit_all_tests {
    use super::*;

    #[test]
    fn the_pair_badge_stays_at_the_top_and_clear_of_the_marks() {
        let image = |w: f32| Rect::from_min_size(Pos2::ZERO, Vec2::new(w, w * 0.7));
        // Nothing, stars only, and a flag with stars.
        for marks_end in [0.0, 35.0, 53.0] {
            for w in [66.0, 100.0, 140.0, 280.0, 570.0] {
                let badge = pair_badge_rect(image(w), marks_end);
                assert!(image(w).contains_rect(badge), "{w} {marks_end}");
                assert!(badge.left() > marks_end || badge.top() >= 20.0, "{w} {marks_end}");
                if w >= 140.0 {
                    assert_eq!(badge.top(), 5.0);
                }
            }
        }
        assert_eq!(pair_badge_rect(image(280.0), 35.0).center().x, 140.0);
    }

    #[test]
    fn fit_all_picks_the_largest_size_that_needs_no_scrolling() {
        // A handful of photos in a large window: capped at the maximum size.
        assert_eq!(thumb_size_to_fit_all(3, &[], 1600.0, 900.0, true, 72.0, 288.0), 288.0);
        // Thousands of photos: smallest size.
        assert_eq!(thumb_size_to_fit_all(5000, &[], 1000.0, 700.0, true, 72.0, 288.0), 72.0);
        // 30 photos: somewhere in between, and one step larger would overflow.
        let s = thumb_size_to_fit_all(30, &[], 1200.0, 700.0, true, 72.0, 288.0);
        assert!(s > 72.0 && s < 288.0, "got {s}");
        let bigger = s + 4.0;
        let cols = (((1200.0 - 18.0 * 2.0 - 14.0 + 12.0) / (bigger + 12.0)).floor() as usize).max(1);
        let rows = 30usize.div_ceil(cols) as f32;
        let h = rows * ((bigger * 0.72).round() + 22.0) + (rows - 1.0) * 14.3 + 8.0;
        assert!(h > 700.0, "a larger size should not fit, needed {h}");
        assert_eq!(thumb_size_to_fit_all(0, &[], 800.0, 600.0, true, 72.0, 288.0), 288.0);
        // Folder headings and part-filled rows need room too.
        let sections = [section(10), section(20)];
        assert!(thumb_size_to_fit_all(30, &sections, 1200.0, 700.0, true, 72.0, 288.0) < s);
    }

    fn section(count: usize) -> FolderSection {
        FolderSection { title: String::new(), count }
    }

    #[test]
    fn every_folder_starts_a_new_row_under_its_heading() {
        let describe = |rows: &[GridRow]| -> Vec<String> {
            rows.iter()
                .map(|r| match &r.content {
                    GridRowContent::Heading(i) => format!("{} heading {i}", r.top),
                    GridRowContent::Photos(p) => format!("{} photos {p:?}", r.top),
                })
                .collect()
        };
        let (rows, height) = layout_grid_rows(5, &[section(4), section(1)], 3, 100.0, 10.0);
        assert_eq!(
            describe(&rows),
            ["0 heading 0", "44 photos 0..3", "154 photos 3..4", "264 heading 1", "308 photos 4..5"]
        );
        assert_eq!(height, 418.0);
        assert_eq!(rows_between(&rows, 0.0, 160.0), 0..3);
        assert_eq!(rows_between(&rows, 265.0, 308.0), 3..4);
        assert_eq!(rows_between(&rows, 5000.0, 6000.0), 4..5);

        // Sorted together: plain rows, with no gaps between folders.
        let (rows, height) = layout_grid_rows(5, &[], 3, 100.0, 10.0);
        assert_eq!(describe(&rows), ["0 photos 0..3", "110 photos 3..5"]);
        assert_eq!(height, 220.0);
        assert!(layout_grid_rows(0, &[], 3, 100.0, 10.0).0.is_empty());
    }
}

#[cfg(test)]
mod keyboard_tests {
    use super::*;
    use crate::model::FolderSection;

    // Seven photos in rows of three: 0 1 2 / 3 4 5 / 6.
    fn rows() -> Vec<GridRow> {
        layout_grid_rows(7, &[], 3, 100.0, 10.0).0
    }

    #[test]
    fn left_and_right_walk_the_photos_and_stop_at_the_ends() {
        let r = rows();
        assert_eq!(step_index(&r, 7, Some(2), GridStep::Right, 3), Some(3));
        assert_eq!(step_index(&r, 7, Some(3), GridStep::Left, 3), Some(2));
        assert_eq!(step_index(&r, 7, Some(0), GridStep::Left, 3), Some(0));
        assert_eq!(step_index(&r, 7, Some(6), GridStep::Right, 3), Some(6));
    }

    #[test]
    fn up_and_down_keep_the_column_and_clamp_on_a_short_row() {
        let r = rows();
        assert_eq!(step_index(&r, 7, Some(4), GridStep::Down, 3), Some(6));
        assert_eq!(step_index(&r, 7, Some(5), GridStep::Down, 3), Some(6));
        assert_eq!(step_index(&r, 7, Some(6), GridStep::Up, 3), Some(3));
        assert_eq!(step_index(&r, 7, Some(1), GridStep::Up, 3), Some(1));
        assert_eq!(step_index(&r, 7, Some(6), GridStep::Down, 3), Some(6));
    }

    #[test]
    fn home_end_and_paging_jump() {
        let r = rows();
        assert_eq!(step_index(&r, 7, Some(4), GridStep::Home, 3), Some(0));
        assert_eq!(step_index(&r, 7, Some(4), GridStep::End, 3), Some(6));
        assert_eq!(step_index(&r, 7, Some(1), GridStep::PageDown, 2), Some(6));
        assert_eq!(step_index(&r, 7, Some(6), GridStep::PageUp, 1), Some(3));
    }

    #[test]
    fn with_nothing_selected_movement_starts_at_the_first_photo() {
        let r = rows();
        assert_eq!(step_index(&r, 7, None, GridStep::Down, 3), Some(0));
        assert_eq!(step_index(&r, 7, None, GridStep::End, 3), Some(6));
        assert_eq!(step_index(&r, 0, None, GridStep::Down, 3), None);
    }

    #[test]
    fn rows_never_run_across_a_folder_heading() {
        // Folder A has 4 photos (rows 0 1 2 / 3), folder B has 2 (4 5).
        let sections = [
            FolderSection { title: "A".into(), count: 4 },
            FolderSection { title: "B".into(), count: 2 },
        ];
        let (r, _) = layout_grid_rows(6, &sections, 3, 100.0, 10.0);
        assert_eq!(step_index(&r, 6, Some(3), GridStep::Down, 3), Some(4));
        assert_eq!(step_index(&r, 6, Some(5), GridStep::Up, 3), Some(3));
        assert_eq!(step_index(&r, 6, Some(3), GridStep::Right, 3), Some(4));
    }

    #[test]
    fn scrolling_only_happens_when_the_photo_is_out_of_view() {
        let r = rows(); // row tops 0, 110, 220; each 100 tall
        assert_eq!(scroll_for_index(&r, 1, 100.0, 0.0, 250.0), None);
        assert_eq!(scroll_for_index(&r, 6, 100.0, 0.0, 250.0), Some(70.0));
        assert_eq!(scroll_for_index(&r, 0, 100.0, 150.0, 250.0), Some(0.0));
    }

    #[test]
    fn a_dragged_box_selects_the_thumbnails_it_touches() {
        // Seven photos in rows of three, 100 wide and 100 tall with 10 between, 5 from the left.
        let (r, _) = layout_grid_rows(7, &[], 3, 100.0, 10.0);
        let g = MarqueeGeometry { outer_pad: 5.0, cell_w: 100.0, cell_h: 100.0, gutter_x: 10.0 };
        let band = |x0, y0, x1, y1| Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1));
        assert_eq!(photos_in_band(&r, &g, band(0.0, 0.0, 20.0, 20.0)), vec![0]);
        assert_eq!(photos_in_band(&r, &g, band(90.0, 50.0, 130.0, 150.0)), vec![0, 1, 3, 4]);
        assert_eq!(photos_in_band(&r, &g, band(0.0, 0.0, 400.0, 400.0)).len(), 7);
        // The gap between two rows holds nothing.
        assert!(photos_in_band(&r, &g, band(0.0, 101.0, 400.0, 109.0)).is_empty());
    }
}

#[cfg(test)]
mod list_tests {
    use super::*;

    #[test]
    fn clicking_a_heading_sorts_then_reverses() {
        // A new column starts in its usual order, even when the old one was reversed.
        assert_eq!(sort_after_click((SortField::Name, true), SortField::Date), (SortField::Date, false));
        // The same column flips.
        assert_eq!(sort_after_click((SortField::Date, false), SortField::Date), (SortField::Date, true));
        assert_eq!(sort_after_click((SortField::Date, true), SortField::Date), (SortField::Date, false));
    }

    #[test]
    fn a_photos_tags_are_listed_a_to_z_or_most_used_first() {
        let tags = || ["Landscape", "mountains", "Water", "Aurora"].map(String::from).to_vec();
        let mut listed = tags();
        order_tags(&mut listed, None);
        assert_eq!(listed, ["Aurora", "Landscape", "mountains", "Water"]);

        let counts = [("landscape", 8), ("water", 4), ("mountains", 4), ("aurora", 1)]
            .map(|(tag, count)| (tag.to_string(), count))
            .into_iter()
            .collect();
        let mut listed = tags();
        order_tags(&mut listed, Some(&counts));
        assert_eq!(listed, ["Landscape", "mountains", "Water", "Aurora"]);
    }

    #[test]
    fn the_tags_heading_goes_alphabetical_then_most_used_then_back() {
        let a = SortField::TagsAlpha;
        assert_eq!(sort_after_click((SortField::Name, false), a), (SortField::TagsAlpha, false));
        assert_eq!(sort_after_click((SortField::TagsAlpha, false), a), (SortField::TagsPopular, false));
        assert_eq!(sort_after_click((SortField::TagsPopular, true), a), (SortField::TagsAlpha, false));
    }

    #[test]
    fn the_arrow_follows_the_direction_of_the_values() {
        assert!(sort_arrow_up(SortField::Name, false));
        assert!(!sort_arrow_up(SortField::Name, true));
        assert!(!sort_arrow_up(SortField::Date, false));
        assert!(sort_arrow_up(SortField::Size, true));
        assert!(!sort_arrow_up(SortField::Rating, false));
    }

    #[test]
    fn dragging_a_line_moves_width_between_neighbours() {
        let mut w = [300.0, 200.0, 124.0, 84.0, 96.0];
        drag_boundary(&mut w, 0, 1, 50.0);
        assert_eq!(w, [350.0, 150.0, 124.0, 84.0, 96.0]);
        // Neither column goes under the minimum, and the total never changes.
        drag_boundary(&mut w, 0, 1, 500.0);
        assert_eq!(w[1], LIST_MIN_COL);
        drag_boundary(&mut w, 0, 1, -5000.0);
        assert_eq!(w[0], LIST_MIN_COL);
        assert!((w.iter().sum::<f32>() - 804.0).abs() < 0.01);
    }

    #[test]
    fn dragged_widths_follow_the_window() {
        let w = [300.0, 200.0, 124.0, 84.0, 96.0];
        let total = 300.0 + 200.0 + 124.0 + 84.0 + 96.0;
        let width = LIST_PAD + LIST_THUMB_W + total + 20.0;
        assert_eq!(list_widths(width, Some(w)), w);
        // A wider window gives the extra to the name column.
        assert_eq!(list_widths(width + 100.0, Some(w))[0], 400.0);
        // The defaults leave the tags out of a narrow list.
        assert_eq!(default_list_widths(700.0)[1], 0.0);
        assert!(default_list_widths(1800.0)[1] > 0.0);
    }

    #[test]
    fn keys_move_through_the_list() {
        assert_eq!(list_step(None, 0, GridStep::Down, 5), None);
        assert_eq!(list_step(None, 10, GridStep::Down, 5), Some(0));
        assert_eq!(list_step(None, 10, GridStep::End, 5), Some(9));
        assert_eq!(list_step(Some(3), 10, GridStep::Down, 5), Some(4));
        assert_eq!(list_step(Some(0), 10, GridStep::Up, 5), Some(0));
        assert_eq!(list_step(Some(8), 10, GridStep::PageDown, 5), Some(9));
        assert_eq!(list_step(Some(8), 10, GridStep::PageUp, 5), Some(3));
        assert_eq!(list_step(Some(4), 10, GridStep::Home, 5), Some(0));
    }
}

#[cfg(test)]
mod export_menu_tests {
    use super::*;
    use crate::export::{ExportFolders, FolderChange};

    struct Harness {
        ctx: egui::Context,
        folders: ExportFolders,
        sizes: Vec<u32>,
        words: Vec<(String, Rect)>,
    }

    impl Harness {
        fn frame(&mut self, events: Vec<egui::Event>) {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0))),
                events,
                ..Default::default()
            };
            let Self { ctx, folders, sizes, .. } = self;
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| match export_size_menu(ui, "Export".into(), folders) {
                    Some(ExportChoice::Folder(change)) => folders.apply(change).unwrap(),
                    Some(ExportChoice::Size(edge)) => sizes.push(edge),
                    _ => {}
                });
            });
            self.words = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.visual_bounding_rect())),
                    _ => None,
                })
                .collect();
        }

        /// The last match, as menus are drawn over what opened them.
        fn find(&self, text: &str) -> Option<Pos2> {
            self.words.iter().rev().find(|(t, _)| t == text).map(|(_, r)| r.center())
        }

        fn hover(&mut self, text: &str) -> Pos2 {
            let pos = self.find(text).unwrap_or_else(|| panic!("{text} is not showing: {:?}", self.words));
            self.frame(vec![egui::Event::PointerMoved(pos)]);
            for _ in 0..30 {
                self.frame(vec![]);
            }
            pos
        }

        fn click(&mut self, text: &str) {
            let pos = self.hover(text);
            for pressed in [true, false] {
                let button = egui::PointerButton::Primary;
                self.frame(vec![egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() }]);
            }
            for _ in 0..30 {
                self.frame(vec![]);
            }
        }
    }

    #[test]
    fn changing_the_folder_keeps_the_export_menu_open() {
        let mut folders = ExportFolders::default();
        folders.apply(FolderChange::Add("web".into())).unwrap();
        folders.apply(FolderChange::Use("exports".into())).unwrap();
        let mut h = Harness { ctx: egui::Context::default(), folders, sizes: vec![], words: vec![] };
        for _ in 0..3 {
            h.frame(vec![]);
        }
        let size = crate::export::size_label(crate::export::EXPORT_EDGES[0]);

        h.click("Export");
        h.hover("Export folder: exports");
        let before = h.find(&size).expect("the sizes show");

        h.click("web");
        assert_eq!(h.folders.target(), "web");
        assert!(h.find("Export folder: web").is_some(), "the menu stays open and shows the new folder");
        h.click("Same folder as the photo");
        assert_eq!(h.folders.target(), "");
        assert!(h.find("Export folder: same as the photo").is_some());
        assert_eq!(h.find(&size), Some(before), "nothing moves");
        h.click("web");
        h.click("Remove \"web\" from the list");
        assert_eq!(h.folders.target(), "exports");

        // Choosing a size exports and closes the menu.
        h.click(&size);
        assert_eq!(h.sizes, [crate::export::EXPORT_EDGES[0]]);
        assert!(h.find(&size).is_none(), "the menu closes");
    }
}

fn header_checkbox_style(ui: &mut egui::Ui) {
    // An empty box would otherwise disappear into the grey header.
    let widgets = &mut ui.visuals_mut().widgets;
    for w in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active] {
        w.bg_fill = Color32::WHITE;
        w.bg_stroke = Stroke::new(1.0_f32, palette::TEXT_MUTED);
    }
}

pub fn pairing_control(ui: &mut egui::Ui, mut enabled: bool) -> bool {
    ui.scope(|ui| {
        header_checkbox_style(ui);
        ui.checkbox(&mut enabled, "Pair RAW/JPEG")
            .on_hover_text("Show matching files together. Tags, ratings, flags, moving, renaming and deleting apply to both files.")
            .changed()
    }).inner
}
