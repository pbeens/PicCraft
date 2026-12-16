//! The Compare window: two to six photos side by side, each drawn at a size relative to the
//! largest one, with the details that help decide which to keep and a Delete button under each.

use crate::disk_cache::ImageTier;
use crate::image_loader::{ImageCache, LoadPriority, TextureLookup};
use crate::model::{format_bytes, PhotoItem, PhotoSource};
use crate::platform;
use crate::theme::palette;
use egui::{Color32, Rounding, Vec2};

/// Fewest and most photos the window compares.
pub const MIN_PHOTOS: usize = 2;
pub const MAX_PHOTOS: usize = 6;

/// Height taken by the title bar, the note, and the details and Delete button under a photo.
const CHROME_ROW: f32 = 215.0;
const CHROME_FIXED: f32 = 90.0;
/// Smallest and largest edge, in points, of the square the largest photo is drawn in.
const MIN_EDGE: f32 = 220.0;
const MAX_EDGE: f32 = 900.0;

/// Edge of the square the largest photo fills: as big as the window allows for this many
/// photos, using most of the screen.
pub fn box_edge(screen: Vec2, photos: usize) -> f32 {
    let cols = if photos > 3 { 3 } else { photos.max(1) } as f32;
    let rows = photos.max(1).div_ceil(3) as f32;
    let by_width = (screen.x * 0.94 - 30.0) / cols - 16.0;
    let by_height = (screen.y * 0.92 - CHROME_FIXED) / rows - CHROME_ROW;
    by_width.min(by_height).clamp(MIN_EDGE, MAX_EDGE)
}

/// One photo in the window, with the details read when it was opened.
pub struct CompareEntry {
    pub photo: PhotoItem,
    /// Pixel size as the photo is shown (after any rotation stored in the file).
    pub dims: Option<(u32, u32)>,
    /// Date the camera recorded, as `YYYY-MM-DD HH:MM`, when the file has one.
    pub taken: Option<String>,
}

/// What the user chose in the window.
pub enum CompareAction {
    Delete(String),
    Close,
}

pub struct CompareState {
    pub entries: Vec<CompareEntry>,
}

impl CompareState {
    /// Reads the file headers of the photos; cheap, as no image is decoded.
    pub fn open(photos: Vec<PhotoItem>) -> Self {
        let entries = photos
            .into_iter()
            .map(|photo| {
                let (dims, taken) = read_details(&photo);
                CompareEntry { photo, dims, taken }
            })
            .collect();
        CompareState { entries }
    }

    /// Drops photos that are no longer in the library (for example after they were deleted).
    pub fn retain_existing(&mut self, exists: impl Fn(&str) -> bool) {
        self.entries.retain(|e| exists(&e.photo.key));
    }
}

fn read_details(photo: &PhotoItem) -> (Option<(u32, u32)>, Option<String>) {
    let PhotoSource::Disk(path) = &photo.source;
    let meta = crate::embedded_keywords::extract_embedded_metadata(path);
    let raw = photo.dimensions.or_else(|| {
        image::ImageReader::open(path)
            .ok()?
            .with_guessed_format()
            .ok()?
            .into_dimensions()
            .ok()
    });
    let dims = raw.map(|(w, h)| match meta.effective_orientation_code() {
        Some(5..=8) => (h, w),
        _ => (w, h),
    });
    let taken = meta.date_taken.map(|d| d.chars().take(16).collect());
    (dims, taken)
}

/// How big each photo is drawn, as a fraction (0 to 1) of the largest one. The scale follows
/// the square root of the pixel count, so a photo with half the width and half the height is
/// drawn at half the size. Photos with an unknown size are drawn at full size.
pub fn relative_scales(dims: &[Option<(u32, u32)>]) -> Vec<f32> {
    let area = |d: &Option<(u32, u32)>| d.map(|(w, h)| w as f64 * h as f64).unwrap_or(0.0);
    let biggest = dims.iter().map(area).fold(0.0, f64::max);
    dims.iter()
        .map(|d| {
            let a = area(d);
            if biggest <= 0.0 || a <= 0.0 {
                1.0
            } else {
                (a / biggest).sqrt() as f32
            }
        })
        .collect()
}

fn megapixels(dims: (u32, u32)) -> String {
    let mp = dims.0 as f64 * dims.1 as f64 / 1_000_000.0;
    format!("{mp:.1} MP")
}

/// Draws the window. `trash_busy` disables the Delete buttons while a move is running.
pub fn show(
    ctx: &egui::Context,
    state: &CompareState,
    cache: &mut ImageCache,
    trash_busy: bool,
) -> Option<CompareAction> {
    let mut action = None;
    let dims: Vec<Option<(u32, u32)>> = state.entries.iter().map(|e| e.dims).collect();
    let scales = relative_scales(&dims);
    let bin = platform::trash_name();
    let largest = scales.iter().cloned().fold(0.0_f32, f32::max);
    let edge = box_edge(ctx.screen_rect().size(), state.entries.len());

    egui::Window::new("Compare Photos")
        .title_bar(false)
        .frame(crate::theme::window_frame(&ctx.style()))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            if crate::theme::window_title_bar(ui, "Compare Photos") {
                action = Some(CompareAction::Close);
            }
            crate::theme::window_body(ui, |ui| {
                ui.label(
                    egui::RichText::new(
                        "Each photo is drawn at its size compared with the largest one.",
                    )
                    .size(12.0)
                    .color(palette::TEXT_MUTED),
                );
                ui.add_space(6.0);
                let per_row = if state.entries.len() > 3 { 3 } else { state.entries.len().max(1) };
                for (row_no, row) in state.entries.chunks(per_row).enumerate() {
                    if row_no > 0 {
                        ui.add_space(10.0);
                    }
                    ui.horizontal_top(|ui| {
                        for (i, entry) in row.iter().enumerate() {
                            let index = row_no * per_row + i;
                            let scale = scales.get(index).copied().unwrap_or(1.0);
                            let is_largest = state.entries.len() > 1
                                && (scale - largest).abs() < f32::EPSILON
                                && scales.iter().filter(|s| (**s - largest).abs() < 1e-4).count() == 1;
                            let cell_w = edge + 16.0;
                            ui.allocate_ui_with_layout(
                                Vec2::new(cell_w, 0.0),
                                egui::Layout::top_down(egui::Align::Center),
                                |ui| {
                                    draw_photo(ui, entry, scale, edge, cache);
                                    ui.add_space(4.0);
                                    details(ui, entry, is_largest, scale);
                                    ui.add_space(4.0);
                                    let del = ui.add_enabled(
                                        !trash_busy,
                                        egui::Button::new(
                                            egui::RichText::new("Delete").color(Color32::WHITE),
                                        )
                                        .fill(Color32::from_rgb(0xB8, 0x3D, 0x35)),
                                    );
                                    if del
                                        .on_hover_text(format!(
                                            "Move this photo to the {bin}."
                                        ))
                                        .clicked()
                                    {
                                        action =
                                            Some(CompareAction::Delete(entry.photo.key.clone()));
                                    }
                                },
                            );
                            ui.add_space(8.0);
                        }
                    });
                }
            });
        });
    action
}

/// The picture, centred in a fixed square so the details line up whatever the size.
fn draw_photo(ui: &mut egui::Ui, entry: &CompareEntry, scale: f32, edge: f32, cache: &mut ImageCache) {
    let (square, _) = ui.allocate_exact_size(Vec2::splat(edge), egui::Sense::hover());
    ui.painter().rect_filled(square, Rounding::same(3.0), Color32::from_rgb(0xE8, 0xE8, 0xE8));
    let tex = match cache.request_photo(&entry.photo, ImageTier::Thumbnail, 0, LoadPriority::Visible) {
        TextureLookup::Ready(t) => Some((t.id(), t.size_vec2())),
        TextureLookup::Loading => None,
        TextureLookup::Failed(_) => None,
    };
    let Some((id, size)) = tex else {
        ui.painter().text(
            square.center(),
            egui::Align2::CENTER_CENTER,
            "Loading...",
            egui::FontId::proportional(12.0),
            palette::TEXT_MUTED,
        );
        return;
    };
    // Fit the picture's shape into the square, then shrink it by this photo's relative size.
    let fit = (edge / size.x).min(edge / size.y);
    let shown = size * fit * scale.clamp(0.05, 1.0);
    let rect = egui::Rect::from_center_size(square.center(), shown);
    ui.painter().image(
        id,
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

fn details(ui: &mut egui::Ui, entry: &CompareEntry, is_largest: bool, scale: f32) {
    let p = &entry.photo;
    ui.label(egui::RichText::new(&p.filename).strong().size(12.5));
    let mut line = |label: &str, value: String| {
        ui.label(
            egui::RichText::new(format!("{label}: {value}"))
                .size(11.5)
                .color(palette::TEXT_PRIMARY),
        );
    };
    match entry.dims {
        Some(d) => {
            line("Size", format!("{} x {} ({})", d.0, d.1, megapixels(d)));
            if is_largest {
                line("Compared", "largest".to_string());
            } else if scale < 0.995 {
                line("Compared", format!("{:.0}% of the largest", scale * 100.0));
            }
        }
        None => line("Size", "unknown".to_string()),
    }
    line("Format", p.format_label.clone());
    line("File size", format_bytes(p.file_size));
    if let Some(t) = &entry.taken {
        line("Taken", t.clone());
    }
    line("Modified", p.display_date());
    line("Folder", p.folder_name.clone());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_grows_with_the_screen_and_shrinks_for_more_photos() {
        let screen = Vec2::new(1920.0, 1080.0);
        let two = box_edge(screen, 2);
        let six = box_edge(screen, 6);
        assert!(two > 400.0, "two photos get a large box, got {two}");
        assert!(six < two);
        assert!(six >= MIN_EDGE);
        assert!(box_edge(Vec2::new(800.0, 600.0), 6) >= MIN_EDGE);
    }

    #[test]
    fn the_largest_photo_is_full_size_and_others_follow_their_dimensions() {
        let s = relative_scales(&[Some((4000, 3000)), Some((2000, 1500)), Some((4000, 3000))]);
        assert!((s[0] - 1.0).abs() < 1e-6);
        assert!((s[1] - 0.5).abs() < 1e-6, "half the width and height draws at half size");
        assert!((s[2] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn unknown_sizes_are_drawn_at_full_size() {
        assert_eq!(relative_scales(&[None, None]), vec![1.0, 1.0]);
        let s = relative_scales(&[Some((100, 100)), None]);
        assert_eq!(s, vec![1.0, 1.0]);
    }
}
