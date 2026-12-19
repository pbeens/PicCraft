//! The "open a photo" tutorial: from a folder on the computer, open one photo with PicCraft, add
//! its folder to the Watch List, then step to the next photo.

use super::library::{at, finish, grey, menu, menu_row, text};
use super::watch::{button, window};
use super::{draw_photo, Callout, STAGE};
use crate::theme::palette;
use egui::{Align2, Color32, Pos2, Rect, Rounding, Stroke, Vec2};

pub(super) const DURATION: f32 = 24.0;

pub(super) const HEADING: &str = "Open one photo straight from your files";
pub(super) const TIPS: &[(&str, &str)] = &[
    ("Open With", "Right-click a photo in Finder or File Explorer, choose Open With, then PicCraft."),
    ("Every time", "To open photos by double-clicking, set PicCraft as the app for that kind of file in your computer's settings."),
    ("The offer", "If the folder is new to PicCraft, you can add it, or a folder above it, to the Watch List."),
    ("Not now", "The photo stays open on its own. Nothing is added to the Watch List."),
    ("Already open", "If PicCraft is running, the photo opens in the window you already have."),
];

// --- The script -----------------------------------------------------------------------------

const MENU_AT: f32 = 2.4;
const SUB_AT: f32 = 4.2;
const OPEN_AT: f32 = 6.0;
const ADD_AT: f32 = 13.0;
const NEXT_AT: f32 = 18.0;

const FILES: [Pos2; 4] = [Pos2::new(160.0, 190.0), Pos2::new(300.0, 190.0), Pos2::new(440.0, 190.0), Pos2::new(580.0, 190.0)];
const NAMES: [&str; 4] = ["Dunes.jpg", "Lighthouse.jpg", "Shells.jpg", "Sunset.jpg"];
const MENU: Pos2 = Pos2::new(312.0, 204.0);
const SUBMENU: Pos2 = Pos2::new(468.0, 228.0);
const OFFER_FOLDER: Pos2 = Pos2::new(380.0, 148.0);
const OFFER_UP: Pos2 = Pos2::new(380.0, 176.0);
const OFFER_LATER: Pos2 = Pos2::new(380.0, 212.0);
const NEXT: Pos2 = Pos2::new(250.0, 18.0);

fn clicks() -> [(f32, Pos2); 5] {
    [
        (MENU_AT, FILES[1]),
        (SUB_AT, menu_row(MENU, 150.0, 1)),
        (OPEN_AT, menu_row(SUBMENU, 130.0, 0)),
        (ADD_AT, OFFER_FOLDER),
        (NEXT_AT, NEXT),
    ]
}

const CAPTIONS: [(f32, &str); 5] = [
    (0.0, "In Finder or File Explorer, right-click a photo."),
    (3.0, "Choose Open With, then PicCraft."),
    (OPEN_AT, "The photo opens. PicCraft asks whether to add its folder."),
    (ADD_AT, "Added. Now you can browse the other photos in the folder."),
    (NEXT_AT, "Click Next, or press the arrow keys."),
];

fn notes() -> Vec<Callout> {
    let c = |from, to, text, target: Pos2, note: Pos2| Callout { from, to, text, target, note };
    vec![
        c(0.3, 2.2, "Right-click a photo", FILES[1], Pos2::new(360.0, 330.0)),
        c(7.0, 9.8, "This photo is open on its own", Pos2::new(380.0, 300.0), Pos2::new(380.0, 408.0)),
        c(10.0, 12.8, "Add this folder, or one above it", OFFER_FOLDER, Pos2::new(150.0, 100.0)),
        c(13.6, 17.0, "Its four photos are now in PicCraft", Pos2::new(215.0, 18.0), Pos2::new(380.0, 100.0)),
        c(19.0, DURATION, "The next photo in the folder", Pos2::new(380.0, 240.0), Pos2::new(380.0, 408.0)),
    ]
}

// --- Drawing --------------------------------------------------------------------------------

pub(super) fn draw(painter: &egui::Painter, rect: Rect, t: f32) -> (&'static str, (usize, usize)) {
    if t < OPEN_AT {
        draw_files(painter, rect, t);
    } else {
        draw_viewer(painter, rect, t);
    }
    finish(painter, rect, t, DURATION, notes(), &clicks(), &CAPTIONS)
}

fn draw_files(painter: &egui::Painter, rect: Rect, t: f32) {
    painter.rect_filled(rect, Rounding::same(4.0), Color32::from_rgb(0xD9, 0xDD, 0xE3));
    let folder = Rect::from_min_max(at(rect, Pos2::new(60.0, 60.0)), at(rect, Pos2::new(700.0, 360.0)));
    window(painter, folder, "Pictures  >  Beach");
    for (i, (centre, name)) in FILES.iter().zip(NAMES).enumerate() {
        let shape = Rect::from_center_size(at(rect, *centre), Vec2::new(100.0, 72.0));
        if i == 1 && t >= MENU_AT {
            painter.rect_filled(shape.expand(5.0), Rounding::same(4.0), Color32::from_rgb(0x00, 0x9E, 0xFF));
        }
        draw_photo(&painter.with_clip_rect(shape), shape, i);
        text(painter, shape.center_bottom() + Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, name, 11.5, palette::TEXT_PRIMARY);
    }
    if t >= MENU_AT {
        let lit = (t >= SUB_AT - 0.3).then_some(1);
        menu(painter, rect, MENU, 150.0, &["Open", "Open With  >", "Rename", "Get Info"], lit);
    }
    if t >= SUB_AT {
        let lit = (t >= OPEN_AT - 0.4).then_some(0);
        menu(painter, rect, SUBMENU, 130.0, &["PicCraft", "Another app"], lit);
    }
}

fn draw_viewer(painter: &egui::Painter, rect: Rect, t: f32) {
    painter.rect_filled(rect, Rounding::same(4.0), palette::VIEWER_CANVAS_BG);
    painter.rect_filled(Rect::from_min_size(rect.min, Vec2::new(STAGE.x, 36.0)), Rounding::ZERO, palette::VIEWER_BAR_BG);
    button(painter, at(rect, Pos2::new(80.0, 18.0)), "< Back to Library", palette::ALIST_SELECTED, 12.5);
    let added = t >= ADD_AT;
    let (number, which) = if t >= NEXT_AT { (3, 2) } else { (2, 1) };
    let counter = if added { format!("{number} / 4") } else { "1 / 1".to_string() };
    text(painter, at(rect, Pos2::new(215.0, 18.0)), Align2::CENTER_CENTER, &counter, 12.5, Color32::WHITE);
    button(painter, at(rect, NEXT), "Next", grey(), 12.0);
    text(painter, at(rect, Pos2::new(290.0, 18.0)), Align2::LEFT_CENTER, NAMES[which], 13.0, Color32::WHITE);
    let photo = Rect::from_center_size(at(rect, Pos2::new(380.0, 243.0)), Vec2::new(570.0, 380.0));
    draw_photo(&painter.with_clip_rect(photo), photo, which);

    if !added {
        painter.rect_filled(rect, Rounding::same(4.0), Color32::from_black_alpha(110));
        let offer = Rect::from_min_max(at(rect, Pos2::new(230.0, 56.0)), at(rect, Pos2::new(530.0, 232.0)));
        painter.rect(offer, Rounding::same(6.0), Color32::from_rgb(0xFA, 0xF9, 0xF6), Stroke::new(1.0_f32, palette::ALIST_SELECTED));
        text(painter, at(rect, Pos2::new(380.0, 82.0)), Align2::CENTER_CENTER, "Add this folder to the Watch List?", 15.0, palette::TEXT_PRIMARY);
        text(painter, at(rect, Pos2::new(380.0, 110.0)), Align2::CENTER_CENTER, "This photo is open on its own.", 12.0, palette::TEXT_MUTED);
        button(painter, at(rect, OFFER_FOLDER), "This folder: Beach", palette::ALIST_SELECTED, 12.0);
        button(painter, at(rect, OFFER_UP), "1 level up: Pictures", grey(), 12.0);
        button(painter, at(rect, OFFER_LATER), "Not now (Esc)", grey(), 12.0);
    }
}
