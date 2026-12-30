//! Animated tutorials (Help → Tutorials). Each one is a small scripted scene drawn in the
//! window: a mock of the part of PicCraft being taught, a cursor that moves and clicks, and a
//! caption for each step. Nothing here touches the user's photos or settings, so a tutorial can
//! be watched at any time.
//!
//! A scene is a pure function of time (`rate_scene`), so it is easy to test and to pause,
//! restart or scrub.

use crate::theme::palette;
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2};

#[path = "tutorial_captions.rs"]
mod captions;
#[path = "tutorial_colors.rs"]
mod colors;
#[path = "tutorial_compare.rs"]
mod compare;
#[path = "tutorial_flags.rs"]
mod flags;
#[path = "tutorial_intro.rs"]
mod intro;
#[path = "tutorial_keepers.rs"]
mod keepers;
#[path = "tutorial_library.rs"]
mod library;
#[path = "tutorial_open.rs"]
mod open;
#[path = "tutorial_organize.rs"]
mod organize;
#[path = "tutorial_raw.rs"]
mod raw;
#[path = "tutorial_share.rs"]
mod share;
#[path = "tutorial_slideshow.rs"]
mod slideshow;
#[path = "tutorial_watch.rs"]
mod watch;
#[cfg(test)]
#[path = "tutorial_export.rs"]
mod export;

/// Size of the picture area, in points.
const STAGE: Vec2 = Vec2::new(760.0, 450.0);

/// The tutorials in the Help menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tutorial {
    WatchFolders,
    OpenPhoto,
    OrganizePhotos,
    CaptionsAndAltText,
    RatePhotos,
    RejectPhotos,
    PickPhotos,
    CompareAndDates,
    ChooseKeepers,
    AddRawFiles,
    ReviewRawPairs,
    CorrectColors,
    ExportCopies,
    Slideshow,
}

impl Tutorial {
    pub const ALL: [Tutorial; 14] = [
        Tutorial::WatchFolders,
        Tutorial::OpenPhoto,
        Tutorial::OrganizePhotos,
        Tutorial::CaptionsAndAltText,
        Tutorial::RatePhotos,
        Tutorial::RejectPhotos,
        Tutorial::PickPhotos,
        Tutorial::CompareAndDates,
        Tutorial::ChooseKeepers,
        Tutorial::AddRawFiles,
        Tutorial::ReviewRawPairs,
        Tutorial::CorrectColors,
        Tutorial::ExportCopies,
        Tutorial::Slideshow,
    ];

    /// The heading it sits under in the menu. `ALL` keeps each group together.
    pub fn group(self) -> &'static str {
        match self {
            Tutorial::WatchFolders | Tutorial::OpenPhoto => "Getting started",
            Tutorial::OrganizePhotos
            | Tutorial::CaptionsAndAltText
            | Tutorial::RatePhotos
            | Tutorial::RejectPhotos
            | Tutorial::PickPhotos => "Organizing your photos",
            Tutorial::CompareAndDates | Tutorial::ChooseKeepers => "Finding and comparing",
            Tutorial::AddRawFiles | Tutorial::ReviewRawPairs => "Working with RAW files",
            Tutorial::CorrectColors => "Editing your photos",
            Tutorial::ExportCopies => "Sharing your photos",
            Tutorial::Slideshow => "Viewing your photos",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Tutorial::WatchFolders => "Add your photo folders",
            Tutorial::OpenPhoto => "Open a photo from your files",
            Tutorial::ChooseKeepers => "Choose the keepers in Compare",
            Tutorial::AddRawFiles => "Add your RAW files",
            Tutorial::ReviewRawPairs => "Delete RAWs you don't need",
            Tutorial::CorrectColors => "Correct the colors of a photo",
            Tutorial::ExportCopies => "Export copies to share",
            Tutorial::OrganizePhotos => "Tags, albums and folders",
            Tutorial::CaptionsAndAltText => "Add captions and alt text",
            Tutorial::CompareAndDates => "Find photos by date, and compare them",
            Tutorial::Slideshow => "Play a fullscreen slideshow",
            Tutorial::RatePhotos => "Rate photos and use Auto advance",
            Tutorial::RejectPhotos => "Reject photos, then delete them",
            Tutorial::PickPhotos => "Pick photos, use them, then unpick",
        }
    }

    /// Heading and short tips shown under the animation: why and how to use the feature.
    pub fn tips(self) -> (&'static str, &'static [(&'static str, &'static str)]) {
        match self {
            Tutorial::WatchFolders => (watch::HEADING, watch::TIPS),
            Tutorial::OrganizePhotos => (organize::HEADING, organize::TIPS),
            Tutorial::CaptionsAndAltText => (captions::HEADING, captions::TIPS),
            Tutorial::CompareAndDates => (compare::HEADING, compare::TIPS),
            Tutorial::Slideshow => (slideshow::HEADING, slideshow::TIPS),
            Tutorial::AddRawFiles => (raw::ADD_HEADING, raw::ADD_TIPS),
            Tutorial::ReviewRawPairs => (raw::REVIEW_HEADING, raw::REVIEW_TIPS),
            Tutorial::CorrectColors => (colors::HEADING, colors::TIPS),
            Tutorial::ExportCopies => (share::HEADING, share::TIPS),
            Tutorial::ChooseKeepers => (keepers::HEADING, keepers::TIPS),
            Tutorial::OpenPhoto => (open::HEADING, open::TIPS),
            Tutorial::RejectPhotos => (flags::REJECT_HEADING, flags::REJECT_TIPS),
            Tutorial::PickPhotos => (flags::PICK_HEADING, flags::PICK_TIPS),
            Tutorial::RatePhotos => (
                "Why rate your photos?",
                &[
                    ("No stars", "Not looked at yet. Leave it that way until you have decided."),
                    ("X (Reject)", "Photos you have decided to get rid of, such as blurry or badly exposed ones. Reject only the clear misses on your first pass. Later show them with Ratings & Flags > Rejected, check them, then delete them all at once."),
                    ("1 star", "Worth keeping, but only just. If you would delete it, press X instead."),
                    ("2 stars", "Fine, but nothing special, such as a near-duplicate of a better shot or a record of the day."),
                    ("3 stars", "Good photos, and the ones to look at again for sharing or editing."),
                    ("4 stars", "Very good. Ones you would be happy to show people."),
                    ("5 stars", "The best of the best. Keep these few, so they are easy to find."),
                    ("P (Pick)", "Photos you want to work on next, such as ones to edit, print or share. Show only your Picks to get started."),
                    ("A quick way", "Turn on Auto-advance. First pass: press X on the clear misses. Second pass: give the rest stars. Photos you are unsure of can stay unrated."),
                    ("Your scale", "There is no standard meaning for each star. Decide what yours mean and stay consistent."),
                ],
            ),
        }
    }

    /// The fuller text on the first screen, under the same heading as the tips.
    fn intro(self) -> intro::Intro {
        match self {
            Tutorial::WatchFolders => intro::WATCH,
            Tutorial::OrganizePhotos => intro::ORGANIZE,
            Tutorial::CaptionsAndAltText => intro::CAPTIONS,
            Tutorial::CompareAndDates => intro::COMPARE,
            Tutorial::Slideshow => intro::SLIDESHOW,
            Tutorial::AddRawFiles => intro::ADD_RAW,
            Tutorial::ReviewRawPairs => intro::REVIEW_RAW,
            Tutorial::CorrectColors => intro::COLORS,
            Tutorial::ExportCopies => intro::SHARE,
            Tutorial::ChooseKeepers => intro::KEEPERS,
            Tutorial::OpenPhoto => intro::OPEN,
            Tutorial::RatePhotos => intro::RATE,
            Tutorial::RejectPhotos => intro::REJECT,
            Tutorial::PickPhotos => intro::PICK,
        }
    }

    fn duration(self) -> f32 {
        match self {
            Tutorial::WatchFolders => watch::DURATION,
            Tutorial::OrganizePhotos => organize::DURATION,
            Tutorial::CaptionsAndAltText => captions::DURATION,
            Tutorial::CompareAndDates => compare::DURATION,
            Tutorial::Slideshow => slideshow::DURATION,
            Tutorial::AddRawFiles => raw::ADD_DURATION,
            Tutorial::ReviewRawPairs => raw::REVIEW_DURATION,
            Tutorial::CorrectColors => colors::DURATION,
            Tutorial::ExportCopies => share::DURATION,
            Tutorial::ChooseKeepers => keepers::DURATION,
            Tutorial::OpenPhoto => open::DURATION,
            Tutorial::RatePhotos => RATE_DURATION,
            Tutorial::RejectPhotos => flags::REJECT_DURATION,
            Tutorial::PickPhotos => flags::PICK_DURATION,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    None,
    Picked,
    Rejected,
}

/// What is on screen at one moment of a scene.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    /// Cursor position, in points from the stage's top-left corner.
    pub cursor: Pos2,
    /// Seconds since the last click, while a click ripple is showing.
    pub click_age: Option<f32>,
    /// Star rating (0 to 5) of each photo.
    pub ratings: [u8; 3],
    /// Pick / reject flag of each photo.
    pub flags: [Flag; 3],
    pub auto_advance: bool,
    /// Photo shown now, the one shown before it, and how far the slide between them has gone (0 to 1).
    pub photo: usize,
    pub previous: usize,
    pub slide: f32,
    pub caption: &'static str,
    /// Step number (from 1) and how many steps there are.
    pub step: (usize, usize),
}

// --- The "rate photos" script -------------------------------------------------------------

const RATE_DURATION: f32 = 13.0;
// Where the Photo Viewer's rating bar puts things, so the cursor lands on them.
const TOP_BAR_H: f32 = 36.0;
const MARK_BAR_H: f32 = 34.0;
const FILMSTRIP_H: f32 = 74.0;
const STAR_X: f32 = 99.0;
const STAR_STEP: f32 = 30.0;
const BAR_Y: f32 = STAGE.y - MARK_BAR_H / 2.0;
const AUTO_POS: Pos2 = Pos2::new(STAGE.x - 112.0, BAR_Y);
/// Middle of the Viewer's Next button, which the Reject tutorial points at and clicks.
const NEXT_POS: Pos2 = Pos2::new(248.0, TOP_BAR_H / 2.0);
const SLIDE_SECS: f32 = 0.35;
const RIPPLE_SECS: f32 = 0.4;

fn star_pos(n: u8) -> Pos2 {
    Pos2::new(STAR_X + (n as f32 - 1.0) * STAR_STEP, BAR_Y)
}

/// Where the cursor is at each time, moving smoothly from one waypoint to the next.
fn waypoints() -> [(f32, Pos2); 8] {
    [
        (0.0, Pos2::new(600.0, 220.0)),
        (1.6, Pos2::new(600.0, 220.0)),
        (2.6, star_pos(4)),
        (5.0, star_pos(4)),
        (5.6, AUTO_POS),
        (7.0, AUTO_POS),
        (7.8, star_pos(5)),
        (10.0, star_pos(5)),
    ]
}

/// Times at which the cursor clicks, and what the click does.
const CLICK_RATE4: f32 = 2.9;
const CLICK_AUTO: f32 = 5.8;
const CLICK_RATE5: f32 = 8.0;
const CLICK_RATE3: f32 = 11.0;

fn cursor_at(t: f32) -> Pos2 {
    // After the last waypoint the cursor heads for the third star of the next photo.
    let mut points: Vec<(f32, Pos2)> = waypoints().to_vec();
    points.push((10.8, star_pos(3)));
    points.push((RATE_DURATION, star_pos(3)));
    path_at(&points, t)
}

/// The pointer travels to each click, then stays until just before the next one.
fn travel(clicks: &[(f32, Pos2)], t: f32) -> Pos2 {
    let mut points = vec![(0.0, Pos2::new(600.0, 220.0))];
    let mut at = points[0].1;
    for &(when, target) in clicks {
        let leave = (when - 1.0).max(points.last().map_or(0.0, |p| p.0));
        points.push((leave, at));
        points.push((when - 0.15, target));
        points.push((when, target));
        at = target;
    }
    path_at(&points, t)
}

/// Position along a list of (time, point) waypoints, easing between neighbours.
fn path_at(points: &[(f32, Pos2)], t: f32) -> Pos2 {
    let last = points.len() - 1;
    if t <= points[0].0 {
        return points[0].1;
    }
    for i in 0..last {
        let (t0, p0) = points[i];
        let (t1, p1) = points[i + 1];
        if t <= t1 {
            let k = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
            let eased = k * k * (3.0 - 2.0 * k);
            return p0 + (p1 - p0) * eased;
        }
    }
    points[last].1
}


/// A pop-up note with an arrow, shown for part of a scene.
struct Callout {
    from: f32,
    to: f32,
    text: &'static str,
    /// What the arrow points at, and where the middle of the note sits (stage points).
    target: Pos2,
    note: Pos2,
}

/// Seconds a note takes to fade in or out.
const FADE_SECS: f32 = 0.2;

fn callouts() -> [Callout; 8] {
    let photo = Pos2::new(STAGE.x / 2.0, 200.0);
    let above_bar = 310.0;
    let top_of_photo = 80.0;
    let c = |from, to, text, target, note| Callout { from, to, text, target, note };
    [
        c(0.3, 2.1, "The Photo Viewer shows one photo at a time", photo, Pos2::new(photo.x, top_of_photo)),
        c(2.1, 3.0, "Click a star, or press 1 to 5", star_pos(4), Pos2::new(250.0, above_bar)),
        c(3.1, 4.9, "Saved! The thumbnail shows 4 stars", Pos2::new(40.0, 405.0), Pos2::new(190.0, 270.0)),
        c(5.1, 7.0, "Turn on Auto-advance", AUTO_POS, Pos2::new(STAGE.x - 150.0, above_bar)),
        c(7.1, 8.3, "Now give it 5 stars", star_pos(5), Pos2::new(300.0, above_bar)),
        c(8.5, 10.3, "The next photo appears by itself", photo, Pos2::new(photo.x, top_of_photo)),
        c(10.3, 11.2, "Rate this one too", star_pos(3), Pos2::new(230.0, above_bar)),
        c(11.5, RATE_DURATION, "...and on to the next one", Pos2::new(250.0, 385.0), Pos2::new(380.0, 290.0)),
    ]
}

/// The note showing at `t` seconds in the rating tutorial.
fn callout_at(t: f32) -> Option<(Callout, f32)> {
    note_at(callouts().into(), t, RATE_DURATION)
}

/// The note showing at `t` seconds, and how solid it is (0 to 1).
fn note_at(notes: Vec<Callout>, t: f32, duration: f32) -> Option<(Callout, f32)> {
    let last = t >= duration;
    notes
        .into_iter()
        .find(|c| t >= c.from && (t < c.to || (last && c.to >= duration)))
        .map(|c| {
            let fade_in = (t - c.from) / FADE_SECS;
            // The final note stays up while the finished scene is held.
            let fade_out = if c.to >= duration { 1.0 } else { (c.to - t) / FADE_SECS };
            let alpha = fade_in.min(fade_out).clamp(0.0, 1.0);
            (c, alpha)
        })
}

fn draw_callout(painter: &egui::Painter, rect: Rect, callout: &Callout, alpha: f32) {
    let accent = Color32::from_rgb(0xFF, 0xB0, 0x20).gamma_multiply(alpha);
    let galley = painter.layout_no_wrap(
        callout.text.to_string(),
        FontId::proportional(14.0),
        Color32::from_gray(0x15).gamma_multiply(alpha),
    );
    let size = galley.size() + Vec2::new(22.0, 14.0);
    let note = Rect::from_center_size(rect.min + callout.note.to_vec2(), size);
    let target = rect.min + callout.target.to_vec2();

    // The arrow runs from the edge of the note to just short of the target.
    let away = target - note.center();
    if away.length() > 1.0 {
        let dir = away.normalized();
        let to_edge = (note.width() / 2.0 / away.x.abs().max(0.001))
            .min(note.height() / 2.0 / away.y.abs().max(0.001));
        let start = note.center() + away * to_edge.min(1.0);
        let tip = target - dir * 18.0;
        if (tip - start).dot(dir) > 8.0 {
            let side = Vec2::new(-dir.y, dir.x);
            painter.line_segment([start, tip - dir * 8.0], Stroke::new(3.0_f32, accent));
            painter.add(egui::Shape::convex_polygon(
                vec![tip, tip - dir * 12.0 + side * 7.0, tip - dir * 12.0 - side * 7.0],
                accent,
                Stroke::NONE,
            ));
        }
    }
    painter.rect(
        note,
        Rounding::same(8.0),
        Color32::from_rgb(0xFF, 0xFD, 0xF5).gamma_multiply(alpha),
        Stroke::new(2.0_f32, accent),
    );
    painter.galley(note.min + Vec2::new(11.0, 7.0), galley, Color32::BLACK);
}

/// The state of the "rate photos" tutorial `t` seconds in.
pub fn rate_scene(t: f32) -> Scene {
    let ratings = [
        if t >= CLICK_RATE5 {
            5
        } else if t >= CLICK_RATE4 {
            4
        } else {
            0
        },
        if t >= CLICK_RATE3 { 3 } else { 0 },
        0,
    ];
    let auto_advance = t >= CLICK_AUTO;
    // Rating with Auto advance on shows the next photo a moment after the click.
    let (first_move, second_move) = (CLICK_RATE5 + 0.4, CLICK_RATE3 + 0.4);
    let (photo, previous, slide) = if t >= second_move {
        (2, 1, ((t - second_move) / SLIDE_SECS).clamp(0.0, 1.0))
    } else if t >= first_move {
        (1, 0, ((t - first_move) / SLIDE_SECS).clamp(0.0, 1.0))
    } else {
        (0, 0, 1.0)
    };
    let clicks = [CLICK_RATE4, CLICK_AUTO, CLICK_RATE5, CLICK_RATE3];
    let click_age = clicks
        .iter()
        .map(|c| t - c)
        .find(|age| (0.0..RIPPLE_SECS).contains(age));
    let (caption, step) = if t < 2.2 {
        ("Open a photo in the Photo Viewer.", 1)
    } else if t < 5.0 {
        ("Click a star to rate it. You can also press 1 to 5 on the keyboard.", 2)
    } else if t < 7.2 {
        ("Turn on Auto advance to move on after each rating.", 3)
    } else if t < 10.0 {
        ("Rate again. PicCraft saves the rating and shows the next photo.", 4)
    } else {
        ("Keep going: each rating takes you to the next photo.", 5)
    };
    Scene {
        cursor: cursor_at(t),
        click_age,
        ratings,
        flags: [Flag::None; 3],
        auto_advance,
        photo,
        previous,
        slide,
        caption,
        step: (step, 5),
    }
}

/// Draws the picture for `t` seconds into a tutorial, and returns its caption and step.
fn draw_stage(
    painter: &egui::Painter,
    rect: Rect,
    tutorial: Tutorial,
    t: f32,
) -> (&'static str, (usize, usize)) {
    match tutorial {
        Tutorial::RatePhotos => {
            let scene = rate_scene(t);
            draw_viewer(painter, rect, &scene);
            if let Some((callout, alpha)) = callout_at(t) {
                draw_callout(painter, rect, &callout, alpha);
            }
            draw_cursor(painter, rect, scene.cursor, scene.click_age);
            (scene.caption, scene.step)
        }
        Tutorial::WatchFolders => watch::draw(painter, rect, t),
        Tutorial::OrganizePhotos => organize::draw(painter, rect, t),
        Tutorial::CaptionsAndAltText => captions::draw(painter, rect, t),
        Tutorial::CompareAndDates => compare::draw(painter, rect, t),
        Tutorial::Slideshow => slideshow::draw(painter, rect, t),
        Tutorial::CorrectColors => colors::draw(painter, rect, t),
        Tutorial::ExportCopies => share::draw(painter, rect, t),
        Tutorial::AddRawFiles | Tutorial::ReviewRawPairs => raw::draw(painter, rect, tutorial, t),
        Tutorial::ChooseKeepers => keepers::draw(painter, rect, t),
        Tutorial::OpenPhoto => open::draw(painter, rect, t),
        kind => flags::draw(painter, rect, kind, t),
    }
}

// --- The window -----------------------------------------------------------------------------

/// The open tutorial and where it is up to.
pub struct TutorialPlayer {
    pub tutorial: Tutorial,
    time: f32,
    playing: bool,
    /// Plays at half speed, for anyone who wants more time to follow along.
    half_speed: bool,
    /// The tips are shown on their own first; the animation starts when the viewer asks.
    intro: bool,
}

impl TutorialPlayer {
    pub fn new(tutorial: Tutorial) -> Self {
        TutorialPlayer { tutorial, time: 0.0, playing: false, half_speed: false, intro: true }
    }

    /// Leaves the tips screen and shows the animation `seconds` in, paused. For screenshots.
    pub fn play_from(&mut self, seconds: f32) {
        self.intro = false;
        self.time = seconds;
        self.playing = false;
    }

    /// Leaves the tips screen and plays the animation from the beginning.
    fn start(&mut self) {
        self.intro = false;
        self.time = 0.0;
        self.playing = true;
    }
}

/// Seconds to hold the finished scene before it starts again.
const END_PAUSE: f32 = 1.5;

/// Draws the tutorial window. Returns `true` when it should close.
pub fn show(ctx: &egui::Context, player: &mut TutorialPlayer) -> bool {
    let mut close = false;
    if player.playing {
        let speed = if player.half_speed { 0.5 } else { 1.0 };
        player.time += ctx.input(|i| i.stable_dt).min(0.1) * speed;
        let total = player.tutorial.duration() + END_PAUSE;
        if player.time >= total {
            player.time -= total;
        }
        ctx.request_repaint();
    }
    let t = player.time.min(player.tutorial.duration());
    let tutorial = player.tutorial;
    let title = player.tutorial.title();

    // On a short screen the animation window scrolls, so the tips below it can be read. A
    // scrolling window is only as tall as it is told to be: the screen's height, up to what the
    // animation, its controls and the tips need.
    let screen = ctx.screen_rect().height() - 60.0;
    // The introduction has its own scrolling area.
    let window = egui::Window::new("Tutorial");
    let window = if player.intro {
        window
    } else {
        window.vscroll(true).min_height(screen.min(STAGE.y + 430.0)).max_height(screen)
    };
    window
        .title_bar(false)
        .frame(crate::theme::window_frame(&ctx.style()))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            if crate::theme::window_title_bar(ui, title) {
                close = true;
            }
            crate::theme::window_body(ui, |ui| {
                let (heading, tips) = tutorial.tips();
                if player.intro {
                    ui.set_width(STAGE.x);
                    ui.add_space(4.0);
                    bold_label(ui, heading.to_string(), 20.0);
                    ui.add_space(10.0);
                    let (lead, details) = tutorial.intro();
                    // Scrolls on a small screen, so the button below is never pushed off it.
                    let room = (ui.ctx().screen_rect().height() - 220.0).max(160.0);
                    egui::ScrollArea::vertical().max_height(room).show(ui, |ui| {
                        paragraph(ui, lead, 16.5, palette::TEXT_PRIMARY);
                        ui.add_space(14.0);
                        for (what, why) in details {
                            bold_label(ui, what.to_string(), 16.0);
                            ui.add_space(2.0);
                            paragraph(ui, why, 15.5, palette::TEXT_PRIMARY);
                            ui.add_space(12.0);
                        }
                    });
                    ui.add_space(6.0);
                    let start = egui::Button::new(egui::RichText::new("Show me how").size(15.0).color(Color32::WHITE))
                        .fill(palette::ALIST_SELECTED)
                        .min_size(Vec2::new(0.0, 30.0));
                    if ui.add(start).clicked() {
                        player.start();
                        ui.ctx().request_repaint();
                    }
                    return;
                }
                let (rect, _) = ui.allocate_exact_size(STAGE, Sense::hover());
                let painter = ui.painter_at(rect);
                let (caption, step) = draw_stage(&painter, rect, tutorial, t);
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(format!("Step {} of {}", step.0, step.1))
                        .size(13.0)
                        .color(palette::TEXT_MUTED),
                );
                ui.add_space(2.0);
                paragraph(ui, caption, 18.0, palette::TEXT_PRIMARY);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let label = if player.playing { "Pause" } else { "Play" };
                    if ui.button(label).clicked() {
                        player.playing = !player.playing;
                    }
                    if ui.button("Restart").clicked() {
                        player.time = 0.0;
                        player.playing = true;
                    }
                    let mut shown = player.time.min(player.tutorial.duration());
                    let slider = ui.add_sized(
                        [STAGE.x - 340.0, 18.0],
                        egui::Slider::new(&mut shown, 0.0..=player.tutorial.duration())
                            .show_value(false),
                    );
                    if slider.changed() {
                        player.time = shown;
                    }
                    ui.add_space(8.0);
                    ui.label("Speed:");
                    ui.selectable_value(&mut player.half_speed, false, "Normal");
                    ui.selectable_value(&mut player.half_speed, true, "Half");
                });
                ui.label(
                    egui::RichText::new(
                        "This is an animation. It does not change your photos or settings.",
                    )
                    .size(12.5)
                    .color(palette::TEXT_MUTED),
                );
                ui.add_space(8.0);
                egui::CollapsingHeader::new(egui::RichText::new(heading).strong().size(16.0))
                    .default_open(true)
                    .show(ui, |ui| {
                        ui.set_max_width(STAGE.x);
                        ui.add_space(2.0);
                        tip_rows(ui, tips, 15.0, 6.0);
                    });
            });
        });
    close
}

/// Tips, one to a row: what, then why, with `gap` points between rows.
fn tip_rows(ui: &mut egui::Ui, tips: &[(&str, &str)], size: f32, gap: f32) {
    for (what, why) in tips {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            bold_label(ui, labelled(what), size);
            paragraph(ui, why, size, palette::TEXT_PRIMARY);
        });
        ui.add_space(gap);
    }
}

/// Text that wraps like a web page's: generous space between lines, in the window's width.
fn paragraph(ui: &mut egui::Ui, text: &str, size: f32, colour: Color32) {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: FontId::proportional(size),
            line_height: Some(size * 1.5),
            color: colour,
            ..Default::default()
        },
    );
    job.wrap.max_width = ui.available_width();
    ui.label(job);
}

/// Bold text. The app's font has no bold version, so it is drawn twice, slightly apart. Both
/// copies come from one laid-out text, so they cannot sit at different heights.
fn bold_label(ui: &mut egui::Ui, label: String, size: f32) {
    let colour = ui.visuals().strong_text_color();
    let galley = ui.painter().layout_no_wrap(label, FontId::proportional(size), colour);
    let (area, _) = ui.allocate_exact_size(galley.size() + Vec2::new(0.6, 0.0), Sense::hover());
    for shift in [0.0, 0.6] {
        ui.painter().galley(area.min + Vec2::new(shift, 0.0), galley.clone(), colour);
    }
}

/// A tip's label with a colon after it, unless it is already a question.
fn labelled(what: &str) -> String {
    if what.ends_with('?') { what.to_string() } else { format!("{what}:") }
}

/// Draws a picture made of simple shapes, so the tutorial needs no image files.
fn draw_photo(painter: &egui::Painter, rect: Rect, which: usize) {
    let (sky_top, sky_low, hill, sun) = match which % 3 {
        0 => (
            Color32::from_rgb(0x5B, 0x8F, 0xD0),
            Color32::from_rgb(0xF3, 0xC9, 0x8B),
            Color32::from_rgb(0x3E, 0x5C, 0x4A),
            Color32::from_rgb(0xFF, 0xE9, 0xA8),
        ),
        1 => (
            Color32::from_rgb(0x3C, 0x2F, 0x6B),
            Color32::from_rgb(0xE8, 0x86, 0x6A),
            Color32::from_rgb(0x2B, 0x2B, 0x3F),
            Color32::from_rgb(0xFF, 0xD2, 0x9A),
        ),
        _ => (
            Color32::from_rgb(0x2F, 0x7F, 0x8C),
            Color32::from_rgb(0xCB, 0xE7, 0xDA),
            Color32::from_rgb(0x5A, 0x6B, 0x3C),
            Color32::from_rgb(0xFF, 0xFF, 0xDD),
        ),
    };
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), sky_top);
    mesh.colored_vertex(rect.right_top(), sky_top);
    mesh.colored_vertex(rect.right_bottom(), sky_low);
    mesh.colored_vertex(rect.left_bottom(), sky_low);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
    painter.circle_filled(
        rect.left_top() + rect.size() * Vec2::new(0.2 + 0.12 * (which % 6) as f32, 0.45),
        rect.height() * 0.09,
        sun,
    );
    let base = rect.bottom();
    let h = rect.height();
    let w = rect.width();
    let ridge = vec![
        Pos2::new(rect.left(), base),
        Pos2::new(rect.left(), base - h * 0.22),
        Pos2::new(rect.left() + w * 0.30, base - h * 0.34),
        Pos2::new(rect.left() + w * 0.55, base - h * 0.20),
        Pos2::new(rect.left() + w * 0.80, base - h * 0.30),
        Pos2::new(rect.right(), base - h * 0.18),
        Pos2::new(rect.right(), base),
    ];
    painter.add(egui::Shape::Path(egui::epaint::PathShape::convex_polygon(
        ridge,
        hill,
        Stroke::NONE,
    )));
}

/// A button as the Photo Viewer paints it: a filled, rounded rectangle with white text.
/// Returns the width used.
fn mock_button(painter: &egui::Painter, left_center: Pos2, text: &str, fill: Color32, size: f32) -> f32 {
    let galley = painter.layout_no_wrap(text.to_string(), FontId::proportional(size), Color32::WHITE);
    let rect = Rect::from_min_size(
        Pos2::new(left_center.x, left_center.y - 11.0),
        Vec2::new(galley.size().x + 12.0, 22.0),
    );
    painter.rect_filled(rect, Rounding::same(4.0), fill);
    painter.galley(
        Pos2::new(rect.left() + 6.0, rect.center().y - galley.size().y / 2.0),
        galley,
        Color32::WHITE,
    );
    rect.width()
}

fn draw_viewer(painter: &egui::Painter, rect: Rect, scene: &Scene) {
    let grey_fill = Color32::from_rgb(0x3B, 0x3F, 0x46);
    painter.rect_filled(rect, Rounding::same(4.0), palette::VIEWER_CANVAS_BG);
    let at = |p: Pos2| rect.min + p.to_vec2();

    // Top bar: Back to Library, Prev, counter, Next, the file name, and the toggles on the right.
    let bar = Rect::from_min_size(rect.min, Vec2::new(STAGE.x, TOP_BAR_H));
    painter.rect_filled(bar, Rounding::ZERO, palette::VIEWER_BAR_BG);
    let y = rect.top() + TOP_BAR_H / 2.0;
    let mut x = rect.left() + 12.0;
    x += mock_button(&painter, Pos2::new(x, y), "< Back to Library", palette::ALIST_SELECTED, 12.5) + 10.0;
    let prev_fill = if scene.photo > 0 { grey_fill } else { Color32::from_rgb(0x2E, 0x31, 0x36) };
    x += mock_button(&painter, Pos2::new(x, y), "Prev", prev_fill, 12.0) + 8.0;
    let counter = painter.text(
        Pos2::new(x, y),
        Align2::LEFT_CENTER,
        format!("{} / 3", scene.photo + 1),
        FontId::proportional(12.5),
        Color32::from_rgb(0xD5, 0xD8, 0xDC),
    );
    // Next is centred on a fixed spot, so that arrows and the pointer land on it.
    let next_w = painter.layout_no_wrap("Next".to_string(), FontId::proportional(12.0), Color32::WHITE).size().x + 12.0;
    x = (at(NEXT_POS).x - next_w / 2.0).max(counter.right() + 4.0);
    let next_fill = if scene.photo < 2 { grey_fill } else { Color32::from_rgb(0x2E, 0x31, 0x36) };
    x += mock_button(&painter, Pos2::new(x, y), "Next", next_fill, 12.0) + 10.0;
    painter.text(
        Pos2::new(x, y),
        Align2::LEFT_CENTER,
        ["Alpine_Sunrise.jpg", "Lake_Dusk.jpg", "Autumn_Valley.jpg"][scene.photo % 3],
        FontId::proportional(13.0),
        Color32::WHITE,
    );
    let mut rx = rect.right() - 12.0;
    for (label, fill) in [
        ("Inspector", palette::ALIST_SELECTED),
        ("Filmstrip", palette::ALIST_SELECTED),
        ("Rot R", grey_fill),
        ("Rot L", grey_fill),
    ] {
        let galley = painter.layout_no_wrap(label.to_string(), FontId::proportional(12.0), Color32::WHITE);
        let w = galley.size().x + 12.0;
        rx -= w;
        mock_button(&painter, Pos2::new(rx, y), label, fill, 12.0);
        rx -= 8.0;
    }

    // The photo, sliding in from the right when it changes.
    let canvas = Rect::from_min_max(
        rect.min + Vec2::new(0.0, TOP_BAR_H),
        rect.max - Vec2::new(0.0, MARK_BAR_H + FILMSTRIP_H),
    );
    let fit = {
        let area = canvas.shrink(12.0);
        let h = area.height().min(area.width() / 1.5);
        Rect::from_center_size(area.center(), Vec2::new(h * 1.5, h))
    };
    let image_painter = painter.with_clip_rect(canvas);
    let eased = scene.slide * scene.slide * (3.0 - 2.0 * scene.slide);
    if scene.slide < 1.0 {
        draw_photo(&image_painter, fit.translate(Vec2::new(-canvas.width() * eased, 0.0)), scene.previous);
    }
    draw_photo(
        &image_painter,
        fit.translate(Vec2::new(canvas.width() * (1.0 - eased), 0.0)),
        scene.photo,
    );

    // Filmstrip.
    let strip = Rect::from_min_max(
        Pos2::new(rect.left(), rect.bottom() - MARK_BAR_H - FILMSTRIP_H),
        Pos2::new(rect.right(), rect.bottom() - MARK_BAR_H),
    );
    painter.rect_filled(strip, Rounding::ZERO, palette::FILMSTRIP_BG);
    for i in 0..3usize {
        let cell = Rect::from_min_size(
            strip.min + Vec2::new(12.0 + i as f32 * 100.0, 8.0),
            Vec2::new(90.0, 58.0),
        );
        draw_photo(&painter.with_clip_rect(cell), cell, i);
        if i == scene.photo {
            painter.rect_stroke(cell, Rounding::ZERO, Stroke::new(2.0_f32, palette::THUMB_SEL_OUTER));
        }
        draw_flag_chip(painter, cell.left_top() + Vec2::new(4.0, 4.0), scene.flags[i]);
        if scene.ratings[i] > 0 {
            painter.text(
                cell.left_bottom() + Vec2::new(4.0, -2.0),
                Align2::LEFT_BOTTOM,
                "★".repeat(scene.ratings[i] as usize),
                FontId::proportional(10.0),
                Color32::from_rgb(0xFF, 0xC8, 0x3D),
            );
        }
    }

    // Bottom bar: the stars, Pick / Reject / Unflag, and the Auto-advance check box.
    let marks = Rect::from_min_size(
        Pos2::new(rect.left(), rect.bottom() - MARK_BAR_H),
        Vec2::new(STAGE.x, MARK_BAR_H),
    );
    painter.rect_filled(marks, Rounding::ZERO, palette::VIEWER_BAR_BG);
    let muted = Color32::from_rgb(0xA8, 0xAD, 0xB5);
    let gold = Color32::from_rgb(0xF2, 0xB7, 0x2D);
    painter.text(
        Pos2::new(rect.left() + 12.0, marks.center().y),
        Align2::LEFT_CENTER,
        "Rating 1-5",
        FontId::proportional(12.0),
        muted,
    );
    let rating = scene.ratings[scene.photo];
    for n in 1..=5u8 {
        let colour = if n <= rating { gold } else { Color32::from_rgb(0x4A, 0x4E, 0x56) };
        crate::ui::photo_viewer::paint_star(&painter, at(star_pos(n)), 9.5, colour);
    }
    let clear = painter.text(
        Pos2::new(at(star_pos(5)).x + 22.0, marks.center().y),
        Align2::LEFT_CENTER,
        "Clear  0",
        FontId::proportional(11.5),
        muted,
    );
    let sep_x = clear.right() + 12.0;
    painter.line_segment(
        [Pos2::new(sep_x, marks.top() + 8.0), Pos2::new(sep_x, marks.bottom() - 8.0)],
        Stroke::new(1.0_f32, Color32::from_gray(0x50)),
    );
    let mut bx = sep_x + 10.0;
    let flag = scene.flags[scene.photo];
    for label in ["Pick  P", "Reject  X", "Unflag  U"] {
        let fill = match (label, flag) {
            ("Pick  P", Flag::Picked) => PICK_GREEN,
            ("Reject  X", Flag::Rejected) => REJECT_RED,
            _ => grey_fill,
        };
        bx += mock_button(&painter, Pos2::new(bx, marks.center().y), label, fill, 12.0) + 8.0;
    }
    let box_rect = Rect::from_center_size(at(AUTO_POS), Vec2::splat(15.0));
    painter.rect(
        box_rect,
        Rounding::same(2.0),
        if scene.auto_advance { palette::ALIST_SELECTED } else { Color32::from_gray(0x2A) },
        Stroke::new(1.0_f32, Color32::from_gray(0x90)),
    );
    if scene.auto_advance {
        // Drawn as lines: the app's font has no tick.
        let c = box_rect.center();
        let tick = Stroke::new(2.0_f32, Color32::WHITE);
        painter.line_segment([c + Vec2::new(-4.0, 0.0), c + Vec2::new(-1.0, 3.5)], tick);
        painter.line_segment([c + Vec2::new(-1.0, 3.5), c + Vec2::new(4.5, -3.5)], tick);
    }
    painter.text(
        box_rect.right_center() + Vec2::new(8.0, 0.0),
        Align2::LEFT_CENTER,
        "Auto-advance",
        FontId::proportional(12.0),
        Color32::WHITE,
    );

}

const PICK_GREEN: Color32 = Color32::from_rgb(0x2E, 0x8B, 0x57);
const REJECT_RED: Color32 = Color32::from_rgb(0xB0, 0x3A, 0x33);

/// The green P or red X that the Library puts in a thumbnail's top-left corner.
fn draw_flag_chip(painter: &egui::Painter, at: Pos2, flag: Flag) {
    let (letter, colour) = match flag {
        Flag::None => return,
        Flag::Picked => ("P", PICK_GREEN),
        Flag::Rejected => ("X", REJECT_RED),
    };
    let chip = Rect::from_min_size(at, Vec2::splat(15.0));
    painter.rect_filled(chip, Rounding::same(3.0), colour);
    painter.text(chip.center(), Align2::CENTER_CENTER, letter, FontId::proportional(10.0), Color32::WHITE);
}

/// The pointer, with a ripple when it clicks.
fn draw_cursor(painter: &egui::Painter, rect: Rect, cursor: Pos2, click_age: Option<f32>) {
    let tip = rect.min + cursor.to_vec2();
    if let Some(age) = click_age {
        let k = age / RIPPLE_SECS;
        painter.circle_stroke(
            tip,
            6.0 + 20.0 * k,
            Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(0xFF, 0xB0, 0x20, (255.0 * (1.0 - k)) as u8)),
        );
    }
    let arrow = vec![
        tip,
        tip + Vec2::new(0.0, 19.0),
        tip + Vec2::new(5.0, 14.5),
        tip + Vec2::new(12.0, 14.5),
    ];
    painter.add(egui::Shape::Path(egui::epaint::PathShape::convex_polygon(
        arrow,
        Color32::WHITE,
        Stroke::new(1.2_f32, Color32::BLACK),
    )));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tips_come_first_and_the_animation_waits_to_be_asked() {
        let mut player = TutorialPlayer::new(Tutorial::RatePhotos);
        assert!(player.intro && !player.playing);
        player.start();
        assert!(!player.intro && player.playing);
        assert_eq!(player.time, 0.0);
    }

    #[test]
    fn the_first_screen_explains_the_same_points_as_the_tips() {
        for tutorial in Tutorial::ALL {
            let short: Vec<_> = tutorial.tips().1.iter().map(|t| t.0).collect();
            let full: Vec<_> = tutorial.intro().1.iter().map(|t| t.0).collect();
            assert_eq!(short, full, "{tutorial:?}");
        }
        assert_eq!(labelled("1 star"), "1 star:");
        assert_eq!(labelled("Finished?"), "Finished?");
    }

    #[test]
    fn arrows_and_clicks_land_on_the_buttons_as_drawn() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, STAGE);
        // Fonts are only ready from the second frame.
        let mut output = Default::default();
        for _ in 0..2 {
            let input = egui::RawInput { screen_rect: Some(rect), ..Default::default() };
            output = ctx.run(input, |ctx| {
                let painter = ctx.layer_painter(egui::LayerId::background());
                draw_viewer(&painter, rect, &rate_scene(0.0));
            });
        }
        let drawn = |label: &str| -> Rect {
            let shapes: &Vec<egui::epaint::ClippedShape> = &output.shapes;
            shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(text) if text.galley.text().starts_with(label) => {
                        Some(text.visual_bounding_rect())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{label} is not drawn"))
        };
        for (label, target) in flags::button_targets() {
            // The button is a little larger than its text.
            let mut button = drawn(label).expand2(Vec2::new(6.0, 5.0));
            if label == "Auto-advance" {
                button.min.x -= 22.0; // its checkbox, left of the words
            }
            assert!(button.contains(target), "{label}: {target:?} is outside {button:?}");
        }
    }

    #[test]
    fn rating_then_auto_advance_then_the_next_photo() {
        let start = rate_scene(0.0);
        assert_eq!(start.ratings, [0, 0, 0]);
        assert!(!start.auto_advance);
        assert_eq!(start.photo, 0);

        // Rating before Auto advance is on stays on the same photo.
        let rated = rate_scene(CLICK_RATE4 + 0.5);
        assert_eq!(rated.ratings[0], 4);
        assert_eq!(rated.photo, 0);

        let on = rate_scene(CLICK_AUTO + 0.5);
        assert!(on.auto_advance);
        assert_eq!(on.photo, 0);

        // With it on, the next rating moves to the next photo.
        let moved = rate_scene(CLICK_RATE5 + 1.0);
        assert_eq!(moved.ratings[0], 5);
        assert_eq!(moved.photo, 1);

        let end = rate_scene(RATE_DURATION);
        assert_eq!(end.ratings, [5, 3, 0]);
        assert_eq!(end.photo, 2);
    }

    #[test]
    fn the_cursor_reaches_each_target_when_it_clicks() {
        for (t, target) in [
            (CLICK_RATE4, star_pos(4)),
            (CLICK_AUTO, AUTO_POS),
            (CLICK_RATE5, star_pos(5)),
            (CLICK_RATE3, star_pos(3)),
        ] {
            let at = cursor_at(t);
            assert!((at - target).length() < 1.0, "at {t}s the cursor is {at:?}, not {target:?}");
        }
    }

    #[test]
    fn notes_take_turns_and_stay_on_the_stage() {
        let notes = callouts();
        for pair in notes.windows(2) {
            assert!(pair[0].to <= pair[1].from, "'{}' overlaps '{}'", pair[0].text, pair[1].text);
        }
        for n in &notes {
            for p in [n.target, n.note] {
                assert!(p.x >= 0.0 && p.x <= STAGE.x && p.y >= 0.0 && p.y <= STAGE.y, "{}", n.text);
            }
        }
        assert!(callout_at(RATE_DURATION).is_some(), "the last note stays on the finished scene");
    }

    #[test]
    fn newer_scenes_keep_their_notes_apart_and_their_pointer_on_the_stage() {
        for (tutorial, steps) in [(Tutorial::OpenPhoto, 5), (Tutorial::ChooseKeepers, 7), (Tutorial::ExportCopies, 5),
            (Tutorial::AddRawFiles, 6), (Tutorial::ReviewRawPairs, 8)] {
            let ctx = egui::Context::default();
            let rect = Rect::from_min_size(Pos2::ZERO, STAGE);
            // Fonts are only ready from the second frame, and every moment must draw.
            let mut seen = 0;
            for i in 0..=(tutorial.duration() * 4.0) as usize + 1 {
                let input = egui::RawInput { screen_rect: Some(rect), ..Default::default() };
                let _ = ctx.run(input, |ctx| {
                    if i > 0 {
                        let painter = ctx.layer_painter(egui::LayerId::background());
                        let (_, step) = draw_stage(&painter, rect, tutorial, (i - 1) as f32 / 4.0);
                        seen = seen.max(step.0);
                    }
                });
            }
            assert_eq!(seen, steps, "{tutorial:?}");
        }
    }

    #[test]
    fn click_ripples_last_a_moment() {
        assert!(rate_scene(CLICK_AUTO + 0.1).click_age.is_some());
        assert!(rate_scene(CLICK_AUTO + 1.0).click_age.is_none());
    }
}
