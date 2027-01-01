//! The window for importing photos from a memory card, a camera that shows up as a drive, or a folder.

use crate::import::{Card, Choices, FolderStyle, Report, Shot, SourceFile};
use crate::model::{format_bytes, WatchedFolder};
use crate::theme::palette;
use egui::{Align2, Color32, FontId, Key, Pos2, Rect, RichText, Rounding, Sense, Stroke, TextureHandle, Ui, Vec2};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const CONTROLS: f32 = 290.0;
const TILE: Vec2 = Vec2::new(150.0, 136.0);
const GAP: f32 = 8.0;
const DAY_HEIGHT: f32 = 30.0;
const PICTURE_EDGE: u32 = 240;
/// Small pictures kept in memory. Those not seen lately go first.
const MOST_PICTURES: usize = 600;
/// How often to look for a card that was put in, until there is something to import from.
const LOOK_AGAIN: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub name: String,
    pub path: PathBuf,
}

pub enum ImportAction {
    Close,
    /// Read this one. The app adds what is in the library.
    Read(Source),
    ChooseSource,
    ChooseDestination,
    /// The import starts now, so the choices are worth keeping.
    Started,
    /// It ended, and these files are new.
    Finished,
    StopAndQuit,
}

enum ReadMsg {
    Progress(usize, usize),
    Done(Vec<Shot>),
}

struct Reading {
    rx: Receiver<ReadMsg>,
    cancel: Arc<AtomicBool>,
    done: usize,
    total: usize,
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

enum CopyMsg {
    Progress(usize, u64),
    Done(Report),
}

struct Copying {
    rx: Receiver<CopyMsg>,
    cancel: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    done: usize,
    photos: usize,
    bytes: u64,
    total_bytes: u64,
    started: Instant,
}

pub struct ImportDialog {
    cards: Vec<Card>,
    looking: Option<Receiver<Vec<Card>>>,
    looked_at: Option<Instant>,
    pub source: Option<Source>,
    reading: Option<Reading>,
    shots: Vec<Shot>,
    /// For each of `shots`.
    ticked: Vec<bool>,
    /// The photo clicked last, where a Shift+click starts.
    last_clicked: Option<usize>,
    pub choices: Choices,
    pub words: String,
    pictures: Pictures,
    copying: Option<Copying>,
    pub report: Option<Report>,
    /// PicCraft was asked to close while photos are copied.
    pub asked_to_quit: bool,
}

impl ImportDialog {
    pub fn new(choices: Choices) -> Self {
        Self {
            cards: Vec::new(),
            looking: None,
            looked_at: None,
            source: None,
            reading: None,
            shots: Vec::new(),
            ticked: Vec::new(),
            last_clicked: None,
            choices,
            words: String::new(),
            pictures: Pictures::default(),
            copying: None,
            report: None,
            asked_to_quit: false,
        }
    }

    pub fn is_copying(&self) -> bool {
        self.copying.is_some()
    }

    /// Ends the copying and waits for it, so that no half file stays behind.
    pub fn stop_and_wait(&mut self) {
        if let Some(mut run) = self.copying.take() {
            run.cancel.store(true, Ordering::Relaxed);
            if let Some(thread) = run.thread.take() { let _ = thread.join(); }
        }
    }

    /// Whether this folder is on a card that was found, rather than on the computer.
    pub fn is_on_card(&self, folder: &Path) -> bool {
        self.cards.iter().any(|c| c.removable && c.photos.parent().is_some_and(|root| crate::import::is_within(folder, root)))
    }

    /// For tests and screenshots.
    pub fn show_cards(&mut self, cards: Vec<Card>) {
        self.cards = cards;
    }

    pub fn read(&mut self, source: Source, library: Vec<(u64, PathBuf)>, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (path, stop, repaint) = (source.path.clone(), cancel.clone(), ctx.clone());
        self.source = Some(source);
        self.shots.clear();
        self.ticked.clear();
        self.last_clicked = None;
        self.report = None;
        self.pictures = Pictures::default();
        self.reading = Some(Reading { rx, cancel, done: 0, total: 0 });
        std::thread::spawn(move || {
            let progress = Mutex::new(tx.clone());
            let shots = crate::import::read_source(&path, library, &stop, |done, total| {
                if let Ok(tx) = progress.lock() { let _ = tx.send(ReadMsg::Progress(done, total)); }
                if done % 20 == 0 { repaint.request_repaint(); }
            });
            let _ = tx.send(ReadMsg::Done(shots));
            repaint.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &egui::Context) -> Option<ImportAction> {
        if let Some(Ok(cards)) = self.looking.as_ref().map(Receiver::try_recv) {
            self.cards = cards;
            self.looking = None;
            self.looked_at = Some(Instant::now());
        }
        if self.source.is_none() {
            if let Some(card) = self.cards.iter().find(|c| c.removable) {
                return Some(ImportAction::Read(Source { name: card.name.clone(), path: card.photos.clone() }));
            }
            if self.looked_at.is_none_or(|at| at.elapsed() >= LOOK_AGAIN) { self.look(ctx); }
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        if let Some(reading) = &mut self.reading {
            let mut found = None;
            while let Ok(msg) = reading.rx.try_recv() {
                match msg {
                    // The readers finish out of order.
                    ReadMsg::Progress(done, total) => (reading.done, reading.total) = (reading.done.max(done), total),
                    ReadMsg::Done(shots) => found = Some(shots),
                }
            }
            if let Some(shots) = found {
                self.shots = shots;
                self.reading = None;
                self.tick_new();
            }
        }
        let run = self.copying.as_mut()?;
        loop {
            match run.rx.try_recv() {
                Ok(CopyMsg::Progress(done, bytes)) => (run.done, run.bytes) = (done, bytes),
                Ok(CopyMsg::Done(report)) => {
                    self.report = Some(report);
                    break;
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(100));
                    return None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.report = Some(Report { ended: Some("The import ended unexpectedly. Import again to copy the rest.".into()), ..Default::default() });
                    break;
                }
            }
        }
        self.copying = None;
        Some(ImportAction::Finished)
    }

    fn look(&mut self, ctx: &egui::Context) {
        if self.looking.is_some() || cfg!(test) { return; }
        let (tx, rx) = mpsc::channel();
        self.looking = Some(rx);
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(crate::import::find_cards());
            repaint.request_repaint();
        });
    }

    /// A photo that is only a RAW isn't offered while RAW files are left out.
    fn is_offered(&self, i: usize) -> bool {
        self.shots[i].files(self.choices.raw).next().is_some()
    }

    fn tick_new(&mut self) {
        self.ticked = self.shots.iter().map(|s| !s.is_known(self.choices.raw)).collect();
    }

    fn chosen(&self) -> Vec<usize> {
        (0..self.shots.len()).filter(|&i| self.ticked[i] && self.is_offered(i)).collect()
    }

    /// Files to copy for one photo. Of a pair, only the one that isn't in the library yet, unless
    /// both are and the person ticked it anyway.
    fn files_to_copy(&self, i: usize) -> Vec<SourceFile> {
        let shot = &self.shots[i];
        let all = shot.is_known(self.choices.raw);
        shot.files(self.choices.raw).filter(|f| all || f.known.is_none()).cloned().collect()
    }

    /// Why the import can't start, if something has to be changed first.
    fn obstacle(&self) -> Option<String> {
        let Some(destination) = &self.choices.destination else { return Some("Choose a folder for the photos first.".into()) };
        if !destination.is_dir() { return Some("The folder for the photos can't be found. Choose another one.".into()); }
        if self.source.as_ref().is_some_and(|s| crate::import::is_within(destination, &s.path)) {
            return Some("The photos are already in that folder. Choose another one.".into());
        }
        if !self.words.trim().is_empty() {
            if let Err(reason) = crate::file_ops::validate_folder_name(&self.words) { return Some(reason); }
        }
        None
    }

    fn start(&mut self, ctx: &egui::Context) {
        let Some(destination) = self.choices.destination.clone() else { return };
        let shots: Vec<(Vec<SourceFile>, String)> = self.chosen().into_iter().map(|i| (self.files_to_copy(i), self.shots[i].taken.clone())).collect();
        let (photos, total_bytes) = (shots.len(), shots.iter().flat_map(|(f, _)| f).map(|f| f.size).sum());
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (stop, style, words, repaint) = (cancel.clone(), self.choices.folders, self.words.clone(), ctx.clone());
        // The card is needed for copying now.
        self.pictures.want(Vec::new());
        self.report = None;
        let thread = std::thread::spawn(move || {
            let report = crate::import::copy_shots(&shots, &destination, style, &words, &stop, |done, bytes| {
                let _ = tx.send(CopyMsg::Progress(done, bytes));
            });
            let _ = tx.send(CopyMsg::Done(report));
            repaint.request_repaint();
        });
        self.copying = Some(Copying { rx, cancel, thread: Some(thread), done: 0, photos, bytes: 0, total_bytes, started: Instant::now() });
    }

    pub fn show(&mut self, ctx: &egui::Context, watched: &[WatchedFolder]) -> Option<ImportAction> {
        let mut action = self.poll(ctx);
        let screen = ctx.screen_rect();
        crate::ui::collage::dim_behind(ctx, "import_behind");
        egui::Window::new("import")
            .title_bar(false)
            .frame(crate::theme::window_frame(&ctx.style()))
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let size = (screen.size() * 0.92 - Vec2::new(24.0, 70.0)).max(Vec2::new(480.0, 260.0));
                ui.set_width(size.x + 20.0);
                let close = if self.copying.is_some() {
                    crate::theme::question_title_bar(ui, "Import Photos");
                    false
                } else {
                    crate::theme::window_title_bar(ui, "Import Photos")
                        || (!ctx.memory(|m| m.any_popup_open()) && ctx.input(|i| i.key_pressed(Key::Escape)))
                };
                if close { action = Some(ImportAction::Close); }
                crate::theme::window_body(ui, |ui| ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(Vec2::new(CONTROLS, size.y), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_width(CONTROLS);
                        ui.set_min_height(size.y);
                        egui::ScrollArea::vertical().id_salt("import_controls").auto_shrink([false, false]).max_height(size.y).show(ui, |ui| {
                            ui.set_width(CONTROLS - 12.0);
                            if let Some(chosen) = self.controls(ui, watched) { action = Some(chosen); }
                        });
                    });
                    ui.add_space(8.0);
                    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), size.y), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_min_height(size.y);
                        self.photos(ui);
                    });
                }));
            });
        action
    }

    fn controls(&mut self, ui: &mut Ui, watched: &[WatchedFolder]) -> Option<ImportAction> {
        let mut action = None;
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        let heading = |ui: &mut Ui, text: &str| { ui.add_space(4.0); ui.label(RichText::new(text).strong()); };
        let muted = |ui: &mut Ui, text: String| ui.label(RichText::new(text).size(11.5).color(palette::TEXT_MUTED));
        ui.add_enabled_ui(self.copying.is_none(), |ui| {
            heading(ui, "From");
            for card in &self.cards {
                let on = self.source.as_ref().is_some_and(|s| s.path == card.photos);
                if ui.selectable_label(on, &card.name).on_hover_text(card.photos.display().to_string()).clicked() && !on {
                    action = Some(ImportAction::Read(Source { name: card.name.clone(), path: card.photos.clone() }));
                }
            }
            if let Some(source) = self.source.as_ref().filter(|s| !self.cards.iter().any(|c| c.photos == s.path)) {
                let _ = ui.selectable_label(true, &source.name).on_hover_text(source.path.display().to_string());
            }
            if self.cards.is_empty() && self.source.is_none() {
                muted(ui, "No memory card found. Put one in, and it appears here.".into());
                muted(ui, "Phones and most cameras connected with a cable don't show up as a drive, so PicCraft can't see them. A card reader works.".into());
            }
            ui.horizontal(|ui| {
                if ui.button("Choose Folder...").clicked() { action = Some(ImportAction::ChooseSource); }
                if ui.button("Look Again").on_hover_text("Looks for memory cards, and reads the chosen one again.").clicked() {
                    self.looked_at = None;
                    self.look(ui.ctx());
                    if let Some(source) = self.source.clone() { action = Some(ImportAction::Read(source)); }
                }
            });
            let raws = self.shots.iter().flat_map(|s| s.files(true)).filter(|f| f.raw).count();
            let label = if raws > 0 { format!("Include RAW files ({raws})") } else { "Include RAW files".into() };
            if ui.checkbox(&mut self.choices.raw, label).on_hover_text("A RAW stays with its JPEG, and has the same name.").changed() {
                self.tick_new();
            }

            heading(ui, "To");
            let to = self.choices.destination.as_ref().map_or("No folder chosen".to_owned(), |d| d.display().to_string());
            ui.add(egui::Label::new(to).wrap());
            if ui.button("Change Folder...").clicked() { action = Some(ImportAction::ChooseDestination); }
            if let Some(to) = &self.choices.destination {
                if !watched.iter().any(|w| crate::import::is_within(to, &w.path) && !w.is_excluded(to)) {
                    muted(ui, "This folder isn't on the Watch List. PicCraft adds it, with the photos that are already in it.".into());
                }
            }

            heading(ui, "Folders");
            egui::ComboBox::from_id_salt("import_folders").width(CONTROLS - 30.0).selected_text(self.choices.folders.label()).show_ui(ui, |ui| {
                for style in FolderStyle::ALL {
                    let example = style.folder("2027-01-01", "Birthday").display().to_string();
                    ui.selectable_value(&mut self.choices.folders, style, format!("{}   ({example})", style.label()));
                }
            });
            ui.horizontal(|ui| {
                ui.label("Add words");
                ui.add(egui::TextEdit::singleline(&mut self.words).hint_text("Birthday").char_limit(80).desired_width(f32::INFINITY))
                    .on_hover_text("These go after the date, in the name of each new folder. You can leave this empty.");
            });
            let mut folders: Vec<PathBuf> = self.chosen().into_iter().map(|i| self.choices.folders.folder(&self.shots[i].taken, &self.words)).collect();
            folders.sort();
            folders.dedup();
            if let Some(first) = folders.first().filter(|f| !f.as_os_str().is_empty()) {
                let more = match folders.len() - 1 { 0 => String::new(), 1 => " and 1 more folder".into(), n => format!(" and {n} more folders") };
                muted(ui, format!("Goes into {}{more}", first.display()));
            }
        });

        ui.add_space(8.0);
        if let Some(run) = &self.copying {
            let part = if run.total_bytes == 0 { 0.0 } else { (run.bytes as f64 / run.total_bytes as f64).min(1.0) as f32 };
            ui.label(format!("Copying photo {} of {}", (run.done + 1).min(run.photos), run.photos));
            ui.add(egui::ProgressBar::new(part).show_percentage());
            let spent = run.started.elapsed().as_secs_f32();
            let left = if spent > 3.0 && part > 0.02 { format!(", {} left", time_left(spent / part - spent)) } else { String::new() };
            muted(ui, format!("{} of {}{left}", format_bytes(run.bytes), format_bytes(run.total_bytes)));
            if self.asked_to_quit {
                ui.label(RichText::new("Photos are still being copied.").strong());
                ui.horizontal(|ui| {
                    if ui.button("Keep Copying").clicked() { self.asked_to_quit = false; }
                    if ui.button("Stop and Exit").clicked() { action = Some(ImportAction::StopAndQuit); }
                });
            } else if ui.button("Stop").on_hover_text("Photos already copied stay.").clicked() {
                run.cancel.store(true, Ordering::Relaxed);
            }
            return action;
        }
        if let Some(report) = &self.report {
            summary(ui, report);
            return action;
        }
        let chosen = self.chosen();
        let n = chosen.len();
        let bytes: u64 = chosen.iter().flat_map(|&i| self.files_to_copy(i)).map(|f| f.size).sum();
        let obstacle = if self.shots.is_empty() { None } else { self.obstacle() };
        if let Some(reason) = &obstacle { ui.label(RichText::new(reason).color(Color32::from_rgb(0xB8, 0x3D, 0x35))); }
        let label = if n == 1 { "Import 1 Photo".to_owned() } else { format!("Import {n} Photos") };
        let go = egui::Button::new(RichText::new(label).color(Color32::WHITE)).fill(palette::ALIST_SELECTED);
        if ui.add_enabled(n > 0 && obstacle.is_none(), go).on_disabled_hover_text("Tick the photos to import first.").clicked() {
            self.start(ui.ctx());
            action = Some(ImportAction::Started);
        }
        if n > 0 { muted(ui, format!("{}. Nothing on the card is changed.", format_bytes(bytes))); }
        action
    }

    fn photos(&mut self, ui: &mut Ui) {
        let raw = self.choices.raw;
        let offered: Vec<usize> = (0..self.shots.len()).filter(|&i| self.is_offered(i)).collect();
        if offered.is_empty() {
            ui.centered_and_justified(|ui| {
                let text = match (&self.reading, &self.source) {
                    (Some(r), _) if r.total > 0 => format!("Reading photo {} of {}...", r.done, r.total),
                    (Some(_), _) => "Looking for photos...".into(),
                    (None, Some(_)) if self.shots.is_empty() => "There are no photos here.".into(),
                    (None, Some(_)) => "There are only RAW files here. Tick Include RAW files to see them.".into(),
                    (None, None) => "Put a memory card in, or choose a folder.".into(),
                };
                ui.label(RichText::new(text).size(15.0).color(palette::TEXT_MUTED));
            });
            return;
        }
        let can_change = self.copying.is_none() && self.report.is_none();
        let known = offered.iter().filter(|&&i| self.shots[i].is_known(raw)).count();
        ui.horizontal(|ui| {
            let ticked = offered.iter().filter(|&&i| self.ticked[i]).count();
            let mut text = format!("{ticked} of {} photos ticked", offered.len());
            if known > 0 { text.push_str(&format!(", {known} already in the library")); }
            ui.label(text);
            ui.add_enabled_ui(can_change, |ui| {
                if ui.button("All").clicked() { self.ticked.fill(true); }
                if ui.button("None").clicked() { self.ticked.fill(false); }
                if ui.button("New Ones").on_hover_text("Ticks the photos that aren't in the library yet.").clicked() { self.tick_new(); }
            });
        });

        // Where each day and each photo goes, so that only those in view are drawn.
        let across = (((ui.available_width() - 16.0 + GAP) / (TILE.x + GAP)) as usize).max(1);
        let mut days: Vec<(f32, &[usize])> = Vec::new();
        let mut height = 0.0;
        for day in offered.chunk_by(|a, b| self.shots[*a].day() == self.shots[*b].day()) {
            days.push((height, day));
            height += DAY_HEIGHT + day.len().div_ceil(across) as f32 * (TILE.y + GAP);
        }
        let mut wanted = Vec::new();
        let mut set: Vec<(usize, bool)> = Vec::new();
        let mut clicked = None;
        egui::ScrollArea::vertical().id_salt("import_photos").auto_shrink([false, false]).show_viewport(ui, |ui, view| {
            let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
            for (top, day) in days {
                if top < view.bottom() && top + DAY_HEIGHT > view.top() {
                    let date = match self.shots[day[0]].day() { "" => "No date", date => date };
                    let mut on = day.iter().all(|&i| self.ticked[i]);
                    let text = format!("{date}   {} photo{}", day.len(), if day.len() == 1 { "" } else { "s" });
                    let place = Rect::from_min_size(area.min + Vec2::new(0.0, top), Vec2::new(area.width(), DAY_HEIGHT - 4.0));
                    let mut row = ui.new_child(egui::UiBuilder::new().max_rect(place).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    row.add_enabled_ui(can_change, |ui| {
                        if ui.checkbox(&mut on, RichText::new(text).strong()).on_hover_text("Ticks or unticks the whole day.").changed() {
                            set.extend(day.iter().map(|&i| (i, on)));
                        }
                    });
                }
                for (n, &i) in day.iter().enumerate() {
                    let corner = Vec2::new((n % across) as f32 * (TILE.x + GAP), top + DAY_HEIGHT + (n / across) as f32 * (TILE.y + GAP));
                    if corner.y > view.bottom() || corner.y + TILE.y < view.top() { continue; }
                    let place = Rect::from_min_size(area.min + corner, TILE);
                    let name = self.shots[i].name(raw);
                    let sense = if can_change { Sense::click() } else { Sense::hover() };
                    let answer = ui.interact(place, ui.id().with(("import", i)), sense);
                    let on = self.ticked[i];
                    answer.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, can_change, on, &name));
                    if answer.clicked() { clicked = Some((i, ui.input(|input| input.modifiers.shift))); }
                    let Some(path) = self.shots[i].files(raw).next().map(|f| f.path.clone()) else { continue };
                    let picture = self.pictures.get(&path);
                    if picture.is_none() { wanted.push(path); }
                    tile(ui, place, &name, picture, on, self.shots[i].is_known(raw), answer.hovered() && can_change);
                    answer.on_hover_text(format!("{name}\n{}", self.shots[i].taken));
                }
            }
        });
        if let Some((i, range)) = clicked {
            let on = !self.ticked[i];
            match self.last_clicked.filter(|_| range) {
                Some(from) => set.extend((from.min(i)..=from.max(i)).map(|j| (j, on))),
                None => set.push((i, on)),
            }
            self.last_clicked = Some(i);
        }
        for (i, on) in set { self.ticked[i] = on; }
        if self.copying.is_none() { self.pictures.want(wanted); }
        self.pictures.receive(ui.ctx());
    }
}

fn time_left(seconds: f32) -> String {
    match seconds as u32 {
        s @ 0..=59 => format!("{} seconds", s.max(1)),
        60..=119 => "about 1 minute".into(),
        s => format!("about {} minutes", s / 60),
    }
}

fn summary(ui: &mut Ui, report: &Report) {
    let photos = |n: usize| if n == 1 { "1 photo".to_owned() } else { format!("{n} photos") };
    ui.label(RichText::new(format!("Copied {}.", photos(report.photos))).strong());
    if report.already > 0 { ui.label(format!("{} already in the folder, so not copied again.", photos(report.already))); }
    let red = Color32::from_rgb(0xB8, 0x3D, 0x35);
    if let Some(reason) = &report.ended { ui.label(RichText::new(reason).color(red)); }
    if !report.failed.is_empty() {
        let n = report.failed.len();
        ui.label(RichText::new(if n == 1 { "1 file was not copied:".into() } else { format!("{n} files were not copied:") }).color(red));
        for (name, reason) in report.failed.iter().take(20) { ui.label(format!("{name}: {reason}")); }
        if n > 20 { ui.label(format!("...and {} more", n - 20)); }
    }
    if report.photos > 0 { ui.label("They are selected in the library. Click Done to see them."); }
}

fn tile(ui: &Ui, place: Rect, name: &str, picture: Option<&Option<TextureHandle>>, on: bool, known: bool, hovered: bool) {
    let painter = ui.painter_at(place.expand(2.0));
    let fill = if on { Color32::from_rgb(0xDF, 0xE7, 0xED) } else if hovered { palette::ALIST_HOVER_SOFT } else { palette::ALIST_BG };
    let edge = if on { Stroke::new(2.0_f32, palette::ALIST_SELECTED) } else { Stroke::new(1.0_f32, palette::BORDER_LIGHT) };
    painter.rect(place, Rounding::same(4.0), fill, edge);
    let room = Rect::from_min_max(place.min + Vec2::splat(6.0), Pos2::new(place.right() - 6.0, place.bottom() - 22.0));
    match picture {
        Some(Some(texture)) => {
            let size = texture.size_vec2();
            let size = size * (room.width() / size.x).min(room.height() / size.y);
            let tint = if on { Color32::WHITE } else { Color32::from_white_alpha(130) };
            painter.image(texture.id(), Rect::from_center_size(room.center(), size), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
        }
        Some(None) => { painter.text(room.center(), Align2::CENTER_CENTER, "No preview", FontId::proportional(11.5), palette::TEXT_MUTED); }
        None => {}
    }
    let mark = Rect::from_min_size(place.min + Vec2::splat(5.0), Vec2::splat(18.0));
    painter.rect(mark, Rounding::same(3.0), if on { palette::ALIST_SELECTED } else { Color32::WHITE }, Stroke::new(1.0_f32, palette::TEXT_MUTED));
    if on {
        let at = |x: f32, y: f32| mark.min + Vec2::new(x, y);
        painter.add(egui::Shape::line(vec![at(4.0, 9.5), at(7.5, 13.0), at(14.0, 5.5)], Stroke::new(2.0_f32, Color32::WHITE)));
    }
    if known {
        let text = painter.layout_no_wrap("In library".into(), FontId::proportional(11.0), Color32::WHITE);
        let label = Rect::from_min_size(Pos2::new(room.right() - text.size().x - 8.0, room.bottom() - 17.0), text.size() + Vec2::new(8.0, 3.0));
        painter.rect_filled(label, Rounding::same(3.0), palette::BADGE_WATCH_ACTIVE);
        painter.galley(label.min + Vec2::new(4.0, 1.5), text, Color32::WHITE);
    }
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), FontId::proportional(11.5), palette::TEXT_PRIMARY);
    job.wrap = egui::text::TextWrapping::truncate_at_width(place.width() - 10.0);
    let text = painter.layout_job(job);
    painter.galley(Pos2::new(place.center().x - text.size().x / 2.0, place.bottom() - 19.0), text, palette::TEXT_PRIMARY);
}

#[derive(Default)]
struct Queue {
    wanted: Vec<PathBuf>,
    /// Being read, or read and not yet received.
    busy: HashSet<PathBuf>,
    stop: bool,
}

/// The small pictures, read from the card in the background for the photos in view.
struct Pictures {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    rx: Receiver<(PathBuf, Option<egui::ColorImage>)>,
    /// Kept until the workers start, which is when the first picture is wanted.
    tx: Option<mpsc::Sender<(PathBuf, Option<egui::ColorImage>)>>,
    /// With when it was last drawn. A photo that can't be read has no picture.
    ready: HashMap<PathBuf, (Option<TextureHandle>, u64)>,
    draws: u64,
}

impl Default for Pictures {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self { queue: Arc::default(), rx, tx: Some(tx), ready: HashMap::new(), draws: 0 }
    }
}

impl Drop for Pictures {
    fn drop(&mut self) {
        self.queue.0.lock().unwrap_or_else(|e| e.into_inner()).stop = true;
        self.queue.1.notify_all();
    }
}

impl Pictures {
    fn get(&mut self, path: &Path) -> Option<&Option<TextureHandle>> {
        let (picture, seen) = self.ready.get_mut(path)?;
        *seen = self.draws;
        Some(picture)
    }

    /// Replaces what the workers do next.
    fn want(&mut self, mut paths: Vec<PathBuf>) {
        // They are taken from the end.
        paths.reverse();
        {
            let mut queue = self.queue.0.lock().unwrap_or_else(|e| e.into_inner());
            paths.retain(|p| !queue.busy.contains(p));
            queue.wanted = paths;
            if queue.wanted.is_empty() { return; }
        }
        self.queue.1.notify_all();
    }

    fn receive(&mut self, ctx: &egui::Context) {
        if let Some(tx) = self.tx.take() {
            for _ in 0..3 {
                let (queue, tx, repaint) = (self.queue.clone(), tx.clone(), ctx.clone());
                std::thread::spawn(move || work(&queue, &tx, &repaint));
            }
        }
        self.draws += 1;
        while let Ok((path, picture)) = self.rx.try_recv() {
            self.queue.0.lock().unwrap_or_else(|e| e.into_inner()).busy.remove(&path);
            let picture = picture.map(|p| ctx.load_texture("import", p, egui::TextureOptions::LINEAR));
            self.ready.insert(path, (picture, self.draws));
        }
        if self.ready.len() > MOST_PICTURES {
            let mut seen: Vec<u64> = self.ready.values().map(|(_, seen)| *seen).collect();
            seen.sort_unstable();
            let limit = seen[self.ready.len() - MOST_PICTURES / 2];
            // Those on the screen always stay.
            let limit = limit.min(self.draws.saturating_sub(2));
            self.ready.retain(|_, (_, seen)| *seen >= limit);
        }
    }
}

fn work(queue: &(Mutex<Queue>, Condvar), tx: &mpsc::Sender<(PathBuf, Option<egui::ColorImage>)>, repaint: &egui::Context) {
    loop {
        let path = {
            let mut state = queue.0.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if state.stop { return; }
                if let Some(path) = state.wanted.pop() {
                    state.busy.insert(path.clone());
                    break path;
                }
                state = queue.1.wait(state).unwrap_or_else(|e| e.into_inner());
            }
        };
        let picture = crate::disk_cache::small_picture(&path, PICTURE_EDGE).map(|p| {
            let p = p.into_rgba8();
            egui::ColorImage::from_rgba_unmultiplied([p.width() as usize, p.height() as usize], p.as_raw())
        });
        if tx.send((path, picture)).is_err() { return; }
        repaint.request_repaint();
    }
}
