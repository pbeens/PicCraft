//! The two RAW tutorials: add the RAW files in a folder and pair them with their JPEGs, then go
//! through the pairs and delete the RAWs that are not needed.

use super::library::{area, at, cell_centre, chrome, finish, grey, header, key_cap, menu, menu_row, side_row, text, thumb, FOLDER_ROW_Y, SIDE_W};
use super::watch::{button, window};
use super::{draw_photo, Callout, Tutorial, STAGE};
use crate::theme::palette;
use egui::{Align2, Color32, Pos2, Rect, Rounding, Stroke, Vec2};

pub(super) const ADD_DURATION: f32 = 31.0;
pub(super) const REVIEW_DURATION: f32 = 32.0;

pub(super) const ADD_HEADING: &str = "RAW files are added when you ask, one folder at a time";
pub(super) const ADD_TIPS: &[(&str, &str)] = &[
    ("Allow time", "Adding RAW files is like an import into Lightroom. A large folder can take a long time."),
    ("Start it", "Right-click a folder and choose Scan for RAW, or click the button above the photos."),
    ("Start small", "Try one shoot first. PicCraft can't be used until the scan ends."),
    ("Next time", "PicCraft remembers the folder, and reads only new or changed RAW files."),
    ("Pair them", "Tick Pair RAW/JPEG to show each RAW and its JPEG as one photo."),
    ("Both files", "Tags, stars, flags and deleting then apply to both. PicCraft asks before deleting."),
    ("Changed your mind?", "Right-click the folder and choose Stop Including RAW. No files are deleted."),
];

pub(super) const REVIEW_HEADING: &str = "Free up space by deleting only the RAWs you don't need";
pub(super) const REVIEW_TIPS: &[(&str, &str)] = &[
    ("Open it", "Right-click a folder and choose Review RAW/JPEG Pairs."),
    ("Look", "The JPEG is on the left and the RAW on the right. Scroll to zoom in on both."),
    ("Mark", "Click Mark for Delete, or press X, to mark the RAW and move on."),
    ("Delete", "Click Delete Marked RAWs, then confirm. Delete RAW removes just the one showing."),
    ("The JPEG stays", "Only RAWs can be deleted here, and only while the JPEG is there."),
    ("Not the Reject flag", "Marks belong to this window. They are forgotten when you close it."),
];

pub(super) fn draw(painter: &egui::Painter, rect: Rect, kind: Tutorial, t: f32) -> (&'static str, (usize, usize)) {
    if kind == Tutorial::AddRawFiles { draw_add(painter, rect, t) } else { draw_review(painter, rect, t) }
}

const COLS: usize = 4;
const MENU: Pos2 = Pos2::new(96.0, 108.0);
const MENU_W: f32 = 210.0;
const MENU_ROWS: [&str; 3] = ["Rescan Folder", "Scan for RAW", "Review RAW/JPEG Pairs..."];
const FOLDER: Pos2 = Pos2::new(70.0, FOLDER_ROW_Y);
const NAMES: [&str; 4] = ["Lake_1", "Lake_2", "Lake_3", "Lake_4"];

// --- Add RAW files ----------------------------------------------------------------------------

const ADD_MENU_AT: f32 = 2.6;
const SCAN_AT: f32 = 5.0;
const SCAN_END: f32 = 16.0;
const PAIR_AT: f32 = 21.0;
const PAIR_BOX: Pos2 = Pos2::new(640.0, 56.0);

fn add_clicks() -> [(f32, Pos2); 3] {
    [(ADD_MENU_AT, FOLDER), (SCAN_AT, menu_row(MENU, MENU_W, 1)), (PAIR_AT, PAIR_BOX)]
}

const ADD_CAPTIONS: [(f32, &str); 6] = [
    (0.0, "PicCraft shows your JPEGs. To add a folder's RAW files, right-click the folder."),
    (3.6, "Choose Scan for RAW."),
    (SCAN_AT + 0.3, "Now wait. Like a Lightroom import, reading RAW files takes time."),
    (SCAN_END, "The RAW files are in PicCraft. Next time, only new ones are read."),
    (PAIR_AT - 1.0, "Tick Pair RAW/JPEG to show each RAW and its JPEG as one photo."),
    (PAIR_AT + 4.5, "Tags, stars, flags and deleting now apply to both files."),
];

fn add_notes() -> Vec<Callout> {
    let c = |from, to, text, target: Pos2, note: Pos2| Callout { from, to, text, target, note };
    let first = cell_centre(0, COLS);
    vec![
        c(0.3, 2.3, "Right-click the folder", FOLDER, Pos2::new(330.0, 300.0)),
        c(5.6, 10.4, "A big folder can take a long time", Pos2::new(380.0, 262.0), Pos2::new(380.0, 340.0)),
        c(10.6, 15.6, "Start with one shoot, not everything", Pos2::new(380.0, 262.0), Pos2::new(380.0, 340.0)),
        c(16.6, 19.4, "Each photo shows twice: JPEG and RAW", cell_centre(4, COLS), Pos2::new(430.0, 370.0)),
        c(PAIR_AT + 0.6, PAIR_AT + 4.3, "J+RAW marks a pair", first - Vec2::new(0.0, 14.0), Pos2::new(400.0, 260.0)),
        c(PAIR_AT + 4.8, ADD_DURATION, "One photo to look after, two files", cell_centre(1, COLS), Pos2::new(470.0, 280.0)),
    ]
}

fn draw_add(painter: &egui::Painter, rect: Rect, t: f32) -> (&'static str, (usize, usize)) {
    let (scanned, paired) = (t >= SCAN_END, t >= PAIR_AT);
    chrome(painter, rect, false, "");
    side_row(painter, rect, FOLDER_ROW_Y, 0.0, if scanned { "Lake (8)" } else { "Lake (4)" }, true);
    header(painter, rect, if scanned && !paired { "Lake  -  8 photos" } else { "Lake  -  4 photos" }, STAGE.x - SIDE_W);
    if scanned {
        let boxed = Rect::from_center_size(at(rect, PAIR_BOX - Vec2::new(56.0, 0.0)), Vec2::splat(14.0));
        painter.rect(boxed, Rounding::same(2.0), Color32::WHITE, Stroke::new(1.0_f32, palette::TEXT_MUTED));
        if paired {
            let tick = [Vec2::new(-4.0, 0.0), Vec2::new(-1.0, 3.5), Vec2::new(4.0, -3.5)].map(|v| boxed.center() + v);
            painter.add(egui::Shape::line(tick.to_vec(), Stroke::new(2.0_f32, palette::ALIST_SELECTED)));
        }
        text(painter, at(rect, PAIR_BOX - Vec2::new(44.0, 0.0)), Align2::LEFT_CENTER, "Pair RAW/JPEG", 12.5, palette::ALAYOUT_TITLE_TEXT);
    }
    for (i, name) in NAMES.iter().enumerate() {
        if scanned && !paired {
            thumb(painter, rect, i * 2, COLS, i, false, None, &format!("{name}.JPG"));
            thumb(painter, rect, i * 2 + 1, COLS, i, false, None, &format!("{name}.NEF"));
        } else {
            thumb(painter, rect, i, COLS, i, false, None, &format!("{name}.JPG"));
            if paired {
                let badge = Rect::from_center_size(at(rect, cell_centre(i, COLS)) - Vec2::new(0.0, 28.0), Vec2::new(46.0, 16.0));
                painter.rect_filled(badge, Rounding::same(3.0), Color32::from_rgb(28, 83, 109));
                text(painter, badge.center(), Align2::CENTER_CENTER, "J+RAW", 10.0, Color32::WHITE);
            }
        }
    }
    if (ADD_MENU_AT..SCAN_AT).contains(&t) {
        menu(painter, rect, MENU, MENU_W, &MENU_ROWS, (t >= SCAN_AT - 0.5).then_some(1));
    }
    if (SCAN_AT..SCAN_END).contains(&t) {
        painter.rect_filled(rect, Rounding::same(4.0), Color32::from_black_alpha(90));
        let band = area(rect, 0.0, 190.0, STAGE.x, 74.0);
        painter.rect_filled(band, Rounding::ZERO, Color32::from_rgb(0xFA, 0xF9, 0xF6));
        text(painter, at(rect, Pos2::new(380.0, 208.0)), Align2::CENTER_CENTER, "Scanning RAWs in Lake", 14.0, palette::TEXT_PRIMARY);
        let line = area(rect, 40.0, 224.0, STAGE.x - 80.0, 10.0);
        painter.rect_filled(line, Rounding::same(5.0), Color32::from_rgb(0xD5, 0xD9, 0xDE));
        let done = (t - SCAN_AT) / (SCAN_END - SCAN_AT);
        painter.rect_filled(Rect::from_min_size(line.min, Vec2::new(line.width() * done, 10.0)), Rounding::same(5.0), palette::ALIST_SELECTED);
        text(painter, at(rect, Pos2::new(380.0, 248.0)), Align2::CENTER_CENTER, "Files checked, time remaining and time elapsed show here", 11.5, palette::TEXT_MUTED);
    }
    finish(painter, rect, t, ADD_DURATION, add_notes(), &add_clicks(), &ADD_CAPTIONS)
}

// --- Review the pairs -------------------------------------------------------------------------

const REVIEW_MENU_AT: f32 = 2.4;
const OPEN_AT: f32 = 4.4;
const MARK_AT: f32 = 10.0;
const SKIP_AT: f32 = 14.0;
const MARK_AGAIN_AT: f32 = 17.5;
const DELETE_AT: f32 = 22.0;
const CONFIRM_AT: f32 = 25.5;

const WINDOW: Rect = Rect::from_min_max(Pos2::new(90.0, 60.0), Pos2::new(670.0, 396.0));
const JPEG: Pos2 = Pos2::new(240.0, 190.0);
const RAW: Pos2 = Pos2::new(520.0, 190.0);
/// Under the RAW, as in the real window.
const MARK_BTN: Pos2 = Pos2::new(470.0, 332.0);
const DELETE_ONE_BTN: Pos2 = Pos2::new(575.0, 332.0);
const DELETE_BTN: Pos2 = Pos2::new(570.0, 372.0);
const YES: Pos2 = Pos2::new(330.0, 250.0);

fn review_clicks() -> [(f32, Pos2); 5] {
    [(REVIEW_MENU_AT, FOLDER), (OPEN_AT, menu_row(MENU, MENU_W, 2)), (MARK_AT, MARK_BTN), (DELETE_AT, DELETE_BTN), (CONFIRM_AT, YES)]
}

const REVIEW_CAPTIONS: [(f32, &str); 8] = [
    (0.0, "Right-click a folder whose RAW files are in PicCraft."),
    (3.2, "Choose Review RAW/JPEG Pairs."),
    (OPEN_AT + 0.3, "The JPEG and its RAW are side by side. Scroll to zoom in on both."),
    (MARK_AT - 0.7, "Don't need this RAW? Click Mark for Delete. The next pair appears."),
    (SKIP_AT - 0.7, "Keeping this one? Press the Right arrow to move on."),
    (MARK_AGAIN_AT - 0.7, "The X key marks a RAW too."),
    (DELETE_AT - 1.2, "Click Delete Marked RAWs, and PicCraft asks you to confirm."),
    (CONFIRM_AT + 0.3, "Done. Two RAWs are gone, and every JPEG is still here."),
];

fn review_notes() -> Vec<Callout> {
    let c = |from, to, text, target: Pos2, note: Pos2| Callout { from, to, text, target, note };
    vec![
        c(5.0, 6.9, "The JPEG always stays", JPEG, Pos2::new(240.0, 330.0)),
        c(7.0, 9.1, "The RAW, without the camera's look", RAW, Pos2::new(520.0, 120.0)),
        c(11.0, 13.0, "One RAW is marked", DELETE_BTN, Pos2::new(330.0, 345.0)),
        c(14.7, 16.7, "Or delete just this RAW, now", DELETE_ONE_BTN + Vec2::new(23.0, -8.0), Pos2::new(590.0, 240.0)),
        c(18.4, 20.6, "Two marked. Nothing is deleted yet", DELETE_BTN, Pos2::new(280.0, 345.0)),
        c(CONFIRM_AT + 0.8, REVIEW_DURATION, "Empty the bin to free the space", Pos2::new(180.0, 372.0), Pos2::new(380.0, 300.0)),
    ]
}

fn draw_review(painter: &egui::Painter, rect: Rect, t: f32) -> (&'static str, (usize, usize)) {
    chrome(painter, rect, false, "");
    side_row(painter, rect, FOLDER_ROW_Y, 0.0, "Lake (8)", true);
    header(painter, rect, "Lake  -  8 photos", STAGE.x - SIDE_W);
    for (i, name) in NAMES.iter().enumerate() {
        thumb(painter, rect, i * 2, COLS, i, false, None, &format!("{name}.JPG"));
        thumb(painter, rect, i * 2 + 1, COLS, i, false, None, &format!("{name}.NEF"));
    }
    if (REVIEW_MENU_AT..OPEN_AT).contains(&t) {
        menu(painter, rect, MENU, MENU_W, &MENU_ROWS, (t >= OPEN_AT - 0.5).then_some(2));
    }
    if t >= OPEN_AT {
        draw_pair(painter, rect, t);
    }
    let key = [(SKIP_AT, ">"), (MARK_AGAIN_AT, "X")]
        .into_iter()
        .find(|(when, _)| (when - 0.5..when + 0.6).contains(&t));
    if let Some((_, key)) = key {
        key_cap(painter, rect, key);
    }
    finish(painter, rect, t, REVIEW_DURATION, review_notes(), &review_clicks(), &REVIEW_CAPTIONS)
}

fn draw_pair(painter: &egui::Painter, rect: Rect, t: f32) {
    let moves = [MARK_AT, SKIP_AT, MARK_AGAIN_AT].iter().filter(|&&when| t >= when + 0.3).count();
    let marked = [MARK_AT, MARK_AGAIN_AT].iter().filter(|&&when| t >= when).count();
    let deleted = t >= CONFIRM_AT;
    window(painter, WINDOW.translate(rect.min.to_vec2()), "Review RAW/JPEG Pairs");
    // Marking happens just before the next pair slides in, so the mark can be seen.
    let marking = [MARK_AT, MARK_AGAIN_AT].iter().any(|when| (*when..when + 0.3).contains(&t));
    for (centre, ext, note) in [(JPEG, "JPG", "The JPEG stays"), (RAW, "NEF", "Developed from the RAW")] {
        let photo = Rect::from_center_size(at(rect, centre), Vec2::new(250.0, 168.0));
        draw_photo(&painter.with_clip_rect(photo), photo, moves);
        if ext == "NEF" {
            // Without the camera's processing, a RAW usually looks flatter.
            painter.rect_filled(photo, Rounding::ZERO, Color32::from_rgba_unmultiplied(0x80, 0x80, 0x80, 60));
            if marking {
                painter.rect_stroke(photo, Rounding::ZERO, Stroke::new(4.0_f32, Color32::from_rgb(0xB8, 0x3D, 0x35)));
            }
        }
        text(painter, photo.center_bottom() + Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, &format!("{}.{ext}", NAMES[moves]), 12.5, palette::TEXT_PRIMARY);
        text(painter, photo.center_bottom() + Vec2::new(0.0, 31.0), Align2::CENTER_CENTER, note, 11.0, palette::TEXT_MUTED);
    }
    let left = match (deleted, moves) {
        (true, _) => "2 RAWs deleted".to_string(),
        (_, n) => format!("Pair {} of 4", n + 1),
    };
    text(painter, at(rect, Pos2::new(106.0, 372.0)), Align2::LEFT_CENTER, &left, 13.0, palette::TEXT_PRIMARY);
    let red = Color32::from_rgb(0xB8, 0x3D, 0x35);
    button(painter, at(rect, MARK_BTN), if marking { "Remove Mark" } else { "Mark for Delete" }, grey(), 12.5);
    button(painter, at(rect, DELETE_ONE_BTN), "Delete RAW", red, 12.5);
    match marked {
        n if n == 0 || deleted => button(painter, at(rect, DELETE_BTN), "No RAWs Marked", grey(), 12.5),
        1 => button(painter, at(rect, DELETE_BTN), "Delete 1 Marked RAW", red, 12.5),
        _ => button(painter, at(rect, DELETE_BTN), "Delete 2 Marked RAWs", red, 12.5),
    }
    if (DELETE_AT..CONFIRM_AT).contains(&t) {
        painter.rect_filled(rect, Rounding::same(4.0), Color32::from_black_alpha(80));
        window(painter, area(rect, 230.0, 150.0, 300.0, 126.0), &format!("Move 2 RAWs to the {}?", crate::platform::trash_name()));
        text(painter, at(rect, Pos2::new(380.0, 206.0)), Align2::CENTER_CENTER, "2 RAWs marked in this review. The JPEGs stay.", 12.0, palette::TEXT_PRIMARY);
        button(painter, at(rect, YES), "Delete 2 RAWs", red, 12.5);
        button(painter, at(rect, Pos2::new(440.0, 250.0)), "Cancel", grey(), 12.5);
    }
}
