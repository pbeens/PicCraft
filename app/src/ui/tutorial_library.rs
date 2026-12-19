//! Drawing shared by the library-style tutorials: the toolbar, the folder list, a grid of
//! thumbnails and the status bar, all as simple shapes.

pub(super) use super::watch::text;
use super::watch::button;
use super::{draw_photo, STAGE};
use crate::theme::palette;
use egui::{Align2, Color32, Pos2, Rect, Rounding, Stroke, Vec2};

pub(super) const TOOLBAR_H: f32 = 40.0;
pub(super) const SIDE_W: f32 = 196.0;
pub(super) const STATUS_H: f32 = 22.0;
pub(super) const INSPECTOR_X: f32 = 570.0;
pub(super) const HEADER_H: f32 = 32.0;
const GRID_TOP: f32 = TOOLBAR_H + HEADER_H + 12.0;

/// Sidebar rows, centred on these heights.
pub(super) const FOLDER_ROW_Y: f32 = 96.0;
pub(super) const SUBFOLDER_ROW_Y: f32 = 120.0;
pub(super) const ALBUM_ROW_Y: f32 = 190.0;
pub(super) const DATES_BTN: Pos2 = Pos2::new(500.0, 20.0);

/// Middle of thumbnail `i`, in a grid `cols` wide.
pub(super) fn cell_centre(i: usize, cols: usize) -> Pos2 {
    Pos2::new(
        SIDE_W + 16.0 + 54.0 + (i % cols) as f32 * 118.0,
        GRID_TOP + 40.0 + (i / cols) as f32 * 112.0,
    )
}

pub(super) fn grey() -> Color32 {
    Color32::from_rgb(0x55, 0x5B, 0x63)
}

pub(super) fn at(rect: Rect, p: Pos2) -> Pos2 {
    rect.min + p.to_vec2()
}

pub(super) fn area(rect: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(at(rect, Pos2::new(x, y)), Vec2::new(w, h))
}

/// The window's frame: toolbar, sidebar headings and status bar. `dates` adds the Dates button.
pub(super) fn chrome(painter: &egui::Painter, rect: Rect, dates: bool, status: &str) {
    painter.rect_filled(rect, Rounding::same(4.0), palette::LIBRARY_CANVAS_BG);
    painter.rect_filled(area(rect, 0.0, 0.0, STAGE.x, TOOLBAR_H), Rounding::ZERO, palette::TOOLBAR_BG);
    text(painter, at(rect, Pos2::new(12.0, 20.0)), Align2::LEFT_CENTER, "PicCraft", 15.0, palette::ALIST_SELECTED);
    button(painter, at(rect, Pos2::new(120.0, 20.0)), "Library", palette::ALIST_SELECTED, 12.5);
    button(painter, at(rect, Pos2::new(250.0, 20.0)), "Photo Viewer", grey(), 12.5);
    if dates {
        button(painter, at(rect, DATES_BTN), "Dates", grey(), 12.5);
        button(painter, at(rect, Pos2::new(660.0, 20.0)), "Ratings & Flags", grey(), 12.5);
    }
    let side_h = STAGE.y - TOOLBAR_H - STATUS_H;
    painter.rect_filled(area(rect, 0.0, TOOLBAR_H, SIDE_W, side_h), Rounding::ZERO, palette::ALIST_BG);
    text(painter, at(rect, Pos2::new(12.0, 58.0)), Align2::LEFT_CENTER, "Folders", 12.0, palette::TEXT_MUTED);
    text(painter, at(rect, Pos2::new(12.0, 162.0)), Align2::LEFT_CENTER, "Albums", 12.0, palette::TEXT_MUTED);
    painter.rect_filled(
        area(rect, 0.0, STAGE.y - STATUS_H, STAGE.x, STATUS_H),
        Rounding::ZERO,
        palette::TOOLBAR_BG,
    );
    text(painter, at(rect, Pos2::new(10.0, STAGE.y - 11.0)), Align2::LEFT_CENTER, status, 11.5, palette::TEXT_MUTED);
}

/// One line of the folder or album list.
pub(super) fn side_row(painter: &egui::Painter, rect: Rect, y: f32, indent: f32, label: &str, selected: bool) {
    if selected {
        painter.rect_filled(area(rect, 6.0, y - 12.0, SIDE_W - 12.0, 24.0), Rounding::same(3.0), palette::ALIST_SELECTED);
    }
    let colour = if selected { Color32::WHITE } else { palette::TEXT_PRIMARY };
    text(painter, at(rect, Pos2::new(16.0 + indent, y)), Align2::LEFT_CENTER, label, 12.5, colour);
}

/// The folder title and photo count above the grid.
pub(super) fn header(painter: &egui::Painter, rect: Rect, title: &str, width: f32) {
    painter.rect_filled(area(rect, SIDE_W, TOOLBAR_H, width, HEADER_H), Rounding::ZERO, palette::ALABEL_FOLDER_BG);
    text(painter, at(rect, Pos2::new(SIDE_W + 12.0, TOOLBAR_H + HEADER_H / 2.0)), Align2::LEFT_CENTER, title, 13.0, palette::ALAYOUT_TITLE_TEXT);
}

/// A thumbnail with its file name, outlined in blue when selected. `badge` is a tag shown on it.
pub(super) fn thumb(
    painter: &egui::Painter,
    rect: Rect,
    slot: usize,
    cols: usize,
    which: usize,
    selected: bool,
    badge: Option<&str>,
    name: &str,
) {
    let centre = at(rect, cell_centre(slot, cols));
    let cell = Rect::from_center_size(centre, Vec2::new(108.0, 80.0));
    if selected {
        painter.rect_filled(cell.expand(4.0), Rounding::same(4.0), Color32::from_rgb(0x00, 0x9E, 0xFF));
    }
    draw_photo(&painter.with_clip_rect(cell.intersect(painter.clip_rect())), cell, which);
    if let Some(tag) = badge {
        let label = format!("#{tag}");
        let galley = painter.layout_no_wrap(label, egui::FontId::proportional(10.5), Color32::WHITE);
        let chip = Rect::from_min_size(
            cell.left_bottom() + Vec2::new(3.0, -18.0),
            galley.size() + Vec2::new(8.0, 4.0),
        );
        painter.rect_filled(chip, Rounding::same(3.0), palette::ALIST_SELECTED);
        painter.galley(chip.min + Vec2::new(4.0, 2.0), galley, Color32::WHITE);
    }
    text(painter, cell.center_bottom() + Vec2::new(0.0, 12.0), Align2::CENTER_CENTER, name, 11.0, palette::TEXT_PRIMARY);
}

/// A small pop-up menu whose first row sits at `top_left`. `lit` is the row the pointer is on.
pub(super) fn menu(painter: &egui::Painter, rect: Rect, top_left: Pos2, width: f32, rows: &[&str], lit: Option<usize>) {
    let menu = area(rect, top_left.x, top_left.y, width, rows.len() as f32 * 24.0 + 8.0);
    painter.rect(menu, Rounding::same(5.0), Color32::from_rgb(0xFA, 0xF9, 0xF6), Stroke::new(1.0_f32, palette::ALIST_SELECTED));
    for (i, label) in rows.iter().enumerate() {
        let line = Rect::from_min_size(menu.min + Vec2::new(4.0, 4.0 + i as f32 * 24.0), Vec2::new(width - 8.0, 22.0));
        let on = lit == Some(i);
        if on {
            painter.rect_filled(line, Rounding::same(3.0), palette::ALIST_SELECTED);
        }
        let colour = if on { Color32::WHITE } else { palette::TEXT_PRIMARY };
        text(painter, line.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, label, 12.5, colour);
    }
}

/// Middle of row `i` of a menu whose first row's top-left is `top_left`.
pub(super) fn menu_row(top_left: Pos2, width: f32, i: usize) -> Pos2 {
    Pos2::new(top_left.x + width / 2.0, top_left.y + 4.0 + 11.0 + i as f32 * 24.0)
}

/// A one-line text box, with the words typed so far and a caret while it has focus.
pub(super) fn text_box(painter: &egui::Painter, rect: Rect, boxed: Rect, typed: &str, hint: &str, focus: bool) {
    let boxed = boxed.translate(rect.min.to_vec2());
    painter.rect(
        boxed,
        Rounding::same(3.0),
        Color32::WHITE,
        Stroke::new(if focus { 2.0_f32 } else { 1.0_f32 }, if focus { palette::ALIST_SELECTED } else { palette::BORDER_LIGHT }),
    );
    if typed.is_empty() {
        text(painter, boxed.left_center() + Vec2::new(6.0, 0.0), Align2::LEFT_CENTER, hint, 11.5, palette::TEXT_MUTED);
    } else {
        text(painter, boxed.left_center() + Vec2::new(6.0, 0.0), Align2::LEFT_CENTER, typed, 12.0, palette::TEXT_PRIMARY);
    }
}

/// The first `count` characters of `word`.
pub(super) fn typed(word: &str, count: usize) -> String {
    word.chars().take(count).collect()
}

/// Draws what goes over a scene (the note, the pointer and its clicks) and returns the caption
/// and step for `t` seconds.
pub(super) fn finish(
    painter: &egui::Painter,
    rect: Rect,
    t: f32,
    duration: f32,
    notes: Vec<super::Callout>,
    clicks: &[(f32, Pos2)],
    captions: &[(f32, &'static str)],
) -> (&'static str, (usize, usize)) {
    if let Some((note, alpha)) = super::note_at(notes, t, duration) {
        super::draw_callout(painter, rect, &note, alpha);
    }
    let age = clicks.iter().map(|(when, _)| t - when).find(|age| (0.0..super::RIPPLE_SECS).contains(age));
    super::draw_cursor(painter, rect, super::travel(clicks, t), age);
    let step = captions.iter().rposition(|(from, _)| t >= *from).unwrap_or(0);
    (captions[step].1, (step + 1, captions.len()))
}

/// A key being pressed, shown low in the middle of the stage.
pub(super) fn key_cap(painter: &egui::Painter, rect: Rect, key: &str) {
    let cap = Rect::from_center_size(at(rect, Pos2::new(STAGE.x / 2.0, STAGE.y - 52.0)), Vec2::new(46.0, 40.0));
    painter.rect(cap, Rounding::same(7.0), Color32::from_rgb(0x2B, 0x2F, 0x36), Stroke::new(2.0_f32, Color32::from_rgb(0xFF, 0xB0, 0x20)));
    text(painter, cap.center(), Align2::CENTER_CENTER, key, 19.0, Color32::WHITE);
}
