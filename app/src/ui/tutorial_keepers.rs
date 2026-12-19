//! The "choose the keepers" tutorial: compare three similar photos, zoom in on all of them, then
//! rate the best and reject the worst without leaving Compare.

use super::library::{at, cell_centre, chrome, finish, header, key_cap, side_row, text, thumb, FOLDER_ROW_Y, SIDE_W};
use super::watch::{button, window};
use super::{draw_flag_chip, draw_photo, Callout, Flag, STAGE};
use crate::theme::palette;
use egui::{Align2, Color32, Pos2, Rect, Rounding, Stroke, Vec2};

pub(super) const DURATION: f32 = 29.0;

pub(super) const HEADING: &str = "Choose the keepers without leaving Compare";
pub(super) const TIPS: &[(&str, &str)] = &[
    ("Open it", "Select two or more similar photos and press C, or click Compare."),
    ("Zoom", "Scroll, double-click or press + to zoom. All the photos move together."),
    ("Pick a photo", "Click it, or use the Left and Right arrows."),
    ("Judge it", "Press 1 to 5 for stars and 0 to remove them. P picks, X rejects and U unflags."),
    ("Close", "Press C or Esc. Your stars and flags are already saved."),
];

// --- The script -----------------------------------------------------------------------------

const COMPARE_AT: f32 = 6.0;
const ZOOM_AT: f32 = 9.0;
const FIT_AT: f32 = 13.0;
const STARS_AT: f32 = 17.5;
const REJECT_AT: f32 = 21.5;
const CLOSE_AT: f32 = 25.0;

const COLS: usize = 4;
const BOXES: [Pos2; 3] = [Pos2::new(200.0, 215.0), Pos2::new(380.0, 215.0), Pos2::new(560.0, 215.0)];
const WINDOW: Rect = Rect::from_min_max(Pos2::new(100.0, 70.0), Pos2::new(660.0, 370.0));
const NAMES: [&str; 4] = ["Heron_1", "Heron_2", "Heron_3", "Meadow"];

fn clicks() -> [(f32, Pos2); 6] {
    [
        (1.8, cell_centre(0, COLS)),
        (3.0, cell_centre(1, COLS)),
        (4.2, cell_centre(2, COLS)),
        (ZOOM_AT, BOXES[0]),
        (15.5, BOXES[1]),
        (19.8, BOXES[2]),
    ]
}

/// The key being pressed at `t`, if any.
fn key(t: f32) -> Option<&'static str> {
    [(COMPARE_AT, "C"), (FIT_AT, "F"), (STARS_AT, "5"), (REJECT_AT, "X"), (CLOSE_AT, "C")]
        .into_iter()
        .find(|(when, _)| (when - 0.5..when + 0.6).contains(&t))
        .map(|(_, key)| key)
}

const CAPTIONS: [(f32, &str); 7] = [
    (0.0, "Select similar photos: click one, then Ctrl-click the others."),
    (COMPARE_AT - 0.6, "Press C to compare them."),
    (ZOOM_AT - 0.5, "Double-click to zoom in. Every photo moves together."),
    (FIT_AT - 0.5, "Press F to see the whole photos again."),
    (15.0, "Click the best one and press 5 for five stars."),
    (19.3, "Click the worst one and press X to reject it."),
    (CLOSE_AT - 0.5, "Press C to close. Your choices are saved."),
];

fn notes() -> Vec<Callout> {
    let c = |from, to, text, target: Pos2, note: Pos2| Callout { from, to, text, target, note };
    vec![
        c(0.3, 1.6, "Three tries at the same shot", cell_centre(1, COLS), Pos2::new(430.0, 260.0)),
        c(7.0, 8.6, "Double-click to look closer", BOXES[0], Pos2::new(260.0, 400.0)),
        c(9.6, 12.2, "The same spot in all three", BOXES[1], Pos2::new(380.0, 400.0)),
        c(18.1, 19.4, "Five stars, saved", BOXES[1], Pos2::new(380.0, 400.0)),
        c(22.1, 24.2, "Rejected, not deleted", BOXES[2], Pos2::new(560.0, 400.0)),
        c(26.0, DURATION, "The stars and flag show on the thumbnails", cell_centre(1, COLS), Pos2::new(470.0, 280.0)),
    ]
}

// --- Drawing --------------------------------------------------------------------------------

pub(super) fn draw(painter: &egui::Painter, rect: Rect, t: f32) -> (&'static str, (usize, usize)) {
    chrome(painter, rect, false, "");
    side_row(painter, rect, FOLDER_ROW_Y, 0.0, "Birds (4)", true);
    header(painter, rect, "Birds  -  4 photos", STAGE.x - SIDE_W);
    let selected = if t >= CLOSE_AT { 0 } else { [1.8, 3.0, 4.2].iter().filter(|&&when| t >= when).count() };
    for slot in 0..4 {
        thumb(painter, rect, slot, COLS, usize::from(slot < 3), slot < selected, None, NAMES[slot]);
        let corner = at(rect, cell_centre(slot, COLS)) - Vec2::new(50.0, 36.0);
        if slot == 1 && t >= STARS_AT {
            stars(painter, corner + Vec2::new(2.0, 66.0), 5, 5.0);
        }
        if slot == 2 && t >= REJECT_AT {
            draw_flag_chip(painter, corner, Flag::Rejected);
        }
    }
    if (COMPARE_AT..CLOSE_AT).contains(&t) {
        draw_compare(painter, rect, t);
    }
    if let Some(key) = key(t) {
        key_cap(painter, rect, key);
    }
    finish(painter, rect, t, DURATION, notes(), &clicks(), &CAPTIONS)
}

fn stars(painter: &egui::Painter, left: Pos2, count: u8, radius: f32) {
    for n in 0..count {
        let centre = left + Vec2::new(radius + n as f32 * radius * 2.3, 0.0);
        crate::ui::photo_viewer::paint_star(painter, centre, radius, Color32::from_rgb(0xF2, 0xB7, 0x2D));
    }
}

fn draw_compare(painter: &egui::Painter, rect: Rect, t: f32) {
    let dialog = WINDOW.translate(rect.min.to_vec2());
    window(painter, dialog, "Compare Photos");
    text(painter, at(rect, Pos2::new(116.0, 110.0)), Align2::LEFT_CENTER, "Every photo is at the same scale.", 11.5, palette::TEXT_MUTED);
    let zoom = if (ZOOM_AT..FIT_AT).contains(&t) { 2.4 } else { 1.0 };
    let selected = if t >= 19.8 { Some(2) } else { (t >= 15.5).then_some(1) };
    for (i, centre) in BOXES.iter().enumerate() {
        let square = Rect::from_center_size(at(rect, *centre), Vec2::splat(164.0));
        painter.rect_filled(square, Rounding::same(3.0), Color32::from_rgb(0xE8, 0xE8, 0xE8));
        let photo = Rect::from_center_size(square.center(), Vec2::new(164.0, 123.0) * zoom);
        draw_photo(&painter.with_clip_rect(square.intersect(photo)), photo, 1);
        if selected == Some(i) {
            painter.rect_stroke(square, Rounding::same(3.0), Stroke::new(3.0_f32, Color32::from_rgb(0x00, 0x9E, 0xFF)));
        }
        if i == 1 && t >= STARS_AT {
            stars(painter, square.left_bottom() + Vec2::new(6.0, -10.0), 5, 7.0);
        }
        if i == 2 && t >= REJECT_AT {
            button(painter, square.center_top() + Vec2::new(0.0, 14.0), "REJECTED", Color32::from_rgb(0xB0, 0x3A, 0x33), 11.5);
        }
        text(painter, square.center_bottom() + Vec2::new(0.0, 16.0), Align2::CENTER_CENTER, NAMES[i], 12.0, palette::TEXT_PRIMARY);
    }
}
