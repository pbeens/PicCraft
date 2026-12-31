//! The "correct the colors" tutorial: a photo taken under a yellow lamp, put right by clicking
//! something white. A click on something blue shows what goes wrong, and how to put it right.
//!
//! The colors and the sliders come from the Edit panel's own calculation, so they are what
//! PicCraft would show for this photo.

use super::library::{area, at, finish, grey, text};
use super::watch::button;
use super::{Callout, STAGE};
use crate::photo_edit::{neutral, Edits, Pixels, Tuning};
use crate::theme::palette;
use egui::{Align2, Color32, Pos2, Rect, Rounding, Stroke, Vec2};

pub(super) const DURATION: f32 = 34.0;

pub(super) const HEADING: &str = "Correct the colors with one click";
pub(super) const TIPS: &[(&str, &str)] = &[
    ("When to use it", "When the whole photo looks too yellow, blue, green or pink."),
    ("Where it is", "Click Edit, open Color, then click Pick a Neutral Gray or White."),
    ("What to click", "Something that is really white or gray, such as a shirt, paper, pavement or a wall."),
    ("What to avoid", "Anything with a color of its own, and spots so bright or dark that they have no detail."),
    ("Not right yet?", "Click the button again and try another spot, or move Temperature and Tint yourself."),
    ("Saving", "Nothing changes until you click Save, and your original is kept."),
];

// --- The script -----------------------------------------------------------------------------

const EDIT_AT: f32 = 3.6;
const COLOR_AT: f32 = 6.4;
const PICK_AT: f32 = 9.2;
const MUG_AT: f32 = 12.4;
const AGAIN_AT: f32 = 17.0;
const BOOK_AT: f32 = 19.4;
const THIRD_AT: f32 = 23.6;
const WALL_AT: f32 = 26.0;
const SAVE_AT: f32 = 30.6;
/// How long the colors take to change, so that the change is easy to see.
const CHANGE_SECS: f32 = 0.6;

const PANEL_W: f32 = 204.0;
const TOP_H: f32 = 36.0;
const EDIT_BTN: Pos2 = Pos2::new(724.0, 18.0);
const COLOR_ROW: Pos2 = Pos2::new(60.0, 116.0);
const PICK_BTN: Pos2 = Pos2::new(PANEL_W / 2.0, 148.0);
const SAVE_BTN: Pos2 = Pos2::new(PANEL_W / 2.0, 422.0);

/// The light the photo was taken in: a yellow lamp.
const LAMP: [f32; 3] = [1.0, 0.92, 0.73];
/// What the things in the photo look like in daylight.
const WALL: [f32; 3] = [0.74, 0.74, 0.74];
const MUG: [f32; 3] = [0.99, 0.99, 0.99];
const BOOK: [f32; 3] = [0.20, 0.35, 0.72];

/// Places in the photo, from 0 to 1 across and down.
const ON_MUG: Vec2 = Vec2::new(0.545, 0.56);
const ON_BOOK: Vec2 = Vec2::new(0.20, 0.665);
const ON_WALL: Vec2 = Vec2::new(0.30, 0.25);

/// The photo on screen, beside the Edit panel once that is open.
fn photo(t: f32) -> Rect {
    let left = if t >= EDIT_AT { PANEL_W } else { 0.0 };
    let canvas = Rect::from_min_max(Pos2::new(left, TOP_H), STAGE.to_pos2()).shrink(16.0);
    let height = canvas.height().min(canvas.width() / 1.5);
    Rect::from_center_size(canvas.center(), Vec2::new(height * 1.5, height))
}

fn spot(place: Vec2) -> Pos2 {
    let shown = photo(DURATION);
    shown.min + shown.size() * place
}

fn clicks() -> [(f32, Pos2); 9] {
    [
        (EDIT_AT, EDIT_BTN),
        (COLOR_AT, COLOR_ROW),
        (PICK_AT, PICK_BTN),
        (MUG_AT, spot(ON_MUG)),
        (AGAIN_AT, PICK_BTN),
        (BOOK_AT, spot(ON_BOOK)),
        (THIRD_AT, PICK_BTN),
        (WALL_AT, spot(ON_WALL)),
        (SAVE_AT, SAVE_BTN),
    ]
}

/// The Temperature and Tint that PicCraft sets for a click on something of this color.
fn picked(thing: [f32; 3]) -> (f32, f32) {
    let seen = [0, 1, 2].map(|c| thing[c] * LAMP[c]);
    neutral(&Pixels { w: 1, h: 1, px: vec![seen] }, &Edits::default(), [0.5, 0.5]).unwrap_or_default()
}

fn warmed(color: [f32; 3], temperature: f32, tint: f32) -> [f32; 3] {
    let gain = Tuning { temperature, tint, ..Default::default() }.gain();
    [0, 1, 2].map(|c| color[c] * gain[c])
}

/// Temperature and Tint at `t`, sliding to each new choice.
fn sliders(t: f32) -> (f32, f32) {
    let mut now = (0.0, 0.0);
    for (when, thing) in [(MUG_AT, MUG), (BOOK_AT, BOOK), (WALL_AT, WALL)] {
        let k = ((t - when) / CHANGE_SECS).clamp(0.0, 1.0);
        let to = picked(thing);
        now = (now.0 + (to.0 - now.0) * k, now.1 + (to.1 - now.1) * k);
    }
    now
}

/// Whether the button is waiting for a click in the photo.
fn picking(t: f32) -> bool {
    [(PICK_AT, MUG_AT), (AGAIN_AT, BOOK_AT), (THIRD_AT, WALL_AT)].iter().any(|(from, to)| (*from..*to).contains(&t))
}

const CAPTIONS: [(f32, &str); 9] = [
    (0.0, "This photo was taken under a lamp, so everything looks yellow."),
    (EDIT_AT - 1.0, "Click Edit. Everything for editing opens on the left."),
    (COLOR_AT - 1.0, "Open the Color section."),
    (PICK_AT - 1.0, "Click Pick a Neutral Gray or White."),
    (MUG_AT - 1.4, "Click something that should be white or gray, like this mug."),
    (MUG_AT + 1.6, "Temperature and Tint are set for you, and the colors look right."),
    (AGAIN_AT - 0.6, "Don't click something with a color of its own. This book is blue, so the photo turns orange."),
    (THIRD_AT - 1.0, "To fix that, click the button again and choose a better spot, like the gray wall."),
    (SAVE_AT - 1.4, "Click Save when you like it. Your original is kept."),
];

fn notes() -> Vec<Callout> {
    let c = |from, to, text, target: Pos2, note: Pos2| Callout { from, to, text, target, note };
    let before = photo(0.0);
    vec![
        c(0.4, 2.6, "This mug is white, but looks yellow", before.min + before.size() * ON_MUG, Pos2::new(380.0, 90.0)),
        c(4.0, 6.0, "Everything for editing is in this panel", Pos2::new(110.0, 84.0), Pos2::new(400.0, 90.0)),
        c(9.6, 11.2, "Now PicCraft waits for a click in the photo", PICK_BTN, Pos2::new(430.0, 90.0)),
        c(13.2, 16.2, "The mug is white, and the other colors are right too", spot(ON_MUG), Pos2::new(480.0, 90.0)),
        c(20.2, 22.8, "Too orange: the book was never gray", spot(ON_BOOK), Pos2::new(480.0, 90.0)),
        c(26.8, 29.4, "Both sliders moved back by themselves", Pos2::new(192.0, 207.0), Pos2::new(480.0, 400.0)),
    ]
}

// --- Drawing --------------------------------------------------------------------------------

pub(super) fn draw(painter: &egui::Painter, rect: Rect, t: f32) -> (&'static str, (usize, usize)) {
    painter.rect_filled(rect, Rounding::same(4.0), palette::VIEWER_CANVAS_BG);
    let editing = t >= EDIT_AT;
    let left = if editing { PANEL_W } else { 0.0 };
    painter.rect_filled(area(rect, left, 0.0, STAGE.x - left, TOP_H), Rounding::ZERO, palette::VIEWER_BAR_BG);
    button(painter, at(rect, Pos2::new(left + 72.0, 18.0)), "< Back to Library", palette::ALIST_SELECTED, 12.5);
    text(painter, at(rect, Pos2::new(left + 146.0, 18.0)), Align2::LEFT_CENTER, "Kitchen_Table.jpg", 13.0, Color32::WHITE);
    button(painter, at(rect, EDIT_BTN), "Edit", if editing { palette::ALIST_SELECTED } else { grey() }, 12.5);
    button(painter, at(rect, Pos2::new(668.0, 18.0)), "Inspector", grey(), 12.5);

    draw_table(painter, photo(t).translate(rect.min.to_vec2()), sliders(t));
    if editing { draw_panel(painter, rect, t); }
    finish(painter, rect, t, DURATION, notes(), &clicks(), &CAPTIONS)
}

/// The Edit panel, with the Color section opened on the way.
fn draw_panel(painter: &egui::Painter, rect: Rect, t: f32) {
    painter.rect_filled(area(rect, 0.0, 0.0, PANEL_W, STAGE.y), Rounding::ZERO, palette::ALIST_BG);
    text(painter, at(rect, Pos2::new(12.0, 20.0)), Align2::LEFT_CENTER, "Edit", 17.0, palette::ALAYOUT_TITLE_TEXT);
    let open = t >= COLOR_AT;
    let section = |y: f32, name: &str, open: bool| {
        painter.rect_filled(area(rect, 8.0, y - 12.0, PANEL_W - 16.0, 24.0), Rounding::ZERO, palette::TOOLBAR_BG);
        text(painter, at(rect, Pos2::new(16.0, y)), Align2::LEFT_CENTER, name, 11.5, palette::ALAYOUT_TITLE_TEXT);
        text(painter, at(rect, Pos2::new(PANEL_W - 20.0, y)), Align2::CENTER_CENTER, if open { "\u{2212}" } else { "+" }, 14.0, palette::ALAYOUT_TITLE_TEXT);
    };
    section(56.0, "BASIC FIXES", false);
    section(86.0, "LIGHT", false);
    section(COLOR_ROW.y, "COLOR", open);
    section(if open { 354.0 } else { 146.0 }, "DETAIL", false);
    if open {
        let on = picking(t);
        let wide = Rect::from_center_size(at(rect, PICK_BTN), Vec2::new(PANEL_W - 16.0, 26.0));
        painter.rect_filled(wide, Rounding::same(4.0), if on { palette::ALIST_SELECTED } else { Color32::from_gray(0xE2) });
        text(painter, wide.center(), Align2::CENTER_CENTER, "Pick a Neutral Gray or White", 12.0, if on { Color32::WHITE } else { palette::TEXT_PRIMARY });
        if on {
            text(painter, at(rect, Pos2::new(12.0, 171.0)), Align2::LEFT_CENTER, "Click something gray or white.", 11.0, palette::TEXT_MUTED);
        }
        let (temperature, tint) = sliders(t);
        for (i, (name, value)) in [("Temperature", temperature), ("Tint", tint), ("Vibrance", 0.0), ("Saturation", 0.0)].into_iter().enumerate() {
            let y = 192.0 + i as f32 * 39.0;
            text(painter, at(rect, Pos2::new(12.0, y)), Align2::LEFT_CENTER, name, 12.0, palette::TEXT_PRIMARY);
            let track = area(rect, 12.0, y + 14.0, 132.0, 5.0);
            painter.rect_filled(track, Rounding::same(2.0), Color32::from_gray(0xD5));
            let knob = Pos2::new(track.center().x + value * track.width() / 2.0, track.center().y);
            painter.circle(knob, 6.5, Color32::WHITE, Stroke::new(1.3_f32, palette::TEXT_PRIMARY));
            text(painter, at(rect, Pos2::new(174.0, y + 16.0)), Align2::CENTER_CENTER, &format!("{:.0}", value * 100.0 + 0.0), 12.0, palette::TEXT_PRIMARY);
        }
    }
    let save = Rect::from_center_size(at(rect, SAVE_BTN), Vec2::new(PANEL_W - 16.0, 28.0));
    let changed = t >= MUG_AT && t < SAVE_AT;
    painter.rect_filled(save, Rounding::same(4.0), if changed { palette::ALIST_SELECTED } else { Color32::from_gray(0xE2) });
    text(painter, save.center(), Align2::CENTER_CENTER, if t >= SAVE_AT { "Saved" } else { "Save" }, 12.5, if changed { Color32::WHITE } else { palette::TEXT_MUTED });
}

/// The photo: a mug, a book and a plant on a table, in the lamp's light and with this correction.
fn draw_table(painter: &egui::Painter, shown: Rect, (temperature, tint): (f32, f32)) {
    let painter = painter.with_clip_rect(shown.intersect(painter.clip_rect()));
    let color = |thing: [f32; 3], light: f32| {
        let c = warmed([0, 1, 2].map(|c| thing[c] * light * LAMP[c]), temperature, tint).map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8);
        Color32::from_rgb(c[0], c[1], c[2])
    };
    let place = |x: f32, y: f32| shown.min + shown.size() * Vec2::new(x, y);
    let block = |x0: f32, y0: f32, x1: f32, y1: f32, round: f32, fill: Color32| {
        painter.rect_filled(Rect::from_min_max(place(x0, y0), place(x1, y1)), Rounding::same(round), fill);
    };
    let size = shown.height();
    const WOOD: [f32; 3] = [0.55, 0.37, 0.24];
    const LEAF: [f32; 3] = [0.25, 0.52, 0.24];
    const CLAY: [f32; 3] = [0.74, 0.42, 0.30];

    block(0.0, 0.0, 1.0, 0.72, 0.0, color(WALL, 1.0));
    block(0.0, 0.70, 1.0, 0.72, 0.0, color(WALL, 0.7));
    block(0.0, 0.72, 1.0, 1.0, 0.0, color(WOOD, 1.0));
    for y in [0.80, 0.89] { block(0.0, y, 1.0, y + 0.006, 0.0, color(WOOD, 0.75)); }

    // Two books: the blue one on a cream one.
    block(0.07, 0.71, 0.36, 0.78, 2.0, color([0.86, 0.80, 0.66], 0.95));
    block(0.09, 0.62, 0.34, 0.71, 2.0, color(BOOK, 1.0));
    block(0.12, 0.655, 0.14, 0.675, 1.0, color(MUG, 0.9));

    // The mug, with its handle and shadow.
    block(0.45, 0.765, 0.70, 0.785, 4.0, color(WOOD, 0.55));
    painter.circle_stroke(place(0.635, 0.58), size * 0.075, Stroke::new(size * 0.03, color(MUG, 0.88)));
    block(0.465, 0.43, 0.625, 0.78, size * 0.03, color(MUG, 1.0));
    block(0.605, 0.45, 0.625, 0.76, 2.0, color(MUG, 0.86));
    block(0.48, 0.43, 0.61, 0.455, size * 0.012, color([0.34, 0.22, 0.14], 1.0));

    // The plant.
    for (x, y, r) in [(0.80, 0.42, 0.10), (0.87, 0.36, 0.11), (0.92, 0.45, 0.09), (0.85, 0.48, 0.10)] {
        painter.circle_filled(place(x, y), size * r, color(LEAF, 0.7 + x * 0.4));
    }
    block(0.79, 0.56, 0.93, 0.78, 3.0, color(CLAY, 1.0));
    block(0.78, 0.55, 0.94, 0.60, 3.0, color(CLAY, 0.88));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_right_spots_correct_the_photo_and_the_blue_book_does_not() {
        let mug = |t: f32| {
            let (temperature, tint) = sliders(t);
            let c = warmed([0, 1, 2].map(|c| MUG[c] * LAMP[c]), temperature, tint);
            c.iter().fold(0.0_f32, |m, v| m.max(*v)) - c.iter().fold(1.0_f32, |m, v| m.min(*v))
        };
        assert!(mug(0.0) > 0.25, "yellow at first");
        assert!(mug(MUG_AT + 1.0) < 0.01, "white after the mug: {}", mug(MUG_AT + 1.0));
        assert!(mug(BOOK_AT + 1.0) > 0.4, "worse after the book: {}", mug(BOOK_AT + 1.0));
        assert!(mug(WALL_AT + 1.0) < 0.01, "right after the wall: {}", mug(WALL_AT + 1.0));
    }

    #[test]
    fn the_notes_take_turns_and_stay_on_the_stage() {
        for pair in notes().windows(2) {
            assert!(pair[0].to <= pair[1].from, "'{}' overlaps '{}'", pair[0].text, pair[1].text);
        }
        for p in notes().iter().flat_map(|n| [n.target, n.note]).chain(clicks().map(|c| c.1)) {
            assert!(Rect::from_min_size(Pos2::ZERO, STAGE).contains(p), "{p:?}");
        }
    }
}
