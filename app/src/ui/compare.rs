//! The Compare window: photos side by side (in rows only when one row would make them too small), each drawn at a size relative to the
//! largest one, with the details that help decide which to keep and a Delete button under each.

use crate::disk_cache::ImageTier;
use crate::image_loader::{ImageCache, LoadPriority, TextureLookup};
use crate::model::{format_bytes, PhotoItem, PhotoSource};
use crate::platform;
use crate::theme::palette;
use egui::{Color32, Rounding, Vec2};

/// Fewest photos the window compares, and the most it ever offers however big the screen.
pub const MIN_PHOTOS: usize = 2;
const ABSOLUTE_MAX_PHOTOS: usize = 12;

/// Height taken under each photo: its name, two short lines of text and the Delete button. The
/// size, format, file size and comparison sit on the picture's own corners.
const CHROME_ROW: f32 = 125.0;
const CHROME_FIXED: f32 = 90.0;
/// Space between photos, and the room each cell adds around its square.
const GAP: f32 = 8.0;
/// The margin `window_body` puts around its contents.
const BODY_MARGIN: f32 = 10.0;
const CELL_PAD: f32 = 16.0;
/// Smallest and largest edge, in points, of the square the largest photo is drawn in.
const MIN_EDGE: f32 = 220.0;
const MAX_EDGE: f32 = 900.0;
/// Photos smaller than this are too small to compare, so more photos are not offered.
const USABLE_EDGE: f32 = 250.0;

/// How the photos are laid out: `cols` across, `rows` down, each in a square of `edge` points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridLayout {
    pub cols: usize,
    pub rows: usize,
    pub edge: f32,
}

/// The screen space the window can use: the app window, and no more than the monitor it is on
/// when the system reports that. Dragging the window to another monitor changes this.
pub fn available_space(ctx: &egui::Context) -> Vec2 {
    let window = ctx.screen_rect().size();
    match ctx.input(|i| i.viewport().monitor_size) {
        Some(m) if m.x > 0.0 && m.y > 0.0 => Vec2::new(window.x.min(m.x), window.y.min(m.y)),
        _ => window,
    }
}

fn edge_for(screen: Vec2, cols: usize, rows: usize) -> f32 {
    let (c, r) = (cols.max(1) as f32, rows.max(1) as f32);
    let by_width = (screen.x * 0.94 - 30.0 - (c - 1.0) * GAP) / c - CELL_PAD;
    let by_height = (screen.y * 0.92 - CHROME_FIXED) / r - CHROME_ROW;
    by_width.min(by_height).clamp(MIN_EDGE, MAX_EDGE)
}

/// The arrangement of `photos` that gives the biggest pictures. One row is preferred, since that
/// makes the photos easiest to compare; more rows are used only when they make the photos larger.
pub fn grid_layout(screen: Vec2, photos: usize) -> GridLayout {
    let photos = photos.max(1);
    let mut best: Option<GridLayout> = None;
    for rows in 1..=photos {
        let cols = photos.div_ceil(rows);
        let rows = photos.div_ceil(cols);
        let edge = edge_for(screen, cols, rows);
        if best.map_or(true, |b| edge > b.edge + 0.5) {
            best = Some(GridLayout { cols, rows, edge });
        }
    }
    best.unwrap_or(GridLayout { cols: 1, rows: 1, edge: MIN_EDGE })
}

/// The most photos this much screen can compare while keeping each at least `USABLE_EDGE` wide.
/// A small laptop gets four or so; a large, high-resolution monitor gets up to twelve.
pub fn max_photos(screen: Vec2) -> usize {
    (MIN_PHOTOS..=ABSOLUTE_MAX_PHOTOS)
        .rev()
        .find(|&n| grid_layout(screen, n).edge >= USABLE_EDGE)
        .unwrap_or(MIN_PHOTOS)
}

/// Whether `n` selected photos can be compared on this screen.
pub fn can_compare(screen: Vec2, n: usize) -> bool {
    (MIN_PHOTOS..=max_photos(screen)).contains(&n)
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
    let layout = grid_layout(available_space(ctx), state.entries.len());
    let edge = layout.edge;
    let cell_w = edge + CELL_PAD;
    let total_w = layout.cols as f32 * cell_w + (layout.cols as f32 - 1.0) * GAP;

    egui::Window::new("Compare Photos")
        .title_bar(false)
        .frame(crate::theme::window_frame(&ctx.style()))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            // Fix the width to the photos, so the title bar does not stretch the window.
            ui.set_width(total_w + 2.0 * BODY_MARGIN);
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
                ui.spacing_mut().item_spacing = Vec2::new(0.0, GAP);
                for (row, chunk) in state.entries.chunks(layout.cols).enumerate() {
                    let first = row * layout.cols;
                    let row_w = chunk.len() as f32 * cell_w + (chunk.len() as f32 - 1.0) * GAP;
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        // A short last row sits in the middle.
                        ui.add_space(((total_w - row_w) / 2.0).max(0.0));
                        for (i, entry) in chunk.iter().enumerate() {
                            let index = first + i;
                            let scale = scales.get(index).copied().unwrap_or(1.0);
                            let is_largest = state.entries.len() > 1
                                && (scale - largest).abs() < f32::EPSILON
                                && scales.iter().filter(|s| (**s - largest).abs() < 1e-4).count() == 1;
                            ui.allocate_ui_with_layout(
                                Vec2::new(cell_w, 0.0),
                                egui::Layout::top_down(egui::Align::Center),
                                |ui| {
                                    draw_photo(ui, entry, scale, edge, is_largest, cache);
                                    ui.add_space(4.0);
                                    details(ui, entry);
                                    ui.add_space(4.0);
                                    let del = ui.add_enabled(
                                        !trash_busy,
                                        egui::Button::new(
                                            egui::RichText::new("Delete").color(Color32::WHITE),
                                        )
                                        .fill(Color32::from_rgb(0xB8, 0x3D, 0x35)),
                                    );
                                    if del
                                        .on_hover_text(format!("Move this photo to the {bin}."))
                                        .clicked()
                                    {
                                        action = Some(CompareAction::Delete(entry.photo.key.clone()));
                                    }
                                },
                            );
                            if i + 1 < chunk.len() {
                                ui.add_space(GAP);
                            }
                        }
                    });
                }
            });
        });
    action
}

/// The picture, centred in a fixed square so the details line up whatever the size.
fn draw_photo(ui: &mut egui::Ui, entry: &CompareEntry, scale: f32, edge: f32, is_largest: bool, cache: &mut ImageCache) {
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
        corner_labels(ui, square, entry, is_largest, scale);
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
    corner_labels(ui, square, entry, is_largest, scale);
}

/// Small labels on the four corners of the picture's square: pixel size top left, how it
/// compares top right, file size bottom left and format bottom right.
fn corner_labels(ui: &egui::Ui, square: egui::Rect, entry: &CompareEntry, is_largest: bool, scale: f32) {
    let p = &entry.photo;
    let size = match entry.dims {
        Some(d) => format!("{} x {}  ({})", d.0, d.1, megapixels(d)),
        None => "size unknown".to_string(),
    };
    let compared = match entry.dims {
        Some(_) if is_largest => Some("largest".to_string()),
        Some(_) if scale < 0.995 => Some(format!("{:.0}% of the largest", scale * 100.0)),
        _ => None,
    };
    let inset = 5.0;
    let chip = |text: String, anchor: egui::Align2, corner: egui::Pos2| {
        let galley = ui.painter().layout_no_wrap(text, egui::FontId::proportional(11.5), Color32::WHITE);
        let size = galley.size() + Vec2::new(10.0, 4.0);
        let min = match anchor {
            egui::Align2::LEFT_TOP => corner,
            egui::Align2::RIGHT_TOP => egui::pos2(corner.x - size.x, corner.y),
            egui::Align2::LEFT_BOTTOM => egui::pos2(corner.x, corner.y - size.y),
            _ => egui::pos2(corner.x - size.x, corner.y - size.y),
        };
        let rect = egui::Rect::from_min_size(min, size);
        ui.painter().rect_filled(rect, Rounding::same(3.0), Color32::from_black_alpha(165));
        ui.painter().galley(rect.min + Vec2::new(5.0, 2.0), galley, Color32::WHITE);
    };
    chip(size, egui::Align2::LEFT_TOP, square.left_top() + Vec2::splat(inset));
    if let Some(c) = compared {
        chip(c, egui::Align2::RIGHT_TOP, square.right_top() + Vec2::new(-inset, inset));
    }
    chip(format_bytes(p.file_size), egui::Align2::LEFT_BOTTOM, square.left_bottom() + Vec2::new(inset, -inset));
    chip(p.format_label.clone(), egui::Align2::RIGHT_BOTTOM, square.right_bottom() - Vec2::splat(inset));
}

/// The text under the picture: the name, the date, and the folder.
fn details(ui: &mut egui::Ui, entry: &CompareEntry) {
    let p = &entry.photo;
    ui.add(egui::Label::new(egui::RichText::new(&p.filename).strong().size(12.5)).truncate());
    let date = match &entry.taken {
        Some(t) => format!("Taken {t}"),
        None => format!("Modified {}", p.display_date()),
    };
    for line in [date, p.folder_name.clone()] {
        ui.add(
            egui::Label::new(egui::RichText::new(line).size(11.5).color(palette::TEXT_PRIMARY))
                .truncate(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_grows_with_the_screen_and_stays_reasonable() {
        let laptop = max_photos(Vec2::new(1440.0, 900.0));
        let hd = max_photos(Vec2::new(1920.0, 1080.0));
        let qhd = max_photos(Vec2::new(2560.0, 1440.0));
        let huge = max_photos(Vec2::new(3840.0, 2160.0));
        assert!(laptop >= MIN_PHOTOS && laptop <= hd && hd <= qhd && qhd <= huge, "{laptop} {hd} {qhd} {huge}");
        assert!(laptop >= 3, "a laptop compares at least three, got {laptop}");
        assert!(laptop < huge, "a bigger screen allows more");
        assert_eq!(huge, ABSOLUTE_MAX_PHOTOS);
        assert_eq!(max_photos(Vec2::new(300.0, 300.0)), MIN_PHOTOS);
    }

    #[test]
    fn photos_stay_in_one_row_until_that_makes_them_too_small() {
        let hd = Vec2::new(1920.0, 1080.0);
        assert_eq!(grid_layout(hd, 3), GridLayout { cols: 3, rows: 1, edge: grid_layout(hd, 3).edge });
        let big = Vec2::new(3840.0, 2160.0);
        let many = grid_layout(big, 10);
        assert!(many.rows >= 2, "ten photos wrap on a big screen: {many:?}");
        assert!(many.cols * many.rows >= 10);
        for n in MIN_PHOTOS..=max_photos(big) {
            assert!(grid_layout(big, n).edge >= USABLE_EDGE, "{n} photos too small");
        }
    }

    #[test]
    fn two_photos_get_a_window_no_wider_than_they_need() {
        let hd = Vec2::new(1920.0, 1080.0);
        let l = grid_layout(hd, 2);
        let width = 2.0 * (l.edge + CELL_PAD) + GAP;
        assert!(width < hd.x * 0.94, "the window fits the screen: {width}");
        assert!(can_compare(hd, 2) && !can_compare(hd, 1) && !can_compare(hd, 40));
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
