//! The "add your photo folders" tutorial: choose a folder, watch the preparation banner, set
//! the Watch List options and rescan after changing files outside PicCraft.

use super::{
    draw_callout, draw_cursor, draw_photo, mock_button, note_at, travel, Callout, RIPPLE_SECS,
    STAGE,
};
use crate::theme::palette;
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};

pub(super) const DURATION: f32 = 36.0;

pub(super) const HEADING: &str = "Watch folders: what the choices mean";
pub(super) const TIPS: &[(&str, &str)] = &[
    ("Add folders", "Click + Watch Folders. Your photos stay where they are."),
    ("The first time", "A bar shows progress while thumbnails are made, then counts down and hides."),
    ("Later updates", "Small changes show only a short message at the bottom."),
    ("Scan Always", "New photos appear while PicCraft is open."),
    ("Scan Once", "Looks when PicCraft starts, or when you rescan."),
    ("Hide and Show", "Hide keeps a folder out of sight without removing it. Show brings it back."),
    ("Remove", "Takes a folder off the list. The files are not deleted."),
    ("Rescan", "Right-click a folder > Rescan Folder, or click Scan for all of them."),
];

// --- Positions ------------------------------------------------------------------------------

const TOOLBAR_H: f32 = 40.0;
const SIDE_W: f32 = 196.0;
const STATUS_H: f32 = 22.0;
const BANNER_H: f32 = 34.0;
const WATCH_BTN: Pos2 = Pos2::new(350.0, 20.0);
const PICKER_ROW: Pos2 = Pos2::new(330.0, 190.0);
const PICKER_OPEN: Pos2 = Pos2::new(505.0, 322.0);
const MANAGE_BTN: Pos2 = Pos2::new(128.0, STAGE.y - STATUS_H - 17.0);
const SCAN_BTN: Pos2 = Pos2::new(174.0, STAGE.y - STATUS_H - 17.0);
const PAUSE_BTN: Pos2 = Pos2::new(690.0, TOOLBAR_H + BANNER_H / 2.0);
const FOLDER_ROW: Pos2 = Pos2::new(70.0, 96.0);
// The Folder Manager window.
const MODE_BOX: Pos2 = Pos2::new(500.0, 222.0);
const MODE_ALWAYS: Pos2 = Pos2::new(500.0, 252.0);
const HIDE_BTN: Pos2 = Pos2::new(600.0, 222.0);
const CLOSE_BTN: Pos2 = Pos2::new(690.0, 120.0);
const RESCAN_ROW: Pos2 = Pos2::new(FOLDER_ROW.x + 70.0, FOLDER_ROW.y + 42.0);

// --- The script -----------------------------------------------------------------------------

fn clicks() -> [(f32, Pos2); 11] {
    [
        (2.0, WATCH_BTN),
        (3.2, PICKER_ROW),
        (4.4, PICKER_OPEN),
        (16.0, MANAGE_BTN),
        (17.4, MODE_BOX),
        (20.6, MODE_ALWAYS),
        (22.0, HIDE_BTN),
        (24.2, HIDE_BTN),
        (26.0, CLOSE_BTN),
        (28.4, FOLDER_ROW),
        (30.0, RESCAN_ROW),
    ]
}

fn cursor(t: f32) -> Pos2 {
    travel(&clicks(), t)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Banner {
    None,
    /// Preparing, with the share done (0 to 1).
    Working(f32),
    /// Finished, with the seconds left before it hides.
    Complete(u32),
}

/// What is on screen at one moment.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Screen {
    pub picker: bool,
    pub picked: bool,
    pub added: bool,
    pub photos: usize,
    pub banner: Banner,
    pub manager: bool,
    pub mode_menu: bool,
    pub hidden: bool,
    pub context_menu: bool,
    pub updating: bool,
}

pub(super) fn screen(t: f32) -> Screen {
    let within = |a: f32, b: f32| t >= a && t < b;
    let added = t >= 4.4;
    let photos = if !added {
        0
    } else if t >= 31.6 {
        7
    } else {
        (((t - 4.4) / 0.7) as usize).min(6)
    };
    // The real bar counts 10 seconds; here it runs at twice the speed.
    let banner = if within(4.4, 9.6) {
        Banner::Working((t - 4.4) / 5.2)
    } else if within(9.6, 14.6) {
        Banner::Complete((10.0 - (t - 9.6) * 2.0).ceil().max(1.0) as u32)
    } else {
        Banner::None
    };
    Screen {
        picker: within(2.0, 4.4),
        picked: t >= 3.2,
        added,
        photos,
        banner,
        manager: within(16.0, 26.0),
        mode_menu: within(17.4, 20.6),
        hidden: within(22.0, 24.2),
        context_menu: within(28.4, 30.0),
        updating: within(30.0, 32.4),
    }
}

const CAPTIONS: [(f32, &str); 7] = [
    (0.0, "Click + Watch Folders and choose the folder that holds your photos."),
    (4.4, "The first time, a bar shows progress while PicCraft makes thumbnails."),
    (9.6, "When it finishes, the bar counts down and hides by itself."),
    (15.0, "Click Manage to choose how each folder is watched."),
    (21.2, "Hide puts a folder out of sight. Show brings it back."),
    (26.4, "Changed files with another program? Right-click the folder and rescan it."),
    (32.4, "The Scan button rescans every watched folder."),
];

pub(super) fn notes() -> Vec<Callout> {
    let c = |from, to, text, target: Pos2, note: Pos2| Callout { from, to, text, target, note };
    let middle = Pos2::new(470.0, 230.0);
    vec![
        c(0.3, 1.9, "Start by telling PicCraft where your photos are", WATCH_BTN, Pos2::new(430.0, 130.0)),
        c(2.3, 3.3, "Choose your photo folder", PICKER_ROW, Pos2::new(440.0, 265.0)),
        c(5.0, 7.2, "This can take a while for a large folder", Pos2::new(400.0, 57.0), Pos2::new(420.0, 150.0)),
        c(7.4, 9.4, "You can pause it, and carry on later", PAUSE_BTN, Pos2::new(560.0, 150.0)),
        c(10.0, 14.4, "It hides after 10 seconds (faster here)", Pos2::new(560.0, 57.0), Pos2::new(470.0, 160.0)),
        c(14.8, 16.0, "Open the Folder Manager", MANAGE_BTN, Pos2::new(330.0, 360.0)),
        c(17.6, 19.0, "Scan Always: new photos appear right away", MODE_ALWAYS, Pos2::new(380.0, 340.0)),
        c(19.0, 20.5, "Scan Once: looks at start-up, or when asked", Pos2::new(500.0, 276.0), Pos2::new(380.0, 340.0)),
        c(21.0, 22.0, "Now try Hide", HIDE_BTN, Pos2::new(600.0, 320.0)),
        c(22.3, 24.0, "Hidden, but not removed or deleted", Pos2::new(240.0, 222.0), Pos2::new(330.0, 320.0)),
        c(24.5, 25.8, "Show brought it back", FOLDER_ROW, Pos2::new(330.0, 320.0)),
        c(26.6, 28.3, "A photo was added with another program", middle, Pos2::new(470.0, 340.0)),
        c(28.6, 29.9, "Rescan Folder", RESCAN_ROW, Pos2::new(380.0, 200.0)),
        c(30.2, 31.5, "A message shows a quiet update", Pos2::new(225.0, STAGE.y - 19.0), Pos2::new(350.0, 370.0)),
        c(31.8, 33.4, "There it is", Pos2::new(250.0, 360.0), Pos2::new(440.0, 340.0)),
        c(33.6, DURATION, "Or rescan everything here", SCAN_BTN, Pos2::new(370.0, 360.0)),
    ]
}

// --- Drawing --------------------------------------------------------------------------------

/// Draws the scene and returns its caption and step.
pub(super) fn draw(painter: &egui::Painter, rect: Rect, t: f32) -> (&'static str, (usize, usize)) {
    draw_screen(painter, rect, &screen(t), t);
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

pub(super) fn text(painter: &egui::Painter, at: Pos2, align: Align2, s: &str, size: f32, colour: Color32) {
    painter.text(at, align, s, FontId::proportional(size), colour);
}

/// A button centred on a point.
pub(super) fn button(painter: &egui::Painter, centre: Pos2, label: &str, fill: Color32, size: f32) {
    let width = painter
        .layout_no_wrap(label.to_string(), FontId::proportional(size), Color32::WHITE)
        .size()
        .x
        + 12.0;
    mock_button(painter, centre - Vec2::new(width / 2.0, 0.0), label, fill, size);
}

/// A light pop-up window with a blue title bar.
pub(super) fn window(painter: &egui::Painter, area: Rect, title: &str) {
    painter.rect(
        area,
        Rounding::same(6.0),
        Color32::from_rgb(0xFA, 0xF9, 0xF6),
        Stroke::new(1.0_f32, palette::ALIST_SELECTED),
    );
    let head = Rect::from_min_size(area.min, Vec2::new(area.width(), 28.0));
    painter.rect_filled(head, Rounding::same(6.0), palette::ALIST_SELECTED);
    text(painter, head.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, title, 13.0, Color32::WHITE);
}

fn draw_screen(painter: &egui::Painter, rect: Rect, s: &Screen, t: f32) {
    let at = |p: Pos2| rect.min + p.to_vec2();
    let area = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(at(Pos2::new(x, y)), Vec2::new(w, h));
    let grey = Color32::from_rgb(0x55, 0x5B, 0x63);
    painter.rect_filled(rect, Rounding::same(4.0), palette::LIBRARY_CANVAS_BG);

    // Toolbar.
    painter.rect_filled(area(0.0, 0.0, STAGE.x, TOOLBAR_H), Rounding::ZERO, palette::TOOLBAR_BG);
    text(painter, at(Pos2::new(12.0, 20.0)), Align2::LEFT_CENTER, "PicCraft", 15.0, palette::ALIST_SELECTED);
    button(painter, at(Pos2::new(120.0, 20.0)), "Library", palette::ALIST_SELECTED, 12.5);
    button(painter, at(WATCH_BTN), "+ Watch Folders", grey, 12.5);
    button(painter, at(Pos2::new(465.0, 20.0)), "Folder Manager", grey, 12.5);

    // Sidebar with the folder tree and its buttons.
    let side_h = STAGE.y - TOOLBAR_H - STATUS_H;
    painter.rect_filled(area(0.0, TOOLBAR_H, SIDE_W, side_h), Rounding::ZERO, palette::ALIST_BG);
    text(painter, at(Pos2::new(12.0, 58.0)), Align2::LEFT_CENTER, "Folders", 12.0, palette::TEXT_MUTED);
    if s.added && !s.hidden {
        painter.rect_filled(area(6.0, 84.0, SIDE_W - 12.0, 24.0), Rounding::same(3.0), palette::ALIST_SELECTED);
        let row = format!("Holiday Photos ({})", s.photos);
        text(painter, at(Pos2::new(16.0, FOLDER_ROW.y)), Align2::LEFT_CENTER, &row, 12.5, Color32::WHITE);
    }
    let buttons_y = MANAGE_BTN.y;
    button(painter, at(Pos2::new(52.0, buttons_y)), "+ Add Folders", palette::ALIST_SELECTED, 11.5);
    button(painter, at(MANAGE_BTN), "Manage", grey, 11.5);
    button(painter, at(SCAN_BTN), "Scan", grey, 11.5);

    // Status bar.
    painter.rect_filled(area(0.0, STAGE.y - STATUS_H, STAGE.x, STATUS_H), Rounding::ZERO, palette::TOOLBAR_BG);
    if s.updating {
        let bar = area(10.0, STAGE.y - 15.0, 70.0, 8.0);
        painter.rect_filled(bar, Rounding::same(4.0), palette::ALIST_SELECTED.gamma_multiply(0.25));
        let done = ((t - 30.0) / 2.4).clamp(0.0, 1.0);
        painter.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * done, bar.height())), Rounding::same(4.0), palette::ALIST_SELECTED);
        painter.text(at(Pos2::new(88.0, STAGE.y - 11.0)), Align2::LEFT_CENTER, "Checking your folders for changes", FontId::proportional(11.0), palette::TEXT_PRIMARY);
    }

    // Banner.
    let mut top = TOOLBAR_H;
    let (fill, edge, words): (Color32, Color32, String) = match s.banner {
        Banner::None => (Color32::TRANSPARENT, Color32::TRANSPARENT, String::new()),
        Banner::Working(_) => (
            Color32::from_rgb(0xFF, 0xF7, 0xE6),
            Color32::from_rgb(0xD4, 0x9A, 0x2A),
            "Library preparation in progress".to_string(),
        ),
        Banner::Complete(left) => (
            Color32::from_rgb(0xE8, 0xF5, 0xEC),
            Color32::from_rgb(0x2E, 0x7D, 0x47),
            format!(
                "Library preparation complete.  This bar will disappear in {left} second{}",
                if left == 1 { "" } else { "s" }
            ),
        ),
    };
    if s.banner != Banner::None {
        let bar = area(SIDE_W, top, STAGE.x - SIDE_W, BANNER_H);
        painter.rect(bar, Rounding::ZERO, fill, Stroke::new(1.0_f32, edge));
        let mid = bar.center().y;
        text(painter, Pos2::new(bar.left() + 10.0, mid), Align2::LEFT_CENTER, &words, 12.0, palette::TEXT_PRIMARY);
        match s.banner {
            Banner::Working(done) => {
                let track = Rect::from_min_size(Pos2::new(bar.left() + 210.0, mid - 4.5), Vec2::new(150.0, 9.0));
                painter.rect_filled(track, Rounding::same(4.5), Color32::from_black_alpha(26));
                let filled = Rect::from_min_size(track.min, Vec2::new(150.0 * done.clamp(0.0, 1.0), 9.0));
                painter.rect_filled(filled, Rounding::same(4.5), palette::ALIST_SELECTED);
                button(painter, at(PAUSE_BTN), "Pause Caching", Color32::from_rgb(0x8C, 0x5A, 0x11), 11.5);
            }
            _ => button(painter, at(PAUSE_BTN + Vec2::new(30.0, 0.0)), "Dismiss", grey, 11.5),
        }
        top += BANNER_H;
    }

    // Thumbnails.
    if !s.added {
        text(painter, at(Pos2::new(478.0, 250.0)), Align2::CENTER_CENTER, "No photos yet.", 15.0, palette::TEXT_MUTED);
    } else if !s.hidden {
        for i in 0..s.photos {
            let cell = Rect::from_min_size(
                at(Pos2::new(SIDE_W + 16.0 + (i % 4) as f32 * 137.0, top + 14.0 + (i / 4) as f32 * 118.0)),
                Vec2::new(124.0, 92.0),
            );
            draw_photo(&painter.with_clip_rect(cell.intersect(painter.clip_rect())), cell, i);
        }
    }

    if s.picker {
        let dialog = area(220.0, 120.0, 350.0, 225.0);
        window(painter, dialog, "Add Folders to Watch List");
        for (row, name) in ["Desktop", "Holiday Photos", "Old Scans"].iter().enumerate() {
            let line = area(232.0, 156.0 + row as f32 * 24.0, 326.0, 22.0);
            let chosen = s.picked && row == 1;
            if chosen {
                painter.rect_filled(line, Rounding::same(3.0), palette::ALIST_SELECTED);
            }
            let colour = if chosen { Color32::WHITE } else { palette::TEXT_PRIMARY };
            text(painter, line.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, name, 12.5, colour);
        }
        button(painter, at(PICKER_OPEN), "Open", palette::ALIST_SELECTED, 12.5);
    }

    if s.manager {
        let dialog = area(206.0, 106.0, 510.0, 190.0);
        window(painter, dialog, "Folder Manager — Watch List");
        text(painter, at(CLOSE_BTN), Align2::CENTER_CENTER, "X", 13.0, Color32::WHITE);
        text(painter, at(Pos2::new(220.0, 156.0)), Align2::LEFT_CENTER, "Watched Folders (1)", 13.0, palette::TEXT_PRIMARY);
        button(painter, at(Pos2::new(650.0, 156.0)), "Rescan All Now", grey, 11.5);
        painter.rect_filled(area(216.0, 206.0, 490.0, 32.0), Rounding::same(3.0), Color32::WHITE);
        painter.circle_filled(at(Pos2::new(230.0, 222.0)), 4.0, palette::BADGE_WATCH_ACTIVE);
        let path = if s.hidden { "Pictures/Holiday Photos  (hidden)" } else { "Pictures/Holiday Photos" };
        let colour = if s.hidden { palette::TEXT_MUTED } else { palette::TEXT_PRIMARY };
        text(painter, at(Pos2::new(244.0, 222.0)), Align2::LEFT_CENTER, path, 12.0, colour);
        button(painter, at(MODE_BOX), "Scan Always     ", grey, 11.5);
        // A drop-down arrow, drawn because the app's font has no such character.
        let tip = at(MODE_BOX + Vec2::new(34.0, 2.5));
        painter.add(egui::Shape::convex_polygon(
            vec![tip, tip + Vec2::new(-4.0, -5.0), tip + Vec2::new(4.0, -5.0)],
            Color32::WHITE,
            Stroke::NONE,
        ));
        button(painter, at(HIDE_BTN), if s.hidden { "Show" } else { "Hide" }, grey, 11.5);
        button(painter, at(Pos2::new(665.0, 222.0)), "Remove", grey, 11.5);
        if s.mode_menu {
            let menu = area(446.0, 240.0, 108.0, 50.0);
            painter.rect(menu, Rounding::same(4.0), Color32::WHITE, Stroke::new(1.0_f32, palette::ALIST_SELECTED));
            painter.rect_filled(area(449.0, 243.0, 102.0, 21.0), Rounding::same(3.0), palette::ALIST_SELECTED);
            text(painter, at(MODE_ALWAYS), Align2::CENTER_CENTER, "Scan Always", 12.0, Color32::WHITE);
            text(painter, at(MODE_ALWAYS + Vec2::new(0.0, 24.0)), Align2::CENTER_CENTER, "Scan Once", 12.0, palette::TEXT_PRIMARY);
        }
    }

    if s.context_menu {
        let menu = area(FOLDER_ROW.x, FOLDER_ROW.y + 4.0, 160.0, 80.0);
        painter.rect(menu, Rounding::same(5.0), Color32::from_rgb(0xFA, 0xF9, 0xF6), Stroke::new(1.0_f32, palette::ALIST_SELECTED));
        for (row, name) in ["Refresh Thumbnails", "Rescan Folder", "Watch List  >"].iter().enumerate() {
            let centre = at(Pos2::new(FOLDER_ROW.x + 10.0, RESCAN_ROW.y + (row as f32 - 1.0) * 24.0));
            let mut colour = palette::TEXT_PRIMARY;
            if row == 1 {
                let line = Rect::from_min_size(centre - Vec2::new(6.0, 11.0), Vec2::new(152.0, 22.0));
                painter.rect_filled(line, Rounding::same(3.0), palette::ALIST_SELECTED);
                colour = Color32::WHITE;
            }
            text(painter, centre, Align2::LEFT_CENTER, name, 12.5, colour);
        }
    }
}

/// The tutorial this module draws, for the shared tests.
#[cfg(test)]
pub(super) const KIND: super::Tutorial = super::Tutorial::WatchFolders;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_is_added_prepared_hidden_shown_and_rescanned() {
        assert_eq!(KIND.title(), "Add your photo folders");
        assert!(!screen(1.0).added);
        assert!(matches!(screen(6.0).banner, Banner::Working(_)));
        assert_eq!(screen(9.6).banner, Banner::Complete(10));
        assert_eq!(screen(15.0).banner, Banner::None);
        assert!(screen(23.0).hidden && !screen(25.0).hidden);
        assert_eq!(screen(27.0).photos, 6);
        assert!(screen(31.0).updating);
        assert_eq!(screen(DURATION).photos, 7);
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
    }
}
