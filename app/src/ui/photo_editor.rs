//! The Edit panel of the Photo Viewer, laid out like Picasa's: Basic Fixes, Tuning and Effects.
//!
//! This is a demonstration. Edits live in memory, are drawn on the preview-size copy of the photo,
//! and go when the person moves to another photo. Nothing here writes to a file, and Export and
//! Copy Photo keep using the original.

use crate::disk_cache::{DiskCache, ImageTier, PhotoDescriptor};
use crate::model::PhotoItem;
use crate::photo_edit::{render, Edits, Effect, Fix, FixKind, Frame, FrameStyle, Pixels};
use crate::theme::palette;
use egui::{Color32, ColorImage, Key, Pos2, Rect, RichText, Rounding, Sense, Stroke, TextureHandle, Ui, Vec2};
use std::sync::{mpsc, Arc, Condvar, Mutex};

pub const PANEL_WIDTH: f32 = 268.0;
pub const NOTICE: &str = "Demo: edits are not saved";
const NOTICE_MORE: &str = "They go when you leave this photo. Your file is never changed.";
const SMALL_EDGE: usize = 200;
/// How close to a crop corner or edge counts as on it.
const GRAB: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Basic,
    Tuning,
    Effects,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    None,
    Crop,
    RedEye,
    Retouch,
}

/// Width over height, or `None` to keep the shape free. `Original` is the photo's own shape.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    Free,
    Original,
    Ratio(f32, f32),
}

const SHAPES: [(&str, Shape); 7] = [
    ("Any shape", Shape::Free),
    ("Same as the photo", Shape::Original),
    ("Square", Shape::Ratio(1.0, 1.0)),
    ("4 x 6", Shape::Ratio(6.0, 4.0)),
    ("5 x 7", Shape::Ratio(7.0, 5.0)),
    ("8 x 10", Shape::Ratio(10.0, 8.0)),
    ("16 x 9", Shape::Ratio(16.0, 9.0)),
];

/// What a drag on the crop does.
#[derive(Debug, Clone, Copy)]
enum CropDrag {
    /// The corner that stays, from 0 to 1.
    From([f32; 2]),
    /// One edge: left, top, right, bottom.
    Edge(usize),
    Move { start: [f32; 4], at: [f32; 2] },
}

struct Shown {
    texture: TextureHandle,
    edits: Edits,
    inner: [f32; 4],
}

/// The picture to draw in place of the photo.
pub struct Picture {
    pub texture: egui::TextureId,
    /// In pixels of the full-size photo, so the zoom stays the same.
    pub size: Vec2,
}

pub struct PhotoEditor {
    photo: Option<(String, u8)>,
    edits: Edits,
    /// As they were at the last finished change. Undo goes back to these.
    settled: Edits,
    undo: Vec<Edits>,
    redo: Vec<Edits>,
    tab: Tab,
    tool: Tool,
    shape: usize,
    /// The shape turned on its side.
    turned: bool,
    crop: [f32; 4],
    crop_drag: Option<CropDrag>,
    /// Red-eye and Retouch: the circle, as a part of the longest side.
    spot: [f32; 2],
    straightening: bool,
    show_original: bool,
    /// Size of the preview-size copy that is edited.
    base: Option<(usize, usize)>,
    shown: Option<Shown>,
    asked: Option<Edits>,
    samples: Vec<TextureHandle>,
    failure: Option<String>,
    worker: Worker,
}

impl PhotoEditor {
    pub fn new(disk: Arc<DiskCache>, ctx: egui::Context) -> Self {
        Self {
            photo: None,
            edits: Edits::default(),
            settled: Edits::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            tab: Tab::Basic,
            tool: Tool::None,
            shape: 0,
            turned: false,
            crop: [0.0, 0.0, 1.0, 1.0],
            crop_drag: None,
            spot: [0.012, 0.015],
            straightening: false,
            show_original: false,
            base: None,
            shown: None,
            asked: None,
            samples: Vec::new(),
            failure: None,
            worker: Worker::new(disk, ctx),
        }
    }

    #[cfg(test)]
    pub fn edits(&self) -> &Edits {
        &self.edits
    }

    #[cfg(test)]
    pub fn is_ready(&self) -> bool {
        self.base.is_some() && self.shown.as_ref().map_or(self.wanted().is_none(), |s| s.edits == self.wanted())
    }

    #[cfg(test)]
    pub fn tool(&self) -> Tool {
        self.tool
    }

    /// Whether clicks and drags on the photo belong to a tool, rather than moving the photo.
    pub fn takes_pointer(&self) -> bool {
        self.tool != Tool::None && self.base.is_some() && !self.show_original
    }

    /// Called every frame with the photo on screen. Another photo starts with no edits.
    pub fn follow(&mut self, photo: &PhotoItem, rotation: u8, ctx: &egui::Context) {
        if self.photo.as_ref().is_none_or(|(key, r)| *key != photo.key || *r != rotation) {
            self.photo = Some((photo.key.clone(), rotation));
            self.edits = Edits::default();
            self.settled = Edits::default();
            self.undo.clear();
            self.redo.clear();
            self.tool = Tool::None;
            self.crop_drag = None;
            self.base = None;
            self.shown = None;
            self.asked = None;
            self.samples.clear();
            self.failure = None;
            self.worker.ask(Job { photo: photo.clone(), rotation, edits: Edits::default() });
        }
        for done in self.worker.finished() {
            if self.photo.as_ref() != Some(&done.photo) {
                continue;
            }
            match done.result {
                Err(reason) => self.failure = Some(reason),
                Ok(Work::Opened { size, samples }) => {
                    self.base = Some(size);
                    self.samples = samples.into_iter().enumerate()
                        .map(|(i, image)| ctx.load_texture(format!("edit-sample-{i}"), image, egui::TextureOptions::LINEAR))
                        .collect();
                }
                Ok(Work::Edited { image, edits, inner }) => {
                    let texture = ctx.load_texture("edited-photo", image, egui::TextureOptions::LINEAR);
                    self.shown = Some(Shown { texture, edits, inner });
                }
            }
        }
        // One undo step for each change, however long the slider was dragged.
        if self.edits != self.settled && !ctx.input(|i| i.pointer.any_down()) {
            self.undo.push(std::mem::replace(&mut self.settled, self.edits.clone()));
            self.redo.clear();
        }
        let wanted = self.wanted();
        if self.base.is_some() && !wanted.is_none() && self.asked.as_ref() != Some(&wanted) {
            self.asked = Some(wanted.clone());
            self.worker.ask(Job { photo: photo.clone(), rotation, edits: wanted });
        }
    }

    /// The edits to draw. While cropping, the whole picture is shown with the crop drawn on it.
    fn wanted(&self) -> Edits {
        let mut edits = self.edits.clone();
        if self.tool == Tool::Crop {
            edits.crop = None;
            edits.frame = None;
        }
        edits
    }

    /// The edited picture, if it differs from the photo. `full` is the photo's full size.
    pub fn picture(&self, full: Option<Vec2>) -> Option<Picture> {
        if self.show_original || self.wanted().is_none() {
            return None;
        }
        let (shown, (w, h)) = (self.shown.as_ref()?, self.base?);
        let grow = full.map_or(1.0, |f| f.max_elem() / w.max(h) as f32);
        Some(Picture { texture: shown.texture.id(), size: shown.texture.size_vec2() * grow })
    }

    fn step(&mut self, back: bool) {
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        if let Some(edits) = from.pop() {
            to.push(std::mem::replace(&mut self.edits, edits.clone()));
            self.settled = edits;
        }
    }

    /// Returns whether a key was used. Esc leaves the tool in use first.
    pub fn handle_keys(&mut self, ctx: &egui::Context) -> bool {
        let command = |key: Key, shift: bool| ctx.input(|i| i.modifiers.command && i.modifiers.shift == shift && i.key_pressed(key));
        if command(Key::Z, false) {
            self.step(true);
        } else if command(Key::Y, false) || command(Key::Z, true) {
            self.step(false);
        } else if self.tool != Tool::None && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.tool = Tool::None;
        } else if self.tool == Tool::Crop && ctx.input(|i| i.key_pressed(Key::Enter)) {
            self.apply_crop();
        } else {
            return false;
        }
        true
    }

    fn apply_crop(&mut self) {
        let [x0, y0, x1, y1] = self.crop;
        let whole = x0 < 0.002 && y0 < 0.002 && x1 > 0.998 && y1 > 0.998;
        self.edits.crop = (!whole).then_some(self.crop);
        self.tool = Tool::None;
    }

    /// Width over height of the crop, in the photo's own pixels.
    fn ratio(&self) -> Option<f32> {
        let (w, h) = self.base?;
        let ratio = match SHAPES[self.shape].1 {
            Shape::Free => return None,
            Shape::Original => w as f32 / h as f32,
            Shape::Ratio(a, b) => a / b,
        };
        Some(if self.turned { 1.0 / ratio } else { ratio })
    }

    /// The same, for a crop measured from 0 to 1 each way.
    fn unit_ratio(&self) -> Option<f32> {
        let (w, h) = self.base?;
        Some(self.ratio()? * h as f32 / w as f32)
    }

    /// Makes the largest crop of the chosen shape, in the middle.
    fn fit_crop_to_shape(&mut self) {
        let Some(r) = self.unit_ratio() else { return };
        let (w, h) = if r >= 1.0 { (1.0, 1.0 / r) } else { (r, 1.0) };
        self.crop = [(1.0 - w) / 2.0, (1.0 - h) / 2.0, (1.0 + w) / 2.0, (1.0 + h) / 2.0];
    }

    fn drag_crop(&mut self, start: bool, on: Pos2, area: Rect) {
        let at = |p: Pos2| [
            ((p.x - area.left()) / area.width()).clamp(0.0, 1.0),
            ((p.y - area.top()) / area.height()).clamp(0.0, 1.0),
        ];
        let [x0, y0, x1, y1] = self.crop;
        if start {
            let near = |a: f32, b: f32, size: f32| ((a - b) * size).abs() <= GRAB;
            // Unclamped, so grabbing just outside the photo still finds its edge.
            let x = (on.x - area.left()) / area.width();
            let y = (on.y - area.top()) / area.height();
            let sides = [near(x, x0, area.width()), near(y, y0, area.height()), near(x, x1, area.width()), near(y, y1, area.height())];
            let within = |v: f32, a: f32, b: f32, size: f32| v > a - GRAB / size && v < b + GRAB / size;
            let close = within(x, x0, x1, area.width()) && within(y, y0, y1, area.height());
            let corner = close && (sides[0] || sides[2]) && (sides[1] || sides[3]);
            self.crop_drag = Some(if corner {
                CropDrag::From([if sides[2] { x0 } else { x1 }, if sides[3] { y0 } else { y1 }])
            } else if let Some(side) = sides.iter().position(|&s| s && close).filter(|_| self.unit_ratio().is_none()) {
                CropDrag::Edge(side)
            } else if x > x0 && x < x1 && y > y0 && y < y1 && (x1 - x0 < 0.998 || y1 - y0 < 0.998) {
                CropDrag::Move { start: self.crop, at: at(on) }
            } else {
                CropDrag::From(at(on))
            });
        }
        let [x, y] = at(on);
        const LEAST: f32 = 0.02;
        match self.crop_drag {
            None => {}
            Some(CropDrag::From([ax, ay])) => {
                let (mut w, mut h) = ((x - ax).abs().max(LEAST), (y - ay).abs().max(LEAST));
                // Room on the side the pointer is, or the other when there is none.
                let right = if x == ax { ax < 0.5 } else { x > ax };
                let down = if y == ay { ay < 0.5 } else { y > ay };
                let room = (if right { 1.0 - ax } else { ax }, if down { 1.0 - ay } else { ay });
                if let Some(r) = self.unit_ratio() {
                    // Follows whichever direction was dragged further.
                    w = w.max(h * r).min(room.0).min(room.1 * r);
                    h = w / r;
                }
                let (w, h) = (w.min(room.0), h.min(room.1));
                let left = if right { ax } else { ax - w };
                let top = if down { ay } else { ay - h };
                if w > 0.001 && h > 0.001 { self.crop = [left, top, left + w, top + h]; }
            }
            Some(CropDrag::Edge(side)) => match side {
                0 => self.crop[0] = x.min(x1 - LEAST).max(0.0),
                1 => self.crop[1] = y.min(y1 - LEAST).max(0.0),
                2 => self.crop[2] = x.max(x0 + LEAST).min(1.0),
                _ => self.crop[3] = y.max(y0 + LEAST).min(1.0),
            },
            Some(CropDrag::Move { start: [l, t, r, b], at }) => {
                let dx = (x - at[0]).clamp(-l, 1.0 - r);
                let dy = (y - at[1]).clamp(-t, 1.0 - b);
                self.crop = [l + dx, t + dy, r + dx, b + dy];
            }
        }
    }

    /// Draws the tool in use over the photo, and acts on clicks and drags. `drawn` is where the
    /// picture is, frame included.
    pub fn on_canvas(&mut self, ui: &Ui, painter: &egui::Painter, drawn: Rect, canvas: &egui::Response) {
        if self.straightening && !self.show_original {
            for i in 1..12 {
                let t = i as f32 / 12.0;
                let line = Stroke::new(1.0_f32, Color32::from_white_alpha(if i % 3 == 0 { 120 } else { 55 }));
                painter.vline(egui::lerp(drawn.x_range(), t), drawn.y_range(), line);
                painter.hline(drawn.x_range(), egui::lerp(drawn.y_range(), t), line);
            }
        }
        if !self.takes_pointer() {
            return;
        }
        let shown = self.shown.as_ref().filter(|_| !self.wanted().is_none());
        if self.tool == Tool::Crop {
            // Until the whole picture is back, the crop would be drawn in the wrong place.
            if shown.is_some_and(|s| s.edits != self.wanted()) || (shown.is_none() && !self.wanted().is_none()) {
                return;
            }
            if let Some(p) = canvas.interact_pointer_pos() {
                if canvas.drag_started_by(egui::PointerButton::Primary) {
                    let from = ui.input(|i| i.pointer.press_origin()).unwrap_or(p);
                    self.drag_crop(true, from, drawn);
                }
                if canvas.dragged_by(egui::PointerButton::Primary) { self.drag_crop(false, p, drawn); }
            }
            if canvas.drag_stopped() { self.crop_drag = None; }
            self.draw_crop(painter, drawn);
            if canvas.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair); }
            return;
        }
        let whole = [0.0, 0.0, 1.0, 1.0];
        let inner = shown.map_or(whole, |s| s.inner);
        let edits = shown.map_or_else(Edits::default, |s| s.edits.clone());
        let photo = Rect::from_min_max(
            drawn.lerp_inside(Vec2::new(inner[0], inner[1])),
            drawn.lerp_inside(Vec2::new(inner[2], inner[3])),
        );
        let Some((w, h)) = self.base else { return };
        let kind = if self.tool == Tool::RedEye { FixKind::RedEye } else { FixKind::Retouch };
        let radius = self.spot[usize::from(kind == FixKind::Retouch)];
        // The circle covers the same part of the photo at any zoom or crop.
        let part = edits.crop.map_or(1.0, |c| c[2] - c[0]);
        let on_screen = radius * w.max(h) as f32 / (w as f32 * part) * photo.width();
        let Some(p) = canvas.hover_pos().filter(|p| photo.contains(*p)) else { return };
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        painter.circle_stroke(p, on_screen, Stroke::new(3.0_f32, Color32::from_black_alpha(130)));
        painter.circle_stroke(p, on_screen, Stroke::new(1.5_f32, Color32::WHITE));
        if canvas.clicked() {
            let at = [(p.x - photo.left()) / photo.width(), (p.y - photo.top()) / photo.height()];
            self.edits.fixes.push(Fix { kind, at: edits.to_original(at, (w, h)), radius });
        }
    }

    fn draw_crop(&self, painter: &egui::Painter, area: Rect) {
        let [x0, y0, x1, y1] = self.crop;
        let keep = Rect::from_min_max(area.lerp_inside(Vec2::new(x0, y0)), area.lerp_inside(Vec2::new(x1, y1)));
        let shade = Color32::from_black_alpha(150);
        for r in [
            Rect::from_min_max(area.min, Pos2::new(area.right(), keep.top())),
            Rect::from_min_max(Pos2::new(area.left(), keep.bottom()), area.max),
            Rect::from_min_max(Pos2::new(area.left(), keep.top()), Pos2::new(keep.left(), keep.bottom())),
            Rect::from_min_max(Pos2::new(keep.right(), keep.top()), Pos2::new(area.right(), keep.bottom())),
        ] {
            painter.rect_filled(r, Rounding::ZERO, shade);
        }
        for t in [1.0 / 3.0, 2.0 / 3.0] {
            let line = Stroke::new(1.0_f32, Color32::from_white_alpha(90));
            painter.vline(egui::lerp(keep.x_range(), t), keep.y_range(), line);
            painter.hline(keep.x_range(), egui::lerp(keep.y_range(), t), line);
        }
        painter.rect_stroke(keep, Rounding::ZERO, Stroke::new(1.5_f32, Color32::WHITE));
        for corner in [keep.left_top(), keep.right_top(), keep.left_bottom(), keep.right_bottom()] {
            painter.rect(Rect::from_center_size(corner, Vec2::splat(9.0)), Rounding::same(1.0), Color32::WHITE, Stroke::new(1.0_f32, Color32::from_gray(60)));
        }
    }

    /// Draws the panel. Returns true when Done is clicked.
    pub fn show_panel(&mut self, ui: &mut Ui) -> bool {
        let mut done = false;
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Edit").size(17.0).strong().color(palette::ALAYOUT_TITLE_TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                done = ui.button("Done").on_hover_text("Close the Edit panel. The edits are not kept.").clicked();
            });
        });
        egui::Frame::none().fill(Color32::from_rgb(0xFF, 0xF1, 0xC9)).rounding(Rounding::same(4.0))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xE3, 0xC4, 0x6A)))
            .inner_margin(egui::Margin::symmetric(8.0, 5.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new(NOTICE).strong().size(12.5));
                ui.label(RichText::new(NOTICE_MORE).size(11.5));
            });
        ui.horizontal(|ui| {
            for (tab, label) in [(Tab::Basic, "Basic Fixes"), (Tab::Tuning, "Tuning"), (Tab::Effects, "Effects")] {
                if ui.selectable_label(self.tab == tab, label).clicked() {
                    self.tab = tab;
                    self.tool = Tool::None;
                }
            }
        });
        ui.separator();
        self.straightening = false;
        if let Some(reason) = &self.failure {
            ui.label(format!("This photo can't be edited: {}", crate::disk_cache::failure_detail(reason)));
            return done;
        }
        if self.base.is_none() {
            ui.horizontal(|ui| { ui.spinner(); ui.label("Getting the photo ready..."); });
            return done;
        }
        // The buttons that apply to everything stay at the bottom.
        egui::TopBottomPanel::bottom("photo_editor_buttons").frame(egui::Frame::none().inner_margin(egui::Margin::symmetric(0.0, 6.0)))
            .show_inside(ui, |ui| self.bottom_buttons(ui));
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.tab {
            Tab::Basic => self.basic_tab(ui),
            Tab::Tuning => self.tuning_tab(ui),
            Tab::Effects => self.effects_tab(ui),
        });
        done
    }

    fn bottom_buttons(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui.add_enabled(!self.undo.is_empty(), egui::Button::new("Undo"))
                .on_hover_text(crate::platform::keys("Ctrl+Z")).clicked() { self.step(true); }
            if ui.add_enabled(!self.redo.is_empty(), egui::Button::new("Redo"))
                .on_hover_text(crate::platform::keys("Ctrl+Y")).clicked() { self.step(false); }
            if ui.add_enabled(!self.edits.is_none(), egui::Button::new("Reset All"))
                .on_hover_text("Remove every edit. Undo brings them back.").clicked()
            {
                self.edits = Edits::default();
                self.tool = Tool::None;
            }
        });
        let hold = ui.add(egui::Button::new("Hold to See Original").sense(Sense::click_and_drag())
            .min_size(Vec2::new(ui.available_width(), 24.0)));
        self.show_original = hold.is_pointer_button_down_on();
    }

    fn tool_button(&mut self, ui: &mut Ui, tool: Tool, label: &str, hint: &str) {
        let on = self.tool == tool;
        if wide_button(ui, label, on).on_hover_text(hint).clicked() {
            self.tool = if on { Tool::None } else { tool };
            if self.tool == Tool::Crop { self.crop = self.edits.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]); }
        }
    }

    fn basic_tab(&mut self, ui: &mut Ui) {
        self.tool_button(ui, Tool::Crop, "Crop", "Keep part of the photo. Drag on the photo to choose it.");
        if self.tool == Tool::Crop {
            ui.indent("crop_options", |ui| {
                let before = (self.shape, self.turned);
                egui::ComboBox::from_id_salt("crop_shape").selected_text(SHAPES[self.shape].0).show_ui(ui, |ui| {
                    for (i, (label, _)) in SHAPES.iter().enumerate() { ui.selectable_value(&mut self.shape, i, *label); }
                });
                let can_turn = !matches!(SHAPES[self.shape].1, Shape::Free | Shape::Ratio(1.0, 1.0));
                ui.add_enabled(can_turn, egui::Checkbox::new(&mut self.turned, "Turn the shape on its side"));
                if before != (self.shape, self.turned) { self.fit_crop_to_shape(); }
                note(ui, "Drag on the photo to draw a crop. Drag inside it to move it, or a corner to resize it.");
                ui.horizontal(|ui| {
                    if ui.button("Apply Crop").on_hover_text("Enter").clicked() { self.apply_crop(); }
                    if ui.button("Cancel").on_hover_text("Esc").clicked() { self.tool = Tool::None; }
                });
            });
        }

        ui.add_space(2.0);
        ui.label("Straighten");
        let slider = ui.add(egui::Slider::new(&mut self.edits.straighten, -15.0..=15.0).suffix("°").fixed_decimals(1));
        self.straightening = slider.dragged() || slider.has_focus();

        ui.add_space(4.0);
        self.tool_button(ui, Tool::RedEye, "Red-eye", "Click each red pupil on the photo.");
        if self.tool == Tool::RedEye { self.spot_options(ui, 0, "Click each red pupil. The circle should just cover it."); }
        self.tool_button(ui, Tool::Retouch, "Retouch", "Click a spot or blemish to cover it with a nearby patch.");
        if self.tool == Tool::Retouch { self.spot_options(ui, 1, "Click a spot or blemish. The circle should just cover it. Plain backgrounds work best."); }

        ui.add_space(4.0);
        let both = self.edits.auto_contrast && self.edits.auto_color;
        if wide_button(ui, "Auto Enhance", both).on_hover_text("Auto Contrast and Auto Color together").clicked() {
            (self.edits.auto_contrast, self.edits.auto_color) = (!both, !both);
        }
        if wide_button(ui, "Auto Contrast", self.edits.auto_contrast).on_hover_text("Use the full range from black to white").clicked() {
            self.edits.auto_contrast ^= true;
        }
        if wide_button(ui, "Auto Color", self.edits.auto_color).on_hover_text("Remove a color tint").clicked() {
            self.edits.auto_color ^= true;
        }
    }

    fn spot_options(&mut self, ui: &mut Ui, which: usize, text: &str) {
        ui.indent(("spot_options", which), |ui| {
            note(ui, text);
            ui.horizontal(|ui| {
                ui.label("Size");
                ui.add(egui::Slider::new(&mut self.spot[which], 0.003..=0.06).logarithmic(true).show_value(false));
            });
        });
    }

    fn tuning_tab(&mut self, ui: &mut Ui) {
        let e = &mut self.edits;
        let one_way = 0.0..=1.0;
        amount(ui, "Fill Light", "Brightens the darker parts", &mut e.fill_light, one_way.clone());
        amount(ui, "Highlights", "Brightens the lightest parts", &mut e.highlights, one_way.clone());
        amount(ui, "Shadows", "Darkens the darkest parts", &mut e.shadows, one_way);
        amount(ui, "Temperature", "Cooler to the left, warmer to the right", &mut e.temperature, -1.0..=1.0);
        amount(ui, "Saturation", "Weaker color to the left, stronger to the right", &mut e.saturation, -1.0..=1.0);
        ui.add_space(4.0);
        let none = Edits::default();
        let changed = (e.fill_light, e.highlights, e.shadows, e.temperature, e.saturation) != (0.0, 0.0, 0.0, 0.0, 0.0);
        if ui.add_enabled(changed, egui::Button::new("Reset Tuning")).clicked() {
            *e = Edits {
                fill_light: 0.0, highlights: 0.0, shadows: 0.0, temperature: 0.0, saturation: 0.0,
                ..std::mem::replace(e, none)
            };
        }
    }

    fn effects_tab(&mut self, ui: &mut Ui) {
        let cell = Vec2::new((ui.available_width() - 14.0) / 2.0, 78.0);
        egui::Grid::new("effect_buttons").num_columns(2).spacing([6.0, 6.0]).show(ui, |ui| {
            for (i, effect) in Effect::ALL.iter().enumerate() {
                let on = self.edits.effects[i] > 0.0;
                let (rect, resp) = ui.allocate_exact_size(cell, Sense::click());
                let label = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 18.0), rect.max);
                let fill = if on { palette::ALIST_SELECTED } else if resp.hovered() { palette::ALIST_HOVER_SOFT } else { Color32::from_rgb(0xE4, 0xE2, 0xDC) };
                ui.painter().rect_filled(rect, Rounding::same(3.0), fill);
                if let Some(sample) = self.samples.get(i) {
                    let room = Rect::from_min_max(rect.min, Pos2::new(rect.right(), label.top())).shrink(3.0);
                    let at = crate::ui::library_view::fit_rect_inside(room, sample.size_vec2());
                    ui.painter().image(sample.id(), at, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                }
                let color = if on { Color32::WHITE } else { palette::TEXT_PRIMARY };
                ui.painter().text(label.center(), egui::Align2::CENTER_CENTER, effect.label(), egui::FontId::proportional(12.0), color);
                if resp.on_hover_text(if on { "Click to remove this effect" } else { "Click to add this effect" }).clicked() {
                    self.edits.effects[i] = if on { 0.0 } else { 0.5 };
                }
                if i % 2 == 1 { ui.end_row(); }
            }
        });
        for (i, effect) in Effect::ALL.iter().enumerate() {
            // Not down to nothing: the picture button turns an effect off.
            if self.edits.effects[i] > 0.0 { amount(ui, effect.label(), "How strong it is", &mut self.edits.effects[i], 0.05..=1.0); }
        }

        ui.separator();
        ui.label(RichText::new("Frame").strong());
        ui.horizontal(|ui| {
            let now = self.edits.frame.map(|f| f.style);
            if ui.selectable_label(now.is_none(), "None").clicked() { self.edits.frame = None; }
            for (style, label, color) in [
                (FrameStyle::Border, "Border", [0x1E, 0x1E, 0x1E]),
                (FrameStyle::Mat, "Mat", [0x3A, 0x2A, 0x20]),
                (FrameStyle::Instant, "Instant", [0xF7, 0xF5, 0xEF]),
            ] {
                if ui.selectable_label(now == Some(style), label).clicked() && now != Some(style) {
                    let width = self.edits.frame.map_or(0.4, |f| f.width);
                    self.edits.frame = Some(Frame { style, width, color });
                }
            }
        });
        if let Some(frame) = &mut self.edits.frame {
            amount(ui, "Width", "How wide the frame is", &mut frame.width, 0.0..=1.0);
            ui.horizontal(|ui| {
                ui.label("Color");
                for color in [[0x1E; 3], [0xF7, 0xF5, 0xEF], [0x8A; 3], [0x3A, 0x2A, 0x20], [0x24, 0x3B, 0x55]] {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                    let edge = if frame.color == color { Stroke::new(2.5_f32, palette::THUMB_SEL_OUTER) } else { Stroke::new(1.0_f32, Color32::from_gray(0x90)) };
                    ui.painter().rect(rect.shrink(1.0), Rounding::same(3.0), Color32::from_rgb(color[0], color[1], color[2]), edge);
                    if resp.clicked() { frame.color = color; }
                }
                ui.color_edit_button_srgb(&mut frame.color).on_hover_text("Choose any color");
            });
        }
    }

    /// For the release screenshots.
    pub fn show_for_demo(&mut self, crop: bool) {
        if crop {
            self.shape = 2;
            self.fit_crop_to_shape();
            self.tool = Tool::Crop;
        } else {
            self.tab = Tab::Effects;
            self.edits.fill_light = 0.3;
            self.edits.effects[5] = 0.6;
            self.edits.effects[6] = 0.5;
            self.edits.frame = Some(Frame { style: FrameStyle::Mat, width: 0.45, color: [0x3A, 0x2A, 0x20] });
        }
    }
}

fn note(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(11.5).color(palette::TEXT_MUTED)).wrap());
}

fn wide_button(ui: &mut Ui, label: &str, on: bool) -> egui::Response {
    let width = ui.available_width() - 6.0;
    let text = RichText::new(label);
    let button = if on {
        egui::Button::new(text.color(Color32::WHITE)).fill(palette::ALIST_SELECTED)
    } else {
        egui::Button::new(text)
    };
    ui.add(button.min_size(Vec2::new(width, 26.0)))
}

/// A slider shown as a percentage.
fn amount(ui: &mut Ui, label: &str, hint: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>) {
    ui.label(label).on_hover_text(hint);
    ui.add(egui::Slider::new(value, range)
        .custom_formatter(|v, _| format!("{:.0}", v * 100.0))
        .custom_parser(|s| s.trim().parse::<f64>().ok().map(|v| v / 100.0)))
        .on_hover_text(hint);
}

struct Job {
    photo: PhotoItem,
    rotation: u8,
    edits: Edits,
}

enum Work {
    Opened { size: (usize, usize), samples: Vec<ColorImage> },
    Edited { image: ColorImage, edits: Edits, inner: [f32; 4] },
}

struct Done {
    photo: (String, u8),
    result: Result<Work, String>,
}

#[derive(Default)]
struct Waiting {
    job: Option<Job>,
    closed: bool,
}

/// Edits on its own thread. Only the newest request is kept, so a dragged slider never queues up.
struct Worker {
    waiting: Arc<(Mutex<Waiting>, Condvar)>,
    done: mpsc::Receiver<Done>,
}

impl Worker {
    fn new(disk: Arc<DiskCache>, ctx: egui::Context) -> Self {
        let waiting = Arc::new((Mutex::new(Waiting::default()), Condvar::new()));
        let (tx, done) = mpsc::channel();
        let shared = waiting.clone();
        std::thread::spawn(move || {
            let mut open: Option<((String, u8), Pixels)> = None;
            loop {
                let job = {
                    let (lock, ready) = &*shared;
                    let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if state.closed { return; }
                        if let Some(job) = state.job.take() { break job; }
                        state = ready.wait(state).unwrap_or_else(|e| e.into_inner());
                    }
                };
                let photo = (job.photo.key.clone(), job.rotation);
                let send = |result| {
                    let sent = tx.send(Done { photo: photo.clone(), result }).is_ok();
                    ctx.request_repaint();
                    sent
                };
                if open.as_ref().is_none_or(|(key, _)| *key != photo) {
                    open = None;
                    match open_photo(&disk, &job) {
                        Err(reason) => { if !send(Err(reason)) { return; } continue; }
                        Ok(pixels) => {
                            let small = pixels.shrink(SMALL_EDGE);
                            let samples = (0..Effect::ALL.len()).map(|i| {
                                let mut e = Edits::default();
                                e.effects[i] = 0.8;
                                to_image(&render(&small, &e).pixels)
                            }).collect();
                            if !send(Ok(Work::Opened { size: (pixels.w, pixels.h), samples })) { return; }
                            open = Some((photo.clone(), pixels));
                        }
                    }
                }
                let Some((_, pixels)) = &open else { continue };
                if job.edits.is_none() { continue; }
                let out = render(pixels, &job.edits);
                let work = Work::Edited { image: to_image(&out.pixels), edits: job.edits, inner: out.inner };
                if !send(Ok(work)) { return; }
            }
        });
        Self { waiting, done }
    }

    fn ask(&self, job: Job) {
        let (lock, ready) = &*self.waiting;
        lock.lock().unwrap_or_else(|e| e.into_inner()).job = Some(job);
        ready.notify_one();
    }

    fn finished(&self) -> Vec<Done> {
        self.done.try_iter().collect()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let (lock, ready) = &*self.waiting;
        lock.lock().unwrap_or_else(|e| e.into_inner()).closed = true;
        ready.notify_one();
    }
}

fn open_photo(disk: &DiskCache, job: &Job) -> Result<Pixels, String> {
    let artifact = disk
        .load_or_generate(&PhotoDescriptor::from_item(&job.photo), ImageTier::Preview, job.rotation, true)
        .map_err(|e| e.message().to_string())?;
    let image = artifact.image.ok_or("The picture could not be read")?;
    let [w, h] = image.size;
    if w == 0 || h == 0 { return Err("The picture is empty".into()); }
    Ok(Pixels::from_rgba(w, h, image.pixels.iter().map(|p| p.to_array())))
}

fn to_image(pixels: &Pixels) -> ColorImage {
    let rgb = pixels.to_rgb8();
    ColorImage { size: [pixels.w, pixels.h], pixels: rgb.iter().map(|p| Color32::from_rgb(p[0], p[1], p[2])).collect() }
}
