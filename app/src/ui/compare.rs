//! The Compare window: photos side by side (in rows only when one row would make them too small),
//! all drawn at the same scale, so the largest fills its box and the others are smaller by their
//! pixel size. Zooming and panning move every photo together, to look for differences. Each photo
//! has the details that help decide which to keep and a Delete button. Click a photo to select
//! it, then rate or flag it with the keys or the right-click menu.

use crate::disk_cache::ImageTier;
use crate::image_loader::{ImageCache, LoadPriority, TextureLookup};
use crate::model::{folder_keys_equal, format_bytes, PhotoItem, PhotoSource};
use crate::platform;
use crate::tags::PhotoFlag;
use crate::theme::palette;
use egui::{Color32, Rect, Rounding, Vec2};
use std::collections::HashMap;

/// Fewest photos the window compares, and the most it ever offers however big the screen.
pub const MIN_PHOTOS: usize = 2;
const ABSOLUTE_MAX_PHOTOS: usize = 12;

/// Height taken under each photo: its name, two short lines of text and the Delete button. The
/// size, format, file size and comparison sit on the picture's own corners.
const CHROME_ROW: f32 = 125.0;
const CHROME_FIXED: f32 = 128.0;
/// Space between photos, and the room each cell adds around its square.
pub(crate) const GAP: f32 = 8.0;
/// The margin `window_body` puts around its contents.
pub(crate) const BODY_MARGIN: f32 = 10.0;
pub(crate) const CELL_PAD: f32 = 16.0;
/// Smallest and largest edge, in points, of the square the largest photo is drawn in.
const MIN_EDGE: f32 = 220.0;
const MAX_EDGE: f32 = 900.0;
/// Photos smaller than this are too small to compare, so more photos are not offered.
const USABLE_EDGE: f32 = 250.0;
/// How far one press of + or - zooms.
const ZOOM_STEP: f32 = 1.25;
/// The closest zoom: four screen pixels for each photo pixel.
const MAX_SCREEN_PIXELS_PER_PHOTO_PIXEL: f32 = 4.0;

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

pub(crate) fn edge_for(screen: Vec2, cols: usize, rows: usize) -> f32 {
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

/// The longest folder name shown in full before a file name.
const MAX_SUBFOLDER_CHARS: usize = 24;

/// One photo in the window, with the details read when it was opened.
pub struct CompareEntry {
    pub photo: PhotoItem,
    /// Pixel size as the photo is shown (after any rotation stored in the file).
    pub dims: Option<(u32, u32)>,
    /// Date the camera recorded, as `YYYY-MM-DD HH:MM`, when the file has one.
    pub taken: Option<String>,
    /// The folder's name, to show before the file name, when the photo is not directly in the folder
    /// being viewed.
    pub subfolder: Option<String>,
    /// The RAW shown together with this JPEG when Compare was opened, as its key and file size.
    /// It is kept here because rating a photo can take the pair out of the list behind Compare.
    pub raw: Option<(String, u64)>,
}

/// The folder name to show before each photo's file name: for photos that are not directly in
/// `viewed`, or for all of them when no folder is being viewed and they come from several.
fn subfolder_names(photos: &[PhotoItem], viewed: Option<&str>) -> Vec<Option<String>> {
    let Some(home) = viewed.or_else(|| photos.first().map(|p| p.folder_key.as_str())) else {
        return Vec::new();
    };
    let elsewhere: Vec<bool> = photos.iter().map(|p| !folder_keys_equal(&p.folder_key, home)).collect();
    let name_all = viewed.is_none() && elsewhere.contains(&true);
    photos
        .iter()
        .zip(elsewhere)
        .map(|(p, elsewhere)| (elsewhere || name_all).then(|| p.folder_name.clone()))
        .collect()
}

/// What the user chose in the window.
pub enum CompareAction {
    Delete(String),
    /// Give the photo with this key a star rating (0 removes it) or a flag.
    Mark {
        key: String,
        rating: Option<u8>,
        flag: Option<PhotoFlag>,
    },
    Close,
}

pub struct CompareState {
    pub entries: Vec<CompareEntry>,
    /// 1.0 shows the photos fitted in their boxes; 2.0 shows them twice as big.
    pub zoom: f32,
    /// How far the photos are moved from the centre of their boxes, in points. The same for
    /// every box, so they all show the same part of their photo.
    pub pan: Vec2,
    /// Key of the photo the rating and flag keys act on, once one is clicked.
    pub selected: Option<String>,
    /// Edge of the boxes on the last frame, for zooming from the keyboard.
    pub(crate) edge: f32,
    /// Review RAW/JPEG Pairs: photos can't be selected, rated or flagged.
    review: bool,
    /// Pictures supplied by the review, by photo key, instead of the ones from the cache.
    pub(crate) own_pictures: HashMap<String, OwnPicture>,
    /// Key of the photo with the "Marked for delete" badge.
    pub(crate) marked: Option<String>,
}

pub(crate) struct OwnPicture {
    pub texture: Option<egui::TextureHandle>,
    pub loading: bool,
    pub failure: Option<String>,
}

impl CompareState {
    /// Reads the file headers of the photos; cheap, as no image is decoded. `known_dims` gives
    /// sizes PicCraft already found, for files whose header can't be read here.
    /// `viewed` is the folder being viewed, if any.
    pub fn open(
        photos: Vec<PhotoItem>,
        viewed: Option<&str>,
        known_dims: impl Fn(&str) -> Option<(u32, u32)>,
    ) -> Self {
        let subfolders = subfolder_names(&photos, viewed);
        let entries = photos
            .into_iter()
            .zip(subfolders)
            .map(|(photo, subfolder)| {
                let (dims, taken) = read_details(&photo);
                let dims = dims.or_else(|| known_dims(&photo.key));
                CompareEntry { photo, dims, taken, subfolder, raw: None }
            })
            .collect();
        CompareState { entries, ..Self::empty() }
    }

    fn empty() -> Self {
        CompareState {
            entries: Vec::new(),
            zoom: 1.0,
            pan: Vec2::ZERO,
            selected: None,
            edge: MAX_EDGE,
            review: false,
            own_pictures: HashMap::new(),
            marked: None,
        }
    }

    /// For Review RAW/JPEG Pairs, which fills in the photos itself.
    pub(crate) fn for_review() -> Self {
        CompareState { review: true, ..Self::empty() }
    }

    /// Drops photos that are no longer in the library (for example after they were deleted).
    pub fn retain_existing(&mut self, exists: impl Fn(&str) -> bool) {
        self.entries.retain(|e| exists(&e.photo.key));
        for entry in &mut self.entries {
            entry.raw.take_if(|(key, _)| !exists(key));
        }
    }

    /// The files an action on this photo reaches: the photo, and its RAW when they are a pair.
    pub fn files_of(&self, key: &str) -> Vec<String> {
        let raw = self.entries.iter().find(|e| e.photo.key == key).and_then(|e| e.raw.as_ref());
        std::iter::once(key.to_owned()).chain(raw.map(|(k, _)| k.clone())).collect()
    }

    fn dims(&self) -> Vec<Option<(u32, u32)>> {
        self.entries.iter().map(|e| e.dims).collect()
    }

    /// Back to the whole photos, fitted in their boxes.
    pub fn fit(&mut self) {
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
    }

    /// Zooms in (`factor` above 1) or out, keeping the point under `around` (measured from the
    /// centre of a box) where it is. `None` zooms around the centre.
    pub fn zoom_by(&mut self, factor: f32, around: Option<Vec2>, pixels_per_point: f32) {
        let dims = self.dims();
        let next = (self.zoom * factor).clamp(1.0, max_zoom(&dims, self.edge, pixels_per_point));
        let q = around.unwrap_or(Vec2::ZERO);
        self.pan = q - (q - self.pan) * (next / self.zoom);
        self.zoom = next;
        self.pan = clamp_pan(self.pan, self.zoom, content_extent(&dims, self.edge), self.edge);
    }

    /// Moves every photo by `delta` points.
    pub fn pan_by(&mut self, delta: Vec2) {
        let extent = content_extent(&self.dims(), self.edge);
        self.pan = clamp_pan(self.pan + delta, self.zoom, extent, self.edge);
    }

    /// Moves the selection `step` photos along, stopping at the ends. With nothing selected it
    /// starts at the first photo, or at the last when stepping back.
    fn step_selection(&mut self, step: isize) {
        let last = self.entries.len().saturating_sub(1);
        let current = self
            .entries
            .iter()
            .position(|e| Some(&e.photo.key) == self.selected.as_ref());
        let next = match current {
            Some(i) => i.saturating_add_signed(step).min(last),
            None if step < 0 => last,
            None => 0,
        };
        self.selected = self.entries.get(next).map(|e| e.photo.key.clone());
    }

    /// + and - zoom, and F fits the photos.
    pub(crate) fn zoom_keys(&mut self, ctx: &egui::Context) {
        use egui::Key;
        let ppp = ctx.pixels_per_point();
        let (zoom_in, zoom_out, fit) = ctx.input(|i| {
            let pressed = |k: Key| !i.modifiers.command && !i.modifiers.alt && i.key_pressed(k);
            (pressed(Key::Plus) || pressed(Key::Equals), pressed(Key::Minus), pressed(Key::F))
        });
        if zoom_in {
            self.zoom_by(ZOOM_STEP, None, ppp);
        } else if zoom_out {
            self.zoom_by(1.0 / ZOOM_STEP, None, ppp);
        } else if fit {
            self.fit();
        }
    }

    /// Handles the Compare keys: + and - zoom, F fits the photos, Left and Right move the
    /// selection, 0 to 5, P, X and U rate or flag the selected photo, and Esc or C closes.
    pub fn handle_keys(&mut self, ctx: &egui::Context) -> Option<CompareAction> {
        use egui::Key;
        self.zoom_keys(ctx);
        let (close, step, mark) = ctx.input(|i| {
            let plain = !i.modifiers.command && !i.modifiers.alt;
            let pressed = |k: Key| plain && i.key_pressed(k);
            let rating = [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5]
                .into_iter()
                .position(pressed)
                .map(|stars| (Some(stars as u8), None));
            let flag = [
                (Key::P, PhotoFlag::Picked),
                (Key::X, PhotoFlag::Rejected),
                (Key::U, PhotoFlag::None),
            ]
            .into_iter()
            .find(|&(k, _)| pressed(k))
            .map(|(_, f)| (None, Some(f)));
            (
                i.key_pressed(Key::Escape) || (i.modifiers.is_none() && i.key_pressed(Key::C)),
                i32::from(pressed(Key::ArrowRight)) - i32::from(pressed(Key::ArrowLeft)),
                rating.or(flag),
            )
        });
        if step != 0 {
            self.step_selection(step as isize);
        }
        if close {
            return Some(CompareAction::Close);
        }
        let (rating, flag) = mark?;
        let key = self.selected.clone()?;
        // A photo that has been deleted can no longer be marked.
        self.entries
            .iter()
            .any(|e| e.photo.key == key)
            .then_some(CompareAction::Mark { key, rating, flag })
    }
}

/// Points for each photo pixel that make the largest photo fill its box. Every photo of known
/// size is drawn at this same scale, so a photo with half the pixels across is half as wide.
pub fn shared_scale(dims: &[Option<(u32, u32)>], edge: f32) -> Option<f32> {
    let longest = dims.iter().flatten().map(|&(w, h)| w.max(h)).max()?;
    (longest > 0).then(|| edge / longest as f32)
}

/// Width and height, in points at zoom 1, that the photos cover: the widest and the tallest.
/// Photos of unknown size fill their box.
fn content_extent(dims: &[Option<(u32, u32)>], edge: f32) -> Vec2 {
    let scale = shared_scale(dims, edge);
    dims.iter().fold(Vec2::ZERO, |acc, d| {
        let size = match (d, scale) {
            (Some((w, h)), Some(k)) => Vec2::new(*w as f32, *h as f32) * k,
            _ => Vec2::splat(edge),
        };
        acc.max(size)
    })
}

/// Keeps the photos from being dragged out of their boxes: they can move only as far as the
/// zoomed photo is larger than the box.
fn clamp_pan(pan: Vec2, zoom: f32, extent: Vec2, edge: f32) -> Vec2 {
    let room = ((extent * zoom - Vec2::splat(edge)) * 0.5).max(Vec2::ZERO);
    Vec2::new(pan.x.clamp(-room.x, room.x), pan.y.clamp(-room.y, room.y))
}

/// The closest zoom: the largest photo at four screen pixels for each of its pixels.
fn max_zoom(dims: &[Option<(u32, u32)>], edge: f32, pixels_per_point: f32) -> f32 {
    match shared_scale(dims, edge) {
        Some(k) => (MAX_SCREEN_PIXELS_PER_PHOTO_PIXEL / (k * pixels_per_point)).max(1.0),
        None => 8.0,
    }
}

/// Size of a photo at zoom 1. With a known size it follows the shared scale; otherwise it fits
/// the box. The size is turned to match the picture when PicCraft shows it rotated.
pub fn base_size(dims: Option<(u32, u32)>, scale: Option<f32>, texture: Vec2, edge: f32) -> Vec2 {
    match (dims, scale) {
        (Some((w, h)), Some(k)) => {
            let (w, h) = if (w > h) != (texture.x > texture.y) && w != h && texture.x != texture.y {
                (h, w)
            } else {
                (w, h)
            };
            Vec2::new(w as f32, h as f32) * k
        }
        _ => {
            let fit = (edge / texture.x.max(1.0)).min(edge / texture.y.max(1.0));
            texture * fit
        }
    }
}

/// The copy to draw a photo from. Fitted in its box, the medium-size preview is enough unless the
/// box is bigger than it. Zoomed in at all, the original file is used, so what you see is what
/// is really in the photo.
fn tier_for(long_side: f32, preview_edge: u32, zoom: f32) -> ImageTier {
    if zoom > 1.001 || long_side > preview_edge as f32 * 1.1 {
        ImageTier::Original
    } else {
        ImageTier::Preview
    }
}

pub(crate) fn read_details(photo: &PhotoItem) -> (Option<(u32, u32)>, Option<String>) {
    let PhotoSource::Disk(path) = &photo.source;
    let meta = crate::embedded_keywords::extract_embedded_metadata(path);
    let raw = photo.dimensions.or_else(|| {
        if crate::scanner::is_raw_extension(path) {
            let bytes = std::fs::read(path).ok()?;
            let Ok(info) = craft_raw::probe_info(&bytes) else {
                return crate::disk_cache::camera_preview_dims(&bytes, &meta);
            };
            let (mut w, mut h) = info.developed_size();
            if matches!(info.orientation, craft_raw::Orientation::Rotate90 | craft_raw::Orientation::Rotate270 | craft_raw::Orientation::Transpose | craft_raw::Orientation::Transverse) {
                std::mem::swap(&mut w, &mut h);
            }
            return Some((u32::try_from(w).ok()?, u32::try_from(h).ok()?));
        }
        image::ImageReader::open(path)
            .ok()?
            .with_guessed_format()
            .ok()?
            .into_dimensions()
            .ok()
    });
    // RAW dimensions above already include sensor orientation.
    let dims = raw.map(|(w, h)| match meta.effective_orientation_code() {
        _ if crate::scanner::is_raw_extension(path) => (w, h),
        Some(5..=8) => (h, w),
        _ => (w, h),
    });
    let taken = meta.date_taken.map(|d| d.chars().take(16).collect());
    (dims, taken)
}

/// How big each photo is, as a fraction (0 to 1) of the largest one, by its width and height
/// together (the square root of the pixel count). Shown on each photo's corner.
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
    state: &mut CompareState,
    cache: &mut ImageCache,
    trash_busy: bool,
    marks: &[(u8, PhotoFlag)],
) -> Option<CompareAction> {
    let mut action = None;
    let dims = state.dims();
    let scales = relative_scales(&dims);
    let bin = platform::trash_name();
    let largest = scales.iter().cloned().fold(0.0_f32, f32::max);
    let layout = grid_layout(available_space(ctx), state.entries.len());
    let edge = layout.edge;
    state.edge = edge;
    let shared = shared_scale(&dims, edge);
    let ppp = ctx.pixels_per_point();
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
                zoom_bar(ui, state, shared, ppp, NOTE);
                ui.add_space(6.0);
                ui.spacing_mut().item_spacing = Vec2::new(0.0, GAP);
                let count = state.entries.len();
                for row in 0..count.div_ceil(layout.cols) {
                    let first = row * layout.cols;
                    let in_row = (count - first).min(layout.cols);
                    let row_w = in_row as f32 * cell_w + (in_row as f32 - 1.0) * GAP;
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        // A short last row sits in the middle.
                        ui.add_space(((total_w - row_w) / 2.0).max(0.0));
                        for i in 0..in_row {
                            let index = first + i;
                            let scale = scales.get(index).copied().unwrap_or(1.0);
                            let is_largest = count > 1
                                && (scale - largest).abs() < f32::EPSILON
                                && scales.iter().filter(|s| (**s - largest).abs() < 1e-4).count() == 1;
                            ui.allocate_ui_with_layout(
                                Vec2::new(cell_w, 0.0),
                                egui::Layout::top_down(egui::Align::Center),
                                |ui| {
                                    let mark = marks.get(index).copied().unwrap_or((0, PhotoFlag::None));
                                    if let Some(chosen) = draw_photo(
                                        ui, state, index, shared, scale, edge, is_largest, mark, cache,
                                    ) {
                                        action = Some(chosen);
                                    }
                                    let entry = &state.entries[index];
                                    ui.add_space(4.0);
                                    details(ui, entry);
                                    ui.add_space(4.0);
                                    let (label, what) = match entry.raw {
                                        Some(_) => ("Delete Both", "the JPEG and its RAW"),
                                        None => ("Delete", "this photo"),
                                    };
                                    let del = ui.add_enabled(
                                        !trash_busy,
                                        egui::Button::new(
                                            egui::RichText::new(label).color(Color32::WHITE),
                                        )
                                        .fill(Color32::from_rgb(0xB8, 0x3D, 0x35)),
                                    );
                                    if del
                                        .on_hover_text(format!("Move {what} to the {bin}."))
                                        .clicked()
                                    {
                                        action = Some(CompareAction::Delete(entry.photo.key.clone()));
                                    }
                                },
                            );
                            if i + 1 < in_row {
                                ui.add_space(GAP);
                            }
                        }
                    });
                }
            });
        });
    action
}

/// The note, the zoom buttons and how big the largest photo is shown.
pub(crate) fn zoom_bar(ui: &mut egui::Ui, state: &mut CompareState, shared: Option<f32>, ppp: f32, note: &str) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
            if ui.button("+").on_hover_text("Zoom in (+)").clicked() {
                state.zoom_by(ZOOM_STEP, None, ppp);
            }
            if ui
                .add_enabled(state.zoom > 1.0, egui::Button::new("Fit"))
                .on_hover_text("Show the whole photos (F)")
                .clicked()
            {
                state.fit();
            }
            if ui
                .add_enabled(state.zoom > 1.0, egui::Button::new("\u{2212}"))
                .on_hover_text("Zoom out (-)")
                .clicked()
            {
                state.zoom_by(1.0 / ZOOM_STEP, None, ppp);
            }
            if let Some(k) = shared {
                ui.label(
                    egui::RichText::new(format!("{:.0}%", k * state.zoom * ppp * 100.0))
                        .size(12.0)
                        .color(palette::TEXT_PRIMARY),
                )
                .on_hover_text(
                    "How big the largest photo is shown: 100% is one screen pixel for each photo pixel.",
                );
            }
            // The note takes the room left of the buttons, wrapping only if it needs to.
            let room = Vec2::new(ui.available_width(), 0.0);
            ui.allocate_ui_with_layout(room, egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.add(egui::Label::new(egui::RichText::new(note).size(12.0).color(palette::TEXT_MUTED)).wrap());
            });
        });
    });
}

/// The explanation at the top of the window.
const NOTE: &str = "Every photo is at the same scale. Scroll or press + and - to zoom, and drag to look around: \
they all move together. Click a photo, then press 1 to 5 for stars (0 removes them), P to pick, X to reject or U to unflag.";

/// The picture in a fixed square, so the details line up whatever the size. Scrolling over it
/// zooms, dragging moves the photos, and a double-click zooms in or back to fit.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_photo(
    ui: &mut egui::Ui,
    state: &mut CompareState,
    index: usize,
    shared: Option<f32>,
    scale: f32,
    edge: f32,
    is_largest: bool,
    mark: (u8, PhotoFlag),
    cache: &mut ImageCache,
) -> Option<CompareAction> {
    let (square, resp) = ui.allocate_exact_size(Vec2::splat(edge), egui::Sense::click_and_drag());
    let ppp = ui.ctx().pixels_per_point();
    if resp.hovered() {
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        // Handle wheel/trackpad scrolling as one signal. Combining it with egui's pinch zoom
        // multiplier can apply the same gesture twice on precision touchpads. A small linear
        // step also keeps a burst of high-resolution wheel events from jumping across 1:1.
        let factor = (1.0 + scroll / 2400.0).clamp(0.96, 1.04);
        if (factor - 1.0).abs() > 1e-4 {
            let around = resp.hover_pos().map(|p| p - square.center());
            state.zoom_by(factor, around, ppp);
        }
    }
    if resp.dragged() {
        state.pan_by(resp.drag_delta());
    }
    let key = state.entries[index].photo.key.clone();
    if !state.review && (resp.clicked() || resp.secondary_clicked()) {
        state.selected = Some(key.clone());
    }
    let mut action = None;
    if !state.review { resp.context_menu(|ui| {
        let mut choose = |ui: &mut egui::Ui, label: String, rating, flag| {
            if ui.button(label).clicked() {
                action = Some(CompareAction::Mark { key: key.clone(), rating, flag });
                ui.close_menu();
            }
        };
        for r in 1..=5u8 {
            choose(ui, format!("{} {r}", "★".repeat(r as usize)), Some(r), None);
        }
        choose(ui, "Clear rating (0)".to_string(), Some(0), None);
        ui.separator();
        for (label, flag) in [
            ("Pick (P)", PhotoFlag::Picked),
            ("Reject (X)", PhotoFlag::Rejected),
            ("Unflag (U)", PhotoFlag::None),
        ] {
            choose(ui, label.to_string(), None, Some(flag));
        }
    }); }
    if resp.double_clicked() {
        if state.zoom > 1.0 {
            state.fit();
        } else {
            let around = resp.interact_pointer_pos().map(|p| p - square.center());
            state.zoom_by(2.5, around, ppp);
        }
    }
    if state.zoom > 1.0 {
        let icon = if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab };
        resp.on_hover_cursor(icon);
    }

    let painter = ui.painter().with_clip_rect(square);
    painter.rect_filled(square, Rounding::same(3.0), Color32::from_rgb(0xE8, 0xE8, 0xE8));
    let entry = &state.entries[index];
    let long_side = match (entry.dims, shared) {
        (Some((w, h)), Some(k)) => w.max(h) as f32 * k * state.zoom * ppp,
        _ => edge * state.zoom * ppp,
    };
    let tier = tier_for(long_side, cache.preview_max_edge(), state.zoom);
    let mut failure = None;
    let own = state.own_pictures.get(&entry.photo.key);
    let requested = match own {
        Some(own) => {
            failure = own.failure.clone();
            if own.loading { TextureLookup::Loading } else { TextureLookup::Failed("") }
        }
        None => cache.request_photo(&entry.photo, tier, 0, LoadPriority::Visible),
    };
    let loading = matches!(&requested, TextureLookup::Loading);
    let tex = match requested {
        TextureLookup::Ready(t) => Some((t.id(), t.size_vec2())),
        _ if own.is_some() => own.and_then(|o| o.texture.as_ref()).map(|t| (t.id(), t.size_vec2())),
        _ => {
            // Show a less sharp copy while the sharper one loads.
            let lower = [ImageTier::Preview, ImageTier::Thumbnail]
                .into_iter()
                .filter(|t| *t != tier)
                .find_map(|t| cache.peek_cached_texture(&entry.photo, t, 0))
                .map(|t| (t.id(), t.size_vec2()));
            if lower.is_none() {
                if let TextureLookup::Failed(reason) =
                    cache.request_photo(&entry.photo, ImageTier::Thumbnail, 0, LoadPriority::Visible)
                {
                    failure = Some(reason.to_string());
                }
            }
            lower
        }
    };
    let Some((id, size)) = tex else {
        if let Some(reason) = failure.as_deref() {
            painter.text(
                square.center(),
                egui::Align2::CENTER_CENTER,
                crate::disk_cache::failure_label(reason),
                egui::FontId::proportional(12.0),
                palette::TEXT_MUTED,
            );
        } else {
            crate::ui::draw_loading_badge(
                &painter,
                square,
                "Loading image...",
                true,
                ui.input(|input| input.time),
            );
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
        }
        decorate(ui, square, entry, is_largest, scale, mark, state.selected.as_ref(), state.marked.as_ref());
        return action;
    };
    let shown = base_size(entry.dims, shared, size, edge) * state.zoom;
    let rect = Rect::from_center_size(square.center() + state.pan, shown);
    painter.image(
        id,
        rect,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    if loading {
        let label = if tier == ImageTier::Original {
            "Loading full-resolution image..."
        } else {
            "Loading sharper preview..."
        };
        crate::ui::draw_loading_badge(
            &painter,
            square,
            label,
            false,
            ui.input(|input| input.time),
        );
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
    }
    decorate(ui, square, entry, is_largest, scale, mark, state.selected.as_ref(), state.marked.as_ref());
    action
}

/// Everything drawn over the picture: the corner labels, the rating and flag, and the outline
/// of the selected photo.
fn decorate(
    ui: &egui::Ui,
    square: Rect,
    entry: &CompareEntry,
    is_largest: bool,
    scale: f32,
    (stars, flag): (u8, PhotoFlag),
    selected: Option<&String>,
    marked: Option<&String>,
) {
    corner_labels(ui, square, entry, is_largest, scale);
    if stars > 0 || flag != PhotoFlag::None {
        let (word, fill) = match flag {
            PhotoFlag::Picked => ("Picked", Color32::from_rgb(0x2E, 0x8B, 0x57)),
            PhotoFlag::Rejected => ("Rejected", Color32::from_rgb(0xB0, 0x3A, 0x33)),
            PhotoFlag::None => ("", Color32::from_black_alpha(200)),
        };
        let text = format!("{word} {}", "★".repeat(stars as usize)).trim().to_string();
        let galley = ui.painter().layout_no_wrap(text, egui::FontId::proportional(11.5), Color32::WHITE);
        let size = galley.size() + Vec2::new(10.0, 4.0);
        // At the bottom, between the file size and the format.
        let min = egui::pos2(square.center().x - size.x / 2.0, square.bottom() - 5.0 - size.y);
        let chip = Rect::from_min_size(min, size);
        ui.painter().rect_filled(chip, Rounding::same(4.0), fill);
        ui.painter().galley(chip.min + Vec2::new(5.0, 2.0), galley, Color32::WHITE);
    }
    if marked == Some(&entry.photo.key) {
        let red = Color32::from_rgb(0xB8, 0x3D, 0x35);
        let text = ui.painter().layout_no_wrap(
            "Marked for delete".into(), egui::FontId::proportional(14.0), Color32::WHITE);
        let size = text.size() + Vec2::new(16.0, 8.0);
        let chip = Rect::from_min_size(
            egui::pos2(square.center().x - size.x / 2.0, square.top() + 30.0), size);
        ui.painter().rect_filled(chip, Rounding::same(4.0), red);
        ui.painter().galley(chip.min + Vec2::new(8.0, 4.0), text, Color32::WHITE);
        ui.painter().rect_stroke(square, Rounding::same(3.0), egui::Stroke::new(4.0_f32, red));
    }
    if selected == Some(&entry.photo.key) {
        ui.painter().rect_stroke(
            square,
            Rounding::same(3.0),
            egui::Stroke::new(4.0_f32, palette::THUMB_SEL_OUTER),
        );
    }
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
    // A pair shows what deleting it would free.
    let bytes = p.file_size + entry.raw.as_ref().map_or(0, |(_, size)| *size);
    let format = if entry.raw.is_some() { "J+RAW".to_string() } else { p.format_label.clone() };
    chip(format_bytes(bytes), egui::Align2::LEFT_BOTTOM, square.left_bottom() + Vec2::new(inset, -inset));
    chip(format, egui::Align2::RIGHT_BOTTOM, square.right_bottom() - Vec2::splat(inset));
}

/// The text under the picture: the name, the date, and the folder if it isn't with the name.
pub(crate) fn details(ui: &mut egui::Ui, entry: &CompareEntry) {
    let p = &entry.photo;
    let filename = crate::pairing::pair_name(&p.filename, entry.raw.as_ref().map(|(key, _)| key.as_str()));
    let name = match &entry.subfolder {
        // A very long folder name is shortened, so the file name still shows.
        Some(folder) if folder.chars().count() > MAX_SUBFOLDER_CHARS => {
            let start: String = folder.chars().take(MAX_SUBFOLDER_CHARS - 1).collect();
            format!("{}… / {}", start.trim_end(), filename)
        }
        Some(folder) => format!("{folder} / {filename}"),
        None => filename,
    };
    ui.add(egui::Label::new(egui::RichText::new(name).strong().size(12.5)).truncate());
    let date = match &entry.taken {
        Some(t) => format!("Taken {t}"),
        None => format!("Modified {}", p.display_date()),
    };
    let folder = entry.subfolder.is_none().then(|| p.folder_name.clone());
    for line in std::iter::once(date).chain(folder) {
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
    fn c_and_esc_close_the_window() {
        for key in [egui::Key::C, egui::Key::Escape] {
            let ctx = egui::Context::default();
            let mut state = CompareState::open(Vec::new(), None, |_| None);
            let input = egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
                ..Default::default()
            };
            let mut close = false;
            let _ = ctx.run(input, |ctx| {
                close = matches!(state.handle_keys(ctx), Some(CompareAction::Close));
            });
            assert!(close, "{key:?} should close Compare");
        }
    }

    #[test]
    fn the_note_is_one_line_on_a_wide_window_and_wraps_on_a_narrow_one() {
        let height = |width: f32| {
            let ctx = egui::Context::default();
            let mut state = zoom_state(&[(400, 300)]);
            let mut used = Vec2::ZERO;
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let top = egui::Rect::from_min_size(ui.cursor().min, Vec2::new(width, 400.0));
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(top));
                    zoom_bar(&mut child, &mut state, Some(1.0), 1.0, NOTE);
                    used = child.min_rect().size();
                });
            });
            assert!(used.x <= width + 1.0, "no wider than the window: {used:?}");
            used.y
        };
        let (wide, narrow) = (height(1500.0), height(600.0));
        assert!(wide < 26.0, "one line, got {wide}");
        assert!(narrow > wide + 10.0, "wraps, got {narrow} and {wide}");
    }

    fn press(state: &mut CompareState, key: egui::Key) -> Option<CompareAction> {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
            ..Default::default()
        };
        let mut action = None;
        let _ = ctx.run(input, |ctx| action = state.handle_keys(ctx));
        action
    }

    #[test]
    fn rating_and_flag_keys_act_on_the_selected_photo_only() {
        use egui::Key;
        let mut s = zoom_state(&[(400, 300), (400, 300)]);
        s.entries[0].photo.key = "a".into();
        s.entries[1].photo.key = "b".into();
        assert!(press(&mut s, Key::Num3).is_none(), "nothing is selected yet");
        press(&mut s, Key::ArrowRight);
        press(&mut s, Key::ArrowRight);
        press(&mut s, Key::ArrowRight);
        assert_eq!(s.selected.as_deref(), Some("b"), "stops at the last photo");
        for (key, want) in [
            (Key::Num0, (Some(0), None)),
            (Key::Num5, (Some(5), None)),
            (Key::P, (None, Some(PhotoFlag::Picked))),
            (Key::X, (None, Some(PhotoFlag::Rejected))),
            (Key::U, (None, Some(PhotoFlag::None))),
        ] {
            match press(&mut s, key) {
                Some(CompareAction::Mark { key: k, rating, flag }) => {
                    assert_eq!((k.as_str(), rating, flag), ("b", want.0, want.1));
                }
                _ => panic!("{key:?} should mark the photo"),
            }
        }
        s.entries.pop();
        assert!(press(&mut s, Key::P).is_none(), "the selected photo is gone");
    }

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

    #[test]
    fn every_photo_is_drawn_at_the_same_scale_so_the_largest_is_largest() {
        let dims = [Some((1000, 750)), Some((4000, 3000)), Some((3000, 4000))];
        let k = shared_scale(&dims, 800.0).unwrap();
        let tex = |w: f32, h: f32| Vec2::new(w, h);
        let small = base_size(dims[0], Some(k), tex(320.0, 240.0), 800.0);
        let big = base_size(dims[1], Some(k), tex(320.0, 240.0), 800.0);
        let tall = base_size(dims[2], Some(k), tex(240.0, 320.0), 800.0);
        assert_eq!(big, Vec2::new(800.0, 600.0), "the largest fills its box");
        assert_eq!(small, Vec2::new(200.0, 150.0), "a quarter of the width is a quarter as wide");
        assert_eq!(tall, Vec2::new(600.0, 800.0));
    }

    #[test]
    fn a_photo_turned_in_piccraft_keeps_its_size_but_follows_the_picture() {
        let turned = base_size(Some((4000, 3000)), Some(0.2), Vec2::new(240.0, 320.0), 800.0);
        assert_eq!(turned, Vec2::new(600.0, 800.0));
    }

    #[test]
    fn photos_of_unknown_size_fit_their_box() {
        let s = base_size(None, Some(0.2), Vec2::new(320.0, 160.0), 800.0);
        assert_eq!(s, Vec2::new(800.0, 400.0));
    }

    #[test]
    fn photos_from_subfolders_are_named_with_their_folder() {
        let photo = |folder: &str| {
            let mut p = zoom_state(&[(10, 10)]).entries.remove(0).photo;
            p.folder_key = format!("D:/Pictures/{folder}").trim_end_matches('/').to_string();
            p.folder_name = folder.rsplit('/').next().unwrap().to_string();
            p
        };
        let names = |folders: &[&str], viewed: Option<&str>| {
            let photos: Vec<PhotoItem> = folders.iter().map(|f| photo(f)).collect();
            subfolder_names(&photos, viewed).into_iter().map(|n| n.unwrap_or_default()).collect::<Vec<_>>()
        };
        // Only the folder's own name, however deep it is, and only for photos not in the folder viewed.
        assert_eq!(names(&["", "Trip", "Trip/Day 2"], Some("D:/Pictures")), ["", "Trip", "Day 2"]);
        assert_eq!(names(&["Trip", "Trip"], Some("D:/Pictures")), ["Trip", "Trip"]);
        assert_eq!(names(&["Trip", "Trip"], Some("D:/Pictures/Trip")), ["", ""]);
        // In All Photos, an album or a tag: only when they come from different folders.
        assert_eq!(names(&["Trip", "Home"], None), ["Trip", "Home"]);
        assert_eq!(names(&["Trip", "Trip"], None), ["", ""]);
    }

    fn zoom_state(dims: &[(u32, u32)]) -> CompareState {
        let entries = dims
            .iter()
            .map(|&d| CompareEntry {
                photo: PhotoItem {
                    key: String::new(),
                    source: PhotoSource::Disk(std::path::PathBuf::new()),
                    filename: String::new(),
                    folder_key: String::new(),
                    folder_name: String::new(),
                    file_size: 0,
                    modified_secs: 0,
                    format_label: String::new(),
                    dimensions: Some(d),
                },
                dims: Some(d),
                taken: None,
                subfolder: None,
                raw: None,
            })
            .collect();
        CompareState { entries, edge: 800.0, ..CompareState::empty() }
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer_still() {
        let mut s = zoom_state(&[(4000, 3000), (2000, 1500)]);
        let pointer = Vec2::new(200.0, 100.0);
        let before = (pointer - s.pan) / s.zoom;
        s.zoom_by(2.0, Some(pointer), 1.0);
        let after = (pointer - s.pan) / s.zoom;
        assert!((before - after).length() < 1e-3, "{before:?} vs {after:?}");
        assert_eq!(s.zoom, 2.0);
    }

    #[test]
    fn zoom_stays_between_fit_and_four_pixels_per_photo_pixel() {
        let mut s = zoom_state(&[(4000, 3000), (2000, 1500)]);
        s.zoom_by(0.5, None, 1.0);
        assert_eq!(s.zoom, 1.0, "never smaller than fit");
        s.zoom_by(1000.0, None, 1.0);
        // 800 points for 4000 pixels is 0.2; four pixels per photo pixel is zoom 20.
        assert!((s.zoom - 20.0).abs() < 1e-3, "got {}", s.zoom);
        s.fit();
        assert_eq!((s.zoom, s.pan), (1.0, Vec2::ZERO));
    }

    #[test]
    fn photos_cannot_be_dragged_out_of_their_boxes() {
        let mut s = zoom_state(&[(4000, 3000)]);
        s.pan_by(Vec2::new(500.0, 500.0));
        assert_eq!(s.pan, Vec2::ZERO, "at fit the photo doesn't move");
        s.zoom_by(2.0, None, 1.0);
        s.pan_by(Vec2::new(5000.0, -5000.0));
        // Zoomed twice, the photo is 1600 x 1200 in an 800 box: 400 and 200 to spare each way.
        assert_eq!(s.pan, Vec2::new(400.0, -200.0));
    }

    #[test]
    fn the_original_is_used_once_zoomed_or_when_the_preview_is_too_small() {
        assert_eq!(tier_for(900.0, 2048, 1.0), ImageTier::Preview);
        assert_eq!(tier_for(4000.0, 2048, 1.0), ImageTier::Original);
        assert_eq!(tier_for(900.0, 2048, 1.25), ImageTier::Original, "any zoom shows the original");
    }
}
