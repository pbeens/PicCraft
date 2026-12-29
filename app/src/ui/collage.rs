//! The Collage window: a live preview, a few choices, and Save.

use crate::collage::{spots, trimmed, Design, Layout, Spot, EDGES, PAGES, SHADOW};
use crate::disk_cache::ImageTier;
use crate::image_loader::{ImageCache, LoadPriority, TextureLookup};
use crate::model::PhotoItem;
use crate::theme::palette;
use egui::{Align2, Color32, Pos2, Rect, RichText, Rounding, Sense, Shape, Stroke, Ui, Vec2};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

const CONTROLS: f32 = 236.0;

pub enum SaveMsg {
    Progress(usize),
    /// The file, and the photos that were left out.
    Done(Result<(PathBuf, Vec<(String, String)>), String>),
}

pub enum CollageAction {
    Close,
    /// Ask where, then save with the longest side this long.
    Save(u32),
    ShowFile(PathBuf),
}

pub struct CollageMaker {
    /// In the order they are placed.
    pub photos: Vec<PhotoItem>,
    pub design: Design,
    /// The name offered for the file.
    pub name: String,
    edge: u32,
    /// Width over height of each photo, once known.
    shapes: Vec<Option<f32>>,
    /// The photo being dragged onto another.
    dragged: Option<usize>,
    pub saving: Option<(Receiver<SaveMsg>, usize)>,
    pub message: String,
    pub saved: Option<PathBuf>,
}

impl CollageMaker {
    pub fn new(photos: Vec<PhotoItem>, name: String) -> Self {
        let shapes = vec![None; photos.len()];
        Self {
            photos, shapes, name,
            design: Design { layout: Layout::Rows, page: 1.5, spacing: 0.25, background: [0xF7, 0xF5, 0xEF], seed: 1 },
            edge: EDGES[1],
            dragged: None,
            saving: None,
            message: String::new(),
            saved: None,
        }
    }

    pub fn shapes(&self) -> Vec<f32> {
        self.shapes.iter().map(|s| s.unwrap_or(1.5)).collect()
    }

    /// Takes news from the thread that saves. Returns the file when it is there.
    pub fn poll(&mut self) -> Option<PathBuf> {
        let (rx, done) = self.saving.as_mut()?;
        loop {
            let result = match rx.try_recv() {
                Ok(SaveMsg::Progress(n)) => { *done = n; continue; }
                Ok(SaveMsg::Done(result)) => result,
                Err(std::sync::mpsc::TryRecvError::Empty) => return None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Err("Saving stopped unexpectedly.".into()),
            };
            self.saving = None;
            match result {
                Err(reason) => { self.message = reason; return None; }
                Ok((path, failed)) => {
                    self.message = format!("Saved {}.", path.file_name().unwrap_or_default().to_string_lossy());
                    if let Some((name, reason)) = failed.first() {
                        self.message.push_str(&format!(" {} could not be read and left a gap ({name}: {reason}).", failed.len()));
                    }
                    self.saved = Some(path.clone());
                    return Some(path);
                }
            }
        }
    }

    fn swap(&mut self, a: usize, b: usize) {
        self.photos.swap(a, b);
        self.shapes.swap(a, b);
    }

    fn shuffle(&mut self) {
        self.design.seed = self.design.seed.wrapping_mul(0x0019_660D).wrapping_add(0x3C6E_F35F);
        let mut n = self.design.seed;
        for i in (1..self.photos.len()).rev() {
            n = n.wrapping_mul(0x0019_660D).wrapping_add(0x3C6E_F35F);
            self.swap(i, (n >> 8) as usize % (i + 1));
        }
    }
}

pub fn show(ctx: &egui::Context, state: &mut CollageMaker, cache: &mut ImageCache) -> Option<CollageAction> {
    let mut action = None;
    let screen = ctx.screen_rect();
    dim_behind(ctx, "collage_behind");
    egui::Window::new("collage")
        .title_bar(false)
        .frame(crate::theme::window_frame(&ctx.style()))
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let size = (screen.size() * 0.92 - Vec2::new(24.0, 70.0)).max(Vec2::new(480.0, 260.0));
            ui.set_width(size.x + 20.0);
            let title = format!("Collage of {} Photo{}", state.photos.len(), if state.photos.len() == 1 { "" } else { "s" });
            let close = crate::theme::window_title_bar(ui, &title);
            // Esc closes an open color picker or list first.
            let close = close || (!ctx.memory(|m| m.any_popup_open()) && ctx.input(|i| i.key_pressed(egui::Key::Escape)));
            if close && state.saving.is_none() { action = Some(CollageAction::Close); }
            crate::theme::window_body(ui, |ui| ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(CONTROLS, size.y), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(CONTROLS);
                    ui.set_min_height(size.y);
                    if let Some(chosen) = controls(ui, state) { action = Some(chosen); }
                });
                ui.add_space(8.0);
                let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size.y), Sense::hover());
                preview(ui, area, state, cache);
            }));
        });
    if state.saving.is_some() { ctx.request_repaint_after(std::time::Duration::from_millis(120)); }
    action
}

/// Darkens the window and keeps clicks from it.
pub fn dim_behind(ctx: &egui::Context, id: &str) {
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new(id)).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
        ui.allocate_rect(screen, Sense::click_and_drag());
        ui.painter().rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(110));
    });
}

fn controls(ui: &mut Ui, state: &mut CollageMaker) -> Option<CollageAction> {
    let mut action = None;
    let busy = state.saving.is_some();
    ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
    ui.spacing_mut().slider_width = 180.0;
    let heading = |ui: &mut Ui, text: &str| { ui.add_space(3.0); ui.label(RichText::new(text).strong()); };
    ui.add_enabled_ui(!busy, |ui| {
        heading(ui, "Layout");
        ui.horizontal_wrapped(|ui| for (layout, label, hint) in Layout::ALL {
            if ui.selectable_label(state.design.layout == layout, label).on_hover_text(hint).clicked() { state.design.layout = layout; }
        });
        heading(ui, "Shape");
        ui.horizontal_wrapped(|ui| for (label, page) in PAGES {
            if ui.selectable_label(state.design.page == page, label).clicked() { state.design.page = page; }
        });
        heading(ui, "Spacing");
        ui.add(egui::Slider::new(&mut state.design.spacing, 0.0..=1.0).show_value(false));
        heading(ui, "Background");
        ui.horizontal(|ui| {
            for color in [[0xF7, 0xF5, 0xEF], [0xFF; 3], [0x1E; 3], [0x8A; 3], [0x24, 0x3B, 0x55]] {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                let edge = if state.design.background == color { Stroke::new(2.5_f32, palette::THUMB_SEL_OUTER) } else { Stroke::new(1.0_f32, Color32::from_gray(0x90)) };
                ui.painter().rect(rect.shrink(1.0), Rounding::same(3.0), Color32::from_rgb(color[0], color[1], color[2]), edge);
                if resp.clicked() { state.design.background = color; }
            }
            crate::ui::color_button::color_button(ui, &mut state.design.background, false);
        });
        ui.add_space(4.0);
        if ui.button("Shuffle").on_hover_text("Put the photos in another order").clicked() { state.shuffle(); }
        ui.label(RichText::new("Drag one photo onto another to swap them.").size(11.5).color(palette::TEXT_MUTED));
        heading(ui, "Longest side");
        ui.horizontal_wrapped(|ui| for edge in EDGES {
            if ui.selectable_label(state.edge == edge, format!("{edge} px")).clicked() { state.edge = edge; }
        });
        ui.add_space(6.0);
        if ui.add(egui::Button::new(RichText::new("Save Collage...").color(Color32::WHITE)).fill(palette::ALIST_SELECTED).min_size(Vec2::new(CONTROLS - 10.0, 28.0)))
            .on_hover_text("Saves a new picture. Your photos are not changed.").clicked()
        {
            action = Some(CollageAction::Save(state.edge));
        }
    });
    if let Some((_, done)) = &state.saving {
        ui.add(egui::ProgressBar::new(*done as f32 / state.photos.len().max(1) as f32).desired_width(CONTROLS - 10.0)
            .text(format!("Drawing {} of {}", (*done + 1).min(state.photos.len()), state.photos.len())));
    }
    if !state.message.is_empty() { ui.add(egui::Label::new(RichText::new(&state.message).size(12.0)).wrap()); }
    if let Some(path) = state.saved.as_ref().filter(|_| !busy) {
        if ui.button(crate::platform::reveal_file_label()).clicked() { action = Some(CollageAction::ShowFile(path.clone())); }
    }
    action
}

fn preview(ui: &mut Ui, area: Rect, state: &mut CollageMaker, cache: &mut ImageCache) {
    ui.painter().rect_filled(area, Rounding::ZERO, palette::VIEWER_CANVAS_BG);
    let page = crate::ui::library_view::fit_rect_inside(area.shrink(14.0), Vec2::new(state.design.page, 1.0) * 10_000.0);
    let painter = ui.painter().with_clip_rect(page.intersect(ui.clip_rect()));
    let [r, g, b] = state.design.background;
    painter.rect_filled(page, Rounding::ZERO, Color32::from_rgb(r, g, b));
    let places = spots(&state.design, &state.shapes());
    let tall = page.height();
    let pointer = ui.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));
    let resp = ui.interact(page, ui.id().with("collage_page"), Sense::click_and_drag());
    // The one on top is the one that is meant.
    let under = |p: Pos2| places.iter().rposition(|s| {
        let d = (p - page.min) / tall - Vec2::new(s.center[0], s.center[1]);
        let (sin, cos) = s.turn.sin_cos();
        (d.x * cos + d.y * sin).abs() * 2.0 <= s.size[0] && (d.y * cos - d.x * sin).abs() * 2.0 <= s.size[1]
    });
    let target = pointer.filter(|p| page.contains(*p)).and_then(under);
    for (i, spot) in places.iter().enumerate() {
        let large = spot.size[0].max(spot.size[1]) * tall * ui.ctx().pixels_per_point() > 340.0;
        let photo = &state.photos[i];
        let mut found = None;
        // The small copy shows until the larger one is ready.
        for tier in [ImageTier::Preview, ImageTier::Thumbnail] {
            if tier == ImageTier::Preview && !large { continue; }
            match cache.request_photo(photo, tier, 0, LoadPriority::Visible) {
                TextureLookup::Ready(texture) => { found = Some((texture.id(), texture.size_vec2())); break; }
                TextureLookup::Failed(_) => {}
                _ => ui.ctx().request_repaint_after(std::time::Duration::from_millis(60)),
            }
        }
        if let Some((_, size)) = found { state.shapes[i] = Some(size.x / size.y.max(1.0)); }
        draw_spot(&painter, page, spot, found);
        if Some(i) == target && (resp.hovered() || state.dragged.is_some()) || Some(i) == state.dragged {
            painter.add(Shape::closed_line(corners(page, spot, 0.0, Vec2::ZERO).to_vec(), Stroke::new(3.0_f32, palette::THUMB_SEL_OUTER)));
        }
    }
    if resp.drag_started() { state.dragged = ui.input(|i| i.pointer.press_origin()).and_then(under); }
    if state.dragged.is_some() { ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing); }
    if resp.drag_stopped() {
        if let (Some(from), Some(to)) = (state.dragged.take(), target) {
            if state.saving.is_none() { state.swap(from, to); }
        }
    }
}

/// The corners of a photo's place on screen, from the top left clockwise. `less` is taken off each side.
fn corners(page: Rect, spot: &Spot, less: f32, moved: Vec2) -> [Pos2; 4] {
    let tall = page.height();
    let (sin, cos) = spot.turn.sin_cos();
    let half = Vec2::new(spot.size[0] / 2.0 - less, spot.size[1] / 2.0 - less) * tall;
    let middle = page.min + Vec2::new(spot.center[0], spot.center[1]) * tall + moved;
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .map(|(x, y)| { let (x, y) = (x * half.x, y * half.y); middle + Vec2::new(x * cos - y * sin, x * sin + y * cos) })
}

fn draw_spot(painter: &egui::Painter, page: Rect, spot: &Spot, picture: Option<(egui::TextureId, Vec2)>) {
    if spot.edge > 0.0 {
        let soft = spot.size[0].min(spot.size[1]) / 2.0 * SHADOW;
        // A few layers stand in for the soft shadow of the saved picture.
        for i in 0..5 {
            let less = soft * (0.6 - i as f32 * 0.35);
            let shade = corners(page, spot, less, Vec2::new(soft * 0.4, soft * 0.6) * page.height());
            painter.add(Shape::convex_polygon(shade.to_vec(), Color32::from_black_alpha(20), Stroke::NONE));
        }
        painter.add(Shape::convex_polygon(corners(page, spot, 0.0, Vec2::ZERO).to_vec(), Color32::from_rgb(252, 251, 248), Stroke::NONE));
    }
    let at = corners(page, spot, spot.edge, Vec2::ZERO);
    let Some((texture, size)) = picture else {
        painter.add(Shape::convex_polygon(at.to_vec(), Color32::from_gray(0xC4), Stroke::NONE));
        return;
    };
    let shape = (spot.size[0] - 2.0 * spot.edge) / (spot.size[1] - 2.0 * spot.edge);
    let [x0, y0, x1, y1] = trimmed(size.x / size.y.max(1.0), shape);
    let mut mesh = egui::Mesh::with_texture(texture);
    for (pos, uv) in at.into_iter().zip([(x0, y0), (x1, y0), (x1, y1), (x0, y1)]) {
        mesh.vertices.push(egui::epaint::Vertex { pos, uv: Pos2::new(uv.0, uv.1), color: Color32::WHITE });
    }
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    painter.add(mesh);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shuffling_and_swapping_keep_every_photo() {
        let photo = |i: usize| PhotoItem {
            key: i.to_string(), source: crate::model::PhotoSource::Disk(i.to_string().into()), filename: i.to_string(),
            folder_key: String::new(), folder_name: String::new(), file_size: 1, modified_secs: 1, format_label: String::new(), dimensions: None,
        };
        let mut state = CollageMaker::new((0..9).map(photo).collect(), "x".into());
        for (i, s) in state.shapes.iter_mut().enumerate() { *s = Some(i as f32 + 1.0); }
        state.swap(0, 8);
        assert_eq!((state.photos[0].key.as_str(), state.shapes[0]), ("8", Some(9.0)));
        let before: Vec<String> = state.photos.iter().map(|p| p.key.clone()).collect();
        state.shuffle();
        let mut after: Vec<String> = state.photos.iter().map(|p| p.key.clone()).collect();
        assert_ne!(before, after);
        for (p, s) in state.photos.iter().zip(state.shapes()) { assert_eq!(p.key.parse::<f32>().unwrap() + 1.0, s); }
        after.sort();
        assert_eq!(after, (0..9).map(|i| i.to_string()).collect::<Vec<_>>());
    }
}
