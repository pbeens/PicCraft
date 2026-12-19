//! The "export copies" tutorial: select two photos and export smaller copies at a typed-in size.

use super::library::{
    area, at, cell_centre, chrome, finish, header, menu, menu_row, side_row, text, text_box, thumb, typed,
    FOLDER_ROW_Y, SIDE_W,
};
use super::watch::{button, window};
use super::{draw_photo, Callout, STAGE};
use crate::theme::palette;
use egui::{Align2, Color32, Pos2, Rect, Rounding, Vec2};

pub(super) const DURATION: f32 = 24.0;

pub(super) const HEADING: &str = "Export: share copies, keep your originals";
pub(super) const TIPS: &[(&str, &str)] = &[
    ("Select", "Choose one photo or many, then right-click and choose Export."),
    ("Size", "Pick the length of the longest side. Smaller photos are not enlarged."),
    ("Custom size", "Type any number of pixels, for a website that asks for a certain size."),
    ("Where", "Copies go into an exports folder beside the photos. Export folder changes that."),
    ("Originals", "Your photos are not changed, and no file is ever replaced."),
];

// --- The script -----------------------------------------------------------------------------

const MENU_AT: f32 = 4.6;
const SUB_AT: f32 = 6.4;
const CUSTOM_AT: f32 = 9.4;
const TYPE_AT: f32 = 11.0;
const EXPORT_AT: f32 = 15.6;

const COLS: usize = 4;
const MENU: Pos2 = Pos2::new(330.0, 128.0);
const SUBMENU: Pos2 = Pos2::new(508.0, 128.0);
const SIZES: [&str; 6] = ["Export folder: exports  >", "640 px", "1200 px", "1920 px", "Custom size...", "100% (full size)"];
const FIELD: Rect = Rect::from_min_max(Pos2::new(250.0, 190.0), Pos2::new(370.0, 214.0));
const EXPORT_BTN: Pos2 = Pos2::new(310.0, 268.0);
const NAMES: [&str; 4] = ["Beach", "Dunes", "Harbour", "Pier"];

fn clicks() -> [(f32, Pos2); 6] {
    [
        (1.6, cell_centre(0, COLS)),
        (3.0, cell_centre(1, COLS)),
        (MENU_AT, cell_centre(1, COLS)),
        (SUB_AT, menu_row(MENU, 170.0, 1)),
        (CUSTOM_AT, menu_row(SUBMENU, 180.0, 4)),
        (EXPORT_AT, EXPORT_BTN),
    ]
}

const CAPTIONS: [(f32, &str); 5] = [
    (0.0, "Select the photos: click one, then Ctrl-click another."),
    (MENU_AT - 0.6, "Right-click, then choose Export."),
    (CUSTOM_AT - 1.0, "Pick a size, or choose Custom size."),
    (TYPE_AT - 0.6, "Type the longest side in pixels, then click Export."),
    (EXPORT_AT + 0.4, "The copies are in the exports folder, ready to share."),
];

fn notes() -> Vec<Callout> {
    let c = |from, to, text, target: Pos2, note: Pos2| Callout { from, to, text, target, note };
    vec![
        c(0.3, 1.4, "Start by selecting photos", cell_centre(0, COLS), Pos2::new(420.0, 260.0)),
        c(7.4, 9.2, "Any size you like", Pos2::new(520.0, 243.0), Pos2::new(380.0, 340.0)),
        c(13.0, 15.2, "The size ends each file name", Pos2::new(310.0, 236.0), Pos2::new(380.0, 360.0)),
        c(17.0, DURATION, "Your originals are unchanged", Pos2::new(380.0, 200.0), Pos2::new(380.0, 400.0)),
    ]
}

// --- Drawing --------------------------------------------------------------------------------

pub(super) fn draw(painter: &egui::Painter, rect: Rect, t: f32) -> (&'static str, (usize, usize)) {
    chrome(painter, rect, false, "");
    side_row(painter, rect, FOLDER_ROW_Y, 0.0, "Holiday (4)", true);
    header(painter, rect, "Holiday  -  4 photos", STAGE.x - SIDE_W);
    let selected = [1.6, 3.0].iter().filter(|&&when| t >= when).count();
    for slot in 0..4 {
        thumb(painter, rect, slot, COLS, slot, slot < selected, None, NAMES[slot]);
    }
    if (MENU_AT..CUSTOM_AT).contains(&t) {
        let lit = (t >= SUB_AT - 0.4).then_some(1);
        menu(painter, rect, MENU, 170.0, &["Rate / Flag 2 Photos  >", "Export 2 Photos  >", "Add to Album  >"], lit);
    }
    if (SUB_AT..CUSTOM_AT).contains(&t) {
        let lit = (t >= CUSTOM_AT - 0.4).then_some(4);
        menu(painter, rect, SUBMENU, 180.0, &SIZES, lit);
    }
    if (CUSTOM_AT..EXPORT_AT).contains(&t) {
        let dialog = area(rect, 230.0, 130.0, 300.0, 170.0);
        window(painter, dialog, "Export at a Custom Size");
        text(painter, at(rect, Pos2::new(250.0, 176.0)), Align2::LEFT_CENTER, "Longest side, in pixels:", 12.5, palette::TEXT_PRIMARY);
        let letters = ((t - TYPE_AT).max(0.0) * 4.0) as usize;
        let size = typed("1500", letters);
        text_box(painter, rect, FIELD, &size, "", true);
        if letters >= 4 {
            text(painter, at(rect, Pos2::new(250.0, 236.0)), Align2::LEFT_CENTER, "File names will end in _1500 px.", 11.5, palette::TEXT_MUTED);
        }
        button(painter, at(rect, EXPORT_BTN), "Export 2 Photos", palette::ALIST_SELECTED, 12.0);
    }
    if t >= EXPORT_AT {
        let folder = area(rect, 190.0, 90.0, 380.0, 230.0);
        window(painter, folder, "Holiday  >  exports");
        for (i, name) in ["Beach_1500 px.jpg", "Dunes_1500 px.jpg"].iter().enumerate() {
            let shape = Rect::from_center_size(at(rect, Pos2::new(290.0 + i as f32 * 180.0, 196.0)), Vec2::new(120.0, 84.0));
            painter.rect_filled(shape.expand(4.0), Rounding::same(4.0), Color32::from_rgb(0x00, 0x9E, 0xFF));
            draw_photo(&painter.with_clip_rect(shape), shape, i);
            text(painter, shape.center_bottom() + Vec2::new(0.0, 16.0), Align2::CENTER_CENTER, name, 11.5, palette::TEXT_PRIMARY);
        }
    }
    finish(painter, rect, t, DURATION, notes(), &clicks(), &CAPTIONS)
}
