//! The "captions and alt text" tutorial: write a caption, describe the photo in alt text, use the
//! bigger window and Copy, then search the captions.

use super::library::{
    area, at, cell_centre, chrome, grey, header, side_row, text, text_box, thumb, typed, FOLDER_ROW_Y,
    INSPECTOR_X, SIDE_W, TOOLBAR_H,
};
use super::watch::{button, window};
use super::{draw_callout, draw_cursor, note_at, path_at, Callout, RIPPLE_SECS, STAGE};
use crate::theme::palette;
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};

pub(super) const DURATION: f32 = 28.0;

pub(super) const HEADING: &str = "Captions and alt text: what each one is for";
pub(super) const TIPS: &[(&str, &str)] = &[
    ("Caption", "Says what the photo means to you: who, where, when, the story. Type it in the Caption box in the Inspector, then click somewhere else."),
    ("Where it shows", "In the Photo Viewer, the caption appears over the bottom of the photo."),
    ("Search captions", "Type caption: and a word in the search box to look only in captions."),
    ("Alt text", "Says what is in the picture, for people who cannot see it. Screen readers read it aloud."),
    ("Pop Out", "Opens a bigger window for longer descriptions, and counts your characters."),
    ("Copy", "Puts the alt text on the clipboard, ready to paste into a website or a post."),
    ("Good alt text", "Start with what matters most, keep it to a sentence or two, and leave out the words photo of."),
    ("Where it is kept", "In a small file in the photo's folder, not inside the photo. It goes along when you move, rename or export the photo in PicCraft."),
];

const CAPTION: &str = "First light on the ridge";
const ALT: &str = "A pale sun rising behind layered blue mountains.";
const SEARCH: &str = "caption:ridge";

// --- Positions ------------------------------------------------------------------------------

const COLS: usize = 3;
const CAP_BOX: Rect = Rect::from_min_max(Pos2::new(578.0, 118.0), Pos2::new(752.0, 142.0));
const CAP_POS: Pos2 = Pos2::new(660.0, 130.0);
const ALT_BOX: Rect = Rect::from_min_max(Pos2::new(578.0, 190.0), Pos2::new(752.0, 262.0));
const ALT_POS: Pos2 = Pos2::new(660.0, 226.0);
const POP_OUT: Pos2 = Pos2::new(714.0, 172.0);
const WINDOW: Rect = Rect::from_min_max(Pos2::new(190.0, 100.0), Pos2::new(560.0, 340.0));
const COPY_BTN: Pos2 = Pos2::new(250.0, 308.0);
const DONE_BTN: Pos2 = Pos2::new(520.0, 308.0);
const SEARCH_BOX: Rect = Rect::from_min_max(Pos2::new(470.0, 9.0), Pos2::new(690.0, 31.0));
const SEARCH_POS: Pos2 = Pos2::new(580.0, 20.0);
const BLANK: Pos2 = Pos2::new(420.0, 380.0);

fn thumb_pos(i: usize) -> Pos2 {
    cell_centre(i, COLS)
}

// --- The script -----------------------------------------------------------------------------

const SAVED_AT: f32 = 7.4;
const OPEN_AT: f32 = 13.2;
const COPIED_AT: f32 = 16.0;
const CLOSED_AT: f32 = 19.6;
const FILTERED_AT: f32 = 24.0;

fn clicks() -> [(f32, Pos2); 8] {
    [
        (1.8, thumb_pos(0)),
        (3.0, CAP_POS),
        (SAVED_AT, BLANK),
        (9.0, ALT_POS),
        (OPEN_AT, POP_OUT),
        (COPIED_AT, COPY_BTN),
        (CLOSED_AT, DONE_BTN),
        (22.0, SEARCH_POS),
    ]
}

fn cursor(t: f32) -> Pos2 {
    let start = Pos2::new(600.0, 330.0);
    let mut points: Vec<(f32, Pos2)> = vec![(0.0, start), (1.0, start)];
    let mut at = start;
    for (when, target) in clicks() {
        let leave = (when - 1.0).max(points.last().map_or(0.0, |p| p.0));
        points.push((leave, at));
        points.push((when - 0.15, target));
        points.push((when, target));
        at = target;
    }
    points.push((DURATION, at));
    path_at(&points, t)
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Screen {
    pub selected: bool,
    pub caption_typed: usize,
    pub caption_focus: bool,
    pub caption_saved: bool,
    pub alt_typed: usize,
    pub alt_focus: bool,
    pub window: bool,
    pub copied: bool,
    pub search_typed: usize,
    pub search_focus: bool,
    pub filtered: bool,
}

pub(super) fn screen(t: f32) -> Screen {
    let within = |a: f32, b: f32| t >= a && t < b;
    let count = |from: f32, per: f32, total: usize| -> usize {
        if t < from { 0 } else { (((t - from) / per) as usize).min(total) }
    };
    Screen {
        selected: t >= 1.8,
        caption_typed: count(3.3, 0.14, CAPTION.len()),
        caption_focus: within(3.0, SAVED_AT),
        caption_saved: t >= SAVED_AT,
        alt_typed: count(9.3, 0.06, ALT.len()),
        alt_focus: within(9.0, OPEN_AT),
        window: within(OPEN_AT, CLOSED_AT),
        copied: within(COPIED_AT, CLOSED_AT - 0.4),
        search_typed: count(22.4, 0.1, SEARCH.len()),
        search_focus: t >= 22.0,
        filtered: t >= FILTERED_AT,
    }
}

const CAPTIONS: [(f32, &str); 8] = [
    (0.0, "Click a photo to select it."),
    (3.0, "Type a caption: what the photo means to you."),
    (SAVED_AT, "Click anywhere else, and the caption is saved for you."),
    (9.0, "Alt text describes what is in the picture, for people who cannot see it."),
    (OPEN_AT, "Pop Out opens a bigger window for longer descriptions."),
    (15.4, "Copy puts the alt text on the clipboard, ready to paste into a post."),
    (CLOSED_AT, "Done keeps your words."),
    (22.0, "Type caption: in the search box to look only in captions."),
];

pub(super) fn notes() -> Vec<Callout> {
    let c = |from, to, text, target: Pos2, note: Pos2| Callout { from, to, text, target, note };
    vec![
        c(0.3, 1.7, "Click a photo to select it", thumb_pos(0), Pos2::new(420.0, 330.0)),
        c(2.0, 2.95, "The Caption box is in the Inspector", CAP_POS, Pos2::new(430.0, 330.0)),
        c(5.8, 7.3, "What the photo means to you", Pos2::new(640.0, 150.0), Pos2::new(420.0, 330.0)),
        c(7.6, 8.9, "Saved. No button needed", Pos2::new(60.0, 438.0), Pos2::new(380.0, 330.0)),
        c(9.1, 12.8, "What is in the picture", ALT_POS, Pos2::new(420.0, 330.0)),
        c(13.4, 15.8, "A bigger window, with a character count", Pos2::new(380.0, 290.0), Pos2::new(380.0, 400.0)),
        c(16.1, 19.4, "Copied. Now paste it into a website or post", COPY_BTN, Pos2::new(400.0, 390.0)),
        c(19.8, 21.8, "The caption and alt text stay with the photo", Pos2::new(660.0, 130.0), Pos2::new(400.0, 390.0)),
        c(22.2, 23.9, "Search only the captions", SEARCH_POS, Pos2::new(420.0, 390.0)),
        c(24.2, DURATION, "Only the matching photo is left", thumb_pos(0), Pos2::new(420.0, 330.0)),
    ]
}

// --- Drawing --------------------------------------------------------------------------------

pub(super) fn draw(painter: &egui::Painter, rect: Rect, t: f32) -> (&'static str, (usize, usize)) {
    draw_screen(painter, rect, &screen(t));
    if let Some((note, alpha)) = note_at(notes(), t, DURATION) {
        draw_callout(painter, rect, &note, alpha);
    }
    let age = clicks()
        .iter()
        .map(|(when, _)| t - when)
        .find(|age| (0.0..RIPPLE_SECS).contains(age));
    draw_cursor(painter, rect, cursor(t), age);
    let step = CAPTIONS.iter().rposition(|(from, _)| t >= *from).unwrap_or(0);
    (CAPTIONS[step].1, (step + 1, CAPTIONS.len()))
}

const NAMES: [&str; 6] = ["IMG_0412", "IMG_0413", "IMG_0414", "IMG_0415", "IMG_0416", "IMG_0417"];

/// Text wrapped to `width`, drawn from `top_left`.
fn paragraph(painter: &egui::Painter, top_left: Pos2, words: &str, size: f32, width: f32) {
    let galley = painter.layout(words.to_string(), FontId::proportional(size), palette::TEXT_PRIMARY, width);
    painter.galley(top_left, galley, palette::TEXT_PRIMARY);
}

fn draw_screen(painter: &egui::Painter, rect: Rect, s: &Screen) {
    let status = if s.caption_saved && !s.window && s.alt_typed == 0 { "Caption saved: IMG_0412" } else { "" };
    chrome(painter, rect, false, status);

    // The search box.
    text_box(painter, rect, SEARCH_BOX, &typed(SEARCH, s.search_typed), "Search photos, folders, or tags...", s.search_focus);

    side_row(painter, rect, FOLDER_ROW_Y, 0.0, "Holiday Photos (6)", true);
    let (count, title) = if s.filtered { (1, "Holiday Photos  -  1 of 6 photos") } else { (6, "Holiday Photos  -  6 photos") };
    header(painter, rect, title, INSPECTOR_X - SIDE_W);
    for slot in 0..count {
        thumb(painter, rect, slot, COLS, slot, s.selected && slot == 0, None, NAMES[slot]);
    }

    // The Inspector.
    let panel = area(rect, INSPECTOR_X, TOOLBAR_H, STAGE.x - INSPECTOR_X, STAGE.y - TOOLBAR_H - 22.0);
    painter.rect_filled(panel, Rounding::ZERO, Color32::from_rgb(0xF3, 0xF1, 0xEC));
    text(painter, at(rect, Pos2::new(INSPECTOR_X + 12.0, 56.0)), Align2::LEFT_CENTER, "Inspector", 12.0, palette::TEXT_MUTED);
    if !s.selected {
        text(painter, at(rect, Pos2::new(INSPECTOR_X + 12.0, 80.0)), Align2::LEFT_CENTER, "Select a photo", 13.0, palette::TEXT_PRIMARY);
        return;
    }
    text(painter, at(rect, Pos2::new(INSPECTOR_X + 12.0, 80.0)), Align2::LEFT_CENTER, NAMES[0], 13.0, palette::TEXT_PRIMARY);
    text(painter, at(rect, Pos2::new(INSPECTOR_X + 12.0, 106.0)), Align2::LEFT_CENTER, "Caption", 12.0, palette::TEXT_MUTED);
    text_box(painter, rect, CAP_BOX, &typed(CAPTION, s.caption_typed), "", s.caption_focus);
    text(painter, at(rect, Pos2::new(INSPECTOR_X + 12.0, 172.0)), Align2::LEFT_CENTER, "Alt text", 12.0, palette::TEXT_MUTED);
    button(painter, at(rect, POP_OUT - Vec2::new(14.0, 0.0)), "Pop Out", grey(), 11.0);
    let alt_box = ALT_BOX.translate(rect.min.to_vec2());
    painter.rect(
        alt_box,
        Rounding::same(3.0),
        Color32::WHITE,
        Stroke::new(if s.alt_focus { 2.0_f32 } else { 1.0_f32 }, if s.alt_focus { palette::ALIST_SELECTED } else { palette::BORDER_LIGHT }),
    );
    paragraph(painter, alt_box.min + Vec2::new(6.0, 5.0), &typed(ALT, s.alt_typed), 11.5, alt_box.width() - 12.0);

    if s.window {
        let dialog = WINDOW.translate(rect.min.to_vec2());
        window(painter, dialog, "Alt Text");
        paragraph(painter, dialog.min + Vec2::new(14.0, 44.0), ALT, 15.0, dialog.width() - 28.0);
        let count = format!("{} characters", ALT.chars().count());
        text(painter, dialog.left_top() + Vec2::new(14.0, 190.0), Align2::LEFT_CENTER, &count, 12.0, palette::TEXT_MUTED);
        button(painter, at(rect, COPY_BTN - Vec2::new(20.0, 0.0)), "Copy", grey(), 12.5);
        if s.copied {
            let pill = Rect::from_min_size(at(rect, Pos2::new(300.0, 296.0)), Vec2::new(70.0, 22.0));
            painter.rect_filled(pill, Rounding::same(11.0), Color32::from_rgb(0x2E, 0x7D, 0x47));
            text(painter, pill.center(), Align2::CENTER_CENTER, "Copied", 12.0, Color32::WHITE);
        }
        button(painter, at(rect, DONE_BTN - Vec2::new(20.0, 0.0)), "Done", palette::ALIST_SELECTED, 12.5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_caption_is_typed_saved_then_the_alt_text_is_copied_and_searched() {
        assert!(!screen(1.0).selected && screen(2.0).selected);
        assert_eq!(screen(7.0).caption_typed, CAPTION.len());
        assert!(screen(SAVED_AT + 0.1).caption_saved && !screen(SAVED_AT - 0.1).caption_saved);
        assert_eq!(screen(12.6).alt_typed, ALT.len());
        assert!(screen(14.0).window && !screen(12.0).window);
        assert!(screen(17.0).copied && !screen(14.0).copied);
        assert!(!screen(CLOSED_AT + 0.1).window);
        assert!(!screen(23.0).filtered && screen(DURATION).filtered);
    }

    #[test]
    fn the_pointer_is_on_its_target_and_the_notes_take_turns() {
        for (when, target) in clicks() {
            assert!((cursor(when) - target).length() < 1.0, "at {when}s");
        }
        let all = notes();
        for pair in all.windows(2) {
            assert!(pair[0].to <= pair[1].from, "'{}' overlaps '{}'", pair[0].text, pair[1].text);
        }
        for n in &all {
            for p in [n.target, n.note] {
                assert!(p.x >= 0.0 && p.x <= STAGE.x && p.y >= 0.0 && p.y <= STAGE.y, "{}", n.text);
            }
        }
    }
}
