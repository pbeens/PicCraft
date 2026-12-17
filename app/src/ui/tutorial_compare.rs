//! The "Dates and Compare" tutorial: show the photos from a range of years, clear the filter,
//! then select two similar photos and compare them side by side.

use super::library::{
    area, at, cell_centre, chrome, header, side_row, text, thumb, DATES_BTN, FOLDER_ROW_Y, SIDE_W,
};
use super::watch::{button, window};
use super::{draw_callout, draw_cursor, draw_photo, note_at, path_at, Callout, RIPPLE_SECS, STAGE};
use crate::theme::palette;
use egui::{Align2, Color32, Pos2, Rect, Rounding, Stroke, Vec2};

pub(super) const DURATION: f32 = 30.0;

pub(super) const HEADING: &str = "Dates and Compare: find a photo, then pick the best";
pub(super) const TIPS: &[(&str, &str)] = &[
    ("Dates", "Click Dates in the toolbar to show only the photos taken in certain years or on certain days."),
    ("A year or a range", "Click a year. Shift-click another year to take in all the years between. You can also type dates."),
    ("Clear it", "The amber FILTERED label above the photos shows what is on. Click it to clear every filter."),
    ("Compare", "Select two or more photos and click Compare. A bigger screen has room for more. You can also right-click and choose Compare Photos."),
    ("Same scale", "The photos sit side by side, each drawn at its size compared with the largest, so a smaller copy looks smaller."),
    ("Details", "Under each photo are its size in pixels, its file size and its date, to help you decide which to keep."),
    ("Delete", "The Delete button under a photo moves just that one to the Trash or Recycle Bin."),
];

// --- Positions ------------------------------------------------------------------------------

const COLS: usize = 4;
const CHIPS: [Pos2; 4] = [Pos2::new(480.0, 96.0), Pos2::new(550.0, 96.0), Pos2::new(620.0, 96.0), Pos2::new(690.0, 96.0)];
const YEARS: [&str; 4] = ["2022", "2023", "2024", "2025"];
/// The year each of the eight photos was taken.
const PHOTO_YEAR: [usize; 8] = [0, 0, 1, 1, 2, 2, 3, 3];
const PILL: Pos2 = Pos2::new(490.0, 56.0);
const COMPARE_BTN: Pos2 = Pos2::new(700.0, 56.0);
const BLANK: Pos2 = Pos2::new(300.0, 410.0);
const COMPARE_WINDOW: Rect = Rect::from_min_max(Pos2::new(120.0, 70.0), Pos2::new(640.0, 410.0));
const LEFT_BOX: Pos2 = Pos2::new(260.0, 205.0);
const RIGHT_BOX: Pos2 = Pos2::new(500.0, 205.0);
const DELETE_R: Pos2 = Pos2::new(500.0, 368.0);
const CLOSE_BTN: Pos2 = Pos2::new(620.0, 84.0);

fn thumb_pos(slot: usize) -> Pos2 {
    cell_centre(slot, COLS)
}

// --- The script -----------------------------------------------------------------------------

const OPEN_AT: f32 = 1.8;
const CLOSE_PANEL_AT: f32 = 7.4;
const CLEAR_AT: f32 = 10.0;
const COMPARE_AT: f32 = 15.0;
const CLOSE_AT: f32 = 26.0;

fn clicks() -> [(f32, Pos2); 9] {
    [
        (OPEN_AT, DATES_BTN),
        (3.4, CHIPS[1]),
        (5.4, CHIPS[3]),
        (CLOSE_PANEL_AT, BLANK),
        (CLEAR_AT, PILL),
        (12.0, thumb_pos(4)),
        (13.4, thumb_pos(5)),
        (COMPARE_AT, COMPARE_BTN),
        (CLOSE_AT, CLOSE_BTN),
    ]
}

fn cursor(t: f32) -> Pos2 {
    // The pointer rests on the second photo's Delete button while its note is up.
    let mut stops: Vec<(f32, Pos2)> = clicks().to_vec();
    stops.push((20.0, DELETE_R));
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    let start = Pos2::new(600.0, 330.0);
    let mut points: Vec<(f32, Pos2)> = vec![(0.0, start), (1.0, start)];
    let mut at = start;
    for (when, target) in stops {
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
    pub panel: bool,
    /// First and last year chosen, as numbers into `YEARS`.
    pub years: Option<(usize, usize)>,
    pub selected: Vec<usize>,
    pub compare_button: bool,
    pub compare: bool,
}

pub(super) fn screen(t: f32) -> Screen {
    let years = if t < 3.4 || t >= CLEAR_AT {
        None
    } else if t < 5.4 {
        Some((1, 1))
    } else {
        Some((1, 3))
    };
    let selected = if t < 12.0 || t >= CLOSE_AT {
        vec![]
    } else if t < 13.4 {
        vec![4]
    } else {
        vec![4, 5]
    };
    Screen {
        panel: t >= OPEN_AT && t < CLOSE_PANEL_AT,
        years,
        compare_button: selected.len() == 2 && t < COMPARE_AT,
        selected,
        compare: t >= COMPARE_AT && t < CLOSE_AT,
    }
}

/// The photos in the grid, as their numbers, for the years chosen.
pub(super) fn shown(years: Option<(usize, usize)>) -> Vec<usize> {
    (0..8)
        .filter(|&p| years.map_or(true, |(a, b)| (a..=b).contains(&PHOTO_YEAR[p])))
        .collect()
}

const CAPTIONS: [(f32, &str); 8] = [
    (0.0, "Click Dates to show only the photos from certain years."),
    (3.4, "Click a year. Only that year's photos are shown."),
    (5.4, "Shift-click another year to take in every year between."),
    (CLOSE_PANEL_AT, "The FILTERED label shows that only some photos are in view."),
    (CLEAR_AT, "Click the label to clear the filter and see them all."),
    (11.6, "Select two similar photos: click one, then Ctrl-click the other."),
    (COMPARE_AT - 0.4, "Click Compare to see them side by side."),
    (20.6, "Close the window when you have decided."),
];

pub(super) fn notes() -> Vec<Callout> {
    let c = |from, to, text, target: Pos2, note: Pos2| Callout { from, to, text, target, note };
    vec![
        c(0.3, 1.7, "Start with the Dates button", DATES_BTN, Pos2::new(420.0, 200.0)),
        c(2.2, 3.3, "Pick a year", CHIPS[1], Pos2::new(430.0, 200.0)),
        c(3.6, 5.2, "Just 2023", Pos2::new(300.0, 120.0), Pos2::new(420.0, 250.0)),
        c(5.6, 7.2, "Shift-click takes in 2023 to 2025", CHIPS[3], Pos2::new(420.0, 250.0)),
        c(7.8, 9.8, "Click this to clear the filter", PILL, Pos2::new(430.0, 200.0)),
        c(10.2, 11.8, "All eight photos are back", Pos2::new(300.0, 130.0), Pos2::new(430.0, 330.0)),
        c(13.6, 14.8, "A Compare button appears", COMPARE_BTN, Pos2::new(480.0, 330.0)),
        c(15.3, 18.0, "Each photo is drawn at its size compared with the largest", RIGHT_BOX, Pos2::new(380.0, 372.0)),
        c(18.2, 19.8, "Details help you choose", Pos2::new(380.0, 314.0), Pos2::new(380.0, 372.0)),
        c(20.3, 24.8, "Delete moves just this photo to the Trash", DELETE_R, Pos2::new(300.0, 372.0)),
        c(25.0, DURATION, "Close it when you have decided", CLOSE_BTN, Pos2::new(400.0, 372.0)),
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

const NAMES: [&str; 8] = [
    "Beach_2022", "Dunes_2022", "Lake_2023", "Hills_2023", "Cabin_2024", "Cabin_2024b", "Fjord_2025", "Ridge_2025",
];

fn draw_screen(painter: &egui::Painter, rect: Rect, s: &Screen) {
    chrome(painter, rect, true, "");
    if let Some((a, b)) = s.years {
        // The Dates button shows the range in use.
        let label = if a == b { YEARS[a].to_string() } else { format!("{} to {}", YEARS[a], YEARS[b]) };
        button(painter, at(rect, DATES_BTN), &label, palette::ALIST_SELECTED, 12.5);
    }
    side_row(painter, rect, FOLDER_ROW_Y, 0.0, "Holiday Photos (8)", true);

    let photos = shown(s.years);
    let title = if s.years.is_some() {
        format!("Holiday Photos  -  {} of 8 photos", photos.len())
    } else {
        "Holiday Photos  -  8 photos".to_string()
    };
    header(painter, rect, &title, STAGE.x - SIDE_W);
    if let Some((a, b)) = s.years {
        let label = if a == b { format!("FILTERED: {}", YEARS[a]) } else { format!("FILTERED: {} to {}", YEARS[a], YEARS[b]) };
        let galley = painter.layout_no_wrap(label, egui::FontId::proportional(11.5), Color32::from_rgb(0x2D, 0x21, 0x00));
        let pill = Rect::from_center_size(at(rect, PILL), galley.size() + Vec2::new(24.0, 8.0));
        painter.rect(pill, Rounding::same(11.0), Color32::from_rgb(0xFF, 0xC1, 0x07), Stroke::new(1.0_f32, Color32::from_rgb(0xC4, 0x8C, 0x00)));
        painter.galley(pill.min + Vec2::new(12.0, 4.0), galley, Color32::BLACK);
    }
    if s.compare_button {
        button(painter, at(rect, COMPARE_BTN), "Compare 2 Photos", palette::ALIST_SELECTED, 12.0);
    }
    for (slot, &p) in photos.iter().enumerate() {
        thumb(painter, rect, slot, COLS, p, s.selected.contains(&slot), None, NAMES[p]);
    }

    if s.panel {
        let panel = area(rect, 420.0, 48.0, 320.0, 128.0);
        painter.rect(panel, Rounding::same(6.0), Color32::from_rgb(0xFA, 0xF9, 0xF6), Stroke::new(1.0_f32, palette::ALIST_SELECTED));
        text(painter, at(rect, Pos2::new(444.0, 66.0)), Align2::LEFT_CENTER, "Show photos from", 12.0, palette::TEXT_MUTED);
        for (i, (chip, year)) in CHIPS.iter().zip(YEARS).enumerate() {
            let on = s.years.map_or(false, |(a, b)| (a..=b).contains(&i));
            let fill = if on { palette::ALIST_SELECTED } else { Color32::from_rgb(0xE5, 0xE2, 0xDA) };
            let shape = Rect::from_center_size(at(rect, *chip), Vec2::new(60.0, 26.0));
            painter.rect_filled(shape, Rounding::same(4.0), fill);
            let colour = if on { Color32::WHITE } else { palette::TEXT_PRIMARY };
            text(painter, shape.center(), Align2::CENTER_CENTER, year, 12.5, colour);
        }
        let (from, to) = match s.years {
            Some((a, b)) => (format!("{}-01-01", YEARS[a]), format!("{}-12-31", YEARS[b])),
            None => (String::new(), String::new()),
        };
        text(painter, at(rect, Pos2::new(444.0, 138.0)), Align2::LEFT_CENTER, "From", 12.0, palette::TEXT_MUTED);
        text(painter, at(rect, Pos2::new(480.0, 138.0)), Align2::LEFT_CENTER, &from, 12.0, palette::TEXT_PRIMARY);
        text(painter, at(rect, Pos2::new(600.0, 138.0)), Align2::LEFT_CENTER, "To", 12.0, palette::TEXT_MUTED);
        text(painter, at(rect, Pos2::new(622.0, 138.0)), Align2::LEFT_CENTER, &to, 12.0, palette::TEXT_PRIMARY);
    }

    if s.compare {
        draw_compare(painter, rect);
    }
}

fn draw_compare(painter: &egui::Painter, rect: Rect) {
    let dialog = COMPARE_WINDOW.translate(rect.min.to_vec2());
    window(painter, dialog, "Compare Photos");
    text(painter, at(rect, CLOSE_BTN), Align2::CENTER_CENTER, "X", 13.0, Color32::WHITE);
    text(
        painter,
        at(rect, Pos2::new(136.0, 106.0)),
        Align2::LEFT_CENTER,
        "Each photo is drawn at its size compared with the largest one.",
        11.5,
        palette::TEXT_MUTED,
    );
    // The first photo is the larger; the second is the same picture at half the size.
    let sides = [
        (LEFT_BOX, 1.0_f32, 4, "4000 x 3000 px  (largest)", "5.1 MB  -  2024-07-12"),
        (RIGHT_BOX, 0.5_f32, 5, "2000 x 1500 px  (50%)", "1.4 MB  -  2024-07-12"),
    ];
    for (centre, scale, which, size_line, detail) in sides {
        let centre = at(rect, centre);
        painter.rect_filled(Rect::from_center_size(centre, Vec2::splat(180.0)), Rounding::same(3.0), Color32::from_rgb(0xE8, 0xE8, 0xE8));
        let photo = Rect::from_center_size(centre, Vec2::new(180.0, 135.0) * scale);
        draw_photo(&painter.with_clip_rect(photo), photo, which);
        text(painter, Pos2::new(centre.x, centre.y + 108.0), Align2::CENTER_CENTER, size_line, 12.0, palette::TEXT_PRIMARY);
        text(painter, Pos2::new(centre.x, centre.y + 124.0), Align2::CENTER_CENTER, detail, 11.0, palette::TEXT_MUTED);
        button(painter, Pos2::new(centre.x, centre.y + 163.0), "Delete", Color32::from_rgb(0xB8, 0x3D, 0x35), 12.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_of_years_narrows_the_photos_and_clearing_brings_them_back() {
        assert_eq!(shown(None).len(), 8);
        assert_eq!(shown(Some((1, 1))), vec![2, 3]);
        assert_eq!(shown(Some((1, 3))).len(), 6);
        assert_eq!(screen(4.0).years, Some((1, 1)));
        assert_eq!(screen(6.0).years, Some((1, 3)));
        assert_eq!(screen(CLEAR_AT + 0.1).years, None);
    }

    #[test]
    fn two_photos_are_selected_then_compared_then_the_window_closes() {
        assert!(screen(12.5).selected == vec![4] && !screen(12.5).compare_button);
        assert!(screen(14.0).compare_button);
        assert!(screen(COMPARE_AT + 0.1).compare && !screen(COMPARE_AT + 0.1).compare_button);
        assert!(!screen(CLOSE_AT + 0.1).compare);
        assert!(screen(DURATION).selected.is_empty());
    }

    #[test]
    fn the_pointer_is_on_its_target_and_the_notes_take_turns() {
        for (when, target) in clicks() {
            assert!((cursor(when) - target).length() < 1.0, "at {when}s");
        }
        assert!((cursor(21.0) - DELETE_R).length() < 1.0);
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
