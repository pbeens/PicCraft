//! The Photo Tray, in the bottom-left corner: holds photos from any folders, so they can be
//! exported or added to an album together. Holding a photo changes nothing about the file. The tray
//! is not saved, so it is empty when PicCraft starts.

use crate::disk_cache::ImageTier;
use crate::image_loader::{ImageCache, LoadPriority, TextureLookup};
use crate::model::PhotoItem;
use crate::theme::palette;
use crate::ui::library_view::{album_pick_menu, export_size_menu, fit_rect_inside, AlbumChoice, ExportChoice};
use egui::{Color32, Pos2, Rect, RichText, Rounding, Sense, Stroke, Ui, Vec2};
use std::collections::HashSet;

const CELL: Vec2 = Vec2::new(50.0, 40.0);
const GAP: f32 = 4.0;
/// Rows shown before the tray scrolls.
const MAX_ROWS: usize = 3;

pub enum TrayAction {
    /// Hold the selected photos, or the open one.
    HoldSelected,
    /// Photos were dropped on the tray.
    HoldDragged,
    Remove(String),
    Clear,
    /// Show this photo in its folder.
    Show(String),
    Export(u32),
    ExportCustomSize,
    /// Ask for a folder, and save every copy there.
    ExportToOneFolder(u32),
    ChangeExportFolder(crate::export::FolderChange),
    AddToAlbum(String),
    NewAlbum,
    Create(crate::ui::library_view::Creation),
}

/// The held photos, in the order they were added.
#[derive(Default)]
pub struct PhotoTray {
    keys: Vec<String>,
}

impl PhotoTray {
    pub fn keys(&self) -> &[String] {
        &self.keys
    }

    /// Returns how many were not held already.
    pub fn hold(&mut self, keys: &[String]) -> usize {
        let mut held: HashSet<String> = self.keys.iter().cloned().collect();
        let before = self.keys.len();
        self.keys.extend(keys.iter().filter(|k| held.insert((*k).clone())).cloned());
        self.keys.len() - before
    }

    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        self.keys.retain(|k| keep(k));
    }

    pub fn clear(&mut self) {
        self.keys.clear();
    }

    /// Follows a photo that PicCraft moved or renamed.
    pub fn moved(&mut self, old: &str, new: &str) {
        for key in self.keys.iter_mut().filter(|k| *k == old) {
            *key = new.to_string();
        }
    }
}

/// `photos` are the held photos that are in the library now, and `selected` is how many photos the
/// Hold button would add.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    photos: &[&PhotoItem],
    name_of: impl Fn(&PhotoItem) -> String,
    selected: usize,
    dragging: bool,
    albums: &[crate::albums::AlbumSummary],
    export_folders: &crate::export::ExportFolders,
    cache: &mut ImageCache,
) -> Option<TrayAction> {
    let mut action = None;
    let area = ui.max_rect();
    ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
    ui.horizontal(|ui| {
        let title = if photos.is_empty() {
            "Photo Tray".to_string()
        } else {
            format!("Photo Tray ({})", photos.len())
        };
        ui.label(RichText::new(title).size(12.5).strong().color(palette::TEXT_PRIMARY))
            .on_hover_text("Holds photos from any folders until you clear it or close PicCraft. The files stay where they are.");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !photos.is_empty()
                && ui.button("Clear").on_hover_text("Empty the tray. The photos themselves are not touched.").clicked()
            {
                action = Some(TrayAction::Clear);
            }
            if ui
                .add_enabled(selected > 0, egui::Button::new("Hold"))
                .on_hover_text("Hold the selected photos in the tray (H). You can also drag photos here.")
                .on_disabled_hover_text("Select some photos first.")
                .clicked()
            {
                action = Some(TrayAction::HoldSelected);
            }
        });
    });

    if !photos.is_empty() {
        let columns = (((ui.available_width() - 8.0 + GAP) / (CELL.x + GAP)) as usize).max(1);
        let rows = photos.len().div_ceil(columns);
        let height = rows.min(MAX_ROWS) as f32 * (CELL.y + GAP) - GAP;
        ui.spacing_mut().item_spacing.y = GAP;
        egui::ScrollArea::vertical()
            .id_salt("photo_tray_scroll")
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink([false, true])
            .show_rows(ui, CELL.y, rows, |ui, visible| {
                for row in visible {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP;
                        for photo in photos.iter().skip(row * columns).take(columns) {
                            thumbnail(ui, photo, &name_of(photo), cache, &mut action);
                        }
                    });
                }
            });
        ui.horizontal(|ui| {
            if let Some(choice) = album_pick_menu(ui, albums) {
                action = Some(match choice {
                    AlbumChoice::Existing(id) => TrayAction::AddToAlbum(id),
                    AlbumChoice::New => TrayAction::NewAlbum,
                });
            }
            ui.menu_button("Export", |ui| {
                ui.set_min_width(210.0);
                match export_size_menu(ui, "To each photo's export folder".into(), export_folders) {
                    Some(ExportChoice::Size(edge)) => action = Some(TrayAction::Export(edge)),
                    Some(ExportChoice::CustomSize) => action = Some(TrayAction::ExportCustomSize),
                    Some(ExportChoice::Folder(change)) => action = Some(TrayAction::ChangeExportFolder(change)),
                    None => {}
                }
                ui.menu_button("All to one folder", |ui| {
                    ui.label(RichText::new("Longest side").size(11.0).color(palette::TEXT_MUTED));
                    let sizes = crate::export::EXPORT_EDGES.iter().map(|&e| (e, crate::export::size_label(e)));
                    for (edge, label) in sizes.chain([(crate::export::FULL_SIZE, "100% (full size)".to_string())]) {
                        if ui.button(label).on_hover_text("Asks which folder. Nothing in it is replaced.").clicked() {
                            action = Some(TrayAction::ExportToOneFolder(edge));
                            ui.close_menu();
                        }
                    }
                });
            });
            if let Some(what) = crate::ui::library_view::create_menu(ui, photos.len()) { action = Some(TrayAction::Create(what)); }
        });
    }

    if dragging && ui.rect_contains_pointer(area) {
        ui.painter().rect_stroke(area.shrink(1.0), Rounding::same(3.0), Stroke::new(2.0_f32, palette::THUMB_SEL_OUTER));
        if ui.input(|i| i.pointer.any_released()) {
            action = Some(TrayAction::HoldDragged);
        }
    }
    action
}

fn thumbnail(ui: &mut Ui, photo: &PhotoItem, name: &str, cache: &mut ImageCache, action: &mut Option<TrayAction>) {
    let (rect, resp) = ui.allocate_exact_size(CELL, Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(2.0), Color32::from_rgb(0xDD, 0xDB, 0xD5));
    if let TextureLookup::Ready(texture) = cache.request_photo(photo, ImageTier::Thumbnail, 0, LoadPriority::Visible) {
        painter.image(
            texture.id(),
            fit_rect_inside(rect.shrink(1.0), texture.size_vec2()),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    let over = ui.rect_contains_pointer(rect);
    let remove = Rect::from_min_size(rect.right_top() - Vec2::new(16.0, 0.0), Vec2::splat(16.0));
    if over {
        let painter = ui.painter();
        painter.rect_stroke(rect, Rounding::same(2.0), Stroke::new(1.5_f32, palette::ALIST_SELECTED));
        painter.rect_filled(remove, Rounding::same(2.0), palette::ALIST_SELECTED);
        let c = remove.center();
        for d in [Vec2::new(3.0, 3.0), Vec2::new(3.0, -3.0)] {
            painter.line_segment([c - d, c + d], Stroke::new(1.6_f32, Color32::WHITE));
        }
    }
    let on_remove = resp.interact_pointer_pos().is_some_and(|p| remove.contains(p));
    if resp.clicked() {
        *action = Some(if on_remove {
            TrayAction::Remove(photo.key.clone())
        } else {
            TrayAction::Show(photo.key.clone())
        });
    }
    resp.on_hover_text(format!("{name}\n{}\n\nClick to show it in its folder. The X takes it out of the tray.", photo.folder_name));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tray_keeps_each_photo_once_and_in_order() {
        let keys = |names: &[&str]| -> Vec<String> { names.iter().map(|n| n.to_string()).collect() };
        let mut tray = PhotoTray::default();
        assert_eq!(tray.hold(&keys(&["b", "a", "b"])), 2);
        assert_eq!(tray.hold(&keys(&["a", "c"])), 1);
        assert_eq!(tray.keys(), ["b", "a", "c"]);
        tray.moved("a", "d");
        tray.retain(|k| k != "b");
        assert_eq!(tray.keys(), ["d", "c"]);
        tray.clear();
        assert!(tray.keys().is_empty());
    }
}
