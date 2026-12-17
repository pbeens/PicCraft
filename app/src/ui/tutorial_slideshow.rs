//! The "Slideshow" tutorial: select some photos, start the slideshow from the View menu, pause
//! it, step with the arrow keys, change the speed from the controls bar, and leave with Esc.

use super::library::{at, cell_centre, chrome, header, menu, menu_row, side_row, text, thumb, grey, SIDE_W};
use super::watch::button;
use super::{draw_callout, draw_cursor, draw_photo, note_at, path_at, Callout, RIPPLE_SECS, STAGE};
use crate::theme::palette;
use egui::{Align2, Color32, Pos2, Rect, Rounding, Stroke, Vec2};

pub(super) const DURATION: f32 = 30.0;

pub(super) const HEADING: &str = "Slideshow: play your photos fullscreen";
pub(super) const TIPS: &[(&str, &str)] = &[
    ("Which photos", "Select two or more photos to play just those. With nothing selected, it plays every photo you can see in the folder, album or search."),
    ("Start it", "Choose View, then Slideshow. In the Photo Viewer there is also a Slideshow button in the top bar."),
    ("Pause and step", "Press Space to pause or play. Press Right for the next photo and Left for the one before."),
    ("Speed", "Move the mouse to show the controls bar. Choose 3, 5, 8 or 10 seconds for each photo. It starts at 5."),
    ("Loop", "With Loop on, the slideshow starts again after the last photo. Turn it off to stop at the end."),
    ("Rejected photos", "Photos you flagged Rejected are skipped, so you do not show the misses."),
    ("Leave", "Press Esc, click Exit, or double-click the photo. The controls hide themselves when the mouse is still."),
];

// --- Positions ------------------------------------------------------------------------------

const COLS: usize = 3;
const NAMES: [&str; 6] = ["Alpine_Sunrise", "Lake_Mist", "Dunes_Dusk", "Harbour_Lights", "Forest_Path", "Ridge_Walk"];
const VIEW_BTN: Pos2 = Pos2::new(340.0, 20.0);
const MENU_AT: Pos2 = Pos2::new(300.0, 34.0);
const MENU_W: f32 = 150.0;
const MENU_ROWS: [&str; 3] = ["Library View", "Photo Viewer", "Slideshow"];
const BAR: Rect = Rect::from_min_max(Pos2::new(150.0, 366.0), Pos2::new(610.0, 412.0));
const BAR_Y: f32 = 389.0;
/// The seconds choices on the controls bar, and where each sits.
const SECS: [(u32, f32); 4] = [(3, 345.0), (5, 387.0), (8, 429.0), (10, 474.0)];
const LOOP_X: f32 = 530.0;
const EXIT_X: f32 = 585.0;

fn thumb_pos(slot: usize) -> Pos2 {
    cell_centre(slot, COLS)
}

fn secs_pos(secs: u32) -> Pos2 {
    let x = SECS.iter().find(|(s, _)| *s == secs).map_or(0.0, |(_, x)| *x);
    Pos2::new(x, BAR_Y)
}

// --- The script -----------------------------------------------------------------------------

const FIRST_AT: f32 = 1.8;
const LAST_AT: f32 = 3.2;
const MENU_OPEN_AT: f32 = 5.0;
const START_AT: f32 = 6.8;
/// When each photo of the slideshow first appears, and why.
const PHOTO_AT: [f32; 4] = [START_AT, 10.4, 14.2, 24.0];
const PAUSE_AT: f32 = 11.2;
const RESUME_AT: f32 = 13.2;
const NEXT_KEY_AT: f32 = 14.2;
const SPEED_AT: f32 = 18.8;
const CONTROLS_FROM: f32 = 17.6;
const CONTROLS_TO: f32 = 21.8;
const ESC_AT: f32 = 26.8;
const KEY_SECS: f32 = 1.0;

/// The key presses shown as a small key cap, with the time they happen.
const KEYS: [(f32, &str); 4] = [(PAUSE_AT, "Space"), (RESUME_AT, "Space"), (NEXT_KEY_AT, "Right"), (ESC_AT, "Esc")];

fn clicks() -> [(f32, Pos2); 5] {
    [
        (FIRST_AT, thumb_pos(0)),
        (LAST_AT, thumb_pos(3)),
        (MENU_OPEN_AT, VIEW_BTN),
        (START_AT, menu_row(MENU_AT, MENU_W, 2)),
        (SPEED_AT, secs_pos(10)),
    ]
}

fn cursor(t: f32) -> Pos2 {
    let start = Pos2::new(660.0, 330.0);
    let mut points: Vec<(f32, Pos2)> = vec![(0.0, start), (0.8, start)];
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

/// Whether the pointer is drawn. The slideshow hides it, and it comes back with the controls.
fn pointer_shown(t: f32) -> bool {
    t < START_AT + 0.4 || (CONTROLS_FROM..CONTROLS_TO).contains(&t) || t >= ESC_AT + 0.6
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Show {
    pub photo: usize,
    pub paused: bool,
    pub controls: bool,
    pub hint: bool,
    /// Seconds each photo stays: 5 at first, 10 once chosen.
    pub secs: u32,
    pub key: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Screen {
    pub selected: Vec<usize>,
    pub menu: bool,
    pub show: Option<Show>,
}

pub(super) fn screen(t: f32) -> Screen {
    let selected = if t < FIRST_AT {
        vec![]
    } else if t < LAST_AT {
        vec![0]
    } else {
        vec![0, 1, 2, 3]
    };
    let playing = (START_AT..ESC_AT).contains(&t);
    let show = playing.then(|| Show {
        photo: PHOTO_AT.iter().rposition(|&at| t >= at).unwrap_or(0),
        paused: (PAUSE_AT..RESUME_AT).contains(&t),
        controls: (CONTROLS_FROM..CONTROLS_TO).contains(&t),
        hint: t < START_AT + 3.4 || (CONTROLS_FROM..CONTROLS_TO).contains(&t),
        secs: if t >= SPEED_AT { 10 } else { 5 },
        key: KEYS.iter().find(|(at, _)| (*at..*at + KEY_SECS).contains(&t)).map(|(_, k)| *k),
    });
    Screen {
        selected,
        menu: (MENU_OPEN_AT..START_AT).contains(&t),
        show,
    }
}

const CAPTIONS: [(f32, &str); 8] = [
    (0.0, "Select the photos to play: click one, then Shift-click another."),
    (4.0, "Choose View, then Slideshow."),
    (START_AT, "The photos fill the screen and change by themselves."),
    (PAUSE_AT - 0.4, "Press Space to pause, and Space again to play."),
    (NEXT_KEY_AT - 0.4, "Press Right for the next photo, Left for the one before."),
    (CONTROLS_FROM - 0.4, "Move the mouse to show the controls. Pick how long each photo stays."),
    (22.4, "With nothing selected it plays every photo in view."),
    (ESC_AT - 0.8, "Press Esc to leave the slideshow."),
];

pub(super) fn notes() -> Vec<Callout> {
    let c = |from, to, text, target: Pos2, note: Pos2| Callout { from, to, text, target, note };
    vec![
        c(0.3, 1.7, "Two or more photos play just those", Pos2::new(300.0, 130.0), Pos2::new(480.0, 330.0)),
        c(3.6, 4.8, "Four photos are selected", Pos2::new(300.0, 190.0), Pos2::new(480.0, 330.0)),
        c(5.2, 6.6, "Slideshow is in the View menu", menu_row(MENU_AT, MENU_W, 2), Pos2::new(600.0, 220.0)),
        c(7.4, 9.8, "Shown here sped up. Each photo stays 5 seconds", Pos2::new(380.0, 225.0), Pos2::new(380.0, 70.0)),
        c(11.4, 13.0, "Space holds this photo on screen", Pos2::new(380.0, 205.0), Pos2::new(380.0, 70.0)),
        c(14.4, 16.4, "Right steps ahead at once", Pos2::new(380.0, 225.0), Pos2::new(380.0, 70.0)),
        c(17.9, 18.7, "Choose a speed", Pos2::new(430.0, 389.0), Pos2::new(430.0, 330.0)),
        c(19.0, 21.6, "Now 10 seconds each", secs_pos(10), Pos2::new(430.0, 330.0)),
        c(22.2, 25.6, "Rejected photos are skipped", Pos2::new(380.0, 225.0), Pos2::new(380.0, 70.0)),
    ]
}

// --- Drawing --------------------------------------------------------------------------------

pub(super) fn draw(painter: &egui::Painter, rect: Rect, t: f32) -> (&'static str, (usize, usize)) {
    draw_screen(painter, rect, &screen(t));
    if let Some((note, alpha)) = note_at(notes(), t, DURATION) {
        draw_callout(painter, rect, &note, alpha);
    }
    if pointer_shown(t) {
        let age = clicks()
            .iter()
            .map(|(when, _)| t - when)
            .find(|age| (0.0..RIPPLE_SECS).contains(age));
        draw_cursor(painter, rect, cursor(t), age);
    }
    let step = CAPTIONS.iter().rposition(|(from, _)| t >= *from).unwrap_or(0);
    (CAPTIONS[step].1, (step + 1, CAPTIONS.len()))
}

fn draw_screen(painter: &egui::Painter, rect: Rect, s: &Screen) {
    if let Some(show) = &s.show {
        draw_show(painter, rect, show);
        return;
    }
    chrome(painter, rect, false, "");
    button(painter, at(rect, VIEW_BTN), "View", if s.menu { palette::ALIST_SELECTED } else { grey() }, 12.5);
    side_row(painter, rect, super::library::FOLDER_ROW_Y, 0.0, "Holiday Photos (6)", true);
    header(painter, rect, "Holiday Photos  -  6 photos", STAGE.x - SIDE_W);
    for (slot, name) in NAMES.iter().enumerate() {
        thumb(painter, rect, slot, COLS, slot, s.selected.contains(&slot), None, name);
    }
    if s.menu {
        menu(painter, rect, MENU_AT, MENU_W, &MENU_ROWS, Some(2));
    }
}

fn draw_show(painter: &egui::Painter, rect: Rect, show: &Show) {
    painter.rect_filled(rect, Rounding::same(4.0), Color32::BLACK);
    // The photo, as large as fits.
    let photo = Rect::from_center_size(rect.center(), Vec2::new(STAGE.y * 4.0 / 3.0, STAGE.y));
    draw_photo(&painter.with_clip_rect(photo), photo, show.photo);
    let white = Color32::from_rgb(0xF2, 0xF2, 0xF2);
    text(
        painter,
        at(rect, Pos2::new(14.0, 16.0)),
        Align2::LEFT_CENTER,
        &format!("{} of 4   {}", show.photo + 1, NAMES[show.photo]),
        12.5,
        white,
    );
    if show.paused {
        let badge = Rect::from_center_size(at(rect, Pos2::new(380.0, 225.0)), Vec2::new(110.0, 36.0));
        painter.rect_filled(badge, Rounding::same(6.0), Color32::from_black_alpha(170));
        text(painter, badge.center(), Align2::CENTER_CENTER, "Paused", 16.0, white);
    }
    if show.hint {
        let pill = Rect::from_center_size(at(rect, Pos2::new(380.0, 346.0)), Vec2::new(470.0, 22.0));
        painter.rect_filled(pill, Rounding::same(11.0), Color32::from_black_alpha(170));
        text(
            painter,
            pill.center(),
            Align2::CENTER_CENTER,
            "Space: pause or play     Left and Right: previous and next     Esc: exit",
            11.5,
            Color32::from_rgb(0xD8, 0xD8, 0xD8),
        );
    }
    if show.controls {
        let bar = BAR.translate(rect.min.to_vec2());
        painter.rect(bar, Rounding::same(8.0), Color32::from_black_alpha(190), Stroke::new(1.0_f32, Color32::from_gray(90)));
        let grey_fill = Color32::from_rgb(0x4A, 0x4F, 0x57);
        for (x, label) in [(185.0, "Prev"), (235.0, if show.paused { "Play" } else { "Pause" }), (290.0, "Next")] {
            button(painter, at(rect, Pos2::new(x, BAR_Y)), label, grey_fill, 12.0);
        }
        for (secs, x) in SECS {
            let fill = if secs == show.secs { palette::ALIST_SELECTED } else { grey_fill };
            button(painter, at(rect, Pos2::new(x, BAR_Y)), &format!("{secs} s"), fill, 12.0);
        }
        button(painter, at(rect, Pos2::new(LOOP_X, BAR_Y)), "Loop", palette::ALIST_SELECTED, 12.0);
        button(painter, at(rect, Pos2::new(EXIT_X, BAR_Y)), "Exit", grey_fill, 12.0);
    }
    if let Some(key) = show.key {
        let cap = Rect::from_center_size(at(rect, Pos2::new(380.0, 300.0)), Vec2::new(86.0, 34.0));
        painter.rect(cap, Rounding::same(6.0), Color32::from_gray(238), Stroke::new(2.0_f32, Color32::from_gray(120)));
        text(painter, cap.center(), Align2::CENTER_CENTER, key, 14.0, Color32::from_gray(30));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slideshow_starts_from_the_menu_and_ends_with_escape() {
        assert!(screen(1.0).show.is_none() && screen(1.0).selected.is_empty());
        assert_eq!(screen(4.0).selected.len(), 4);
        assert!(screen(MENU_OPEN_AT + 0.2).menu && screen(MENU_OPEN_AT + 0.2).show.is_none());
        assert!(screen(START_AT + 0.1).show.is_some() && !screen(START_AT + 0.1).menu);
        assert!(screen(ESC_AT + 0.1).show.is_none());
        assert_eq!(screen(ESC_AT + 0.1).selected.len(), 4);
    }

    #[test]
    fn photos_advance_pause_and_speed_changes_follow_the_script() {
        let photo = |t: f32| screen(t).show.map(|s| s.photo);
        assert_eq!(photo(START_AT + 0.1), Some(0));
        assert_eq!(photo(PHOTO_AT[1] + 0.1), Some(1));
        assert_eq!(photo(NEXT_KEY_AT + 0.1), Some(2));
        assert_eq!(photo(PHOTO_AT[3] + 0.1), Some(3));
        assert!(screen(PAUSE_AT + 0.1).show.unwrap().paused);
        assert!(!screen(RESUME_AT + 0.1).show.unwrap().paused);
        assert_eq!(screen(SPEED_AT - 0.1).show.unwrap().secs, 5);
        assert_eq!(screen(SPEED_AT + 0.1).show.unwrap().secs, 10);
        assert_eq!(screen(CONTROLS_FROM + 0.1).show.unwrap().controls, true);
        assert_eq!(screen(CONTROLS_TO + 0.1).show.unwrap().controls, false);
    }

    #[test]
    fn the_pointer_is_on_its_target_and_the_notes_take_turns() {
        for (when, target) in clicks() {
            assert!((cursor(when) - target).length() < 1.0, "at {when}s");
        }
        assert!(!pointer_shown(12.0) && pointer_shown(SPEED_AT) && pointer_shown(2.0));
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
