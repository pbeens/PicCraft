//! The "Reject" and "Pick" tutorials: flag photos in the Photo Viewer, then find them in the
//! Library with the Ratings & Flags menu, act on them, and clear the flags. Like the rating tutorial,
//! each is a pure function of time.

use super::*;

pub(super) const REJECT_DURATION: f32 = 23.0;
pub(super) const PICK_DURATION: f32 = 23.0;

pub(super) const REJECT_HEADING: &str = "Why reject, and what else helps";
pub(super) const REJECT_TIPS: &[(&str, &str)] = &[
    ("X (Reject)", "Flags a photo you want to get rid of. Nothing is deleted until you choose Delete."),
    ("Changed your mind?", "Press U to unflag, or P to keep it as a Pick."),
    ("Check first", "Choose Ratings & Flags > Rejected and look through them before you delete."),
    ("Still safe", "Deleted photos go to the Trash or Recycle Bin, so you can restore them."),
    ("Hide, don't delete", "Choose Ratings & Flags > Hide rejected to keep them out of sight and on your drive."),
    ("When to reject", "Blurry, badly exposed, eyes shut, or a near-copy of a better shot."),
];

pub(super) const PICK_HEADING: &str = "Things to do with your Picks";
pub(super) const PICK_TIPS: &[(&str, &str)] = &[
    ("P (Pick)", "A short list of photos to work on. It is separate from the star rating."),
    ("Export", "Make copies to email, share or print. They go into an exports folder."),
    ("Tag or album", "Add a tag, or add them to an album, so you can find the group again."),
    ("Finished?", "Press U to unflag, so the list is empty for your next job."),
    ("What is left", "Choose Ratings & Flags > Unflagged to see photos you have not picked or rejected yet."),
    ("A job at a time", "Pick for one purpose, finish it, unpick, then start the next."),
];

// --- Positions ------------------------------------------------------------------------------

const AUTO: Pos2 = AUTO_POS;
const PICK_BTN: Pos2 = Pos2::new(346.0, BAR_Y);
const REJECT_BTN: Pos2 = Pos2::new(410.0, BAR_Y);
const NEXT_BTN: Pos2 = super::NEXT_POS;
const MARKS_BTN: Rect = Rect { min: Pos2::new(330.0, 8.0), max: Pos2::new(462.0, 32.0) };
const MENU_X: f32 = 330.0;
const MENU_TOP: f32 = 36.0;
const ROW_H: f32 = 24.0;
/// Rows of the Ratings & Flags menu, in order.
const MARKS_ROWS: [&str; 5] = ["Any flag", "Picked", "Rejected", "Unflagged", "Hide rejected"];
const RIGHT_CLICK: Pos2 = Pos2::new(150.0, 130.0);

fn marks_row(row: usize) -> Pos2 {
    Pos2::new(MENU_X + 50.0, MENU_TOP + 26.0 + row as f32 * ROW_H + ROW_H / 2.0)
}

fn context_row(row: usize) -> Pos2 {
    Pos2::new(RIGHT_CLICK.x + 80.0, RIGHT_CLICK.y + 6.0 + row as f32 * ROW_H + ROW_H / 2.0)
}

// The size submenu opens beside "Export" (row 1); this is its second row.
const SIZE_ROW: Pos2 = Pos2::new(RIGHT_CLICK.x + 280.0, RIGHT_CLICK.y + 6.0 + ROW_H * 2.5);
const CONFIRM_BTN: Pos2 = Pos2::new(330.0, 270.0);

// --- The scripts ----------------------------------------------------------------------------

/// The viewer's buttons these tutorials point at, by the label drawn on each.
#[cfg(test)]
pub(super) fn button_targets() -> [(&'static str, Pos2); 4] {
    [("Next", NEXT_BTN), ("Pick", PICK_BTN), ("Reject", REJECT_BTN), ("Auto-advance", AUTO)]
}

/// A moment the pointer clicks, and where.
fn clicks(kind: Tutorial) -> Vec<(f32, Pos2)> {
    if kind == Tutorial::RejectPhotos {
        vec![
            (1.6, AUTO),
            (3.4, REJECT_BTN),
            (5.4, NEXT_BTN),
            (6.8, REJECT_BTN),
            (10.0, MARKS_BTN.center()),
            (11.4, marks_row(2)),
            (14.6, RIGHT_CLICK),
            (16.2, context_row(3)),
            (17.8, CONFIRM_BTN),
            (20.0, MARKS_BTN.center()),
            (21.2, marks_row(0)),
        ]
    } else {
        vec![
            (1.6, AUTO),
            (3.2, PICK_BTN),
            (5.0, PICK_BTN),
            (8.0, MARKS_BTN.center()),
            (9.4, marks_row(1)),
            (12.4, RIGHT_CLICK),
            (13.8, context_row(1)),
            (15.0, SIZE_ROW),
            (20.0, MARKS_BTN.center()),
            (21.2, marks_row(0)),
        ]
    }
}

fn cursor(kind: Tutorial, t: f32) -> Pos2 {
    super::travel(&clicks(kind), t)
}

fn click_age(kind: Tutorial, t: f32) -> Option<f32> {
    clicks(kind)
        .into_iter()
        .map(|(when, _)| t - when)
        .find(|age| (0.0..RIPPLE_SECS).contains(age))
}

/// When the Library takes over from the Photo Viewer.
fn library_from(kind: Tutorial) -> f32 {
    if kind == Tutorial::RejectPhotos { 8.0 } else { 6.2 }
}

/// The Photo Viewer part of the scene.
fn viewer_scene(kind: Tutorial, t: f32) -> Scene {
    let mut flags = [Flag::None; 3];
    let auto_advance = t >= 1.6;
    let (photo, previous, since) = if kind == Tutorial::RejectPhotos {
        if t >= 3.4 {
            flags[0] = Flag::Rejected;
        }
        if t >= 6.8 {
            flags[2] = Flag::Rejected;
        }
        if t >= 5.4 {
            (2, 1, 5.4)
        } else if t >= 3.8 {
            (1, 0, 3.8)
        } else {
            (0, 0, -1.0)
        }
    } else {
        if t >= 3.2 {
            flags[0] = Flag::Picked;
        }
        if t >= 5.0 {
            flags[1] = Flag::Picked;
        }
        if t >= 5.4 {
            (2, 1, 5.4)
        } else if t >= 3.6 {
            (1, 0, 3.6)
        } else {
            (0, 0, -1.0)
        }
    };
    Scene {
        cursor: cursor(kind, t),
        click_age: click_age(kind, t),
        ratings: [0; 3],
        flags,
        auto_advance,
        photo,
        previous,
        slide: ((t - since) / SLIDE_SECS).clamp(0.0, 1.0),
        caption: "",
        step: (0, 0),
    }
}

/// The Library part of the scene.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Library {
    pub flags: [Flag; 6],
    pub deleted: [bool; 6],
    /// Which Ratings & Flags row is chosen (0 = Any flag).
    pub filter: usize,
    pub marks_menu: bool,
    pub selected: bool,
    pub context_menu: bool,
    pub size_menu: bool,
    pub confirm: bool,
    pub toast: bool,
    pub key: Option<&'static str>,
}

pub(super) fn library(kind: Tutorial, t: f32) -> Library {
    let within = |a: f32, b: f32| t >= a && t < b;
    let mut lib = Library {
        flags: [Flag::None; 6],
        deleted: [false; 6],
        filter: 0,
        marks_menu: false,
        selected: false,
        context_menu: false,
        size_menu: false,
        confirm: false,
        toast: false,
        key: None,
    };
    if kind == Tutorial::RejectPhotos {
        for i in [0, 2, 4] {
            lib.flags[i] = Flag::Rejected;
        }
        lib.filter = if (11.4..21.2).contains(&t) { 2 } else { 0 };
        lib.marks_menu = within(10.0, 11.4) || within(20.0, 21.2);
        lib.selected = within(13.2, 17.8);
        lib.key = within(12.8, 13.8).then_some("Ctrl+A");
        lib.context_menu = within(14.6, 16.2);
        lib.confirm = within(16.2, 17.8);
        if t >= 17.8 {
            for i in [0, 2, 4] {
                lib.deleted[i] = true;
            }
        }
    } else {
        for i in [0, 1, 3] {
            lib.flags[i] = if t >= 17.8 { Flag::None } else { Flag::Picked };
        }
        lib.filter = if (9.4..21.2).contains(&t) { 1 } else { 0 };
        lib.marks_menu = within(8.0, 9.4) || within(20.0, 21.2);
        lib.selected = within(11.0, 17.8);
        lib.key = if within(10.6, 11.6) {
            Some("Ctrl+A")
        } else if within(17.4, 18.6) {
            Some("U")
        } else {
            None
        };
        lib.context_menu = within(12.4, 15.0);
        lib.size_menu = within(13.8, 15.0);
        lib.toast = within(15.0, 17.2);
    }
    lib
}

fn captions(kind: Tutorial) -> &'static [(f32, &'static str)] {
    if kind == Tutorial::RejectPhotos {
        &[
            (0.0, "Turn on Auto-advance to move along quickly."),
            (2.2, "Press X, or click Reject, on a photo you don't want."),
            (8.0, "In the Library, rejected photos have a red X."),
            (9.4, "Choose Ratings & Flags, then Rejected, to see only the rejects."),
            (12.4, "Select them all, then right-click and choose Delete."),
            (17.8, "They are in the Trash or Recycle Bin, so you can still get them back."),
            (19.6, "Set Ratings & Flags back to Any flag to see your other photos."),
        ]
    } else {
        &[
            (0.0, "Turn on Auto-advance to move along quickly."),
            (2.2, "Press P, or click Pick, on photos you want to work on."),
            (6.2, "In the Library, picked photos have a green P."),
            (7.6, "Choose Ratings & Flags, then Picked, to see only your Picks."),
            (10.4, "Select them all and do the job: export, tag or add to an album."),
            (17.2, "Finished? Press U to unflag them."),
            (19.6, "Set Ratings & Flags back to Any flag. You are ready for the next job."),
        ]
    }
}

pub(super) fn notes(kind: Tutorial) -> Vec<Callout> {
    let c = |from, to, text, target: Pos2, note: Pos2| Callout { from, to, text, target, note };
    let above = 310.0;
    // The middle of a thumbnail in the Library's top row.
    let photo = Pos2::new(STAGE.x / 2.0, 140.0);
    if kind == Tutorial::RejectPhotos {
        vec![
            c(0.4, 2.2, "Turn on Auto-advance", AUTO, Pos2::new(600.0, above)),
            c(2.4, 3.6, "Blurry? Reject it", REJECT_BTN, Pos2::new(440.0, above)),
            c(3.9, 5.2, "This one is good, so go to the next", NEXT_BTN, Pos2::new(300.0, 90.0)),
            c(5.8, 7.8, "Reject this one too", REJECT_BTN, Pos2::new(440.0, above)),
            c(8.2, 9.6, "A red X shows each reject", Pos2::new(32.0, 68.0), Pos2::new(250.0, 250.0)),
            c(10.2, 11.3, "Choose Rejected", marks_row(2), Pos2::new(610.0, 170.0)),
            c(11.6, 13.2, "Only the rejects are showing", photo, Pos2::new(380.0, 330.0)),
            c(14.8, 16.1, "Right-click, then Delete", context_row(3), Pos2::new(500.0, 270.0)),
            c(16.4, 17.7, "PicCraft asks first", CONFIRM_BTN, Pos2::new(560.0, 340.0)),
            c(18.2, 19.6, "Gone from here, but still in the Trash", photo, Pos2::new(380.0, 330.0)),
            c(21.5, REJECT_DURATION, "Your good photos remain", photo, Pos2::new(380.0, 360.0)),
        ]
    } else {
        vec![
            c(0.4, 2.2, "Turn on Auto-advance", AUTO, Pos2::new(600.0, above)),
            c(2.3, 3.4, "Pick this one", PICK_BTN, Pos2::new(300.0, above)),
            c(3.9, 5.2, "And this one", PICK_BTN, Pos2::new(300.0, above)),
            c(6.4, 7.6, "A green P shows each Pick", Pos2::new(32.0, 68.0), Pos2::new(250.0, 250.0)),
            c(8.2, 9.3, "Choose Picked", marks_row(1), Pos2::new(610.0, 150.0)),
            c(9.6, 10.6, "Just your Picks", photo, Pos2::new(380.0, 330.0)),
            c(12.6, 13.7, "Right-click for the choices", context_row(1), Pos2::new(520.0, 280.0)),
            c(13.9, 14.9, "Pick a size", SIZE_ROW, Pos2::new(560.0, 300.0)),
            c(15.3, 17.1, "Copies are saved, and your originals are unchanged", photo, Pos2::new(380.0, 330.0)),
            c(18.0, 19.6, "Unpicked: the list is empty again", Pos2::new(380.0, 236.0), Pos2::new(380.0, 330.0)),
            c(21.5, PICK_DURATION, "All your photos, ready for next time", photo, Pos2::new(380.0, 360.0)),
        ]
    }
}

// --- Drawing --------------------------------------------------------------------------------

/// Draws the scene and returns its caption and step.
pub(super) fn draw(
    painter: &egui::Painter,
    rect: Rect,
    kind: Tutorial,
    t: f32,
) -> (&'static str, (usize, usize)) {
    if t < library_from(kind) {
        draw_viewer(painter, rect, &viewer_scene(kind, t));
    } else {
        draw_library(painter, rect, &library(kind, t));
    }
    let duration = kind.duration();
    if let Some((note, alpha)) = note_at(notes(kind), t, duration) {
        draw_callout(painter, rect, &note, alpha);
    }
    draw_cursor(painter, rect, cursor(kind, t), click_age(kind, t));
    let list = captions(kind);
    let step = list.iter().rposition(|(from, _)| t >= *from).unwrap_or(0);
    (list[step].1, (step + 1, list.len()))
}

fn text(painter: &egui::Painter, at: Pos2, align: Align2, s: &str, size: f32, colour: Color32) {
    painter.text(at, align, s, FontId::proportional(size), colour);
}

/// A light menu, as PicCraft draws its pop-ups; `hot` is the highlighted row.
fn menu(painter: &egui::Painter, top_left: Pos2, width: f32, heading: Option<&str>, rows: &[&str], hot: Option<usize>) {
    let head = if heading.is_some() { 26.0 } else { 6.0 };
    let r = Rect::from_min_size(top_left, Vec2::new(width, head + rows.len() as f32 * ROW_H + 6.0));
    painter.rect(
        r,
        Rounding::same(5.0),
        Color32::from_rgb(0xFA, 0xF9, 0xF6),
        Stroke::new(1.0_f32, palette::ALIST_SELECTED),
    );
    if let Some(h) = heading {
        text(painter, r.min + Vec2::new(10.0, 14.0), Align2::LEFT_CENTER, h, 12.0, palette::TEXT_MUTED);
    }
    for (i, row) in rows.iter().enumerate() {
        let line = Rect::from_min_size(
            r.min + Vec2::new(4.0, head + i as f32 * ROW_H),
            Vec2::new(width - 8.0, ROW_H),
        );
        let on = hot == Some(i);
        if on {
            painter.rect_filled(line, Rounding::same(3.0), palette::ALIST_SELECTED);
        }
        let colour = if on { Color32::WHITE } else { palette::TEXT_PRIMARY };
        text(painter, line.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, row, 12.5, colour);
    }
}

fn draw_library(painter: &egui::Painter, rect: Rect, lib: &Library) {
    let at = |p: Pos2| rect.min + p.to_vec2();
    painter.rect_filled(rect, Rounding::same(4.0), palette::LIBRARY_CANVAS_BG);

    // Toolbar.
    let bar = Rect::from_min_size(rect.min, Vec2::new(STAGE.x, 40.0));
    painter.rect_filled(bar, Rounding::ZERO, palette::TOOLBAR_BG);
    let y = 20.0;
    text(painter, at(Pos2::new(12.0, y)), Align2::LEFT_CENTER, "PicCraft", 15.0, palette::ALIST_SELECTED);
    mock_button(painter, at(Pos2::new(88.0, y)), "Library", palette::ALIST_SELECTED, 12.5);
    text(painter, at(Pos2::new(160.0, y)), Align2::LEFT_CENTER, "Photo Viewer", 12.5, palette::TEXT_PRIMARY);
    let active = lib.filter != 0;
    let marks = MARKS_BTN.translate(rect.min.to_vec2());
    painter.rect(
        marks,
        Rounding::same(4.0),
        if active { palette::ALIST_SELECTED } else { Color32::from_rgb(0xFA, 0xF9, 0xF6) },
        Stroke::new(1.0_f32, palette::BORDER_LIGHT),
    );
    let label = if active { MARKS_ROWS[lib.filter].to_string() } else { "Ratings & Flags".to_string() };
    let colour = if active { Color32::WHITE } else { palette::TEXT_PRIMARY };
    text(painter, marks.center(), Align2::CENTER_CENTER, &label, 12.5, colour);
    text(painter, at(Pos2::new(490.0, y)), Align2::LEFT_CENTER, "Sort: Name", 12.0, palette::TEXT_PRIMARY);
    let search = Rect::from_min_size(at(Pos2::new(580.0, 9.0)), Vec2::new(168.0, 22.0));
    painter.rect(search, Rounding::same(3.0), Color32::WHITE, Stroke::new(1.0_f32, palette::BORDER_LIGHT));
    text(painter, search.left_center() + Vec2::new(6.0, 0.0), Align2::LEFT_CENTER, "Search photos...", 11.5, palette::TEXT_MUTED);

    // Thumbnails that match the filter and have not been deleted.
    let shown: Vec<usize> = (0..6)
        .filter(|&i| !lib.deleted[i])
        .filter(|&i| match lib.filter {
            1 => lib.flags[i] == Flag::Picked,
            2 => lib.flags[i] == Flag::Rejected,
            _ => true,
        })
        .collect();
    for (slot, &i) in shown.iter().enumerate() {
        let cell = Rect::from_min_size(
            at(Pos2::new(20.0 + (slot % 3) as f32 * 246.0, 56.0 + (slot / 3) as f32 * 188.0)),
            Vec2::new(228.0, 152.0),
        );
        if lib.selected {
            painter.rect_filled(cell.expand(4.0), Rounding::same(3.0), palette::THUMB_SEL_OUTER);
            painter.rect_filled(cell.expand(1.5), Rounding::same(2.0), palette::THUMB_SEL_INNER);
        }
        draw_photo(&painter.with_clip_rect(cell.intersect(painter.clip_rect())), cell, i);
        draw_flag_chip(painter, cell.left_top() + Vec2::new(5.0, 5.0), lib.flags[i]);
        let name = format!("IMG_{}.jpg", 2041 + i);
        text(painter, cell.center_bottom() + Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, &name, 11.5, palette::TEXT_PRIMARY);
    }
    if shown.is_empty() {
        text(painter, rect.center(), Align2::CENTER_CENTER, "No photos match this filter.", 14.0, palette::TEXT_MUTED);
    }

    if lib.marks_menu {
        menu(painter, at(Pos2::new(MENU_X, MENU_TOP)), 150.0, Some("Flag"), &MARKS_ROWS, Some(lib.filter));
    }
    if lib.context_menu {
        let picking = lib.flags.contains(&Flag::Picked);
        let delete = format!("Delete 3 Photos (Move to {})...", crate::platform::trash_name());
        let rows = ["Rating and Flag  >", "Export 3 Photos  >", "Add to Album  >", delete.as_str()];
        let hot = if picking { Some(1) } else { Some(3) };
        menu(painter, at(RIGHT_CLICK), 230.0, None, &rows, hot);
    }
    if lib.size_menu {
        menu(painter, at(RIGHT_CLICK + Vec2::new(232.0, ROW_H)), 130.0, None, &["800 px", "1200 px", "100% (full size)"], Some(1));
    }
    if lib.confirm {
        let bin = crate::platform::trash_name();
        let d = Rect::from_min_size(at(Pos2::new(220.0, 160.0)), Vec2::new(320.0, 135.0));
        painter.rect(d, Rounding::same(6.0), Color32::from_rgb(0xFA, 0xF9, 0xF6), Stroke::new(1.0_f32, palette::ALIST_SELECTED));
        let head = Rect::from_min_size(d.min, Vec2::new(d.width(), 28.0));
        painter.rect_filled(head, Rounding::same(6.0), palette::ALIST_SELECTED);
        text(painter, head.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, &format!("Move to {bin}?"), 13.0, Color32::WHITE);
        text(painter, d.min + Vec2::new(12.0, 50.0), Align2::LEFT_CENTER, &format!("Move 3 photos from your drive to the {bin}?"), 12.5, palette::TEXT_PRIMARY);
        mock_button(painter, at(CONFIRM_BTN - Vec2::new(55.0, 0.0)), &format!("Move to {bin}"), REJECT_RED, 12.5);
        mock_button(painter, at(CONFIRM_BTN + Vec2::new(90.0, 0.0)), "Cancel", Color32::from_gray(0x77), 12.5);
    }
    let banner = |words: &str, centre: Pos2, size: f32| {
        let galley = painter.layout_no_wrap(words.to_string(), FontId::proportional(size), Color32::WHITE);
        let r = Rect::from_center_size(at(centre), galley.size() + Vec2::new(28.0, 16.0));
        painter.rect_filled(r, Rounding::same(8.0), Color32::from_black_alpha(215));
        painter.galley(r.min + Vec2::new(14.0, 8.0), galley, Color32::WHITE);
    };
    if lib.toast {
        banner("Exported 3 photos to the exports folder", Pos2::new(380.0, 420.0), 13.0);
    }
    if let Some(key) = lib.key {
        banner(&format!("Press  {}", crate::platform::keys(key)), Pos2::new(380.0, 415.0), 18.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [Tutorial; 2] = [Tutorial::RejectPhotos, Tutorial::PickPhotos];

    #[test]
    fn the_pointer_is_on_its_target_at_every_click() {
        for kind in KINDS {
            for (when, target) in clicks(kind) {
                let at = cursor(kind, when);
                assert!((at - target).length() < 1.0, "{kind:?} at {when}s: {at:?}, not {target:?}");
            }
        }
    }

    #[test]
    fn rejects_are_filtered_then_deleted() {
        assert_eq!(library(Tutorial::RejectPhotos, 12.0).filter, 2);
        assert!(library(Tutorial::RejectPhotos, 17.0).confirm);
        let done = library(Tutorial::RejectPhotos, REJECT_DURATION);
        assert_eq!(done.deleted, [true, false, true, false, true, false]);
        assert_eq!(done.filter, 0);
    }

    #[test]
    fn picks_are_used_then_cleared() {
        let used = library(Tutorial::PickPhotos, 16.0);
        assert!(used.toast && used.flags.contains(&Flag::Picked));
        let done = library(Tutorial::PickPhotos, PICK_DURATION);
        assert!(done.flags.iter().all(|f| *f == Flag::None));
        assert!(done.deleted.iter().all(|d| !d), "picking never deletes");
    }

    #[test]
    fn notes_take_turns_and_stay_on_the_stage() {
        for kind in KINDS {
            let all = notes(kind);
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
}
