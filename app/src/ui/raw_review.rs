//! Review RAW/JPEG Pairs: steps through a folder's pairs, the JPEG beside the RAW, to remove RAWs
//! that aren't needed. Only a RAW can be deleted here. The marks belong to this review: they never
//! set or read the Reject flag, and they go when the window closes.
//!
//! The RAW is always developed from its sensor data, whatever RAW Settings says, because the
//! camera's embedded picture would look just like the JPEG.

use crate::disk_cache::{DevelopedRaw, DiskCache, ImageTier};
use crate::image_loader::{ImageCache, LoadPriority};
use crate::model::{folder_keys_equal, format_bytes, PhotoItem, PhotoSource};
use crate::platform;
use crate::tags::PhotoFlag;
use crate::theme::palette;
use crate::ui::compare::{self, CompareEntry, CompareState, OwnPicture};
use egui::{Color32, Key, RichText, TextureHandle, Vec2};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::{mpsc, Arc, Condvar, Mutex};

pub const TITLE: &str = "Review RAW/JPEG Pairs";
pub const TITLE_SELECTED: &str = "Review RAW/JPEG Pairs: Selected Photos";
pub const SELECTED_HINT: &str = "Compare each RAW with its JPEG and delete the RAWs you don't need. Only the pairs among the selected photos.";
pub const NONE_SELECTED: &str = "There are no RAW/JPEG pairs among the selected photos. Selecting either file of a pair is enough.";
const NOTE: &str = "The JPEG always stays. Left and Right change pairs. X marks the RAW, and Delete \
deletes it now. Scroll to zoom, and drag to look around.";
const RED: Color32 = Color32::from_rgb(0xB8, 0x3D, 0x35);
/// Width of the arrow buttons beside the pictures.
const ARROW: f32 = 36.0;
/// Height of the row with the count and the button for the marked RAWs.
const BOTTOM_ROW: f32 = 60.0;

type Details = (Option<(u32, u32)>, Option<String>);

struct Pair {
    jpeg: PhotoItem,
    raw: PhotoItem,
    marked: bool,
    /// On its way to the Trash, so no longer shown.
    leaving: bool,
    jpeg_details: Details,
    raw_details: Details,
    preview: Option<TextureHandle>,
    /// The RAW at full size, once zoomed in.
    full: Option<TextureHandle>,
    failure: Option<String>,
    /// PicCraft can't develop this RAW, so its embedded camera picture is shown.
    camera_picture: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Question {
    DeleteThis,
    DeleteMarked,
    CloseWithMarks,
}

pub enum ReviewAction {
    /// Move the RAWs with these keys to the Trash.
    Delete(Vec<String>),
    /// Close, after deleting the RAWs with these keys, if any.
    Close(Vec<String>),
}

pub struct RawReview {
    folder: String,
    title: &'static str,
    pairs: Vec<Pair>,
    current: usize,
    compare: CompareState,
    question: Option<Question>,
    message: String,
    deleted: usize,
    deleted_bytes: u64,
    loader: Loader,
}

fn count_raws(n: usize) -> String {
    format!("{n} RAW{}", if n == 1 { "" } else { "s" })
}

/// Whether the JPEG is really there. A RAW is never deleted without it.
fn jpeg_is_safe(photo: &PhotoItem) -> bool {
    let PhotoSource::Disk(path) = &photo.source;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() > 0)
}

impl RawReview {
    /// `pairs` holds each RAW with its JPEG.
    pub fn open(folder: &str, title: &'static str, pairs: Vec<(PhotoItem, PhotoItem)>, disk: Arc<DiskCache>, ctx: &egui::Context) -> Self {
        let mut pairs: Vec<Pair> = pairs
            .into_iter()
            .map(|(raw, jpeg)| Pair {
                jpeg,
                raw,
                marked: false,
                leaving: false,
                jpeg_details: (None, None),
                raw_details: (None, None),
                preview: None,
                full: None,
                failure: None,
                camera_picture: false,
            })
            .collect();
        pairs.sort_by_cached_key(|p| (p.jpeg.folder_key.to_lowercase(), p.jpeg.filename.to_lowercase()));
        Self {
            folder: folder.to_owned(),
            title,
            pairs,
            current: 0,
            compare: CompareState::for_review(),
            question: None,
            message: String::new(),
            deleted: 0,
            deleted_bytes: 0,
            loader: Loader::new(disk, ctx.clone()),
        }
    }

    /// The JPEG and RAW on screen.
    pub fn shown(&self) -> Option<(&PhotoItem, &PhotoItem)> {
        self.pairs.get(self.current).filter(|p| !p.leaving).map(|p| (&p.jpeg, &p.raw))
    }

    fn marked(&self) -> (usize, u64) {
        self.pairs
            .iter()
            .filter(|p| p.marked && !p.leaving)
            .fold((0, 0), |(n, bytes), p| (n + 1, bytes + p.raw.file_size))
    }

    /// The nearest pair still to be shown after (or before) the current one.
    fn neighbour(&self, forward: bool) -> Option<usize> {
        let stays = |i: &usize| !self.pairs[*i].leaving;
        if forward {
            (self.current + 1..self.pairs.len()).find(stays)
        } else {
            (0..self.current.min(self.pairs.len())).rev().find(stays)
        }
    }

    fn go(&mut self, forward: bool) -> bool {
        let Some(next) = self.neighbour(forward) else { return false };
        self.current = next;
        self.compare.fit();
        true
    }

    /// For the release screenshot: marks two RAWs and shows the second.
    pub fn mark_for_demo(&mut self) {
        self.toggle_mark();
        self.toggle_mark();
        self.go(false);
    }

    fn toggle_mark(&mut self) {
        let Some(pair) = self.pairs.get_mut(self.current).filter(|p| !p.leaving) else { return };
        pair.marked = !pair.marked;
        self.message.clear();
        if pair.marked && !self.go(true) {
            self.message = "That was the last pair.".into();
        }
    }

    /// Takes the chosen RAWs out of the review and returns their keys, for the Trash. A RAW whose
    /// JPEG is missing or empty stays.
    fn send_away(&mut self, chosen: impl Fn(usize, &Pair) -> bool) -> Vec<String> {
        self.message.clear();
        let mut keys = Vec::new();
        let mut kept = 0;
        for (i, pair) in self.pairs.iter_mut().enumerate() {
            if pair.leaving || !chosen(i, pair) {
                continue;
            }
            pair.marked = false;
            if jpeg_is_safe(&pair.jpeg) {
                pair.leaving = true;
                keys.push(pair.raw.key.clone());
            } else {
                kept += 1;
            }
        }
        if kept > 0 {
            self.message = format!("{} kept, because the JPEG is missing or empty.", count_raws(kept));
        }
        if self.pairs.get(self.current).is_some_and(|p| p.leaving) && !self.go(true) {
            self.go(false);
        }
        keys
    }

    /// Follows the library: drops pairs that lost a file, and brings back a RAW that could not be
    /// deleted. `idle` means that no delete is running or waiting.
    pub fn sync(&mut self, exists: impl Fn(&str) -> bool, idle: bool) {
        let shown = self.pairs.get(self.current).map(|p| p.raw.key.clone());
        let mut before = 0;
        let mut i = 0;
        let (mut deleted, mut bytes) = (0, 0);
        let current = self.current;
        self.pairs.retain(|p| {
            let raw_exists = exists(&p.raw.key);
            let keep = raw_exists && exists(&p.jpeg.key);
            if keep && i < current {
                before += 1;
            }
            if p.leaving && !raw_exists {
                deleted += 1;
                bytes += p.raw.file_size;
            }
            i += 1;
            keep
        });
        self.deleted += deleted;
        self.deleted_bytes += bytes;
        if idle {
            let mut failed = 0;
            for p in self.pairs.iter_mut().filter(|p| p.leaving) {
                p.leaving = false;
                failed += 1;
            }
            if failed > 0 {
                self.message = format!("{} could not be deleted.", count_raws(failed));
            }
        }
        self.current = shown
            .and_then(|key| self.pairs.iter().position(|p| p.raw.key == key))
            .unwrap_or(before)
            .min(self.pairs.len().saturating_sub(1));
        if self.pairs.get(self.current).is_some_and(|p| p.leaving) && !self.go(true) {
            self.go(false);
        }
    }

    /// Takes in finished pictures, asks for the ones needed next and lets go of the others.
    fn load_pictures(&mut self, ctx: &egui::Context, cache: &mut ImageCache) {
        for done in self.loader.finished() {
            let Some(pair) = self.pairs.iter_mut().find(|p| p.raw.key == done.key) else { continue };
            if let Some((jpeg, raw)) = done.details {
                pair.jpeg_details = jpeg;
                pair.raw_details = raw;
            }
            match done.picture {
                Ok(picture) => {
                    pair.camera_picture = picture.camera_picture;
                    pair.raw_details.0 = Some(picture.dims);
                    let texture = ctx.load_texture(
                        format!("raw-review-{}", done.key), picture.image, egui::TextureOptions::LINEAR);
                    if done.full { pair.full = Some(texture) } else { pair.preview = Some(texture) }
                }
                Err(reason) => pair.failure = Some(reason),
            }
        }

        let zoomed = self.compare.zoom > 1.001;
        let next = self.neighbour(true);
        let after = next.and_then(|n| (n + 1..self.pairs.len()).find(|&i| !self.pairs[i].leaving));
        let near: Vec<usize> = [Some(self.current), next, after, self.neighbour(false)]
            .into_iter().flatten().filter(|&i| i < self.pairs.len()).collect();
        for (i, pair) in self.pairs.iter_mut().enumerate() {
            if !near.contains(&i) { pair.preview = None; }
            if i != self.current || !zoomed { pair.full = None; }
        }
        let edge = cache.preview_max_edge();
        let mut jobs = Vec::new();
        for &i in &near {
            let pair = &self.pairs[i];
            if pair.leaving || pair.failure.is_some() { continue; }
            let job = |full| Job {
                raw: pair.raw.clone(),
                jpeg: pair.jpeg.clone(),
                edge: if full { 0 } else { edge },
            };
            if pair.preview.is_none() { jobs.push(job(false)); }
            if i == self.current && zoomed && pair.full.is_none() { jobs.push(job(true)); }
            if i != self.current {
                let _ = cache.request_photo(&pair.jpeg, ImageTier::Preview, 0, LoadPriority::Nearby);
            }
        }
        self.loader.want(jobs);
    }

    /// Puts the pair on screen into the comparison.
    fn fill_comparison(&mut self) {
        self.compare.entries.clear();
        self.compare.own_pictures.clear();
        self.compare.marked = None;
        let zoomed = self.compare.zoom > 1.001;
        let Some(pair) = self.pairs.get(self.current).filter(|p| !p.leaving) else { return };
        for (photo, (dims, taken)) in [(&pair.jpeg, &pair.jpeg_details), (&pair.raw, &pair.raw_details)] {
            self.compare.entries.push(CompareEntry {
                photo: photo.clone(),
                dims: *dims,
                taken: taken.clone(),
                subfolder: (!folder_keys_equal(&photo.folder_key, &self.folder)).then(|| photo.folder_name.clone()),
                raw: None,
            });
        }
        let texture = pair.full.clone().or_else(|| pair.preview.clone());
        let loading = pair.failure.is_none()
            && (texture.is_none() || (zoomed && pair.full.is_none()));
        self.compare.own_pictures = HashMap::from([(
            pair.raw.key.clone(),
            OwnPicture { texture, loading, failure: pair.failure.clone() },
        )]);
        self.compare.marked = pair.marked.then(|| pair.raw.key.clone());
    }

    /// `None` when nothing needs an answer. Otherwise the keys to delete.
    fn ask_or_delete(&mut self, confirm: bool) -> Option<ReviewAction> {
        self.shown()?;
        if confirm {
            self.question = Some(Question::DeleteThis);
            return None;
        }
        let current = self.current;
        Some(ReviewAction::Delete(self.send_away(|i, _| i == current)))
    }

    fn close(&mut self) -> Option<ReviewAction> {
        if self.marked().0 > 0 {
            self.question = Some(Question::CloseWithMarks);
            return None;
        }
        Some(ReviewAction::Close(Vec::new()))
    }

    fn handle_keys(&mut self, ctx: &egui::Context, confirm: bool) -> Option<ReviewAction> {
        if ctx.wants_keyboard_input() {
            return None;
        }
        let pressed = |k: Key| ctx.input(|i| !i.modifiers.command && !i.modifiers.alt && i.key_pressed(k));
        if self.question.is_some() {
            if pressed(Key::Escape) { self.question = None; }
            return None;
        }
        self.compare.zoom_keys(ctx);
        if pressed(Key::Escape) {
            return self.close();
        }
        if pressed(Key::ArrowRight) {
            self.message.clear();
            self.go(true);
        } else if pressed(Key::ArrowLeft) {
            self.message.clear();
            self.go(false);
        } else if pressed(Key::X) {
            self.toggle_mark();
        } else if pressed(Key::Delete) || ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Backspace)) {
            return self.ask_or_delete(confirm);
        }
        None
    }
}

/// Draws the window. `confirm` is Confirm Before Delete. `marks` gives a photo's stars and flag,
/// which are only shown.
pub fn show(
    ctx: &egui::Context,
    state: &mut RawReview,
    cache: &mut ImageCache,
    confirm: bool,
    marks: impl Fn(&PhotoItem) -> (u8, PhotoFlag),
) -> Option<ReviewAction> {
    let mut action = state.handle_keys(ctx, confirm);
    state.load_pictures(ctx, cache);
    state.fill_comparison();
    let screen = compare::available_space(ctx);
    let edge = compare::edge_for(screen - Vec2::new(2.0 * ARROW + 16.0, BOTTOM_ROW), 2, 1);
    let cell = edge + compare::CELL_PAD;
    let width = 2.0 * (cell + ARROW) + 3.0 * compare::GAP;
    state.compare.edge = edge;

    egui::Window::new(TITLE)
        .title_bar(false)
        .frame(crate::theme::window_frame(&ctx.style()))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            // Nothing behind a question reacts until it is answered.
            if state.question.is_some() { ui.disable(); }
            ui.set_width(width + 2.0 * compare::BODY_MARGIN);
            if crate::theme::window_title_bar(ui, state.title) {
                action = state.close();
            }
            crate::theme::window_body(ui, |ui| {
                if state.shown().is_none() {
                    finished_note(ui, state);
                    ui.add_space(8.0);
                    if ui.button("Close").clicked() { action = state.close(); }
                    return;
                }
                let dims: Vec<_> = state.compare.entries.iter().map(|e| e.dims).collect();
                let shared = compare::shared_scale(&dims, edge);
                compare::zoom_bar(ui, &mut state.compare, shared, ctx.pixels_per_point(), NOTE);
                ui.add_space(6.0);
                let mut step = None;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = compare::GAP;
                    if arrow(ui, "\u{2039}", state.neighbour(false).is_some(), edge, "Previous pair (Left)") {
                        step = Some(false);
                    }
                    for i in 0..2 {
                        ui.allocate_ui_with_layout(
                            Vec2::new(cell, 0.0),
                            egui::Layout::top_down(egui::Align::Center),
                            |ui| {
                                let mark = marks(&state.compare.entries[i].photo);
                                compare::draw_photo(ui, &mut state.compare, i, shared, 1.0, edge, false, mark, cache);
                                ui.add_space(4.0);
                                compare::details(ui, &state.compare.entries[i]);
                                if i == 0 {
                                    ui.label(RichText::new("The JPEG stays").size(11.5).color(palette::TEXT_MUTED));
                                } else if let Some(chosen) = raw_buttons(ui, state, confirm) {
                                    action = Some(chosen);
                                }
                            },
                        );
                    }
                    if arrow(ui, "\u{203A}", state.neighbour(true).is_some(), edge, "Next pair (Right)") {
                        step = Some(true);
                    }
                });
                if let Some(forward) = step {
                    state.message.clear();
                    state.go(forward);
                }
                ui.add_space(4.0);
                ui.separator();
                bottom_row(ui, state);
            });
        });

    if state.question.is_some() {
        if let Some(chosen) = ask(ctx, state) {
            action = Some(chosen);
        }
    }
    match action {
        Some(ReviewAction::Delete(keys)) if keys.is_empty() => None,
        other => other,
    }
}

fn arrow(ui: &mut egui::Ui, sign: &str, enabled: bool, height: f32, hint: &str) -> bool {
    let button = egui::Button::new("").min_size(Vec2::new(ARROW, height));
    let resp = ui.add_enabled(enabled, button).on_hover_text(hint);
    // Drawn here because a tall button puts its text at the top of this row.
    let color = if enabled { palette::TEXT_PRIMARY } else { Color32::from_gray(0xC0) };
    ui.painter().text(resp.rect.center(), egui::Align2::CENTER_CENTER, sign, egui::FontId::proportional(30.0), color);
    resp.clicked()
}

fn raw_buttons(ui: &mut egui::Ui, state: &mut RawReview, confirm: bool) -> Option<ReviewAction> {
    let pair = &state.pairs[state.current];
    let (marked, camera) = (pair.marked, pair.camera_picture);
    let source = if camera {
        "Camera's embedded picture: PicCraft can't develop this RAW"
    } else {
        "Developed from the RAW, without the camera's look"
    };
    ui.label(RichText::new(source).size(11.5).color(palette::TEXT_MUTED));
    let mut action = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.add_space(((ui.available_width() - 180.0) / 2.0).max(0.0));
        let label = if marked { "Remove Mark" } else { "Mark for Delete" };
        if ui.button(label)
            .on_hover_text("Mark the RAW and go to the next pair (X). Marked RAWs are deleted together when you choose.")
            .clicked()
        {
            state.toggle_mark();
        }
        if ui.add(egui::Button::new(RichText::new("Delete RAW").color(Color32::WHITE)).fill(RED))
            .on_hover_text(format!("Move the RAW to the {} now (Delete). The JPEG stays.", platform::trash_name()))
            .clicked()
        {
            action = state.ask_or_delete(confirm);
        }
    });
    action
}

fn deleted_text(state: &RawReview) -> String {
    format!("{} deleted ({})", count_raws(state.deleted), format_bytes(state.deleted_bytes))
}

fn bottom_row(ui: &mut egui::Ui, state: &mut RawReview) {
    let (marked, bytes) = state.marked();
    let staying = state.pairs.iter().filter(|p| !p.leaving).count();
    let place = state.pairs[..state.current].iter().filter(|p| !p.leaving).count() + 1;
    ui.horizontal(|ui| {
        ui.strong(format!("Pair {place} of {staying}"));
        let mut parts = Vec::new();
        if state.deleted > 0 { parts.push(deleted_text(state)); }
        if !state.message.is_empty() { parts.push(state.message.clone()); }
        ui.label(RichText::new(parts.join("   ")).color(palette::TEXT_MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let text = if marked == 0 {
                "No RAWs Marked".to_string()
            } else {
                format!("Delete {marked} Marked RAW{} ({})", if marked == 1 { "" } else { "s" }, format_bytes(bytes))
            };
            let button = if marked == 0 {
                egui::Button::new(text)
            } else {
                egui::Button::new(RichText::new(text).color(Color32::WHITE)).fill(RED)
            };
            if ui.add_enabled(marked > 0, button)
                .on_hover_text("Only the RAWs marked in this window. Rejected photos are not affected.")
                .clicked()
            {
                state.question = Some(Question::DeleteMarked);
            }
        });
    });
}

fn finished_note(ui: &mut egui::Ui, state: &RawReview) {
    ui.strong(if state.pairs.is_empty() { "No more pairs to review." } else { "Moving the last RAWs..." });
    if state.deleted > 0 {
        ui.label(format!("{}.", deleted_text(state)));
        ui.label(space_note());
    }
}

fn space_note() -> String {
    format!("The disk space is freed when you empty the {}.", platform::trash_name())
}

/// The question over the review window.
fn ask(ctx: &egui::Context, state: &mut RawReview) -> Option<ReviewAction> {
    let question = state.question?;
    let bin = platform::trash_name();
    let (marked, bytes) = state.marked();
    let (title, text, yes) = match question {
        Question::DeleteThis => {
            let (jpeg, raw) = state.shown()?;
            (
                format!("Move to {bin}?"),
                format!("Move {} ({}) to the {bin}?\n{} stays.", raw.filename, format_bytes(raw.file_size), jpeg.filename),
                "Delete RAW".to_string(),
            )
        }
        _ => {
            let raws = count_raws(marked);
            let what = format!("{raws} marked in this review, {}. The JPEGs stay.", format_bytes(bytes));
            let title = if question == Question::DeleteMarked {
                format!("Move {raws} to the {bin}?")
            } else {
                "Delete the marked RAWs?".to_string()
            };
            (title, what, format!("Delete {raws}"))
        }
    };
    let mut answer = None;
    let mut discard = false;
    egui::Window::new("raw_review_question")
        .title_bar(false)
        .order(egui::Order::Foreground)
        .frame(crate::theme::window_frame(&ctx.style()))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            if crate::theme::window_title_bar(ui, &title) { answer = Some(false); }
            crate::theme::window_body(ui, |ui| {
                ui.set_min_width(380.0);
                ui.label(text);
                ui.add_space(4.0);
                ui.label(RichText::new(format!("You can restore files from the {bin}. {}", space_note()))
                    .size(12.0).color(palette::TEXT_MUTED));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new(yes).color(Color32::WHITE)).fill(RED)).clicked() {
                        answer = Some(true);
                    }
                    if question == Question::CloseWithMarks {
                        if ui.button("Close Without Deleting").clicked() { discard = true; }
                        if ui.button("Keep Reviewing").clicked() { answer = Some(false); }
                    } else if ui.button("Cancel").clicked() {
                        answer = Some(false);
                    }
                });
            });
        });
    if discard {
        return Some(ReviewAction::Close(Vec::new()));
    }
    let yes = answer?;
    state.question = None;
    if !yes {
        return None;
    }
    let current = state.current;
    Some(match question {
        Question::DeleteThis => ReviewAction::Delete(state.send_away(|i, _| i == current)),
        Question::DeleteMarked => ReviewAction::Delete(state.send_away(|_, p| p.marked)),
        Question::CloseWithMarks => ReviewAction::Close(state.send_away(|_, p| p.marked)),
    })
}

struct Job {
    raw: PhotoItem,
    jpeg: PhotoItem,
    /// 0 for full size.
    edge: u32,
}

impl Job {
    fn id(&self) -> (String, bool) {
        (self.raw.key.clone(), self.edge == 0)
    }
}

struct Loaded {
    key: String,
    full: bool,
    picture: Result<DevelopedRaw, String>,
    /// The JPEG's and the RAW's size and date.
    details: Option<(Details, Details)>,
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    closed: bool,
}

/// Develops RAWs in the background. Only what is wanted now waits in line.
struct Loader {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    rx: mpsc::Receiver<Loaded>,
    /// Waiting or being developed.
    asked: HashSet<(String, bool)>,
}

impl Loader {
    fn new(disk: Arc<DiskCache>, ctx: egui::Context) -> Self {
        let queue: Arc<(Mutex<Queue>, Condvar)> = Arc::default();
        let (tx, rx) = mpsc::channel();
        for _ in 0..2 {
            let (queue, tx, disk, ctx) = (Arc::clone(&queue), tx.clone(), Arc::clone(&disk), ctx.clone());
            std::thread::spawn(move || {
                while let Some(job) = next_job(&queue) {
                    let (key, full) = job.id();
                    let work = std::panic::AssertUnwindSafe(|| develop(&disk, &job));
                    let (picture, details) = std::panic::catch_unwind(work)
                        .unwrap_or_else(|_| (Err("Unable to develop this RAW".into()), None));
                    if tx.send(Loaded { key, full, picture, details }).is_err() { return; }
                    ctx.request_repaint();
                }
            });
        }
        Self { queue, rx, asked: HashSet::new() }
    }

    fn want(&mut self, jobs: Vec<Job>) {
        let mut queue = self.queue.0.lock().unwrap_or_else(|e| e.into_inner());
        for old in queue.jobs.drain(..) {
            self.asked.remove(&old.id());
        }
        for job in jobs {
            if self.asked.insert(job.id()) { queue.jobs.push_back(job); }
        }
        drop(queue);
        self.queue.1.notify_all();
    }

    fn finished(&mut self) -> Vec<Loaded> {
        let done: Vec<Loaded> = self.rx.try_iter().collect();
        for d in &done { self.asked.remove(&(d.key.clone(), d.full)); }
        done
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        let mut queue = self.queue.0.lock().unwrap_or_else(|e| e.into_inner());
        queue.closed = true;
        queue.jobs.clear();
        drop(queue);
        self.queue.1.notify_all();
    }
}

fn next_job(queue: &(Mutex<Queue>, Condvar)) -> Option<Job> {
    let mut waiting = queue.0.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if waiting.closed { return None; }
        if let Some(job) = waiting.jobs.pop_front() { return Some(job); }
        waiting = queue.1.wait(waiting).unwrap_or_else(|e| e.into_inner());
    }
}

fn develop(disk: &DiskCache, job: &Job) -> (Result<DevelopedRaw, String>, Option<(Details, Details)>) {
    let PhotoSource::Disk(path) = &job.raw.source;
    let path: &Path = path;
    let picture = disk.develop_raw(path, job.edge);
    let details = (job.edge != 0).then(|| {
        (compare::read_details(&job.jpeg), compare::read_details(&job.raw))
    });
    (picture, details)
}
