//! The fullscreen slideshow: photos fill the screen one after another, moving on by themselves
//! every few seconds. `Space` pauses, `Left` and `Right` move, `Esc` ends it.

use crate::disk_cache::ImageTier;
use crate::image_loader::{ImageCache, LoadPriority, TextureLookup};
use crate::model::PhotoItem;
use egui::{Align2, Color32, Pos2, Rect, Rounding, Vec2};
use std::time::{Duration, Instant};

/// Seconds a photo stays up, as chosen in the controls.
pub const INTERVALS: [u32; 4] = [3, 5, 8, 10];
pub const DEFAULT_SECONDS: u32 = 5;
/// The controls and the hint show this long after the last mouse move, and when it starts.
const CONTROLS_SECS: f32 = 3.0;
/// A photo is never drawn larger than this many times its preview size.
const MAX_SCALE: f32 = 2.0;

pub struct SlideshowState {
    /// The photos to show, in order.
    pub keys: Vec<String>,
    pub index: usize,
    pub playing: bool,
    pub seconds: u32,
    pub looping: bool,
    /// When the current photo finished loading; the timer runs from then.
    ready_at: Option<Instant>,
    started: Instant,
    last_pointer: Option<Pos2>,
    last_moved: Instant,
    /// The last photo was reached with looping off.
    finished: bool,
}

/// The photos for a slideshow starting at `start`, and where in the list to begin. Photos marked
/// Rejected are left out, unless that would leave nothing.
pub fn plan(photos: &[(String, bool)], start: Option<&str>) -> (Vec<String>, usize) {
    let mut keys: Vec<String> = photos.iter().filter(|(_, rejected)| !rejected).map(|(k, _)| k.clone()).collect();
    if keys.is_empty() {
        keys = photos.iter().map(|(k, _)| k.clone()).collect();
    }
    let index = start.and_then(|s| keys.iter().position(|k| k == s)).unwrap_or(0);
    (keys, index)
}

impl SlideshowState {
    pub fn new(keys: Vec<String>, index: usize, seconds: u32, looping: bool) -> Self {
        let now = Instant::now();
        SlideshowState {
            index: index.min(keys.len().saturating_sub(1)),
            keys,
            playing: true,
            seconds,
            looping,
            ready_at: None,
            started: now,
            last_pointer: None,
            last_moved: now,
            finished: false,
        }
    }

    pub fn current_key(&self) -> Option<&str> {
        self.keys.get(self.index).map(String::as_str)
    }

    pub fn next_key(&self) -> Option<&str> {
        let next = if self.index + 1 < self.keys.len() { self.index + 1 } else { 0 };
        self.keys.get(next).map(String::as_str)
    }

    fn show_photo(&mut self, index: usize) {
        self.index = index;
        self.ready_at = None;
        self.finished = false;
    }

    /// Moves to the next photo. At the end it starts again if looping, and otherwise stops there.
    pub fn next(&mut self) {
        if self.index + 1 < self.keys.len() {
            self.show_photo(self.index + 1);
        } else if self.looping && self.keys.len() > 1 {
            self.show_photo(0);
        } else {
            self.playing = false;
            self.finished = true;
        }
    }

    /// Moves to the previous photo, wrapping to the last when looping.
    pub fn prev(&mut self) {
        if self.index > 0 {
            self.show_photo(self.index - 1);
        } else if self.looping && self.keys.len() > 1 {
            self.show_photo(self.keys.len() - 1);
        }
    }

    pub fn toggle_play(&mut self) {
        if self.finished {
            // Play again from the start.
            self.show_photo(0);
            self.playing = true;
        } else {
            self.playing = !self.playing;
            self.ready_at = self.ready_at.map(|_| Instant::now());
        }
    }

    /// Time left on the current photo, while playing and loaded.
    fn time_left(&self, now: Instant) -> Option<Duration> {
        if !self.playing {
            return None;
        }
        let shown = self.ready_at?;
        Some(Duration::from_secs(self.seconds as u64).saturating_sub(now.saturating_duration_since(shown)))
    }

    /// Whether it is time to move on.
    pub fn due(&self, now: Instant) -> bool {
        self.time_left(now).is_some_and(|left| left.is_zero())
    }
}

/// What the viewer asked for with the controls.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Keep,
    Close,
}

/// Draws the slideshow over the whole window and handles its keys. `current` and `next` are the
/// photos at the current and following places, with each one's saved rotation.
pub fn show(
    ctx: &egui::Context,
    state: &mut SlideshowState,
    current: Option<(&PhotoItem, u8)>,
    next: Option<(&PhotoItem, u8)>,
    cache: &mut ImageCache,
) -> Outcome {
    let now = Instant::now();
    let mut outcome = Outcome::Keep;

    // Keys.
    let (escape, space, left, right) = ctx.input(|i| {
        (
            i.key_pressed(egui::Key::Escape),
            i.key_pressed(egui::Key::Space),
            i.key_pressed(egui::Key::ArrowLeft),
            i.key_pressed(egui::Key::ArrowRight),
        )
    });
    if escape {
        return Outcome::Close;
    }
    if space {
        state.toggle_play();
    }
    if left {
        state.prev();
    }
    if right {
        state.next();
    }
    if state.due(now) {
        state.next();
    }

    // The pointer showing again brings the controls back.
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    if pointer != state.last_pointer {
        if state.last_pointer.is_some() {
            state.last_moved = now;
        }
        state.last_pointer = pointer;
    }
    let controls_visible = !state.playing
        || now.saturating_duration_since(state.started).as_secs_f32() < CONTROLS_SECS + 1.0
        || now.saturating_duration_since(state.last_moved).as_secs_f32() < CONTROLS_SECS;

    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("slideshow"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let painter = ui.painter().clone();
            painter.rect_filled(screen, Rounding::ZERO, Color32::BLACK);
            // Take the clicks, so nothing underneath is touched.
            let backdrop = ui.allocate_rect(screen, egui::Sense::click());
            if backdrop.double_clicked() {
                outcome = Outcome::Close;
            }

            match current {
                Some((photo, rotation)) => {
                    match cache.request_photo(photo, ImageTier::Preview, rotation, LoadPriority::Visible) {
                        TextureLookup::Ready(tex) => {
                            let size = tex.size_vec2();
                            let scale = (screen.width() / size.x.max(1.0))
                                .min(screen.height() / size.y.max(1.0))
                                .min(MAX_SCALE);
                            let area = Rect::from_center_size(screen.center(), size * scale);
                            painter.image(
                                tex.id(),
                                area,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                            if state.ready_at.is_none() {
                                state.ready_at = Some(now);
                            }
                        }
                        TextureLookup::Loading => {
                            let tex = cache.peek_cached_texture(photo, ImageTier::Thumbnail, rotation);
                            if let Some(tex) = tex {
                                let size = tex.size_vec2();
                                let scale = (screen.width() / size.x.max(1.0)).min(screen.height() / size.y.max(1.0));
                                let area = Rect::from_center_size(screen.center(), size * scale);
                                painter.image(
                                    tex.id(),
                                    area,
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    Color32::from_white_alpha(200),
                                );
                            }
                            painter.text(
                                screen.center_bottom() - Vec2::new(0.0, 90.0),
                                Align2::CENTER_CENTER,
                                "Loading...",
                                egui::FontId::proportional(14.0),
                                Color32::from_gray(0xA0),
                            );
                            ctx.request_repaint_after(Duration::from_millis(60));
                        }
                        TextureLookup::Failed(reason) => {
                            painter.text(
                                screen.center(),
                                Align2::CENTER_CENTER,
                                crate::disk_cache::failure_label(reason),
                                egui::FontId::proportional(18.0),
                                Color32::from_gray(0xC0),
                            );
                            // Skip over it after the usual time.
                            if state.ready_at.is_none() {
                                state.ready_at = Some(now);
                            }
                        }
                    }
                    if let Some((next_photo, _)) = next {
                        cache.prefetch_photo(next_photo, ImageTier::Preview, LoadPriority::Nearby);
                    }
                }
                None => {
                    painter.text(
                        screen.center(),
                        Align2::CENTER_CENTER,
                        "There are no photos to show.",
                        egui::FontId::proportional(18.0),
                        Color32::from_gray(0xC0),
                    );
                }
            }

            if state.finished {
                painter.text(
                    screen.center_bottom() - Vec2::new(0.0, 110.0),
                    Align2::CENTER_CENTER,
                    "That was the last photo. Press Esc to finish, or Space to play again.",
                    egui::FontId::proportional(15.0),
                    Color32::WHITE,
                );
            }

            if controls_visible {
                let name = current.map(|(p, _)| p.filename.as_str()).unwrap_or("");
                painter.text(
                    screen.left_top() + Vec2::new(20.0, 18.0),
                    Align2::LEFT_TOP,
                    format!("{} / {}   {}", state.index + 1, state.keys.len(), name),
                    egui::FontId::proportional(14.0),
                    Color32::from_gray(0xE0),
                );
                if controls(ui, ctx, state) {
                    outcome = Outcome::Close;
                }
            } else {
                ctx.set_cursor_icon(egui::CursorIcon::None);
            }
        });

    // Wake up for the next photo, and for the controls to fade.
    if let Some(left) = state.time_left(now) {
        ctx.request_repaint_after(left.min(Duration::from_millis(500)));
    }
    if state.playing {
        ctx.request_repaint_after(Duration::from_millis(500));
    }
    outcome
}

/// The row of buttons along the bottom. Returns `true` when Exit was clicked.
fn controls(ui: &mut egui::Ui, ctx: &egui::Context, state: &mut SlideshowState) -> bool {
    let mut exit = false;
    let screen = ctx.screen_rect();
    let panel = Rect::from_center_size(
        Pos2::new(screen.center().x, screen.bottom() - 64.0),
        Vec2::new(560.0, 56.0),
    );
    ui.painter().rect_filled(panel, Rounding::same(10.0), Color32::from_black_alpha(190));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(panel.shrink2(Vec2::new(14.0, 8.0))), |ui| {
        ui.vertical_centered(|ui| {
            ui.horizontal(|ui| {
                if ui.button("Prev").on_hover_text("Previous photo (Left Arrow)").clicked() {
                    state.prev();
                }
                let play = if state.playing { "Pause" } else { "Play" };
                if ui.button(play).on_hover_text("Pause or play (Space)").clicked() {
                    state.toggle_play();
                }
                if ui.button("Next").on_hover_text("Next photo (Right Arrow)").clicked() {
                    state.next();
                }
                ui.separator();
                for secs in INTERVALS {
                    if ui
                        .selectable_label(state.seconds == secs, egui::RichText::new(format!("{secs} s")).color(Color32::WHITE))
                        .on_hover_text("Seconds each photo stays on the screen")
                        .clicked()
                    {
                        state.seconds = secs;
                        state.ready_at = state.ready_at.map(|_| Instant::now());
                    }
                }
                ui.separator();
                ui.checkbox(&mut state.looping, egui::RichText::new("Loop").color(Color32::WHITE));
                ui.separator();
                if ui.button("Exit").on_hover_text("End the slideshow (Esc)").clicked() {
                    exit = true;
                }
            });
            ui.label(
                egui::RichText::new("Space: pause or play     Left and Right: previous and next     Esc: exit")
                    .size(11.0)
                    .color(Color32::from_gray(0xB0)),
            );
        });
    });
    exit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("p{i}")).collect()
    }

    #[test]
    fn the_default_is_five_seconds_and_is_one_of_the_choices() {
        assert_eq!(DEFAULT_SECONDS, 5);
        assert!(INTERVALS.contains(&DEFAULT_SECONDS));
    }

    #[test]
    fn rejected_photos_are_skipped_unless_nothing_else_is_left() {
        let list = vec![("a".to_string(), false), ("b".to_string(), true), ("c".to_string(), false)];
        assert_eq!(plan(&list, Some("c")), (vec!["a".to_string(), "c".to_string()], 1));
        assert_eq!(plan(&list, Some("b")).1, 0, "a rejected start falls back to the first");
        let all_rejected = vec![("x".to_string(), true), ("y".to_string(), true)];
        assert_eq!(plan(&all_rejected, None).0.len(), 2);
    }

    #[test]
    fn moving_on_stops_at_the_end_unless_looping() {
        let mut s = SlideshowState::new(keys(3), 1, DEFAULT_SECONDS, false);
        s.next();
        assert_eq!(s.index, 2);
        s.next();
        assert!(!s.playing && s.finished, "the last photo stays up");
        assert_eq!(s.index, 2);
        // Space after the end plays again from the first photo.
        s.toggle_play();
        assert!(s.playing && !s.finished && s.index == 0);

        let mut looped = SlideshowState::new(keys(3), 2, DEFAULT_SECONDS, true);
        looped.next();
        assert_eq!(looped.index, 0);
        looped.prev();
        assert_eq!(looped.index, 2);

        let mut plain = SlideshowState::new(keys(3), 0, DEFAULT_SECONDS, false);
        plain.prev();
        assert_eq!(plain.index, 0, "no wrapping when not looping");
    }

    #[test]
    fn the_timer_starts_when_a_photo_is_ready_and_only_runs_while_playing() {
        let mut s = SlideshowState::new(keys(2), 0, 5, true);
        let start = Instant::now();
        assert!(!s.due(start + Duration::from_secs(60)), "waits for the photo to load");
        s.ready_at = Some(start);
        assert!(!s.due(start + Duration::from_secs(4)));
        assert!(s.due(start + Duration::from_secs(5)));
        s.playing = false;
        assert!(!s.due(start + Duration::from_secs(60)), "a paused slideshow stays put");
        // Moving on makes the next photo wait to load again.
        s.playing = true;
        s.next();
        assert!(!s.due(start + Duration::from_secs(60)));
    }

    #[test]
    fn the_next_photo_wraps_for_preloading() {
        let s = SlideshowState::new(keys(3), 2, 5, true);
        assert_eq!(s.current_key(), Some("p2"));
        assert_eq!(s.next_key(), Some("p0"));
    }
}
