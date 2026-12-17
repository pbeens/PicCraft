//! The "tags, albums and folders" tutorial: tag a photo, copy the tag to others with +All, add
//! photos to an album, make a subfolder and drag photos into it.

use super::library::{
    area, at, cell_centre, chrome, grey, header, menu, menu_row, side_row, text, text_box, thumb, typed,
    ALBUM_ROW_Y, FOLDER_ROW_Y, INSPECTOR_X, SIDE_W, SUBFOLDER_ROW_Y, TOOLBAR_H,
};
use super::watch::{button, window};
use super::{draw_callout, draw_cursor, draw_photo, note_at, path_at, Callout, RIPPLE_SECS, STAGE};
use crate::theme::palette;
use egui::{Align2, Color32, Pos2, Rect, Rounding, Stroke, Vec2};

pub(super) const DURATION: f32 = 36.0;

pub(super) const HEADING: &str = "Tags, albums and folders: three ways to organize";
pub(super) const TIPS: &[(&str, &str)] = &[
    ("Tag", "Select a photo, type a word in Add tag and press Enter. Tags are what you search for later."),
    ("Tag many at once", "Click one photo, Shift-click another to select all between. Click +All to give the tag to every one."),
    ("Album", "Right-click photos > Add to Album. An album gathers photos from any folder. Nothing moves."),
    ("New subfolder", "Right-click a folder > New Subfolder. It is a real folder on your drive."),
    ("Move", "Drag photos onto a folder in the sidebar. The files move, and keep their tags, ratings and albums."),
    ("Which to use?", "Tags say what is in a photo, albums gather a project, and folders are where the files live."),
];

// --- Positions ------------------------------------------------------------------------------

const COLS: usize = 3;
const BOX: Rect = Rect::from_min_max(Pos2::new(578.0, 150.0), Pos2::new(752.0, 172.0));
const BOX_POS: Pos2 = Pos2::new(660.0, 161.0);
const ALL_BTN: Pos2 = Pos2::new(722.0, 120.0);
const FOLDER0: Pos2 = Pos2::new(70.0, FOLDER_ROW_Y);
const FOLDER1: Pos2 = Pos2::new(80.0, SUBFOLDER_ROW_Y);
const ALBUM_POS: Pos2 = Pos2::new(90.0, ALBUM_ROW_Y);
// Pop-up menus.
const PHOTO_MENU: Pos2 = Pos2::new(392.0, 130.0);
const PHOTO_MENU_W: f32 = 150.0;
const ALBUM_SUBMENU: Pos2 = Pos2::new(546.0, 130.0);
const ALBUM_SUBMENU_W: f32 = 130.0;
const FOLDER_MENU: Pos2 = Pos2::new(78.0, 104.0);
const FOLDER_MENU_W: f32 = 150.0;
const DIALOG: Rect = Rect::from_min_max(Pos2::new(230.0, 130.0), Pos2::new(530.0, 270.0));
const DIALOG_BOX: Rect = Rect::from_min_max(Pos2::new(250.0, 188.0), Pos2::new(510.0, 212.0));
const CREATE_BTN: Pos2 = Pos2::new(470.0, 244.0);

fn photo_menu_album() -> Pos2 {
    menu_row(PHOTO_MENU, PHOTO_MENU_W, 0)
}
fn submenu_summer() -> Pos2 {
    menu_row(ALBUM_SUBMENU, ALBUM_SUBMENU_W, 0)
}
fn folder_menu_new() -> Pos2 {
    menu_row(FOLDER_MENU, FOLDER_MENU_W, 1)
}

fn thumb_pos(i: usize) -> Pos2 {
    cell_centre(i, COLS)
}

// --- The script -----------------------------------------------------------------------------

const ENTER_AT: f32 = 5.2;
const ALL_AT: f32 = 10.0;
const ADDED_AT: f32 = 16.0;
const CREATE_AT: f32 = 26.0;
const DRAG_FROM: f32 = 28.0;
const DROPPED_AT: f32 = 31.0;

fn clicks() -> [(f32, Pos2); 10] {
    [
        (1.8, thumb_pos(0)),
        (3.0, BOX_POS),
        (8.0, thumb_pos(2)),
        (ALL_AT, ALL_BTN),
        (13.0, thumb_pos(1)),
        (14.4, photo_menu_album()),
        (ADDED_AT, submenu_summer()),
        (21.0, FOLDER0),
        (22.6, folder_menu_new()),
        (CREATE_AT, CREATE_BTN),
    ]
}

/// The pointer's route: to each click, and then dragging the photos onto the new folder.
fn cursor(t: f32) -> Pos2 {
    let start = Pos2::new(600.0, 260.0);
    let mut points: Vec<(f32, Pos2)> = vec![(0.0, start), (1.0, start)];
    let mut at = start;
    for (when, target) in clicks() {
        let leave = (when - 1.0).max(points.last().map_or(0.0, |p| p.0));
        points.push((leave, at));
        points.push((when - 0.15, target));
        points.push((when, target));
        at = target;
    }
    // Typing happens with the pointer resting; the folder dialog is typed in too.
    points.push((27.0, at));
    points.push((DRAG_FROM - 0.15, thumb_pos(1)));
    points.push((DRAG_FROM, thumb_pos(1)));
    points.push((DROPPED_AT, FOLDER1));
    points.push((DURATION, FOLDER1));
    path_at(&points, t)
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Screen {
    /// Photos selected, as their numbers in the folder.
    pub selected: Vec<usize>,
    /// Letters typed so far in the Add tag box.
    pub typed: usize,
    /// The Add tag box is the one being typed in.
    pub box_focus: bool,
    pub tagged: [bool; 6],
    pub photo_menu: bool,
    pub submenu: bool,
    pub album_count: usize,
    pub folder_menu: bool,
    pub dialog: bool,
    pub dialog_typed: usize,
    pub new_folder: bool,
    pub dragging: bool,
    pub moved: bool,
}

const TAG: &str = "Beach";
const FOLDER_NAME: &str = "Best of";

pub(super) fn screen(t: f32) -> Screen {
    let within = |a: f32, b: f32| t >= a && t < b;
    let moved = t >= DROPPED_AT;
    let selected = if moved || t < 1.8 {
        vec![]
    } else if t < 8.0 {
        vec![0]
    } else {
        vec![0, 1, 2]
    };
    let mut tagged = [false; 6];
    if t >= ENTER_AT {
        tagged[0] = true;
    }
    if t >= ALL_AT {
        tagged[1] = true;
        tagged[2] = true;
    }
    Screen {
        selected,
        box_focus: within(3.0, ENTER_AT),
        typed: if t < 3.3 || t >= ENTER_AT { 0 } else { (((t - 3.3) / 0.25) as usize).min(TAG.len()) },
        tagged,
        photo_menu: within(13.0, ADDED_AT),
        submenu: within(14.4, ADDED_AT),
        album_count: if t >= ADDED_AT { 3 } else { 0 },
        folder_menu: within(21.0, 22.6),
        dialog: within(22.6, CREATE_AT),
        dialog_typed: if t < 23.2 { 0 } else { (((t - 23.2) / 0.2) as usize).min(FOLDER_NAME.len()) },
        new_folder: t >= CREATE_AT,
        dragging: within(DRAG_FROM, DROPPED_AT),
        moved,
    }
}

const CAPTIONS: [(f32, &str); 9] = [
    (0.0, "Click a photo to select it."),
    (3.0, "Type a tag in the Add tag box and press Enter."),
    (7.0, "To select more, click one photo and Shift-click another."),
    (9.4, "Click +All to give the tag to every selected photo."),
    (12.4, "Right-click the photos and choose Add to Album."),
    (16.6, "The album now holds all three. The photos have not moved."),
    (20.4, "Right-click a folder and choose New Subfolder."),
    (26.4, "Drag the photos onto the new folder to move them."),
    (31.6, "Moved. The files are now in that folder on your drive."),
];

pub(super) fn notes() -> Vec<Callout> {
    let c = |from, to, text, target: Pos2, note: Pos2| Callout { from, to, text, target, note };
    let chip = Pos2::new(640.0, 96.0);
    vec![
        c(0.3, 1.7, "Click a photo to select it", thumb_pos(0), Pos2::new(420.0, 300.0)),
        c(2.0, 2.95, "Type a tag here", BOX_POS, Pos2::new(440.0, 300.0)),
        c(5.4, 7.6, "Saved. The photo shows its tag", Pos2::new(240.0, 150.0), Pos2::new(430.0, 330.0)),
        c(8.2, 9.9, "Three photos are selected", chip, Pos2::new(440.0, 330.0)),
        c(10.2, 12.4, "All three have the tag now", chip, Pos2::new(440.0, 330.0)),
        c(13.2, 14.3, "Right-click one of them", thumb_pos(1), Pos2::new(300.0, 330.0)),
        c(14.5, 15.9, "Choose Add to Album", photo_menu_album(), Pos2::new(300.0, 330.0)),
        c(16.1, 19.6, "The album shows 3 photos", ALBUM_POS, Pos2::new(380.0, 330.0)),
        c(20.0, 20.95, "Right-click the folder", FOLDER0, Pos2::new(380.0, 330.0)),
        c(21.1, 22.55, "Choose New Subfolder", folder_menu_new(), Pos2::new(380.0, 330.0)),
        c(22.8, 25.9, "Type a name for the folder", Pos2::new(380.0, 200.0), Pos2::new(380.0, 330.0)),
        c(26.2, 27.8, "The parent folder stays selected", FOLDER0, Pos2::new(400.0, 330.0)),
        c(28.2, 30.9, "Drag the photos onto the folder", FOLDER1, Pos2::new(400.0, 330.0)),
        c(31.3, DURATION, "Moved, and the folder shows 3", FOLDER1, Pos2::new(400.0, 330.0)),
    ]
}

// --- Drawing --------------------------------------------------------------------------------

pub(super) fn draw(painter: &egui::Painter, rect: Rect, t: f32) -> (&'static str, (usize, usize)) {
    draw_screen(painter, rect, &screen(t), t);
    if let Some((note, alpha)) = note_at(notes(), t, DURATION) {
        draw_callout(painter, rect, &note, alpha);
    }
    let age = clicks()
        .iter()
        .map(|(when, _)| t - when)
        .chain(std::iter::once(t - DRAG_FROM))
        .find(|age| (0.0..RIPPLE_SECS).contains(age));
    draw_cursor(painter, rect, cursor(t), age);
    let step = CAPTIONS.iter().rposition(|(from, _)| t >= *from).unwrap_or(0);
    (CAPTIONS[step].1, (step + 1, CAPTIONS.len()))
}

const NAMES: [&str; 6] = ["IMG_0412", "IMG_0413", "IMG_0414", "IMG_0415", "IMG_0416", "IMG_0417"];

fn draw_screen(painter: &egui::Painter, rect: Rect, s: &Screen, t: f32) {
    let status = if (ADDED_AT..ADDED_AT + 4.0).contains(&t) {
        "Added 3 photos to Summer 2024."
    } else if t >= DROPPED_AT {
        "Moved 3 photos to Best of."
    } else {
        ""
    };
    chrome(painter, rect, false, status);

    // Folders and albums.
    let remaining = if s.moved { 3 } else { 6 };
    side_row(painter, rect, FOLDER_ROW_Y, 0.0, &format!("Holiday Photos ({remaining})"), true);
    if s.new_folder {
        let count = if s.moved { 3 } else { 0 };
        side_row(painter, rect, SUBFOLDER_ROW_Y, 14.0, &format!("{FOLDER_NAME} ({count})"), false);
        if !s.moved {
            let pill = area(rect, 150.0, SUBFOLDER_ROW_Y - 8.0, 32.0, 16.0);
            painter.rect_filled(pill, Rounding::same(8.0), Color32::from_rgb(0x2E, 0x7D, 0x47));
            text(painter, pill.center(), Align2::CENTER_CENTER, "New", 10.0, Color32::WHITE);
        }
    }
    side_row(painter, rect, ALBUM_ROW_Y, 0.0, &format!("Summer 2024 ({})", s.album_count), false);
    side_row(painter, rect, ALBUM_ROW_Y + 24.0, 0.0, "Family (12)", false);

    // The grid.
    header(painter, rect, &format!("Holiday Photos  -  {remaining} photos"), INSPECTOR_X - SIDE_W);
    let shown: Vec<usize> = if s.moved { vec![3, 4, 5] } else { (0..6).collect() };
    for (slot, &which) in shown.iter().enumerate() {
        let badge = s.tagged[which].then_some(TAG);
        thumb(painter, rect, slot, COLS, which, s.selected.contains(&which), badge, NAMES[which]);
    }

    draw_inspector(painter, rect, s);

    if s.photo_menu {
        let lit = if s.submenu { Some(0) } else { None };
        menu(painter, rect, PHOTO_MENU, PHOTO_MENU_W, &["Add to Album  >", "Export  >", "Delete..."], lit);
    }
    if s.submenu {
        let lit = if t >= ADDED_AT - 0.6 { Some(0) } else { None };
        menu(painter, rect, ALBUM_SUBMENU, ALBUM_SUBMENU_W, &["Summer 2024", "Family", "New Album..."], lit);
    }
    if s.folder_menu {
        let lit = if t >= 22.4 { Some(1) } else { None };
        menu(painter, rect, FOLDER_MENU, FOLDER_MENU_W, &["Rescan Folder", "New Subfolder...", "Rename..."], lit);
    }
    if s.dialog {
        let dialog = DIALOG.translate(rect.min.to_vec2());
        window(painter, dialog, "New Subfolder");
        text(painter, at(rect, Pos2::new(250.0, 170.0)), Align2::LEFT_CENTER, "Name of the new folder inside Holiday Photos:", 12.0, palette::TEXT_PRIMARY);
        text_box(painter, rect, DIALOG_BOX, &typed(FOLDER_NAME, s.dialog_typed), "", true);
        button(painter, at(rect, CREATE_BTN), "Create", palette::ALIST_SELECTED, 12.5);
        button(painter, at(rect, Pos2::new(390.0, 244.0)), "Cancel", grey(), 12.5);
    }
    if s.dragging {
        let pointer = at(rect, cursor(t));
        for k in 0..3 {
            let ghost = Rect::from_center_size(pointer + Vec2::new(16.0 + k as f32 * 6.0, 14.0 + k as f32 * 4.0), Vec2::new(42.0, 32.0));
            draw_photo(&painter.with_clip_rect(ghost), ghost, k);
            painter.rect_stroke(ghost, Rounding::same(2.0), Stroke::new(1.5_f32, Color32::WHITE));
        }
    }
}

fn draw_inspector(painter: &egui::Painter, rect: Rect, s: &Screen) {
    let panel = area(rect, INSPECTOR_X, TOOLBAR_H, STAGE.x - INSPECTOR_X, STAGE.y - TOOLBAR_H - 22.0);
    painter.rect_filled(panel, Rounding::ZERO, Color32::from_rgb(0xF3, 0xF1, 0xEC));
    text(painter, at(rect, Pos2::new(INSPECTOR_X + 12.0, 56.0)), Align2::LEFT_CENTER, "Inspector", 12.0, palette::TEXT_MUTED);
    let headline = match s.selected.len() {
        0 => "Select a photo".to_string(),
        1 => NAMES[s.selected[0]].to_string(),
        n => format!("{n} photos selected"),
    };
    text(painter, at(rect, Pos2::new(INSPECTOR_X + 12.0, 80.0)), Align2::LEFT_CENTER, &headline, 13.0, palette::TEXT_PRIMARY);
    if s.selected.is_empty() {
        return;
    }
    text(painter, at(rect, Pos2::new(INSPECTOR_X + 12.0, 104.0)), Align2::LEFT_CENTER, "Tags", 12.0, palette::TEXT_MUTED);
    let have = s.selected.iter().filter(|&&p| s.tagged[p]).count();
    if have > 0 {
        let label = if s.selected.len() > 1 { format!("{TAG} ({have}/{})", s.selected.len()) } else { TAG.to_string() };
        let galley = painter.layout_no_wrap(label, egui::FontId::proportional(12.0), palette::TEXT_PRIMARY);
        let chip = Rect::from_min_size(at(rect, Pos2::new(INSPECTOR_X + 12.0, 112.0)), galley.size() + Vec2::new(14.0, 8.0));
        painter.rect(chip, Rounding::same(10.0), Color32::from_rgb(0xDD, 0xE8, 0xF2), Stroke::new(1.0_f32, palette::ALIST_SELECTED));
        painter.galley(chip.min + Vec2::new(7.0, 4.0), galley, palette::TEXT_PRIMARY);
        if have < s.selected.len() {
            button(painter, at(rect, ALL_BTN), "+All", palette::ALIST_SELECTED, 11.5);
        }
    }
    let word = typed(TAG, s.typed);
    text_box(painter, rect, BOX, &word, "Add tag (Enter)...", s.box_focus);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tag_spreads_then_the_photos_join_an_album_and_move() {
        assert_eq!(screen(1.0).selected, Vec::<usize>::new());
        assert_eq!(screen(4.0).selected, vec![0]);
        assert!(screen(ENTER_AT + 0.1).tagged[0] && !screen(ENTER_AT + 0.1).tagged[1]);
        assert_eq!(screen(9.0).selected, vec![0, 1, 2]);
        assert_eq!(screen(ALL_AT + 0.1).tagged, [true, true, true, false, false, false]);
        assert_eq!(screen(15.0).album_count, 0);
        assert_eq!(screen(ADDED_AT + 0.1).album_count, 3);
        assert!(screen(25.0).dialog && !screen(25.0).new_folder);
        assert!(screen(CREATE_AT + 0.1).new_folder && !screen(CREATE_AT + 0.1).moved);
        assert!(screen(29.0).dragging);
        assert!(screen(DURATION).moved && screen(DURATION).selected.is_empty());
    }

    #[test]
    fn the_pointer_is_on_its_target_and_the_notes_take_turns() {
        for (when, target) in clicks() {
            assert!((cursor(when) - target).length() < 1.0, "at {when}s");
        }
        assert!((cursor(DRAG_FROM) - thumb_pos(1)).length() < 1.0);
        assert!((cursor(DROPPED_AT) - FOLDER1).length() < 1.0);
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
