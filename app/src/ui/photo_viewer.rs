use crate::disk_cache::ImageTier;
use crate::image_loader::{ImageCache, LoadPriority, TextureLookup};
use crate::model::{PhotoItem, PhotoSource};
use crate::platform;
use crate::tags::{PhotoFlag, MAX_RATING};
use crate::theme::palette;
use crate::ui::library_view::fit_rect_inside;
use egui::{Color32, Pos2, Rect, Rounding, Sense, Stroke, Ui, Vec2};

pub const MIN_FILMSTRIP_HEIGHT: f32 = 76.0;
pub const MAX_FILMSTRIP_HEIGHT: f32 = 260.0;
pub const DEFAULT_FILMSTRIP_HEIGHT: f32 = 96.0;
/// Largest scale "Fit" may enlarge a small photo to (200%).
pub const MAX_FIT_SCALE: f32 = 2.0;

/// Safely clamps the bottom filmstrip height against sensible absolute bounds and the current
/// viewport height so resizing the window or changing display resolution never hides the canvas.
pub fn clamp_filmstrip_height(desired: f32, viewport_height: f32) -> f32 {
    let safe_desired = if desired.is_finite() {
        desired
    } else {
        DEFAULT_FILMSTRIP_HEIGHT
    };
    let dynamic_max = (viewport_height * 0.42)
        .max(MIN_FILMSTRIP_HEIGHT)
        .min(MAX_FILMSTRIP_HEIGHT);
    safe_desired.clamp(MIN_FILMSTRIP_HEIGHT, dynamic_max)
}

/// How fast the wheel zooms: one notch (40 points) makes the photo about 20% larger or smaller.
const WHEEL_ZOOM_PER_POINT: f32 = 0.0045;

/// Computes proportional `(thumb_w, thumb_h)` inside a filmstrip of `strip_height`.
pub fn filmstrip_thumb_dimensions(strip_height: f32) -> (f32, f32) {
    let thumb_h = (strip_height - 24.0).clamp(48.0, 224.0).round();
    let thumb_w = (thumb_h * 1.42).round();
    (thumb_w, thumb_h)
}

pub struct ViewerState {
    /// Picasa 3 normalized zoom slider in `[0.0, 1.0]` (`0x005C5ED0`, `0x00A601BC`):
    /// - `0.0` = Fit to Window (`editpanel/fit`)
    /// - `0.0..0.5` = exponential blend from Fit to 1:1 (`2^(2s) - 1`)
    /// - `0.5` = 1:1 / 100% (`editpanel/1to1`)
    /// - `0.5..=1.0` = `2^((s - 0.5) * 4.0)` up to 400% (`4.0x`)
    pub zoom_slider: f32,
    pub pan_offset: Vec2,
    pub rotation_steps: u8,
    pub show_filmstrip: bool,
    /// The sidebars and the filmstrip are hidden for now, to give the photo their room.
    pub maximized: bool,
    pub filmstrip_height: f32,
    /// When false (default browsing mode), Photo Viewer strictly renders the medium-resolution
    /// cached `Preview` tier and never loads the full-resolution original.
    /// Set to true only when the user explicitly clicks "Inspect Original".
    pub inspect_original: bool,
    /// Whether the last drawn frame showed the full-size copy.
    pub full_size_shown: bool,
    /// The JPEG of the pair whose RAW is shown in its place. Moving to another photo ends it.
    pub raw_shown_for: Option<String>,
    /// After rating or flagging a photo, move on to the next one.
    pub auto_advance: bool,
    /// Scale that "Fit" resolved to on the last drawn frame (used to label the zoom button).
    pub last_fit_scale: f32,
    /// Scale of the last drawn frame, to keep the same part of the photo in view when it changes.
    /// `None` until the photo has been drawn.
    pub drawn_scale: Option<f32>,
    /// Small photos (Fit >= 100%) show exactly 100% after the 1:1 button/key, because the slider
    /// itself only grows from Fit upward for them.
    pub exact_one_to_one: bool,
    /// Tracks the last photo index auto-scrolled into view in the horizontal filmstrip so
    /// keyboard/Prev/Next navigation centers the active photo without fighting manual scrolling.
    pub last_auto_scrolled_idx: Option<usize>,
    /// The spacebar is held down, and not for typing. Set before each frame.
    pub space_held: bool,
    /// Drags move the photo, even while an Edit tool is in use.
    pub hand: bool,
}

impl Default for ViewerState {
    fn default() -> Self {
        Self {
            zoom_slider: 0.0,
            pan_offset: Vec2::ZERO,
            rotation_steps: 0,
            show_filmstrip: true,
            maximized: false,
            filmstrip_height: DEFAULT_FILMSTRIP_HEIGHT,
            inspect_original: false,
            full_size_shown: false,
            raw_shown_for: None,
            auto_advance: false,
            last_fit_scale: 1.0,
            drawn_scale: None,
            exact_one_to_one: false,
            last_auto_scrolled_idx: None,
            space_held: false,
            hand: false,
        }
    }
}

/// The same place on screen, with nothing pointing at it, clicking it or dragging it.
fn without_pointer(response: &egui::Response) -> egui::Response {
    egui::Response {
        contains_pointer: false,
        hovered: false,
        clicked: false,
        fake_primary_click: false,
        drag_started: false,
        dragged: false,
        drag_stopped: false,
        is_pointer_button_down_on: false,
        interact_pointer_pos: None,
        ..response.clone()
    }
}

impl ViewerState {
    pub fn filmstrip_shown(&self) -> bool {
        self.show_filmstrip && !self.maximized
    }

    pub fn reset_view(&mut self) {
        self.zoom_slider = 0.0;
        self.pan_offset = Vec2::ZERO;
        self.drawn_scale = None;
        self.rotation_steps = 0;
        self.inspect_original = false;
        self.raw_shown_for = None;
        self.exact_one_to_one = false;
        self.last_auto_scrolled_idx = None;
    }

    /// Follows the spacebar, but never changes what a drag does halfway: one that began as a move
    /// stays a move until the button is let go, and one that began with a tool stays with the tool.
    fn follow_space(&mut self, pointer: &egui::PointerState) {
        if pointer.any_pressed() || !(pointer.any_down() || pointer.any_released()) {
            self.hand = self.space_held;
        }
    }

    /// Whether the RAW of the pair with this JPEG is shown instead of the JPEG.
    pub fn shows_raw_of(&self, jpeg_key: &str) -> bool {
        self.raw_shown_for.as_deref() == Some(jpeg_key)
    }

    /// Switches a pair between its JPEG and its RAW. The zoom and position stay, to compare detail.
    pub fn switch_raw(&mut self, jpeg_key: &str) {
        self.raw_shown_for = (!self.shows_raw_of(jpeg_key)).then(|| jpeg_key.to_string());
    }

    /// Returns the active image tier for the Photo Viewer.
    /// Ordinary browsing always returns `ImageTier::Preview`.
    pub fn active_tier(&self) -> ImageTier {
        if self.inspect_original || self.zoom_slider >= 0.5 {
            ImageTier::Original
        } else {
            ImageTier::Preview
        }
    }

    pub fn is_fit(&self) -> bool {
        self.zoom_slider <= 0.001
    }

    pub fn set_fit(&mut self) {
        self.inspect_original = false;
        self.exact_one_to_one = false;
        self.zoom_slider = 0.0;
        self.pan_offset = Vec2::ZERO;
    }

    pub fn set_1to1(&mut self) {
        self.inspect_original = true;
        self.exact_one_to_one = true;
        self.zoom_slider = 0.5;
    }

    /// Notes that the photo is about to be drawn at `scale`. If that is a new size, moves it so the
    /// part `around` (measured from the centre of the canvas) stays where it is. Zooming out
    /// never opens a wider gap beside an edge of the photo than there was.
    fn keep_place(&mut self, scale: f32, around: Vec2, photo: Vec2, canvas: Vec2) {
        let before = self.drawn_scale.replace(scale).unwrap_or(scale);
        if before == scale || before <= 0.0 {
            return;
        }
        let ratio = scale / before;
        // How far the photo can move each way before an edge comes into the canvas.
        let room = |scale: f32| ((photo * scale - canvas) * 0.5).max(Vec2::ZERO);
        let past_edge = (self.pan_offset.abs() - room(before)).max(Vec2::ZERO);
        let mut limit = room(scale) + past_edge;
        if ratio > 1.0 {
            limit = limit.max(self.pan_offset.abs() * ratio);
        }
        self.pan_offset = (around - (around - self.pan_offset) * ratio).clamp(-limit, limit);
    }

    pub fn step_zoom(&mut self, delta_slider: f32) {
        self.exact_one_to_one = false;
        self.zoom_slider = (self.zoom_slider + delta_slider).clamp(0.0, 1.0);
        if self.is_fit() {
            self.pan_offset = Vec2::ZERO;
        }
    }

    /// Zooms by the distance scrolled, by the same proportion at every size. The wheel's movement is
    /// spread over several frames, so a fixed step per frame would leap from Fit past 100% in one
    /// notch.
    pub fn wheel_zoom(&mut self, points: f32) {
        let fit = self.last_fit_scale;
        let target = self.effective_scale(fit) * (points * WHEEL_ZOOM_PER_POINT).exp();
        self.exact_one_to_one = false;
        self.zoom_slider = slider_for_scale(target, fit);
        if self.is_fit() {
            self.pan_offset = Vec2::ZERO;
        }
    }

    /// The copy to draw. The full-size one is asked for as soon as the photo is drawn larger than
    /// the preview, so it is usually there by 100%, and then kept until the photo fits again.
    /// Changing copies while zooming around 100% would make the picture flicker.
    fn tier_to_draw(&self, long_side_drawn: f32, preview_edge: u32, original_ready: bool) -> ImageTier {
        if !self.is_fit() && (original_ready || long_side_drawn > preview_edge as f32) {
            ImageTier::Original
        } else {
            self.active_tier()
        }
    }

    /// Computes actual pixel scale ratio from `zoom_slider` using the exact
    /// piecewise exponential formula from Picasa 3 (`0x00A601BC`..`0x00A60225`).
    pub fn effective_scale(&self, fit_scale: f32) -> f32 {
        let s = self.zoom_slider.clamp(0.0, 1.0);
        if fit_scale >= 1.0 {
            // Small photo: Fit is already at or above 100%, so the slider simply grows from Fit
            // up to 400% and never shrinks first.
            return if self.exact_one_to_one {
                1.0
            } else {
                fit_scale * (4.0 / fit_scale).powf(s)
            };
        }
        if s <= 0.0 {
            fit_scale
        } else if s < 0.5 {
            let t = 2.0_f32.powf(2.0 * s) - 1.0; // 0.0 at s=0, 1.0 at s=0.5
            let inv_fit = if fit_scale > 0.0001 {
                1.0 / fit_scale
            } else {
                1.0
            };
            let rel_to_fit = 1.0 + (inv_fit - 1.0) * t;
            fit_scale * rel_to_fit
        } else {
            2.0_f32.powf((s - 0.5) * 4.0)
        }
    }
}

/// The slider position that shows a photo at `scale`: the reverse of `effective_scale`.
fn slider_for_scale(scale: f32, fit_scale: f32) -> f32 {
    let fit = fit_scale.max(0.0001);
    let slider = if scale <= fit {
        0.0
    } else if fit >= 1.0 {
        if fit >= 4.0 { 1.0 } else { (scale / fit).ln() / (4.0 / fit).ln() }
    } else if scale < 1.0 {
        (1.0 + (scale / fit - 1.0) / (1.0 / fit - 1.0)).log2() / 2.0
    } else {
        0.5 + scale.log2() / 4.0
    };
    slider.clamp(0.0, 1.0)
}

pub enum ViewerAction {
    BackToLibrary,
    SelectIndex(usize),
    Prev,
    Next,
    ToggleRightPanel,
    FilmstripHeightChanged(f32),
    ShowInFileManager(String),
    OpenWithDefaultApp(String),
    OpenOsProperties(String),
    CopyFilePath(String),
    /// Put the photo itself on the clipboard.
    CopyImage(String),
    /// Ask for a new name for this photo.
    RenamePhoto(String),
    /// Make a virtual version of this photo.
    NewVersion(String),
    CopyEdits(String),
    PasteEdits(String),
    /// Ask to move this photo to the Trash / Recycle Bin.
    TrashPhoto(String),
    /// Save a copy of this photo with the longest side at most `edge` pixels.
    ExportPhoto { key: String, edge: u32 },
    /// Ask for a size, then save a copy of this photo at it.
    ExportPhotoCustomSize(String),
    /// Put exported photos in a subfolder named after the size, or beside the original.
    ChangeExportFolder(crate::export::FolderChange),
    RefreshThumbnail(String),
    /// Set the current photo's star rating (`0` clears it).
    SetRating(u8),
    SetFlag(PhotoFlag),
    /// Rotate the current photo by this many 90-degree clockwise steps (saved with the photo).
    RotateBy(u8),
    AutoAdvanceChanged(bool),
    /// Start the fullscreen slideshow from this photo.
    StartSlideshow,
    /// Add the current photo to an album.
    AddToAlbum(String),
    /// Ask for a name, create an album, and put the current photo in it.
    NewAlbumForCurrent,
    /// Open or close the Edit panel.
    ToggleEditor,
    /// Hold the current photo in the Photo Tray.
    HoldCurrent,
}

/// Height of the rating / flag bar along the bottom of the Photo Viewer.
const MARK_BAR_H: f32 = 34.0;

/// Draws the photo's caption as a translucent strip along the bottom of the image canvas.
fn paint_caption_overlay(ui: &Ui, canvas_rect: Rect, caption: &str) {
    let max_w = (canvas_rect.width() - 40.0).max(80.0);
    let galley = ui.painter().layout(
        caption.to_string(),
        egui::FontId::proportional(14.0),
        Color32::WHITE,
        max_w,
    );
    let size = galley.size() + Vec2::new(20.0, 10.0);
    let rect = Rect::from_center_size(
        Pos2::new(canvas_rect.center().x, canvas_rect.bottom() - size.y * 0.5 - 10.0),
        size,
    );
    let painter = ui.painter();
    painter.rect_filled(rect, 6.0, Color32::from_black_alpha(165));
    painter.galley(rect.min + Vec2::new(10.0, 5.0), galley, Color32::WHITE);
}

/// Paints a filled 5-point star (triangle fan from its center, which is valid for stars).
pub fn paint_star(painter: &egui::Painter, center: Pos2, outer: f32, color: Color32) {
    let inner = outer * 0.42;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, color);
    for i in 0..10 {
        let r = if i % 2 == 0 { outer } else { inner };
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        mesh.colored_vertex(Pos2::new(center.x + r * a.cos(), center.y + r * a.sin()), color);
    }
    for i in 0..10u32 {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % 10);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Bottom bar with clickable rating stars, Pick / Reject / Unflag buttons (each showing its
/// keyboard shortcut), and the Auto-advance checkbox. Returns the action the user triggered.
fn show_mark_bar(
    ui: &mut Ui,
    rect: Rect,
    rating: u8,
    flag: PhotoFlag,
    auto_advance: &mut bool,
) -> Option<ViewerAction> {
    let mut action = None;
    ui.painter().rect_filled(rect, Rounding::ZERO, palette::VIEWER_BAR_BG);
    let inner = Rect::from_min_max(
        Pos2::new(rect.left() + 12.0, rect.top() + 3.0),
        Pos2::new(rect.right() - 12.0, rect.bottom() - 3.0),
    );
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.horizontal_centered(|ui| {
            let muted = Color32::from_rgb(0xA8, 0xAD, 0xB5);
            let gold = Color32::from_rgb(0xF2, 0xB7, 0x2D);
            ui.label(egui::RichText::new("Rating 1-5").size(12.0).color(muted));
            for n in 1..=MAX_RATING {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                let filled = n <= rating;
                let hovered = resp.hovered();
                let col = if filled {
                    gold
                } else if hovered {
                    Color32::from_rgb(0x8A, 0x8F, 0x98)
                } else {
                    Color32::from_rgb(0x4A, 0x4E, 0x56)
                };
                paint_star(ui.painter(), r.center(), 9.5, col);
                if resp
                    .on_hover_text(format!(
                        "{} star{} (press {}). Click the current rating again to clear it.",
                        n,
                        if n == 1 { "" } else { "s" },
                        n
                    ))
                    .clicked()
                {
                    action = Some(ViewerAction::SetRating(if n == rating { 0 } else { n }));
                }
            }
            if ui
                .add(egui::Button::new(egui::RichText::new("Clear  0").size(11.5).color(muted)).frame(false))
                .on_hover_text("Remove the star rating (press 0)")
                .clicked()
            {
                action = Some(ViewerAction::SetRating(0));
            }

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(6.0);

            let flag_btn = |ui: &mut Ui, label: &str, hint: &str, active: bool, fill: Color32| {
                let btn = egui::Button::new(
                    egui::RichText::new(label).size(12.0).color(Color32::WHITE),
                )
                .fill(if active { fill } else { Color32::from_rgb(0x3B, 0x3F, 0x46) })
                .rounding(Rounding::same(4.0));
                ui.add(btn).on_hover_text(hint).clicked()
            };
            if flag_btn(
                ui,
                "Pick  P",
                "Flag as picked (press P)",
                flag == PhotoFlag::Picked,
                Color32::from_rgb(0x2E, 0x8B, 0x57),
            ) {
                action = Some(ViewerAction::SetFlag(PhotoFlag::Picked));
            }
            if flag_btn(
                ui,
                "Reject  X",
                "Flag as rejected (press X)",
                flag == PhotoFlag::Rejected,
                Color32::from_rgb(0xB0, 0x3A, 0x33),
            ) {
                action = Some(ViewerAction::SetFlag(PhotoFlag::Rejected));
            }
            if flag_btn(
                ui,
                "Unflag  U",
                "Remove the pick/reject flag (press U)",
                false,
                Color32::from_rgb(0x3B, 0x3F, 0x46),
            ) {
                action = Some(ViewerAction::SetFlag(PhotoFlag::None));
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let before = *auto_advance;
                ui.checkbox(
                    auto_advance,
                    egui::RichText::new("Auto-advance").size(12.0).color(Color32::WHITE),
                )
                .on_hover_text("Move to the next photo after rating or flagging");
                if *auto_advance != before {
                    action = Some(ViewerAction::AutoAdvanceChanged(*auto_advance));
                }
            });
        });
    });
    action
}

/// The small J, arrows, RAW switch for a pair. The file being shown is bright, the other is dim.
fn raw_switch(ui: &mut Ui, raw_shown: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(RAW_SWITCH_WIDTH, 20.0), Sense::click());
    let resp = resp.on_hover_text(if raw_shown {
        "You are looking at the RAW. Click to switch to the JPEG (J)."
    } else {
        "You are looking at the JPEG. Click to switch to the RAW (J)."
    });
    let painter = ui.painter();
    let (bright, dim) = (Color32::WHITE, Color32::from_rgb(0x8E, 0x94, 0x9D));
    let edge = if resp.hovered() { bright } else { Color32::from_rgb(0x5A, 0x60, 0x69) };
    painter.rect(rect, Rounding::same(4.0), Color32::from_rgb(0x3B, 0x3F, 0x46), Stroke::new(1.0_f32, edge));
    let font = egui::FontId::proportional(11.5);
    let y = rect.center().y;
    let (jpeg, raw) = if raw_shown { (dim, bright) } else { (bright, dim) };
    painter.text(Pos2::new(rect.left() + 7.0, y), egui::Align2::LEFT_CENTER, "J", font.clone(), jpeg);
    painter.text(Pos2::new(rect.right() - 7.0, y), egui::Align2::RIGHT_CENTER, "RAW", font, raw);
    // Drawn, because not every font has the double arrow.
    let (left, right) = (rect.left() + 18.0, rect.left() + 31.0);
    let line = Stroke::new(1.2_f32, Color32::from_rgb(0xC5, 0xCA, 0xD1));
    for (y, tip, back) in [(y - 2.5, right, -3.0), (y + 2.5, left, 3.0)] {
        painter.line_segment([Pos2::new(left, y), Pos2::new(right, y)], line);
        let head = if back < 0.0 { -2.5 } else { 2.5 };
        painter.line_segment([Pos2::new(tip + back, y + head), Pos2::new(tip, y)], line);
    }
    resp.clicked()
}

pub const MAXIMIZE_HINT: &str = "Hide the sidebars and the filmstrip, to give the photo more room (Tab). Do it again to bring them back.";

#[allow(clippy::too_many_arguments)]
/// Room the top bar's left and right groups need, not counting the filename.
const NAVIGATION_WIDTH: f32 = 390.0;
const VIEW_CONTROLS_WIDTH: f32 = 805.0;
const RAW_SWITCH_WIDTH: f32 = 70.0;

pub fn show_photo_viewer(
    ui: &mut Ui,
    photos: &[&PhotoItem],
    current_idx: usize,
    viewer: &mut ViewerState,
    right_panel_open: bool,
    cache: &mut ImageCache,
    tag_store: &crate::tags::TagStore,
    caption: &str,
    albums: &[crate::albums::AlbumSummary],
    export_folders: &crate::export::ExportFolders,
    copied_edits: Option<&str>,
    pairs: &crate::pairing::Pairs,
    raw: Option<&PhotoItem>,
    mut editor: Option<&mut crate::ui::photo_editor::PhotoEditor>,
) -> Option<ViewerAction> {
    let mut action: Option<ViewerAction> = None;

    if photos.is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(60.0);
            ui.label("No photo selected.");
            if ui.button("< Back to Library").clicked() {
                action = Some(ViewerAction::BackToLibrary);
            }
        });
        return action;
    }

    let idx = current_idx.min(photos.len() - 1);
    let photo = photos[idx];
    let mut switch_raw = false;
    let editing = editor.is_some();

    // Top Viewer Control Bar
    egui::Frame::none()
        .fill(palette::VIEWER_BAR_BG)
        .inner_margin(egui::Margin::symmetric(12.0, 7.0))
        .show(ui, |ui| {
            // One row when everything fits; otherwise the view controls move to their own row
            // (and wrap again if they must), so buttons never sit on top of each other.
            // The name of the file on screen; the switch beside it says that there are two.
            let raw_shown = viewer.shows_raw_of(&photo.key);
            let name = raw.filter(|_| raw_shown).unwrap_or(photo).filename.clone();
            let name_width = ui.fonts(|f| {
                f.layout_no_wrap(name.clone(), egui::FontId::proportional(13.0), Color32::WHITE)
                    .size()
                    .x
            });
            let switch_width = if raw.is_some() { RAW_SWITCH_WIDTH + 8.0 } else { 0.0 };
            let one_row = ui.available_width()
                >= NAVIGATION_WIDTH + switch_width + name_width + VIEW_CONTROLS_WIDTH + if editing { crate::ui::photo_editor::COMPARE_WIDTH } else { 0.0 };

            let mut navigation = |ui: &mut Ui, action: &mut Option<ViewerAction>| {
                let back_btn = egui::Button::new(
                    egui::RichText::new("< Back to Library")
                        .size(12.5)
                        .color(Color32::WHITE),
                )
                .fill(palette::ALIST_SELECTED)
                .rounding(Rounding::same(4.0));
                if ui.add(back_btn).clicked() {
                    *action = Some(ViewerAction::BackToLibrary);
                }

                ui.add_space(10.0);

                // Prev / Counter / Next
                let prev_enabled = idx > 0;
                if ui
                    .add_enabled(
                        prev_enabled,
                        egui::Button::new(egui::RichText::new("Prev").color(Color32::WHITE).size(12.0))
                            .fill(Color32::from_rgb(0x3B, 0x3F, 0x46)),
                    )
                    .on_hover_text("Previous photo (Left Arrow)")
                    .clicked()
                {
                    *action = Some(ViewerAction::Prev);
                }

                ui.label(
                    egui::RichText::new(format!("{} / {}", idx + 1, photos.len()))
                        .size(12.5)
                        .color(Color32::from_rgb(0xD5, 0xD8, 0xDC)),
                );

                let next_enabled = idx + 1 < photos.len();
                if ui
                    .add_enabled(
                        next_enabled,
                        egui::Button::new(egui::RichText::new("Next").color(Color32::WHITE).size(12.0))
                            .fill(Color32::from_rgb(0x3B, 0x3F, 0x46)),
                    )
                    .on_hover_text("Next photo (Right Arrow)")
                    .clicked()
                {
                    *action = Some(ViewerAction::Next);
                }

                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("Slideshow").color(Color32::WHITE).size(12.0))
                            .fill(Color32::from_rgb(0x3B, 0x3F, 0x46)),
                    )
                    .on_hover_text("Play the photos fullscreen, starting here")
                    .clicked()
                {
                    *action = Some(ViewerAction::StartSlideshow);
                }

                ui.add_space(10.0);
                if raw.is_some() {
                    switch_raw |= raw_switch(ui, raw_shown);
                }
                let shown = ui.add(
                    egui::Label::new(egui::RichText::new(&name).size(13.0).strong().color(Color32::WHITE))
                        .truncate(),
                );
                if pairs.visible.contains_key(&photo.key) {
                    shown.on_hover_text(crate::pairing::BOTH_FILES);
                }

            };
            let mut view_controls = |ui: &mut Ui, viewer: &mut ViewerState, action: &mut Option<ViewerAction>| {
                    // In a small window the gaps go first, so that everything stays on one line.
                    let gap = if ui.available_width() < 700.0 { 0.0 } else { 1.0 };
                    // Explicit Full-Resolution Original toggle (never enabled during ordinary browsing)
                    let orig_lbl = if viewer.inspect_original {
                        "Original (Full)"
                    } else {
                        "Inspect Original"
                    };
                    let orig_btn = egui::Button::new(
                        egui::RichText::new(orig_lbl)
                            .color(Color32::WHITE)
                            .size(12.0),
                    )
                    .fill(if viewer.inspect_original {
                        palette::BADGE_WATCH_ACTIVE
                    } else {
                        Color32::from_rgb(0x3B, 0x3F, 0x46)
                    });
                    if ui
                        .add(orig_btn)
                        .on_hover_text(
                            "Ordinary viewing uses cached medium previews. Click to explicitly load the full-resolution original.",
                        )
                        .clicked()
                    {
                        viewer.inspect_original = !viewer.inspect_original;
                    }

                    ui.add_space(6.0 * gap);

                    let edit_btn = egui::Button::new(egui::RichText::new("Edit").color(Color32::WHITE).size(12.0))
                        .fill(if editing { palette::ALIST_SELECTED } else { Color32::from_rgb(0x3B, 0x3F, 0x46) });
                    if ui.add(edit_btn)
                        .on_hover_text("Crop, light, color, effects and frames (E). Nothing is changed until you save, and the original is kept.")
                        .clicked()
                    {
                        *action = Some(ViewerAction::ToggleEditor);
                    }

                    // Right Inspector Panel toggle
                    let info_btn = egui::Button::new(
                        egui::RichText::new("Inspector").color(Color32::WHITE).size(12.0),
                    )
                    .fill(if right_panel_open {
                        palette::ALIST_SELECTED
                    } else {
                        Color32::from_rgb(0x3B, 0x3F, 0x46)
                    });
                    if ui
                        .add(info_btn)
                        .on_hover_text("Toggle collapsible Right Inspector panel (Photo Info & Tags)")
                        .clicked()
                    {
                        *action = Some(ViewerAction::ToggleRightPanel);
                    }

                    // Filmstrip toggle
                    let strip_btn = egui::Button::new(
                        egui::RichText::new("Filmstrip")
                            .color(Color32::WHITE)
                            .size(12.0),
                    )
                    .fill(if viewer.filmstrip_shown() {
                        palette::ALIST_SELECTED
                    } else {
                        Color32::from_rgb(0x3B, 0x3F, 0x46)
                    });
                    if ui.add(strip_btn).clicked() {
                        viewer.show_filmstrip = !viewer.filmstrip_shown();
                        viewer.maximized = false;
                    }

                    let max_btn = egui::Button::new(egui::RichText::new("Maximize").color(Color32::WHITE).size(12.0))
                        .fill(if viewer.maximized { palette::ALIST_SELECTED } else { Color32::from_rgb(0x3B, 0x3F, 0x46) });
                    if ui.add(max_btn).on_hover_text(MAXIMIZE_HINT).clicked() {
                        viewer.maximized = !viewer.maximized;
                        ui.ctx().request_repaint();
                    }

                    ui.add_space(8.0 * gap);

                    // Rotate CW / CCW (saved in the folder's .piccraft.json; the original is never changed)
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Rot R").color(Color32::WHITE).size(12.0),
                            )
                            .fill(Color32::from_rgb(0x3B, 0x3F, 0x46)),
                        )
                        .on_hover_text("Rotate 90° clockwise (saved for this photo)")
                        .clicked()
                    {
                        *action = Some(ViewerAction::RotateBy(1));
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Rot L").color(Color32::WHITE).size(12.0),
                            )
                            .fill(Color32::from_rgb(0x3B, 0x3F, 0x46)),
                        )
                        .on_hover_text("Rotate 90° counterclockwise (saved for this photo)")
                        .clicked()
                    {
                        *action = Some(ViewerAction::RotateBy(3));
                    }

                    ui.add_space(8.0 * gap);

                    // Zoom controls matching Picasa 3 (`0x005D1C70` & `0x00A601BC`: Fit / 1:1 / 400%)
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("+").color(Color32::WHITE))
                                .fill(Color32::from_rgb(0x3B, 0x3F, 0x46)),
                        )
                        .on_hover_text("Zoom in (+)")
                        .clicked()
                    {
                        viewer.step_zoom(0.125);
                    }

                    // Shorter when the row is tight, so that Fit doesn't end up on a line by itself.
                    let after_slider = if editor.is_some() { 245.0 } else { 165.0 };
                    ui.spacing_mut().slider_width = (ui.available_size_before_wrap().x - after_slider).clamp(40.0, 100.0);
                    if ui
                        .add(
                            egui::Slider::new(&mut viewer.zoom_slider, 0.0..=1.0)
                                // No rounding: it would pull the wheel's zoom back on every frame.
                                .show_value(false),
                        )
                        .on_hover_text("Zoom slider: Fit (left) -> 1:1 (center) -> 400% (right)")
                        .changed()
                    {
                        viewer.exact_one_to_one = false;
                        // Above Fit scale, request the Original tier so 1:1 and higher zooms
                        // use the best available source instead of scaling the medium preview.
                        viewer.inspect_original = viewer.zoom_slider >= 0.5;
                        if viewer.is_fit() {
                            viewer.set_fit();
                        }
                    }

                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("-").color(Color32::WHITE))
                                .fill(Color32::from_rgb(0x3B, 0x3F, 0x46)),
                        )
                        .on_hover_text("Zoom out (-)")
                        .clicked()
                    {
                        viewer.step_zoom(-0.125);
                    }

                    // Each button does what it says, and is lit while the photo is shown that way.
                    let scale = viewer.effective_scale(viewer.last_fit_scale);
                    let full = !viewer.is_fit() && (scale - 1.0).abs() < 0.01;
                    let zoom_btn = |label: &str, on: bool| egui::Button::new(egui::RichText::new(label).color(Color32::WHITE).size(12.0))
                        .fill(if on { palette::ALIST_SELECTED } else { Color32::from_rgb(0x3B, 0x3F, 0x46) });
                    // These stay together, on the next line when this one is full.
                    if !one_row && ui.available_size_before_wrap().x < after_slider - 47.0 { ui.end_row(); }
                    ui.add_sized(Vec2::new(40.0, 22.0), egui::Label::new(
                        egui::RichText::new(format!("{:.0}%", scale * 100.0)).size(12.0).color(Color32::from_rgb(0xD5, 0xD8, 0xDC))))
                        .on_hover_text("How large the photo is shown. 100% is one screen dot for each of its own.");
                    if ui.add(zoom_btn("1:1", full)).on_hover_text("Show the photo at full size, 100% (Z)").clicked() {
                        viewer.set_1to1();
                        viewer.inspect_original = true;
                    }
                    if ui.add(zoom_btn("Fit", viewer.is_fit())).on_hover_text("Fit the whole photo in the window (F)").clicked() {
                        viewer.set_fit();
                        viewer.inspect_original = false;
                    }
                    if let Some(editor) = editor.as_deref_mut() {
                        ui.add_space(8.0);
                        editor.compare_icons(ui);
                    }
            };

            if one_row {
                ui.horizontal(|ui| {
                    navigation(ui, &mut action);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        view_controls(ui, viewer, &mut action);
                    });
                });
            } else {
                ui.horizontal_wrapped(|ui| navigation(ui, &mut action));
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 22.0),
                    egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true),
                    |ui| view_controls(ui, viewer, &mut action),
                );
            }
        });

    if switch_raw {
        viewer.switch_raw(&photo.key);
        ui.ctx().request_repaint();
    }
    // The file on the canvas. Tags, rating, flag, rename and delete still go by the pair's JPEG.
    let pair_photo = photo;
    let photo = raw.filter(|_| viewer.shows_raw_of(&pair_photo.key)).unwrap_or(pair_photo);

    let turned = (cache.user_rotation(&photo.key) + viewer.rotation_steps) % 4;
    if let Some(editor) = editor.as_deref_mut() {
        editor.follow(photo, turned, tag_store, ui.ctx());
    }
    // A tool of the Edit panel uses clicks and drags on the photo itself.
    let tool_in_use = editor.as_ref().is_some_and(|e| e.takes_pointer());

    let full_rect = ui.available_rect_before_wrap();
    let mark_bar_top = (full_rect.bottom() - MARK_BAR_H).max(full_rect.top() + 120.0);
    let mark_bar_rect = Rect::from_min_max(
        Pos2::new(full_rect.left(), mark_bar_top),
        full_rect.max,
    );
    let total_rect = Rect::from_min_max(
        full_rect.min,
        Pos2::new(full_rect.right(), mark_bar_top),
    );
    let filmstrip_h = if viewer.filmstrip_shown() {
        clamp_filmstrip_height(viewer.filmstrip_height, total_rect.height())
    } else {
        0.0
    };
    let canvas_rect = Rect::from_min_max(
        total_rect.min,
        Pos2::new(
            total_rect.right().max(total_rect.left() + 120.0),
            (total_rect.bottom() - filmstrip_h).max(total_rect.top() + 120.0),
        ),
    );

    // Unobtrusive Left / Right Navigation Arrow Overlay Rects (sized safely across window scales
    // and checked BEFORE canvas pan/drag so clicking arrows never drags the image).
    let prev_enabled = idx > 0;
    let next_enabled = idx + 1 < photos.len();
    let compact_arrows = canvas_rect.width() < 520.0 || canvas_rect.height() < 260.0;
    let arrow_size = if compact_arrows {
        Vec2::new(34.0, 52.0)
    } else {
        Vec2::new(44.0, 68.0)
    };
    let edge_pad = if compact_arrows { 8.0 } else { 14.0 };
    let left_arrow_rect = Rect::from_center_size(
        Pos2::new(canvas_rect.left() + edge_pad + arrow_size.x * 0.5, canvas_rect.center().y),
        arrow_size,
    );
    let right_arrow_rect = Rect::from_center_size(
        Pos2::new(canvas_rect.right() - edge_pad - arrow_size.x * 0.5, canvas_rect.center().y),
        arrow_size,
    );
    let pointer_on_arrows = ui
        .input(|i| i.pointer.hover_pos())
        .map(|p| left_arrow_rect.contains(p) || right_arrow_rect.contains(p))
        .unwrap_or(false);

    // Main Photo Canvas
    let canvas_resp = ui.allocate_rect(canvas_rect, Sense::click_and_drag());
    ui.input(|i| viewer.follow_space(&i.pointer));
    let hand = viewer.hand;
    {
        let is_disk = matches!(photo.source, PhotoSource::Disk(_));
        let cur_key = photo.key.clone();
        let pair_key = pair_photo.key.clone();
        canvas_resp.context_menu(|ui| {
            ui.set_min_width(210.0);
            if ui.button("Back to Library").clicked() {
                action = Some(ViewerAction::BackToLibrary);
                ui.close_menu();
            }
            if ui
                .button(if right_panel_open {
                    "Hide Inspector Panel"
                } else {
                    "Show Inspector Panel"
                })
                .clicked()
            {
                action = Some(ViewerAction::ToggleRightPanel);
                ui.close_menu();
            }

            if is_disk
                && ui
                    .button("Copy Photo")
                    .on_hover_text("Puts the picture on the clipboard, to paste into a document or email.")
                    .clicked()
            {
                action = Some(ViewerAction::CopyImage(cur_key.clone()));
                ui.close_menu();
            }

            ui.separator();
            if let Some(choice) = crate::ui::library_view::album_pick_menu(ui, albums) {
                action = Some(match choice {
                    crate::ui::library_view::AlbumChoice::Existing(id) => ViewerAction::AddToAlbum(id),
                    crate::ui::library_view::AlbumChoice::New => ViewerAction::NewAlbumForCurrent,
                });
                ui.close_menu();
            }
            if ui.add(egui::Button::new("Hold in the Photo Tray").shortcut_text("H")).clicked() {
                action = Some(ViewerAction::HoldCurrent);
                ui.close_menu();
            }
            if is_disk {
                if ui.button("New Version").on_hover_text(crate::ui::library_view::VERSION_HINT).clicked() {
                    action = Some(ViewerAction::NewVersion(cur_key.clone()));
                    ui.close_menu();
                }
                if ui.button("Copy Edits").on_hover_text(crate::ui::library_view::COPY_EDITS_HINT).clicked() {
                    action = Some(ViewerAction::CopyEdits(cur_key.clone()));
                    ui.close_menu();
                }
                if crate::ui::library_view::paste_edits_button(ui, copied_edits, 1) {
                    action = Some(ViewerAction::PasteEdits(cur_key.clone()));
                    ui.close_menu();
                }
                let version = pair_photo.is_version();
                if ui.button(if version { "Name Version..." } else { "Rename..." }).clicked() {
                    action = Some(ViewerAction::RenamePhoto(pair_key.clone()));
                    ui.close_menu();
                }
                use crate::ui::library_view::{export_size_menu, ExportChoice};
                match export_size_menu(ui, "Export".to_string(), export_folders) {
                    Some(ExportChoice::Size(edge)) => {
                        action = Some(ViewerAction::ExportPhoto { key: cur_key.clone(), edge });
                    }
                    Some(ExportChoice::CustomSize) => {
                        action = Some(ViewerAction::ExportPhotoCustomSize(cur_key.clone()));
                    }
                    Some(ExportChoice::Folder(change)) => {
                        action = Some(ViewerAction::ChangeExportFolder(change));
                    }
                    None => {}
                }
                if ui
                    .button(platform::keys(&format!("Delete (Move to {})...", platform::trash_name())))
                    .on_hover_text("Asks first, then moves the file into the system bin. You can restore it from there.")
                    .clicked()
                {
                    action = Some(ViewerAction::TrashPhoto(pair_key.clone()));
                    ui.close_menu();
                }
            }
            ui.separator();

            if is_disk {
                if ui.button(platform::reveal_file_label()).clicked() {
                    action = Some(ViewerAction::ShowInFileManager(cur_key.clone()));
                    ui.close_menu();
                }
                if ui.button(platform::open_default_app_label()).clicked() {
                    action = Some(ViewerAction::OpenWithDefaultApp(cur_key.clone()));
                    ui.close_menu();
                }
                if ui.button("Copy File Path").clicked() {
                    action = Some(ViewerAction::CopyFilePath(cur_key.clone()));
                    ui.close_menu();
                }
                if let Some(props_lbl) = platform::os_properties_label() {
                    if ui.button(props_lbl).clicked() {
                        action = Some(ViewerAction::OpenOsProperties(cur_key.clone()));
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

            ui.separator();

            if ui
                .button(if viewer.inspect_original {
                    "Switch to Cached Preview"
                } else {
                    "Inspect Full-Resolution Original"
                })
                .clicked()
            {
                viewer.inspect_original = !viewer.inspect_original;
                ui.close_menu();
            }
            if ui.button("Refresh Thumbnail & Preview").clicked() {
                action = Some(ViewerAction::RefreshThumbnail(cur_key.clone()));
                ui.close_menu();
            }
        });
    }
    {
        let painter = ui.painter().with_clip_rect(canvas_rect);
        painter.rect_filled(canvas_rect, Rounding::ZERO, palette::VIEWER_CANVAS_BG);

        // The wheel and a double-click zoom on the pointer. Everything else zooms on the middle.
        let mut zoom_around = Vec2::ZERO;
        let from_middle = |at: Option<Pos2>| at.map_or(Vec2::ZERO, |at| at - canvas_rect.center());
        if canvas_resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                viewer.wheel_zoom(scroll);
                zoom_around = from_middle(canvas_resp.hover_pos());
            }
        }

        // Click-drag pan (suppressed while pointer is over the Prev/Next overlay arrow buttons)
        if canvas_resp.dragged() && (hand || !pointer_on_arrows && !tool_in_use) {
            viewer.pan_offset += canvas_resp.drag_delta();
        }
        if canvas_resp.double_clicked() && !pointer_on_arrows && !tool_in_use && !hand {
            if viewer.is_fit() {
                viewer.set_1to1();
                zoom_around = from_middle(canvas_resp.interact_pointer_pos());
            } else {
                viewer.set_fit();
            }
        }

        // Keep zoom geometry tied to the source image's dimensions, not the current texture
        // tier. Preview textures are much smaller than Originals; using each texture's size
        // makes the image jump in size when the Original becomes ready at 1:1.
        // The file's dimensions don't include a turn made in PicCraft.
        let source_size = cache
            .discovered_dims
            .get(&photo.key)
            .copied()
            .or(photo.dimensions)
            .map(|(w, h)| {
                if turned % 2 == 1 {
                    Vec2::new(h as f32, w as f32)
                } else {
                    Vec2::new(w as f32, h as f32)
                }
            });
        let fit_bounds = canvas_rect.shrink(20.0);
        // Fit never enlarges a photo beyond 200% so small images are not blown up soft.
        let fit_for = |size: Vec2| {
            (fit_bounds.width() / size.x.max(1.0))
                .min(fit_bounds.height() / size.y.max(1.0))
                .min(MAX_FIT_SCALE)
        };
        let steps = viewer.rotation_steps;
        let long_side_drawn = source_size.map_or(0.0, |size| {
            size.max_elem() * viewer.effective_scale(fit_for(size)) * ui.ctx().pixels_per_point()
        });
        let original_ready = cache.peek_cached_texture(photo, ImageTier::Original, steps).is_some();
        let tier = viewer.tier_to_draw(long_side_drawn, cache.preview_max_edge(), original_ready);
        let edited = editor.as_ref().and_then(|e| e.picture(source_size));
        // Edits that are kept as they are made change the photo's own picture each time. It can't be
        // seen behind the panel's, and drawing a RAW can take seconds, so that waits until it is.
        let hidden = edited.is_some() && editor.as_ref().is_some_and(|e| e.keeps_itself());
        let (mut texture, mut loading, failure) = if hidden { (None, false, None) } else {
            match cache.request_photo(photo, tier, steps, LoadPriority::Visible) {
                TextureLookup::Ready(tex) => (Some((tex.id(), tex.size_vec2())), false, None),
                TextureLookup::Loading => (None, true, None),
                TextureLookup::Failed(reason) => (None, false, Some(reason.to_string())),
            }
        };
        viewer.full_size_shown = tier == ImageTier::Original && texture.is_some();
        // Until it is ready, or if it can't be read, show the sharpest copy there is.
        if texture.is_none() {
            texture = [ImageTier::Preview, ImageTier::Thumbnail]
                .into_iter()
                .filter(|t| *t != tier && (loading || *t == ImageTier::Preview))
                .find_map(|t| cache.peek_cached_texture(photo, t, steps))
                .map(|tex| (tex.id(), tex.size_vec2()));
        }
        if let Some(picture) = &edited {
            texture = Some((picture.texture, picture.size));
            loading = false;
        }
        if let Some((id, texture_size)) = texture {
            let image_size = if edited.is_some() { texture_size } else { source_size.unwrap_or(texture_size) };
            let fit_scale = fit_for(image_size);
            viewer.last_fit_scale = fit_scale;
            let scale = viewer.effective_scale(fit_scale);
            viewer.keep_place(scale, zoom_around, image_size, canvas_rect.size());
            let draw_rect = if viewer.is_fit() {
                Rect::from_center_size(fit_bounds.center() + viewer.pan_offset, image_size * fit_scale)
            } else {
                Rect::from_center_size(canvas_rect.center() + viewer.pan_offset, image_size * scale)
            };
            let draw_rect = draw_rect.translate(editor.as_ref().map_or(Vec2::ZERO, |e| e.crop_shift()) * draw_rect.size());
            painter.rect_filled(
                draw_rect.translate(Vec2::new(3.0, 4.0)),
                Rounding::ZERO,
                Color32::from_black_alpha(90),
            );
            painter.image(
                id,
                draw_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
            if let Some(editor) = editor.as_deref_mut() {
                // The tool stays in sight, but the pointer isn't its own while the photo is moved.
                if hand {
                    editor.on_canvas(ui, &painter, draw_rect, &without_pointer(&canvas_resp));
                } else {
                    editor.on_canvas(ui, &painter, draw_rect, &canvas_resp);
                }
            }
            if hand && (canvas_resp.hovered() || canvas_resp.dragged()) {
                ui.ctx().set_cursor_icon(if canvas_resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
            }
        } else if let Some(reason) = &failure {
            painter.text(
                canvas_rect.center() - Vec2::new(0.0, 10.0),
                egui::Align2::CENTER_CENTER,
                crate::disk_cache::failure_label(reason),
                egui::FontId::proportional(15.0),
                Color32::from_rgb(0xE8, 0x9C, 0x95),
            );
            painter.text(
                canvas_rect.center() + Vec2::new(0.0, 12.0),
                egui::Align2::CENTER_CENTER,
                crate::disk_cache::failure_detail(reason),
                egui::FontId::proportional(12.0),
                Color32::from_rgb(0xB8, 0xBC, 0xC4),
            );
        }
        if loading {
            let label = match (tier, texture.is_some()) {
                (ImageTier::Original, _) => "Loading full-resolution original...",
                (_, true) => "Loading sharper preview...",
                (_, false) => "Preparing viewer preview...",
            };
            crate::ui::draw_loading_badge(
                &painter,
                canvas_rect,
                label,
                texture.is_none(),
                ui.input(|input| input.time),
            );
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
        }
    }

    // Draw & interact Left / Right Photo Viewer navigation overlay arrows above the canvas
    {
        let left_resp = ui
            .interact(
                left_arrow_rect,
                egui::Id::new("viewer_overlay_prev_btn"),
                if prev_enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            )
            .on_hover_text(if prev_enabled {
                "Previous Photo (Left Arrow)"
            } else {
                "First photo in this view"
            });
        let right_resp = ui
            .interact(
                right_arrow_rect,
                egui::Id::new("viewer_overlay_next_btn"),
                if next_enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            )
            .on_hover_text(if next_enabled {
                "Next Photo (Right Arrow)"
            } else {
                "Last photo in this view"
            });

        let draw_overlay_arrow = |rect: Rect, is_left: bool, enabled: bool, hovered: bool| {
            let p = ui.painter().with_clip_rect(canvas_rect);
            let bg = if !enabled {
                Color32::from_rgba_unmultiplied(0x18, 0x1A, 0x1E, 65)
            } else if hovered {
                Color32::from_rgba_unmultiplied(0x25, 0x64, 0x8B, 220)
            } else {
                Color32::from_rgba_unmultiplied(0x18, 0x1A, 0x1E, 145)
            };
            let border = if !enabled {
                Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 28)
            } else if hovered {
                Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 190)
            } else {
                Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 70)
            };
            let chevron_col = if !enabled {
                Color32::from_rgba_unmultiplied(0xC0, 0xC4, 0xCA, 80)
            } else {
                Color32::WHITE
            };
            p.rect_filled(rect, Rounding::same(8.0), bg);
            p.rect_stroke(rect, Rounding::same(8.0), Stroke::new(1.0_f32, border));
            let c = rect.center();
            let dx = if compact_arrows { 5.0 } else { 6.5 };
            let dy = if compact_arrows { 9.0 } else { 12.0 };
            let stroke = Stroke::new(2.4_f32, chevron_col);
            if is_left {
                p.line_segment([Pos2::new(c.x + dx * 0.5, c.y - dy), Pos2::new(c.x - dx, c.y)], stroke);
                p.line_segment([Pos2::new(c.x - dx, c.y), Pos2::new(c.x + dx * 0.5, c.y + dy)], stroke);
            } else {
                p.line_segment([Pos2::new(c.x - dx * 0.5, c.y - dy), Pos2::new(c.x + dx, c.y)], stroke);
                p.line_segment([Pos2::new(c.x + dx, c.y), Pos2::new(c.x - dx * 0.5, c.y + dy)], stroke);
            }
        };

        draw_overlay_arrow(left_arrow_rect, true, prev_enabled, left_resp.hovered());
        draw_overlay_arrow(right_arrow_rect, false, next_enabled, right_resp.hovered());

        if prev_enabled && left_resp.clicked() {
            action = Some(ViewerAction::Prev);
        } else if next_enabled && right_resp.clicked() {
            action = Some(ViewerAction::Next);
        }
    }

    // Prefetch adjacent photos' medium-resolution Previews (never Originals) at `Nearby` priority.
    if idx > 0 {
        cache.prefetch_photo(photos[idx - 1], ImageTier::Preview, LoadPriority::Nearby);
    }
    if idx + 1 < photos.len() {
        cache.prefetch_photo(photos[idx + 1], ImageTier::Preview, LoadPriority::Nearby);
    }

    // Bottom Resizable, Horizontally Virtualized Filmstrip:
    // Dragging its top boundary resizes height and scales thumbnails proportionally while
    // rendering only thumbnails overlapping the horizontal viewport.
    if viewer.filmstrip_shown() {
        const HANDLE_H: f32 = 8.0;
        const GAP_X: f32 = 8.0;
        let (thumb_w, thumb_h) = filmstrip_thumb_dimensions(filmstrip_h);
        let step_w = thumb_w + GAP_X;

        let strip_rect = Rect::from_min_max(
            Pos2::new(total_rect.left(), canvas_rect.bottom()),
            total_rect.max,
        );
        ui.painter()
            .rect_filled(strip_rect, Rounding::ZERO, palette::FILMSTRIP_BG);

        // Top resize handle with vertical resize cursor & visual grip affordance
        let handle_rect = Rect::from_min_max(
            strip_rect.left_top(),
            Pos2::new(strip_rect.right(), strip_rect.top() + HANDLE_H),
        );
        let handle_resp = ui
            .interact(
                handle_rect,
                egui::Id::new("viewer_filmstrip_resize_handle"),
                Sense::drag(),
            )
            .on_hover_text("Drag up or down to resize filmstrip");
        let handle_active = handle_resp.hovered() || handle_resp.dragged();
        if handle_active {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        let line_y = handle_rect.top() + 2.0;
        ui.painter().line_segment(
            [Pos2::new(handle_rect.left(), line_y), Pos2::new(handle_rect.right(), line_y)],
            Stroke::new(
                if handle_active { 1.8_f32 } else { 1.0_f32 },
                if handle_active {
                    palette::THUMB_SEL_OUTER
                } else {
                    Color32::from_rgb(0x40, 0x44, 0x4B)
                },
            ),
        );
        let grip = Rect::from_center_size(
            Pos2::new(handle_rect.center().x, handle_rect.center().y),
            Vec2::new(36.0, 3.0),
        );
        ui.painter().rect_filled(
            grip,
            Rounding::same(1.5),
            if handle_active {
                palette::THUMB_SEL_OUTER
            } else {
                Color32::from_rgb(0x66, 0x6C, 0x76)
            },
        );
        if handle_resp.dragged() {
            let delta_y = handle_resp.drag_delta().y;
            if delta_y.abs() > 0.0 {
                let next_h = clamp_filmstrip_height(
                    viewer.filmstrip_height - delta_y,
                    total_rect.height(),
                );
                viewer.filmstrip_height = next_h;
            }
        }
        if handle_resp.drag_stopped() {
            action = Some(ViewerAction::FilmstripHeightChanged(viewer.filmstrip_height));
        }

        let total_w = (photos.len() as f32 * step_w - GAP_X).max(thumb_w);
        let needs_scroll_to_active = viewer.last_auto_scrolled_idx != Some(idx);

        let content_rect = Rect::from_min_max(
            Pos2::new(strip_rect.left() + 6.0, strip_rect.top() + HANDLE_H + 2.0),
            Pos2::new(strip_rect.right() - 6.0, strip_rect.bottom() - 4.0),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(content_rect), |ui| {
            // No resize line below the filmstrip, so its scroll bar can stay off the thumbnails.
            ui.spacing_mut().scroll.bar_outer_margin = 0.0;
            egui::ScrollArea::horizontal()
                .id_salt("viewer_filmstrip_scroll")
                .show_viewport(ui, |ui, viewport| {
                    let (full_rect, _) =
                        ui.allocate_exact_size(Vec2::new(total_w, thumb_h), Sense::hover());

                    if needs_scroll_to_active {
                        let active_x = full_rect.left() + idx as f32 * step_w;
                        let active_rect = Rect::from_min_size(
                            Pos2::new(active_x, full_rect.top()),
                            Vec2::new(thumb_w, thumb_h),
                        );
                        ui.scroll_to_rect(active_rect, Some(egui::Align::Center));
                        viewer.last_auto_scrolled_idx = Some(idx);
                    }

                    let vis_range =
                        filmstrip_visible_range(viewport.min.x, viewport.max.x, photos.len(), step_w);

                    for i in vis_range.clone() {
                        let item = photos[i];
                        let is_cur = i == idx;
                        let x = full_rect.left() + i as f32 * step_w;
                        let thumb_rect = Rect::from_min_size(
                            Pos2::new(x, full_rect.top()),
                            Vec2::new(thumb_w, thumb_h),
                        );
                        let resp = ui.interact(
                            thumb_rect,
                            egui::Id::new(("filmstrip_thumb", i)),
                            Sense::click(),
                        );

                        let p = ui.painter();
                        p.rect_filled(
                            thumb_rect,
                            Rounding::same(2.0),
                            Color32::from_rgb(0x34, 0x37, 0x3D),
                        );
                        if let TextureLookup::Ready(tex) =
                            cache.request_photo(item, ImageTier::Thumbnail, 0, LoadPriority::Visible)
                        {
                            let fit = fit_rect_inside(thumb_rect.shrink(2.0), tex.size_vec2());
                            p.image(
                                tex.id(),
                                fit,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        }
                        let (rating, flag) = tag_store.rating_and_flag(item);
                        crate::ui::draw_photo_marks(p, thumb_rect, rating, flag);
                        if item.is_version() {
                            let badge = Rect::from_min_size(thumb_rect.right_bottom() - Vec2::new(18.0, 18.0), Vec2::splat(14.0));
                            p.rect_filled(badge, Rounding::same(3.0), crate::ui::library_view::VERSION_COLOR);
                            p.text(badge.center(), egui::Align2::CENTER_CENTER, "V", egui::FontId::proportional(10.0), Color32::WHITE);
                        }
                        if is_cur {
                            p.rect_stroke(
                                thumb_rect,
                                Rounding::same(2.0),
                                Stroke::new(2.5_f32, palette::THUMB_SEL_OUTER),
                            );
                        } else if resp.hovered() {
                            p.rect_stroke(
                                thumb_rect,
                                Rounding::same(2.0),
                                Stroke::new(1.5_f32, palette::ALIST_HOVER),
                            );
                        }
                        if resp.clicked() {
                            action = Some(ViewerAction::SelectIndex(i));
                        }
                    }

                    // Gently prefetch a few thumbnails just outside the visible filmstrip edges
                    // without ever flooding the GPU LRU cache.
                    const NEARBY_MARGIN: usize = 4;
                    let pre_start = vis_range.start.saturating_sub(NEARBY_MARGIN);
                    for i in pre_start..vis_range.start {
                        cache.prefetch_photo(photos[i], ImageTier::Thumbnail, LoadPriority::Nearby);
                    }
                    let post_end = (vis_range.end + NEARBY_MARGIN).min(photos.len());
                    for i in vis_range.end..post_end {
                        cache.prefetch_photo(photos[i], ImageTier::Thumbnail, LoadPriority::Nearby);
                    }
                });
        });
    }

    // The caption would cover the bottom of a frame or a crop.
    if !caption.trim().is_empty() && !editing {
        paint_caption_overlay(ui, canvas_rect, caption.trim());
    }

    let marks = photos.get(current_idx).map_or((0, PhotoFlag::None), |p| tag_store.rating_and_flag(p));
    if let Some(mark_action) = show_mark_bar(ui, mark_bar_rect, marks.0, marks.1, &mut viewer.auto_advance) {
        action = Some(mark_action);
    }

    action
}

/// Computes the exact range of filmstrip thumbnail indices overlapping the horizontal viewport.
fn filmstrip_visible_range(
    viewport_min_x: f32,
    viewport_max_x: f32,
    total_photos: usize,
    step_w: f32,
) -> std::ops::Range<usize> {
    if total_photos == 0 || step_w <= 0.0 || viewport_max_x <= viewport_min_x {
        return 0..0;
    }
    let start = ((viewport_min_x / step_w).floor().max(0.0) as usize).min(total_photos);
    let end = (((viewport_max_x / step_w).ceil().max(0.0) as usize) + 1).min(total_photos);
    start..end
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_wheel_zooms_evenly_through_100_percent_and_back() {
        for fit in [0.05_f32, 0.17, 0.6, 1.0, 1.7] {
            for scale in [1.01, 1.5, 3.0, 3.9].map(|k| (fit * k).min(3.99)) {
                let mut v = ViewerState::default();
                v.zoom_slider = slider_for_scale(scale, fit);
                assert!((v.effective_scale(fit) / scale - 1.0).abs() < 1e-3, "{fit} {scale}");
            }
            let mut v = ViewerState { last_fit_scale: fit, ..Default::default() };
            let mut before = v.effective_scale(fit);
            for _ in 0..60 {
                v.wheel_zoom(8.0);
                let now = v.effective_scale(fit);
                assert!(now >= before * 0.999 && now <= before * 1.04, "{fit}: {before} to {now}");
                before = now;
            }
            for _ in 0..300 { v.wheel_zoom(-8.0); }
            assert!(v.is_fit(), "{fit}");
        }
    }

    #[test]
    fn the_full_size_copy_is_kept_while_zooming_around_100_percent() {
        let mut v = ViewerState::default();
        assert_eq!(v.tier_to_draw(1000.0, 2048, true), ImageTier::Preview, "Fit uses the preview");
        v.zoom_slider = 0.3;
        assert_eq!(v.tier_to_draw(1500.0, 2048, false), ImageTier::Preview);
        assert_eq!(v.tier_to_draw(2500.0, 2048, false), ImageTier::Original, "asked for before 100%");
        for slider in [0.49, 0.51, 0.49] {
            v.zoom_slider = slider;
            assert_eq!(v.tier_to_draw(1500.0, 2048, true), ImageTier::Original);
        }
    }

    #[test]
    fn zoom_slider_never_shrinks_a_small_photo_and_still_offers_exact_1to1() {
        let mut v = ViewerState::default();
        for fit in [1.0_f32, 1.5, 2.0] {
            let mut prev = 0.0;
            for step in 0..=20 {
                v.zoom_slider = step as f32 / 20.0;
                let scale = v.effective_scale(fit);
                assert!(scale >= prev - 1e-4, "slider shrank at fit={fit} step={step}");
                prev = scale;
            }
            assert!((v.effective_scale(fit) - 4.0).abs() < 1e-3, "max zoom stays 400%");
        }
        v.set_1to1();
        assert_eq!(v.effective_scale(2.0), 1.0);
        v.step_zoom(0.125);
        assert!(v.effective_scale(2.0) > 2.0);
        // Large photos keep the original Fit -> 1:1 -> 400% mapping.
        v.set_1to1();
        assert!((v.effective_scale(0.25) - 1.0).abs() < 1e-4);
        v.set_fit();
        assert_eq!(v.effective_scale(0.25), 0.25);
    }

    use super::*;

    #[test]
    fn filmstrip_visible_range_virtualizes_large_libraries_cleanly() {
        // With 50,000 photos and a 1,000px wide strip, only ~11-12 thumbnails should be queried.
        let r0 = filmstrip_visible_range(0.0, 1000.0, 50_000, 96.0);
        assert_eq!(r0, 0..12);

        let r_mid = filmstrip_visible_range(96_000.0, 97_000.0, 50_000, 96.0);
        assert_eq!(r_mid, 1000..1012);

        let r_end = filmstrip_visible_range(4_799_500.0, 4_800_500.0, 50_000, 96.0);
        assert_eq!(r_end.end, 50_000);
        assert!(r_end.len() <= 12);

        assert_eq!(filmstrip_visible_range(0.0, 500.0, 0, 96.0), 0..0);
    }

    #[test]
    fn filmstrip_resizing_bounds_proportional_scaling_and_large_folder_virtualization() {
        // 1. Absolute min/max bounds & NaN safety.
        assert_eq!(clamp_filmstrip_height(10.0, 900.0), MIN_FILMSTRIP_HEIGHT);
        assert_eq!(clamp_filmstrip_height(999.0, 900.0), MAX_FILMSTRIP_HEIGHT);
        assert_eq!(
            clamp_filmstrip_height(f32::NAN, 900.0),
            DEFAULT_FILMSTRIP_HEIGHT
        );

        // 2. Restoring a tall persisted height onto a smaller window/display clamps safely (<= 42%).
        let clamped_small = clamp_filmstrip_height(240.0, 400.0);
        assert!(clamped_small <= 168.0 && clamped_small >= MIN_FILMSTRIP_HEIGHT);

        // 3. Increasing filmstrip height scales thumbnails proportionally.
        let (w_small, h_small) = filmstrip_thumb_dimensions(MIN_FILMSTRIP_HEIGHT);
        let (w_large, h_large) = filmstrip_thumb_dimensions(220.0);
        assert!(h_large > h_small * 2.5);
        assert!(w_large > w_small * 2.5);
        assert!(((w_large / h_large) - (w_small / h_small)).abs() < 0.08);

        // 4. Persistence round-trip via AppConfig.
        let mut cfg = crate::model::AppConfig::default();
        cfg.filmstrip_height = 178.0;
        let json = serde_json::to_string(&cfg).unwrap();
        let reloaded: crate::model::AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(reloaded.filmstrip_height, 178.0);

        // 5. Large-folder virtualization stays O(visible) even at tall filmstrip sizes (50,000 photos).
        let t0 = std::time::Instant::now();
        let step_w = w_large + 8.0;
        let vis = filmstrip_visible_range(step_w * 25_000.0, step_w * 25_000.0 + 1400.0, 50_000, step_w);
        assert!(vis.len() <= 8, "enlarged filmstrip should query even fewer visible tiles");
        assert!(t0.elapsed().as_millis() < 5);
    }
}
